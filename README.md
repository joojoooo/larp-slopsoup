# larp-slopsoup

**larp-slopsoup** is a fork of CNF's `larp`, a Windows x64 compatibility layer for an Xbox Series game.
This repository targets **AMD RDNA 3 only**. It has been tested on a **Radeon RX 7800 XT** with a
Ryzen 7 7800X3D and 32 GB of RAM.

I look across public forks for changes made since the original CNF release and bring the fixes
that improve RDNA 3 into one place. That includes shared fixes for game progression, saves, audio,
and input. When several forks fix the same problem, I compare the implementations and keep the one
that fits this branch best. Incoming changes are reviewed at source, and the runtime is built from source.

The **soup** is the mix of patches from different forks. The **slop** is the AI doing the merging.

This is an independent community project. You supply your own copy of the game and its unpacked files.

## Source projects

Check these repositories for Windows RDNA 3 improvements and shared compatibility fixes. Start with
CNF's `main` and newest `release/amd-*` branch. When a fork carries someone else's patch, follow
the original change and check whether an equivalent fix is already here.

| Project | What to check |
|---|---|
| [CNF / LarpCity](https://github.com/larpcity/larp) | Upstream runtime and AMD release fixes, including GPU synchronization, game progression, and save recovery. |
| [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd) | Radeon driver workarounds, FSR pacing, and VRAM allocation. Check `main` and inspect `strides-keep` when it carries additional shared fixes. |
| [SousaTrashBin/larp](https://github.com/SousaTrashBin/larp/tree/v1.2.4-amd-full) | AMD full branch for shader, pipeline, and GPU recording fixes, plus shared frame generation and presentation changes. |
| [Darner](https://git.gtahub.st/trustno1/Darner) | Direct mouse aiming and controller support, plus AMD GPU fixes and experiments around ReBAR, memory pressure, and ray-traced shadows. |
| [Jaxe](https://git.gtahub.st/MrEikka/jaxe) | AMD frame pacing, command recording and submission, and CPU/GPU timing diagnostics. Compare individual source changes across release snapshots. |
| [Darp](https://git.gtahub.st/Dankster/Darp) | FSR frame-generation pacing on dedicated present and compute queues, starting with [`6bf34ec`](https://git.gtahub.st/Dankster/Darp/commit/6bf34ec075615cad7df108437698376e808aba33) and [`eff9a83`](https://git.gtahub.st/Dankster/Darp/commit/eff9a8322fc17922164848eb58d970620886e968). Darp's pacing measurements use an RX 9070 XT. |
| [ReVictory-RDNA3](https://github.com/VGLALALA/ReVictory-RDNA3) | RX 7900 XTX benchmarks, frame timing, and shared pipeline and presentation changes. |

See the [changelog](CHANGELOG.md) for what landed and the
[December 8 review record](https://github.com/joojoooo/larp-slopsoup/blob/acaf15113e1b889132bdb858dec4cd534492fd8c/README.md#source-review-checkpoints)
for earlier fork checkpoints. The commit history records the source of each import.

### Source review checkpoints

These December 8 checkpoints cover ports through `23cedfc5`. For the next check, compare
`<saved-tip>..<new-tip>` after verifying ancestry. For a rewritten branch or a new source,
compare from the merge base and check for equivalent patches already here. For Darp, start
with its CNF AMD base `15c6efcd5f4e744d5ab141621c1b271f61fc87eb`. The December 10 shortlist
comparison leaves the import checkpoints at December 8.

The December 10 update checked these branch tips and imported the changes recorded in the
[changelog](CHANGELOG.md). The earlier checkpoints remain the starting points for work that was
shortlisted but needs further review or a hardware test.

| Source | December 10 tip | Result |
|---|---|---|
| CNF | `main` `bf9ae05f`; AMD 1.3.1 `d61fde28` | Imported shared descriptor, buffer lock, and pipeline stream fixes from main. |
| larp-amd | `main` `6b5c936a`; `strides-keep` `b5eeab8b` | Both tips match the previous check. |
| Sousa | `v1.2.4-amd-full` `b99615de`; `main` `dd0b6e02`; experimental RC2 `85764dda` | Ported the warm-manifest fix for the FSR frame generation version switch. RC2 also carries Jaxe's mesh-recording change. |
| Darner | `main` `35006bc3` | The new compaction, upload, and ReBAR work uses Darner's allocator and test profile. The existing Larp branch already clamps the indirect records. |
| Jaxe | `main` `66e37da7` | Ported the detailed overlay and two drawing optimizations. Jaxe publishes mixed release snapshots with separate Git history. |
| Darp | `main` `5a9d7d00` | Larp already deduplicates global barriers. Darp's dedicated frame generation queues still need validation on RDNA 3. |
| ReVictory-RDNA3 | `main` `d05a2a25` | The v3.8.1 benchmark measures the combined release on an RX 7900 XTX. The new ultrawide and UI patches need a separate comparison. |

| Source | Branch and last checked commit | Review notes |
|---|---|---|
| [CNF](https://github.com/larpcity/larp) | `main` · `06c7b8573e2062678a3f8ee3e463ee9abffc2d48` | Imported translator, texture and buffer-tracking optimizations, sparse queue ordering, and packed BVH index sizing. Merge base `84f8870567ffd35786fa5c2be8229faf91a6f771`. |
| CNF | `release/amd-v1.2.4` · `1c9c236d3119fd7aef3443554e457739243f0692` | The AMD release also orders pending copies before sparse tile unmaps. |
| [larp-amd](https://github.com/iceboerg00/larp-amd) | `main` · `6b5c936a56d376f6b3d24225be9cd855eae73b5a` | Imported atomic VRAM placement reservations. The tested FSR flicker fix requires AMD's proxy swap-chain path. Merge base `ab947cc2e4e79c524f4029e5bb2b69a6f65a706b`. |
| larp-amd | `strides-keep` · `b5eeab8b3198706b25be1edc5fe3827eca0c4586` | Same tip as December 7. |
| [SousaTrashBin/larp](https://github.com/SousaTrashBin/larp/tree/v1.2.4-amd-full) | `v1.2.4-amd-full` · `4ee9016d7abf4a0b0de7db3a2f5901231c84d3cc` (checked `main` · `e6b7aa707b7c6179905e78b67e95f19f9b6a1e7a`) | Ported RDNA 3/shared fixes (`897f249b`..`23cedfc5`): LTO/AVX2/`mimalloc`, shader/GPU/pipeline/HLE hot-path ports, `FenceRef`/`TDR`/`SaveGate`/barriers, DPI/display/window fixes, FSR 3.1 car/shadow/edge passes, TAA bypass, `LARP_MIP_BIAS`, `--hdr`/F10 HDR, 1P/vehicle FOV, Pro Audio MMCSS, Bink skip, and Intel XeSS SR + XeFG (from `45313e1` + `cae6156`, wired into F10 UI). Skipped `<10 GiB` pager loans, RDNA 4-only `6ec20d4`, experimental ultrawide HUD, and cheats/bloat. Merge base with CNF's AMD release `15c6efcd5f4e744d5ab141621c1b271f61fc87eb`. |
| [Darner](https://git.gtahub.st/trustno1/Darner) | `main` · `8f2b058b065dc3f316a25f3009c7ce74deddb98a` | Bench kit and docs updates. Landed commit `4da8932` supplied the original depth-of-field edits. |
| [Jaxe](https://git.gtahub.st/MrEikka/jaxe) | `main` · `d4d0bfa1962d1a051c4b9dbe4024c3f14c312bad` | Release snapshot with Anti-Lag and frame-generation changes alongside co-op and launcher changes. |
| [ReVictory-RDNA3](https://github.com/VGLALALA/ReVictory-RDNA3) | `main` · `24435d734449de2e3ea1e2f2a052e6f5ac00b729` | Bundles CNF's AMD 1.2.4 source and adds launcher frame-cap migration. |

### December 10 release-note audit

The review compared the latest three AMD or RDNA 3 release notes for each source project where
available. Jaxe and Darp each had one published release note, so the review also checked their
preceding Git history. The four PRs imported in this pass are recorded in the [changelog](CHANGELOG.md).

| Source | Releases checked | Findings |
|---|---|---|
| CNF / LarpCity | [AMD rc.3](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.3), [rc.2](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.2), [rc.1](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.1) | This fork still has the smaller alias pool associated with a 4K native Ultra startup crash (#4585). The opt-in story weather fix is also absent. The residency change was measured on cards under 10 GB. |
| larp-amd | [4.6.1](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6.1), [4.6](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6), [4.5.1](https://github.com/iceboerg00/larp-amd/releases/tag/v2026.12.06-amd-4.5.1) | This fork already keeps XeSS FG depth and motion vectors alive through command-list execution. The exact HUD-less copy-source transition in #639 still needs a port for this fork's presentation path. Legacy save migration already preserves unreadable data. The reported post-respawn VRAM fix warrants a separate comparison. |
| Sousa | [Experimental rc.2](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.2), [experimental](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental), [AMD full 4](https://github.com/SousaTrashBin/larp/releases/tag/v1.2.4-amd-full-4) | AMD full 4 carries both makeup fixes now imported here. This fork still lacks the HUD-less capture lease that prevents a later frame from reusing a texture while frame generation reads it (#4335). RC2 also carries CNF's alias-pool fix. |
| Darner | [December 8](https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.08.01), [December 4](https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.04.01), [December 3](https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.03.02) | The save protections for mismatched container names and version overflow already have equivalents here. The renderer and memory experiments use Darner's allocator and test profile. |
| Jaxe | [December 9.3](https://git.gtahub.st/MrEikka/jaxe/releases/tag/v2026.12.09.3), snapshots `82b56238` and `4da2e646` | F9 detail, overlay rasterization and mesh recording landed in the preceding update. The latest snapshot fixes launcher-selected 40, 45 and 50 FPS caps at the frame clock. This fork still takes the title's requested interval directly. |
| Darp | [1.2.4-darp.4](https://git.gtahub.st/Dankster/Darp/releases/tag/v1.2.4-darp.4) and preceding commits | Imported the eight-lane AVX2 BCPack rANS decoder for texture streaming. Darp's overlapped archive reads are an alternative to this fork's synchronous handle pool. |
| ReVictory-RDNA3 | [3.8.1](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.8.1), [3.8](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.8), [3.7](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.7) | Imported the legacy shader multiply optimization as an opt-in experiment, including the follow-up for computed infinity and NaN. The v3.8 notes report about 3.5% higher FPS in a stationary RX 7900 XTX test. |

### Recent imports

- **F10 → Graphics → Vignette → Off** removes the post-processing vignette and screen gradient
  immediately on game build 1.0.2.1. The setting defaults to On and is saved in `settings.ini`.
  Keep the existing shader and pipeline caches.
  [PsyX84's vignette toggle](https://github.com/larpcity/larp/pull/3953)
  [CNF AMD restoration fix](https://github.com/larpcity/larp/commit/0154d7f897cb2bfea2c457a773b08a27d1ad83e5)
- **F10 → Experimental → Legacy shader multiply.** Choose **Data** and restart Larp to
  try the approximation. **Exact** is the default and uses the console's multiply semantics.
  Remove any `LARP_LEGACY_MUL` assignment from `bin/launch.ps1` to let the menu control the
  setting. Data mode assumes finite shader inputs. Overflow and signed zero can affect results.
  Each mode has its own shader cache keys. Warm up each
  setting before comparing frame times. [ReVictory v3.8](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.8)
- LarpCity's scoped shader cache keys keep translations for programs unaffected by changes
  to optional translator modules. The first launch after the key migration translates shaders
  again once and can reuse matching compiled pipelines. Keep the existing cache.
  [LarpCity v1.3.0](https://github.com/larpcity/larp/releases/tag/v1.3.0)
- **F10 → Graphics → Frame generator → MVFG** enables Larp's motion-vector frame generator.
  Keep FSR as the upscaler and set **Frame generation → 2x** to compare it with FSR frame
  generation. MVFG supports up to 4x and the menu saves the generator choice.
- **Intel XeSS Super Resolution & Frame Generation** (ported from Sousa/Thanos v5.5.1): place Intel's
  signed `libxess.dll` (and `libxess_fg.dll` + `libxell.dll` for XeSS FG) in `bin\xess\` or `bin\`,
  or point `LARP_XESS_PATH` to them. Select **F10 → Graphics → Upscaler → xess** and **Frame
  generator → xess** with **Frame generation → 2x/3x/4x** (or set `LARP_XESS_FG=2..4`).
- Selected fixes & optimizations ported from `SousaTrashBin/larp` (`4ee9016`): fat LTO + AVX2/x86-64-v3
  codegen, mimalloc allocator, RT/shader/descriptor/queue hot-path optimizations, FenceRef, TDR
  checks, copy barriers, FSR 3.1 FG car/shadow/edge passes, TAA bypass, `LARP_MIP_BIAS`, `--hdr`/F10
  HDR, 1P/vehicle FOV sliders, Pro Audio MMCSS class, and optional Bink intro/movie skip.
- Sousa's texture worker precreates host mip textures before submission with a bounded queue and
  retries on the submit thread if allocation fails. In the donor's trace, p99 mip recording fell
  from 4.26 ms to 3.27 ms. Loaded textures can also detile off the placing thread within a RAM and
  commit budget, and indexed view-heap passes batch GPU-owned shadow copy references.
- **F10 → Gameplay → Depth of field** defaults to Off. Restart after changing it. The translator
  keeps separate cached output for the affected shaders in each mode.
- CNF reduced cold shader translation work by reusing lowering analysis and speeding up its
  control-flow tables. CNF also removed allocations from GPU buffer tracking.
- CNF's texture conversion groups copies by macro-tile. On the 7800X3D, the median CPU time
  to detile a 4K BC7 mip chain fell from 1.26 ms to 0.54 ms in the isolated benchmark.
  [CNF `bc0ba8d`](https://github.com/gamingwithhomie/larp/commit/bc0ba8de6e0ee5f3995b715de5ebd3d7afca0a3b)
- Sparse unmaps wait for copy work, packed ray-tracing index copies cover all records, and
  concurrent placements respect the local VRAM budget.

- Shader translation widens eligible descriptor joins on RDNA 3, handles integer image loads
  and heap-picked integer atomics, and reduces allocations in GVN. CNF #2191 adds natural-loop
  invariant code motion. The water tile compute replacement ships with the matching build.
- AMD Anti-Lag 2 is available in F10 and defaults to off. The upscaler scale has a native option.
  The Ryzen 7 7800X3D keeps its single V-Cache CCD selection under the default placement policy.
- GPU copies can overlap recording and submission work. Descriptor slot retirement and memory
  bookkeeping have shorter hot paths. Pipeline warmup uses a shared graphics-state cache and
  an opt-out Windows commit brake. Drawn-pipeline history ages over ten runs by default.
- DirectStorage applies a RAM-based worker default and bounds staging bypass. The HLE changes
  also cover XAsync cancellation, save migration, audio scratch reuse, and stuck input after F10.

- Pipeline creation caches serialized D3D12 root signatures per `Host` and borrows translated DXIL
  slices without copying. Heap-view passes defer byte summation into the debug log check.
  Recording and frame threads default to highest priority (`LARP_RECORD_PRIORITY=off` disables),
  and empty host command lists are skipped (`LARP_SKIP_EMPTY_LISTS=0` disables) while retaining
  barrier-only and query lists.
  [CNF #1686](https://github.com/gamingwithhomie/larp/pull/1686) · [CNF #1481](https://github.com/gamingwithhomie/larp/pull/1481) · [larp-amd #248](https://github.com/iceboerg00/larp-amd/pull/248) · [ReVictory-RDNA3 `f4643bd`](https://github.com/VGLALALA/ReVictory-RDNA3/commit/f4643bdcb1ff6e88389c09ef003e5531eca26187) · [Barrier fix #102](https://github.com/VGLALALA/ReVictory-RDNA3/pull/102) · [Present/execute fix #114](https://github.com/VGLALALA/ReVictory-RDNA3/pull/114)

- The descriptor-slot queue skips previously stamped entries. Write-watch lookups use sorted
  ranges and view guards skip clean blocks without copying them.
  [CNF #1576](https://github.com/gamingwithhomie/larp/pull/1576) · [CNF #1587](https://github.com/gamingwithhomie/larp/pull/1587)
- Draws skip redundant D3D12 state calls. DirectStorage workers can read the same archive
  through separate handles, and frame generation paces frames from GPU completion.
  [CNF #1557](https://github.com/gamingwithhomie/larp/pull/1557) · [larp-amd #134](https://github.com/iceboerg00/larp-amd/pull/134) · [larp-amd #218](https://github.com/iceboerg00/larp-amd/pull/218)
- The presenter rebuilds its swap chain if the game destroys the old window. Custom-resolution
  HDR10 uses the scene as the base under the SDR interface, and the HDR switch accepts whitespace.
  [CNF window recovery](https://github.com/gamingwithhomie/larp/pull/1329) · [CNF HDR planes](https://github.com/gamingwithhomie/larp/pull/1146) · [CNF HDR switch](https://github.com/gamingwithhomie/larp/pull/982)
- Five shadow-ray replacements verify that a light record's heap slot holds a ray-tracing
  structure before tracing it. The original world-entry crash report was on an RX 6950 XT.
  [CNF RT descriptor guard](https://github.com/gamingwithhomie/larp/pull/1042)
- Shader compilation uses stack buffers and precomputed constants for DXBC container hashes,
  direct GFX10 opcode lookups, and allocation-free VALU width parsing.
  [CNF hash](https://github.com/gamingwithhomie/larp/commit/5ed69ae7a2fc56dc0be6ce75ac92b168e6a011d7) · [CNF lookup](https://github.com/gamingwithhomie/larp/commit/17f7c2f20b2065472a99356862308d8fe02cc0bc)
- GPU copies of the same destination range keep the last write directly. RT triangle copies
  reuse geometry transforms across vertices. The optional pipeline wait budget leaves quad-mask
  variants to compile in the background while the draw uses its base pipeline.
  [CNF copies](https://github.com/gamingwithhomie/larp/pull/1070) · [CNF ray tracing](https://github.com/gamingwithhomie/larp/pull/1278) · [CNF pipeline waits](https://github.com/gamingwithhomie/larp/pull/1277)
- Shadow snapshots use runtime-detected AVX2 to find changed bytes on the 7800X3D. The pool
  retains up to 64 MiB of idle buffers and frees evictions outside the pool lock.
  [larp-amd AVX2](https://github.com/iceboerg00/larp-amd/commit/4215f136773fa2b8ffa2c4be7eafe1d61b7a9efa) · [CNF pool cap](https://github.com/gamingwithhomie/larp/pull/1434)
- CNF's placed-view and draw-table memory fixes. Placed views preserve Texture1DArray minimum
  LOD and rebuild when the title recreates a descriptor at the same address. Mip and upload
  reclamation return unused memory sooner. ReVictory-RDNA3's commit estimate also accounts
  for page-file growth when timing idle memory release. [Changelog](CHANGELOG.md#changed)
- CNF's integer buffer and cascade shader fixes, the Windows AMD pixel descriptor workaround,
  coherent compute UAVs, and triangle-only ray queries. [Changelog](CHANGELOG.md#fixed)
- Opt-in FSR exposure overrides, F10 right-stick keyboard bindings, and Alt-held positional
  mouse input in Darner mode for minigames. [Changelog](CHANGELOG.md#added)
- CNF's warm-start retention for previously drawn graphics pipelines and one-at-a-time decoding
  of cached recipes, plus ReVictory-RDNA3's opt-in frame timing. The first run records pipeline
  requests for later warm starts. `LARP_KEEP_DRAWN_PIPELINES=0` disables retention for A/B runs
  and `LARP_FRAMETIMES` writes present intervals. In an offline pass over 88,782 recipes, the
  estimated live memory for decoded recipes fell from about 100 MiB to 1.5 KiB. RX 7800 XT
  gameplay measurements are pending.
  [CNF retention](https://github.com/gamingwithhomie/larp/commit/0ef11a7f9bc6d7fec6b21563cac09da3394b3fbc) · [CNF catalog reader](https://github.com/gamingwithhomie/larp/commit/2d63411f6b1504bf4cd2db4d8509b970d989e701) · [ReVictory-RDNA3 timing](https://github.com/VGLALALA/ReVictory-RDNA3/commit/2034ae274d89d66e2e3209eaa9001c57a0b46254) · [RX 7900 XTX benchmarks](https://github.com/VGLALALA/ReVictory-RDNA3/blob/d66c8521f8b26535e9fc4bd1b4ae40fd7e39aab6/docs/bench-2026-12-06.md)
- GPU work from vanya890, Logan1h, and eyyun. Full mip detiling borrows the layout, stencil copies
  reuse their footprints, depth-plane draws bind shared state once per pass, and release builds
  skip half-view counters. The existing idle-query check now lives in `query::drawn`.
  [Detiling](https://github.com/gamingwithhomie/larp/commit/8c3374745e1507872bf98b97a6d6781cca19cd34) · [Stencil copies](https://github.com/gamingwithhomie/larp/commit/77e481062df39e6dad96486b7aab0b537df20dae) · [Depth-plane state](https://github.com/gamingwithhomie/larp/commit/dd93db68adacb3874593a083c1113c92b3e90eb8) · [Queries and counters](https://github.com/gamingwithhomie/larp/commit/de3ab30037a39bc060c0d3f6a41ae456eb1b4cb6)
- Shared APU heap and pipeline-stream bounds checks from vanya890, and the `controls.ini` decoder
  from Kal0s-design. The four CNF commits share merge base `84f8870567ffd35786fa5c2be8229faf91a6f771`
  with this fork. [APU](https://github.com/gamingwithhomie/larp/commit/0d9d55ffa14fa62aab1a6ad4c2c3e22123ca3591) · [Stream bounds](https://github.com/gamingwithhomie/larp/commit/37f7cb9b0478e7b56d9765da9172f38d604bb0a9) · [Final padding](https://github.com/gamingwithhomie/larp/commit/bd86052916ca3dd28d3f9643d7f947ccd0c8e756) · [Controls encoding](https://github.com/gamingwithhomie/larp/commit/db2e75e97f88b36a0856bb29100409d6dc35a3d7)
- AMD shader register-pressure changes from ambrosia-works and cool_fox, and copy scheduling from talfour. [CNF `ca64b8f`](https://github.com/gamingwithhomie/larp/commit/ca64b8f7f1446c4d3de0b24ae75bd09b7ccafc4d) · [CNF `7d96eac`](https://github.com/gamingwithhomie/larp/commit/7d96eac33d2390e20879d9e961f6e989e25ab0ab)
- Half-float interpolation from Calvix2k's VIctory fix, also carried by DelusionFix and GIMZZY. [VIctory PR #1696](https://github.com/Marvisak/VIctory/pull/1696) · [DelusionFix](https://github.com/DelusionalWizard/DelusionFix)
- Guest page-boundary shader access and Windows pipeline-cache isolation from the original CNF commits. [CNF `9150c78`](https://github.com/gamingwithhomie/larp/commit/9150c78a553b7499f9f2f13399a0dca5af51291a) · [CNF `8a9372e`](https://github.com/gamingwithhomie/larp/commit/8a9372ee47e447ea6bbb97cd66078b7755b0049d)
- Retail range-allocator fix from deebsy's CNF port of vMohammad24's VIctory-xmem change. [CNF PR #709](https://github.com/gamingwithhomie/larp/pull/709) · [VIctory-xmem PR #466](https://gf.openbay.app/lobomfz/VIctory-xmem/pulls/466)

---

## Documentation Hub

| Guide | What It Covers |
|---|---|
| **[Setup, Quick Start & Save Migration](docs/setup-and-quickstart.md)** | Runtime folder layout and save transfers |
| **[Troubleshooting, Exit Codes & Crash Offsets](docs/troubleshooting-and-crashes.md)** | Common errors and crash diagnostics |
| **[Controls, Mouse & Keyboard, DualSense & Mods](docs/controls-and-input.md)** | Hotkeys, F10 navigation, Darner controls, and controller setup |
| **[Community FAQ](docs/faq.md)** | Compatibility, performance, and source history |
| **[CLI & Environment Variables Reference](docs/environment-variables.md)** | `larp.exe` commands and `LARP_*` settings |

---

## Quick Start

1. Use a Larp runtime folder outside the source checkout. For a fresh install, follow the
   [runtime assembly guide](AGENTS.md#assemble-the-larp-runtime).
2. Install `bin\larp.exe` and the entire `bin\shader-replace\` directory together using outputs
   from the same larp-slopsoup build. Keep `data\7952987A\saves` and `data\7952987A\storage` together when upgrading.
3. Run `configure.cmd` and select the unpacked game folder containing `game_scarlett_master.exe`
   and the `.rpf` files.
4. Launch `series-x.cmd` or `series-s.cmd`. Initial pipeline compilation can hold game input at the menu.
   Press `F10` for settings or `F9` for the performance overlay.

---

## Fast Self-Diagnosis (Most Common Issues)

*(Full details and register/offset tables in **[docs/troubleshooting-and-crashes.md](docs/troubleshooting-and-crashes.md)**.)*

| Symptom / Error | Cause & Fix |
|---|---|
| **`exit -2005270523`** (`0x887A0005` after loading screen) | **GPU device removed.** For a diagnostic run, set `gpu_debug = on` in `options.ini` and check `logs\play.log` for the device-removal report. |
| **`exit -1073740791`** (`WaterTarget: no host copy`) | **Wrong GPU or out of VRAM.** Force `Larp\bin\larp.exe` to **High Performance** in Windows Graphics Settings (fixes laptops/iGPUs), launch `series-s.cmd`, and set `stream_budget = 2000` in `options.ini`. |
| **`exit -2147483645`** (`+0x3e42541` in `crashes.log` after title screen) | **Missing texture DB file.** Verify `<game_dir>\data\ttdb\graphics\ttdb_graphics.ttpf` (`34,411,776` bytes) exists — some repacks omit the `graphics\` subfolder. |
| **`exit -2147483645`** (`+0x247af2d` at `System Init`, Frame 0) | **Custom output resolution assert.** Try the console preset's default output resolution in `settings.ini` and record the failing resolution if you report the crash. |
| **`Error: no replacement shaders: none of these folders exists`** | Put `larp.exe` and its matching `shader-replace\` in `Larp\bin\` and start the game through `series-s.cmd` or `series-x.cmd`. |
| **Keyboard / Mouse / Controller doesn't respond at startup** | Wait for the pipeline compilation bar at the top of the screen to finish! For DualSense/controllers, also **close Steam and DS4Windows** so they don't hijack the controller. |
| **Where is `controls.ini`? / How to transfer Darner saves?** | `controls.ini` is optional — copy [`docs/controls.example.ini`](docs/controls.example.ini) to `Larp\controls.ini` to customize keys. For saves, copy **both** `saves\` and `storage\` into `Larp\data\7952987A\` ([guide](docs/setup-and-quickstart.md#4-migrating-game-saves-darner--victory--foxhound--larp)). |
| **Missing voice audio on phone calls** | The branch includes CNF's `DECODE_CONVERT_OPUS` and `CONVERT_PCM` fixes and XMA2 overlap handling. Include the first audio error from `logs\play.log` in a bug report. |

---

## Reporting Bugs (`larp zip-logs`)

If you hit an issue not covered above, generate a sanitized log archive (your **Windows username is automatically stripped**):

```powershell
& "C:\path\to\Larp\bin\larp.exe" zip-logs
```

Attach the generated `Larp\logs\larp-logs-*.zip` to a GitHub issue in this repository.
Include the larp-slopsoup commit, game build, Series S/X mode, GPU, and driver version.

---

## RDNA 3 highlights

The maintainer's Jason house test recorded **+8 FPS** on the reference RX 7800 XT system from
[`a2674ee`](https://github.com/joojoooo/larp-slopsoup/commit/a2674eefdcf2403122d6174eb616d188a544fa44)
to [`b43ac65`](https://github.com/joojoooo/larp-slopsoup/commit/b43ac654ab32cb26ef37f595fb4fd463837837ec).

- AMD shader register-pressure and BVH builder fixes, faster GPU copy scheduling, and D3D12 buffer synchronization.
- Less CPU work for mip detiling, stencil copies, and depth-plane passes, plus root-signature
  caching, zero-copy DXIL borrowing, and skipping empty host command lists (`LARP_SKIP_EMPTY_LISTS=0`
  disables).
- Recording and layer frame threads run at highest priority by default (`LARP_RECORD_PRIORITY=off`
  disables) to keep the render recording chain from stalling behind task workers.
- Idle descriptor-table allocations are reclaimed. Native Windows pipeline caches are scoped to the adapter, driver, and PIX mode.
- Warm starts retain graphics pipelines requested by earlier draws while Windows commit headroom
  permits. Startup decodes cached pipeline recipes one at a time.
- The boat mission hang fix, save recovery when a newer save is incomplete, and changes to texture decoding and streaming.
- FSR frame generation with HUD exclusion, first-person view on game build 1.0.2.1, and live Darner mouse and keyboard settings in F10.

---

## Building from Source

Use the x64 MSVC Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml), Visual Studio
C++ Build Tools, the Windows SDK, and an official [Microsoft DXC](https://github.com/microsoft/DirectXShaderCompiler/releases)
that supports HLSL 2021 and Shader Model 6.6. Review new dependency build scripts and procedural
macros before building. Follow the [build and verification guide](AGENTS.md#build-from-scratch-on-windows).

Double-click `build-larp.cmd` and press Enter to use `R:\`, or enter another folder. Each run puts
`larp.exe`, `shader-replace\`, build information, and SHA-256 hashes together under
`<destination>\larp-build\<run>\output\`. Cargo's dependency cache and each run's intermediate
files stay under `<destination>\larp-build\`. The launcher downloads and verifies Microsoft's
x64 DXC unless `DXC` names a verified local `dxc.exe`. From a terminal, pass `-Destination` and
optionally `-Dxc` to the launcher to skip the prompt or choose the compiler.

For a manual build, run the following commands.

```powershell
$env:DXC = 'C:\path\to\dxc.exe'
cargo fetch --locked
cargo build --release --locked --offline -p larp
```

Stage `target\release\larp.exe` and `target\shader-replace\` together in the runtime's `bin\` folder.

---

## Credits & License

- **[VIctory](https://git.gtahub.st/github/Marvisak--VIctory)** by Marvisak and contributors (`GPL-3.0-or-later`).
- **[Darner](https://github.com/tyr0nsur/Darner)** and contributors (`GPL-3.0-or-later`) for DualSense HID, button prompts, `nv-profile`, HDR10, exposure, AMD `amdxc64` fixes, and Z-ROX controller hold.
- **[SousaTrashBin/larp](https://github.com/SousaTrashBin/larp)** (`GPL-3.0`) and contributors (plus **[Thanos Larp v5.5.1](https://github.com/LovelyCrybaby/thanos-larp/releases/tag/Thanos-Larp-V5.5.1)**, `GPL-3.0`) for performance/stability ports, FSR 3.1 car/shadow/edge passes, Pro Audio/Bink work, and the Intel XeSS / XeSS Frame Generation integrations.
- **Gimzzy build** for the DSP gain and convolution controls credited in `strides-keep`.
- **[XCL](https://github.com/ivall/xcl)** by ivall and contributors (`GPL-2.0-only`) as behavioral reference.

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
