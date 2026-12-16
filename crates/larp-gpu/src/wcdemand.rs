//! The title's write-combined heap, committed as it is used.
//!
//! The title commits the whole heap at start (`xmem_init_memtype_heaps`,
//! the console's size for it) and its allocator hands out ranges of it;
//! an allocation that finds no room stops the title at a break. The
//! allocator keeps its books beside the heap, not in it, and takes and
//! frees through two entries of its class (`xmem_extheap_alloc_vfn`,
//! `xmem_extheap_free_vfn`).
//! Nothing of the title's needs a byte of the heap
//! outside a live allocation, and none relies on an allocation's memory
//! being cleared.
//!
//! So the heap is only reserved here ([`on_demand`], asked by
//! `XMemVirtualAlloc`), at a size no quality option reaches, and the two
//! entries are detoured: an allocation's pages are committed when the
//! allocator hands it out ([`allocated`]), and when it is freed the pages
//! no neighbour shares are given back ([`freeing`]). The process then
//! holds what the title has allocated, not the console's worst case.
//!
//! The pages are given back before the allocator hears of the free: until
//! then no other allocation can be handed their range, and one handed a
//! neighbouring range meanwhile commits its own pages again before its
//! caller has the address.
//!
//! On the console a freed range stays readable. A read or write of the
//! heap outside a live allocation (the title's after a free, or one of
//! ours of a buffer just released) faults here; the handler commits the
//! page and has the instruction run again, and the count is in the memory
//! line ([`figures`]).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_DECOMMIT, VirtualAlloc, VirtualFree};

/// The host's page.
const PAGE: usize = 4096;

/// The title's allocator object for the heap, 0 until [`arm`].
static ALLOCATOR: AtomicUsize = AtomicUsize::new(0);
/// The heap's reservation and the protection its pages are committed with,
/// zeros until [`reserved`].
static RANGE: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// Protection to commit with.
static PROTECT: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug)]
struct LiveRange {
    len: usize,
    eager_commit_credit: u64,
    /// Its eager commit was refused: its pages are committed as they are
    /// touched ([`install`]'s handler).
    commit_failed: bool,
}

/// Tries of a commit refused at the commit limit, again, after a yield each:
/// a free on another thread meanwhile gives commit back.
const COMMIT_RETRIES: usize = 3;
/// Refused commits said in full before only powers of two are.
const SAID_REFUSALS: u64 = 8;

/// Live allocations by address: their lengths and commit state.
static LIVE: Mutex<BTreeMap<usize, LiveRange>> = Mutex::new(BTreeMap::new());
/// Bytes committed now and at most, pages committed by the handler, and
/// commits the host refused; then, since [`figures`] last took them, the
/// commits of [`allocated`], nanoseconds in them, the decommits of
/// [`freeing`] and nanoseconds in them (each under the live allocations'
/// lock, in every build).
static COUNTS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
const COMMITS: usize = 4;
const COMMIT_NS: usize = 5;
const DECOMMITS: usize = 6;
const DECOMMIT_NS: usize = 7;
/// Frames presented when [`figures`] last took the per-frame counts.
static FIGURES_FRAME: AtomicU64 = AtomicU64::new(0);

/// The detours on the allocator's entries are in place for the allocator
/// object at `allocator`: from now on the heap's reservation is not
/// committed. Call before the title runs.
pub fn arm(allocator: usize) {
    ALLOCATOR.store(allocator, Relaxed);
}

/// Whether a reservation with these arguments of `XMemVirtualAlloc` is the
/// heap's and is to be made without its commit.
pub fn on_demand(kind: u32, flags: u64, protect: u32) -> bool {
    ALLOCATOR.load(Relaxed) != 0 && crate::regions::is_wc_heap(kind, flags, protect)
}

/// The heap was reserved at `[base, base + len)`, its pages to be
/// committed with the host protection `protect`.
pub fn reserved(base: usize, len: usize, protect: u32) {
    PROTECT.store(protect as usize, Relaxed);
    RANGE[1].store(base + len, Relaxed);
    RANGE[0].store(base, Relaxed);
    install();
}

fn in_range(at: usize) -> bool {
    let base = RANGE[0].load(Relaxed);
    base != 0 && base <= at && at < RANGE[1].load(Relaxed)
}

fn live() -> std::sync::MutexGuard<'static, BTreeMap<usize, LiveRange>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn page_span(at: usize, len: usize) -> Option<(usize, usize)> {
    let len = len.max(1);
    let from = at & !(PAGE - 1);
    let end = at.checked_add(len)?;
    let to = end.checked_next_multiple_of(PAGE)?;
    Some((from, to))
}

fn commit_and_track(
    live: &mut BTreeMap<usize, LiveRange>,
    committed: &AtomicU64,
    peak: &AtomicU64,
    at: usize,
    len: usize,
    commit: impl FnOnce(usize, usize) -> bool,
) -> bool {
    let Some((from, to)) = page_span(at, len) else {
        return false;
    };
    let span = (to - from) as u64;
    live.insert(at, LiveRange { len: len.max(1), eager_commit_credit: 0, commit_failed: false });
    if !commit(from, to - from) {
        if let Some(entry) = live.get_mut(&at) {
            entry.commit_failed = true;
        }
        return false;
    }
    if let Some(entry) = live.get_mut(&at) {
        entry.eager_commit_credit = span;
    }
    let now = committed.fetch_add(span, Relaxed) + span;
    peak.fetch_max(now, Relaxed);
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recommit {
    Committed,
    StillFailed,
    Gone,
}

fn recommit_if_still_failed(
    live: &mut BTreeMap<usize, LiveRange>,
    committed: &AtomicU64,
    peak: &AtomicU64,
    at: usize,
    len: usize,
    commit: impl FnOnce(usize, usize) -> bool,
) -> Recommit {
    let len = len.max(1);
    let Some((from, to)) = page_span(at, len) else {
        return Recommit::Gone;
    };
    let still_failed = live
        .get(&at)
        .is_some_and(|entry| entry.len == len && entry.commit_failed);
    if !still_failed {
        return Recommit::Gone;
    }
    if !commit(from, to - from) {
        return Recommit::StillFailed;
    }
    let span = (to - from) as u64;
    if let Some(entry) = live.get_mut(&at) {
        entry.commit_failed = false;
        entry.eager_commit_credit = span;
    }
    let now = committed.fetch_add(span, Relaxed) + span;
    peak.fetch_max(now, Relaxed);
    Recommit::Committed
}

fn untrack_and_decommit_range(
    live: &mut BTreeMap<usize, LiveRange>,
    committed: &AtomicU64,
    at: usize,
) -> Option<(usize, usize)> {
    let entry = live.remove(&at)?;
    committed.fetch_sub(entry.eager_commit_credit, Relaxed);
    let below = live.range(..at).next_back().map_or(0, |(&a, &r)| a + r.len);
    let above = live.range(at..).next().map_or(usize::MAX, |(&a, _)| a);
    let from = (at & !(PAGE - 1)).max(below.next_multiple_of(PAGE));
    let to = (at + entry.len).next_multiple_of(PAGE).min(above & !(PAGE - 1));
    Some((from, to))
}

fn refused_live_at(live: &BTreeMap<usize, LiveRange>, at: usize) -> bool {
    live.range(..=at)
        .next_back()
        .is_some_and(|(&base, &entry)| entry.commit_failed && at.saturating_sub(base) < entry.len)
}

fn commit_host_pages(from: usize, len: usize) -> Result<(), std::io::Error> {
    let started = std::time::Instant::now();
    // SAFETY: pages of the heap's reservation.
    let done = unsafe { VirtualAlloc(from as *const _, len, MEM_COMMIT, PROTECT.load(Relaxed) as u32) };
    COUNTS[COMMIT_NS].fetch_add(started.elapsed().as_nanos() as u64, Relaxed);
    COUNTS[COMMITS].fetch_add(1, Relaxed);
    if done.is_null() {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// The allocator object `allocator` handed out `[at, at + len)`: its pages
/// are committed before the caller has the address.
pub fn allocated(allocator: usize, at: usize, len: usize) {
    if at == 0 || allocator != ALLOCATOR.load(Relaxed) || !in_range(at) {
        return;
    }
    let mut last_error: Option<std::io::Error> = None;
    let mut guard = live();
    let ok = commit_and_track(&mut guard, &COUNTS[0], &COUNTS[1], at, len, |from, span| {
        match commit_host_pages(from, span) {
            Ok(()) => true,
            Err(e) => {
                last_error = Some(e);
                false
            }
        }
    });
    if ok {
        return;
    }
    let retries = if last_error.as_ref().is_some_and(larp_core::commit::is_commitment_limit) {
        COMMIT_RETRIES
    } else {
        0
    };
    for _ in 0..retries {
        drop(guard);
        std::thread::yield_now();
        guard = live();
        match recommit_if_still_failed(&mut guard, &COUNTS[0], &COUNTS[1], at, len, |from, span| {
            match commit_host_pages(from, span) {
                Ok(()) => true,
                Err(e) => {
                    last_error = Some(e);
                    false
                }
            }
        }) {
            Recommit::Committed | Recommit::Gone => return,
            Recommit::StillFailed => {}
        }
    }
    drop(guard);
    let refused = COUNTS[3].fetch_add(1, Relaxed) + 1;
    if let Some(error) = last_error {
        if larp_core::commit::is_commitment_limit(&error) {
            larp_core::commit::record_failure(
                larp_core::commit::Subsystem::WriteCombined,
                at,
                len,
                larp_core::commit::ERROR_COMMITMENT_LIMIT,
            );
        }
        if refused <= SAID_REFUSALS || refused.is_power_of_two() {
            tracing::error!(
                at = format_args!("{at:#x}"),
                len,
                refused,
                %error,
                "write-combined heap: an allocation's pages could not be committed"
            );
        }
    }
}

/// The allocator object `allocator` is about to free the allocation at
/// `at`: the pages no live neighbour shares are given back.
pub fn freeing(allocator: usize, at: usize) {
    if at == 0 || allocator != ALLOCATOR.load(Relaxed) || !in_range(at) {
        return;
    }
    let mut live = live();
    let Some((from, to)) = untrack_and_decommit_range(&mut live, &COUNTS[0], at) else {
        return;
    };
    if from < to {
        let started = std::time::Instant::now();
        // SAFETY: whole pages of the heap's reservation that no live
        // allocation reaches; the allocator has not freed the range yet,
        // so none is handed it meanwhile.
        unsafe { VirtualFree(from as *mut _, to - from, MEM_DECOMMIT) };
        COUNTS[DECOMMIT_NS].fetch_add(started.elapsed().as_nanos() as u64, Relaxed);
        COUNTS[DECOMMITS].fetch_add(1, Relaxed);
    }
}

/// Bytes of the heap committed for live allocations now and at most (a
/// page two allocations share counted for each), pages the handler
/// committed for an access outside a live allocation, and commits the host
/// refused; then per frame since the last call, commits, milliseconds in
/// them, decommits and milliseconds in them. `None` while the heap is the
/// title's own commit.
pub(crate) fn figures() -> Option<([u64; 4], [f64; 4])> {
    if RANGE[0].load(Relaxed) == 0 {
        return None;
    }
    let now = crate::queue::presented();
    let frames = now.saturating_sub(FIGURES_FRAME.swap(now, Relaxed)).max(1) as f64;
    let per_frame = [COMMITS, COMMIT_NS, DECOMMITS, DECOMMIT_NS].map(|i| {
        let n = COUNTS[i].swap(0, Relaxed) as f64 / frames;
        if i == COMMIT_NS || i == DECOMMIT_NS { n / 1e6 } else { n }
    });
    Some((std::array::from_fn(|i| COUNTS[i].load(Relaxed)), per_frame))
}

/// Installs the handler for an access of the heap outside a live
/// allocation (or inside one whose eager commit failed), once.
fn install() {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn outside(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched.
        let r = unsafe { &*(*info).ExceptionRecord };
        if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS || r.NumberParameters < 2 {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let (what, at) = (r.ExceptionInformation[0], r.ExceptionInformation[1]);
        if what > 1 || !in_range(at) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let page = at & !(PAGE - 1);
        // SAFETY: a page of the heap's reservation. No lock is taken: a
        // free giving the same page back at this moment leaves it to fault
        // once more.
        if unsafe { VirtualAlloc(page as *const _, PAGE, MEM_COMMIT, PROTECT.load(Relaxed) as u32) }.is_null() {
            let err = std::io::Error::last_os_error();
            if larp_core::commit::is_commitment_limit(&err) {
                larp_core::commit::record_failure(
                    larp_core::commit::Subsystem::WriteCombined,
                    page,
                    PAGE,
                    larp_core::commit::ERROR_COMMITMENT_LIMIT,
                );
            }
            return EXCEPTION_CONTINUE_SEARCH;
        }
        if !LIVE.try_lock().is_ok_and(|g| refused_live_at(&g, at)) && COUNTS[2].fetch_add(1, Relaxed) < 8 {
            tracing::warn!(
                at = format_args!("{at:#x}"),
                code = format_args!("{:#x}", r.ExceptionAddress as usize),
                write = what == 1,
                "write-combined heap: an access outside a live allocation, its page committed"
            );
        }
        EXCEPTION_CONTINUE_EXECUTION
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: a handler that reads the record it is given and commits
    // memory of ours.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(outside));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_never_commits_a_range_freed_or_handed_out_again_meanwhile() {
        let mut live = BTreeMap::new();
        let committed = AtomicU64::new(0);
        let peak = AtomicU64::new(0);
        let a = 0x50000;
        let never = |_: usize, _: usize| -> bool { panic!("a range no longer refused is not committed") };

        // Freed while the lock was let go: its pages went back.
        assert!(!commit_and_track(&mut live, &committed, &peak, a, 64, |_, _| false));
        untrack_and_decommit_range(&mut live, &committed, a).unwrap();
        assert_eq!(recommit_if_still_failed(&mut live, &committed, &peak, a, 64, never), Recommit::Gone);
        assert!(live.is_empty());

        // Handed out again at the same address with another size.
        assert!(!commit_and_track(&mut live, &committed, &peak, a, 64, |_, _| false));
        untrack_and_decommit_range(&mut live, &committed, a).unwrap();
        assert!(!commit_and_track(&mut live, &committed, &peak, a, 0x2000, |_, _| false));
        assert_eq!(recommit_if_still_failed(&mut live, &committed, &peak, a, 64, never), Recommit::Gone);
        assert!(live[&a].commit_failed, "the new allocation's own mark is kept");

        // Handed out again with the same size and committed by its own call.
        untrack_and_decommit_range(&mut live, &committed, a).unwrap();
        assert!(commit_and_track(&mut live, &committed, &peak, a, 64, |_, _| true));
        assert_eq!(recommit_if_still_failed(&mut live, &committed, &peak, a, 64, never), Recommit::Gone);
        assert_eq!(committed.load(Relaxed), PAGE as u64, "credited once");
    }

    #[test]
    fn a_fault_is_told_as_a_refused_allocations_only_inside_one() {
        let mut live = BTreeMap::new();
        let committed = AtomicU64::new(0);
        let peak = AtomicU64::new(0);
        let (refused, fine) = (0x60000, 0x70000);
        assert!(!commit_and_track(&mut live, &committed, &peak, refused, 0x1800, |_, _| false));
        assert!(commit_and_track(&mut live, &committed, &peak, fine, 0x1800, |_, _| true));

        assert!(refused_live_at(&live, refused));
        assert!(refused_live_at(&live, refused + 0x17ff));
        assert!(!refused_live_at(&live, refused + 0x1800));
        assert!(!refused_live_at(&live, fine + 0x10));
        assert!(!refused_live_at(&live, refused - 1));
        assert!(!refused_live_at(&live, fine + 0x10_0000));
    }
}
