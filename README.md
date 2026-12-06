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
| GIMZZY 2.0.0 source snapshot | Reclaiming idle persistent descriptor tables. The snapshot also helped identify the shader, copy scheduling, and allocator fixes listed below. |

The current review list also includes [CNF Mouse & Keyboard](https://git.gtahub.st/GreedTV92/CNF-Mouse-Keyboard)
and [VIgilante](https://git.gtahub.st/johnders/VIgilante). The [GTA HUB CNF mirror](https://git.gtahub.st/recklessfish/CNF-Larp)
provides another source for CNF history.

See the [changelog](CHANGELOG.md) for what landed. The commit history records the source of each import.

### Recent imports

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

- AMD shader register-pressure and BVH builder fixes, faster GPU copy scheduling, and D3D12 buffer synchronization.
- Idle descriptor-table allocations are reclaimed. Native Windows pipeline caches are scoped to the adapter, driver, and PIX mode.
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
