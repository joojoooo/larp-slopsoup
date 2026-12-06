# Changelog

## [Unreleased]

RDNA 3 update with selected changes from `strides-keep`, gamingwithhomie/larp,
the GIMZZY 2.0.0 snapshot, Wizardslop, Jaxe, and the upstream contributors
credited in the [README](README.md#recent-imports).

### Added

- **First-person view** on game build 1.0.2.1, toggled with F7 or the F10 menu.
- **Darner mouse and keyboard** can be toggled in the F10 menu while playing.
- **HUD exclusion for FSR frame generation** reduces HUD ghosting during interpolation.
  Set `LARP_FG_HUDLESS=0` to disable the capture.
- `LARP_DSP_GAIN` adjusts convolution gain for effects such as TVs and phone calls.
  `LARP_DSP_CONVOLVE=0` silences the convolution output.
- `LARP_UPSCALER_SCALE` accepts named modes such as `quality` alongside numeric scales.
  Release builds honor explicit debug logging through `LARP_LOG` or `RUST_LOG`.
- `LARP_FRAMETIMES` appends one interval in microseconds per measured title present to a
  specified file. [ReVictory-RDNA3 `2034ae2`](https://github.com/VGLALALA/ReVictory-RDNA3/commit/2034ae274d89d66e2e3209eaa9001c57a0b46254)

### Changed

- Warm starts retain graphics pipelines requested by earlier draws. A Windows commit guard
  stops additional retention for the run below 4 GiB of headroom or if the query fails.
  Set `LARP_KEEP_DRAWN_PIPELINES=0` to disable retention.
  [CNF `0ef11a7`](https://github.com/gamingwithhomie/larp/commit/0ef11a7f9bc6d7fec6b21563cac09da3394b3fbc)
- Warmup and the cache writer's disk index decode pipeline recipes one at a time. Existing
  recipe order and the recovery boundary for incomplete records are preserved.
  [CNF `2d63411`](https://github.com/gamingwithhomie/larp/commit/2d63411f6b1504bf4cd2db4d8509b970d989e701)
- AMD GPUs on native Windows default to shader translation with `LARP_JOIN_EDGES`
  and `LARP_LOOP_EXIT` enabled to reduce register pressure. Each can be toggled
  independently. [CNF `ca64b8f`](https://github.com/gamingwithhomie/larp/commit/ca64b8f7f1446c4d3de0b24ae75bd09b7ccafc4d)
- Copy scheduling groups overlapping GPU uploads with less CPU work and preserves
  their submission order. [CNF `7d96eac`](https://github.com/gamingwithhomie/larp/commit/7d96eac33d2390e20879d9e961f6e989e25ab0ab)
- Full-image mip detiling reuses the texture layout across array and cube slices. Partial reads
  still use a layout adjusted to the available bytes. [CNF `8c33747`](https://github.com/gamingwithhomie/larp/commit/8c3374745e1507872bf98b97a6d6781cca19cd34)
- D3D12 stencil-plane copies reuse the footprints computed at twin creation. Depth-plane draws
  bind the descriptor heap, root signature, pipeline, and topology once per pass. [CNF `77e4810`](https://github.com/gamingwithhomie/larp/commit/77e481062df39e6dad96486b7aab0b537df20dae) · [CNF `dd93db6`](https://github.com/gamingwithhomie/larp/commit/dd93db68adacb3874593a083c1113c92b3e90eb8)
- The existing idle-query mutex bypass now sits in the draw-query handler. Half-view counters
  run only with the `diagnostics` feature. [CNF `de3ab30`](https://github.com/gamingwithhomie/larp/commit/de3ab30037a39bc060c0d3f6a41ae456eb1b4cb6)
- Native Windows keeps pipeline blobs in separate directories for the selected
  adapter, driver, and PIX capture mode. [CNF `8a9372e`](https://github.com/gamingwithhomie/larp/commit/8a9372ee47e447ea6bbb97cd66078b7755b0049d)
- Pipeline prewarming queues quad-mask variants only for pipelines that used them previously.
- Wave64 shader translation can retry while retaining the strict part of the stall guard.

### Fixed

- APU heap range checks reject arithmetic overflow and accesses that extend beyond the allocation. [CNF `0d9d55f`](https://github.com/gamingwithhomie/larp/commit/0d9d55ffa14fa62aab1a6ad4c2c3e22123ca3591)
- Pipeline streams reject truncated subobjects and accept final blend and sample descriptions without trailing alignment. [CNF `37f7cb9`](https://github.com/gamingwithhomie/larp/commit/37f7cb9b0478e7b56d9765da9172f38d604bb0a9) · [CNF `bd86052`](https://github.com/gamingwithhomie/larp/commit/bd86052916ca3dd28d3f9643d7f947ccd0c8e756)
- `controls.ini` accepts UTF-16 LE and BE with a byte order mark. Legacy code-page bytes in comments no longer prevent loading valid bindings. [CNF `db2e75e`](https://github.com/gamingwithhomie/larp/commit/db2e75e97f88b36a0856bb29100409d6dc35a3d7)
- `v_interp_p2_f16` now applies output scaling and clamp, and writes the selected
  half of the destination register. [VIctory PR #1696](https://github.com/Marvisak/VIctory/pull/1696)
- Persistent descriptor-table copies release their allocations after 16 unused
  command-list resets. Based on the GIMZZY 2.0.0 source snapshot.
- Shader loads and stores spanning a guest page boundary use the mappings for
  both pages. [CNF `9150c78`](https://github.com/gamingwithhomie/larp/commit/9150c78a553b7499f9f2f13399a0dca5af51291a)
- On the verified 1.0.2.1 retail executable, the range allocator serializes slot
  updates and rejects reserved and out-of-range free-node indices. [CNF PR #709](https://github.com/gamingwithhomie/larp/pull/709)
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

- The pipeline warmup import can reuse existing caches. The first play session populates the new
  `drawn-pipelines.txt` sidecar in the pipeline cache for subsequent warm starts.
- The Windows x64 release build and 18 GPU unit tests passed. An offline run over 88,782 cached
  recipes preserved the recipe order, keys, and append boundary. Estimated live memory for
  decoded recipes fell from about 100 MiB to 1.5 KiB. Gameplay A/B measurements are pending.
- The GPU efficiency import preserves the preceding build's cache formats and replacement
  shader contents. Existing caches can be reused. The Windows x64 release build, diagnostics
  check, and 51 GPU and formats unit tests passed.
- The shared correctness import passed 70 GPU and HLE unit tests with the default test selection.
  Existing pipeline cache records remain readable, including records that contain alignment padding.
  No cache cleanup is required for this import.
- Built offline on Windows x64 with pinned Rust 1.98.1 and Microsoft DXC 1.10.2611.19.
  Verified 85 compiled shader replacements and 69 sidecars.
- The GPU and shader crates passed 14 default tests. The RX 7800 XT passed the
  192-case page-boundary dispatch test, the disk shader-cache replay, and the
  native pipeline-cache readback. DXC confirmed the same-page fast path.
- Gameplay and FPS verification are pending.
- Replace `bin/larp.exe` and the entire `bin/shader-replace/` directory together. Keep saves,
  storage, `game-dir.txt`, and customized settings. Cache invalidation is automatic. Older
  shader and pipeline cache keys can trigger fresh translations and a new native Windows
  pipeline cache on first launch. The DirectStorage cache rebuilds if its stored decoder
  identity differs.
