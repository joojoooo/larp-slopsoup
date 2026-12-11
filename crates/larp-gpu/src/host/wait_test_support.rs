use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use super::*;

pub(crate) struct QueueGate(ID3D12Fence, Sender<()>);

impl QueueGate {
    pub(crate) fn new(host: &Host, queue: usize, timeout: Duration) -> Self {
        let fence: ID3D12Fence =
            unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        unsafe { host.queues[queue].Wait(&fence, 1) }.unwrap();
        let (cancel, stopped) = channel();
        let watchdog_fence = fence.clone();
        // Keep a synchronous submission from hanging the suite if it
        // incorrectly waits for this queue before the test can resume it.
        std::thread::spawn(move || {
            if stopped.recv_timeout(timeout).is_err() {
                let _ = unsafe { watchdog_fence.Signal(1) };
            }
        });
        Self(fence, cancel)
    }

    pub(crate) fn is_closed(&self) -> bool {
        unsafe { self.0.GetCompletedValue() == 0 }
    }
}

impl Drop for QueueGate {
    fn drop(&mut self) {
        let result = unsafe { self.0.Signal(1) };
        let _ = self.1.send(());
        if !std::thread::panicking() {
            result.expect("release the host queue gate");
        }
    }
}

#[derive(Debug)]
pub(crate) struct QueueState {
    pub signalled: u64,
    pub completed: u64,
    pub waited_for_other: u64,
}

pub(crate) fn queue_state(host: &Host, queue: usize) -> QueueState {
    QueueState {
        signalled: host.signalled[queue].load(Ordering::Acquire),
        completed: unsafe { host.fences[queue].GetCompletedValue() },
        waited_for_other: host.waited.lock().unwrap_or_else(|e| e.into_inner())[queue],
    }
}

pub(crate) fn adapter_name(host: &Host) -> String {
    let adapter = host
        .adapter
        .as_ref()
        .expect("identify the test's D3D12 adapter");
    let description = unsafe { adapter.GetDesc1() }.expect("describe the test's D3D12 adapter");
    String::from_utf16_lossy(&description.Description)
        .trim_end_matches('\0')
        .to_owned()
}

#[test]
fn submit_disposition_never_skips_own_or_non_skippable_lists() {
    assert_eq!(submit_disposition(false, true, || true), SubmitDisposition::SkipReleased);
    assert_eq!(submit_disposition(true, true, || true), SubmitDisposition::SkipReleased);
    assert_eq!(submit_disposition(false, false, || true), SubmitDisposition::SkipEmpty);
    assert_eq!(submit_disposition(false, false, || false), SubmitDisposition::Run);
    assert_eq!(submit_disposition(true, false, || panic!("own lists bypass skippable()")), SubmitDisposition::Run);
}

#[test]
#[ignore = "requires a D3D12 adapter with enhanced barriers"]
fn own_and_must_run_raw_lists_are_never_skipped() {
    if larp_core::startup::read("skip_empty_lists").is_ok_and(|v| v.trim() == "0") || crate::cardzones::on() {
        return;
    }
    let host = host().expect("a D3D12 device with enhanced barriers");
    let copy = host.new_list().expect("allocate host list");
    assert!(copy.skippable(), "untouched list without must_run should be skippable");

    let (src_res, src_ptr) = host
        .shared_buffer(crate::hostmem::Pool::Upload, 256)
        .expect("allocate shared source buffer");
    let (dst_res, dst_ptr) = host
        .shared_buffer(crate::hostmem::Pool::ReadBack, 256)
        .expect("allocate shared dest buffer");
    // SAFETY: both shared buffers are mapped for at least 256 bytes and idle.
    unsafe {
        std::ptr::write_bytes(src_ptr, 0xA5, 64);
        std::ptr::write_bytes(dst_ptr, 0x00, 64);
        copy.list.CopyBufferRegion(&dst_res, 0, &src_res, 0, 64);
    }
    copy.close();
    // Both `execute_own` (`own = true`) and `execute` must mark raw-command lists
    // `must_run` and execute them even when callers do not pre-mark `copy.must_run()`.
    if late() {
        host.execute_own(&copy);
        assert!(!copy.skippable(), "execute_own must leave list non-skippable");
        settle_now(WHY_SYNC);
    } else {
        host.execute(&[&copy]);
        assert!(!copy.skippable(), "execute must leave list non-skippable");
    }
    // SAFETY: GPU work has landed and finished; read back the destination slice.
    let copied = unsafe { std::slice::from_raw_parts(dst_ptr, 64) };
    assert!(copied.iter().all(|&b| b == 0xA5), "execute_own skipped raw CopyBufferRegion");

    copy.reset();
    assert!(copy.skippable(), "reset must clear must_run back to skippable");
    // SAFETY: buffers are idle and mapped for at least 256 bytes.
    unsafe {
        std::ptr::write_bytes(dst_ptr, 0x00, 64);
        copy.list.CopyBufferRegion(&dst_res, 0, &src_res, 0, 64);
    }
    copy.close();
    host.execute(&[&copy]);
    assert!(!copy.skippable(), "execute must mark raw list must_run");
    // SAFETY: synchronous `execute` waited for completion.
    let copied_sync = unsafe { std::slice::from_raw_parts(dst_ptr, 64) };
    assert!(copied_sync.iter().all(|&b| b == 0xA5), "execute skipped raw CopyBufferRegion");
    println!("verified own/execute raw CopyBufferRegion on {}", adapter_name(host));
}
