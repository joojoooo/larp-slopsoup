//! Windows commit-limit tracking, formatting, and failure recording.
//!
//! `record_failure` and `last_failure` use only atomics so vectored exception
//! handlers and crash reporters can record and inspect an `os error 1455`
//! (`ERROR_COMMITMENT_LIMIT`) failure without locking or allocating.

use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// Windows `ERROR_COMMITMENT_LIMIT` ("The paging file is too small for this operation to complete").
pub const ERROR_COMMITMENT_LIMIT: i32 = 1455;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Subsystem {
    Pager = 1,
    WriteCombined = 2,
    PhysicalPages = 3,
    TlsNear = 4,
}

impl Subsystem {
    fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Pager),
            2 => Some(Self::WriteCombined),
            3 => Some(Self::PhysicalPages),
            4 => Some(Self::TlsNear),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pager => "streamed memory",
            Self::WriteCombined => "write-combined heap",
            Self::PhysicalPages => "physical pages",
            Self::TlsNear => "TLS/hook near page",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommitFailure {
    pub seq: u32,
    pub subsystem: Subsystem,
    pub address: usize,
    pub len: usize,
    pub os_error: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommitFigures {
    pub committed_mib: u64,
    pub limit_mib: u64,
}

static SEQ: AtomicU32 = AtomicU32::new(0);
static SUBSYSTEM: AtomicU8 = AtomicU8::new(0);
static ADDRESS: AtomicUsize = AtomicUsize::new(0);
static LEN: AtomicUsize = AtomicUsize::new(0);
static OS_ERROR: AtomicU32 = AtomicU32::new(0);
static COMMITTED_ONCE: AtomicU64 = AtomicU64::new(0);

#[inline]
pub fn is_commitment_limit(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_COMMITMENT_LIMIT)
}

pub fn record_failure(subsystem: Subsystem, address: usize, len: usize, os_error: i32) {
    let next = SEQ.load(Ordering::Relaxed).wrapping_add(1).max(1);
    SUBSYSTEM.store(subsystem as u8, Ordering::Relaxed);
    ADDRESS.store(address, Ordering::Relaxed);
    LEN.store(len, Ordering::Relaxed);
    OS_ERROR.store(os_error as u32, Ordering::Relaxed);
    COMMITTED_ONCE.fetch_add(1, Ordering::Relaxed);
    SEQ.store(next, Ordering::Release);
}

pub fn last_failure() -> Option<CommitFailure> {
    let seq = SEQ.load(Ordering::Acquire);
    if seq == 0 {
        return None;
    }
    let subsystem = Subsystem::from_u8(SUBSYSTEM.load(Ordering::Relaxed))?;
    Some(CommitFailure {
        seq,
        subsystem,
        address: ADDRESS.load(Ordering::Relaxed),
        len: LEN.load(Ordering::Relaxed),
        os_error: OS_ERROR.load(Ordering::Relaxed) as i32,
    })
}

pub fn failure_count() -> u64 {
    COMMITTED_ONCE.load(Ordering::Relaxed)
}

pub fn system_commit_mib() -> Option<CommitFigures> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: plain POD struct sized by dwLength.
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 || status.ullTotalPageFile == 0 {
            return None;
        }
        const MIB: u64 = 1 << 20;
        let limit_mib = status.ullTotalPageFile / MIB;
        let committed_mib = status.ullTotalPageFile.saturating_sub(status.ullAvailPageFile) / MIB;
        Some(CommitFigures { committed_mib, limit_mib })
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn format_limit_message(
    what: &str,
    len: usize,
    error: &std::io::Error,
    figures: Option<CommitFigures>,
) -> String {
    let mut message = format!(
        "larp: Windows commit limit reached while committing {len} bytes for {what}: {error}.\n"
    );
    if let Some(f) = figures {
        use std::fmt::Write;
        let _ = writeln!(
            message,
            "System commit: {} MiB of {} MiB in use.",
            f.committed_mib, f.limit_mib
        );
    }
    message.push_str(
        "Close other applications, free disk space on the page file drive, or increase the Windows paging file size.\n",
    );
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_failure_stores_latest_commit_failure() {
        record_failure(Subsystem::WriteCombined, 0x1234_0000, 4096, ERROR_COMMITMENT_LIMIT);
        let got = last_failure().expect("recorded failure");
        assert_eq!(got.subsystem, Subsystem::WriteCombined);
        assert_eq!(got.address, 0x1234_0000);
        assert_eq!(got.len, 4096);
        assert_eq!(got.os_error, ERROR_COMMITMENT_LIMIT);
        assert!(failure_count() >= 1);
    }
}
