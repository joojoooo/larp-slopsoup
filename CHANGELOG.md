# Changelog

## [Unreleased]

RDNA 3 update built from `2c4ec1a`, with selected changes from `strides-keep`,
gamingwithhomie/larp, Wizardslop, and Jaxe.

### Added

- **First-person view** on game build 1.0.2.1, toggled with F7 or the F10 menu.
- **Darner mouse and keyboard** can be toggled in the F10 menu while playing.
- **HUD exclusion for FSR frame generation** reduces HUD ghosting during interpolation.
  Set `LARP_FG_HUDLESS=0` to disable the capture.
- `LARP_DSP_GAIN` adjusts convolution gain for effects such as TVs and phone calls.
  `LARP_DSP_CONVOLVE=0` silences the convolution output.
- `LARP_UPSCALER_SCALE` accepts named modes such as `quality` alongside numeric scales.
  Release builds honor explicit debug logging through `LARP_LOG` or `RUST_LOG`.

### Changed

- Pipeline prewarming queues quad-mask variants only for pipelines that used them previously.
- Wave64 shader translation can retry while retaining the strict part of the stall guard.

### Fixed

- **Boat mission.** After the binoculars scene, the view job skips entries whose objects are
  missing from the frame's instance map and restores the original list when it returns.
  The diagnostic lookup uses the object's own pool. [CNF PR #103](https://github.com/gamingwithhomie/larp/pull/103)
- Rebound descriptor stride buffers stay alive until the GPU finishes the command list.
  Unfilled indirect draws and mesh dispatches run empty, and direct mesh dispatches are capped.
- Known one-time colour-table and decoration passes wait for their pipelines. Other pipelines
  fall back to a full wait after their first budget drop.
- Copies of GPU-owned game buffers use enhanced barriers. Readbacks preserve untouched bytes
  between disjoint writes, and `Wait32BitValueX` honors the guest mask.
- Element-based buffer views beyond the D3D12 size limit become null views. Device removal
  details have time to reach the log before a mip-streaming abort.
- Fixed blocky decal artifacts at some render widths, preserved placed texture bytes for CPU
  reads, corrected BCPack BC7 dictionary decoding, and counted intermediate buffers against
  the DirectStorage staging budget.
- Save loading keeps the last readable version when a newer one is incomplete. Older versions
  are retired only after the save slot identity is checked.

### Notes

- Built offline on Windows x64 with pinned Rust 1.98.1 and Microsoft DXC 1.10.2611.19.
  Verified 85 compiled shader replacements and 69 sidecars.
- All 167 default tests passed, including the boat fix's instance-map test. Three standalone
  D3D12 regression tests passed on the RX 7800 XT. In-game verification is pending.
- Replace `bin/larp.exe` and the entire `bin/shader-replace/` directory together. Keep saves,
  storage, `game-dir.txt`, and customized settings. Cache invalidation is automatic. Expect
  shader and pipeline compilation and DirectStorage cache regeneration on first launch.
