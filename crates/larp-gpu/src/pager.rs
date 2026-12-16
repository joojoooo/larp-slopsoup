//! The layer's allocator of streamed memory, in place of the title's pager.
//!
//! **What it replaces.** The title's pager hands streamed resources
//! address ranges in two windows (A for the CPU, B for the GPU) and
//! maps pool pages under them with page-mapping calls on its own copy
//! queue. Here the windows are one
//! arena of ordinary title memory, write-watched like any plain reservation
//! (`crate::watch`), and nothing is mapped or unmapped in it: the
//! front end replaces the pager's entry points whole (`apps/larp`
//! `hooks::stream_pager`) and they call this module. `xmem_pager_init`
//! publishes the arena as both windows, so every address the title derives
//! from them (window B to A and back) is the arena address itself; the
//! title's own windows stay reserved and idle.
//!
//! **The arena.** A reservation of the window's size in the title's own
//! window's address range, made by the runtime as the title's plain
//! reservations are (`larp_hle` xmem `XMemVirtualAlloc`, registered in
//! `crate::regions`). Its pages are committed where the title's pager
//! mapped pool pages and decommitted where it unmapped them: a block's
//! first pages, as many as its chunk's size rounded to 64 KiB (the title
//! maps no more of a block), and a small page, at the hand-out; all of them
//! when the block or the emptied small page goes back to the free ones
//! (one a storage read still writes: when it leaves its rest). So what the
//! process has committed of the arena is what is handed out, and a title
//! or layer access to memory given back faults as it would on the console
//! once the unmap ran, where it read whatever the next owner wrote. The
//! layer's own reads of title memory at an address it holds from before a
//! release go through the kernel and fail there (`crate::safecopy`). Two
//! of its accesses come after the recording. The rectangle expansion
//! (`crate::draw`) reads its vertices at the submission: a streamed
//! buffer's only where a pipeline got no rectangle stage and its vertex
//! buffer is a piece (the pieces' line counts those reads). A deferred
//! read holds the pieces lock from checking the recorded identity through
//! copying the vertices. A released or reissued piece leaves the rectangles
//! zeroed and counted, even if its old system copy is still readable.
//! This deliberately suppresses stale geometry where the console could
//! read the next owner's bytes after reuse.
//! A read-back's rows (`crate::host` `read_backs`) are written to the
//! address of the title's buffer object, which for a streamed buffer is
//! its piece's and no memory at all (`crate::pieces`).
//!
//! **The shapes.** As the title's pager hands them out:
//! - A chunk of over 61441 bytes gets a block of its own: 64 KiB pages, a
//!   power of two of them, aligned to the block's size, from a buddy
//!   allocator over the arena's pages ([`Buddy`]); the lowest free address
//!   that fits is taken.
//! - A smaller chunk gets 4 KiB slots in a small page (one 64 KiB page of 16
//!   slots); a chunk of the CPU (a resource map's virtual chunk) and one of
//!   the GPU (a physical chunk) never share a page. The first run of free
//!   slots that fits is taken, in the lowest page that has one.
//! - A map with a page count (`small_pages`, the trim of its last virtual
//!   chunk) gives back all of that chunk but its first slots: its page
//!   becomes a small page whose first `small_pages` slots stay handed out.
//!
//! **The budget.** The title's counter `g_mem_stream_pool_used` is kept as
//! the title's pager keeps it, under the title's own lock
//! (`g_xmem_pager_lock`, through the title's lock functions): a block adds
//! its chunk's size rounded to 64 KiB at the map's success, a new small
//! page adds 64 KiB, a small page emptied takes it back. A map whose
//! estimate does not fit under `g_mem_stream_pool_budget` is refused and
//! sets `g_mem_stream_starved`; a new small page is refused when the
//! counter stands at the budget. The peak is kept. This module keeps its
//! own count from what it holds, for the frame line beside the title's.
//!
//! **The GPU side.** Nothing of the arena is on the card: a buffer whose
//! memory lies in it has a piece of the layer's buffers (`crate::pieces`),
//! made from its bytes there and released when the memory comes back here
//! (a block, a small page's slots), and the ray-tracing structures named
//! in that memory end with it (`crate::rt::released`). Mip levels hold no
//! range of the arena: they are held under handles (`crate::mips`). A
//! loaded texture's bytes come with its chunk and go to the card under a
//! handle at the place; the pages that hold nothing else stay handed out
//! and committed, their content given up (`crate::streamed::placed`). Where
//! the title's pager would have unmapped pages of window B, the texture
//! events hear it (`crate::texevents::unmapped`).
//!
//! **Reads in flight.** The title's pager counts a block's users: a storage
//! read into a block holds it from its enqueue to its batch's poll, so a
//! block released meanwhile is not handed out again until the read is done.
//! Here a block or an emptied small page that a read the layer serves still
//! writes ([`install`]'s question, answered by the storage queue) rests
//! until it does not, and is looked at again before the next block is taken.
//! The title's count leaves at the release, as the title's does.
//!
//! **Checks.** A wrong hand-out corrupts memory silently. Every hand-out is
//! taken from free space only, so two live ones cannot overlap; every
//! release is checked against what is live there (a block of that shape, or
//! slots all handed out), and one that does not match is refused and said
//! loudly ([`breach`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

/// The pager's page and a small page's slot.
pub const PAGE: usize = 64 << 10;
const SLOT: usize = 4 << 10;
/// The smallest chunk that gets a block of its own (the title's
/// `xmem_pager_alloc_resource_map`: a chunk of 0 to 61441 bytes gets slots).
const BIG: u64 = 61442;
/// Orders of the buddy allocator: blocks of 1 to 2^MAX_ORDER pages.
const MAX_ORDER: usize = 20;

/// Maximum committed bytes retained in the per-order warm LIFO pool under healthy commit headroom.
const WARM_CAP_NORMAL: u64 = 512 << 20;
/// Reduced warm pool cap when system commit headroom drops below [`HEADROOM_LOW`].
const WARM_CAP_LOW: u64 = 128 << 20;
/// Warm pool cap when system commit headroom drops below [`HEADROOM_CRITICAL`].
const WARM_CAP_CRITICAL: u64 = 0;
const HEADROOM_LOW: u64 = 6 << 30;
const HEADROOM_CRITICAL: u64 = 3 << 30;
const HEADROOM_REFRESH: Duration = Duration::from_millis(250);

static ARENA_GEN: AtomicU64 = AtomicU64::new(0);
static ARENA_LIFECYCLE: Mutex<()> = Mutex::new(());
static ACTIVE_DECOMMITS: AtomicUsize = AtomicUsize::new(0);
static DECOMMIT_WAIT: Mutex<()> = Mutex::new(());
static DECOMMIT_CV: Condvar = Condvar::new();
static WARM_CAP_CACHE: Mutex<Option<WarmCapCache>> = Mutex::new(None);
static LAST_WARM_CAP: AtomicU64 = AtomicU64::new(WARM_CAP_NORMAL);
const MAX_RECLAIM_RETRIES: usize = 2;

#[cfg(test)]
const TEST_HEADROOM_LIVE: u64 = u64::MAX;
#[cfg(test)]
const TEST_HEADROOM_NONE: u64 = u64::MAX - 1;
#[cfg(test)]
static TEST_HEADROOM: AtomicU64 = AtomicU64::new(TEST_HEADROOM_LIVE);

#[derive(Clone, Copy)]
struct WarmCapCache {
    checked: std::time::Instant,
    cap: u64,
}

fn warm_cap_for_headroom(headroom: Option<u64>) -> u64 {
    match headroom {
        None => WARM_CAP_NORMAL,
        Some(h) if h < HEADROOM_CRITICAL => WARM_CAP_CRITICAL,
        Some(h) if h < HEADROOM_LOW => WARM_CAP_LOW,
        Some(_) => WARM_CAP_NORMAL,
    }
}

fn read_commit_headroom() -> Option<u64> {
    #[cfg(test)]
    {
        let v = TEST_HEADROOM.load(Relaxed);
        if v == TEST_HEADROOM_NONE {
            return None;
        }
        if v != TEST_HEADROOM_LIVE {
            return Some(v);
        }
    }
    larp_core::commit::system_commit_mib().map(|f| f.limit_mib.saturating_sub(f.committed_mib) << 20)
}

/// Samples the warm pool byte cap using a 250 ms cached system commit reading.
/// Must be called outside `STATE` and `Locked`.
fn cached_warm_cap() -> u64 {
    #[cfg(test)]
    if TEST_HEADROOM.load(Relaxed) != TEST_HEADROOM_LIVE {
        return warm_cap_for_headroom(read_commit_headroom());
    }
    let now = std::time::Instant::now();
    if let Ok(guard) = WARM_CAP_CACHE.try_lock() {
        if let Some(c) = *guard
            && now.saturating_duration_since(c.checked) < HEADROOM_REFRESH
        {
            return c.cap;
        }
        drop(guard);
        let cap = warm_cap_for_headroom(read_commit_headroom());
        LAST_WARM_CAP.store(cap, Relaxed);
        if let Ok(mut guard) = WARM_CAP_CACHE.try_lock() {
            *guard = Some(WarmCapCache { checked: now, cap });
        }
        return cap;
    }
    LAST_WARM_CAP.load(Relaxed)
}

const WARM_NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
struct WarmNode {
    page: u32,
    order: u8,
    committed: u32,
    age_prev: u32,
    age_next: u32,
    ord_prev: u32,
    ord_next: u32,
    exact_prev: u32,
    exact_next: u32,
}

#[derive(Clone, Copy, Debug)]
struct PendingDecommit {
    page: u32,
    order: Option<usize>,
    committed: u32,
}

struct DecommitGuard;

impl DecommitGuard {
    fn acquire() -> Self {
        ACTIVE_DECOMMITS.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for DecommitGuard {
    fn drop(&mut self) {
        if ACTIVE_DECOMMITS.fetch_sub(1, Ordering::AcqRel) == 1 {
            let _guard = DECOMMIT_WAIT.lock().unwrap_or_else(|e| e.into_inner());
            DECOMMIT_CV.notify_all();
        }
    }
}

fn wait_pending_decommits() {
    if ACTIVE_DECOMMITS.load(Ordering::Acquire) == 0 {
        return;
    }
    let mut guard = DECOMMIT_WAIT.lock().unwrap_or_else(|e| e.into_inner());
    while ACTIVE_DECOMMITS.load(Ordering::Acquire) != 0 {
        guard = DECOMMIT_CV.wait(guard).unwrap_or_else(|e| e.into_inner());
    }
}

struct PendingBatch {
    base: usize,
    arena_gen: u64,
    items: Vec<PendingDecommit>,
    _guard: DecommitGuard,
}

/// Per-order LIFO pool of committed-but-unused arena blocks with O(1) exact `(order, committed)`
/// lookup and O(1) global oldest eviction.
struct WarmPool {
    nodes: Vec<WarmNode>,
    free_indices: Vec<u32>,
    age_head: u32,
    age_tail: u32,
    by_order: [u32; MAX_ORDER + 1],
    by_exact: HashMap<(u8, u32), u32>,
    bytes: u64,
    len: usize,
}

impl WarmPool {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            free_indices: Vec::new(),
            age_head: WARM_NONE,
            age_tail: WARM_NONE,
            by_order: [WARM_NONE; MAX_ORDER + 1],
            by_exact: HashMap::new(),
            bytes: 0,
            len: 0,
        }
    }

    fn bytes(&self) -> u64 {
        self.bytes
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn push(&mut self, page: u32, order: usize, committed: u32) -> bool {
        let Some(order_u8) = u8::try_from(order).ok().filter(|_| order <= MAX_ORDER) else {
            return false;
        };
        if committed == 0 || committed > (1u32 << order) {
            return false;
        }
        let reused = self.free_indices.pop();
        let idx = match reused {
            Some(idx) => idx,
            None => {
                let Some(idx) =
                    u32::try_from(self.nodes.len()).ok().filter(|&i| i != WARM_NONE)
                else {
                    return false;
                };
                idx
            }
        };

        let age_prev = self.age_tail;
        if age_prev != WARM_NONE {
            self.nodes[age_prev as usize].age_next = idx;
        } else {
            self.age_head = idx;
        }
        self.age_tail = idx;

        let ord_prev = self.by_order[order];
        if ord_prev != WARM_NONE {
            self.nodes[ord_prev as usize].ord_next = idx;
        }
        self.by_order[order] = idx;

        let exact_prev = if order > 0 {
            let prev = self.by_exact.insert((order_u8, committed), idx).unwrap_or(WARM_NONE);
            if prev != WARM_NONE {
                self.nodes[prev as usize].exact_next = idx;
            }
            prev
        } else {
            WARM_NONE
        };

        let node = WarmNode {
            page,
            order: order_u8,
            committed,
            age_prev,
            age_next: WARM_NONE,
            ord_prev,
            ord_next: WARM_NONE,
            exact_prev,
            exact_next: WARM_NONE,
        };
        if reused.is_some() {
            self.nodes[idx as usize] = node;
        } else {
            self.nodes.push(node);
        }

        let block_bytes = u64::from(committed).saturating_mul(PAGE as u64);
        self.bytes = self.bytes.saturating_add(block_bytes);
        self.len += 1;
        true
    }

    fn unlink(&mut self, idx: u32) -> (u32, usize, u32) {
        let node = self.nodes[idx as usize];
        let order = usize::from(node.order);

        if node.age_prev != WARM_NONE {
            self.nodes[node.age_prev as usize].age_next = node.age_next;
        } else {
            self.age_head = node.age_next;
        }
        if node.age_next != WARM_NONE {
            self.nodes[node.age_next as usize].age_prev = node.age_prev;
        } else {
            self.age_tail = node.age_prev;
        }

        if node.ord_prev != WARM_NONE {
            self.nodes[node.ord_prev as usize].ord_next = node.ord_next;
        }
        if node.ord_next != WARM_NONE {
            self.nodes[node.ord_next as usize].ord_prev = node.ord_prev;
        } else {
            self.by_order[order] = node.ord_prev;
        }

        if node.order > 0 {
            if node.exact_prev != WARM_NONE {
                self.nodes[node.exact_prev as usize].exact_next = node.exact_next;
            }
            if node.exact_next != WARM_NONE {
                self.nodes[node.exact_next as usize].exact_prev = node.exact_prev;
            } else if node.exact_prev != WARM_NONE {
                if let Some(tail) = self.by_exact.get_mut(&(node.order, node.committed)) {
                    *tail = node.exact_prev;
                }
            } else {
                self.by_exact.remove(&(node.order, node.committed));
            }
        }

        let slot = &mut self.nodes[idx as usize];
        slot.age_prev = WARM_NONE;
        slot.age_next = WARM_NONE;
        slot.ord_prev = WARM_NONE;
        slot.ord_next = WARM_NONE;
        slot.exact_prev = WARM_NONE;
        slot.exact_next = WARM_NONE;
        self.free_indices.push(idx);
        self.len -= 1;
        let bytes = u64::from(node.committed).saturating_mul(PAGE as u64);
        self.bytes = self.bytes.saturating_sub(bytes);
        (node.page, order, node.committed)
    }

    /// Pops the newest exact `(order, needed_committed)` warm block in O(1), or falls back to
    /// the newest warm block in `order` when no exact match is present.
    fn pop_for(&mut self, order: usize, needed_committed: u32) -> Option<(u32, u32)> {
        let top = *self.by_order.get(order)?;
        if top == WARM_NONE {
            return None;
        }
        let chosen = if self.nodes[top as usize].committed == needed_committed {
            top
        } else if order > 0 {
            self.by_exact
                .get(&(order as u8, needed_committed))
                .copied()
                .unwrap_or(top)
        } else {
            top
        };
        let (page, _, committed) = self.unlink(chosen);
        Some((page, committed))
    }

    fn evict_oldest(&mut self, pending: &mut Vec<PendingDecommit>) -> bool {
        if self.age_head == WARM_NONE {
            return false;
        }
        let (page, order, committed) = self.unlink(self.age_head);
        pending.push(PendingDecommit {
            page,
            order: Some(order),
            committed,
        });
        add(WARM_EVICTED, 1);
        true
    }

    fn evict_over(&mut self, cap: u64, pending: &mut Vec<PendingDecommit>) {
        while self.bytes > cap {
            if !self.evict_oldest(pending) {
                break;
            }
        }
    }

    fn drain_all(&mut self, pending: &mut Vec<PendingDecommit>) -> u64 {
        let mut drained = 0u64;
        let mut cur = self.age_head;
        while cur != WARM_NONE {
            let node = self.nodes[cur as usize];
            pending.push(PendingDecommit {
                page: node.page,
                order: Some(usize::from(node.order)),
                committed: node.committed,
            });
            drained += 1;
            cur = node.age_next;
        }
        self.nodes.clear();
        self.free_indices.clear();
        self.age_head = WARM_NONE;
        self.age_tail = WARM_NONE;
        self.by_order.fill(WARM_NONE);
        self.by_exact.clear();
        self.bytes = 0;
        self.len = 0;
        drained
    }

    #[cfg(test)]
    fn assert_invariants(&self) {
        assert_eq!(self.len + self.free_indices.len(), self.nodes.len());
        let mut is_free = vec![false; self.nodes.len()];
        for &idx in &self.free_indices {
            let i = idx as usize;
            assert!(i < self.nodes.len(), "free index {idx} out of bounds");
            assert!(!is_free[i], "duplicate free index {idx}");
            is_free[i] = true;
            let n = self.nodes[i];
            assert_eq!(n.age_prev, WARM_NONE);
            assert_eq!(n.age_next, WARM_NONE);
            assert_eq!(n.ord_prev, WARM_NONE);
            assert_eq!(n.ord_next, WARM_NONE);
            assert_eq!(n.exact_prev, WARM_NONE);
            assert_eq!(n.exact_next, WARM_NONE);
        }

        let mut age_rank = vec![usize::MAX; self.nodes.len()];
        let mut age_order = Vec::with_capacity(self.len);
        let mut sum_bytes = 0u64;
        if self.len == 0 {
            assert_eq!(self.age_head, WARM_NONE);
            assert_eq!(self.age_tail, WARM_NONE);
            assert_eq!(self.bytes, 0);
        } else {
            assert_ne!(self.age_head, WARM_NONE);
            assert_ne!(self.age_tail, WARM_NONE);
            let mut cur = self.age_head;
            let mut prev = WARM_NONE;
            while cur != WARM_NONE {
                assert!(age_order.len() < self.nodes.len(), "cycle in age list");
                let i = cur as usize;
                assert!(!is_free[i], "freed node {cur} in age list");
                assert_eq!(age_rank[i], usize::MAX, "duplicate node {cur} in age list");
                let n = self.nodes[i];
                assert_eq!(n.age_prev, prev);
                assert!(usize::from(n.order) <= MAX_ORDER);
                assert!(n.committed > 0 && n.committed <= (1u32 << n.order));
                if n.order == 0 {
                    assert_eq!(n.exact_prev, WARM_NONE);
                    assert_eq!(n.exact_next, WARM_NONE);
                }
                age_rank[i] = age_order.len();
                age_order.push(cur);
                sum_bytes += u64::from(n.committed) * PAGE as u64;
                prev = cur;
                cur = n.age_next;
            }
            assert_eq!(prev, self.age_tail);
        }
        assert_eq!(age_order.len(), self.len);
        assert_eq!(sum_bytes, self.bytes);

        let mut back_cur = self.age_tail;
        for &expected in age_order.iter().rev() {
            assert_eq!(back_cur, expected);
            back_cur = self.nodes[back_cur as usize].age_prev;
        }
        assert_eq!(back_cur, WARM_NONE);

        let mut visited_ord = vec![false; self.nodes.len()];
        let mut ord_count = 0usize;
        for (order, &tail) in self.by_order.iter().enumerate() {
            if tail == WARM_NONE {
                continue;
            }
            assert_eq!(self.nodes[tail as usize].ord_next, WARM_NONE);
            let mut rev_nodes = Vec::new();
            let mut cur = tail;
            let mut next = WARM_NONE;
            while cur != WARM_NONE {
                assert!(rev_nodes.len() < self.nodes.len(), "cycle in ord list {order}");
                let i = cur as usize;
                assert!(!is_free[i]);
                assert!(!visited_ord[i]);
                visited_ord[i] = true;
                let n = self.nodes[i];
                assert_eq!(usize::from(n.order), order);
                assert_eq!(n.ord_next, next);
                rev_nodes.push(cur);
                next = cur;
                cur = n.ord_prev;
            }
            let mut prev_rank = None;
            let mut fwd_cur = *rev_nodes.last().unwrap();
            for &expected in rev_nodes.iter().rev() {
                assert_eq!(fwd_cur, expected);
                let rank = age_rank[fwd_cur as usize];
                if let Some(pr) = prev_rank {
                    assert!(pr < rank, "ord list {order} out of LIFO/age order");
                }
                prev_rank = Some(rank);
                fwd_cur = self.nodes[fwd_cur as usize].ord_next;
            }
            assert_eq!(fwd_cur, WARM_NONE);
            ord_count += rev_nodes.len();
        }
        assert_eq!(ord_count, self.len);

        let mut expected_exact: HashMap<(u8, u32), usize> = HashMap::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if !is_free[i] && n.order > 0 {
                *expected_exact.entry((n.order, n.committed)).or_insert(0) += 1;
            }
        }
        assert_eq!(self.by_exact.len(), expected_exact.len());
        let mut visited_exact = vec![false; self.nodes.len()];
        for (&(k_order, k_committed), &tail) in &self.by_exact {
            assert!(k_order > 0 && usize::from(k_order) <= MAX_ORDER);
            assert_ne!(tail, WARM_NONE);
            assert_eq!(self.nodes[tail as usize].exact_next, WARM_NONE);
            let mut rev_nodes = Vec::new();
            let mut cur = tail;
            let mut next = WARM_NONE;
            while cur != WARM_NONE {
                assert!(rev_nodes.len() < self.nodes.len(), "cycle in exact list");
                let i = cur as usize;
                assert!(!is_free[i]);
                assert!(!visited_exact[i]);
                visited_exact[i] = true;
                let n = self.nodes[i];
                assert_eq!(n.order, k_order);
                assert_eq!(n.committed, k_committed);
                assert_eq!(n.exact_next, next);
                rev_nodes.push(cur);
                next = cur;
                cur = n.exact_prev;
            }
            let mut prev_rank = None;
            let mut fwd_cur = *rev_nodes.last().unwrap();
            for &expected in rev_nodes.iter().rev() {
                assert_eq!(fwd_cur, expected);
                let rank = age_rank[fwd_cur as usize];
                if let Some(pr) = prev_rank {
                    assert!(pr < rank, "exact list out of LIFO/age order");
                }
                prev_rank = Some(rank);
                fwd_cur = self.nodes[fwd_cur as usize].exact_next;
            }
            assert_eq!(fwd_cur, WARM_NONE);
            assert_eq!(expected_exact.get(&(k_order, k_committed)), Some(&rev_nodes.len()));
        }
        for (i, n) in self.nodes.iter().enumerate() {
            assert_eq!(visited_exact[i], !is_free[i] && n.order > 0);
        }
    }
}

/// Decommits pending blocks outside both `STATE` and `Locked`, then briefly locks `STATE` to
/// return buddy-owned blocks if the same arena generation is still open. Keeping `_guard` alive
/// until all `VirtualFree` calls finish blocks `clear_arena`/`open` from reusing the range.
fn finish_decommits(batch: Option<PendingBatch>) {
    let Some(batch) = batch else {
        return;
    };
    if batch.items.is_empty() {
        return;
    }
    let mut needs_buddy = false;
    for item in &batch.items {
        State::decommit_at(batch.base, item.page, item.committed);
        needs_buddy |= item.order.is_some();
    }
    if needs_buddy {
        let mut g = state();
        if let Some(st) = g
            .as_mut()
            .filter(|s| s.arena_gen == batch.arena_gen && s.base == batch.base)
        {
            for item in &batch.items {
                if let Some(order) = item.order {
                    st.buddy.give(item.page, order);
                }
            }
        }
    }
    drop(batch);
}

/// Where the title keeps what the allocator works with: offsets resolved to
/// addresses in its image.
#[derive(Clone, Copy, Debug)]
pub struct Title {
    /// `g_xmem_pager_lock` and the title's functions that take and give
    /// it (`fn(&lock)`).
    pub lock: usize,
    pub lock_fn: usize,
    pub unlock_fn: usize,
    /// `g_mem_stream_pool_used`, `g_mem_stream_pool_budget` (eight bytes
    /// each), `g_mem_stream_starved` (a byte) and the peak of the used
    /// count (eight bytes).
    pub used: usize,
    pub budget: usize,
    pub starved: usize,
    pub peak: usize,
    /// `g_mem_stream_category_budgets`: [`CATEGORIES`] budgets of eight
    /// bytes each.
    pub categories: usize,
}

/// The title's streaming categories, each with a budget of its own.
const CATEGORIES: usize = 10;

/// Where the title keeps the allocator's lock and counters ([`install`]).
static TITLE: OnceLock<Title> = OnceLock::new();
/// The pool budget the launch asked for, in bytes; 0 for the title's own
/// ([`install`], [`lower_budget`]).
static ASKED: AtomicU64 = AtomicU64::new(0);
/// Whether a storage read the layer serves, not finished, writes `[at, at +
/// len)` (`larp_hle` dstorage `destination_in_flight`).
static IN_FLIGHT: OnceLock<fn(usize, usize) -> bool> = OnceLock::new();
/// The arena's start and length, from [`open`].
static ARENA: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
/// The length of the reservation [`open`] was given, which the title is told as its windows'
/// size (the arena is its whole 64 KiB pages).
static RESERVED: AtomicUsize = AtomicUsize::new(0);

/// Whether any of `[at, at + len)` lies in the address range of streamed memory: the
/// reservation published as the pager's windows, `[base, base + its size)` as the title tests
/// an address against them (false before [`open`]). No buffer of `crate::rt` that holds
/// ray-tracing structures has a card range that meets it, so a structure's card address is
/// never a prebuilt structure's title address, nor an address the title would rebase as one
/// of its windows'.
pub(crate) fn meets_window(at: u64, len: u64) -> bool {
    // Acquire pairs with the Release stores in `open` and `clear_arena` so `ARENA[0]` is visible.
    let size = RESERVED.load(Ordering::Acquire) as u64;
    let base = ARENA[0].load(Relaxed) as u64;
    let Some(end) = base.checked_add(size) else {
        return false;
    };
    size != 0 && at < end && base < at.saturating_add(len.max(1))
}

/// Whether `[at, at + len)` lies in the arena (none before [`open`]).
pub(crate) fn in_arena(at: usize, len: usize) -> bool {
    // Acquire pairs with the Release stores in `open` and `clear_arena` so `ARENA[0]` is visible.
    let size = ARENA[1].load(Ordering::Acquire);
    let base = ARENA[0].load(Relaxed);
    let Some(end) = base.checked_add(size) else {
        return false;
    };
    size != 0 && at >= base && at.checked_add(len).is_some_and(|range_end| range_end <= end)
}

/// The front end replaced the pager's entry points; `title` is where the
/// title keeps its lock and counters, `in_flight` whether a storage read
/// still writes a range, `budget` the pool budget the launch asked for in
/// place of the title's ([`lower_budget`]). Call before the title runs.
pub fn install(title: Title, in_flight: fn(usize, usize) -> bool, budget: Option<u64>) {
    let _ = TITLE.set(title);
    let _ = IN_FLIGHT.set(in_flight);
    ASKED.store(budget.unwrap_or(0), Relaxed);
}

/// Where the title's pool budget came from: [`BUDGET_TITLES`] until
/// [`lower_budget`] lowers it.
static BUDGET_FROM: AtomicU8 = AtomicU8::new(BUDGET_TITLES);
const BUDGET_TITLES: u8 = 0;
const BUDGET_ASKED: u8 = 1;

/// [`BUDGET_FROM`] in words, for the refusal line.
fn budget_from(from: u8) -> &'static str {
    match from {
        BUDGET_ASKED => "asked for at launch",
        _ => "the title's own",
    }
}

/// The budget the launch asked for (`larp run --stream-budget`) takes
/// the place of the title's, with the category budgets lowered in its
/// ratio.
///
/// The title's budgets are constants its graphics init sets by the console
/// it sees (`xmem_set_stream_budgets`: the pool's and one for each
/// category), sized for a console's memory; it asks the system nothing.
/// The card's memory the layer takes for streamed textures and buffers
/// follows what the title streams, so a card with less memory than the
/// console needs the title to stream less, and the budgets are the title's
/// own means for that: its fit lowers the level caps of the lowest
/// priority owners of a category that is over its budget, and a hand-out
/// past the pool's is refused. Lowering the pool's alone would refuse
/// loads without telling the fit what to thin, hence the categories.
///
/// Called from [`open`]: the title's init calls the pager's init right
/// after it has set the budgets and has read the pool's for nothing but
/// that call's arguments, and no hand-out comes before it. A budget is a
/// multiple of 64 KiB, as the title counts its use (a small page is
/// refused where the use equals the budget). Only lower: one at or above
/// the title's leaves the title's.
fn lower_budget() {
    let asked = ASKED.load(Relaxed) & !0xFFFF;
    if asked == 0 {
        return;
    }
    let t = title();
    // SAFETY: the title's pool budget, eight bytes in its mapped image.
    let own = unsafe { (t.budget as *const u64).read_volatile() };
    if own == 0 || asked >= own {
        tracing::warn!(
            asked_mb = asked >> 20,
            title_mb = own >> 20,
            "streamed memory: the budget asked for (--stream-budget) is not below the title's, which stays"
        );
        return;
    }
    let mut categories = [[0u64; 2]; CATEGORIES];
    for (i, c) in categories.iter_mut().enumerate() {
        let at = (t.categories + i * 8) as *mut u64;
        // SAFETY: the title's ten budgets, eight bytes each, in its mapped
        // image; its init thread is in the pager's init and nothing reads
        // them before a hand-out.
        unsafe {
            c[0] = at.read_volatile();
            c[1] = ((u128::from(c[0]) * u128::from(asked) / u128::from(own)) as u64) & !0xFFFF;
            at.write_volatile(c[1]);
        }
    }
    // SAFETY: the title's pool budget, as above.
    unsafe { (t.budget as *mut u64).write_volatile(asked) };
    BUDGET_FROM.store(BUDGET_ASKED, Relaxed);
    let mb = |i: usize| categories.iter().map(|c| format!("{:.1}", c[i] as f64 / 1048576.0)).collect::<Vec<_>>().join(", ");
    tracing::info!(
        "streamed memory: the title's pool budget lowered from {} MB to {} MB (--stream-budget), its category budgets from {} MB to {} MB",
        own >> 20,
        asked >> 20,
        mb(0),
        mb(1)
    );
}

/// Whole 64 KiB pages for a non-empty arena reservation that fits `u32` page indices.
fn arena_pages(len: usize) -> Option<u32> {
    let pages = u32::try_from(len / PAGE).ok()?;
    (pages > 0).then_some(pages)
}

fn close_current_arena_locked(_lifecycle: &std::sync::MutexGuard<'_, ()>) {
    // Release pairs with Acquire loads of `RESERVED` and `ARENA[1]` in window/arena queries.
    RESERVED.store(0, Ordering::Release);
    ARENA[1].store(0, Ordering::Release);
    ARENA[0].store(0, Relaxed);
    let prev = {
        let mut g = state();
        ARENA_GEN.fetch_add(1, Ordering::AcqRel);
        g.take()
    };
    drop(prev);
    wait_pending_decommits();
}

fn clear_arena() {
    let lifecycle = ARENA_LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner());
    close_current_arena_locked(&lifecycle);
}

/// The arena `[base, base + len)` was reserved (in place of
/// `xmem_pager_init`): hand-outs come from it from now on.
pub fn open(base: usize, len: usize) {
    let Some(pages) = base.checked_add(len).and_then(|_| arena_pages(len)) else {
        tracing::error!(
            base = format_args!("{base:#x}"),
            len = format_args!("{len:#x}"),
            "streamed memory: the pager arena is empty, exceeds the address space, or exceeds the page limit; it stays closed"
        );
        clear_arena();
        return;
    };
    let arena_len = (pages as usize).saturating_mul(PAGE);
    let lifecycle = ARENA_LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner());
    close_current_arena_locked(&lifecycle);
    // Publish `ARENA[0]` before the lengths so Acquire readers of `ARENA[1]` or
    // `RESERVED` see the matching base.
    ARENA[0].store(base, Relaxed);
    ARENA[1].store(arena_len, Ordering::Release);
    RESERVED.store(len, Ordering::Release);
    *state() = Some(State::new(base, pages));
    drop(lifecycle);
    lower_budget();
    tracing::debug!(
        base = format_args!("{base:#x}"),
        len = format_args!("{arena_len:#x}"),
        "streamed memory: the layer's allocator serves the pager's hand-outs from this arena (both of the pager's \
         windows)"
    );
    // A structure buffer made before the range was known may meet it (counted).
    crate::rt::window_opened(base as u64, len as u64);
}

/// The arena of `len` bytes could not be reserved: the pager's windows
/// stay unset (said).
pub fn not_reserved(len: usize) {
    clear_arena();
    tracing::error!(
        len = format_args!("{len:#x}"),
        "streamed memory: the arena could not be reserved; the pager's windows stay unset"
    );
}

fn title() -> &'static Title {
    TITLE.get().expect("the allocator is installed before the title runs")
}

/// The title's lock, held while this lives.
struct Locked(&'static Title);

impl Locked {
    fn take() -> Locked {
        let t = title();
        // SAFETY: the title's lock function on its lock, as its pager calls it.
        let lock: extern "system" fn(usize) = unsafe { std::mem::transmute(t.lock_fn) };
        lock(t.lock);
        Locked(t)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // SAFETY: as above.
        let unlock: extern "system" fn(usize) = unsafe { std::mem::transmute(self.0.unlock_fn) };
        unlock(self.0.lock);
    }
}

impl Locked {
    fn used(&self) -> u64 {
        // SAFETY: the title's counter, eight bytes in its image; written
        // under the lock this holds.
        unsafe { (self.0.used as *const u64).read_volatile() }
    }
    fn set_used(&self, v: u64) {
        // SAFETY: as above.
        unsafe { (self.0.used as *mut u64).write_volatile(v) }
    }
    fn budget(&self) -> u64 {
        // SAFETY: as above.
        unsafe { (self.0.budget as *const u64).read_volatile() }
    }
    fn starve(&self) {
        // SAFETY: the title's flag, a byte in its image.
        unsafe { (self.0.starved as *mut u8).write_volatile(1) }
    }
    fn peak(&self) {
        let used = self.used();
        // SAFETY: the title's peak, eight bytes in its image.
        unsafe {
            let peak = self.0.peak as *mut u64;
            if peak.read_volatile() < used {
                peak.write_volatile(used);
            }
        }
    }
}

/// What a block was handed out for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// A resource map's virtual chunk: the CPU's.
    Cpu,
    /// A physical chunk: the GPU's.
    Gpu,
}

#[derive(Clone, Copy, Debug)]
struct Block {
    order: u8,
    kind: Kind,
    /// Its first pages that are committed: its chunk's.
    committed: u32,
}

/// A small page: whether it holds GPU chunks, and which of its 16 slots are
/// handed out.
#[derive(Clone, Copy, Debug)]
struct Small {
    gpu: bool,
    used: u16,
}

/// The longest run of free slots in a small page's bitmap: its start and
/// length.
fn longest_free(used: u16) -> (u32, u32) {
    let (mut best, mut at, mut run) = ((0, 0), 0, 0);
    for slot in 0..16 {
        if used >> slot & 1 == 0 {
            if run == 0 {
                at = slot;
            }
            run += 1;
            if run > best.1 {
                best = (at, run);
            }
        } else {
            run = 0;
        }
    }
    best
}

/// The first run of `n` free slots in a small page's bitmap.
fn first_fit(used: u16, n: u32) -> Option<u32> {
    let mask = ((1u32 << n) - 1) as u16;
    (0..=16 - n).find(|&slot| used & (mask << slot) == 0)
}

/// The buddy allocator over the arena's pages: free blocks by order, each
/// at a page aligned to its size.
struct Buddy {
    free: Vec<BTreeSet<u32>>,
}

impl Buddy {
    fn new(pages: u32) -> Buddy {
        let mut free = vec![BTreeSet::new(); MAX_ORDER + 1];
        let mut at = 0u32;
        while at < pages {
            let order = (0..=MAX_ORDER as u32)
                .rev()
                .find(|&k| at % (1 << k) == 0 && at as u64 + (1u64 << k) <= pages as u64)
                .unwrap_or(0);
            free[order as usize].insert(at);
            at += 1 << order;
        }
        Buddy { free }
    }

    /// A block of 2^`order` pages: the lowest free one that fits.
    fn take(&mut self, order: usize) -> Option<u32> {
        if order > MAX_ORDER {
            return None;
        }
        let (mut k, at) =
            (order..=MAX_ORDER).filter_map(|k| Some((k, *self.free[k].first()?))).min_by_key(|&(_, at)| at)?;
        self.free[k].remove(&at);
        while k > order {
            k -= 1;
            self.free[k].insert(at + (1 << k));
        }
        Some(at)
    }

    fn give(&mut self, mut at: u32, mut order: usize) {
        if order > MAX_ORDER {
            return;
        }
        while order < MAX_ORDER {
            let buddy = at ^ (1 << order);
            if !self.free[order].remove(&buddy) {
                break;
            }
            at = at.min(buddy);
            order += 1;
        }
        self.free[order].insert(at);
    }
}

/// The order of the block for `bytes`: the power of two of pages that holds
/// them (`MAX_ORDER + 1` when it exceeds `MAX_ORDER`).
fn order_for(bytes: u64) -> usize {
    let pages = bytes.div_ceil(PAGE as u64).max(1);
    pages
        .checked_next_power_of_two()
        .map_or(MAX_ORDER + 1, |p| (p.trailing_zeros() as usize).min(MAX_ORDER + 1))
}

/// Rounds `bytes` up to a 64 KiB multiple, or `None` on `u64` overflow.
fn round64k_checked(bytes: u64) -> Option<u64> {
    bytes.checked_add(0xFFFF).map(|n| n & !0xFFFF)
}

fn round64k(bytes: u64) -> u64 {
    round64k_checked(bytes).unwrap_or(!0xFFFF)
}

struct State {
    arena_gen: u64,
    base: usize,
    pages: u32,
    buddy: Buddy,
    /// Live blocks by first page.
    blocks: BTreeMap<u32, Block>,
    /// Small pages by page, and per class (CPU 0, GPU 1) and longest free
    /// run (1 to 16) the pages that have it.
    small: BTreeMap<u32, Small>,
    runs: [[BTreeSet<u32>; 17]; 2],
    /// Blocks given back while a storage read still wrote them (first
    /// page, order and committed pages): free again once it does not
    /// ([`State::settle`]).
    resting: Vec<(u32, usize, u32)>,
    /// Per-order LIFO cache of committed-but-unused blocks kept warm against
    /// VirtualAlloc/VirtualFree churn under [`cached_warm_cap`].
    warm: WarmPool,
    /// Blocks evicted from warm/resting waiting for [`finish_decommits`] outside locks.
    pending_decommits: Vec<PendingDecommit>,
    /// What is handed out, by the allocator's own count: blocks of chunks
    /// (their chunks' bytes rounded to 64 KiB), small pages (64 KiB each).
    counted: u64,
}

/// Settles resting blocks in place, keeping the vector's allocation for later waits.
fn settle_resting(
    resting: &mut Vec<(u32, usize, u32)>,
    mut written: impl FnMut(u32, usize) -> bool,
    mut release: impl FnMut(u32, usize, u32),
) {
    let mut i = 0;
    while i < resting.len() {
        let (page, order, committed) = resting[i];
        if written(page, order) {
            i += 1;
        } else {
            // Resting ranges are independent; their order does not affect release.
            resting.swap_remove(i);
            release(page, order, committed);
        }
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drop for State {
    fn drop(&mut self) {
        self.warm.drain_all(&mut self.pending_decommits);
        for item in self.pending_decommits.drain(..) {
            Self::decommit_at(self.base, item.page, item.committed);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TakePage {
    Page { page: u32, from_warm: bool },
    NeedReclaim,
    Refused(Refusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AllocOutcome {
    Addr { addr: usize, from_warm: bool },
    NeedReclaim,
    Refused(Refusal),
}

impl State {
    fn new(base: usize, pages: u32) -> State {
        let arena_gen = ARENA_GEN.fetch_add(1, Relaxed).saturating_add(1);
        State {
            arena_gen,
            base,
            pages,
            buddy: Buddy::new(pages),
            blocks: BTreeMap::new(),
            small: BTreeMap::new(),
            runs: std::array::from_fn(|_| std::array::from_fn(|_| BTreeSet::new())),
            resting: Vec::new(),
            warm: WarmPool::new(),
            pending_decommits: Vec::new(),
            counted: 0,
        }
    }

    fn take_pending(&mut self) -> Option<PendingBatch> {
        if self.pending_decommits.is_empty() {
            return None;
        }
        Some(PendingBatch {
            base: self.base,
            arena_gen: self.arena_gen,
            items: std::mem::take(&mut self.pending_decommits),
            _guard: DecommitGuard::acquire(),
        })
    }

    fn drain_warm_to_pending(&mut self) {
        let drained = self.warm.drain_all(&mut self.pending_decommits);
        if drained > 0 {
            add(WARM_EVICTED, drained);
        }
    }

    /// Re-absorbs a queued out-of-lock shrinking tail trim belonging to `(page, order, committed)`
    /// when a failing map rolls back within the same `STATE` lock acquisition.
    fn absorb_pending_tail(&mut self, page: u32, order: usize, committed: u32) -> u32 {
        let Some(tail_start) = page.checked_add(committed) else {
            return committed;
        };
        let block_end = page.saturating_add(1u32 << order);
        let Some(idx) = self.pending_decommits.iter().position(|item| {
            item.order.is_none()
                && item.page == tail_start
                && item.page.checked_add(item.committed).is_some_and(|end| end <= block_end)
        }) else {
            return committed;
        };
        let tail = self.pending_decommits.swap_remove(idx);
        committed.saturating_add(tail.committed)
    }

    fn release_or_stage(&mut self, page: u32, order: usize, committed: u32, warm_cap: u64) {
        if committed == 0 {
            self.buddy.give(page, order);
            return;
        }
        self.warm.evict_over(warm_cap, &mut self.pending_decommits);
        let block_bytes = u64::from(committed).saturating_mul(PAGE as u64);
        if warm_cap == 0 || block_bytes > warm_cap {
            self.pending_decommits.push(PendingDecommit {
                page,
                order: Some(order),
                committed,
            });
            return;
        }
        while self.warm.bytes().saturating_add(block_bytes) > warm_cap {
            if !self.warm.evict_oldest(&mut self.pending_decommits) {
                break;
            }
        }
        if !self.warm.push(page, order, committed) {
            self.pending_decommits.push(PendingDecommit {
                page,
                order: Some(order),
                committed,
            });
        }
    }

    fn address(&self, page: u32) -> usize {
        self.base.saturating_add((page as usize).saturating_mul(PAGE))
    }

    /// The arena page of `address`, if it lies in the arena.
    fn page_of(&self, address: usize) -> Option<u32> {
        let off = address.checked_sub(self.base)?;
        let page = u32::try_from(off / PAGE).ok()?;
        (page < self.pages).then_some(page)
    }

    /// Whether a storage read still writes the block of 2^`order` pages at
    /// `page`. Asks the scheduler's destination index with the allocator's
    /// lock held: counted, with its time.
    fn written(&self, page: u32, order: usize) -> bool {
        Self::written_at(self.base, page, order)
    }

    fn written_at(base: usize, page: u32, order: usize) -> bool {
        let Some(f) = IN_FLIGHT.get() else { return false };
        let started = std::time::Instant::now();
        let at = base.saturating_add((page as usize).saturating_mul(PAGE));
        let len = u32::try_from(order).ok().and_then(|o| PAGE.checked_shl(o)).unwrap_or(usize::MAX);
        let written = f(at, len);
        add(IN_FLIGHT_ASKS, 1);
        add(IN_FLIGHT_NS, started.elapsed().as_nanos() as u64);
        written
    }

    /// A block nothing holds any more, its first `committed` pages
    /// committed, enters the bounded warm pool (or deferred decommit list if
    /// over cap) unless a storage read still writes it: then it rests as it is.
    fn give_with_cap(&mut self, page: u32, order: usize, committed: u32, warm_cap: u64) {
        if self.written(page, order) {
            self.resting.push((page, order, committed));
            add(RESTED, 1);
        } else {
            self.release_or_stage(page, order, committed, warm_cap);
        }
    }

    /// Settles completed resting blocks without evicting existing warm entries before
    /// [`take_pages`] checks `warm.pop_for(needed_order, ...)`.
    fn settle_for_take(&mut self, needed_order: usize, warm_cap: u64) {
        let base = self.base;
        let mut ready = Vec::new();
        settle_resting(
            &mut self.resting,
            |page, order| Self::written_at(base, page, order),
            |page, order, committed| ready.push((page, order, committed)),
        );
        for (page, r_order, committed) in ready {
            if committed == 0 {
                self.buddy.give(page, r_order);
            } else if warm_cap == 0 && r_order != needed_order {
                self.pending_decommits.push(PendingDecommit {
                    page,
                    order: Some(r_order),
                    committed,
                });
            } else if !self.warm.push(page, r_order, committed) {
                self.pending_decommits.push(PendingDecommit {
                    page,
                    order: Some(r_order),
                    committed,
                });
            }
        }
    }

    fn has_reclaimable(&self, prior_warm_used: bool) -> bool {
        prior_warm_used
            || !self.warm.is_empty()
            || self.pending_decommits.iter().any(|p| p.order.is_some())
    }

    fn take_pages(
        &mut self,
        order: usize,
        needed_committed: u32,
        warm_cap: u64,
        allow_reclaim: bool,
        prior_warm_used: bool,
    ) -> TakePage {
        self.settle_for_take(order, warm_cap);
        let popped = self.warm.pop_for(order, needed_committed);
        self.warm.evict_over(warm_cap, &mut self.pending_decommits);
        if let Some((page, had_committed)) = popped {
            add(WARM_HITS, 1);
            if had_committed < needed_committed {
                if let Err(why) = self.commit(page + had_committed, needed_committed - had_committed) {
                    self.pending_decommits.push(PendingDecommit {
                        page,
                        order: Some(order),
                        committed: had_committed,
                    });
                    if why == Refusal::CommitLimit && allow_reclaim && self.has_reclaimable(prior_warm_used) {
                        return TakePage::NeedReclaim;
                    }
                    return TakePage::Refused(why);
                }
            } else if had_committed > needed_committed {
                // Stage trailing pages for out-of-lock VirtualFree before returning from alloc_map.
                self.pending_decommits.push(PendingDecommit {
                    page: page + needed_committed,
                    order: None,
                    committed: had_committed - needed_committed,
                });
            }
            return TakePage::Page { page, from_warm: true };
        }
        add(WARM_MISSES, 1);
        let Some(page) = self.buddy.take(order) else {
            let fits_arena = u32::try_from(order)
                .ok()
                .and_then(|o| 1u32.checked_shl(o))
                .is_some_and(|pages| pages <= self.pages);
            if allow_reclaim && fits_arena && self.has_reclaimable(prior_warm_used) {
                return TakePage::NeedReclaim;
            }
            return TakePage::Refused(Refusal::Room);
        };
        if let Err(why) = self.commit(page, needed_committed) {
            self.buddy.give(page, order);
            if why == Refusal::CommitLimit && allow_reclaim && self.has_reclaimable(prior_warm_used) {
                return TakePage::NeedReclaim;
            }
            return TakePage::Refused(why);
        }
        TakePage::Page { page, from_warm: false }
    }

    /// Commits `pages` pages from `page`, which a hand-out takes from the
    /// free ones (none of them committed); returns why if the host refused.
    fn commit(&self, page: u32, pages: u32) -> Result<(), Refusal> {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_READWRITE, VirtualAlloc};
        let _zone = larp_tracy::zone_fine!("streamed: arena pages committed");
        let started = std::time::Instant::now();
        let Some(len) = (pages as usize).checked_mul(PAGE).filter(|&n| n != 0) else {
            return Err(Refusal::Room);
        };
        let Some(at) = (page as usize).checked_mul(PAGE).and_then(|off| self.base.checked_add(off)) else {
            return Err(Refusal::Room);
        };
        #[cfg(test)]
        if let Some(err) = tests::forced_commit_error() {
            return Err(commit_refused(at, len, &err));
        }
        // SAFETY: inside the arena's reservation, which is ours.
        let done = unsafe { VirtualAlloc(at as *const _, len, MEM_COMMIT, PAGE_READWRITE) };
        add(SYSTEM_NS, started.elapsed().as_nanos() as u64);
        if done.is_null() {
            return Err(commit_refused(at, len, &std::io::Error::last_os_error()));
        }
        add(COMMITS, 1);
        COMMITTED.fetch_add(len as u64, Relaxed);
        Ok(())
    }

    /// The `pages` committed pages from `page`, of a block that goes back
    /// to the free ones, go back to the system. Refused (said): they stay
    /// committed and counted, a later hand-out's commit finds them so, and
    /// the count of committed bytes runs high by them from then on.
    fn decommit_at(base: usize, page: u32, pages: u32) {
        use windows_sys::Win32::System::Memory::{MEM_DECOMMIT, VirtualFree};
        let _zone = larp_tracy::zone_fine!("streamed: arena pages decommitted");
        let started = std::time::Instant::now();
        let Some(len) = (pages as usize).checked_mul(PAGE).filter(|&n| n != 0) else {
            return;
        };
        let Some(at) = (page as usize).checked_mul(PAGE).and_then(|off| base.checked_add(off)) else {
            return;
        };
        // SAFETY: pages of the arena's reservation that nothing is handed
        // out in and no storage read writes (`give`, `settle`).
        let done = unsafe { VirtualFree(at as *mut _, len, MEM_DECOMMIT) } != 0;
        add(SYSTEM_NS, started.elapsed().as_nanos() as u64);
        if !done {
            tracing::error!(
                at = format_args!("{at:#x}"),
                len = format_args!("{len:#x}"),
                error = std::io::Error::last_os_error().to_string(),
                "streamed memory: the host refused to decommit pages of the arena; they stay committed"
            );
            return;
        }
        add(DECOMMITS, 1);
        COMMITTED.fetch_sub(len as u64, Relaxed);
    }

    /// A block that holds `bytes`, handed out as `kind`: it counts `bytes`
    /// (a multiple of 64 KiB).
    fn block_with_cap(
        &mut self,
        bytes: u64,
        kind: Kind,
        warm_cap: u64,
        allow_reclaim: bool,
        prior_warm_used: bool,
    ) -> AllocOutcome {
        if bytes == 0 {
            refuse(Refusal::Room, 0);
            return AllocOutcome::Refused(Refusal::Room);
        }
        let order = order_for(bytes);
        if order > MAX_ORDER {
            refuse(Refusal::Room, round64k(bytes));
            return AllocOutcome::Refused(Refusal::Room);
        }
        let Some(rounded) = round64k_checked(bytes) else {
            refuse(Refusal::Room, round64k(bytes));
            return AllocOutcome::Refused(Refusal::Room);
        };
        let Some(committed) = u32::try_from(rounded / PAGE as u64).ok() else {
            refuse(Refusal::Room, rounded);
            return AllocOutcome::Refused(Refusal::Room);
        };
        let (page, from_warm) =
            match self.take_pages(order, committed, warm_cap, allow_reclaim, prior_warm_used) {
                TakePage::Page { page, from_warm } => (page, from_warm),
                TakePage::NeedReclaim => return AllocOutcome::NeedReclaim,
                TakePage::Refused(why) => {
                    refuse(why, rounded);
                    return AllocOutcome::Refused(why);
                }
            };
        self.blocks.insert(page, Block { order: order as u8, kind, committed });
        self.counted = self.counted.saturating_add(rounded);
        AllocOutcome::Addr { addr: self.address(page), from_warm }
    }

    #[cfg(test)]
    fn block(&mut self, bytes: u64, kind: Kind) -> Result<usize, Refusal> {
        match self.block_with_cap(bytes, kind, WARM_CAP_NORMAL, false, false) {
            AllocOutcome::Addr { addr, .. } => Ok(addr),
            AllocOutcome::NeedReclaim => Err(Refusal::Room),
            AllocOutcome::Refused(why) => Err(why),
        }
    }

    /// Gives back the block at `address` that was handed out as `kind` for
    /// `bytes`: its bytes counted, or None (said) if no such block is live.
    fn unblock_with_cap(
        &mut self,
        address: usize,
        bytes: u64,
        kind: Kind,
        what: &str,
        warm_cap: u64,
    ) -> Option<Block> {
        let page = self.page_of(address).filter(|&p| self.address(p) == address);
        let Some((page, b)) = page.and_then(|p| Some((p, *self.blocks.get(&p)?))) else {
            breach(format_args!("{what}: {address:#x}+{bytes:#x} is no block handed out; nothing is given back"));
            return None;
        };
        if b.kind != kind
            || round64k_checked(bytes).is_none_or(|rounded| rounded == 0 || ((PAGE as u64) << b.order) < rounded)
        {
            breach(format_args!(
                "{what}: {address:#x}+{bytes:#x} does not match the block handed out there ({:?}, {:#x} bytes); \
                 nothing is given back",
                b.kind,
                PAGE << b.order
            ));
            return None;
        }
        // Lock order: pager then pieces. Finish any deferred vertex copy
        // and invalidate its identity before decommitting or reusing the block.
        crate::pieces::released(address, PAGE << b.order);
        self.blocks.remove(&page);
        let full_committed = self.absorb_pending_tail(page, b.order as usize, b.committed);
        self.give_with_cap(page, b.order as usize, full_committed, warm_cap);
        let committed_bytes = u64::from(b.committed).saturating_mul(PAGE as u64);
        self.counted = self.counted.saturating_sub(committed_bytes);
        crate::rt::released(address, PAGE << b.order);
        Some(b)
    }

    fn index(&mut self, page: u32, s: Small, on: bool) {
        let run = if s.used == u16::MAX { 0 } else { longest_free(s.used).1 } as usize;
        if run == 0 {
            return;
        }
        let set = &mut self.runs[usize::from(s.gpu)][run];
        if on {
            set.insert(page);
        } else {
            set.remove(&page);
        }
    }

    fn set_small(&mut self, page: u32, s: Small) {
        if let Some(old) = self.small.insert(page, s) {
            self.index(page, old, false);
        }
        self.index(page, s, true);
    }

    /// `n` slots (1 to 16) in a small page of the class, from an existing
    /// page if one has them; a new page adds 64 KiB to the title's count,
    /// unless it stands at the budget.
    fn slots_with_cap(
        &mut self,
        t: &Locked,
        n: u32,
        gpu: bool,
        blocks: u64,
        warm_cap: u64,
        allow_reclaim: bool,
        prior_warm_used: bool,
    ) -> AllocOutcome {
        if n <= 15 {
            let found = (n as usize..=16)
                .filter_map(|run| self.runs[usize::from(gpu)][run].first().copied())
                .min();
            if let Some(page) = found {
                let mut s = self.small[&page];
                let slot = first_fit(s.used, n).expect("a page indexed by its longest free run has it");
                s.used |= (((1u32 << n) - 1) as u16) << slot;
                self.set_small(page, s);
                return AllocOutcome::Addr {
                    addr: self.address(page) + slot as usize * SLOT,
                    from_warm: false,
                };
            }
        }
        let asked = u64::from(n) * SLOT as u64;
        if blocks.checked_add(PAGE as u64)
            .and_then(|charge| t.used().checked_add(charge))
            .is_none_or(|next| next > t.budget())
        {
            refuse(Refusal::Budget, asked);
            return AllocOutcome::Refused(Refusal::Budget);
        }
        let (page, from_warm) =
            match self.take_pages(0, 1, warm_cap, allow_reclaim, prior_warm_used) {
                TakePage::Page { page, from_warm } => (page, from_warm),
                TakePage::NeedReclaim => return AllocOutcome::NeedReclaim,
                TakePage::Refused(why) => {
                    refuse(why, asked);
                    return AllocOutcome::Refused(why);
                }
            };
        t.set_used(t.used().saturating_add(PAGE as u64));
        self.counted = self.counted.saturating_add(PAGE as u64);
        self.set_small(page, Small { gpu, used: ((1u32 << n) - 1) as u16 });
        add(SMALL_PAGES, 1);
        AllocOutcome::Addr { addr: self.address(page), from_warm }
    }

    #[cfg(test)]
    fn slots(&mut self, t: &Locked, n: u32, gpu: bool, blocks: u64) -> Result<usize, Refusal> {
        match self.slots_with_cap(t, n, gpu, blocks, WARM_CAP_NORMAL, false, false) {
            AllocOutcome::Addr { addr, .. } => Ok(addr),
            AllocOutcome::NeedReclaim => Err(Refusal::Room),
            AllocOutcome::Refused(why) => Err(why),
        }
    }

    /// Gives back `n` slots from `address` (the title's
    /// `xmem_pager_free_small`): a page handed out as a one-page block
    /// becomes a small page first, all of its slots handed out; a small page
    /// emptied goes back, and takes 64 KiB from the title's count.
    fn unslot_with_cap(&mut self, t: &Locked, address: usize, n: u32, what: &str, warm_cap: u64) {
        let Some(page) = self.page_of(address) else {
            breach(format_args!("{what}: {address:#x} is outside the arena; nothing is given back"));
            return;
        };
        let slot = address
            .checked_sub(self.address(page))
            .and_then(|off| u32::try_from(off / SLOT).ok());
        if n == 0 || address % SLOT != 0 || slot.is_none_or(|s| s.checked_add(n).is_none_or(|end| end > 16)) {
            breach(format_args!(
                "{what}: {n} slots from {address:#x} do not lie in one small page; nothing is given back"
            ));
            return;
        }
        let slot = slot.expect("slot verified above");
        if !self.small.contains_key(&page) {
            match self.blocks.get(&page) {
                Some(b) if b.order == 0 => {
                    let gpu = b.kind == Kind::Gpu;
                    self.blocks.remove(&page);
                    // Its 64 KiB stay counted, as the small page's.
                    self.set_small(page, Small { gpu, used: u16::MAX });
                    add(MADE_SMALL, 1);
                }
                _ => {
                    breach(format_args!(
                        "{what}: {n} slots from {address:#x}, a page that is no small page; nothing is given back"
                    ));
                    return;
                }
            }
        }
        let mut s = self.small[&page];
        let mask = (((1u32 << n) - 1) as u16) << slot;
        if s.used & mask != mask {
            breach(format_args!(
                "{what}: {n} slots from {address:#x}, of which some were not handed out (page {:#06x}); nothing is \
                 given back",
                s.used
            ));
            return;
        }
        // As in unblock, wait for the copy before publishing free slots.
        // A page with live siblings is immediately reusable via set_small.
        crate::pieces::released(address, n as usize * SLOT);
        crate::rt::released(address, n as usize * SLOT);
        s.used &= !mask;
        if s.used != 0 {
            self.set_small(page, s);
            return;
        }
        self.index(page, self.small[&page], false);
        self.small.remove(&page);
        self.give_with_cap(page, 0, 1, warm_cap);
        t.set_used(t.used().saturating_sub(PAGE as u64));
        self.counted = self.counted.saturating_sub(PAGE as u64);
        add(SMALL_EMPTIED, 1);
        // The title's pager unmaps it for both processors.
        let at = self.address(page);
        crate::texevents::unmapped(at, PAGE);
    }

    #[cfg(test)]
    fn unslot(&mut self, t: &Locked, address: usize, n: u32, what: &str) {
        self.unslot_with_cap(t, address, n, what, WARM_CAP_NORMAL);
    }
}

/// A chunk of a resource map, 24 bytes from +16: `{source, destination,
/// size}`; the virtual chunks first.
///
/// # Safety
/// `map` is a live resource map with at least `i + 1` chunks.
unsafe fn chunk(map: *mut u8, i: usize) -> *mut u64 {
    // SAFETY: by the contract.
    unsafe { map.add(16 + 24 * i).cast::<u64>() }
}

/// In place of `xmem_pager_alloc_resource_map(cmds, map)`: every chunk of
/// the map gets its memory (the destination of each written in the map,
/// the map's base the first chunk's), or none does. True if they did.
///
/// # Safety
/// `map` is the title's resource map (`virtual_count` at +0,
/// `physical_count` at +1, the base at +8, the chunks from +16), alive and
/// the caller's for the call.
/// Why a hand-out was refused, for its count ([`refuse`]) and for what the
/// map's refusal tells the title ([`alloc_map`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    /// The title's budget has no room for it.
    Budget,
    /// The arena has no free range for it, or the host refused its commit
    /// for a reason other than the commit limit.
    Room,
    /// The host refused its commit at the system's commit limit (`larp_core::commit`).
    CommitLimit,
}

static COMMIT_LIMIT_SAID: AtomicBool = AtomicBool::new(false);

fn commit_refused(at: usize, len: usize, error: &std::io::Error) -> Refusal {
    use larp_core::commit;
    if !commit::is_commitment_limit(error) {
        tracing::error!(
            at = format_args!("{at:#x}"),
            len = format_args!("{len:#x}"),
            error = error.to_string(),
            "streamed memory: the host refused to commit pages of the arena; the hand-out is refused"
        );
        return Refusal::Room;
    }
    commit::record_failure(commit::Subsystem::Pager, at, len, commit::ERROR_COMMITMENT_LIMIT);
    if !COMMIT_LIMIT_SAID.swap(true, Relaxed) {
        let figures = commit::system_commit_mib();
        tracing::error!(
            at = format_args!("{at:#x}"),
            len = format_args!("{len:#x}"),
            error = error.to_string(),
            committed_mib = figures.map(|f| f.committed_mib),
            limit_mib = figures.map(|f| f.limit_mib),
            "streamed memory: Windows refused to commit pages of the arena at its commit limit; the hand-out is \
             refused and the title told to evict streamed data (said once; further refusals are counted in the refusals line)"
        );
    }
    Refusal::CommitLimit
}

/// [`alloc_map`] under the title's lock, `t`.
///
/// # Safety
/// `map` is the title's resource map (`virtual_count` at +0,
/// `physical_count` at +1, the base at +8, the chunks from +16), alive and
/// the caller's for the call.
pub unsafe fn alloc_map(map: *mut u8) -> bool {
    for attempt in 0..=MAX_RECLAIM_RETRIES {
        let warm_cap = cached_warm_cap();
        let allow_reclaim = attempt < MAX_RECLAIM_RETRIES;
        let t = Locked::take();
        // SAFETY: by the contract.
        let (handed, pending) = unsafe { alloc_map_locked(&t, map, warm_cap, allow_reclaim) };
        drop(t);
        finish_decommits(pending);
        match handed {
            Handed::Done => {
                after_hand_out(true);
                return true;
            }
            Handed::ReclaimAndRetry => continue,
            Handed::NoArena | Handed::Breach => return false,
            Handed::Refused => {
                after_hand_out(false);
                return false;
            }
        }
    }
    false
}

enum Handed {
    Done,
    ReclaimAndRetry,
    NoArena,
    Breach,
    Refused,
}

unsafe fn alloc_map_locked(
    t: &Locked,
    map: *mut u8,
    warm_cap: u64,
    allow_reclaim: bool,
) -> (Handed, Option<PendingBatch>) {
    // SAFETY: the map's header and chunks, by the contract.
    let (virtuals, physicals) = unsafe { (usize::from(map.read()), usize::from(map.add(1).read())) };
    let Some(count) = virtuals.checked_add(physicals) else {
        breach(format_args!("a resource map has an overflowing chunk count; it is refused"));
        return (Handed::Breach, None);
    };
    // SAFETY: as above.
    let size = |i: usize| unsafe { chunk(map, i).add(2).read_unaligned() };
    // The title's estimate before any hand-out: blocks by their 64 KiB, the
    // slots of the small chunks (4 KiB each, summed in 32 bits) by the 64
    // KiB pages they would fill together.
    let (mut slots, mut blocks) = (0u64, 0u64);
    for i in 0..count {
        let s = size(i);
        if s < BIG {
            slots += u64::from(slots_for(s)) * SLOT as u64;
        } else {
            let Some(sum) = round64k_checked(s).and_then(|size| blocks.checked_add(size)) else {
                refuse(Refusal::Budget, s);
                return (Handed::Breach, None);
            };
            blocks = sum;
        }
    }
    let Some(total) = blocks.checked_add(round64k(slots)) else {
        refuse(Refusal::Budget, blocks);
        return (Handed::Breach, None);
    };
    if t.used().checked_add(total).is_none_or(|next| next > t.budget()) {
        t.starve();
        refuse(Refusal::Budget, total);
        return (Handed::Refused, None);
    }
    let mut g = state();
    let Some(st) = g.as_mut() else {
        breach(format_args!("a resource map's hand-out before the arena was opened; it is refused"));
        return (Handed::NoArena, None);
    };
    let mut done = 0;
    let mut need_reclaim = false;
    let mut used_warm = false;
    let mut refused = None;
    for i in 0..count {
        let s = size(i);
        let gpu = i >= virtuals;
        let outcome = if s < BIG {
            st.slots_with_cap(t, slots_for(s), gpu, blocks, warm_cap, allow_reclaim, used_warm)
        } else {
            st.block_with_cap(
                round64k(s),
                if gpu { Kind::Gpu } else { Kind::Cpu },
                warm_cap,
                allow_reclaim,
                used_warm,
            )
        };
        let at = match outcome {
            AllocOutcome::Addr { addr, from_warm } => {
                used_warm |= from_warm;
                addr
            }
            AllocOutcome::NeedReclaim => {
                need_reclaim = true;
                break;
            }
            AllocOutcome::Refused(why) => {
                refused = Some(why);
                break;
            }
        };
        // SAFETY: as above.
        unsafe { chunk(map, i).add(1).write_unaligned(at as u64) };
        done += 1;
    }
    if need_reclaim {
        for i in (0..done).rev() {
            let s = size(i);
            // SAFETY: as above.
            let at = unsafe { chunk(map, i).add(1).read_unaligned() } as usize;
            if s < BIG {
                st.unslot_with_cap(t, at, slots_for(s), "a reclaim rollback's hand-out back", warm_cap);
            } else {
                let kind = if i >= virtuals { Kind::Gpu } else { Kind::Cpu };
                let _ = st.unblock_with_cap(at, round64k(s), kind, "a reclaim rollback's hand-out back", warm_cap);
            }
        }
        st.drain_warm_to_pending();
        let pending = st.take_pending();
        return (Handed::ReclaimAndRetry, pending);
    }
    if done < count {
        // What was handed out goes back, the last first; the title's count
        // keeps only what its small pages did.
        for i in (0..done).rev() {
            let s = size(i);
            // SAFETY: as above.
            let at = unsafe { chunk(map, i).add(1).read_unaligned() } as usize;
            if s < BIG {
                st.unslot_with_cap(t, at, slots_for(s), "a refused map's hand-out back", warm_cap);
            } else {
                let kind = if i >= virtuals { Kind::Gpu } else { Kind::Cpu };
                let _ = st.unblock_with_cap(at, round64k(s), kind, "a refused map's hand-out back", warm_cap);
            }
        }
        let pending = st.take_pending();
        drop(g);
        add(REFUSED_MAPS, 1);
        if refused == Some(Refusal::CommitLimit) {
            t.starve();
        }
        return (Handed::Refused, pending);
    }
    let pending = st.take_pending();
    drop(g);
    for i in 0..count {
        let s = size(i);
        let gpu = i >= virtuals;
        if s >= BIG {
            t.set_used(t.used().saturating_add(round64k(s)));
            add(if gpu { BLOCKS_GPU } else { BLOCKS_CPU }, 1);
        } else {
            add(if gpu { SLOTS_GPU } else { SLOTS_CPU }, 1);
        }
    }
    t.peak();
    // SAFETY: the header is always present; only a nonempty map has a first chunk.
    unsafe {
        let base = if count == 0 { 0 } else { chunk(map, 0).add(1).read_unaligned() };
        map.add(8).cast::<u64>().write_unaligned(base);
    }
    (Handed::Done, pending)
}

/// Refusals in a row on one thread past which it yields its core after each ([`after_hand_out`]); upstream #6659's
/// threshold.
const REFUSAL_YIELD_AFTER: u32 = 16;

/// This thread's streak of refused hand-outs after one that `done` or not, and whether to yield: a title thread
/// that asks again at once after a refusal gives its core to the threads that free memory, and to the ones the frame
/// waits for, once the streak is past [`REFUSAL_YIELD_AFTER`]. A yield returns at once when nothing else is ready;
/// nothing parks.
fn refusal_streak(streak: u32, done: bool) -> (u32, bool) {
    if done {
        return (0, false);
    }
    let streak = streak.saturating_add(1);
    (streak, streak > REFUSAL_YIELD_AFTER)
}

/// `refusal_yield` / `LARP_REFUSAL_YIELD` (default on; `0`/`off` = ask again at once, as before): [`refusal_streak`]
/// after each hand-out of the title's. Read once.
fn after_hand_out(done: bool) {
    static ON: OnceLock<bool> = OnceLock::new();
    static YIELDS: AtomicU64 = AtomicU64::new(0);
    thread_local! {
        static STREAK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    let on = *ON.get_or_init(|| {
        !larp_core::startup::read("refusal_yield")
            .ok()
            .or_else(|| std::env::var("LARP_REFUSAL_YIELD").ok())
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    });
    if !on {
        return;
    }
    let yield_now = STREAK.with(|s| {
        let (streak, yield_now) = refusal_streak(s.get(), done);
        s.set(streak);
        yield_now
    });
    if yield_now {
        if YIELDS.fetch_add(1, Relaxed) == 0 {
            tracing::info!(
                "streamed memory: a title thread was refused {REFUSAL_YIELD_AFTER}+ times in a row; it now yields its \
                 core after each further refusal (refusal_yield=0 for none)"
            );
        }
        std::thread::yield_now();
    }
}

/// The slots of a small chunk of `size` bytes; a chunk of no bytes takes
/// one, so that its address is its own.
fn slots_for(size: u64) -> u32 {
    size.checked_add(4095)
        .map_or(16, |rounded| (rounded >> 12).clamp(1, 16) as u32)
}

/// In place of `xmem_pager_free_resource_map(cmds, map)`: the map's chunks
/// go back, but with a page count at +2 (`small_pages`) the last virtual
/// chunk keeps its first `small_pages` slots (as a small page), and the
/// title's loop then walks one chunk fewer from the first.
///
/// # Safety
/// As [`alloc_map`].
pub unsafe fn free_map(map: *mut u8) {
    let warm_cap = cached_warm_cap();
    let t = Locked::take();
    // SAFETY: the map's header, by the contract.
    let (mut virtuals, physicals, kept) =
        unsafe { (usize::from(map.read()), usize::from(map.add(1).read()), map.add(2).cast::<u16>().read_unaligned()) };
    // SAFETY: the map's chunks.
    let field = |i: usize, f: usize| unsafe { chunk(map, i).add(f).read_unaligned() };
    let mut g = state();
    let Some(st) = g.as_mut() else {
        breach(format_args!("a resource map's release before the arena was opened; nothing is given back"));
        return;
    };
    // The first physical chunk, as the header says.
    let first_physical = virtuals;
    if kept != 0 && virtuals != 0 {
        let i = virtuals - 1;
        let (at, size) = (field(i, 1) as usize, field(i, 2));
        trim_with_cap(st, &t, at, size, kept, warm_cap);
        virtuals -= 1;
    } else if kept != 0 {
        breach(format_args!("a map with a page count and no virtual chunk; the count is not read"));
    }
    if kept != 0 && physicals != 0 {
        breach(format_args!(
            "a map with a page count and {physicals} physical chunks: the title's release walks its chunks from the \
             first to one before the last, as here"
        ));
    }
    for i in 0..virtuals + physicals {
        let (at, size) = (field(i, 1) as usize, field(i, 2));
        let gpu = i >= first_physical;
        if size < BIG {
            st.unslot_with_cap(&t, at, slots_for(size), "a map's small chunk", warm_cap);
            add(if gpu { FREED_SLOTS_GPU } else { FREED_SLOTS_CPU }, 1);
            continue;
        }
        let Some(bytes) = round64k_checked(size) else {
            breach(format_args!("a map's chunk {at:#x}+{size:#x} has an overflowing size; nothing is given back"));
            continue;
        };
        if st.unblock_with_cap(at, bytes, if gpu { Kind::Gpu } else { Kind::Cpu }, "a map's chunk", warm_cap).is_none() {
            continue;
        }
        t.set_used(t.used().saturating_sub(bytes));
        add(if gpu { FREED_GPU } else { FREED_CPU }, 1);
        if gpu {
            crate::texevents::unmapped(at, bytes as usize);
        }
    }
    let pending = st.take_pending();
    drop(g);
    drop(t);
    finish_decommits(pending);
}

/// The trim of the chunk at `at`, `size` bytes, to its first `kept` slots
/// (the title's release of a map with a page count): the 64 KiB pages past
/// the kept slots' go back (and leave the title's count), and the kept
/// slots' last page becomes a small page whose slots past them go back.
fn trim_with_cap(st: &mut State, t: &Locked, at: usize, size: u64, kept: u16, warm_cap: u64) {
    add(TRIMS, 1);
    let keep = (u64::from(kept) << 12).wrapping_add(0xFFFF) & 0x1FFF_0000;
    let gone = size
        .checked_add(4095)
        .map(|rounded| rounded & !0xFFFF)
        .and_then(|rounded| rounded.checked_sub(keep));
    if size >= BIG {
        let Some(page) = st.page_of(at).filter(|&p| st.address(p) == at) else {
            breach(format_args!("a trim of {at:#x}+{size:#x}, which is no block; nothing is given back"));
            return;
        };
        let Some(b) = st.blocks.get(&page).copied() else {
            breach(format_args!("a trim of {at:#x}+{size:#x}, which is no block; nothing is given back"));
            return;
        };
        if b.order != 0 || gone != Some(0) {
            // The title's trim writer trims chunks of at most 64 KiB, which
            // are one page.
            breach(format_args!(
                "a trim of {at:#x}+{size:#x} to {kept} slots, a block of {} pages: not a shape the title makes; the \
                 chunk is kept whole",
                1u32 << b.order
            ));
            return;
        }
        if kept & 0xF != 0 {
            let Some(trim_at) = at.checked_add(usize::from(kept) << 12) else {
                breach(format_args!("a trim address overflows; the kept slots are not changed"));
                return;
            };
            st.unslot_with_cap(t, trim_at, 16 - u32::from(kept & 0xF), "a trim", warm_cap);
        }
        return;
    }
    // A chunk of slots: the slots past the kept ones go back. Under 61441
    // bytes the title's own arithmetic would also give back a range of
    // pages that is not there (its 64 KiB rounding of the size is 0 and of
    // the kept slots is not).
    if gone != Some(0) {
        breach(format_args!(
            "a trim of the small chunk {at:#x}+{size:#x} to {kept} slots, which the title's release would mishandle; \
             its slots past those go back"
        ));
    }
    let n = slots_for(size);
    if u32::from(kept) < n {
        let Some(trim_at) = at.checked_add(usize::from(kept) << 12) else {
            breach(format_args!("a small-trim address overflows; its kept slots are not changed"));
            return;
        };
        st.unslot_with_cap(t, trim_at, n - u32::from(kept), "a trim of a small chunk", warm_cap);
    }
}

#[cfg(test)]
fn trim(st: &mut State, t: &Locked, at: usize, size: u64, kept: u16) {
    trim_with_cap(st, t, at, size, kept, WARM_CAP_NORMAL);
}

/// Something the allocator was asked that does not match what it holds:
/// said loudly (the first [`SAID`] of them), counted for the report.
fn breach(what: std::fmt::Arguments) {
    const SAID: u64 = 64;
    let n = BREACHES.fetch_add(1, Relaxed);
    if n < SAID {
        tracing::error!("streamed memory: {what} (an invariant of the allocator broken; {} so far)", n + 1);
    } else if n == SAID {
        tracing::error!("streamed memory: further broken invariants are counted in the report only");
    }
}

// Per-frame counts.
const BLOCKS_CPU: usize = 0;
const BLOCKS_GPU: usize = 1;
const SLOTS_CPU: usize = 2;
const SLOTS_GPU: usize = 3;
const FREED_CPU: usize = 5;
const FREED_GPU: usize = 6;
const FREED_SLOTS_CPU: usize = 7;
const FREED_SLOTS_GPU: usize = 8;
const SMALL_PAGES: usize = 10;
const SMALL_EMPTIED: usize = 11;
const MADE_SMALL: usize = 12;
const TRIMS: usize = 13;
const REFUSED_BUDGET: usize = 14;
const REFUSED_MAPS: usize = 15;
const REFUSED_ROOM: usize = 16;
const WARM_HITS: usize = 17;
const WARM_MISSES: usize = 18;
const WARM_EVICTED: usize = 19;
const RESTED: usize = 21;
const COMMITS: usize = 22;
const DECOMMITS: usize = 23;
/// Nanoseconds in the system's commits and decommits.
const SYSTEM_NS: usize = 24;
/// Asks whether a storage read writes a block ([`State::written`]), and
/// the nanoseconds in them.
const IN_FLIGHT_ASKS: usize = 25;
const IN_FLIGHT_NS: usize = 26;
/// The bytes asked for by the hand-outs refused for the budget and for room
/// (a refused map's estimate; a refused chunk's blocks or slots).
const REFUSED_BUDGET_BYTES: usize = 27;
const REFUSED_ROOM_BYTES: usize = 28;
const REFUSED_COMMIT: usize = 29;
const REFUSED_COMMIT_BYTES: usize = 30;
const COUNTS: usize = 31;

static FRAME: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
static BREACHES: AtomicU64 = AtomicU64::new(0);
/// Bytes of the arena committed now.
static COMMITTED: AtomicU64 = AtomicU64::new(0);

fn add(i: usize, n: u64) {
    FRAME[i].fetch_add(n, Relaxed);
}

/// A hand-out of `bytes` refused for `why`: counted, and its bytes summed.
fn refuse(why: Refusal, bytes: u64) {
    let (count, summed) = match why {
        Refusal::Budget => (REFUSED_BUDGET, REFUSED_BUDGET_BYTES),
        Refusal::Room => (REFUSED_ROOM, REFUSED_ROOM_BYTES),
        Refusal::CommitLimit => (REFUSED_COMMIT, REFUSED_COMMIT_BYTES),
    };
    add(count, 1);
    add(summed, bytes);
}

/// The shortest time between two INFO lines of refused hand-outs.
const REFUSALS_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// Hand-outs refused for the title's budget, for room in the arena and at
/// the host's commit limit: how many, and the bytes they asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Refused {
    budget: u64,
    budget_bytes: u64,
    room: u64,
    room_bytes: u64,
    commit: u64,
    commit_bytes: u64,
}

/// Hand-outs refused since the last INFO line about them, so a pool held at
/// its budget shows in the log of every build (the frame line below is DEBUG
/// only) without a line each frame (#375).
struct Refusals {
    /// When the last line was said; `None` before the first.
    said: Option<std::time::Instant>,
    sum: Refused,
}

impl Refusals {
    const fn new() -> Self {
        Self {
            said: None,
            sum: Refused { budget: 0, budget_bytes: 0, room: 0, room_bytes: 0, commit: 0, commit_bytes: 0 },
        }
    }

    /// Adds the refusals of one report. Returns the refusals to say now and
    /// the time since the last line (`None` for the first), at most once a
    /// [`REFUSALS_EVERY`]; the sums start again from zero once said.
    fn note(
        &mut self,
        now: std::time::Instant,
        r: Refused,
    ) -> Option<(Refused, Option<std::time::Duration>)> {
        let sum = &mut self.sum;
        // Saturating: a garbage estimate must not panic a debug build.
        sum.budget = sum.budget.saturating_add(r.budget);
        sum.budget_bytes = sum.budget_bytes.saturating_add(r.budget_bytes);
        sum.room = sum.room.saturating_add(r.room);
        sum.room_bytes = sum.room_bytes.saturating_add(r.room_bytes);
        sum.commit = sum.commit.saturating_add(r.commit);
        sum.commit_bytes = sum.commit_bytes.saturating_add(r.commit_bytes);
        if sum.budget == 0 && sum.room == 0 && sum.commit == 0 {
            return None;
        }
        let since = self.said.map(|s| now.saturating_duration_since(s));
        if since.is_some_and(|d| d < REFUSALS_EVERY) {
            return None;
        }
        self.said = Some(now);
        Some((std::mem::take(&mut self.sum), since))
    }

    /// Whether refusals are summed but not said yet.
    fn held(&self) -> bool {
        self.sum != Refused::default()
    }
}

/// Whether a report must take [`REFUSALS`]' lock: it has refusals (or their
/// bytes) to add, or some are held for a later line.
fn must_note(r: Refused, held: bool) -> bool {
    held || r != Refused::default()
}

/// The INFO line of the refusals `r` said `since` the last (`None`: since
/// the start), with the title's pool's use and budget in bytes and where
/// the budget came from ([`budget_from`]).
fn refusals_line(
    r: Refused,
    since: Option<std::time::Duration>,
    used: u64,
    budget: u64,
    from: &str,
) -> String {
    let mb = |b: u64| b as f64 / (1 << 20) as f64;
    let since = since.map_or_else(
        || "since the start".to_owned(),
        |d| format!("in the last {} s", d.as_secs()),
    );
    let refusals = if r.budget == 1 { "refusal" } else { "refusals" };
    let commit = if r.commit == 0 {
        String::new()
    } else {
        format!(" and {} of {:.1} MB at Windows' commit limit (os error 1455)", r.commit, mb(r.commit_bytes))
    };
    format!(
        "streamed memory: {} {refusals} of {:.1} MB in all for the title's budget and {} of {:.1} MB \
         for room in the arena{commit} {since} (in use {:.1} MB of a {:.1} MB budget, {from}); while \
         refused, the title may show lower-detail or missing streamed models and textures",
        r.budget,
        mb(r.budget_bytes),
        r.room,
        mb(r.room_bytes),
        mb(used),
        mb(budget),
    )
}

static REFUSALS: Mutex<Refusals> = Mutex::new(Refusals::new());
/// [`Refusals::held`] as of the last report, so a report with nothing
/// refused and nothing held skips the lock.
static REFUSALS_HELD: AtomicBool = AtomicBool::new(false);

/// The title's streamed pool's use and budget, in bytes.
fn title_use() -> (u64, u64) {
    let t = title();
    // SAFETY: the title's counters, eight bytes each in its image; read
    // without its lock, for the log.
    unsafe {
        (
            (t.used as *const u64).read_volatile(),
            (t.budget as *const u64).read_volatile(),
        )
    }
}

/// The allocator's frame line, in every build, beside the line of changes
/// of title memory's mapping (`crate::host`).
pub(crate) fn line(frames: f64) {
    if ARENA[1].load(Relaxed) == 0 {
        return;
    }
    let n: [u64; COUNTS] = std::array::from_fn(|i| FRAME[i].swap(0, Relaxed));
    let c: [f64; COUNTS] = n.map(|n| n as f64 / frames);
    let mb = |b: u64| b as f64 / (1 << 20) as f64;
    let refused = Refused {
        budget: n[REFUSED_BUDGET],
        budget_bytes: n[REFUSED_BUDGET_BYTES],
        room: n[REFUSED_ROOM],
        room_bytes: n[REFUSED_ROOM_BYTES],
        commit: n[REFUSED_COMMIT],
        commit_bytes: n[REFUSED_COMMIT_BYTES],
    };
    let said = if must_note(refused, REFUSALS_HELD.load(Relaxed)) {
        let mut r = REFUSALS.lock().unwrap_or_else(|e| e.into_inner());
        let said = r.note(std::time::Instant::now(), refused);
        REFUSALS_HELD.store(r.held(), Relaxed);
        said
    } else {
        None
    };
    if let Some((r, since)) = said {
        let (used, budget) = title_use();
        let from = budget_from(BUDGET_FROM.load(Relaxed));
        tracing::info!("{}", refusals_line(r, since, used, budget, from));
    }
    // The registry walk and allocator lock below are only for the debug
    // line. Do not stop a title present or streaming worker for a hidden line.
    if !tracing::enabled!(tracing::Level::DEBUG) { return; }
    let (counted, resting, warm_bytes) =
        state().as_ref().map_or((0, 0, 0), |s| (s.counted, s.resting.len(), s.warm.bytes()));
    let (used, budget) = title_use();
    let (textures, texture_bytes, texture_pages) =
        crate::texevents::placed_in(ARENA[0].load(Relaxed) as u64, ARENA[1].load(Relaxed) as u64);
    tracing::debug!(
        "streamed memory per frame (the layer's allocator): handed out {:.1} CPU blocks, {:.1} GPU blocks, {:.1} CPU \
         slot runs, {:.1} GPU slot runs ({:.1} new small pages); given back {:.1} CPU blocks, {:.1} GPU blocks, \
         {:.1} CPU slot runs, {:.1} GPU slot runs ({:.1} small pages emptied, {:.2} trims, {:.2} blocks made small \
         pages); refused {:.2} for the budget, {:.2} maps undone, {:.2} for room in the arena, {:.2} at the host's \
         commit limit; blocks given back \
         under a read {:.2} (resting now {}); now in use {:.1} MB by its count, {:.1} MB by the title's \
         (g_mem_stream_pool_used, budget {:.1} MB), arena committed {:.1} MB ({:.1} commits and {:.1} decommits a \
         frame, {:.3} ms in them), warm pool {:.1} MB ({:.1} hits, {:.1} misses, {:.1} evicted); {:.1} asks whether a \
         storage read writes a block, {:.3} ms in them; textures placed in it now {} of \
         {:.1} MB, {:.1} MB of that on pages that hold nothing else; loaded textures' pages given up to the system \
         since the start {:.1} MB; broken invariants since the start {}",
        c[BLOCKS_CPU],
        c[BLOCKS_GPU],
        c[SLOTS_CPU],
        c[SLOTS_GPU],
        c[SMALL_PAGES],
        c[FREED_CPU],
        c[FREED_GPU],
        c[FREED_SLOTS_CPU],
        c[FREED_SLOTS_GPU],
        c[SMALL_EMPTIED],
        c[TRIMS],
        c[MADE_SMALL],
        c[REFUSED_BUDGET],
        c[REFUSED_MAPS],
        c[REFUSED_ROOM],
        c[REFUSED_COMMIT],
        c[RESTED],
        resting,
        mb(counted),
        mb(used),
        mb(budget),
        mb(COMMITTED.load(Relaxed)),
        c[COMMITS],
        c[DECOMMITS],
        c[SYSTEM_NS] / 1e6,
        mb(warm_bytes),
        c[WARM_HITS],
        c[WARM_MISSES],
        c[WARM_EVICTED],
        c[IN_FLIGHT_ASKS],
        c[IN_FLIGHT_NS] / 1e6,
        textures,
        mb(texture_bytes),
        mb(texture_pages),
        mb(crate::mips::given_up_bytes()),
        BREACHES.load(Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU8;
    use std::time::{Duration, Instant};

    static T_USED: AtomicU64 = AtomicU64::new(0);
    static T_BUDGET: AtomicU64 = AtomicU64::new(0);
    static T_STARVED: AtomicU8 = AtomicU8::new(0);
    static T_PEAK: AtomicU64 = AtomicU64::new(0);
    static T_CATEGORIES: [AtomicU64; CATEGORIES] = [const { AtomicU64::new(0) }; CATEGORIES];
    static SERIAL: Mutex<()> = Mutex::new(());

    fn refused(budget: u64, budget_bytes: u64, room: u64, room_bytes: u64) -> Refused {
        Refused { budget, budget_bytes, room, room_bytes, commit: 0, commit_bytes: 0 }
    }

    #[test]
    fn deferred_rect_read_loses_its_slot_on_partial_free_or_trim() {
        use crate::pieces::test_support::{ADDRESS, PieceRange};
        use crate::pieces::{Reader, readable_piece};

        // Only existing slots may be handed out. A full budget rules out
        // allocating another page even if the free-run index is broken.
        static FULL: AtomicU64 = AtomicU64::new(PAGE as u64);
        static COUNTERS: OnceLock<Title> = OnceLock::new();
        extern "system" fn unlock(_: usize) {}
        let t = Locked(COUNTERS.get_or_init(|| Title {
            lock: 0,
            lock_fn: 0,
            unlock_fn: unlock as *const () as usize,
            used: FULL.as_ptr() as usize,
            budget: FULL.as_ptr() as usize,
            starved: 0,
            peak: 0,
            categories: 0,
        }));
        let bytes = vec![0x11u8; 2 * PAGE];
        let base = bytes.as_ptr() as usize;
        let aligned = base.next_multiple_of(PAGE);
        let range = PieceRange::new();
        for trim_block in [false, true] {
            let mut st = State::new(aligned, 1);
            assert_eq!(st.buddy.take(0), Some(0));
            st.counted = PAGE as u64;
            let at = aligned + if trim_block { 15 * SLOT } else { SLOT };
            range.place(&bytes[at - base..at - base + 48]);
            let (from, piece) = readable_piece(ADDRESS, 48, Reader::Rects);
            let piece = piece.expect("the slot has a piece");
            assert_eq!(from as usize, at);
            assert_eq!(piece.with_source(at, 48, || Some(())), Some(()));

            if trim_block {
                st.blocks.insert(0, Block { order: 0, kind: Kind::Cpu, committed: 1 });
                trim(&mut st, &t, aligned, PAGE as u64, 15);
            } else {
                st.set_small(0, Small { gpu: false, used: 0b11 });
                st.unslot(&t, at, 1, "test");
            }
            assert_eq!(st.small[&0].used & 1, 1, "the sibling slot stays live");
            assert_eq!(st.slots(&t, 1, false, 0), Ok(at));
            assert_eq!(piece.with_source(at, 48, || Some(())), None);
            assert_eq!(st.counted, PAGE as u64);
        }
    }

    #[test]
    fn settling_resting_entries_reuses_capacity_while_reads_remain_in_flight() {
        let mut resting = Vec::with_capacity(8);
        resting.extend([(1u32, 0usize, 1u32), (2, 0, 1), (3, 0, 1), (4, 0, 1)]);
        let capacity = resting.capacity();
        let mut released = [0u32; 2];
        let mut released_count = 0;

        settle_resting(
            &mut resting,
            |page, _| page % 2 == 0,
            |page, _, _| {
                released[released_count] = page;
                released_count += 1;
            },
        );

        released.sort_unstable();
        assert_eq!(released, [1, 3]);
        assert_eq!(resting.len(), 2);
        assert!(resting.iter().all(|(page, _, _)| page % 2 == 0));
        assert_eq!(resting.capacity(), capacity);

        for _ in 0..32 {
            settle_resting(
                &mut resting,
                |_, _| true,
                |_, _, _| panic!("in-flight entries must remain"),
            );
            assert_eq!(resting.capacity(), capacity);
        }
    }

    #[test]
    fn refusals_quiet_until_a_hand_out_is_refused() {
        let mut r = Refusals::new();
        let t0 = Instant::now();
        assert_eq!(r.note(t0, Refused::default()), None);
        assert_eq!(r.note(t0 + Duration::from_secs(600), Refused::default()), None);
    }

    #[test]
    fn first_refusal_said_at_once_then_at_most_once_a_period() {
        let mut r = Refusals::new();
        let t0 = Instant::now();
        assert_eq!(
            r.note(t0, refused(3, 3 << 20, 1, 64 << 10)),
            Some((refused(3, 3 << 20, 1, 64 << 10), None))
        );
        // Within the period: counted and summed, not said.
        assert_eq!(
            r.note(t0 + Duration::from_secs(1), refused(5, 5 << 20, 0, 0)),
            None
        );
        assert_eq!(
            r.note(
                t0 + REFUSALS_EVERY - Duration::from_millis(1),
                refused(2, 8 << 10, 4, 4 << 20)
            ),
            None
        );
        // At the period: the sums since the last line, per reason, and the time since it.
        assert_eq!(
            r.note(t0 + REFUSALS_EVERY, Refused::default()),
            Some((refused(7, (5 << 20) + (8 << 10), 4, 4 << 20), Some(REFUSALS_EVERY)))
        );
        // Counts and bytes start again from zero.
        assert_eq!(r.note(t0 + 3 * REFUSALS_EVERY, Refused::default()), None);
        assert_eq!(
            r.note(t0 + 3 * REFUSALS_EVERY, refused(0, 0, 2, 128 << 10)),
            Some((refused(0, 0, 2, 128 << 10), Some(2 * REFUSALS_EVERY)))
        );
    }

    #[test]
    fn refusals_line_says_the_bytes_refused_per_reason() {
        let line = refusals_line(
            refused(12, 48 << 20, 3, 1_258_291),
            Some(REFUSALS_EVERY),
            1998 << 20,
            2000 << 20,
            budget_from(BUDGET_ASKED),
        );
        assert_eq!(
            line,
            "streamed memory: 12 refusals of 48.0 MB in all for the title's budget and 3 of 1.2 MB \
             for room in the arena in the last 60 s (in use 1998.0 MB of a 2000.0 MB budget, \
             asked for at launch); while refused, the title may show lower-detail or \
             missing streamed models and textures"
        );
        let first = refusals_line(
            refused(1, 64 << 10, 0, 0),
            None,
            0,
            0,
            budget_from(BUDGET_TITLES),
        );
        assert!(first.contains(
            "1 refusal of 0.1 MB in all for the title's budget and 0 of 0.0 MB for room in the \
             arena since the start (in use 0.0 MB of a 0.0 MB budget, the title's own)"
        ));
        assert_eq!(budget_from(BUDGET_ASKED), "asked for at launch");
    }

    #[test]
    fn the_lock_is_taken_only_with_refusals_new_or_held() {
        assert!(!must_note(Refused::default(), false));
        assert!(must_note(Refused::default(), true));
        assert!(must_note(refused(0, 0, 1, 0), false));
        // Bytes swapped in the report after their count still go in.
        assert!(must_note(refused(0, 64 << 10, 0, 0), false));
        let mut r = Refusals::new();
        let t0 = Instant::now();
        assert!(!r.held());
        assert!(r.note(t0, refused(1, 1, 0, 0)).is_some());
        assert!(!r.held());
        assert_eq!(r.note(t0, refused(0, 0, 1, 1)), None);
        assert!(r.held());
        assert!(r.note(t0 + REFUSALS_EVERY, Refused::default()).is_some());
        assert!(!r.held());
    }

    #[test]
    fn refusal_sums_saturate() {
        let mut r = Refusals::new();
        let t0 = Instant::now();
        assert!(r.note(t0, refused(1, 1, 0, 0)).is_some());
        assert_eq!(r.note(t0, refused(1, u64::MAX, 0, 0)), None);
        assert_eq!(
            r.note(t0 + REFUSALS_EVERY, Refused::default()),
            Some((refused(1, u64::MAX, 0, 0), Some(REFUSALS_EVERY)))
        );
    }

    fn free_map_of(virtuals: &[(usize, u64)]) -> Vec<u8> {
        let mut map = vec![0u8; 16 + 24 * virtuals.len()];
        map[0] = virtuals.len() as u8;
        map[1] = 0;
        for (i, &(dest, size)) in virtuals.iter().enumerate() {
            map[16 + 24 * i + 8..16 + 24 * i + 16].copy_from_slice(&(dest as u64).to_le_bytes());
            map[16 + 24 * i + 16..16 + 24 * i + 24].copy_from_slice(&size.to_le_bytes());
        }
        map
    }

    struct TestArena {
        base: usize,
    }

    impl TestArena {
        fn open(pages: usize, budget: u64) -> Self {
            use windows_sys::Win32::System::Memory::{MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc};
            extern "system" fn nothing(_: usize) {}
            let _ = TITLE.set(Title {
                lock: 0,
                lock_fn: nothing as *const () as usize,
                unlock_fn: nothing as *const () as usize,
                used: T_USED.as_ptr() as usize,
                budget: T_BUDGET.as_ptr() as usize,
                starved: T_STARVED.as_ptr() as usize,
                peak: T_PEAK.as_ptr() as usize,
                categories: T_CATEGORIES.as_ptr() as usize,
            });
            T_USED.store(0, Relaxed);
            T_BUDGET.store(budget, Relaxed);
            T_STARVED.store(0, Relaxed);
            ASKED.store(0, Relaxed);
            let len = pages * PAGE;
            // SAFETY: reserves unbacked pages for this test arena.
            let ptr = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE, PAGE_NOACCESS) };
            assert!(!ptr.is_null(), "VirtualAlloc reserve failed");
            let base = ptr as usize;
            open(base, len);
            Self { base }
        }
    }

    impl Drop for TestArena {
        fn drop(&mut self) {
            use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
            clear_arena();
            // SAFETY: `self.base` came from `VirtualAlloc(..., MEM_RESERVE, ...)`.
            let ok = unsafe { VirtualFree(self.base as *mut _, 0, MEM_RELEASE) };
            assert_ne!(ok, 0, "VirtualFree release failed");
        }
    }

    fn map_of(sizes: &[u64]) -> Vec<u8> {
        map_of_kinds(sizes, &[])
    }

    fn map_of_kinds(virtuals: &[u64], physicals: &[u64]) -> Vec<u8> {
        let mut map = vec![0u8; 16 + 24 * (virtuals.len() + physicals.len())];
        map[0] = virtuals.len() as u8;
        map[1] = physicals.len() as u8;
        for (i, size) in virtuals.iter().chain(physicals).enumerate() {
            map[16 + 24 * i + 16..16 + 24 * i + 24].copy_from_slice(&size.to_le_bytes());
        }
        map
    }

    fn single_virtual_map(size: u64) -> Vec<u8> {
        map_of(&[size])
    }

    fn single_physical_map(size: u64) -> Vec<u8> {
        map_of_kinds(&[], &[size])
    }

    fn map_dest(map: &[u8]) -> usize {
        u64::from_le_bytes(map[24..32].try_into().unwrap()) as usize
    }

    #[test]
    fn rounding_orders_and_slots_do_not_wrap_on_extreme_sizes() {
        assert_eq!(round64k_checked(0), Some(0));
        assert_eq!(round64k_checked(1), Some(PAGE as u64));
        assert_eq!(round64k_checked(PAGE as u64), Some(PAGE as u64));
        assert_eq!(round64k_checked(PAGE as u64 + 1), Some(2 * PAGE as u64));
        assert_eq!(round64k_checked(u64::MAX - 0xFFFF), Some(u64::MAX - 0xFFFF));
        assert_eq!(round64k_checked(u64::MAX - 0xFFFE), None);
        assert_eq!(round64k_checked(u64::MAX), None);

        assert_eq!(round64k(0), 0);
        assert_eq!(round64k(u64::MAX - 0xFFFE), u64::MAX & !0xFFFF);
        assert_eq!(round64k(u64::MAX), u64::MAX & !0xFFFF);

        assert_eq!(order_for(0), 0);
        assert_eq!(order_for(1), 0);
        assert_eq!(order_for(PAGE as u64), 0);
        assert_eq!(order_for(PAGE as u64 + 1), 1);
        assert_eq!(order_for((PAGE as u64) << MAX_ORDER), MAX_ORDER);
        assert_eq!(order_for(((PAGE as u64) << MAX_ORDER) + 1), MAX_ORDER + 1);
        assert_eq!(order_for(u64::MAX), MAX_ORDER + 1);

        assert_eq!(slots_for(0), 1);
        assert_eq!(slots_for(SLOT as u64), 1);
        assert_eq!(slots_for(SLOT as u64 + 1), 2);
        assert_eq!(slots_for(61441), 16);
        assert_eq!(slots_for(u64::MAX), 16);
    }

    #[test]
    fn buddy_and_state_reject_invalid_orders_and_zero_byte_blocks() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut buddy = Buddy::new(8);
        assert_eq!(buddy.take(MAX_ORDER + 1), None);
        buddy.give(0, MAX_ORDER + 1);
        assert_eq!(buddy.take(0), Some(0));

        let mut st = State::new(0x1_0000, 8);
        assert_eq!(st.block(0, Kind::Cpu), Err(Refusal::Room));
        assert_eq!(st.block(u64::MAX, Kind::Cpu), Err(Refusal::Room));
        assert_eq!(st.block(((PAGE as u64) << MAX_ORDER) + 1, Kind::Cpu), Err(Refusal::Room));
        assert!(st.blocks.is_empty());
        assert_eq!(st.buddy.take(3), Some(0));
    }

    #[test]
    fn small_page_budget_gate_refuses_partial_headroom_and_saturates_counts() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let breaches_before = BREACHES.load(Relaxed);
        let _arena = TestArena::open(4, 2 * PAGE as u64);

        let mut small_a = single_virtual_map(SLOT as u64);
        let mut gpu_small = single_physical_map(SLOT as u64);

        // SAFETY: valid single-chunk maps for the duration of each call.
        assert!(unsafe { alloc_map(small_a.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), PAGE as u64);

        // At budget minus 32 KiB, `State::slots` reuses an existing small page
        // without changing `used`, while allocating a new small page is refused.
        let near_cap = 2 * PAGE as u64 - PAGE as u64 / 2;
        T_USED.store(near_cap, Relaxed);
        {
            let t = Locked::take();
            let mut g = state();
            let st = g.as_mut().expect("test arena open");
            let reused = st.slots(&t, 1, false, 0).expect("existing CPU small page should be reused");
            assert_eq!(T_USED.load(Relaxed), near_cap);
            assert_eq!(st.slots(&t, 1, true, 0), Err(Refusal::Budget));
            assert_eq!(T_USED.load(Relaxed), near_cap);
            st.unslot(&t, reused, 1, "test slot reuse cleanup");
            assert_eq!(T_USED.load(Relaxed), near_cap);
        }
        // SAFETY: as above.
        assert!(!unsafe { alloc_map(gpu_small.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), near_cap);

        // Above budget must also refuse a new small page.
        T_USED.store(3 * PAGE as u64, Relaxed);
        // SAFETY: as above.
        assert!(!unsafe { alloc_map(gpu_small.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), 3 * PAGE as u64);

        // Positive control: exact 64 KiB remaining admits the new small page.
        T_USED.store(PAGE as u64, Relaxed);
        // SAFETY: as above.
        assert!(unsafe { alloc_map(gpu_small.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), 2 * PAGE as u64);

        // Emptying a small page or freeing a block below 64 KiB saturates `used` at 0.
        T_USED.store(PAGE as u64 / 2, Relaxed);
        // SAFETY: `small_a` holds a live slot in the CPU small page.
        unsafe { free_map(small_a.as_mut_ptr()) };
        assert_eq!(T_USED.load(Relaxed), 0);
        // SAFETY: `gpu_small` is live.
        unsafe { free_map(gpu_small.as_mut_ptr()) };
        assert_eq!(T_USED.load(Relaxed), 0);

        let mut block = single_virtual_map(PAGE as u64);
        // SAFETY: valid 1-page block map.
        assert!(unsafe { alloc_map(block.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), PAGE as u64);
        T_USED.store(PAGE as u64 / 2, Relaxed);
        // SAFETY: `block` is live.
        unsafe { free_map(block.as_mut_ptr()) };
        assert_eq!(T_USED.load(Relaxed), 0);

        // Near u64::MAX, `State::slots` refuses instead of overflowing `used + PAGE`.
        T_BUDGET.store(u64::MAX, Relaxed);
        T_USED.store(u64::MAX - PAGE as u64 / 2, Relaxed);
        {
            let t = Locked::take();
            let mut g = state();
            let st = g.as_mut().expect("test arena open");
            assert_eq!(st.slots(&t, 1, true, 0), Err(Refusal::Budget));
            assert_eq!(T_USED.load(Relaxed), u64::MAX - PAGE as u64 / 2);
        }

        assert_eq!(BREACHES.load(Relaxed), breaches_before);
    }

    #[test]
    fn unlowered_small_page_budget_counts_uncommitted_blocks() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let breaches_before = BREACHES.load(Relaxed);
        let _arena = TestArena::open(4, 2 * PAGE as u64);

        // The estimate is exactly 128 KiB: one 64 KiB block and two small
        // chunks whose slots round to one page. In reality CPU and GPU small
        // chunks need separate pages, so the second page must be refused.
        let mut map = map_of_kinds(&[PAGE as u64, SLOT as u64], &[SLOT as u64]);
        // SAFETY: map is live for the duration of the call.
        assert!(!unsafe { alloc_map(map.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), 0, "the partial map is rolled back");
        assert_eq!(T_BUDGET.load(Relaxed), 2 * PAGE as u64, "unlowered budget is not lent");
        assert_eq!(T_STARVED.load(Relaxed), 0, "an unlowered budget is not starved");

        // Positive control: the same mixed map must succeed when the budget
        // covers its actual charge (one block plus separate CPU and GPU pages).
        drop(_arena);
        let _arena = TestArena::open(4, 3 * PAGE as u64);
        let mut fitting_map = map_of_kinds(&[PAGE as u64, SLOT as u64], &[SLOT as u64]);
        // SAFETY: fitting_map is live for the duration of the call.
        assert!(unsafe { alloc_map(fitting_map.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), (3 * PAGE) as u64);
        assert_eq!(T_BUDGET.load(Relaxed), 3 * PAGE as u64, "unlowered budget is not lent");
        // SAFETY: fitting_map was successfully allocated above.
        unsafe { free_map(fitting_map.as_mut_ptr()) };
        assert_eq!(
            T_USED.load(Relaxed),
            0,
            "freeing the positive control returns all charged pages"
        );
        assert_eq!(BREACHES.load(Relaxed), breaches_before);
    }

    #[test]
    fn alloc_map_rejects_overflowing_chunk_estimates_without_wrapping() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let refused_before = FRAME[REFUSED_BUDGET].load(Relaxed);
        let _arena = TestArena::open(4, 2 * PAGE as u64);

        let mut max_chunk = single_virtual_map(u64::MAX);
        // SAFETY: valid 1-chunk map with overflowing size.
        assert!(!unsafe { alloc_map(max_chunk.as_mut_ptr()) });
        assert_eq!(FRAME[REFUSED_BUDGET].load(Relaxed), refused_before + 1);
        assert_eq!(T_STARVED.load(Relaxed), 0);

        let mut sum_overflow = map_of(&[0x8000_0000_0001_0000, 0x8000_0000_0000_0000]);
        // SAFETY: valid 2-chunk map whose block sum overflows u64.
        assert!(!unsafe { alloc_map(sum_overflow.as_mut_ptr()) });
        assert_eq!(FRAME[REFUSED_BUDGET].load(Relaxed), refused_before + 2);
        assert_eq!(T_STARVED.load(Relaxed), 0);

        let mut total_overflow = map_of(&[0xFFFF_FFFF_FFFF_0000, SLOT as u64]);
        // SAFETY: valid 2-chunk map whose block + small total overflows u64.
        assert!(!unsafe { alloc_map(total_overflow.as_mut_ptr()) });
        assert_eq!(FRAME[REFUSED_BUDGET].load(Relaxed), refused_before + 3);
        assert_eq!(T_STARVED.load(Relaxed), 0);

        // When `used + total` overflows u64, the budget check refuses and marks starved
        // instead of wrapping below `budget`.
        T_USED.store(PAGE as u64, Relaxed);
        T_BUDGET.store(2 * PAGE as u64, Relaxed);
        let mut huge_chunk = single_virtual_map(0xFFFF_FFFF_FFFF_0000);
        // SAFETY: valid 1-chunk map.
        assert!(!unsafe { alloc_map(huge_chunk.as_mut_ptr()) });
        assert_eq!(FRAME[REFUSED_BUDGET].load(Relaxed), refused_before + 4);
        assert_eq!(T_STARVED.load(Relaxed), 1);

        // Positive control: a valid map succeeds once headroom exists.
        T_USED.store(0, Relaxed);
        T_STARVED.store(0, Relaxed);
        let mut ok_map = single_virtual_map(PAGE as u64);
        // SAFETY: valid 1-page map.
        assert!(unsafe { alloc_map(ok_map.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), PAGE as u64);
        // SAFETY: `ok_map` is live.
        unsafe { free_map(ok_map.as_mut_ptr()) };
        assert_eq!(T_USED.load(Relaxed), 0);
    }

    #[test]
    fn free_map_and_page_of_reject_overflowing_sizes_and_high_addresses() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let breaches_before = BREACHES.load(Relaxed);
        let _arena = TestArena::open(4, 4 * PAGE as u64);

        let mut map_block = single_virtual_map(PAGE as u64);
        let mut map_small = single_virtual_map(SLOT as u64);
        // SAFETY: valid 1-chunk maps.
        assert!(unsafe { alloc_map(map_block.as_mut_ptr()) });
        // SAFETY: as above.
        assert!(unsafe { alloc_map(map_small.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), 2 * PAGE as u64);

        let block_addr = map_dest(&map_block);
        let small_addr = map_dest(&map_small);

        let mut bad_size = free_map_of(&[(block_addr, u64::MAX)]);
        // SAFETY: valid map buffer for testing rejected free.
        unsafe { free_map(bad_size.as_mut_ptr()) };
        assert_eq!(BREACHES.load(Relaxed), breaches_before + 1);
        assert_eq!(T_USED.load(Relaxed), 2 * PAGE as u64);
        assert_eq!(state().as_ref().expect("arena open").blocks.len(), 1);

        let high_addr = small_addr.checked_add(1usize << 48).expect("64-bit address fits +2^48");
        assert_eq!(state().as_ref().expect("arena open").page_of(high_addr), None);
        let mut bad_addr = free_map_of(&[(high_addr, SLOT as u64)]);
        // SAFETY: valid map buffer for testing rejected high-address free.
        unsafe { free_map(bad_addr.as_mut_ptr()) };
        assert_eq!(BREACHES.load(Relaxed), breaches_before + 2);
        assert_eq!(T_USED.load(Relaxed), 2 * PAGE as u64);
        assert_eq!(state().as_ref().expect("arena open").small.len(), 1);

        // Positive control: the live allocations free cleanly.
        // SAFETY: both maps are still live.
        unsafe {
            free_map(map_block.as_mut_ptr());
            free_map(map_small.as_mut_ptr());
        }
        assert_eq!(T_USED.load(Relaxed), 0);
        assert_eq!(BREACHES.load(Relaxed), breaches_before + 2);
        assert!(state().as_ref().is_some_and(|s| s.blocks.is_empty() && s.small.is_empty()));
    }

    #[test]
    fn trim_rejects_overflowing_sizes_addresses_and_oversized_kept() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let breaches_before = BREACHES.load(Relaxed);
        let _arena = TestArena::open(4, 4 * PAGE as u64);

        let mut block_a = single_virtual_map(PAGE as u64);
        let mut block_b = single_virtual_map(PAGE as u64);
        // SAFETY: valid 1-page block maps.
        assert!(unsafe { alloc_map(block_a.as_mut_ptr()) });
        // SAFETY: as above.
        assert!(unsafe { alloc_map(block_b.as_mut_ptr()) });
        let addr_a = map_dest(&block_a);

        {
            let t = Locked::take();
            let mut g = state();
            let st = g.as_mut().expect("arena open");

            trim(st, &t, addr_a, u64::MAX, 1);
            assert_eq!(BREACHES.load(Relaxed), breaches_before + 1);
            assert_eq!(st.blocks.len(), 2);
            assert!(st.small.is_empty());

            trim(st, &t, addr_a, PAGE as u64, 17);
            assert_eq!(BREACHES.load(Relaxed), breaches_before + 2);
            assert_eq!(st.blocks.len(), 2);
            assert!(st.small.is_empty());

            trim(st, &t, usize::MAX - 100, (2 * SLOT) as u64, 1);
            assert_eq!(BREACHES.load(Relaxed), breaches_before + 4);
            assert_eq!(st.blocks.len(), 2);
            assert!(st.small.is_empty());

            // Positive control: valid 8-slot trim converts `block_a` to a small page.
            trim(st, &t, addr_a, PAGE as u64, 8);
            assert_eq!(BREACHES.load(Relaxed), breaches_before + 4);
            assert_eq!(st.blocks.len(), 1);
            assert_eq!(st.small.len(), 1);
            st.unslot(&t, addr_a, 8, "test cleanup");
        }

        // SAFETY: `block_b` is live.
        unsafe { free_map(block_b.as_mut_ptr()) };
        assert_eq!(T_USED.load(Relaxed), 0);
        assert_eq!(BREACHES.load(Relaxed), breaches_before + 4);
    }

    #[test]
    fn open_and_arena_queries_reject_invalid_and_overflowing_ranges() {
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc, VirtualFree};

        struct ArenaGuard(Option<usize>);
        impl Drop for ArenaGuard {
            fn drop(&mut self) {
                clear_arena();
                if let Some(base) = self.0.take() {
                    // SAFETY: `base` was reserved with `VirtualAlloc(..., MEM_RESERVE, ...)`.
                    let ok = unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
                    assert_ne!(ok, 0, "VirtualFree release failed");
                }
            }
        }

        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut guard = ArenaGuard(None);
        ASKED.store(0, Relaxed);

        assert_eq!(arena_pages(0), None);
        assert_eq!(arena_pages(PAGE - 1), None);
        assert_eq!(arena_pages(PAGE), Some(1));
        assert_eq!(arena_pages(PAGE + 4096), Some(1));
        let too_many_pages = (u64::from(u32::MAX) + 1) * PAGE as u64;
        if let Ok(len) = usize::try_from(too_many_pages) {
            assert_eq!(arena_pages(len), None);
        }

        open(0x10_0000, 0);
        assert!(!meets_window(0x10_0000, 1));
        assert!(!in_arena(0x10_0000, 1));
        assert!(state().is_none());

        open(0x10_0000, PAGE - 1);
        assert!(!meets_window(0x10_0000, 1));
        assert!(!in_arena(0x10_0000, 1));
        assert!(state().is_none());

        let high = usize::MAX - PAGE + 1;
        open(high, 2 * PAGE);
        assert!(!meets_window(high as u64, 1));
        assert!(!in_arena(high, 1));
        assert!(state().is_none());

        // Guarded against overflowing `ARENA` / `RESERVED` bounds if ever populated.
        ARENA[0].store(high, Relaxed);
        ARENA[1].store(2 * PAGE, Ordering::Release);
        RESERVED.store(2 * PAGE, Ordering::Release);
        assert!(!meets_window((usize::MAX - 10) as u64, 1));
        assert!(!in_arena(usize::MAX - 10, 1));
        clear_arena();

        // Positive control: a valid non-page-multiple reservation exposes whole pages in
        // `in_arena` and full reservation in `meets_window`.
        let len = 2 * PAGE + 4096;
        // SAFETY: reserves `len` bytes of unbacked address space for this test.
        let ptr = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE, PAGE_NOACCESS) };
        assert!(!ptr.is_null(), "VirtualAlloc reserve failed");
        let base = ptr as usize;
        guard.0 = Some(base);
        open(base, len);
        assert!(in_arena(base, 2 * PAGE));
        assert!(!in_arena(base, len));
        assert!(meets_window(base as u64 + 2 * PAGE as u64, 4096));
    }

    #[test]
    fn a_refusal_streak_yields_past_its_threshold_and_ends_at_a_hand_out() {
        use super::{REFUSAL_YIELD_AFTER, refusal_streak};
        let mut streak = 0;
        for _ in 0..REFUSAL_YIELD_AFTER {
            let (next, yield_now) = refusal_streak(streak, false);
            assert!(!yield_now);
            streak = next;
        }
        assert_eq!(refusal_streak(streak, false), (REFUSAL_YIELD_AFTER + 1, true));
        assert_eq!(refusal_streak(streak + 1, true), (0, false));
        assert_eq!(refusal_streak(u32::MAX, false), (u32::MAX, true));
    }

    thread_local! {
        static COMMIT_ERROR: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
    }

    pub(super) fn forced_commit_error() -> Option<std::io::Error> {
        COMMIT_ERROR.with(std::cell::Cell::take).map(std::io::Error::from_raw_os_error)
    }

    fn fail_next_commit(code: i32) {
        COMMIT_ERROR.with(|c| c.set(Some(code)));
    }

    #[test]
    fn a_commit_refused_at_the_limit_starves_the_title_and_is_counted() {
        use larp_core::commit::{ERROR_COMMITMENT_LIMIT, Subsystem, last_failure};
        const OTHER_ERROR: i32 = 487;
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _arena = TestArena::open(4, (4 * PAGE) as u64);
        let at_limit = || FRAME[REFUSED_COMMIT].load(Relaxed);
        let before = at_limit();

        let mut block = map_of(&[(2 * PAGE) as u64]);
        fail_next_commit(ERROR_COMMITMENT_LIMIT);
        assert!(!unsafe { alloc_map(block.as_mut_ptr()) });
        assert!(forced_commit_error().is_none());
        assert_eq!(T_STARVED.load(Relaxed), 1);
        assert_eq!(at_limit() - before, 1);
        assert_eq!(T_USED.load(Relaxed), 0);
        assert!(last_failure().is_some_and(|f| f.subsystem == Subsystem::Pager && f.os_error == ERROR_COMMITMENT_LIMIT));

        T_STARVED.store(0, Relaxed);
        let mut small = map_of(&[SLOT as u64]);
        fail_next_commit(ERROR_COMMITMENT_LIMIT);
        assert!(!unsafe { alloc_map(small.as_mut_ptr()) });
        assert!(forced_commit_error().is_none());
        assert_eq!(T_STARVED.load(Relaxed), 1);
        assert_eq!(at_limit() - before, 2);

        T_STARVED.store(0, Relaxed);
        fail_next_commit(OTHER_ERROR);
        assert!(!unsafe { alloc_map(block.as_mut_ptr()) });
        assert!(forced_commit_error().is_none());
        assert_eq!(T_STARVED.load(Relaxed), 0);
        assert_eq!(at_limit() - before, 2);

        assert!(unsafe { alloc_map(block.as_mut_ptr()) });
        assert_eq!(T_USED.load(Relaxed), 2 * PAGE as u64);
        unsafe { free_map(block.as_mut_ptr()) };
        assert_eq!(T_USED.load(Relaxed), 0);
    }

    struct HeadroomGuard;
    impl Drop for HeadroomGuard {
        fn drop(&mut self) {
            TEST_HEADROOM.store(TEST_HEADROOM_LIVE, Relaxed);
        }
    }

    fn with_headroom(bytes: Option<u64>) -> HeadroomGuard {
        TEST_HEADROOM.store(bytes.unwrap_or(TEST_HEADROOM_NONE), Relaxed);
        HeadroomGuard
    }

    #[test]
    fn warm_cap_scales_with_system_commit_headroom() {
        assert_eq!(warm_cap_for_headroom(None), WARM_CAP_NORMAL);
        assert_eq!(warm_cap_for_headroom(Some(16 << 30)), WARM_CAP_NORMAL);
        assert_eq!(warm_cap_for_headroom(Some(HEADROOM_LOW)), WARM_CAP_NORMAL);
        assert_eq!(warm_cap_for_headroom(Some(HEADROOM_LOW - 1)), WARM_CAP_LOW);
        assert_eq!(warm_cap_for_headroom(Some(HEADROOM_CRITICAL)), WARM_CAP_LOW);
        assert_eq!(warm_cap_for_headroom(Some(HEADROOM_CRITICAL - 1)), WARM_CAP_CRITICAL);
        assert_eq!(warm_cap_for_headroom(Some(0)), WARM_CAP_CRITICAL);
    }

    #[test]
    fn warm_pool_reuses_lifo_within_order_and_evicts_oldest_globally() {
        let mut pool = WarmPool::new();
        assert!(pool.is_empty());
        pool.push(1, 0, 1);
        pool.push(2, 1, 2);
        pool.push(5, 0, 1);
        assert_eq!(pool.bytes(), 4 * PAGE as u64);

        // LIFO within order 0 pops page 5 before page 1.
        assert_eq!(pool.pop_for(0, 1), Some((5, 1)));
        assert_eq!(pool.bytes(), 3 * PAGE as u64);

        // New push at order 2 gets seq 3; global oldest is order 0 (page 1), then order 1 (page 2).
        pool.push(8, 2, 4);
        assert_eq!(pool.bytes(), 7 * PAGE as u64);
        let mut pending = Vec::new();
        assert!(pool.evict_oldest(&mut pending));
        assert!(pool.evict_oldest(&mut pending));
        assert_eq!(
            pending.iter().map(|p| (p.page, p.order, p.committed)).collect::<Vec<_>>(),
            vec![(1, Some(0), 1), (2, Some(1), 2)]
        );
        assert_eq!(pool.bytes(), 4 * PAGE as u64);

        pool.evict_over(0, &mut pending);
        assert!(pool.is_empty());
        assert_eq!(pool.bytes(), 0);
        assert_eq!(pending.len(), 3);
    }

    #[test]
    fn warm_pool_exact_match_and_eviction_are_o1_with_mixed_committed_sizes() {
        let mut guards = WarmPool::new();
        assert!(!guards.push(0, MAX_ORDER + 1, 1));
        assert!(!guards.push(0, 2, 0));
        assert!(!guards.push(0, 2, 5));
        guards.assert_invariants();

        // Order 0 always has committed == 1 and never populates `by_exact`.
        let mut order0 = WarmPool::new();
        for p in 0..32u32 {
            assert!(order0.push(p, 0, 1));
        }
        assert!(order0.by_exact.is_empty());
        assert_eq!(order0.pop_for(0, 1), Some((31, 1)));
        assert!(order0.by_exact.is_empty());
        order0.assert_invariants();

        // Exact LIFO reuse when newest entry differs, fallback LIFO on miss, and global eviction.
        let mut exact = WarmPool::new();
        assert!(exact.push(100, 3, 5));
        assert!(exact.push(101, 0, 1));
        assert!(exact.push(102, 3, 5));
        assert!(exact.push(103, 1, 2));
        assert!(exact.push(104, 3, 8));
        exact.assert_invariants();

        assert_eq!(exact.pop_for(3, 5), Some((102, 5)));
        exact.assert_invariants();
        assert_eq!(exact.pop_for(3, 5), Some((100, 5)));
        exact.assert_invariants();

        assert!(exact.push(105, 3, 7));
        assert_eq!(exact.pop_for(3, 6), Some((105, 7)));
        exact.assert_invariants();

        let mut evicted = Vec::new();
        assert!(exact.evict_oldest(&mut evicted));
        assert!(exact.evict_oldest(&mut evicted));
        assert!(exact.evict_oldest(&mut evicted));
        assert!(!exact.evict_oldest(&mut evicted));
        assert_eq!(
            evicted.iter().map(|p| (p.page, p.order, p.committed)).collect::<Vec<_>>(),
            vec![(101, Some(0), 1), (103, Some(1), 2), (104, Some(3), 8)]
        );
        exact.assert_invariants();

        // Populate 4,096 mixed-committed blocks across orders 0..=4.
        let mut large = WarmPool::new();
        for i in 0..4096u32 {
            let order = (i % 5) as usize;
            let committed = 1 + (i % (1u32 << order));
            assert!(large.push(i * 16, order, committed));
        }
        large.assert_invariants();
        assert!(large.push(70_000, 4, 3));
        // Latest i with i % 5 == 4 in 0..4096 is 4094 (committed = 1 + (4094 % 16) = 15).
        assert_eq!(large.pop_for(4, 15), Some((4094 * 16, 15)));
        large.assert_invariants();
        let mut drained = Vec::new();
        assert_eq!(large.drain_all(&mut drained), 4096);
        assert!(large.is_empty());
        assert_eq!(drained[0].page, 0);
        assert_eq!(drained.last().unwrap().page, 70_000);
        large.assert_invariants();

        // Deterministic seeded sequence of 5,000 push/pop/evict ops against a shadow oracle.
        let mut pool = WarmPool::new();
        let mut model: Vec<(u32, usize, u32)> = Vec::new();
        let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next_page = 1u32;
        for _ in 0..5000usize {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let action = rng % 10;
            if action < 5 || model.len() < 32 {
                let order = ((rng >> 8) % 5) as usize;
                let max_c = 1u32 << order;
                let committed = 1 + (((rng >> 16) as u32) % max_c);
                let page = next_page;
                next_page += 1;
                assert!(pool.push(page, order, committed));
                model.push((page, order, committed));
            } else if action < 8 {
                let order = ((rng >> 8) % 5) as usize;
                let max_c = 1u32 << order;
                let needed = 1 + (((rng >> 16) as u32) % max_c);
                let expected = model
                    .iter()
                    .rposition(|&(_, o, c)| o == order && c == needed)
                    .or_else(|| model.iter().rposition(|&(_, o, _)| o == order))
                    .map(|idx| {
                        let (p, _, c) = model.remove(idx);
                        (p, c)
                    });
                assert_eq!(pool.pop_for(order, needed), expected);
            } else {
                let mut pend = Vec::new();
                if model.is_empty() {
                    assert!(!pool.evict_oldest(&mut pend));
                } else {
                    assert!(pool.evict_oldest(&mut pend));
                    let (p, o, c) = model.remove(0);
                    assert_eq!((pend[0].page, pend[0].order, pend[0].committed), (p, Some(o), c));
                }
            }
            pool.assert_invariants();
        }
        let mut final_pend = Vec::new();
        let got_drained = pool.drain_all(&mut final_pend);
        assert_eq!(got_drained as usize, model.len());
        for (got, exp) in final_pend.iter().zip(model.iter()) {
            assert_eq!((got.page, got.order, got.committed), (exp.0, Some(exp.1), exp.2));
        }
        pool.assert_invariants();
        assert!(pool.push(999, 2, 3));
        pool.assert_invariants();
    }

    #[test]
    fn warm_pool_reuses_real_arena_blocks_and_small_pages_without_commit_churn() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _headroom = with_headroom(Some(8 << 30));
        let _arena = TestArena::open(8, 16 * PAGE as u64);

        let commits0 = FRAME[COMMITS].load(Relaxed);
        let decommits0 = FRAME[DECOMMITS].load(Relaxed);
        let hits0 = FRAME[WARM_HITS].load(Relaxed);
        let misses0 = FRAME[WARM_MISSES].load(Relaxed);
        let committed0 = COMMITTED.load(Relaxed);

        let mut map = map_of(&[2 * PAGE as u64, SLOT as u64]);
        // SAFETY: valid test map header and chunk array.
        assert!(unsafe { alloc_map(map.as_mut_ptr()) });
        let first_block = u64::from_le_bytes(map[24..32].try_into().unwrap());
        let first_small = u64::from_le_bytes(map[48..56].try_into().unwrap());
        assert_eq!(FRAME[WARM_MISSES].load(Relaxed), misses0 + 2);
        assert_eq!(FRAME[COMMITS].load(Relaxed), commits0 + 2);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 3 * PAGE as u64);

        // SAFETY: map holds the live allocations from above.
        unsafe { free_map(map.as_mut_ptr()) };
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits0);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 3 * PAGE as u64);

        // Re-allocating must hit LIFO warm entries with zero commit/decommit syscalls.
        let mut map2 = map_of(&[2 * PAGE as u64, SLOT as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(map2.as_mut_ptr()) });
        assert_eq!(u64::from_le_bytes(map2[24..32].try_into().unwrap()), first_block);
        assert_eq!(u64::from_le_bytes(map2[48..56].try_into().unwrap()), first_small);
        assert_eq!(FRAME[WARM_HITS].load(Relaxed), hits0 + 2);
        assert_eq!(FRAME[COMMITS].load(Relaxed), commits0 + 2);
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits0);

        // SAFETY: map2 is live.
        unsafe { free_map(map2.as_mut_ptr()) };
    }

    #[test]
    fn warm_pool_handles_partial_tail_commit_and_shrinking_reuse() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _headroom = with_headroom(Some(8 << 30));
        let _arena = TestArena::open(8, 16 * PAGE as u64);

        let commits0 = FRAME[COMMITS].load(Relaxed);
        let decommits0 = FRAME[DECOMMITS].load(Relaxed);
        let hits0 = FRAME[WARM_HITS].load(Relaxed);
        let committed0 = COMMITTED.load(Relaxed);

        let mut grow_map = map_of(&[3 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(grow_map.as_mut_ptr()) });
        let base_addr = u64::from_le_bytes(grow_map[24..32].try_into().unwrap());
        // SAFETY: live map.
        unsafe { free_map(grow_map.as_mut_ptr()) };
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 3 * PAGE as u64);

        // Growing from 3 pages to 4 pages in order 2 hits warm and commits only the 4th page.
        let mut full_map = map_of(&[4 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(full_map.as_mut_ptr()) });
        assert_eq!(u64::from_le_bytes(full_map[24..32].try_into().unwrap()), base_addr);
        assert_eq!(FRAME[WARM_HITS].load(Relaxed), hits0 + 1);
        assert_eq!(FRAME[COMMITS].load(Relaxed), commits0 + 2);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 4 * PAGE as u64);
        // SAFETY: live map.
        unsafe { free_map(full_map.as_mut_ptr()) };

        // Shrinking from 4 pages back to 3 pages in order 2 hits warm and trims the 4th page.
        let mut shrink_map = map_of(&[3 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(shrink_map.as_mut_ptr()) });
        assert_eq!(u64::from_le_bytes(shrink_map[24..32].try_into().unwrap()), base_addr);
        assert_eq!(FRAME[WARM_HITS].load(Relaxed), hits0 + 2);
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits0 + 1);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 3 * PAGE as u64);

        // SAFETY: live map.
        unsafe { free_map(shrink_map.as_mut_ptr()) };
        assert_eq!(state().as_ref().expect("open").counted, 0);
    }

    #[test]
    fn warm_pool_evicts_on_critical_headroom_and_drains_on_buddy_miss_and_drop() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _headroom = with_headroom(Some(8 << 30));
        let arena = TestArena::open(4, 16 * PAGE as u64);
        let committed0 = COMMITTED.load(Relaxed);

        // Fragment all 4 pages with four 1-page warm entries.
        let mut four_ones = map_of(&[PAGE as u64, PAGE as u64, PAGE as u64, PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(four_ones.as_mut_ptr()) });
        // SAFETY: live map.
        unsafe { free_map(four_ones.as_mut_ptr()) };
        assert_eq!(state().as_ref().expect("open").warm.bytes(), 4 * PAGE as u64);

        // Allocating one 4-page block (order 2) stages warm reclaim and retries without refusal.
        let decommits_before_drain = FRAME[DECOMMITS].load(Relaxed);
        let refused_room0 = FRAME[REFUSED_ROOM].load(Relaxed);
        let mut whole = map_of(&[4 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(whole.as_mut_ptr()) });
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits_before_drain + 4);
        assert_eq!(FRAME[REFUSED_ROOM].load(Relaxed), refused_room0);
        assert_eq!(state().as_ref().expect("open").warm.bytes(), 0);

        // Under critical headroom (< 3 GiB), free_map stages deferred decommit outside locks.
        TEST_HEADROOM.store(HEADROOM_CRITICAL - 1, Relaxed);
        let decommits_before_crit = FRAME[DECOMMITS].load(Relaxed);
        // SAFETY: live map.
        unsafe { free_map(whole.as_mut_ptr()) };
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits_before_crit + 1);
        assert_eq!(COMMITTED.load(Relaxed), committed0);

        // Re-warm under healthy headroom, then verify Drop decommits cleanly before MEM_RELEASE.
        TEST_HEADROOM.store(8 << 30, Relaxed);
        let mut rewarm = map_of(&[2 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(rewarm.as_mut_ptr()) });
        // SAFETY: live map.
        unsafe { free_map(rewarm.as_mut_ptr()) };
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 2 * PAGE as u64);

        drop(arena);
        assert_eq!(COMMITTED.load(Relaxed), committed0);
    }

    fn query_page_state(addr: usize) -> u32 {
        use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
        let mut mbi = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::uninit();
        // SAFETY: `mbi` is writable for `size_of::<MEMORY_BASIC_INFORMATION>()`.
        let queried = unsafe {
            VirtualQuery(addr as *const _, mbi.as_mut_ptr(), std::mem::size_of::<MEMORY_BASIC_INFORMATION>())
        };
        assert_ne!(queried, 0, "VirtualQuery failed");
        // SAFETY: initialized by `VirtualQuery`.
        unsafe { mbi.assume_init() }.State
    }

    #[test]
    fn reopening_same_base_waits_for_in_flight_decommit_batch() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc, VirtualFree};

        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _headroom = with_headroom(Some(8 << 30));
        let len = 4 * PAGE;
        // SAFETY: dedicated reserved range released after `clear_arena()`.
        let ptr = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE, PAGE_NOACCESS) };
        assert!(!ptr.is_null(), "VirtualAlloc reserve failed");
        let base = ptr as usize;

        struct RawArena(usize);
        impl Drop for RawArena {
            fn drop(&mut self) {
                clear_arena();
                // SAFETY: `self.0` was reserved above and `clear_arena()` drained batches.
                let ok = unsafe { VirtualFree(self.0 as *mut _, 0, MEM_RELEASE) };
                assert_ne!(ok, 0, "VirtualFree release failed");
            }
        }
        let _guard = RawArena(base);
        let _arena = TestArena::open(4, 16 * PAGE as u64);
        clear_arena();
        T_USED.store(0, Relaxed);
        T_BUDGET.store(16 * PAGE as u64, Relaxed);
        open(base, len);

        let committed0 = COMMITTED.load(Relaxed);
        let mut first = map_of(&[PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(first.as_mut_ptr()) });
        let batch = {
            let mut g = state();
            let st = g.as_mut().expect("open");
            assert!(st.unblock_with_cap(base, PAGE as u64, Kind::Cpu, "test", 0).is_some());
            T_USED.store(0, Relaxed);
            st.take_pending()
        };
        assert!(batch.is_some());

        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _ = entered_tx.send(());
            open(base, len);
            let mut reopen_map = map_of(&[PAGE as u64]);
            // SAFETY: valid test map.
            let ok = unsafe { alloc_map(reopen_map.as_mut_ptr()) };
            let _ = done_tx.send(ok);
        });

        entered_rx.recv().unwrap();
        assert!(
            done_rx.recv_timeout(Duration::from_millis(80)).is_err(),
            "same-base open must wait while an old decommit batch is in flight"
        );
        finish_decommits(batch);
        assert!(done_rx.recv_timeout(Duration::from_secs(5)).unwrap());
        worker.join().unwrap();

        assert_eq!(query_page_state(base), MEM_COMMIT);
        assert_eq!(state().as_ref().expect("open").counted, PAGE as u64);
        assert_eq!(T_USED.load(Relaxed), PAGE as u64);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + PAGE as u64);
    }

    #[test]
    fn shrinking_reuse_rollback_absorbs_pending_tail_and_success_trims_outside_locks() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE};

        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _headroom = with_headroom(Some(8 << 30));
        let _arena = TestArena::open(8, 16 * PAGE as u64);
        let committed0 = COMMITTED.load(Relaxed);

        let mut four = map_of(&[4 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(four.as_mut_ptr()) });
        let base_addr = u64::from_le_bytes(four[24..32].try_into().unwrap()) as usize;
        // SAFETY: live map.
        unsafe { free_map(four.as_mut_ptr()) };

        // Map fails on second chunk after chunk 0 shrinks 4->3; rollback must absorb the tail.
        let decommits0 = FRAME[DECOMMITS].load(Relaxed);
        let mut fail_after_shrink = map_of(&[3 * PAGE as u64, 10 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(!unsafe { alloc_map(fail_after_shrink.as_mut_ptr()) });
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits0);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 4 * PAGE as u64);
        assert_eq!(state().as_ref().expect("open").warm.bytes(), 4 * PAGE as u64);

        // Successful shrinking reuse trims the 4th page outside locks before returning.
        let mut three = map_of(&[3 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(three.as_mut_ptr()) });
        assert_eq!(u64::from_le_bytes(three[24..32].try_into().unwrap()) as usize, base_addr);
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits0 + 1);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 3 * PAGE as u64);
        for p in 0..3 {
            assert_eq!(query_page_state(base_addr + p * PAGE), MEM_COMMIT);
        }
        assert_eq!(query_page_state(base_addr + 3 * PAGE), MEM_RESERVE);

        // SAFETY: live map.
        unsafe { free_map(three.as_mut_ptr()) };
    }

    #[test]
    fn critical_headroom_with_completed_resting_block_preserves_matching_warm_block() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _headroom = with_headroom(Some(8 << 30));
        let _arena = TestArena::open(8, 16 * PAGE as u64);
        let committed0 = COMMITTED.load(Relaxed);

        // Warm one matching 2-page block and commit a separate 1-page block to rest in `resting`.
        let mut setup = map_of(&[2 * PAGE as u64, PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(setup.as_mut_ptr()) });
        let warm_addr = u64::from_le_bytes(setup[24..32].try_into().unwrap()) as usize;
        let rest_addr = u64::from_le_bytes(setup[48..56].try_into().unwrap()) as usize;

        {
            let mut g = state();
            let st = g.as_mut().expect("open");
            let freed = st.unblock_with_cap(warm_addr, 2 * PAGE as u64, Kind::Cpu, "warm", 8 << 30);
            assert!(freed.is_some());
            let rest_page = st.page_of(rest_addr).expect("valid rest page");
            let b = st.blocks.remove(&rest_page).expect("live rest block");
            st.resting.push((rest_page, b.order as usize, b.committed));
            st.counted = st.counted.saturating_sub(PAGE as u64);
        }
        T_USED.store(0, Relaxed);

        TEST_HEADROOM.store(HEADROOM_CRITICAL - 1, Relaxed);
        let hits0 = FRAME[WARM_HITS].load(Relaxed);
        let commits0 = FRAME[COMMITS].load(Relaxed);
        let decommits0 = FRAME[DECOMMITS].load(Relaxed);
        let mut req = map_of(&[2 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(req.as_mut_ptr()) });
        assert_eq!(u64::from_le_bytes(req[24..32].try_into().unwrap()) as usize, warm_addr);
        assert_eq!(FRAME[WARM_HITS].load(Relaxed), hits0 + 1);
        assert_eq!(FRAME[COMMITS].load(Relaxed), commits0);
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits0 + 1);
        assert_eq!(state().as_ref().expect("open").warm.bytes(), 0);
        assert_eq!(COMMITTED.load(Relaxed), committed0 + 2 * PAGE as u64);

        // SAFETY: live map.
        unsafe { free_map(req.as_mut_ptr()) };
    }

    #[test]
    fn warm_reuse_by_earlier_chunk_reclaims_for_buddy_coalescing_without_refusal() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _headroom = with_headroom(Some(8 << 30));
        let arena = TestArena::open(4, 16 * PAGE as u64);

        // Allocate four 1-page blocks cleanly at pages 0, 1, 2, 3.
        let mut p0 = map_of(&[PAGE as u64]);
        let mut p1 = map_of(&[PAGE as u64]);
        let mut p2 = map_of(&[PAGE as u64]);
        let mut p3 = map_of(&[PAGE as u64]);
        // SAFETY: valid test maps.
        assert!(unsafe { alloc_map(p0.as_mut_ptr()) });
        assert!(unsafe { alloc_map(p1.as_mut_ptr()) });
        assert!(unsafe { alloc_map(p2.as_mut_ptr()) });
        assert!(unsafe { alloc_map(p3.as_mut_ptr()) });

        // Free pages 0 and 3 under critical headroom so buddy owns them; keep page 1 live.
        TEST_HEADROOM.store(HEADROOM_CRITICAL - 1, Relaxed);
        // SAFETY: live maps.
        unsafe {
            free_map(p0.as_mut_ptr());
            free_map(p3.as_mut_ptr());
        }
        // Free page 2 under healthy headroom so only page 2 sits warm.
        TEST_HEADROOM.store(8 << 30, Relaxed);
        // SAFETY: live map.
        unsafe { free_map(p2.as_mut_ptr()) };
        assert_eq!(state().as_ref().expect("open").warm.bytes(), PAGE as u64);

        // Request [1, 2]: chunk 0 consumes warm page 2, blocking [2, 3] coalescing unless rolled
        // back, drained, and retried with zero refusal counter bumps.
        let decommits0 = FRAME[DECOMMITS].load(Relaxed);
        let refused_room0 = FRAME[REFUSED_ROOM].load(Relaxed);
        let refused_maps0 = FRAME[REFUSED_MAPS].load(Relaxed);

        let mut req = map_of(&[PAGE as u64, 2 * PAGE as u64]);
        // SAFETY: valid test map.
        assert!(unsafe { alloc_map(req.as_mut_ptr()) });
        assert_eq!(u64::from_le_bytes(req[24..32].try_into().unwrap()) as usize, arena.base);
        let pair_addr = u64::from_le_bytes(req[48..56].try_into().unwrap()) as usize;
        assert_eq!(pair_addr, arena.base + 2 * PAGE);
        assert_eq!(FRAME[DECOMMITS].load(Relaxed), decommits0 + 1);
        assert_eq!(FRAME[REFUSED_ROOM].load(Relaxed), refused_room0);
        assert_eq!(FRAME[REFUSED_MAPS].load(Relaxed), refused_maps0);

        // SAFETY: live maps.
        unsafe {
            free_map(req.as_mut_ptr());
            free_map(p1.as_mut_ptr());
        }
    }
}
