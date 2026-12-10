# Updating WorldSmith in Larp

Use this guide when asked to update, review, rebuild, and install a newer
WorldSmith release for the Windows x64 Larp integration. Follow the
[workspace guide](../AGENTS.md) for source review, builds, and runtime
updates. Use a writable work directory for clones, downloads, catalog
inputs, build outputs, temporary files, and backups.

## Resolve the local paths

Replace the placeholders with absolute paths for the current machine. Read
the launcher scripts and build information to confirm which runtime and
directories it uses before making changes. Use these placeholders or
repository-relative paths in any files that will be checked into Git.

| Item | Location or value |
|---|---|
| `<LARP_REPO>` | Root of the source checkout containing `AGENTS.md` and `build-larp.cmd` |
| `<LARP_RUNTIME>` | Active play folder containing `series-s.cmd`, `series-x.cmd`, and `bin\larp.exe` |
| `<WORK_ROOT>` | Writable work directory outside the source checkout and play folder. Follow any local requirement for the work drive. |
| Supported game | GTA VI Xbox Series 1.0.2.1, story mode, title ID `7952987A` |
| Game executable | Read `<LARP_RUNTIME>\game-dir.txt` and use `game_scarlett_master.exe` in that folder |
| Current WorldSmith source | `third-party/worldsmith`, a submodule of [WorldSmith on GTAHub](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI) |
| Current reviewed pin | `ef4f3ca9a1dccbc6b03efbc39118f0f6408de1dc` |
| Original review baseline | GitHub `v2026.12.06` at `994e3f07716ba1d6e956091bc7924fbbd9152bb0` |
| Integration patch | [tools/worldsmith-larp.patch](../tools/worldsmith-larp.patch) |
| Installed core and WorldSmith data | `<LARP_RUNTIME>\bin\worldsmith\worldsmith_core.dll` with settings, log, and outfit restoration records beside it |
| Installed build record | `<LARP_RUNTIME>\bin\worldsmith\build-info.txt` |
| Larp's on/off setting | `<LARP_RUNTIME>\data\7952987A\settings.ini`, key `worldsmith` |

The paths below use the standard launcher's `data` and `cache` directories.
For a custom launcher, use the effective `LARP_DATA_DIR` and `LARP_CACHE_DIR`
where the guide refers to those directories.

Build the Windows x64 `worldsmith-core` package from reviewed source with
`embed` enabled. All catalogs belong inside the DLL. WorldSmith uses the
DLL's directory for its writable files. Keep the installation self-contained
in `<LARP_RUNTIME>\bin\worldsmith\`. The update must avoid writing to
`%LOCALAPPDATA%\worldsmith`, adding loose catalogs to the runtime, or restoring
the old `<LARP_RUNTIME>\data\7952987A\worldsmith\` directory.

Larp calls the core's `ws_start` export directly. Keep the upstream wrapper,
injector scripts, and release DLL out of the installation. Keep
`LARP_NO_MODS=1` in the installed launch scripts so the generic `mods`
folders stay disabled. Preserve the WorldSmith opt-in and its restart
behavior. The launch path is in [mods.rs](../apps/larp/src/mods.rs) and
[run.rs](../apps/larp/src/run.rs).

**F10 → Gameplay → WorldSmith mod menu** sets the preference and takes
effect after restarting Larp. On an Xbox controller, **View + Menu** opens
Larp settings. In story mode, **F8** or hold **RB** and tap **D-pad left**
to open or close WorldSmith. The [controls guide](controls-and-input.md#worldsmith-in-larp-settings)
describes the other bindings.

## Review the update before building

1. Check `git status --short --branch`, `git remote -v`, the submodule status,
   and the installed build information. Preserve local changes and work only
   on the requested WorldSmith update. The documented baseline was built from
   Larp commit `8dfde0a72d03f03c259cfef2cff97d8dd387e14f` with WorldSmith
   integration edits. Fetch the candidate source from GTAHub into a review
   checkout under `<WORK_ROOT>`. Import the trusted local pin into that review
   checkout. Compare tree IDs, find the merge base, and review the diff from
   the trusted local tree as well as the history on the candidate branch.
   Record the exact candidate commit and tree, even when an existing tag name
   appears on the new host. [WorldSmith releases](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/releases)
2. Read the actual incoming code and follow changed behavior into its callers.
   Review Cargo manifests, lockfiles, Cargo and Git configuration, build
   scripts, procedural macros, CI, packaging scripts, generated inputs, and
   any opaque payloads. Review the dependency changes before executing the
   build and compare downloaded crate archives with the pinned checksums.
3. Trace the core entry point, native game hooks, keyboard and controller
   capture, dynamic DLL imports and search paths, subprocesses, file and
   registry access, downloads, outbound data, and persistence. In-process
   game hooks and a game-focused keyboard hook are expected. Check their scope
   against the previous source. Search results and antivirus checks can help
   prioritize review. Release digests establish artifact identity. Base the
   installation decision on what the reviewed source does.
4. Confirm game-build compatibility and review the patch against the new
   source. Preserve its three behaviors. XInput loads from System32, the
   menu omits the upstream loader's **Unload WorldSmith** action, and embed
   builds read catalogs from the DLL. The unload action writes a request for
   the upstream wrapper, which this integration does not use. Review every
   change needed to reapply the patch. Check the resulting tree with
   `git diff --check` before building.
5. If any execution, data access, or opaque payload remains unexplained, stop
   that change before building or installing it. Report the exact file,
   line, and unresolved behavior. Advance the submodule to the exact reviewed
   commit. Keep the submodule at an upstream commit and retain any integration
   edits in the parent repository's patch.

### GTAHub migration and the current source pin

GTAHub serves the exact reviewed GitHub commit
`994e3f07716ba1d6e956091bc7924fbbd9152bb0` by SHA, with tree
`5f53508bf0427e91658bcb93bdeaf39d196b031f`. Its advertised
`v2026.12.06` points to `1f024b431d6ee77849d86296aac73dfc44f0223f`,
which has the same subject and timestamp but differs across 66 paths.
The advertised mainline and original GitHub history share merge base
`cf410691f526c1ab53d60a94e61caf5b6bb10e18`.
[GTAHub v2026.12.06](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/src/tag/v2026.12.06)

GTAHub also serves `ef4f3ca9a1dccbc6b03efbc39118f0f6408de1dc` by SHA.
It is five commits past the original reviewed pin and includes the full
game inputs used by the earlier build. Its only core change bounds the
body-type slider by the active character's table. The other changes cover
documentation and upstream release packaging. This build reuses the Larp
integration patch and all 11 verified baseline catalogs. For an existing
checkout, run `git submodule sync -- third-party/worldsmith` before
`git submodule update --init -- third-party/worldsmith` to pick up the
GTAHub URL. If Git's Windows TLS backend cannot acquire credentials, retry
the update with `git -c http.sslBackend=openssl submodule update --init -- third-party/worldsmith`.

GTAHub `main` at `0dac91083729db0aa52c84cfbc80f6ccf1e64abb` and the
`v2026.12.10.3` tag have the same build-input gap. The public
`core/data/1.0.2.1/private.tsv` withholds 328 game values, and
`tools/package.py` rejects release builds with withheld values. The direct
core uses these inputs too. For example, `core/src/game.rs` reads the local
player handle through a withheld offset while `core/src/lib.rs` waits for
the player to resolve before starting the menu loop. The core also expects
20 catalogs, including nine outside the verified baseline set. A build
from this branch needs the matching game values and catalogs before it can
serve as a complete replacement.
[Public game inputs](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/src/commit/0dac91083729db0aa52c84cfbc80f6ccf1e64abb/core/data/1.0.2.1)

## Obtain the catalog inputs

Read the candidate's catalog loader and packaging script to identify the
required filenames, row formats, and game version. The baseline uses 11
UTF-8 text tables listed in
[core/src/props.rs](../third-party/worldsmith/core/src/props.rs). WorldSmith's
public repository excludes the game-derived tables. Upstream's full release
puts the tables inside its core DLL and embeds that core in its Windows
loader for this baseline. The upstream packaging script takes an already
populated data directory as input. [Current upstream build documentation](https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI#building)

- Look for a previous run's `verified-catalogs\` or `catalogs\` and its sibling
  `catalog-SHA256SUMS.txt` under `<WORK_ROOT>`. The original run placed them
  in `larp-worldsmith-integration\catalog-review\` under its work directory.
  If the inputs are unavailable, use the recovery notes below. Confirm
  compatibility before reusing the tables for a newer release and disclose
  which tables were reused.
- For newer or changed tables, look for a data-only download from the
  official release or a reviewable upstream generation workflow for the
  user's game build. If the official release contains the tables only in
  its DLL, verify the release asset digest and recover the text with offline,
  read-only PE inspection. Trace the candidate's catalog reader to confirm
  each table's identity and format. Keep the downloaded executable material
  under `<WORK_ROOT>` and use only the recovered text as a build input.
- Validate the full filename set, UTF-8 content, row formats, and numeric
  fields against the receiving parsers. Record the source release or
  generation method and the SHA-256 of every table. Keep the actual tables
  out of the Git checkout and out of the play folder. If the candidate
  requires tables you cannot verify or recover, report the gap before
  replacing the existing complete installation.

### Recover the verified baseline when catalog files are unavailable

The source-built core for the baseline has SHA-256
`441d812f4ec56d1f3ca484cec0fbd1dc0c41bd234e8ef4c281cf7f896b5130d4`. Its
installed copy or an archived copy under `<WORK_ROOT>` can supply the tables.
For a DLL that matches this **whole-file hash**, read each raw file-offset
range below and write those bytes to the named file under `<WORK_ROOT>`.
The ranges are inside the read-only PE section from `0x1e9200` through
`0x53fa00` (exclusive). Verify each extracted SHA-256 before building.
Offsets are specific to this DLL.

| File | Hex file offset | Bytes | SHA-256 |
|---|---:|---:|---|
| `liveries.tsv` | `0x2974b2` | 101570 | `983b5a08d064e381bb3d9603f4e2adb71075d41393a4448704880dffd0bd41db` |
| `names.txt` | `0x3e24de` | 889320 | `49d1d561dc6651d12a9fc18cc3b70445f853e07218b9c76b3feccc016b92bf6a` |
| `names2.txt` | `0x2b4ed0` | 1234446 | `5f401dcde7ddeaeb5432992ddb142ccb48bc8990eb2f6517118cab04466e7bd2` |
| `ped-models.tsv` | `0x2495d6` | 271331 | `d47b6c338e65973a6291d532e61a4e8cab34c2361d0cc2814c1df4fe6d973a81` |
| `property-names.tsv` | `0x2b0174` | 1384 | `f5710e7a3dac40aed1d310b1e828bb8fd195aeb65caf14bea1b12c1edd2eebb5` |
| `props.txt` | `0x2b1384` | 1719 | `746736901dc28f0df4e039464ca62ae581c14dc8304e5b4e4d922dfd1e9241ec` |
| `unique-variants.tsv` | `0x29060b` | 28327 | `db6e584309a938dd2a5550b67db577bbf7f507c63296462c9d5c44e8bb9c048f` |
| `vehicle-names.txt` | `0x2b06dc` | 3240 | `ff8dd1fc8db062daad4d85660f71edfed3b5d3f53efd6fe3bb632fd25114a245` |
| `vehicle-presets.tsv` | `0x28b9b9` | 19538 | `594f7fa5d0c94b27f08bbb3a0042e4fa9618d39eab0d0e04f435ee691bdedb0b` |
| `vehicles.txt` | `0x2b1a3b` | 13461 | `c041cfe143607ee8377e0e9c750c8d51a33903aed5340bd9187869b5e74e1a10` |
| `weapon-models.txt` | `0x243418` | 25022 | `ca2bc85ace9e7a67e5902926fc85de0c4461945898fde80ed4be6a194f8875d8` |

The installed `ef4f3ca` build with whole-file SHA-256
`3384220a806e13d238c7371a7b05b3883e569a067da4af18c0cd8165c5ebb4aa`
has the same catalog lengths and hashes. For that DLL, add `0x200` to
each file offset listed above. Its read-only section runs from `0x1e9400`
through `0x53fc00` (exclusive).

The original source for those bytes was the former GitHub repository's
official `v2026.12.06` `worldsmith.dll` release asset with SHA-256
`22cf7837a63690cd15a98936a4f34e43f55d41f9a28ca60094a5812e5ca3777c`.
Its embedded core begins at outer file offset `0x3728a`. In that core the
catalog table is at RVA `0x277280`, with 11 records of six little-endian
`u64` fields. The fields are name pointer, name length, seed, decoded byte
count, chunk-index pointer, and chunk-index count. The indices are
little-endian `u16` entries into the chunk pointer and length table at
RVA `0x4ef740`. Map pointers through the core's PE headers. Concatenate the
chunks, rotate each byte right by its position modulo 8, then XOR each byte
with its predecessor in reverse order. Decode the final pass with the
64-bit state initialized to `seed XOR 0xc2b2ae3d27d4eb4f`. Per byte, XOR the
state with itself shifted left by 13, then with itself shifted right by 7,
XOR the byte with the low eight state bits, then XOR the state with itself
shifted left by 17. Truncate left shifts to 64 bits. Verify bounds, decoded
size, UTF-8, and every table hash above. A newer release needs its own
verified layout.

## Build and verify

Use the x64 MSVC Rust toolchain pinned by the parent `rust-toolchain.toml`,
currently `1.98.1-x86_64-pc-windows-msvc`, with Visual Studio C++ Build Tools
and a Windows SDK. Export the reviewed submodule commit to a fresh directory
under `<WORK_ROOT>`, leaving the submodule checkout clean. Run
`git apply --check` and `git apply` there with the reviewed integration patch.
Point `TEMP`, `TMP`, `TMPDIR`, `CARGO_TARGET_DIR`, and
`CARGO_BUILD_BUILD_DIR` under the run directory. Set `CARGO_HOME` to a Cargo
cache under `<WORK_ROOT>`. Reuse `<WORK_ROOT>\larp-build\cargo` if available.
Fetch pinned dependencies and verify the archives before the offline build.
Set `WORLDSMITH_DATA` to the absolute path of the verified catalog directory.

Run the following from the patched source snapshot. Confirm the pinned
toolchain and adapt the command if the reviewed build system has changed.

```powershell
rustup run 1.98.1-x86_64-pc-windows-msvc cargo build --release --locked --offline -p worldsmith-core --features embed --target x86_64-pc-windows-msvc
rustup run 1.98.1-x86_64-pc-windows-msvc cargo test --release --locked --offline -p worldsmith-core --features embed --target x86_64-pc-windows-msvc -- --test-threads=1
```

- Check the new DLL under `$env:CARGO_TARGET_DIR\x86_64-pc-windows-msvc\release\`.
  Verify it is x64, exports `ws_start`, resolves its expected Windows
  dependencies, and embeds every verified catalog. With the current patch
  each source table can be matched byte for byte inside the DLL's read-only
  section. Record the DLL and input hashes. Record the raw offsets for the
  new artifact or preserve a verified catalog backup for future builds.
- When available, run the source's game-image identification test with
  `WORLDSMITH_GAME_EXE` set to the configured game executable and again
  with Larp's matching prepared image under `<LARP_RUNTIME>\cache\images\`.
  These tests map the image as a resource. The known original executable's
  BLAKE3 is `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`.
- A WorldSmith-core-only update can keep the installed Larp and shader
  pair if the reviewed interface is compatible. If Larp integration code
  changes, run `.\build-larp.cmd -Destination '<WORK_ROOT>'` from
  `<LARP_REPO>` following the workspace guide. Verify the fresh shader set
  and deploy the executable with that set. An installed shader set that
  matches every output hash can serve as the matching set.
- Stage the DLL, upstream `LICENSE` and `NOTICE.md`, build information,
  and SHA-256 manifests under `<WORK_ROOT>`. Record the reviewed commit,
  patch hash, catalog provenance, dependency and toolchain details, test
  results, and any extra downloads or toolchain overrides. Retain the required
  attribution **worldsmith by worldsmithh** and the WorldSmith contributors
  (GPL-3.0-or-later). Banner and menu art are by **Cavs**.

## Install and report

When installation is requested, check that Larp has exited and back up the
files being replaced under `<WORK_ROOT>`. Install the verified DLL as
`<LARP_RUNTIME>\bin\worldsmith\worldsmith_core.dll` and verify the installed hash.
Keep existing WorldSmith settings, log, and outfit restoration records
beside the DLL. Keep Larp's own F10 preference and launcher settings. If
the older per-title WorldSmith directory exists, preserve its user files,
verify their copies beside the DLL, and archive the legacy folder under
`<WORK_ROOT>` after verification. A DLL-only update requires no such migration
on the current runtime.

Keep the game saves and storage together under `<LARP_RUNTIME>\data\7952987A\`.
Keep `settings.ini`, the configured `game-dir.txt`, and customized
`options.ini`, `bindings.ini`, or `controls.ini`. A WorldSmith-only update
can reuse the `shaders`, `pipelines`, `images`, and `dstorage` folders under
`<LARP_RUNTIME>\cache\`.
The next launch uses those existing caches. If Larp also changes, assess
each cache as described in the workspace guide. Keep runtime cleanup
separate from temporary build artifacts and backups under `<WORK_ROOT>`.

Report the source pin, what was reviewed, catalog origin and completeness,
build and test results, the installed paths and hashes, what to keep, and
any cleanup needed before launch. Report whether the game was launched.
Launch the game only when requested. Preserve these instructions and
refresh the documented source pin and catalog recovery information after
a verified update.
