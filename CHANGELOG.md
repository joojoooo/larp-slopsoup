# Changelog

## [Unreleased]

- **Kerosene `v0.13.5-alpha` & ViceHook `0.15.0`**: update the `third-party/kerosene`
  submodule from `v0.13.0-alpha` (`51396bc`) to `v0.13.5-alpha` (`82374ac`),
  paired with ViceHook `0.15.0` (`bed5c23`, `kerosene-vicehook-0.15.0`) and
  MinHook `v1.3.3` (`9fbd087`). Includes the new theme style engine, Theme
  Studio, animated GIF/font/sound overlay support, and failsafe/wear-look/weather
  improvements, while keeping WinHTTP update checks, `kerosene.gg` Workshop
  network downloads, Wine registry helpers, automatic addon scanning, and
  ViceHook's raw HID reader, `WH_MOUSE_LL` hook, and `present.cpp` out of the
  Larp build (`tools/kerosene-larp.patch`, `tools/vicehook-larp.patch`,
  `tools/build-kerosene.ps1`). [Kerosene update guide](docs/kerosene-update.md)

- **Weapon-draw stutter fix (`heappass`)**: premake descriptor views in parallel
  across `(cpus / 2).clamp(2, 6)` helper threads (`[startup] heap_pass_helpers` /
  `LARP_HEAP_PASS_HELPERS`) when drawing 64 or more heap buffer slots, opting
  helper threads out of Windows EcoQoS throttling (`disable_thread_power_throttling`).
  (Vodka `c5764df`, commit `79cfd0f5`)
- **RDNA 3 shader & translator fixes**:
  - Port `cmp_sampler_fix` (`LARP_CMP_SAMPLER_FIX`, default on AMD), `d16_bias`
    (`LARP_D16_BIAS`, default on), `amd_cbv_sentinel` (`LARP_AMD_CBV_SENTINEL`,
    default on AMD), and `LARP_DXIL` fallback in `Validator::default_path()`.
    (Sousa `d5f45318`, commit `a99d7736`)
  - Fold repeated `count == 0` skinning checks on AMD for `dd24ff46af3ae6ee`
    to prevent RDNA 3 wave hangs, and mask wave32 `v_mbcnt` lane indices by 31.
    (Clancy `f4924037`, Vodka `c5b65d78` / LarpCity `#2257`, commit `8f75012d`)
  - Decode 4/8/12-byte heap-word placement (`BYTES_PLACE`) in shader lowering and
    reuse placed heap SRV views via `HostHeap::heap_bytes` and `placed_units`.
    (CNF `0e1f8649` `#6846`, `06d3fbab` `#6847`, commit `deda6335`)
  - Batch failing data phis per shader lowering retry.
    (CNF `61331723` `#3426`, commit `d40cd27d`)
- **GPU staging, paging, memory, and synchronization performance**:
  - Enable budget-gated 32 MiB `GPU_UPLOAD` (ReBAR) staging arenas (16 MiB own
    threshold, look-generation `PlaceReservation`) and unify `RingCore<B>` + RAII
    `Pin`-tracked `PinnedStaging` upload arena recycling across `pieces`,
    `texevents`, and `mips`, with padded last-row detile upload sizing.
    (CNF `940144f3` `#6738`, `a6e488ff` `#6796`, commit `3ff02215`)
  - Add lock-free `ShownCache` seqlock + coalesced `SectionIndex` lookup in
    `titleviews` and a bounded O(1) LIFO `WarmPool` committed block cache in
    `pager` scaled by commit headroom with out-of-lock `VirtualFree` decommits.
    (CNF `d1393cc2` `#1260`, `a6030fe3` `#6758`, commit `28fc6d61`)
  - Release empty placed-buffer heaps on a bounded background thread
    (`heap_release_thread`), rotate re-requested kept mips (`mip_keep_returns`),
    pool 1 MiB `HostList` card constant buffers (`card_const_pool`), yield past
    16 consecutive streamer pool refusals (`refusal_yield`), pack alias pool heaps
    with multi-strategy left-edge sweeps + shaker compaction, and default gameplay
    process priority to `AboveNormal` (`process_priority`).
    (Sousa `936a553`, `4e0314a`, `30a52a4`, `bebc1f6`, `ed790db`, `b57d945`, commit `c13fb192`)
  - Parallelize `larp-textures` detiling across up to 3 `WorkQueue` workers,
    elide release-build `safecopy::Step` TLS writes, and aggregate per-`HostList`
    draw, dispatch, and drop counters.
    (CNF `58f4edc2` `#6797`, `d1393cc2` `#1260`, `0761c8d9` `#6453`, commit `d40cd27d`)
- **GPU stability, commit-limit resilience, and synchronization fixes**:
  - Track and recover from Windows commit-limit exhaustion (`os error 1455`)
    across `larp_core::commit`, `tls::near_block`, `wcdemand`, `pager`
    (`Refusal::CommitLimit`), `xmem`, and crash reports, and trim kept-mip
    cache ceilings under `Tight` (<3 GiB) and `Critical` (<1.5 GiB) commit headroom.
    (CNF `9704be8d` `#6784`, `fe2c716a` `#123`, commit `39b6daac`)
  - Cap unasked warmup pipeline retention at 60% of card VRAM budget, poll
    `wait_card` in 1s slices for device removal in release builds, and feed the
    title watchdog up to 60s during busy GPU waits.
    (Vodka `f48ed06`, Clancy `a317932` & `52d92aa`, commit `ec8eef93`)
  - Port enhanced card-copy sync barriers (`card_copy_sync` / `LARP_CARD_COPY_SYNC`),
    Darp `STAB-005` RT-2/RT-4 barriers, D-8 mesh overflow guard, D-1 65,535
    dispatch clamp, and H-6 `wait_ran` watchdog handling, plus absent-BVH index guards.
    (Sousa `70381ad`, Darp `bee45bb`/`03b1f89`/`478a639`/`27fabaa`/`dfc4579`, CNF `2fb9b927` `#6856`, commit `53caaf33`)
  - Guard store-capable indirect draws under `pipeline_wait_ms` (`indirect_wait` /
    `LARP_INDIRECT_WAIT`), validate and clip MSAA `ResolveSubresourceRegion` calls,
    and check D3D12 binding tier and view-heap capacity before probing `UNCAPPED_VIEWS`.
    (Sousa `bb77c43`, CNF `cbd731a5` `#6862`, `992fdabc` `#133`, commit `bf5bc258`)
  - Retain copyback sources until submission completion (`82638cdb` `#6889`),
    preserve piece upload reservations and wake `DRAINED` waiters (`78bfffd1` `#6855`),
    retry failed D3D12MA allocator creation with backoff and retry unsettled hosted
    textures (`47207067` `#4950`), tie piece constant reads to owner bounds
    (`641c812c` `#101`), and preserve sticky `FenceWait` tokens across deferred batches
    (`8644240d` `#6859`). (Commits `0852ff40`, `cd209259`, `f22a156c`)
- **Formats, DirectStorage, and HLE fixes**:
  - Replace the in-tree BCPack decoder with pinned `fast-bcpack` `0.2.0` (`3784`)
    and reuse bounded 4 MiB thread-local scratch buffers for DirectStorage reads
    and zlib unpack (`6756`). (CNF `9791c96c`, `b4ad92cc`, commit `d40cd27d`)
  - Enforce D3D12 1D/2D/array/3D texture dimension and mip-chain bounds (`97935c84`)
    and fix XMA 5-bit quantisation step boundary, premature-EOF termination, and
    checked exponent math (`d48a918f` `#6906`). (Commit `df0954ac`)
  - Retain bounded mono/stereo inactive APU stream buckets, preallocate PCM/result
    scratch storage, reuse XMA `VoiceBuffers` via `BufferPool` (CNF `0eae07b8` `#1955`),
    and prime the first frame of skipped Bink movies before marking them done
    (Vodka `62b88d0`). (Commit `e27dcf59`)

- Add **kills_go_on** (`[startup] kills_go_on`, default on on Windows AMD except
  five known hang-prone pixel shaders) so alpha-tested foliage keeps killed
  quad lanes through export instead of dropping helper derivatives.
  [Larp PR #3535, `kills_go_on`](https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp/pulls/3535),
  [vodka-rdna `48f5910`, `e48536b`](https://github.com/VGLALALA/vodka-rdna/commit/e48536bcd107b0146033cbdd0da6fac410aeaab6)
- Preserve `1x` `ANISO_POINT` samplers, query `D3D12_OPTIONS19` anisotropic
  point-mip support, sanitize sampler fields, fix `_g16` image address and
  `ds_wrap_rtn_b32` operand counts, apply `_cl` min-LOD on cube gradient
  samples, keep heap index kinds across `FOLD` phi merges, guard RDNA 3/4
  `split_join` widening on AMD, and fold negated branch conditions before
  AMD DXIL compilation.
  [LarpCity #6531, `31100b8`](https://git.gtahub.st/extraSousacy/larp/commit/31100b8f66e2cb45dac34016827d1f7c23238391),
  [LarpCity #3641, `6cfb541`](https://git.gtahub.st/extraSousacy/larp/commit/6cfb5415c59de00fecf1a65aa811113cb021c76b),
  [LarpCity #3832, `6cc81a7`](https://git.gtahub.st/extraSousacy/larp/commit/6cc81a7b01bcc2c4163c1a62a7c1fa2ef0585980),
  [LarpCity #6121, `eb31884`](https://git.gtahub.st/extraSousacy/larp/commit/eb31884a4d833035e9226f58a44cd8183e779384),
  [extraSousacy `4f4dd69`](https://git.gtahub.st/extraSousacy/larp/commit/4f4dd69cd0e9dc245c83f37b0d8efb75214b1aff),
  [vodka-rdna `6b35050`](https://github.com/VGLALALA/vodka-rdna/commit/6b35050b130eefdf4b68892ef5d2a2736d383bab)

- Add **F10 → Graphics → FSR version** (`[graphics] fsr_version`) with live
  frame-reset switching between `auto`, `fsr3` (FSR 3.1), `fsr4` (stock AMD FSR 4),
  `cyboman_exact` (full FSR 4 with faster RX 7000 shaders), and `cyboman_lite_exact`
  (AMD FSR 4.1.2 Lite network with an optimized shared-sample prepass). Defaults
  `auto` to `cyboman_lite_exact` when installed (staged by `build-larp.cmd -BuildRuntime`
  from `zgauthier2000/fsr4-shader-performance-overrides` `dll-2026-11-22`, RX 7000,
  verified by SHA-256). On the RX 7800 XT, `cyboman_lite_exact` measured roughly
  +2 FPS over full FSR 4—near FSR 3 performance while retaining FSR 4-class detail.

- Limit ray-tracing post-build UAV barriers to the destination buffers that
  receive compacted sizes. Keep the build-completion barrier.
  [LarpCity #6757, `da23cacf`](https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp/commit/da23cacfa53c10d68712a4a431c2346d19235f49)
- Refresh aliased FSR inputs before recording their dispatch barriers, and
  track per-list source write epochs so intervening reads do not skip a needed
  texture alias copy refresh.
  [Sousa `960d4e48`, from vodka-rdna](https://git.gtahub.st/sousanamain/larp/commit/960d4e4809ab059c7f1cf6f0ab96479c1f5681bb),
  [LarpCity #6697, `98b6413d`](https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp/commit/98b6413d389b2205d1f2ef7d0866829e555c4282)
- Bound volumetric fog reconstruction worklists to visible tiles to prevent
  rectangular artifacts in the sky, and pin the replaced instruction spans and
  exit branches in tests.
  [KittyGasm `0aea0982`](https://github.com/hawttawtyprincess/CNF-KittyGasm/commit/0aea09826e255ab5346fcc19d9e9f30a30bc9aff),
  [KittyGasm `f1861e27`](https://github.com/hawttawtyprincess/CNF-KittyGasm/commit/f1861e2779794642295def352bf8ac79c0af22a8)
- Bound `XGameSave` blob reads to the open file's length plus one probe byte,
  guard `u32` size reporting, and reject truncated or grown blobs while keeping
  transient sharing retries and save recovery intact.
  [LarpCity #6905, `a447411c`](https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp/commit/a447411c5168c2fa14bd542ec8ace8113c9c952e)
- Hand over the keyboard stand-in gamepad device when a host controller connects
  while the stand-in is active, routing rumble to the controller without
  triggering a disconnect prompt.
  [LarpCity #6779, `61f7309b`](https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp/commit/61f7309b096568e054a3487ee2c0bed7c51a3ed4)
- Remove DLSS from the runtime package and F10 settings. Previous DLSS choices
  for upscaling and frame generation use the fork's defaults.
- Enable **D3D12 async compute** by default. One marked 60-second run per mode
  averaged 35.56 FPS on versus 35.35 FPS off on the Radeon RX 7800 XT.
- Default **F10 → Graphics → Legacy shader multiply** to **Data**. It averaged
  2.1% higher FPS in two marked 60-second runs per mode on the Radeon RX 7800 XT.
  **Exact** remains available for console multiply semantics.
- Default temporal anti-aliasing (TAA) to 1, including with external upscalers.
  Set `keep_game_taa = off` under `[startup]` to bypass default TAA with an external upscaler.
- Default heat haze to Off. Turn it back on in F10 Graphics and restart.
- Skip redundant swap-chain render target transitions when compositing the UI.
  This fixes a startup crash with FSR frame generation or frame generation off.
- Update the Sousa source link to GTAHub and add extraSousacy's Sousa Tuned to
  the source projects.

### 2026-12-14 AMD RDNA 3 update

- Check ray-tracing update compatibility, order overlapping builds and their
  decode passes, and keep the old top-level resources alive through rebuilds.
  Correct the full-resolution shadow shader's LDS bounds.
  [Sousa RC3](https://git.gtahub.st/sousanamain/larp/releases/tag/v1.3.2-rc.3)
- Synchronize streamed rectangle reads with slot reuse. Keep GPU-facing buffer
  views alive until the title can reuse their slots, and propagate writes into
  the fed descriptor heap. Cache texture layouts, speed up immutable upload
  reads, and recycle and prime mip read buffers within commit headroom.
  [Sousa releases](https://git.gtahub.st/sousanamain/larp/releases),
  [Sousa Tuned releases](https://git.gtahub.st/extraSousacy/extraSousacy/releases)
- Recover from in-game pipeline warmup stalls after three minutes without
  progress. Scope warm manifest entries to the shaders they use and retain
  entries when diagnostic recording options change.
  [Warmup recovery](https://git.gtahub.st/sousanamain/larp/commit/6a467b0b),
  [Sousa releases](https://git.gtahub.st/sousanamain/larp/releases)
- Sanitize FSR exposure and apply narrow fixes for the reported AMD shader
  crashes, water reflections, checkerboard shadows, and distant-window culling.
  Preserve XeSS frame generation through mode switches and HDR gameplay.
  [Sousa releases](https://git.gtahub.st/sousanamain/larp/releases)
- Reuse vertex and index bindings, buffer comparisons, and decoded
  acceleration-structure indices. Take shared locks for hits in loose upload
  windows. Guard root buffers, D3D12 copies, resolves and indirect draws,
  texture copy footprints, streaming pager bounds, and XAsync block reuse.
  Match measured frame time and retain motion vectors through fast camera turns.
  [Sousa releases](https://git.gtahub.st/sousanamain/larp/releases)
- **F10 → Graphics → Heat haze** controls the shimmer pass. It defaults to
  On, and changing it takes effect after a restart. **Frame-rate cap** applies
  live. Native ultrawide output extends the cinematic bars to the screen edges.
- The cursor hides during focused gameplay and returns in the game and F10
  menus or after leaving the window. Automatic prompts follow keyboard/mouse,
  Xbox, or PlayStation activity. Quick presses survive frame hitches and Caps
  Lock sends the game's Focus combination. The retail title's puzzle mappings
  can route mouse motion to the right stick. Built-in mouse controls accept
  optional `left_stick_drag` and `right_stick_drag` bindings in `[keyboard_mouse]`.
  [Input and puzzle fixes](https://git.gtahub.st/sousanamain/larp/commit/668abc5a)
- Keep the caches when updating. The new shader keys and warm manifest can
  cause shader translation and pipeline compilation on first launch.

### KittyGasm performance ports

- Reuse sequential inline ray queries in the translator and 49 replacement
  shaders. This reduces the number of traversal stacks used by the shaders.
  [KittyGasm ray queries](https://github.com/hawttawtyprincess/CNF-KittyGasm/commit/f0ff7ee4f65e62234daec01bb1545683ae19a725)
- Reduce streaming stalls when aiming, zooming, or viewing the phone. Batch mip
  copy barriers and descriptor refreshes, keep descriptor logs large enough for
  a burst, and place small uploaded and mirrored buffers in shared zeroed heaps.
  [KittyGasm streaming fixes](https://github.com/hawttawtyprincess/CNF-KittyGasm/releases/tag/v2.0.0)
- Add experimental **D3D12 async compute** under **F10 → Startup → Performance**.
  Set `async_compute = on` under `[startup]` and restart to enable it. It defaults
  to off. Enabling it keeps the title's original recording worker count so the
  game can submit compute and graphics work concurrently. Keep GPU timing
  diagnostics and **Route compute to graphics** off when testing it.
  [KittyGasm async compute](https://github.com/hawttawtyprincess/CNF-KittyGasm/releases/tag/v2.1.0-beta.1)

### 2026-12-12 RDNA 3 performance and compatibility

- Reduce shader work for half-float rounding and normalized buffer reads. AMD
  graphics and compute pipelines place per-stage root constants first. Graphics
  pipelines deny root access to unused stages. `root_constants_first = off` and
  `root_deny_unused = off` under `[startup]` restore the previous layout for testing.
  [Half rounding](https://github.com/larpcity/larp/pull/3825),
  [Normalized reads](https://github.com/larpcity/larp/pull/5515),
  [AMD root signatures](https://github.com/larpcity/larp/pull/5401)
- Restore the breakable vehicle glass pass on RDNA 3, use the whole console wave
  for car-paint and glass reflection masks, and preserve the order of small ray
  endpoints. Local-light shadows combine both wave halves when resolving a tile.
  [vodka-rdna 1.2.3](https://github.com/VGLALALA/vodka-rdna/releases/tag/v1.2.3),
  [Darner shadow fix](https://git.gtahub.st/TrustNo1/Darner/commit/5ddd643726f62cf79fa94d81407519234b7fd37b)
- Correct thick 3D mip layout for clouds and apply the game's secondary sampler
  bias for upscalers. Check packed ray-tracing geometry bounds, discard invalid
  positions from ray queries, and retain the original build flags during updates.
  [Darp cloud layout](https://git.gtahub.st/Dankster/Darp/commit/e194fd94b8d62a1def7eda473e9c0bbd58e531f9),
  [Darp sampler bias](https://git.gtahub.st/Dankster/Darp/commit/acf12ab29ace50028b0e314e2a144f4ff109a5b8),
  [Sousa RC7](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.7),
  [larp-amd 4.7](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.7)
- Keep DirectStorage file handles alive across queued reads and retry temporary
  Windows resource errors. Bound PE section and export ranges, restrict the
  game's host DLL fallback to the System32 allowlist, and avoid starting D3D12
  during an early CPU fence wait.
  [DirectStorage lifetime](https://github.com/larpcity/larp/pull/5461),
  [DirectStorage retries](https://github.com/VGLALALA/vodka-rdna/commit/add5f88a3720511ed5a83b4a902c7018bd64947f),
  [PE bounds](https://github.com/larpcity/larp/pull/4358),
  [DLL loading](https://github.com/larpcity/larp/pull/2027)
- Restore input after F10 closes while masking buttons and keys that are still
  held. The title menu accepts input during warmup when the render-phase hook is
  installed. World entry still waits for pipelines and startup upscaler changes
  wait until the render phases are ready.
  [Jaxe releases](https://git.gtahub.st/MrEikka/jaxe/releases),
  [LarpCity warmup](https://github.com/larpcity/larp/pull/6236),
  [Darner startup fix](https://git.gtahub.st/TrustNo1/Darner/commit/8741ec243535d7003c3fc5d2eec12c5944195890)
- Keep the caches when updating. The new translator and root signature layout
  can cause shader translation and pipeline compilation on first launch.

RDNA 3 update with selected changes from `strides-keep`, gamingwithhomie/larp,
the GIMZZY 2.0.0 snapshot, Wizardslop, Jaxe, and the other sources linked below.

### Frame pacing

- Start XeLL pacing before the game's simulation and carry its frame ID through
  submission and presentation.
- Let XeSS use its own timing data instead of feeding the previous proxy-paced
  frame interval back as render time. Log intervals between proxy calls and
  time inside `Present` to diagnose pacing independently of the overlay.
- Keep AMD Anti-Lag 2 on by default with XeSS frame generation. In a porch
  benchmark on the RX 7800 XT, enabling it lowered the 99th-percentile
  display interval from 19.6 ms to 18.2 ms.
- Pause Anti-Lag 2 automatically during FSR, DLSS, and MVFG frame generation.
  Select On in F10 to override the pause, or Default to restore automatic behavior.

### Windows build launcher

- Double-click `build-larp.cmd` to choose whether to assemble a fresh Larp runtime
  with verified redistributable DLLs. Use `-SkipRuntime` to build the executable and
  shaders without prompts, or `-BuildRuntime` to also stage the runtime.

### Unified runtime settings

- Start Larp with `start.cmd`. Choose the game folder and console mode on first launch.
  Change the console under **F10 → Startup → Launch & paths** and restart to apply it.
- The runtime reads its options, keyboard bindings, and F10 preferences from
  `settings.ini` once per process and caches the parsed configuration. F10 writes settings
  from the cached document and merges changes made by another editor before saving.
- Retain the package's 60 FPS default, intro skip, disabled generic mod loading, and
  runtime folder defaults. The frame cap, intro, and mod loading settings are editable in F10.
- **F10 → General → Reset settings to defaults** clears all preferences after confirmation.
  Larp asks for the game folder and console again on the next launch.
- Move **Borderless fullscreen** to the top of **General**. Press **A**, **Cross**,
  or **Enter** to switch modes and save the choice, just like **Alt+Enter**.
- Move **Legacy shader multiply** to **Graphics** and remove the **Experimental**
  tab. Existing settings under `[experimental]` still work.
- Default pipeline preload workers to `max`, using the available logical processors
  within a range of 2 to 32 workers. Explicit `preload_threads` settings still apply.
- Default vignette and motion blur to Off. Depth of field defaults to Off.
- Default to borderless fullscreen at 2560×1440, with FSR Balanced, 0.5 upscaler
  sharpening, and 2× XeSS frame generation.

### 2026-12-11 Ultimate Edition setting

- Add **F10 → Gameplay → Ultimate Edition** for offline play with the Ultimate Edition Upgrade.
  The switch defaults to On and takes effect on the next launch. It controls only the upgrade's
  durable licence and keeps the existing story save paths. Existing saves can be loaded after
  restarting. How individual bonuses appear on a late-game save still needs in-game verification.
  [LarpCity gameplay report](https://github.com/larpcity/larp/discussions/1370)
- Adapt the restart-only menu design from Mythical Larp `09da18b1052615da370e0219a46ff8588349090a`
  and its offline durable query from `8c32f20bd4a92812294d56d38ffe042bfc920757`.
  Jaxe `2b12920cca10b77292a1c30baa9a7e69457bdb83` enables two add-ons by default, while
  Gimzzy `489c750e1497844fa950f1bd60bf5502d5ef03f9` defaults to an empty environment allowlist.
  This port uses the existing per-title setting and a single Store ID.
  [Mythical Larp](https://radicle.network/nodes/oak.radicle.garden/rad:z2tadPKSM3uTodtWFW6Fxwco7aksS)
  [Jaxe source](https://git.gtahub.st/MrEikka/jaxe/commit/2b12920cca10b77292a1c30baa9a7e69457bdb83)
  [Gimzzy source](https://git.gtahub.st/gimzzy/GimzzyLarp/commit/489c750e1497844fa950f1bd60bf5502d5ef03f9)

### 2026-12-11 Story weather and streaming follow-up

- Add **F10 → Gameplay → Weather fix** for game build 1.0.2.1. It defaults to On and
  takes effect after a restart. It clears expired weather holds, releases weather locks
  left behind by scripts, and advances the season with the story. Weather changes follow
  the game's schedule. Subsequent game saves can retain the updated season.
  [Sousa RC3](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.3)
  [Source port](https://github.com/SousaTrashBin/larp/commit/9f4e6e6654171f609fa8620601d8096ad3abf855)
- Remove an intermediate allocation when recording texture readbacks, and preserve the
  console's real-time request class in the DirectStorage scheduler. These changes apply
  without changing shader, pipeline, or DirectStorage cache formats.
  [Sousa copyback port](https://github.com/SousaTrashBin/larp/commit/ca2c2677de4f7dc956747715385f1cc1ad811130)
  [Sousa request priority port](https://github.com/SousaTrashBin/larp/commit/522bc20ec69c81b198d2c74bdbd44a768fab5e3b)

### 2026-12-11 RDNA 3 source update

- Add two pixel shader workarounds from Jaxe 10.1 for descriptor loops identified in RX 7900 XT
  device-loss reports. The shaders use live lanes after a discard. Texture filtering near the discard
  edges can differ. The existing per-program keys retranslate the affected shaders.
  [Jaxe source snapshot](https://git.gtahub.st/MrEikka/jaxe/commit/a11cc8da37f162d697e423912ecd00cb8cfd2ea3)
- A positive launcher cap above 60 FPS can now replace the 60 Hz interval requested by the title.
  Slower intervals requested by the title still take effect. For example, set `frame_rate = 120`
  in `options.ini` to request 120 FPS on the next launch.
  [Jaxe 10.1](https://github.com/JaxeMaster/Jaxe/releases/tag/v2026.12.10.1)
- Order ray-tracing copies against prior uses of the destination and the positions pool. Order ray-tracing
  reads and writes across the graphics and compute queues when either queue writes. Add numeric guards
  to five replacement shaders to avoid invalid ray, decal, and tonemapping inputs.
  [Sousa RC3](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.3)
- Retry save operations briefly on sharing errors. Record the blob count beside each new save
  manifest so a truncated manifest cannot displace the last complete version. Existing saves
  can still be read. Non-finite audio samples are treated as silence before convolution.
  [Sousa RC3](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.3)
  [CNF convolution fix](https://github.com/larpcity/larp/commit/5ef4c229e819cb30f08625a156aff0ea856368f8)
- Copy small, tightly packed linear texture slices in one operation. The DirectStorage decoded cache
  stops taking new entries when it reaches the cap or needs to leave 10 GiB free on the cache drive.
  [CNF texture copy](https://git.larpcity.xyz/larpcity/larp/pulls/4169)
  [CNF DirectStorage cache guard](https://github.com/larpcity/larp/commit/0f50bf7b181a9df3f3ea5a0bbdb8998d8486cccc)
- Keep the runtime caches. The changed shaders and their dependent pipelines may compile on the first
  run. Keep both save directories and replace the executable and replacement shader directory together.

#### Source review

| Source | Checked tips and releases | Decision |
|---|---|---|
| Sousa | `main` `dd0b6e02`, AMD full `b99615de`, [RC3](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.3) `a7541028`, [RC4](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.4) `0d6c6566`, [RC5](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.5) `f2000215` | Selected RC3 fixes from the history after RC2 `85764dda`. RC4 ray regeneration targets RDNA 4. RC5 reactive masks, RC3 root signature and memory changes, and launcher defaults need an RX 7800 XT comparison. Full-core preload is already available through `LARP_PRELOAD_THREADS=max`. |
| Jaxe | [10.1](https://github.com/JaxeMaster/Jaxe/releases/tag/v2026.12.10.1) GTAHub `a11cc8da`; [10.2](https://git.gtahub.st/MrEikka/jaxe/releases/tag/v2026.12.10.2) GTAHub `9625d99d` and GitHub `b44ad92c` | Compared both snapshots against `66e37da7` and verified the GitHub mirror runtime source matches the GTAHub releases. Ported two shader fixes and the higher launcher cap. The wider shader batch and live renderer changes need a separate comparison. The 10.2 hotfix changes multiplayer downloads and the updater. |
| CNF | New upstream `main` `fda23670`, GitHub mirror `85a8a209`, [AMD rc.4](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.4) `2554c234` | Selected shared fixes. The main and AMD histories were compared from `bf9ae05f` and `d61fde28`, respectively. |
| larp-amd | `main` `6b5c936a`, `strides-keep` `b5eeab8b`, [4.6.1](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6.1) | Both watched branches match the previous review. |
| Darner | `main` `2d530f88`, [December 10.05](https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.10.05) `4c2f121d` | The old tip `35006bc3` is on `pre-rebase`. The current branch's latest commits focus on Darner's preload and launcher. Darner reverted the separate pool for heavy pipelines after it slowed cold preload. |
| Darp | `main` `6778ad2a`, [1.2.4-darp.4](https://git.gtahub.st/Dankster/Darp/releases/tag/v1.2.4-darp.4) `63e97e5e` | New commits include launcher changes and F10 apply and pacing behavior that would change this branch's settings precedence. |
| ReVictory-RDNA3 | `main` `c223e9c3`, [3.8.1](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.8.1) `5dafa2ad` | The only new main commit since `d05a2a25` updates the benchmark write-up. |

### 2026-12-11 Kerosene story-mode menu

- Add **F10 → Gameplay → Kerosene mod menu**. It defaults to Off and takes
  effect after restarting Larp. Open the trainer with **F4** or **RB + D-pad right**.
- Pin Kerosene `v0.10.2-alpha` at `e324d6c` and build it with the reviewed
  ViceHook `a204bbb` and MinHook `9fbd087` sources. Larp loads the dedicated
  trainer and hook from `bin/kerosene/` with generic mod loading disabled.
  [Kerosene update guide](docs/kerosene-update.md)

### 2026-12-10 WorldSmith source migration and body-type slider

- Move the WorldSmith submodule to GTAHub and advance it to the reviewed
  `ef4f3ca` commit on the original history. It limits the body-type slider
  to the active character's game data. The build reuses the eleven verified
  catalogs and the existing Larp integration patch.
- The advertised GTAHub mainline has a different history and omits game data
  needed for a complete source build.
  [WorldSmith update guide](docs/worldsmith-update.md)

### 2026-12-10 Live vignette toggle

- Add **F10 → Graphics → Vignette** for game build 1.0.2.1. Off removes the
  post-processing vignette and screen gradient live, and Larp saves the choice in `settings.ini`.
- Restore both vignette tables and the time-of-day values after each post-processing update so
  switching back to On restores the effect. Existing caches can be reused.
  [PsyX84's vignette toggle](https://github.com/larpcity/larp/pull/3953)
  [CNF AMD restoration fix](https://github.com/larpcity/larp/commit/0154d7f897cb2bfea2c457a773b08a27d1ad83e5)

### 2026-12-10 F10 settings menu

- Replace the Picture page with General, Graphics, Gameplay, Controls, and Experimental pages.
  **General → Performance overlay (F9)** cycles through detailed stats, FPS only, and hidden.
  Graphics contains upscaling, frame generation, and HDR. Gameplay contains Depth of field.
  [F10 controls and settings](docs/controls-and-input.md#f10-settings-menu)

### 2026-12-10 Opt-in legacy shader multiply

- Add ReVictory's legacy multiply optimization in **F10 → Experimental → Legacy shader multiply**.
  Choose **Data** and restart Larp to try it. **Exact** is the default and uses the console's
  multiply semantics. `LARP_LEGACY_MUL` overrides the saved setting at startup. Remove any
  assignment in `bin/launch.ps1` to use the menu preference.
- Data mode assumes finite shader inputs. Overflow and signed zero can affect results. The port
  includes the follow-up checks for computed non-finite values and half conversions. ReVictory
  reported about 3.5% higher FPS in a stationary RX 7900 XTX test.
  [ReVictory v3.8](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.8)
- The shared translator changes produce new shader cache keys. Each mode has distinct keys.
  Keep the caches so compatible compiled pipelines can be reused, and warm up each mode before
  comparing frame times.

### 2026-12-10 AVX2 texture decompression

- Decode BCPack rANS texture data eight lanes at a time on AVX2 CPUs. Smaller lane groups use the
  scalar decoder. [Darp source commit](https://git.gtahub.st/Dankster/Darp/commit/7b79087db71cf6abe7ce2d1d7e030d4f280fe22b)
- Keep the caches when updating. DirectStorage checks the decoder identity and refreshes its decoded
  store as assets are read when needed.

### 2026-12-10 Frame generation and frame pacing

- Expand the render-target alias pool to fix the 4K native Ultra startup crash (#4585).
  [LarpCity AMD rc.3](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.3)
- Hold HUD-less frame captures through GPU execution so a later frame cannot overwrite a
  capture that frame generation is reading (#4335). XeSS FG tags its inputs in the copy-source
  state required by the SDK (#639).
  [Sousa AMD full 4](https://github.com/SousaTrashBin/larp/releases/tag/v1.2.4-amd-full-4)
  [larp-amd 4.6.1](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6.1)
- Apply the launcher frame-rate cap at the frame clock, including 40, 45, and 50 FPS.
  A positive `frame_rate` in `options.ini` takes precedence over the F10 cap for that run.
  [Jaxe December 9.3](https://git.gtahub.st/MrEikka/jaxe/releases/tag/v2026.12.09.3)

### 2026-12-10 Makeup fixes and faster warmup

- Correct compact pixel shader export routing and bound the decoration blur's table reads.
  Together these fix makeup placement and opacity.
  [Sousa AMD full 4](https://github.com/SousaTrashBin/larp/releases/tag/v1.2.4-amd-full-4)
  [LarpCity #3260](https://github.com/larpcity/larp/pull/3260)
  [LarpCity #3261](https://github.com/larpcity/larp/pull/3261)
- Pipeline workers look ahead for graphics work that can compile in parallel without waiting on
  the same shader. Draw requests keep their priority.
  [LarpCity #4434](https://github.com/larpcity/larp/pull/4434)
- DirectStorage reuses a pool of concurrent read handles on non-seeking drives. Seeking or
  unclassified drives use the original handle.
  [LarpCity #3951](https://github.com/larpcity/larp/pull/3951)
- Keep the caches when updating. The shared translator changes cause a one-time shader
  retranslation. Pipelines with identical translated bytes and pipeline state can be reused.

### 2026-12-10 Scoped shader cache

- Ported LarpCity's per-program cache keys for ray queries and site planning, lane analysis,
  wave exchange and pairing, BVH intersections, VGPR permutations, and loop analysis.
  The keys account for AMD's wave32 retry and use the same depth-of-field patches as translation.
  [LarpCity v1.3.0](https://github.com/larpcity/larp/releases/tag/v1.3.0)
  [AMD wave32 cache key fix](https://github.com/larpcity/larp/commit/90cbf6816b4a1d33c7a0ef1da1aec6795cb5d5a8)
- Keep the caches when updating. The new shader keys make the first launch translate shaders
  again. Compatible compiled pipelines can be reused when the resulting shader bytes and
  pipeline state match. Later edits limited to scoped modules invalidate only their dependent
  shaders.

### 2026-12-10 RDNA 3 source update

- **F9** cycles through detailed diagnostics, FPS only, and hidden. The detailed panel adds CPU
  and thread usage, system RAM, adapter details, session time, and upscaler, frame-generation,
  Anti-Lag 2, and ray-tracing activity to the existing frame times and VRAM breakdown.
  [Jaxe AMD snapshot](https://git.gtahub.st/MrEikka/jaxe/commit/66e37da734253ec35aa5e53a2cf06cfcbd4434b3)
- Mesh dispatches use the command list's existing D3D12 List7 interface. The panels reuse a
  glyph's antialiasing calculations within each raster.
  [Jaxe mesh recording](https://git.gtahub.st/MrEikka/jaxe/commit/64eb9a0f)
  [Jaxe overlay rasterization](https://git.gtahub.st/MrEikka/jaxe/commit/82b56238)
- Fix read unlocks that could close a pending buffer write, descriptor table invalidation for
  out-of-range or empty writes, and unaligned pipeline shader subobjects.
  [CNF buffer locks](https://github.com/larpcity/larp/commit/323edde0edda93788e7bf58947963b16280c6f45)
  [CNF descriptor tables](https://github.com/larpcity/larp/commit/bf9ae05fa9cdc959900080b1d3da9fb5e38b1b0e)
  [CNF pipeline streams](https://github.com/larpcity/larp/commit/e221ce2ad6d0e95322e04b668d4b623e3ea69c32)
- Changing the AMD FSR frame-generation version no longer changes the title pipeline warm
  manifest's identity. The first run with an explicit version may rebuild its warm manifest once.
  [Sousa warm manifest](https://github.com/SousaTrashBin/larp/commit/6d9fb3be2b614289f85b78cc4d08632d6a9dcd20)

### 2026-12-08 Sousa RDNA 3, FSR 3.1 FG & Intel XeSS merge

Merged selected performance, stability, visual, audio, and upscaling/frame-generation improvements from `SousaTrashBin/larp` (`v1.2.4-amd-full` at `4ee9016`), filtered strictly for AMD RDNA 3 (`RX 7800 XT` + `7800X3D`), plus F10 UI integration for Intel XeSS SR and XeSS Frame Generation. The local ports span `897f249b` through `23cedfc5`.

#### Added
- **Intel XeSS Super Resolution & XeSS Frame Generation**: ported `xess.rs` and `xefg.rs` from Sousa/Thanos Larp v5.5.1 (`45313e1`, `cae6156`). Auto-discovers `libxess.dll`, `libxess_fg.dll`, and `libxell.dll` in `bin\xess\`, `bin\`, or `LARP_XESS_PATH`. Selectable directly in **F10 → Graphics → Upscaler (`xess`)** and **Frame generator (`xess`)** with **Frame generation (`2x`–`4x`)** or `LARP_XESS_FG=2..4`.
- **FSR 3.1 frame-generation car, shadow & edge passes** (`fgcar/`, `patches/fsr3-*.patch`, `crates/larp-gpu/ffx/`): swaps AMD's FSR 3.1 disocclusion and interpolation passes (`LARP_FG_CAR_FIX`, `LARP_FG_CAR_SHADOW`, `LARP_FG_EDGE_FIX`, on by default) to remove car smearing, shadow edge double-vision, and screen-edge smearing.
- **TAA bypass & sampler mip bias**: automatically bypasses title TAA (`taa = 0`) when an external upscaler is active (`LARP_KEEP_GAME_TAA=1` keeps title TAA) and adds opt-in `LARP_MIP_BIAS` (`auto`, `auto-soft`, or explicit offset).
- **HDR CLI & F10 control**: added `--hdr` CLI flag and **F10 → Graphics → HDR output** (`hdr`) without unsafe runtime environment mutation.
- **First-person & vehicle FOV overrides**: added 16:9 Hor+ FOV controls (`70`–`120` in steps of `5`, `LARP_FIRST_PERSON_FOV` / `LARP_FIRST_PERSON_VEHICLE_FOV`) preserving ADS zoom and sprint FOV scaling on build `1.0.2.1`.
- **Pro Audio MMCSS & Bink skip**: places XMA decoder, APU, mixer, and short-sleep audio pacer threads in Windows' `Pro Audio` class (`LARP_SOUND_THREADS=0` disables), and adds opt-in Bink intro/movie skipping (`LARP_SKIP_INTRO=1`, `LARP_SKIP_BINK=1|all`).
- **Build & allocator tuning**: enabled fat LTO (`lto = "fat"`), single codegen unit, `x86-64-v3` (AVX2), and `mimalloc` global allocator.

#### Changed & Fixed
- **Shader & GPU hot paths**: optimized RDNA 3 / GFX10 lowering, FP16/perm emission, replacement shader patterns, ray-tracing/descriptor/barrier/queue paths, over-budget VRAM pool reclamation, warm pipeline manifests, seeded catalog indexes, and `Device2` cache reuse.
- **HLE, memory & saves**: reused `xmem` freed pages when smaller, fixed `xasync` timer/cancellation races, made `xgamesave` migration async, and improved lock-free audio slot handling.
- **GPU stability & presentation**: added `FenceRef` wait elision, DXGI TDR checks (`end_if_removed`), `COPY_SOURCE` copy barriers, typed buffer format checks, startup neutral grey texture (`Host::neutral_texture`), worker `catch_make` panic recovery, and `SaveGate` pipeline flushing on exit.
- **Window & display fixes**: added per-monitor DPI awareness (`LARP_DPI_SCALED`), display keep-awake (`SetThreadExecutionState`), black class brush background erase, `WM_CLOSE` title-window filtering, `WM_PAINT` handling, and FSR FG header version negotiation with older FidelityFX runtimes.
- **Runtime update notes**: Replace `Larp\bin\larp.exe` and `Larp\bin\shader-replace\` together, stage Intel XeSS SDK DLLs into `Larp\bin\xess\`, keep saves/storage/`settings.ini`, and clear `Larp\cache\shaders\` and `Larp\cache\pipelines\` before first launch.

### 2026-12-08 RDNA 3 update

- Added opt-in MVFG in **F10 → Graphics → Frame generator**. It uses depth and motion vectors at
  render resolution and supports 2x through 4x. The port uses the existing HUD capture and restores
  the HUD on generated frames where the output format supports it. An explicit selection takes
  effect live and is saved with the title settings. Keep FSR as the upscaler and set
  **Frame generation → 2x** to compare MVFG with FSR frame generation.
  [Upstream implementation](https://github.com/larpcity/larp/pull/98)
- Precreate host mip textures on a worker with a bounded queue and retry failed allocations when
  recording their uploads. Sousa's donor trace measured p99 mip recording at 3.27 ms, down from
  4.26 ms. [Sousa `906f87b`](https://github.com/SousaTrashBin/larp/commit/906f87b2c95aeb704d8a33ddf503c2cef9c2256e)
- Detile loaded textures on a worker by default. Snapshot memory is capped at one eighth of the
  lower of available physical RAM and commit headroom, up to 256 MiB. Under pressure, detiling
  stays inline. Set `LARP_DETILE_DEFER=0` for inline detiling.
  [Sousa `0cc0035`](https://github.com/SousaTrashBin/larp/commit/0cc0035293bb3b1762b0846a35d8772628bb2f65)
- Batch GPU-owned shadow copy references in the indexed view-heap pass while preserving the
  copy dependencies and resource lifetimes through GPU completion.
  [Sousa `061c3a6`](https://github.com/SousaTrashBin/larp/commit/061c3a6b674a16f3843fb22c1996dfbd8f7314fa)
- **F10 → Gameplay → Depth of field** defaults to Off and takes effect at startup. The setting is
  saved in the title's `settings.ini`. Off zeros the circle of confusion in the matching shaders
  while preserving the passes that produce their render targets. Affected shaders have separate
  cache entries for each mode.
  [Darner `4da8932`](https://git.gtahub.st/trustno1/Darner/commit/4da8932cd5638fd6c6d0205cfbd52c772c9fa4ad) · [DropItLikeItsHot `48e671e`](https://github.com/RicerBoy/DropItLikeItsHot/commit/48e671eecb16a3a145dd4d89cd32e7bcff9a16bb)
- Reduced cold shader translation work by reusing lowering analysis, indexing descriptor readers,
  and reducing control-flow table overhead. CNF measured 78.9 seconds less wall time on wave32
  and 91.2 seconds less on wave64 in its 19,077-shader benchmark. [CNF `dc8fb7b`](https://github.com/gamingwithhomie/larp/commit/dc8fb7bd8181ce2e423822327d975658b69e911e)
- Texture tiling and detiling now copy whole macro-tile strips and reuse swizzle tables. On the
  7800X3D, the median detile time for a 4K BC7 mip chain fell from 1.26 ms to 0.54 ms, and a 2K
  RGBA8 mip chain fell from 1.09 ms to 0.54 ms. The byte-for-byte reference tests passed.
  [CNF `bc0ba8d`](https://github.com/gamingwithhomie/larp/commit/bc0ba8de6e0ee5f3995b715de5ebd3d7afca0a3b)
- Reused scratch space when replacing or removing overlapping GPU buffer records.
  [CNF `fdb35be`](https://github.com/gamingwithhomie/larp/commit/fdb35be7c1f42c9f47eaa3ba692e26111404b129)
- Ordered sparse tile unmaps after pending copy-queue writes and added submission order coverage.
  [CNF `0cf2a35`](https://github.com/gamingwithhomie/larp/commit/0cf2a35fb573cf9fec587e3827f52be911403a97) · [CNF `f9fca02`](https://github.com/gamingwithhomie/larp/commit/f9fca02bf5d405ba402f23ea88319caf29f418f5)
- Sized packed ray-tracing index copies from every block record, and reserved the local VRAM
  placement budget atomically when streaming workers race.
  [CNF `e94d3ce`](https://github.com/gamingwithhomie/larp/commit/e94d3ce225ec4f49c756bb160a4a725690b8263e) · [larp-amd `b53f699`](https://github.com/iceboerg00/larp-amd/commit/b53f699e00b9fe15c2f90522a6b7359d0f9950d2)
- Added DropItLikeItsHot and Mythical Larp to the source review list. Retired larp-native and the
  older GTA HUB CNF mirror.
- The new translator uses new cache keys. Existing entries are safe to keep. Expect new shader
  translations and pipeline warmup on the first launch.

### 2026-12-07 RDNA 3 imports

- Widened eligible RDNA 3 descriptor joins, improved integer image loads and heap-selected integer
  atomics, and refined wave32 rules. Reduced allocations in GVN. Added natural-loop LICM and the
  water tile shader replacement. [CNF #2191](https://github.com/gamingwithhomie/larp/pull/2191)
- Added opt-in AMD Anti-Lag 2 and its F10 control, native upscaler scale, and the single-CCD
  placement choice on symmetric multi-CCD systems. The Ryzen 7 7800X3D keeps its V-Cache CCD
  under the default placement policy.
- Overlapped GPU copies with recording and submission. Reduced CPU work in copy submission,
  descriptor retirement, heap lookups, and pipeline catalog decoding. Pipeline warmup shares a
  graphics-state cache and throttles under Windows commit pressure. Set
  `LARP_PIPELINE_COMMIT_BRAKE=0` to disable throttling. Drawn-pipeline history ages over ten runs
  by default.
  [ReVictory-RDNA3 #105](https://github.com/VGLALALA/ReVictory-RDNA3/pull/105), [#107](https://github.com/VGLALALA/ReVictory-RDNA3/pull/107)
- Bounded DirectStorage staging bypass and capped the default decompression worker count by
  installed RAM. Reused XMA, Opus, and DSP scratch storage and kept old save data in place when
  a blob cannot be read. Fixed async cancellation, input script parsing, F10 input release, and
  duplicate diagnostic archive names.
- On the first launch after replacing the executable and shaders, start with fresh
  `Larp\cache\shaders` and `Larp\cache\pipelines`. Keep the title saves and storage.

### Added

- AMD FSR accepts opt-in automatic exposure and pre-exposure overrides through
  `LARP_FSR_AUTO_EXPOSURE` and `LARP_FSR_PRE_EXPOSURE`. [CNF `718f436`](https://github.com/gamingwithhomie/larp/commit/718f436855be76da2120112c23ef6aa0b745f4c4)
- The four keyboard right-stick directions are editable in F10. The default uses the active
  bindings file. Darner mode accepts `LookUp`, `LookDown`, `LookLeft`, and `LookRight` in
  `bindings.ini`. The other mouse mode uses `right_stick_*` in `controls.ini`. [CNF `6e2e7f1`](https://github.com/gamingwithhomie/larp/commit/6e2e7f180263746385f849af77b98e5ea648cc8d)
- Hold Alt in Darner mouse mode to steer a positional right stick in minigames. It holds its
  deflection until moved or released. W and S operate the left stick in the driver seat while
  Alt is held. [CNF Mouse & Keyboard `5866481`](https://git.gtahub.st/GreedTV92/CNF-Mouse-Keyboard/commit/586648135bbd1d924d4b65a83d27c18e06d8cfd7)
- **First-person view** on game build 1.0.2.1, toggled with F7 or the F10 menu.
- **Darner mouse and keyboard** can be toggled in the F10 menu while playing.
- **HUD exclusion for FSR frame generation** reduces HUD ghosting during interpolation.
  Set `LARP_FG_HUDLESS=0` to disable the capture.
- `LARP_DSP_GAIN` adjusts convolution gain for effects such as TVs and phone calls.
  `LARP_DSP_CONVOLVE=0` silences the convolution output.
- `LARP_UPSCALER_SCALE` accepts named modes such as `quality` alongside numeric scales.
  Release builds honor explicit debug logging through `LARP_LOG` or `RUST_LOG`.
- `LARP_FRAMETIMES` appends one interval in microseconds per measured title present to a
  specified file.
  [ReVictory-RDNA3 `2034ae2`](https://github.com/VGLALALA/ReVictory-RDNA3/commit/2034ae274d89d66e2e3209eaa9001c57a0b46254) · [Donor RX 7900 XTX benchmarks](https://github.com/VGLALALA/ReVictory-RDNA3/blob/d66c8521f8b26535e9fc4bd1b4ae40fd7e39aab6/docs/bench-2026-12-06.md)

### Changed

- Pipeline creation caches serialized D3D12 root signatures per `Host` and borrows translated DXIL
  slices without copying, keeping cache keys and COM lifetimes scoped to the device.
  [CNF #1686](https://github.com/gamingwithhomie/larp/pull/1686)
- Heap-view passes compute total span bytes only when emitting the growth debug log, skipping an
  unconditional span scan. [CNF #1481](https://github.com/gamingwithhomie/larp/pull/1481)
- Title recording threads (console processors 8–12) and layer frame threads run at
  `THREAD_PRIORITY_HIGHEST` by default, even on homogeneous-core CPUs such as the Ryzen 7 7800X3D.
  Set `LARP_RECORD_PRIORITY=off` to leave thread priorities unchanged.
  [larp-amd #248](https://github.com/iceboerg00/larp-amd/pull/248)
- Untouched host command lists with no ordering or counting commands (global barriers, legacy
  `ResourceBarrier` calls, or occlusion queries) are omitted from `ExecuteCommandLists`
  (`LARP_SKIP_EMPTY_LISTS=0` disables), while staying active under `LARP_CARD_TIMES`, Tracy
  cardzones, and `LARP_GPU_TIMING`.
  [ReVictory-RDNA3 `f4643bd`](https://github.com/VGLALALA/ReVictory-RDNA3/commit/f4643bdcb1ff6e88389c09ef003e5531eca26187) · [Barrier fix #102](https://github.com/VGLALALA/ReVictory-RDNA3/pull/102)
- Descriptor-slot retirement advances a queue cursor as entries receive their GPU stamps,
  reducing repeated scans under the queue lock. [CNF #1576](https://github.com/gamingwithhomie/larp/pull/1576)
- Write-watch lookups binary-search the merged page ranges. View guards allocate only for
  dirty runs, and single-block writes and remaps use a shorter path. The port keeps this
  branch's instrumented journal mutex. [CNF #1587](https://github.com/gamingwithhomie/larp/pull/1587)
- Draws skip repeated topology, viewport, scissor, blend, stencil, and depth-bounds commands.
  State is replayed when a command list needs it again. [CNF #1557](https://github.com/gamingwithhomie/larp/pull/1557)
- DirectStorage reopens an archive for each worker on first use, so Windows can run their
  reads concurrently. A failed reopen falls back to the original handle. [larp-amd #134](https://github.com/iceboerg00/larp-amd/pull/134)
- Frame generation paces presentation from GPU completion. The swap chain prefers a
  dedicated queue and sizes buffers from the window's client area in physical pixels,
  capped by the largest game plane. Queue failures fall back or skip the affected present
  as appropriate, and swap-chain recreation waits for the old queue work.
  [larp-amd #218](https://github.com/iceboerg00/larp-amd/pull/218)
- DXBC hashing uses precomputed MD5 constants and stack buffers. The GFX10 decoder uses a
  direct opcode table, and VALU width parsing avoids temporary allocations.
  [CNF hash](https://github.com/gamingwithhomie/larp/commit/5ed69ae7a2fc56dc0be6ce75ac92b168e6a011d7) · [CNF opcode and width lookup](https://github.com/gamingwithhomie/larp/commit/17f7c2f20b2065472a99356862308d8fe02cc0bc)
- Repeated copies to an identical GPU buffer range keep the last submitted write without
  re-sorting the range. [CNF #1070](https://github.com/gamingwithhomie/larp/pull/1070)
- The ray-tracing triangle-copy pass loads a geometry's transform once per active dispatch
  thread and reuses it across vertices and iterations. [CNF #1278](https://github.com/gamingwithhomie/larp/pull/1278)
- Non-lasting quad-mask pipeline variants use their base pipeline while the variant compiles,
  avoiding render-thread stalls even when `LARP_PIPELINE_WAIT_MS` is unset. With
  `LARP_PIPELINE_WAIT_MS` set, the wait budget remains available for non-quad draws that need it.
  [CNF #1277](https://github.com/gamingwithhomie/larp/pull/1277)
- Shadow buffer comparisons use AVX2 when supported. Idle shadow snapshot buffers now have a
  total cap of 64 MiB, and evicted buffers are freed after unlocking the pool.
  [larp-amd AVX2](https://github.com/iceboerg00/larp-amd/commit/4215f136773fa2b8ffa2c4be7eafe1d61b7a9efa) · [CNF #1434](https://github.com/gamingwithhomie/larp/pull/1434)
- Command lists keep a sparse map of persistent descriptor tables, release oversized scratch
  vectors at reset, and retain up to eight recycled entries. Placed-texture diagnostics count
  cache hits with padding using a counter. [CNF `a3e5531`](https://github.com/gamingwithhomie/larp/commit/a3e55315a7ba6de5c9a5a74fd234fd92da6ddbb9)
- Reclaim idle CPU-side persistent descriptor table allocations after 16 unused command-list
  resets. The original cleanup came from the GIMZZY 2.0.0 snapshot.
  [Local port](https://github.com/joojoooo/larp-slopsoup/commit/c18f1ce1b48f44b0932692fa8fbb7474adf4e994)
- The inactive mip cache enforces its budget-derived ceiling on every insertion. Completed,
  idle upload arenas are reclaimed after five seconds. [CNF `e159429`](https://github.com/gamingwithhomie/larp/commit/e159429457f86462a432e2fb498d0993e58e4f87)
- Idle title-memory windows use the lower of free physical RAM and estimated Windows commit
  headroom, with potential page-file growth included by default. [ReVictory-RDNA3 `6cdf588`](https://github.com/VGLALALA/ReVictory-RDNA3/commit/6cdf5883182810bfe2ddca027d787c23e5483fad)
- Translated RayQuery paths skip procedural primitives. Larp builds triangle-only bottom-level
  acceleration structures. [CNF `f8141d2`](https://github.com/gamingwithhomie/larp/commit/f8141d299f2ac9a35764a784d65d2ff0cb324f57)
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

- Ensure host and layer-internal raw command lists (including `Host::execute`, `Host::execute_own`,
  `Host::present` swap-chain copy/planes/overlay recording, empty ray-tracing TLAS setup in
  `rt::make_empty`, and diagnostic readback/pass-capture lists) are marked `must_run` and never
  omitted by `LARP_SKIP_EMPTY_LISTS`, fixing a black/frozen window when no title `HostList`
  tracking is recorded on the list while keeping empty-list skipping on deferred title
  submissions (`Host::execute_late`).
  [ReVictory-RDNA3 #114](https://github.com/VGLALALA/ReVictory-RDNA3/pull/114)
- Rebuild the swap chain when the game destroys its first window and presents to a replacement
  window. This addresses a white window with working audio and input.
  [CNF #1329](https://github.com/gamingwithhomie/larp/pull/1329)
- Present the HDR10 scene as the base at custom resolutions when the game supplies the SDR
  interface first. Accept whitespace around `1` in `LARP_HDR` and `DARNER_HDR`.
  [CNF #1146](https://github.com/gamingwithhomie/larp/pull/1146) · [CNF #982](https://github.com/gamingwithhomie/larp/pull/982)
- Treat a light record that points to a non-RT heap descriptor as a missed shadow ray.
  The host marks RT descriptors so that five replacement shaders can check them before tracing.
  [CNF #1042](https://github.com/gamingwithhomie/larp/pull/1042)
- Placed descriptor keys ignore padding, preserve Texture1DArray minimum LOD, and force a
  rebuild when the title creates another view at the same address. [CNF `a3e5531`](https://github.com/gamingwithhomie/larp/commit/a3e55315a7ba6de5c9a5a74fd234fd92da6ddbb9) · [CNF `d569e10`](https://github.com/gamingwithhomie/larp/commit/d569e1002d7174deb3669b3afe7f8cfb68e67493) · [CNF `a398502`](https://github.com/gamingwithhomie/larp/commit/a398502ab502bfc64f5fde4189023d30b8a3a9c4)
- Heap-selected typed buffer views use matching DXIL types for d16 integer loads and stores.
  Normalized buffer codes round to the nearest float, and four replacement shaders mask
  format flags out of buffer strides. [CNF `7fbcda4`](https://github.com/gamingwithhomie/larp/commit/7fbcda4bdbc4c0998de696b6d829a70bfdb3f566) · [cool_fox `9a6c829`](https://git.gtahub.st/mangfufu/cool_fox/commit/9a6c829d6818a0ca0f1029d417e1e5eef6714eae)
- The cascade replacement reads its scalar `R32_UINT` view as an integer.
  [CNF `69b17a9`](https://github.com/gamingwithhomie/larp/commit/69b17a98aa1e8440ab72e8d65291ba3940457671)
- Native Windows AMD scalarizes uniform, nonconstant pixel-shader heap indices by default.
  Compute shaders that combine view reads and writes with a group barrier mark their UAV
  handles globally coherent. [CNF `e63f5f1`](https://github.com/gamingwithhomie/larp/commit/e63f5f1334c8155674b6ccdfbea55508026c5145) · [CNF `df50774`](https://github.com/gamingwithhomie/larp/commit/df507746a09b9104db8ed216cef5c2cb89a68969)
- APU heap range checks reject arithmetic overflow and accesses that extend beyond the allocation. [CNF `0d9d55f`](https://github.com/gamingwithhomie/larp/commit/0d9d55ffa14fa62aab1a6ad4c2c3e22123ca3591)
- Restore missing phone-call audio with CNF's `DECODE_CONVERT_OPUS` and `CONVERT_PCM` fixes
  and XMA2 overlap carry. [Local port](https://github.com/joojoooo/larp-slopsoup/commit/1250552dd9e17421011ba9d971f62dac247d30f4)
- Pipeline streams reject truncated subobjects and accept final blend and sample descriptions without trailing alignment. [CNF `37f7cb9`](https://github.com/gamingwithhomie/larp/commit/37f7cb9b0478e7b56d9765da9172f38d604bb0a9) · [CNF `bd86052`](https://github.com/gamingwithhomie/larp/commit/bd86052916ca3dd28d3f9643d7f947ccd0c8e756)
- `controls.ini` accepts UTF-16 LE and BE with a byte order mark. Legacy code-page bytes in comments no longer prevent loading valid bindings. [CNF `db2e75e`](https://github.com/gamingwithhomie/larp/commit/db2e75e97f88b36a0856bb29100409d6dc35a3d7)
- `v_interp_p2_f16` now applies output scaling and clamp, and writes the selected
  half of the destination register. Calvix2k's VIctory fix also appeared in DelusionFix
  and GIMZZY. [VIctory PR #1696](https://github.com/Marvisak/VIctory/pull/1696) · [DelusionFix](https://github.com/DelusionalWizard/DelusionFix)
- On AMD GPUs, translated BVH builder atomics issue a UAV memory fence. Use
  `LARP_BVH_FENCES=0|1` to override the default.
  [Local port](https://github.com/joojoooo/larp-slopsoup/commit/19bb0d2696b3648099bbeecfa7e0e063ef9e2410)
- Shader loads and stores spanning a guest page boundary use the mappings for
  both pages. [CNF `9150c78`](https://github.com/gamingwithhomie/larp/commit/9150c78a553b7499f9f2f13399a0dca5af51291a)
- On the verified 1.0.2.1 retail executable, the range allocator serializes slot
  updates and rejects reserved and out-of-range free-node indices.
  [deebsy's CNF port](https://github.com/gamingwithhomie/larp/pull/709) · [vMohammad24's VIctory-xmem fix](https://gf.openbay.app/lobomfz/VIctory-xmem/pulls/466)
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

- The maintainer's Jason house test recorded **+8 FPS** on the reference RX 7800 XT system.
  [Before `a2674ee`](https://github.com/joojoooo/larp-slopsoup/commit/a2674eefdcf2403122d6174eb616d188a544fa44) · [After `b43ac65`](https://github.com/joojoooo/larp-slopsoup/commit/b43ac654ab32cb26ef37f595fb4fd463837837ec)
- The 2026-12-07 performance import brings in CNF #1686 (`ecf0a4b`, `b9e23f8`), CNF #1481
  (`a1b9178`), the thread-priority portion of larp-amd #248 (`097d39f`, excluding `RUST_FRAME_TIMES`
  and `RUST_HEAP_DEDUP`), and ReVictory-RDNA3's empty-command-list skipping (`f4643bd`) with the
  legacy `ResourceBarrier` `must_run` safeguard from #102 (`b332943`), a `LARP_GPU_TIMING` guard,
  and raw-list guards (`must_run` in `Host::execute` and `Host::execute_own` from
  [ReVictory-RDNA3 #114](https://github.com/VGLALALA/ReVictory-RDNA3/pull/114) `2124fb9`, covering
  `Host::present`, `rt::make_empty`, `capture`, `passrec`, and release `LARP_GPU_TIMING` fallback
  while preserving `LARP_SKIP_EMPTY_LISTS` on deferred `Host::execute_late` title lists, plus
  never skipping `own` lists in `Host::submit`).
  The golden root-signature serialization test probes whether the host's `d3d12.dll` accepts SM 6.6
  direct-heap flags in unconfigured test binaries, validating parameters, ranges, samplers, and IA
  flags bit-for-bit on Windows 10 inbox `d3d12.dll` as well. The `submit_disposition` unit test
  validates empty-list skip rules without needing enhanced barriers, while hardware D3D12 raw-list
  execution remains `#[ignore]`. The Windows x64 release build (Rust 1.98.1, DXC 1.10.2611.19),
  diagnostics check, 85 replacement `.dxil` outputs with 69 matching sidecars, and 227 default
  workspace unit tests pass (with 27 ignored hardware, controller, external-file, DXC, and
  benchmark tests skipped). Existing shader, pipeline, image, and DirectStorage caches remain
  compatible and can be kept; gameplay FPS and frame-time verification on the RX 7800 XT / 7800X3D
  remain pending.
- The graphics and stability follow-up passed the Windows x64 release build and 102 default
  tests, including SDR and HDR10 plane selection. DXV accepted all 85 replacement shaders.
  Five shadow replacements changed, and all 69 sidecars matched source. Page-boundary
  dispatch and disk shader and pipeline cache replay passed on the RX 7800 XT. In-game
  HDR, window recreation, and world-entry behavior still need verification.
- The Windows x64 release build passed with Rust 1.98.1, MSVC 14.44.35207, and Microsoft
  DXC 1.10.2611.19. The diagnostics build check passed. DXV accepted all 85 replacement
  shaders, and all 69 sidecars matched source. The GPU, HLE, and shader crates passed
  96 default tests. The RX 7800 XT passed
  the typed-buffer, 192-case page-boundary dispatch, disk shader-cache replay, and
  native pipeline-cache readback tests. The WARP device offered Shader Model 6.2.
- The standalone DXBC hash benchmark processed 100 × 512 KiB in 64 ms, down from 331 ms
  with the previous implementation. Gameplay FPS and frametime measurements are pending.
- Existing caches can stay in place, including the image and DirectStorage caches. The shader
  source fingerprint changes, which can trigger fresh translation and pipeline compilation
  during the first launch.
- The GFX10 port retains the existing instruction traversal and far-jump handling. ReVictory-RDNA3's
  empty-list optimization was deferred in that earlier import because the legacy buffer barrier can
  record a D3D12 synchronization command by itself; the 2026-12-07 performance import later added
  it with the `must_run` safeguard. [Legacy barrier](crates/larp-gpu/src/list.rs#L976-L1001) · [Donor patch and benchmark](https://github.com/VGLALALA/ReVictory-RDNA3/commit/f4643bdcb1ff6e88389c09ef003e5531eca26187)
- The Windows x64 release build passed with Rust 1.98.1 and Microsoft DXC 1.10.2611.19.
  Verified 85 compiled replacements and 69 matching sidecars. The GPU, HLE, and shader
  suites passed 88 default tests. The RX 7800 XT passed the four typed-buffer dispatch tests,
  page-boundary dispatch, and disk shader-cache replay with Agility SDK 620. DXC disassembly
  and the GPU diagnostics check passed. The system WARP device offered Shader Model 6.2.

- The whole-wave f16 inline-constant test passed on Larp before a translator change. Larp's
  DPP and SDWA moves already lower through the modified integer values, and native Wave64
  is already preferred on RDNA 3. [VIctory f16](https://git.gtahub.st/github/Marvisak--VIctory/commit/f3578e386ea0f06153445af10a698df029620aad) · [ReVIctory #135](https://github.com/ReTerryDavis/ReVIctory/pull/135) · [ReVIctory #95](https://github.com/ReTerryDavis/ReVIctory/pull/95)
- The tree-blink and black-sky patches depend on ReVIctory's descriptor submission and
  level-2 in-place buffer paths. The queue marks and pool retirement changes target that
  renderer's texture queue and allocation pools. These remain outside this import.
  [Tree blink](https://github.com/ReTerryDavis/ReVIctory/pull/178) · [Black sky](https://github.com/ReTerryDavis/ReVIctory/pull/128) · [Queue marks](https://github.com/ReTerryDavis/ReVIctory/commit/bbcc5136581c3ae8d0251dfc86ace0e1c22b5ce0) · [Pool retirement](https://github.com/ReTerryDavis/ReVIctory/commit/b172f03a07e1a275cd98e844d4f3e0b812b8f828)
- The positional right-stick port uses explicit Alt activation. The donor's automatic
  minigame detection depends on camera hooks and offsets from its separate input implementation.
- Shader and pipeline keys change in this update. Existing caches can stay in place.
  Expect translation and pipeline compilation on first launch. Texture reloads, long-session
  memory, and ray-query performance still need gameplay measurements.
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
