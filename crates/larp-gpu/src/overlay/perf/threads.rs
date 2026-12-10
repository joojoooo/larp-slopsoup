//! CPU usage for this process and its busiest threads. Sampling runs off the present path.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetProcessIdOfThread, GetThreadDescription, GetThreadTimes, OpenThread,
    THREAD_QUERY_LIMITED_INFORMATION,
};

use super::system::{Times, process_times, read_times};

#[derive(Clone)]
pub(super) struct Busy {
    pub(super) name: String,
    pub(super) percent: f32,
}

#[derive(Clone)]
pub(super) struct Figures {
    pub(super) process: f32,
    pub(super) threads: Vec<Busy>,
}

static LAST: Mutex<Option<Figures>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
static SUBMITTER: AtomicU32 = AtomicU32::new(0);

pub(crate) fn note_submitter() {
    if super::detailed() {
        SUBMITTER.store(crate::host::thread_id(), Ordering::Relaxed);
    }
}

pub(super) fn figures() -> Option<Figures> {
    if RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
        && std::thread::Builder::new()
            .name("larp-perf-cpu".into())
            .spawn(run)
            .is_err()
    {
        RUNNING.store(false, Ordering::Release);
    }
    LAST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn run() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let mut before = None;
    while super::detailed() {
        let now = Snapshot::read();
        let figures = before.as_ref().and_then(|b| now.since(b, cores));
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = figures;
        before = Some(now);
        std::thread::sleep(Duration::from_secs(1));
    }
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RUNNING.store(false, Ordering::Release);
    // The following panel refresh starts the sampler again if F9 reopened it during shutdown.
}

struct Snapshot {
    at: Instant,
    process: Option<Times>,
    threads: HashMap<u32, Times>,
}

impl Snapshot {
    fn read() -> Self {
        Self {
            at: Instant::now(),
            process: process_times(),
            threads: threads(),
        }
    }

    fn since(&self, before: &Self, cores: f32) -> Option<Figures> {
        let wall_ticks = self.at.duration_since(before.at).as_secs_f64() * 10_000_000.0;
        if wall_ticks <= 0.0 {
            return None;
        }
        let percent = |now: Times, was: Times| {
            (now.cpu.saturating_sub(was.cpu) as f64 / wall_ticks * 100.0) as f32
        };
        let process = percent(self.process?, before.process?) / cores;
        let mut busy: Vec<_> = self
            .threads
            .iter()
            .filter_map(|(&id, &now)| {
                let &old = before.threads.get(&id)?;
                (now.created == old.created).then(|| (id, now.created, percent(now, old)))
            })
            .collect();
        busy.sort_unstable_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
        let submitter = SUBMITTER.load(Ordering::Relaxed);
        let mut selected: Vec<_> = busy.iter().take(3).copied().collect();
        if let Some(&entry) = busy.iter().skip(3).find(|b| b.0 == submitter) {
            selected.push(entry);
        }
        let threads = selected
            .into_iter()
            .map(|(id, created, percent)| {
                let name = if id == submitter {
                    "Larp submit".to_owned()
                } else {
                    thread_name(id, created).unwrap_or_else(|| format!("Thread {id}"))
                };
                Busy { name, percent }
            })
            .collect();
        Some(Figures { process, threads })
    }
}

fn threads() -> HashMap<u32, Times> {
    let mut threads = HashMap::new();
    // SAFETY: the system fills a sized THREADENTRY32 from a snapshot we close below.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return threads;
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let own = std::process::id();
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            let owner_end =
                std::mem::offset_of!(THREADENTRY32, th32OwnerProcessID) + size_of::<u32>();
            if entry.dwSize as usize >= owner_end && entry.th32OwnerProcessID == own {
                let id = entry.th32ThreadID;
                if let Some(time) = query_thread(id, thread_times) {
                    threads.insert(id, time);
                }
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    threads
}

fn query_thread<T>(id: u32, query: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    // SAFETY: opens a limited query handle, verifies the thread's process after opening,
    // and closes the handle after the query.
    unsafe {
        let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id);
        if handle.is_null() {
            return None;
        }
        let result = if GetProcessIdOfThread(handle) == std::process::id() {
            query(handle)
        } else {
            None
        };
        CloseHandle(handle);
        result
    }
}

fn thread_times(handle: HANDLE) -> Option<Times> {
    read_times(|[created, exited, kernel, user]| {
        // SAFETY: the caller holds a query handle to a thread in this process.
        unsafe { GetThreadTimes(handle, created, exited, kernel, user) }
    })
}

fn thread_name(id: u32, created: u64) -> Option<String> {
    query_thread(id, |handle| {
        if thread_times(handle)?.created != created {
            return None;
        }
        // SAFETY: the description is a NUL-terminated string owned by the caller on success.
        unsafe {
            let mut text = std::ptr::null_mut::<u16>();
            if GetThreadDescription(handle, &mut text) < 0 || text.is_null() {
                return None;
            }
            let len = (0..256).take_while(|&i| *text.add(i) != 0).count();
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            (!name.trim().is_empty()).then_some(name)
        }
    })
}
