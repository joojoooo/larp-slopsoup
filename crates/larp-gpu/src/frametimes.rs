//! Opt-in logging of the intervals between title presents for benchmarking.

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

struct Capture {
    out: BufWriter<File>,
    flushed: Instant,
}

pub(crate) fn note(micros: u128) {
    static CAPTURE: OnceLock<Option<Mutex<Option<Capture>>>> = OnceLock::new();
    let capture = CAPTURE.get_or_init(|| {
        let path = larp_core::startup::read_os("frametimes").filter(|path| !path.is_empty())?;
        match OpenOptions::new().create(true).append(true).open(path) {
            Ok(file) => Some(Mutex::new(Some(Capture { out: BufWriter::new(file), flushed: Instant::now() }))),
            Err(error) => {
                tracing::warn!(%error, "frame times: could not open frametimes output");
                None
            }
        }
    });
    let Some(capture) = capture else { return };
    let mut capture = capture.lock().unwrap_or_else(|e| e.into_inner());
    let Some(writer) = capture.as_mut() else { return };
    let result = writeln!(writer.out, "{micros}").and_then(|()| {
        if writer.flushed.elapsed() >= Duration::from_secs(1) {
            writer.out.flush()?;
            writer.flushed = Instant::now();
        }
        Ok(())
    });
    if let Err(error) = result {
        *capture = None;
        tracing::warn!(%error, "frame times: recording stopped after a write error");
    }
}
