# larp-slopsoup workspace guide

This Rust workspace builds a Windows x64 compatibility layer for an unpacked Xbox Series game. The game executable and assets are supplied separately. Check the current branch and remotes before updating. The README lists the source repositories. The user wants source-built runtimes and a source security review of every incoming change, including changes from upstream and CNF.

Use `R:\` for temporary files, including temporary repository clones, downloads, and Larp build files.

For WorldSmith updates, follow [the WorldSmith update guide](docs/worldsmith-update.md).
For Kerosene updates, follow [the Kerosene update guide](docs/kerosene-update.md).

Use [CHANGELOG.md](CHANGELOG.md) as the single record of project changes and release notes.
Keep README.md focused on the project overview, source repositories, and usage guides.

## RDNA 3 branch scope

The `main` branch targets AMD RDNA 3 cards only. The user has tested Larp on a Radeon RX 7800 XT with a Ryzen 7 7800X3D and 32 GB of RAM. Use that system as the reference when evaluating changes.

- Prioritize fixes and improvements that benefit RDNA 3, especially the RX 7800 XT.
- Skip NVIDIA, RDNA 2, and RDNA 4 changes that offer no benefit on the RX 7800 XT. For a mixed change, bring in the RDNA 3 and shared parts with any dependencies they need.
- Merge fixes that benefit all GPU architectures after the usual source review and validation, even if the issue was first reported on another card.

## Review and merge changes

1. Check the worktree and preserve local changes. Identify the exact incoming commit, the merge base, and the commits that would land. Use Git history and diffs to understand the change. Review the resulting tree and any conflict resolutions before building. Keep unrelated changes out of the merge and record the fork and commit that supplied each imported change.
2. Treat every fork, including upstream, as untrusted input. Read the actual source and trace sensitive calls from their entry points to their effects. Automated searches can find candidates. Base the decision on your own source review. Antivirus results, publisher reputation, and matching a release hash cannot establish what the source does.
3. Check changed build scripts, Cargo manifests and lockfile, Cargo and Git configuration, CI, launchers, generated inputs, and added or replaced binaries. Trace process execution, DLL search paths, dynamic imports, files and registry writes, downloads, outbound data, input capture, persistence, and native hooks. Follow changes into unchanged callers when needed to understand what triggers them. For shaders, review the HLSL, includes, and matching `.views` and `.interface` files. For opaque files, identify their origin and consumer or regenerate them from reviewable source.
4. Distinguish expected compatibility behavior from suspicious behavior. Larp maps and patches the supplied game image in its own process. It also has intentional native DLL loading. The game and its DLLs run with the Windows user's permissions. If a change introduces unexplained execution, data access, or an unverifiable payload, stop that change and report the exact file, line, and unresolved behavior.
5. After review, integrate the reviewed changes, check the final diff with `git diff --check`, and build from the integrated source. Run relevant tests where useful. Report what you reviewed, what you verified, and any limits. Distinguish a successful build from a game run. Keep game launches and changes to the existing installed runtime within the user's request.

## Build from scratch on Windows

- Use the x64 MSVC Rust toolchain pinned in `rust-toolchain.toml`, Visual Studio C++ Build Tools, and Windows SDK headers and libraries. The GPU crate compiles a C++17 shim. Report any extra tool or dependency download needed and any toolchain override.
- Use an official Microsoft x64 [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler/releases) with HLSL 2021 and Shader Model 6.6 support, such as DXC 1.10.2611.19. The launcher downloads DXC and verifies the archive digest and Microsoft signatures. To use a local compiler, set `DXC` to the absolute path of a verified `dxc.exe` and keep its companion DLLs with it.
- Build with `build-larp.cmd` and press Enter to accept the default destination of `R:\`. To skip the destination prompt, run `.\build-larp.cmd -Destination 'R:\'` from PowerShell. Each run uses fresh build and shader output directories under `R:\larp-build\`, alongside the shared Cargo cache.
- For direct `cargo test`, `cargo check`, or `cargo build` commands, check whether `R:\` exists and set `$env:CARGO_TARGET_DIR = 'R:\larp-target'` (or `--target-dir R:\larp-target`) so Cargo does not write a multi-gigabyte `target\` folder into the repository. If `R:\` does not exist, fall back to Cargo's default `target\` folder—do not hardcode `R:\` in committed config files (such as `.cargo/config.toml`) so any clone builds out of the box.

Review new dependency build scripts and procedural macros before launching the build. Use `Cargo.lock` and compare downloaded crate archives with its SHA-256 checksums. If Cargo's Windows TLS client fails, use a certificate-validating client to retrieve the pinned archives from crates.io and supply the verified files through Cargo's vendored directory source.

The launcher stages `larp.exe`, `shader-replace\`, `build-info.txt`, and `SHA256SUMS.txt` together under `R:\larp-build\<run>\output\`. Verify that each replacement HLSL file has a compiled `.dxil` and that the sidecars match the source. Keep the executable and shader outputs from the same commit together with the recorded commit, tool versions, and output SHA-256 hashes.

## Assemble the Larp Runtime

Stage a fresh folder or ZIP. The actual play folder must be outside the source checkout because `.larp-root` protects the tree from game-derived output. The layout below is for Windows.

```text
Larp/
  configure.cmd, series-s.cmd, series-x.cmd
  options.ini, bindings.ini (optional), controls.ini (optional)
  bin/
    larp.exe
    configure.ps1, launch.ps1
    shader-replace/
    D3D12/
    SDL3.dll
    dlss/ (NVIDIA features)
    fsr/  (AMD FidelityFX features)
    xess/ (Intel XeSS Super Resolution & Frame Generation, optional)
    worldsmith/ (optional)
    kerosene/ (optional)
```

Use the executable and shader replacements generated by the build. Create the launch scripts using the behavior below and source the redistributable DLLs separately. If importing scripts from a release or fork, review them as incoming code.

- `configure.cmd` calls `bin/configure.ps1`, which validates the folder containing `game_scarlett_master.exe` and writes that folder to `game-dir.txt`.
- Both series launchers call `bin/launch.ps1`. It reads `game-dir.txt` and `options.ini`, clears inherited `LARP_*` variables, and sets `LARP_CACHE_DIR` and `LARP_DATA_DIR` to the runtime's `cache` and `data`. Set `LARP_DLSS_PATH` and `LARP_FSR_PATH` to `bin/dlss` and `bin/fsr` if included; set `LARP_XESS_PATH` to `bin/xess` if you place XeSS DLLs outside `bin/xess/` or `bin/` (both are auto-discovered beside `larp.exe` when `LARP_XESS_PATH` is unset). Capture output in `logs/play.log` and temporary `logs/play.log.err`. Run `bin/larp.exe run "<game-exe>" --execute`. Series S adds `--console series-s`. Series X is the executable's default. Map numeric `stream_budget` to `--stream-budget` and `frame_rate` to `LARP_FRAME_RATE`.
- In `bin/launch.ps1`, set `$env:LARP_NO_MODS = '1'` after clearing inherited variables. This disables automatic loading of DLL and ASI mods from the runtime and `%LOCALAPPDATA%/larp/mods`. Leave external trainers and unlocker DLLs out of the standard package. For optional GPU crash diagnostics, map `gpu_debug = on` in `options.ini` to `LARP_D3D12_DRED=1`.

| Runtime files | Source and verification |
|---|---|
| `bin/D3D12/D3D12Core.dll`, `d3d12SDKLayers.dll` | Read `apps/larp/src/agility.rs` for the required SDK version. For SDK 620, use the x64 files under `build/native/bin/x64` in Microsoft's [Agility SDK 1.620.2 NuGet package](https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/1.620.2). Verify Microsoft signatures. |
| `bin/SDL3.dll` | Use the official x64 [SDL 3.4.20 release](https://github.com/libsdl-org/SDL/releases/tag/release-3.4.20) and check its archive digest, or build SDL from source. |
| Visual C++ runtime DLLs | Use the installed or [official Microsoft x64 redistributable](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/). For app-local copies, check signatures on `msvcp140.dll`, `vcruntime140.dll`, and `vcruntime140_1.dll`. |
| `bin/dlss/nvngx_dlss.dll`, `nvngx_dlssd.dll`, `nvngx_dlssg.dll` | Official [NVIDIA DLSS SDK v310.9.16](https://github.com/NVIDIA/DLSS/releases/tag/v310.9.16) Windows x64 release binaries. Verify signatures and vendor file hashes. |
| `bin/fsr/amd_fidelityfx_loader_dx12.dll`, `amd_fidelityfx_upscaler_dx12.dll`, `amd_fidelityfx_framegeneration_dx12.dll` | Official [AMD FSR SDK v2.4.0](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases/tag/v2.4.0) signed DX12 binaries. Verify signatures and vendor file hashes. |
| `bin/xess/libxess.dll`, `libxess_fg.dll`, `libxell.dll` | Official [Intel XeSS SDK v3.0.2](https://github.com/intel/xess/releases/tag/v3.0.2) Windows x64 binaries (`bin/` in `XeSS_SDK_3.0.2.zip`). Verify `Intel Corporation` signatures and SHA-256 hashes (`libxess.dll` for XeSS SR; add `libxess_fg.dll` and `libxell.dll` for XeSS Frame Generation). |

Verify the staged files, including all DLLs, shaders, sidecars, and scripts. Keep a file hash manifest and build information beside the packaged result. The clean package excludes the game files, personal saves, generated caches, and machine-specific `game-dir.txt`.

## Report what to keep or clear after every update

Always tell the user what to replace, what to keep, and whether any existing file or folder must be cleared **before the first launch**, even when the answer is that no deletion is needed. Use the actual runtime path. Explain which caches will regenerate and the expected first-launch work. Report runtime cleanup separately from build artifacts under `R:\larp-build\`. Preserve user data and leave deletion to the user unless they request it.

- **Keep** `data/<title-id>/saves` and `data/<title-id>/storage` together. This user's title ID is `7952987A`. Keep `data/<title-id>/settings.ini` for preferences, `game-dir.txt` for an unchanged game path, and copies of customized `options.ini`, `bindings.ini`, or `controls.ini`. Merge custom values into updated defaults if the format changed.
- **Replace** `bin/larp.exe` and `bin/shader-replace/` together. Use a fresh runtime folder for a full package update or remove obsolete shipped files from the replaced directories. Keep the old runtime as a save backup until the updated one is verified.
- **Assess** `cache/shaders` and `cache/pipelines` when the shader translator, replacements, pipeline formats, GPU, or driver changes. Recommend a fresh cache when release instructions require it or when compatibility is uncertain. Check `cache/images` for loader or prepared-image changes and `cache/dstorage` for decoder, format, or game asset changes. The DirectStorage store checks its format and decoder identity. All four directories can be rebuilt. A launcher-only update with identical binaries and shaders can reuse them.
- **Optional cleanup** includes old `logs/` and `data/<title-id>/temp/` after exit. Preserve logs needed for diagnosis. AMD's `%LOCALAPPDATA%/AMD/DxcCache` is a separate driver cache. Retain it for an ordinary Larp update so compatible compiled shaders can be reused. Clearing it can trigger recompilation for Larp and other DirectX 12 games.

## Find the right code for a bug

Start with the exact source commit, game build or hash, Series S/X mode, GPU and driver, and the first relevant error. Read `logs/play.log` or `logs/play.log.err` while the game is open and `data/<title-id>/crashes.log` after a crash. Check [the troubleshooting guide](docs/troubleshooting-and-crashes.md) against the current code. Record the crash code, module, offset, and shader or pipeline hash when available. Startup input can be held while pipelines compile. Direct3D breadcrumbs from `LARP_D3D12_DRED=1` can help diagnose device removal.

| Symptom or area | Start here |
|---|---|
| CLI, startup, title file discovery, launch settings | `apps/larp/src/main.rs`, `run.rs`, `agility.rs`, and the installed launcher scripts |
| Game image mapping, import binding, TLS, native crashes | `crates/larp-pe/src/` parses PE images. `crates/larp-loader/src/` prepares and loads them, installs hooks, and reports crashes. |
| Game-build-specific hooks and offsets | `crates/larp-game/src/` identifies title builds and describes settings, prompts, and game-specific data. `apps/larp/src/hooks.rs` and neighboring files apply the patches. |
| Black screen, device removed, VRAM, upscaling, or pipeline stalls | `crates/larp-gpu/src/`. Start with `host.rs`, `descriptor/`, `pipeline/`, `shader_cache.rs`, or `ffx.rs`, `fsr*.rs` and `dlss*.rs`. |
| Shader translation or replacement errors | `crates/larp-shader/src/` translates console programs to host DXIL. `crates/larp-gpu/src/shader_replace.rs` loads replacements. See [shader replacement rules](shaders/replace/README.md). |
| Input, controller, audio, storage, saves, and menus | `crates/larp-hle/src/modules/`. Start with `gameinput.rs`, `gameinput/`, `audio.rs`, `apu.rs`, `dstorage.rs`, or `xgamesave.rs`. Settings overlays are in `crates/larp-hle/src/settings/`. |
| Asset decoding, cache primitives, configuration, or profiling | `crates/larp-formats/src/`, `crates/larp-pipeline/src/`, `crates/larp-core/src/`, or `crates/larp-tracy/src/` respectively. |
