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

- Run `.\build-larp.cmd -Help` for prerequisites, compiler options, and runtime packaging. Report extra tools, dependency downloads, and toolchain overrides.
- Agents must build with `.\build-larp.cmd -SkipRuntime -Destination 'R:\'` and assume the user already has a Larp runtime. Skip all runtime assembly unless the user specifically asks to build everything from source. For that request, use `-BuildRuntime` instead of `-SkipRuntime`.
- For direct `cargo test`, `cargo check`, or `cargo build` commands, check whether `R:\` exists and set `$env:CARGO_TARGET_DIR = 'R:\larp-target'` (or `--target-dir R:\larp-target`) so Cargo does not write a multi-gigabyte `target\` folder into the repository. If `R:\` does not exist, fall back to Cargo's default `target\` folder—do not hardcode `R:\` in committed config files (such as `.cargo/config.toml`) so any clone builds out of the box.

Review new dependency build scripts and procedural macros before launching the build. Use `Cargo.lock` and compare downloaded crate archives with its SHA-256 checksums. If Cargo's Windows TLS client fails, use a certificate-validating client to retrieve the pinned archives from crates.io and supply the verified files through Cargo's vendored directory source.

The launcher stages `larp.exe`, `shader-replace\`, `build-info.txt`, and `SHA256SUMS.txt` together under `R:\larp-build\<run>\output\`. Verify that each replacement HLSL file has a compiled `.dxil` and that the sidecars match the source. Keep the executable and shader outputs from the same commit together with the recorded commit, tool versions, and output SHA-256 hashes.

## Report what to keep or clear after every update

Always tell the user what to replace, what to keep, and whether any existing file or folder must be cleared **before the first launch**, even when the answer is that no deletion is needed. Use the actual runtime path. Explain which caches will regenerate and the expected first-launch work. Report runtime cleanup separately from build artifacts under `R:\larp-build\`. Preserve user data and leave deletion to the user unless they request it.

- **Keep** `data/<title-id>/saves` and `data/<title-id>/storage` together. This user's title ID is `7952987A`. Keep the runtime's `settings.ini`.
- **Replace** `bin/larp.exe` and `bin/shader-replace/` together. Use a fresh runtime folder for a full package update or remove obsolete shipped files from the replaced directories. Keep the old runtime as a save backup until the updated one is verified.
- **Assess** `cache/shaders` and `cache/pipelines` when the shader translator, replacements, pipeline formats, GPU, or driver changes. Recommend a fresh cache when release instructions require it or when compatibility is uncertain. Check `cache/images` for loader or prepared-image changes and `cache/dstorage` for decoder, format, or game asset changes. The DirectStorage store checks its format and decoder identity. All four directories can be rebuilt. A launcher-only update with identical binaries and shaders can reuse them.
- **Optional cleanup** includes old `logs/` and `data/<title-id>/temp/` after exit. Preserve logs needed for diagnosis. AMD's `%LOCALAPPDATA%/AMD/DxcCache` is a separate driver cache. Retain it for an ordinary Larp update so compatible compiled shaders can be reused. Clearing it can trigger recompilation for Larp and other DirectX 12 games.

## Find the right code for a bug

Start with the exact source commit, game build or hash, Series S/X mode, GPU and driver, and the first relevant error. Read `logs/play.log` while the game is open and `data/<title-id>/crashes.log` after a crash. Check [the troubleshooting guide](docs/troubleshooting-and-crashes.md) against the current code. Record the crash code, module, offset, and shader or pipeline hash when available. Startup input can be held while pipelines compile. Enable **GPU crash breadcrumbs** in F10 to diagnose device removal.

| Symptom or area | Start here |
|---|---|
| CLI, startup, title file discovery, launch settings | `apps/larp/src/main.rs`, `run.rs`, `agility.rs`, and the installed launcher scripts |
| Game image mapping, import binding, TLS, native crashes | `crates/larp-pe/src/` parses PE images. `crates/larp-loader/src/` prepares and loads them, installs hooks, and reports crashes. |
| Game-build-specific hooks and offsets | `crates/larp-game/src/` identifies title builds and describes settings, prompts, and game-specific data. `apps/larp/src/hooks.rs` and neighboring files apply the patches. |
| Black screen, device removed, VRAM, upscaling, or pipeline stalls | `crates/larp-gpu/src/`. Start with `host.rs`, `descriptor/`, `pipeline/`, `shader_cache.rs`, or `ffx.rs`, `fsr*.rs` and `dlss*.rs`. |
| Shader translation or replacement errors | `crates/larp-shader/src/` translates console programs to host DXIL. `crates/larp-gpu/src/shader_replace.rs` loads replacements. See [shader replacement rules](shaders/replace/README.md). |
| Input, controller, audio, storage, saves, and menus | `crates/larp-hle/src/modules/`. Start with `gameinput.rs`, `gameinput/`, `audio.rs`, `apu.rs`, `dstorage.rs`, or `xgamesave.rs`. Settings overlays are in `crates/larp-hle/src/settings/`. |
| Asset decoding, cache primitives, configuration, or profiling | `crates/larp-formats/src/`, `crates/larp-pipeline/src/`, `crates/larp-core/src/`, or `crates/larp-tracy/src/` respectively. |
