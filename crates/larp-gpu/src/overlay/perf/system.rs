//! Read-only system information for the detailed performance panel.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::SystemInformation::{
    GetSystemFirmwareTable, GetSystemTimeAsFileTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

pub(super) fn cpu_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        use std::arch::x86_64::__cpuid;
        if __cpuid(0x8000_0000).eax < 0x8000_0004 {
            return "CPU".to_owned();
        }
        let mut bytes = [0u8; 48];
        for (i, chunk) in bytes.chunks_exact_mut(16).enumerate() {
            let r = __cpuid(0x8000_0002 + i as u32);
            for (dst, word) in chunk.chunks_exact_mut(4).zip([r.eax, r.ebx, r.ecx, r.edx]) {
                dst.copy_from_slice(&word.to_le_bytes());
            }
        }
        let raw = String::from_utf8_lossy(&bytes);
        let raw = raw.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        let raw = raw.replace("(R)", "").replace("(TM)", "");
        let label = raw
            .split_whitespace()
            .filter(|w| !w.ends_with("-Core") && !matches!(*w, "Processor" | "CPU"))
            .collect::<Vec<_>>()
            .join(" ");
        if label.is_empty() {
            "CPU".to_owned()
        } else {
            label
        }
    })
}

pub(super) fn physical_memory() -> Option<(u64, u64)> {
    // SAFETY: zero is valid for this structure. The caller supplies its size.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: writes physical and virtual memory statistics into our structure.
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some((
        m.ullTotalPhys.saturating_sub(m.ullAvailPhys),
        m.ullTotalPhys,
    ))
}

pub(super) fn memory_kind() -> &'static str {
    static DESCRIPTION: OnceLock<String> = OnceLock::new();
    DESCRIPTION.get_or_init(|| memory_devices().unwrap_or_else(|| "System RAM".to_owned()))
}

fn memory_devices() -> Option<String> {
    const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
    // SAFETY: sizes and reads the system's raw SMBIOS table into our buffer.
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0) };
    if !(8..=1024 * 1024).contains(&size) {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    if unsafe { GetSystemFirmwareTable(RSMB, 0, data.as_mut_ptr().cast(), size) } != size {
        return None;
    }
    let len = u32::from_le_bytes(data[4..8].try_into().ok()?) as usize;
    let mut table = data.get(8..)?.get(..len)?;
    let (mut count, mut kind, mut configured) = (0, None, None);
    while let [tag, length, ..] = table {
        let length = usize::from(*length);
        if *tag == 127 || length < 4 {
            break;
        }
        let record = table.get(..length)?;
        let word = |at: usize| {
            record
                .get(at..at + 2)
                .map(|w| u16::from_le_bytes([w[0], w[1]]))
        };
        if *tag == 17 && word(0x0c).is_some_and(|size| size != 0) {
            let device_kind = record.get(0x12).copied();
            let speed = word(0x20).filter(|&value| value != 0 && value != u16::MAX);
            kind = if count == 0 || kind == device_kind {
                device_kind
            } else {
                None
            };
            configured = if count == 0 || configured == speed {
                speed
            } else {
                None
            };
            count += 1;
        }
        let strings = table.get(length..)?;
        let end = strings.windows(2).position(|w| w == [0, 0])?;
        table = &strings[end + 2..];
    }
    let label = match kind {
        Some(0x18) => "DDR3",
        Some(0x1a) => "DDR4",
        Some(0x1e) => "LPDDR4",
        Some(0x22) => "DDR5",
        Some(0x23) => "LPDDR5",
        _ => "RAM",
    };
    (count > 0).then(|| match configured {
        Some(speed) => format!("{count}x {label} {speed} MT/s"),
        None => format!("{count}x {label}"),
    })
}

pub(super) fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Times {
    pub(super) created: u64,
    pub(super) cpu: u64,
}

pub(super) fn read_times(query: impl FnOnce(&mut [FILETIME; 4]) -> i32) -> Option<Times> {
    let mut times = [FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    }; 4];
    (query(&mut times) != 0).then(|| Times {
        created: ticks(times[0]),
        cpu: ticks(times[2]).saturating_add(ticks(times[3])),
    })
}

pub(super) fn process_times() -> Option<Times> {
    read_times(|[created, exited, kernel, user]| {
        // SAFETY: the current process's pseudo-handle and four writable FILETIMEs.
        unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }
    })
}

pub(super) fn session_time() -> Option<Duration> {
    static START: OnceLock<Option<(Instant, Duration)>> = OnceLock::new();
    START
        .get_or_init(|| {
            let created = process_times()?.created;
            let mut now = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            // SAFETY: writes the current wall-clock time to a FILETIME.
            unsafe { GetSystemTimeAsFileTime(&mut now) };
            let age = Duration::from_micros(ticks(now).saturating_sub(created) / 10);
            Some((Instant::now(), age))
        })
        .map(|(at, age)| age.saturating_add(at.elapsed()))
}
