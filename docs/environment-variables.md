# CLI Commands & Environment Variables Reference

---

## 1. CLI Subcommands (`larp.exe`)

| Command | Description |
|---|---|
| `larp.exe run "<game_exe>" --execute [--console series-x\|series-s] [--stream-budget <MB>]` | Runs the title (normally invoked via `series-s.cmd` / `series-x.cmd`). |
| `larp.exe nv-profile` | Shows the current NVIDIA driver shader heap (`0x001ABC0F`) setting for `larp.exe` (no Admin needed). |
| `larp.exe nv-profile --mb 2048` *(or `1024`)* | Creates/updates the `"Larp (shader heap)"` NVIDIA driver profile (run from **Administrator** PowerShell/CMD). |
| `larp.exe nv-profile --remove` | Removes the `"Larp (shader heap)"` NVIDIA profile (requires Administrator). |
| `larp.exe zip-logs` | Bundles `logs/*.log`, `options.ini`, `controls.ini`, `crashes.log`, and `settings.ini` into `Larp\logs\larp-logs-<timestamp>.zip` with your Windows username stripped out. |
| `larp.exe config` | Displays active `LARP_GAME_DIR`, `LARP_CACHE_DIR`, and `LARP_DATA_DIR` paths. |

---

## 2. Environment Variables (`LARP_*`)

Set these in `Larp\bin\launch.ps1` after it clears inherited `LARP_*` variables, or in your
shell before running `larp.exe run` directly. Boolean switches in the table accept
`0`, `off`, `false`, and `no` as off. Other nonempty values enable them.

### Input, Mouse & DualSense
| Variable | Values | Default | Description |
|---|---|---|---|
| `LARP_CONTROLS` | `auto`, `mnk`, `pad` | `auto` | `mnk` forces PC Mouse & Keyboard mode; `pad` disables Raw Input mouse capture; `auto` uses KB+M until a gamepad is used. |
| `LARP_MOUSE_SENS` | float (e.g. `1.0`, `1.5`) | `1.0` | Mouse look sensitivity multiplier (can also be set in `controls.ini`). |
| `LARP_MOUSE_INVERT_Y` | `0`, `1` | `0` | Inverts vertical mouse look when `1`. |
| `LARP_WHEEL_SCROLL_INVERT` | `0`, `1` | `0` | Inverts scroll-wheel weapon/radio cycling direction. |
| `LARP_VEHICLE_AUTO_CENTER` | `0`, `1` | `1` | Set `0` to disable camera auto-center nudge behavior. |
| `LARP_PROMPTS` | `auto`, `playstation`, `keys`, `xbox` | `auto` | In-game button icon style (`auto` = PlayStation symbols if DualSense/DS4 connected; `keys` = PC keyboard key caps). |
| `LARP_DS_TRIGGERS` | `0`, `1` | `0` (`1` in `launch.ps1`) | Enables DualSense adaptive triggers over USB & Bluetooth. |
| `LARP_DS_LIGHTBAR` | `RRGGBB` hex or `off` | blue | Custom DualSense LED lightbar color (e.g. `FF0080`) or `off`. |

### Display, HDR, Upscaling & Frame Generation
| Variable | Values | Default | Description |
|---|---|---|---|
| `LARP_DISPLAY_MODE` | `windowed`, `borderless`, `fullscreen` | `windowed` | Enters borderless fullscreen at startup for `borderless` or `fullscreen`. |
| `LARP_DPI_SCALED` | any switch word | unset (off) | Leaves `larp` DPI-unaware, with windows stretched by Windows display scaling. By default `larp` declares per-monitor DPI awareness v2 at startup so window sizes and cursor coordinates are in physical pixels. |
| `LARP_WINDOW_SIZED` | `0`, `1` | `1` | Sizes swap-chain buffers from the client area in physical pixels, up to the largest game plane. Set to `0` to always use the largest game plane. |
| `LARP_PRESENT_QUEUE` | `0`, `1` | `1` | Uses a dedicated high-priority D3D12 queue for presentation when available. Set to `0` to present on the graphics queue. |
| `LARP_DARK_TITLE` | `auto`, `1`, `0` | `auto` | Applies Windows 10/11 dark title bar (`auto` follows system theme). |
| `LARP_SKIP_INTRO` | `0`, `1` | `0` | Skips the intro movie at start (the 3840x2160, 450-frame first movie), straight to the menu. No later movie is skipped. |
| `LARP_SKIP_BINK` | `0`, `1`, `all` | `0` | Skips Bink movies: `1` those that play once (logos, intros), `all` the looping ones too (menu backgrounds, which then stay dark). Movies looked up by `GetProcAddress` are not wrapped. |
| `LARP_SOUND_THREADS` | `0` to disable | on | Runs the XMA decoder (at `THREAD_PRIORITY_TIME_CRITICAL` unless `LARP_XMA_PRIORITY` is set), mixer, APU, and pacing threads in Windows' `Pro Audio` MMCSS class to prevent audio crackle under high CPU load. |
| `LARP_EXPOSURE` | `-2.0` .. `+2.0` | `0.0` | Live brightness offset in EV (also adjustable live in the `F10` menu). |
| `LARP_HDR` | `0`, `1` | `0` | Enables native HDR10 (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`) when Windows HDR is on. |
| `LARP_HDR_MAX_NITS` | `200..10000` | EDID | Overrides display peak luminance reported to the title in HDR10 mode. |
| `LARP_HDR_PAPER_WHITE` | `80..500` | `150` | SDR HUD / UI brightness in nits when `LARP_HDR=1`. |
| `LARP_FRAME_GENERATOR` | `dlss`, `fsr`, `mvfg` (or `1`, `2`, `3`) | DLSS where available, else FSR | Overrides the F10 generator choice. MVFG supports 2x through 4x using motion vectors at render resolution. |
| `LARP_FRAME_GENERATION` | `off`, `2x`, `3x`, `4x` | off | Overrides the F10 frame generation multiplier. The selected generator caps the multiplier at what it can produce. |
| `LARP_MFG_UNLOCKER` | `0`, `1` | `0` | Loads `winmm.dll` from `mfg\` before D3D12/NGX init to unlock DLSS Frame Gen on RTX 30-series GPUs. |
| `LARP_MFG_UNLOCKER_DLL` | `<path>` | unset | Explicit path to MFGUnlocker `winmm.dll`. |

### Mods, AMD Workarounds, Performance & Diagnostics
| Variable | Values | Default | Description |
|---|---|---|---|
| `LARP_NO_MODS` | `0`, `1` | `0` | Skips loading `.dll`/`.asi` files from `mods\` when `1`. |
| `LARP_TRAINER` | `0`, `1` | `0` | Maps Z-ROX shared controller-hold page at `0x5A52_4F58_0000`. |
| `LARP_AMD_GLASS_PREPASS` | `0`, `1` | `0` | Keeps breakable-glass shader `cad3ecfdcdcf2a7d` on AMD GPUs when `1` (skipped by default on AMD to prevent `amdxc64` crash). |
| `LARP_JOIN_EDGES` | `0`, `1` | `1` on AMD with native Windows, `0` elsewhere | Removes empty shader control-flow blocks to reduce register pressure. The shader cache accounts for this setting. |
| `LARP_LOOP_EXIT` | `0`, `1` | `1` on AMD with native Windows, `0` elsewhere | Lets eligible shader loops take their own exit at the iteration limit. The shader cache accounts for this setting. |
| `LARP_LEAVE_OUT` | `<hash1>,<hash2>` | unset | Comma-separated 16-hex-char shader hashes whose pipelines should be skipped. |
| `LARP_PRELOAD_THREADS` | `low`, `medium`, `high`, `max`, `<1..32>` | `high` (75% of logical processors, 2 to 24) | Background shader and pipeline compilation workers. `max` uses the logical processor count, clamped to 2 through 32. |
| `LARP_WEATHER_VERIFIED` | `0`, `1` | unset (uses F10 **Gameplay → Weather fix**, which defaults to Off) | Overrides weather recovery at startup for game build 1.0.2.1. |
| `LARP_PIPELINE_WAIT_MS` | `<ms>` (e.g. `8`) | `0` (off) | Opt-in per-frame wait budget (ms) for non-lasting graphics pipelines to eliminate shader-compilation hitches while driving. |
| `LARP_KEEP_DRAWN_PIPELINES` | `0`, `off`, `false`, `no` to disable | on | Retains graphics pipelines requested by earlier draws during warmup. History is collected in `cache\pipelines\drawn-pipelines.txt` in either mode. Retention stops for the run when available Windows commit drops below 4 GiB or cannot be measured. |
| `LARP_FRAMETIMES` | `<file>` | unset | Appends intervals between title presents in microseconds, one per line. Use a separate output file for each benchmark run. Buffered output flushes about once a second during active presents. |
| `LARP_LANGUAGE` | `auto`, `en`, `de`, `fr`, `pl`, `tr`, `zh-CN`, `zh-TW` | `auto` (OS UI) | UI/overlay/CLI language (also switchable live in the `F10` menu or via `--lang`). |
| `LARP_DSTORAGE_WORKERS` | `<1..64>` | logical processors, capped by installed RAM | Worker count for DirectStorage decompression. Systems with 25?32 GiB use at most 12 workers by default. |
| `LARP_DSTORAGE_STAGING_MB` | `<16..512>` | `32` | DirectStorage staging buffer size in MiB for fast NVMe drives. |
| `LARP_NO_ADVISOR` | `0`, `1` | `0` | Silences startup NVIDIA shader heap and XMP/EXPO RAM speed warnings. |
| `LARP_D3D12_DEBUG` | `0`, `1` | `0` | Enables the Windows D3D12 debug layer (requires Graphics Tools optional feature). |
| `LARP_HEAP_FIRST_LANE` | `0`, `1` | `1` on Windows AMD, `0` on NVIDIA / Wine | Shader translation: scalarizes non-constant, uniform pixel-shader descriptor heap indices via `WaveReadLaneFirst` before the view/sampler heap clamp. Fixes `0x887A0006` (`DXGI_ERROR_DEVICE_HUNG`) view-heap page faults on Windows AMD (`amdxc64.dll`, RDNA 2/3/4 — #151, #636) without touching compute shaders (no green water/lights). Part of the shader cache key. |
| `LARP_COHERENT_VIEWS` | `0`, `1` | `1` (on) | Shader translation: marks UAV heap handles globally coherent in compute shaders that write UAVs, run `s_barrier`, and read UAVs. Fixes AMD RDNA WGP cross-CU L0 cache staleness (e.g. deformed NPC / Jason mouths in `0aa7934094794dbf`, #1119). Part of the shader cache key. |
| `LARP_LEGACY_MUL` | `exact`, `data` | unset (uses F10 **Experimental → Legacy shader multiply**, which defaults to Exact) | Overrides the saved mode at startup. `data` assumes finite shader inputs and removes some zero checks from legacy multiplies. Overflow and signed zero can affect results. The shader cache keys on the active mode. |
| `LARP_KEPT_MIPS_MB` | `<MiB>` | one twenty-fourth of the card's target, bounded between 128 and 512 MiB | Overrides the ceiling for unused mip textures. `0` disables the cache. The card's budget can still cause earlier eviction. A smaller cache may reread textures when an area is revisited. |
| `LARP_DETILE_DEFER` | `0` to disable | on | Defers detiling loaded textures to a worker while snapshot memory fits its budget. Set to `0` to detile on the placing thread. |
| `LARP_COMMIT_GROWTH` | 0, 1 | 1 | Includes estimated page-file growth when choosing how soon to release idle title-memory windows. Set to 0 to use the current Windows commit limit. |
| `LARP_RECORD_PRIORITY` | `0`, `off` to disable | on | Raises title recording threads (console processors 8–12) and layer frame threads to `THREAD_PRIORITY_HIGHEST` (matching the title's task workers). Set to `off` or `0` to keep default thread priorities. |
| `LARP_SKIP_EMPTY_LISTS` | `0` to disable | on | Omits untouched host command lists with no ordering or counting commands (global/legacy barriers or occlusion queries) from `ExecuteCommandLists`. Automatically inactive when `LARP_CARD_TIMES`, Tracy cardzones, or `LARP_GPU_TIMING` is active. |
| `LARP_FSR_AUTO_EXPOSURE` | `0`, `off`, `false`, `no` to disable | title / FSR default | Experimental AMD FSR-only override: clears `FFX_UPSCALE_ENABLE_AUTO_EXPOSURE` when creating the FSR context. Unset preserves the title's flags. Ignored by DLSS and DittoSR. |
| `LARP_FSR_PRE_EXPOSURE` | positive finite float (e.g. `0.25`) | title default | Experimental AMD FSR-only override for `DispatchUpscale::pre_exposure`. Invalid, zero, negative, NaN and infinite values are ignored. Ignored by DLSS and DittoSR. |
| `LARP_FG_CAR_FIX` | `0`, `off`, `false`, `no` to disable | on | FSR 3.1 frame generation only (not FSR 4's ML generator): keeps the player's car from smearing across the road behind it, by swapping AMD's disocclusion pass for a patched build (`patches/fsr3-car-disocclusion.patch`). Needs the shipped `amd_fidelityfx_framegeneration_dx12.dll` 4.0.2.4555; `play.log` says which passes were swapped. |
| `LARP_FG_CAR_SHADOW` | `0`, `off`, `false`, `no` to disable | on | With `LARP_FG_CAR_FIX`. Stops the car's shadow edge from flickering at speed (`patches/fsr3-car-shadow.patch`). |
| `LARP_FG_EDGE_FIX` | `0`, `off`, `false`, `no` to disable | on | FSR 3.1 frame generation only: removes the smeared band along the screen's edges while the camera moves, by fading to the current frame near the edges (`patches/fsr3-edge-fade.patch`). Same DLL requirement as `LARP_FG_CAR_FIX`, independent of it. |

### Additional GPU and input controls

| Variable | Values | Default | Description |
|---|---|---|---|
| `LARP_MAP_MOUSE` | `wheel` | off | Enables wheel zoom through emulated triggers on the Xbox Series master map with the captured PC mouse mode. |
| `LARP_MAP_WHEEL_INVERT` | `1` | off | Reverses the map wheel direction. |
| `LARP_UPSCALER` | `off`, `dlss`, `fsr`, `xess` | auto | Chooses the external upscaler. Set `off` to keep the title path. |
| `LARP_XESS_PATH` | `<path>` | `<exe>\xess`, `<exe>` | Folder containing Intel XeSS SDK DLLs (`libxess.dll`, plus `libxess_fg.dll` and `libxell.dll` for XeSS Frame Generation). Defaults to `bin\xess\` beside `larp.exe`, then `bin\`. |
| `LARP_XESS_FG` | `2`, `3`, `4` (or `off`/`0`) | unset (uses F10 `frame_generator = xess`) | Overrides Intel XeSS Frame Generation multiplier (`2x..4x`, capped by the GPU) at swap-chain creation. Also selectable in F10 via `frame_generator = xess` and `frame_generation = 2x..4x`. |
| `LARP_XESS_JITTER` | `negate` | unset | Flips jitter sign passed to XeSS Super Resolution if the image shimmers. |
| `LARP_UPSCALER_SCALE` | choice name or `0.33..1.0` | title default | Sets the render scale. `native` uses full resolution. |
| `LARP_ANTILAG2` | `off`, `on`, `0`, `1` | off | Enables Radeon Anti-Lag 2 on a supported AMD driver. Also available in F10. |
| `LARP_D3D12_GBV` | boolean | off | Enables GPU-based validation when the D3D12 debug layer is on. |
| `LARP_D3D12_DRED` | boolean | off | Enables device-removed breadcrumbs and page-fault data. |
| `LARP_NAME_OBJECTS` | boolean | off | Assigns D3D12 debug names to host objects. DRED also enables naming. |
| `LARP_RT_WHOLE` | boolean | off | Uses fully backed ray-tracing structure and position buffers for captures. |
| `LARP_CAPTURE_WORLD` | boolean | off | Adds world-entry frame captures in a diagnostics build. |
| `LARP_DUMP_TARGETS` | boolean | off | Dumps render targets for selected capture frames in a diagnostics build. |
| `LARP_PIX` | boolean | off | Loads the installed Microsoft PIX GPU capture library. |
| `LARP_DLSS_JITTER` | `negate` | unset | Negates the jitter passed to DLSS. |
| `LARP_ONE_QUEUE` | boolean | off | Runs title compute submissions on the graphics queue. |
| `LARP_SHADER_REPLACE` | folder, `0`, `off`, `false`, `no` | shipped folder | Overrides the shader replacement directory or disables replacements. |
| `LARP_CORES` | `fast`, `ccd`, `title`, `free` | `fast` | `ccd` can select one fitting L3 domain on a symmetric multi-CCD CPU. The 7800X3D has one V-Cache CCD. |
| `LARP_OPT_COPY_BATCH` | `0` or `off` to disable | on | Batches and coalesces GPU uploads. |
| `LARP_COPY_ENHANCED_BARRIER` | `0`/`off`, `1`/`on` (restart required) | `off` on AMD, `on` elsewhere | Temporary override for single-list `COPY`-queue `D3D12_BARRIER_TYPE_GLOBAL` batching; disabled on AMD (`0x1002`) by default to avoid SDMA hangs. |
| `LARP_SCOPED_COPY_BARRIER` | `0`/`off`/`false`/`no` to disable | on | Narrows buffer-only copy waits (`copy_owned`, `owned_footprint_source`, `passrec`) to buffer/shader/copy/RT stages without draining `RENDER_TARGET`/`DEPTH_STENCIL`. |
| `LARP_OPT_RELEASE_HELD` | `0` or `off` to disable | on | Makes speculative `queue::release_held` non-blocking, coalesces adjacent ready `Held::Run` batches, and moves completed upload/shadow `Release()` drops to `larp-reaper` (up to 64 MiB). |
| `LARP_VANISH_LOG` | `1` to enable | off | Logs every report line when texture slots become null after release, views resolve to no texture, or detiled textures have missing pages. |
| `LARP_DESCRIPTOR_STRIPES` | `0`, `1`, `2` | `0` | Uses 64 low-bit locks by default. Modes 1 and 2 hash indices into up to 1,024 or 16,384 locks per heap. |
| `LARP_KEEP_WORLD_LOAD` | `1` | off | Keeps up to 256 graphics pipelines made during the initial world load while commit headroom permits. |
| `LARP_QUAD_VARIANT_WAIT` | `1` | off | Allows waiting for non-lasting quad-mask variants. |
| `LARP_TITLE_MEMORY` | `process`, `title` | `process` | Reports tracked title allocations to the title in `title` mode. |
| `LARP_PIPELINE_COMMIT_BRAKE` | `0` to disable | on | Pauses background compile dequeue below 6 GiB of estimated commit headroom. It resumes at 10 GiB or after 60 seconds. Draw-requested work can proceed. |
| `LARP_USED_PIPELINES_KEEP_RUNS` | integer, `0` keeps all | `10` | Ages out graphics warmup history by run in `drawn-pipelines.txt`. |
| `LARP_WAIT_SPIN_US` | `0..200` | `0` | Polls non-alertable single-object waits for the specified microseconds before blocking. |
| `LARP_OVERBUDGET_RECLAIM` | `0`, `off`, `false`, `no` to disable | on | Drains idle kept mips, empty buffer-pool heaps, scratch chunks, and snapshot buffers when DXGI card memory usage exceeds its budget, and requests DLSS-G feature recreation after 3 consecutive >=100 ms over-budget seconds. |
| `LARP_TLS_WATCH` | `1` to enable | off | Enables hardware debug-register TLS write-watch diagnostics across title threads. |
| `LARP_WARM_MANIFEST` | `0`, `off`, `false`, `no` to disable; `verify` | on | Keeps `warm-manifest-v1.bin` beside the compiled pipelines (`pipelines\blobs-*\`): for each pipeline compiled in an earlier run of the same build, the name of its file there, so the next start skips a pipeline whose file is already on disk without translating its shaders first. Only used with compiled pipelines kept on disk (`LARP_PIPELINE_BLOBS=1` and a scoped folder). Another build, driver, D3D12 runtime, replacement shader set, translation setting, or `LARP_`/`VKD3D_` setting except runtime-only ones starts a new manifest automatically. `verify` translates each such pipeline anyway and warns of any entry naming a different blob. |
| `LARP_PIPELINE_BLOBS_MEMORY_MB` | `<MiB>`, `0` to disable | `1024` | Cap on compiled pipelines kept in memory for the current run when no disk folder is available; oldest entries are evicted first and recompiled if needed. `0` keeps none. |
| `LARP_KEEP_GAME_TAA` | `1`, `true`, `on`, `yes` | off | Keeps the title's own TAA pass active even when DLSS or FSR is enabled (instead of bypassing `taa` to `0`). |
| `LARP_MIP_BIAS` | `auto`, `auto-soft`, or float (`-16..16`) | off | Adds a texture sampler LOD bias offset (`auto`: `log2(render/display) - 1` when an upscaler is active; `auto-soft`: `log2(render/display)`). |
| `LARP_FIRST_PERSON_FOV` | `title`/`off`/`0`, or `70..=120` | `title` | Overrides horizontal first-person FOV in 16:9-equivalent degrees on build 1.0.2.1. Also available in F10. |
| `LARP_FIRST_PERSON_VEHICLE_FOV` | `default`/`follow`, `title`/`off`/`0`, or `70..=120` | follows 1P FOV | Overrides horizontal first-person FOV inside vehicles on build 1.0.2.1. Also available in F10. |
