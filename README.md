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
| [CNF / LarpCity](https://git.larpcity.xyz/larpcity/larp) | Upstream runtime and AMD release fixes, including GPU synchronization, game progression, and save recovery ([GitHub mirror](https://github.com/larpcity/larp)). |
| [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd) | Radeon driver workarounds, FSR pacing, and VRAM allocation. Check `main` and inspect `strides-keep` when it carries additional shared fixes. |
| [Sousa / larp](https://git.gtahub.st/sousanamain/larp) | AMD releases (`larp-reborn-v2.0`) and the `dev` branch for shader, pipeline, and GPU recording fixes, plus shared frame generation and presentation changes. |
| [extraSousacy / Sousa Tuned](https://git.gtahub.st/extraSousacy/larp) | RX 7800 XT-focused Sousa fork ([releases](https://git.gtahub.st/extraSousacy/extraSousacy)). Check shader and streaming fixes, frame pacing, and the original source of each port. |
| [Darner](https://git.gtahub.st/trustno1/Darner) | Direct mouse aiming and controller support, plus AMD GPU fixes and experiments around ReBAR, memory pressure, and ray-traced shadows. |
| [Jaxe](https://git.gtahub.st/MrEikka/jaxe) | AMD frame pacing, command recording and submission, and CPU/GPU timing diagnostics. Compare individual source changes across release snapshots. |
| [Darp](https://git.gtahub.st/Dankster/Darp) | FSR frame-generation pacing on dedicated present and compute queues, starting with [`6bf34ec`](https://git.gtahub.st/Dankster/Darp/commit/6bf34ec075615cad7df108437698376e808aba33) and [`eff9a83`](https://git.gtahub.st/Dankster/Darp/commit/eff9a8322fc17922164848eb58d970620886e968). Darp's pacing measurements use an RX 9070 XT. |
| [ReVictory-RDNA3](https://github.com/VGLALALA/ReVictory-RDNA3) | RX 7900 XTX benchmarks, frame timing, and shared pipeline and presentation changes. |
| [vodka-rdna](https://github.com/VGLALALA/vodka-rdna) | VODKA's Radeon fork. Check vehicle glass, ray tracing, texture streaming, and FSR frame pacing fixes. |
| [CNF-KittyGasm](https://github.com/hawttawtyprincess/CNF-KittyGasm) | Shader worklist bounds, ray-query consolidations, and RDNA stability fixes. |
| [clancy-larp](https://github.com/ka1qux/clancy-larp) | RX 7800 XT frame-pacing and mapped heap experiments. |
| [ByBogdy / victory-bogdy](https://git.victorybogdy.com/victory-bogdy/victory-bogdy) | AMD shader, sampler, depth-bias, and CBV sentinel fixes (`cmp_sampler_fix`, `d16_bias`, `amd_cbv_sentinel`). |

See the [changelog](CHANGELOG.md) for change history and update notes. The
[December 8 review record](https://github.com/joojoooo/larp-slopsoup/blob/acaf15113e1b889132bdb858dec4cd534492fd8c/README.md#source-review-checkpoints)
lists earlier fork checkpoints. The commit history records the source of each import.

### Source review checkpoints

These December 8 checkpoints cover ports through `23cedfc5`. For the next check, compare
`<saved-tip>..<new-tip>` after verifying ancestry. For a rewritten branch or a new source,
compare from the merge base and check for equivalent patches already here. For Darp, start
with its CNF AMD base `15c6efcd5f4e744d5ab141621c1b271f61fc87eb`. The December 10 shortlist
comparison leaves the import checkpoints at December 8.

The December 10 update checked these branch tips and imported the changes recorded in the
[changelog](CHANGELOG.md). The earlier checkpoints remain the starting points for work that was
shortlisted but needs further review or a hardware test.

| Source | December 10 tip | Review notes |
|---|---|---|
| CNF | `main` `bf9ae05f`; AMD 1.3.1 `d61fde28` | [Imports from main](CHANGELOG.md#2026-12-10-rdna-3-source-update) |
| larp-amd | `main` `6b5c936a`; `strides-keep` `b5eeab8b` | Both tips match the previous check. |
| Sousa | `v1.2.4-amd-full` `b99615de`; `main` `dd0b6e02`; experimental RC2 `85764dda` | RC2 also carries Jaxe's mesh-recording change. |
| Darner | `main` `35006bc3` | The new compaction, upload, and ReBAR work uses Darner's allocator and test profile. The existing Larp branch already clamps the indirect records. |
| Jaxe | `main` `66e37da7` | Jaxe publishes mixed release snapshots with separate Git history. |
| Darp | `main` `5a9d7d00` | Larp already deduplicates global barriers. Darp's dedicated frame generation queues still need validation on RDNA 3. |
| ReVictory-RDNA3 | `main` `d05a2a25` | The v3.8.1 benchmark measures the combined release on an RX 7900 XTX. The new ultrawide and UI patches need a separate comparison. |

| Source | Branch and last checked commit | Review notes |
|---|---|---|
| [CNF](https://github.com/larpcity/larp) | `main` · `06c7b8573e2062678a3f8ee3e463ee9abffc2d48` | Merge base `84f8870567ffd35786fa5c2be8229faf91a6f771`. |
| CNF | `release/amd-v1.2.4` · `1c9c236d3119fd7aef3443554e457739243f0692` | The AMD release also orders pending copies before sparse tile unmaps. |
| [larp-amd](https://github.com/iceboerg00/larp-amd) | `main` · `6b5c936a56d376f6b3d24225be9cd855eae73b5a` | The tested FSR flicker fix requires AMD's proxy swap-chain path. Merge base `ab947cc2e4e79c524f4029e5bb2b69a6f65a706b`. |
| larp-amd | `strides-keep` · `b5eeab8b3198706b25be1edc5fe3827eca0c4586` | Same tip as December 7. |
| [Sousa / larp](https://git.gtahub.st/sousanamain/larp) | `v1.2.4-amd-full` · `4ee9016d7abf4a0b0de7db3a2f5901231c84d3cc` (checked `main` · `e6b7aa707b7c6179905e78b67e95f19f9b6a1e7a`) | Skipped `<10 GiB` pager loans, RDNA 4-only `6ec20d4`, experimental ultrawide HUD, and cheats/bloat. Merge base with CNF's AMD release `15c6efcd5f4e744d5ab141621c1b271f61fc87eb`. |
| [Darner](https://git.gtahub.st/trustno1/Darner) | `main` · `8f2b058b065dc3f316a25f3009c7ce74deddb98a` | Bench kit and docs updates. |
| [Jaxe](https://git.gtahub.st/MrEikka/jaxe) | `main` · `d4d0bfa1962d1a051c4b9dbe4024c3f14c312bad` | Release snapshot with Anti-Lag and frame-generation changes alongside co-op and launcher changes. |
| [ReVictory-RDNA3](https://github.com/VGLALALA/ReVictory-RDNA3) | `main` · `24435d734449de2e3ea1e2f2a052e6f5ac00b729` | Bundles CNF's AMD 1.2.4 source and adds launcher frame-cap migration. |

### December 10 release-note audit

The review compared the latest three AMD or RDNA 3 release notes for each source project where
available. Jaxe and Darp each had one published release note, so the review also checked their
preceding Git history. The [changelog](CHANGELOG.md) records the changes imported from this audit.

| Source | Releases checked | Findings |
|---|---|---|
| CNF / LarpCity | [AMD rc.3](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.3), [rc.2](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.2), [rc.1](https://github.com/larpcity/larp/releases/tag/v1.3.1-amd-rc.1) | The opt-in story weather fix was outside this import. The residency change was measured on cards under 10 GB. |
| larp-amd | [4.6.1](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6.1), [4.6](https://github.com/iceboerg00/larp-amd/releases/tag/amd-4.6), [4.5.1](https://github.com/iceboerg00/larp-amd/releases/tag/v2026.12.06-amd-4.5.1) | This fork already had XeSS FG depth and motion-vector lifetime guards and legacy save migration that preserves unreadable data. The reported post-respawn VRAM fix warrants a separate comparison. |
| Sousa | [Experimental rc.2](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental-rc.2), [experimental](https://github.com/SousaTrashBin/larp/releases/tag/v1.3.0-experimental), [AMD full 4](https://github.com/SousaTrashBin/larp/releases/tag/v1.2.4-amd-full-4) | RC2 also carries CNF's alias-pool fix. |
| Darner | [December 8](https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.08.01), [December 4](https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.04.01), [December 3](https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.03.02) | The save protections for mismatched container names and version overflow already have equivalents here. The renderer and memory experiments use Darner's allocator and test profile. |
| Jaxe | [December 9.3](https://git.gtahub.st/MrEikka/jaxe/releases/tag/v2026.12.09.3), snapshots `82b56238` and `4da2e646` | [Frame pacing import](CHANGELOG.md#2026-12-10-frame-generation-and-frame-pacing) |
| Darp | [1.2.4-darp.4](https://git.gtahub.st/Dankster/Darp/releases/tag/v1.2.4-darp.4) and preceding commits | Darp's overlapped archive reads are an alternative to this fork's synchronous handle pool. |
| ReVictory-RDNA3 | [3.8.1](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.8.1), [3.8](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.8), [3.7](https://github.com/VGLALALA/ReVictory-RDNA3/releases/tag/v3.7) | [Legacy shader multiply import](CHANGELOG.md#2026-12-10-opt-in-legacy-shader-multiply) |

---

## Cyboman FSR 4 Upscaler (`larp-slopsoup` addition)

Full FSR 4 is noticeably heavier than FSR 3.1 on RDNA 3 cards such as the Radeon RX 7800 XT. To recover
GPU headroom without dropping back to FSR 3's image quality, this fork integrates the RX 7000 **exact**
builds from [zgauthier2000/fsr4-shader-performance-overrides](https://github.com/zgauthier2000/fsr4-shader-performance-overrides)
(`dll-2026-11-22`) alongside AMD FidelityFX SDK 2.4.0:

- **Cyboman Lite Exact (`4.1.2l-exact-r3-cyboman`, default when installed):** Runs AMD's smaller
  FSR 4.1.2 Lite neural network with an optimized shared-sample prepass (byte-for-byte identical to
  AMD's FSR 4.1.2 Lite). On the RX 7800 XT this measured roughly **+2 FPS** over full FSR 4—close to
  FSR 3.1 frame rates while keeping FSR 4-class detail and stability over FSR 3.
- **Cyboman Exact (`4.1.2-exact-r3-cyboman`):** Runs the full FSR 4 network with rewritten RX 7000
  shaders (byte-for-byte identical to AMD FSR 4.1.1 / 4.1.2).
- **Live switching in F10:** **F10 → Graphics → FSR version** (`[graphics] fsr_version`) switches live
  at the next frame reset between **Default (auto)** (prefers Cyboman Lite Exact, otherwise newest AMD FSR),
  **FSR 3**, **FSR 4**, **Cyboman Exact**, and **Cyboman Lite Exact**; the active provider is shown in
  both F10 and the F9 overlay. Lossy variants are intentionally omitted.

---

## Documentation Hub

| Guide | What It Covers |
|---|---|
| **[Setup, Quick Start & Save Migration](docs/setup-and-quickstart.md)** | Runtime folder layout and save transfers |
| **[Troubleshooting, Exit Codes & Crash Offsets](docs/troubleshooting-and-crashes.md)** | Common errors and crash diagnostics |
| **[Controls, Mouse & Keyboard, DualSense & Mods](docs/controls-and-input.md)** | Hotkeys, F10 navigation, Darner controls, and controller setup |
| **[Kerosene Update Guide](docs/kerosene-update.md)** | Source review, builds, and installation for the optional story-mode trainer |
| **[Community FAQ](docs/faq.md)** | Compatibility, performance, and source history |
| **[Larp Settings & CLI](docs/settings.md)** | First launch, F10, and `larp.exe` commands |

---

## Quick Start

1. Use a Larp runtime folder outside the source checkout. For a fresh install, use the
   runtime option in [the build launcher](#building-from-source).
2. Install `bin\larp.exe` and the entire `bin\shader-replace\` directory together using outputs
   from the same larp-slopsoup build. Keep `data\7952987A\saves` and `data\7952987A\storage` together when upgrading.
3. Open `start.cmd`. On first launch, choose the unpacked game folder and Series S or Series X.
   Larp saves both in `settings.ini`.
4. Initial pipeline compilation can hold game input at the menu. Press `F10` for settings or
   `F9` for the performance overlay.

---

## Fast Self-Diagnosis (Most Common Issues)

*(Full details and register/offset tables in **[docs/troubleshooting-and-crashes.md](docs/troubleshooting-and-crashes.md)**.)*

| Symptom / Error | Cause & Fix |
|---|---|
| **`exit -2005270523`** (`0x887A0005` after loading screen) | **GPU device removed.** For a diagnostic run, set `gpu_debug = on` under `[launch]` in `settings.ini` and check `logs\play.log` for the device-removal report. |
| **`exit -1073740791`** (`WaterTarget: no host copy`) | **Wrong GPU or out of VRAM.** Force `Larp\bin\larp.exe` to **High Performance** in Windows Graphics Settings. Try Series S mode and set `stream_budget = 2000` under `[launch]` in `settings.ini`. |
| **`exit -2147483645`** (`+0x3e42541` in `crashes.log` after title screen) | **Missing texture DB file.** Verify `<game_dir>\data\ttdb\graphics\ttdb_graphics.ttpf` (`34,411,776` bytes) exists — some repacks omit the `graphics\` subfolder. |
| **`exit -2147483645`** (`+0x247af2d` at `System Init`, Frame 0) | **Custom output resolution assert.** Try the console preset's default output resolution in `settings.ini` and record the failing resolution if you report the crash. |
| **`Error: no replacement shaders: none of these folders exists`** | Put `larp.exe` and its matching `shader-replace\` in `Larp\bin\` and open `start.cmd`. |
| **Keyboard / Mouse / Controller doesn't respond at startup** | Wait for the pipeline compilation bar at the top of the screen to finish! For DualSense/controllers, also **close Steam and DS4Windows** so they don't hijack the controller. |
| **How do I customize keys or transfer saves?** | Add the [example keyboard section](docs/controls.example.ini) to `Larp\settings.ini` to customize keys. For saves, copy **both** `saves\` and `storage\` into `Larp\data\7952987A\` ([guide](docs/setup-and-quickstart.md#4-migrating-game-saves-darner--victory--foxhound--larp)). |
| **Missing voice audio on phone calls** | Include the first audio error from `logs\play.log` in a bug report. |

---

## Reporting Bugs (`larp zip-logs`)

If you hit an issue not covered above, generate a sanitized log archive (your **Windows username is automatically stripped**):

```powershell
& "C:\path\to\Larp\bin\larp.exe" zip-logs
```

Attach the generated `Larp\logs\larp-logs-*.zip` to a GitHub issue in this repository.
Include the larp-slopsoup commit, game build, Series S/X mode, GPU, and driver version.

---

## Building from Source

Use the x64 MSVC Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml), Visual Studio
C++ Build Tools, the Windows SDK, and an official [Microsoft DXC](https://github.com/microsoft/DirectXShaderCompiler/releases)
that supports HLSL 2021 and Shader Model 6.6. Review new dependency build scripts and procedural
macros before building. Follow the [build and verification guide](AGENTS.md#build-from-scratch-on-windows).

Double-click `build-larp.cmd`, choose a destination (default `R:\`), and answer whether to
assemble a fresh runtime. Each run writes the executable and shaders to
`<destination>\larp-build\<run>\output\`. With runtime assembly enabled, the launcher
stages `start.cmd`, the executable and shaders, and verified redistributable DLLs under
`<destination>\larp-build\<run>\Larp\` beside it.

From PowerShell, use `.\build-larp.cmd -SkipRuntime` for a build without prompts,
`.\build-larp.cmd -BuildRuntime` to assemble a fresh runtime (pass `-SkipCyboman` to omit
the unsigned Cyboman FSR 4 DLLs), or `.\build-larp.cmd -UpdateRuntime <path>` to update an
existing runtime folder while keeping `data\`, `settings.ini`, and caches. Run
`.\build-larp.cmd -Help` for the destination, compiler, and runtime options.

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
- **[Sousa / larp](https://git.gtahub.st/sousanamain/larp)** (`GPL-3.0`) and contributors (plus **[Thanos Larp v5.5.1](https://github.com/LovelyCrybaby/thanos-larp/releases/tag/Thanos-Larp-V5.5.1)**, `GPL-3.0`) for performance/stability ports, FSR 3.1 car/shadow/edge passes, Pro Audio/Bink work, and the Intel XeSS / XeSS Frame Generation integrations.
- **Gimzzy build** for the DSP gain and convolution controls credited in `strides-keep`.
- **[fsr4-shader-performance-overrides](https://github.com/zgauthier2000/fsr4-shader-performance-overrides)** by zgauthier2000 / cyboman (`GPL-2.0-or-later`) for the RX 7000 Exact and Lite Exact FSR 4 overrides.
- **[XCL](https://github.com/ivall/xcl)** by ivall and contributors (`GPL-2.0-only`) as behavioral reference.

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
