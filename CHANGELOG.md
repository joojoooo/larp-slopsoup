# Changelog

Changes of this fork (`iceboerg00/larp-amd`) on top of [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp).
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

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

## [2026.12.05-amd-3] – 2026-12-05

Same `larp.exe` as 2026.12.05-amd-2; the package changes.

### Added
- **`gpu_debug = on`** in `options.ini` (`LARP_D3D12_DRED=1`): for each list of commands the runtime
  keeps how far the card came and the shader programs it ran, so a crash ("device removed",
  "device hung") names them in `logs\play.log` instead of "no breadcrumbs". Costs some speed;
  turn it on only to send a log of a crash. Off by default.

## [2026.12.05-amd-2] – 2026-12-05

Based on gamingwithhomie/larp up to **v1.0.10**.

### Added
- **Darner mouse and keyboard** as an option (`darner_mouse = on` in `options.ini`, or `LARP_MNK=1`):
  the mouse turns the camera 1:1 instead of emulating the right stick; mouse buttons follow the seat
  (on foot, driving, flying). Click into the window to capture the mouse, **F6** lets it go and takes it
  back, **[** and **]** change the sensitivity. Off by default; when on, the built-in mouse and keyboard
  is not used. Port by IndianStalker of Darner's code (GPL-3.0).
- **`bindings.ini`** beside `series-x.cmd` is read for the Darner keys without a switch
  (`LARP_MNK_BINDINGS` still wins). The package ships one with Darner's defaults.
- **Borderless fullscreen** in the F10 menu (on/off, takes effect at once, `LARP_BORDERLESS`).
  Alt+Enter still switches.
- **FSR frame generation version** can be pinned: `fsr_fg_version = 3.1 | 4.0` in `options.ini`
  (`LARP_FSR_FG_VERSION`). A pin the runtime refuses falls back to its own pick.
- **`LARP_FSR_VERSION=3`** pins the FSR upscaler to 3.1.6 (from gamingwithhomie's `amd-test`).
- `options.ini`: `wave_lanes`, `darner_mouse`, `fsr_fg_version`.
- The pipeline progress panel says that you can continue once the pipelines are compiled.

### Changed
- **English is the default language.** The OS language only when asked for (`LARP_LANGUAGE=auto`);
  any language can still be picked in F10.
- Merged gamingwithhomie/larp v1.0.7 to v1.0.10: water surface mosaic fix, letterbox/pillarbox on
  16:10, 21:9 and 32:9 monitors, faster pipeline prewarm, indexed DirectStorage checks, phone call
  audio, custom resolution fix, 7 UI languages, smoother built-in mouse look, stable shader cache keys
  across line endings.

### Fixed (AMD Radeon)
- **Faces and water:** compute programs that a card with 64-lane waves refused to translate (they were
  dropped, 14 dispatches per frame) are now tried without their early-outs and skips, and, if still
  refused, translated with the forms for 32-lane waves that are tested on NVIDIA. Every program that
  translated before stays as it was.
- Four replacement shaders made for 32-lane waves declare `WaveSize(32)`, so an AMD card runs them as
  NVIDIA does.
- **BVH builder atomic UAV fences** on AMD (`LARP_BVH_FENCES=0|1` overrides; from gamingwithhomie's
  `amd-test`, a port of VIctory-Belobug-AMD / Darner).

### Notes
- Use the **complete ZIP**: `bin\larp.exe` belongs to the `bin\shader-replace` of the same package.
- The first start translates every shader once (20 to 30 minutes).
- Known: with frame generation on as a Series X, the HUD wobbles (it goes through the interpolation);
  as a Series S it does not.
- Tested on an AMD Radeon RX 7800 XT (RDNA 3) with ray tracing on.

## [2026.12.05-amd-fix] – 2026-12-05

Based on gamingwithhomie/larp `1c2a608` with its changes up to `d5656ef3`.

### Fixed (AMD Radeon)
- **Black picture:** the descriptor heap is 1,000,000 views on every card, as on NVIDIA. On AMD it was
  2,097,152, while the replacement shaders have the slots of a 1,000,000-view heap built in (the null
  slots 606,782 and 999,999 and the heap view at 606,783): lighting and ray-traced shadows read other
  views and the picture came out black. `LARP_VIEW_HEAP=uncapped` keeps the larger heap.

### Added
- `LARP_HOST_MAX_WAVE` (32 or 64): the wave width the shader translator assumes; the card's widest by
  default.

### Notes
- The first start translates every shader once.
- Tested on an AMD Radeon RX 7800 XT (RDNA 3) with ray tracing on.
