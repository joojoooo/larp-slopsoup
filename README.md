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

| Project | What it contributes |
|---|---|
| [CNF / gamingwithhomie/larp](https://github.com/gamingwithhomie/larp) | The original `1c2a608` source and later fixes, including the boat mission, GPU synchronization, and save recovery. [Original source](https://github.com/gamingwithhomie/larp/tree/stock-original) |
| [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd) | The AMD starting point. Its [`strides-keep` branch](https://github.com/iceboerg00/larp-amd/tree/strides-keep) supplied shared graphics fixes and input and audio improvements. |
| [Wizardslop](https://github.com/wizard369op/wizardslop) | Named upscaler scale settings. |
| [Jaxe](https://git.gtahub.st/MrEikka/jaxe) | Opt-in debug logging in release builds. |
| [Darner](https://git.gtahub.st/trustno1/Darner) | Direct mouse aiming, input support, and GPU fixes carried through the upstream ports. |
| [ReVictory-RDNA3](https://github.com/VGLALALA/ReVictory-RDNA3) | Opt-in frame timing and RX 7900 XTX benchmarks that informed the pipeline warmup work. |
| [ReVictory](https://github.com/ReTerryDavis/ReVIctory) | A separate renderer and title-function implementations used as references when comparing fixes. |
| GIMZZY 2.0.0 source snapshot | Reclaiming idle persistent descriptor tables. The snapshot also helped identify the shader, copy scheduling, and allocator fixes listed below. |

The current review list also includes [CNF Mouse & Keyboard](https://git.gtahub.st/GreedTV92/CNF-Mouse-Keyboard)
and [VIgilante](https://git.gtahub.st/johnders/VIgilante). The [GTA HUB CNF mirror](https://git.gtahub.st/recklessfish/CNF-Larp)
provides another source for CNF history.

See the [changelog](CHANGELOG.md) for what landed. The commit history records the source of each import.

### Source review checkpoints

Checked on 2026-12-06 against `larp-slopsoup/main` at `b43ac654ab32cb26ef37f595fb4fd463837837ec`.
These are the branch tips used for history and patch triage. The remaining candidates still need
validation before import. For the next check, verify each saved tip is an ancestor of the new tip
and review `<saved-tip>..<new-tip>`. If a branch was rewritten, compare from the merge base and
check for equivalent patches already in this fork. Topic branches and open PRs without a checkpoint
remain outside these ranges.

| Source | Branch and last checked commit | Review notes |
|---|---|---|
| [CNF](https://github.com/gamingwithhomie/larp) | `main` · `03064a8ac8939cbdff29e5462f2703759325d931` | December 6 additions include cached-recipe processing, GPU memory reclamation, HDR presentation, and smaller draw-path fixes. The merge base with this fork is `84f8870567ffd35786fa5c2be8229faf91a6f771`. |
| CNF | `amd-test` · `f8141d299f2ac9a35764a784d65d2ff0cb324f57` | Adds a cascade shader format correction and a triangle-only ray-query optimization to evaluate separately. |
| CNF | `amd-v1.1.8` · `0e95de67d2aa098af19407dfe497feca6faa9311` | Older AMD test line. Its unique candidates were compared with the newer AMD branch. |
| CNF | `linux-test` · `4ca149013b986af1d89145c0c408da81fc00c9a0` | The latest merge brings in shared changes from `main` through the MFG update. |
| CNF | `stock-original` · `85b5b41a99d7685823ce43854b5f524f3109f536` | Original source baseline, already in this fork's history. |
| [larp-amd](https://github.com/iceboerg00/larp-amd) | `main` · `a02f9164cf1fe0057e6bdf9096ea4060fd76dcab` | DSP controls are already here. Prefer CNF's narrower Windows AMD pixel-shader change for the heap-index workaround. |
| larp-amd | `stable` · `257438a34edbef2b6a0c63a2598267046389c38b` | Primarily the older RX 6000 release line. |
| larp-amd | `strides-keep` · `b5eeab8b3198706b25be1edc5fe3827eca0c4586` | The shared stride, indirect-draw, and one-time pipeline fixes are already here. Later shader experiments target RX 6000. |
| [Wizardslop](https://github.com/wizard369op/wizardslop) | `main` · `8df11093e471b07cf73ebd4189380edac2089693` | Version 0.3.4 bundles CNF runtime changes with launcher options. Prefer the original commits for pipeline residency, TAA, and shared runtime fixes. |
| Wizardslop | `claude/epic-ritchie-gz9pol` · `af2f459c61845d95fb4c087da01de9e0e55597bb` | The story-mission workaround drops draws or dispatches that use the affected shader. Keep it as a lead if the crash reproduces on the RX 7800 XT. |
| [Jaxe](https://git.gtahub.st/MrEikka/jaxe) | `main` · `f0b71d63dd88141f5743a018af68a28d5d665706` | The release logging switch is already here. The later descriptor and input changes overlap CNF work. |
| [Darner](https://git.gtahub.st/trustno1/Darner) | `main` · `69999004330bcfee67bc445b762aca55794c89c3` | The new commits add benchmark tooling and a benchmark save. The page-crossing work on `task-c1` overlaps the fix already imported from CNF. |
| Darner | `task-c1` · `6e5b79ed2a7830545df9bcaf6acadf63e0241e63` | Typed-buffer and cross-page test follow-ups. |
| [Darner GitHub mirror](https://github.com/tyr0nsur/Darner) | `main` · `f362b06d3de42e5143b701e5e72a6f89be2d7041` | The mirror includes the benchmark tooling and its own attribution edits. |
| [CNF Mouse & Keyboard](https://git.gtahub.st/GreedTV92/CNF-Mouse-Keyboard) | `main` · `51611f82ba88e87e55a66994462aadf1dadf5c28` | Right-stick minigame controls are a candidate for an isolated port. The latest RAM fixes overlap CNF and the existing idle-table cleanup. |
| CNF Mouse & Keyboard | `community-mnk` · `eefe3d8fa113290c02cd67a134ee38cc4a0f5e91` | Broader input, keybinding, and HUD prompt port. |
| [VIgilante](https://git.gtahub.st/johnders/VIgilante) | `main` · `9d035d95651c255038cd730a7717a6474a63a241` | Version 2.0.12 follows launcher changes and reverts of compact placed-view shapes, the DirectStorage rewrite, and the descriptor bitmap cap. |
| [GTA HUB CNF mirror](https://git.gtahub.st/recklessfish/CNF-Larp) | `main` · `345fcde44a671b57ef3ff3a296e7d5cc6acb6d90` | Older republished snapshot. Prefer individual source patches with history from CNF. |
| [VIctory GTA HUB mirror](https://git.gtahub.st/github/Marvisak--VIctory) | `main` · `63bcca43c6a00a758510398fa43096ce7e4f7df0` | The original GitHub repository was inaccessible. The mirror supplies the whole-wave f16 correction below. |
| VIctory GTA HUB mirror | `fix/tests-without-gpu` · `66d9dc3a3c64eae52ba112aeceacfbd1fe21cfd5` | Alternate test branch contains the earlier half-float interpolation import. |
| [DelusionFix](https://github.com/DelusionalWizard/DelusionFix) | `main` · `67630aa0f7ec9a64aafda0b7fcaca3dc24f9e395` | The latest changes tune sub-12 GiB budgets, warmup, and launcher settings. Shared runtime fixes can be sourced from their original patches. |
| [VIctory-xmem](https://github.com/lobomfz/VIctory-xmem) and [GTA HUB mirror](https://git.gtahub.st/github/lobomfz--VIctory-xmem) | `main` · `8c4e6633098326b94873f86140974306824b0cce` | Both hosts returned the same tip. The Greyfinch endpoint timed out. Opus PCM scratch reuse is a portable follow-up for this fork's additional conversion path. [`9d37ee13`](https://github.com/lobomfz/VIctory-xmem/commit/9d37ee137b4d514b08a8d0c37768e796db114d85) |
| [ReTerryDavis/ReVIctory](https://github.com/ReTerryDavis/ReVIctory) | `main` · `d8d805ee1656cc2f9801b08b81fd00cf6756ebee` | Separate Git history and renderer. The title-function replacements, including AVX-512 descriptor clearing, need title-specific validation. The 7800X3D has one CCD, so the dual-CCD patch is outside this fork's reference configuration. [Recompilation](https://github.com/ReTerryDavis/ReVIctory/commit/22c60db0c0a1f5b8a4a03d5feafac5f71c67feda) · [AVX-512](https://github.com/ReTerryDavis/ReVIctory/pull/133) · [CCD placement](https://github.com/ReTerryDavis/ReVIctory/pull/176) |
| ReTerryDavis/ReVIctory | `optimization-testing` · `30f351de58f5922bde62506d169b1ce16e09886e` | Older experimental branch ending in a DXGI VRAM reservation change. |
| [VGLALALA/ReVictory-RDNA3](https://github.com/VGLALALA/ReVictory-RDNA3) | `main` · `17b72e39ed8d6c58a754d28c8203d928dd093820` | Uses Larp after PR #89. The merge base with this fork is `84f8870567ffd35786fa5c2be8229faf91a6f771`. Its frametime measurements are the closest comparison in this review. |
| VGLALALA/ReVictory-RDNA3 | `launcher-settings` · `63bb1c938e1e38a1dcd301c47b654e82ea37cf1f` | Launcher and overlay changes are included in the checked main branch. |
| [cool_fox GTA HUB](https://git.gtahub.st/mangfufu/cool_fox) | `main` · `f4b48ad766ddbec1a1867022cd42f7645b0dd55e` | The GitHub original was inaccessible. This copy contains the d16 shader source later adapted to Larp and earlier work on GPU residency under low commit. |
| GIMZZY | 2.0.0 source snapshot | Last documented snapshot. No public Git branch was found to checkpoint. |
| XCL | Git checkpoint unavailable | Behavioral reference. Both the original and successor GitHub repositories were inaccessible. |

#### Recommended merge order

1. **Long-session RAM and texture correctness.** Port CNF's placed-view and draw allocation
   fixes together with the Texture1DArray minimum-LOD and same-address descriptor-rebuild
   follow-ups. Check texture reloads and memory use with this fork's idle-table cleanup.
   ReVictory's tree-blink fix is a lead if that symptom reproduces on Larp.
   [Allocation fix](https://github.com/gamingwithhomie/larp/commit/a3e55315a7ba6de5c9a5a74fd234fd92da6ddbb9) · [Minimum LOD](https://github.com/gamingwithhomie/larp/commit/d569e1002d7174deb3669b3afe7f8cfb68e67493) · [Descriptor rebuild](https://github.com/gamingwithhomie/larp/commit/a398502ab502bfc64f5fde4189023d30b8a3a9c4) · [Tree blink](https://github.com/ReTerryDavis/ReVIctory/pull/178)
2. **Shader data correctness.** Test the d16 integer-view change together with its four replacement
   shaders. Test the separate scalar UINT cascade fix with its replacement shader. Both patches
   passed individual read-only application checks. Reproduce the whole-wave f16 and DPP/SDWA
   regressions on Larp before porting those fixes.
   [CNF d16](https://github.com/gamingwithhomie/larp/commit/7fbcda4bdbc4c0998de696b6d829a70bfdb3f566) · [Original cool_fox patch](https://git.gtahub.st/mangfufu/cool_fox/commit/9a6c829d6818a0ca0f1029d417e1e5eef6714eae) · [Cascade SRV](https://github.com/gamingwithhomie/larp/commit/69b17a98aa1e8440ab72e8d65291ba3940457671) · [VIctory f16](https://git.gtahub.st/github/Marvisak--VIctory/commit/f3578e386ea0f06153445af10a698df029620aad) · [ReVIctory DPP/SDWA](https://github.com/ReTerryDavis/ReVIctory/pull/135)
3. **Windows AMD shader stability.** Test the pixel-only uniform descriptor-index workaround
   on the RX 7800 XT. Evaluate the coherent compute-view fix independently for mouth rendering.
   Larp already starts with native Wave64 on this card, which covers the reason for the donor's
   Wave32-relaxation guard. Benchmark triangle-only ray queries after confirming the geometry
   contract for the translated paths.
   [Pixel descriptors](https://github.com/gamingwithhomie/larp/commit/e63f5f1334c8155674b6ccdfbea55508026c5145) · [Coherent views](https://github.com/gamingwithhomie/larp/commit/df507746a09b9104db8ed216cef5c2cb89a68969) · [Wave32 guard](https://github.com/ReTerryDavis/ReVIctory/pull/95) · [Ray queries](https://github.com/gamingwithhomie/larp/commit/f8141d299f2ac9a35764a784d65d2ff0cb324f57)
4. **Memory pressure and lock contention.** Test CNF's mip and upload reclamation in a long
   session. Evaluate ReVictory-RDNA3's idle-window change if Windows commit headroom runs low.
   Profile Larp before adapting the Darner queue marks or ReVIctory's pool retirement pattern.
   The quoted 33–44 seconds measures cumulative lock wait on Darner. ReVIctory's black-sky fix
   depends on its own level-2 in-place buffer path.
   [Mip and uploads](https://github.com/gamingwithhomie/larp/commit/e159429457f86462a432e2fb498d0993e58e4f87) · [Commit headroom](https://github.com/VGLALALA/ReVictory-RDNA3/commit/6cdf5883182810bfe2ddca027d787c23e5483fad) · [Queue marks `bbcc5136`](https://github.com/ReTerryDavis/ReVIctory/commit/bbcc5136581c3ae8d0251dfc86ace0e1c22b5ce0) · [Pool retirement `b172f03a`](https://github.com/ReTerryDavis/ReVIctory/commit/b172f03a07e1a275cd98e844d4f3e0b812b8f828) · [In-place copy ordering](https://github.com/ReTerryDavis/ReVIctory/pull/128)
5. **Optional FSR and input features.** Adapt CNF's FSR exposure controls to this fork's AMD
   runtime path. Compare CNF's keyboard right-stick bindings with CNF Mouse & Keyboard's
   mouse-driven right stick for minigames.
   [FSR exposure](https://github.com/gamingwithhomie/larp/commit/718f436855be76da2120112c23ef6aa0b745f4c4) · [Keyboard right stick](https://github.com/gamingwithhomie/larp/commit/6e2e7f180263746385f849af77b98e5ea648cc8d) · [Mouse right stick](https://git.gtahub.st/GreedTV92/CNF-Mouse-Keyboard/commit/586648135bbd1d924d4b65a83d27c18e06d8cfd7)

### Recent imports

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
- Less CPU work for mip detiling, stencil copies, and depth-plane passes.
- Idle descriptor-table allocations are reclaimed. Native Windows pipeline caches are scoped to the adapter, driver, and PIX mode.
- Warm starts retain graphics pipelines requested by earlier draws while Windows commit headroom
  permits. Startup decodes cached pipeline recipes one at a time.
- The boat mission hang fix, save recovery when a newer save is incomplete, and changes to texture decoding and streaming.
- FSR frame generation with HUD exclusion, first-person view on game build 1.0.2.1, and live Darner mouse and keyboard settings in F10.

---

## Building from Source

Use the x64 MSVC Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml), Visual Studio
C++ Build Tools, the Windows SDK, and an official [Microsoft DXC](https://github.com/microsoft/DirectXShaderCompiler/releases)
that supports HLSL 2021 and Shader Model 6.6. Follow the [build and verification guide](AGENTS.md#build-from-scratch-on-windows).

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
- **Gimzzy build** for the DSP gain and convolution controls credited in `strides-keep`.
- **[XCL](https://github.com/ivall/xcl)** by ivall and contributors (`GPL-2.0-only`) as behavioral reference.

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
