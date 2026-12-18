# Updating Kerosene in Larp

Kerosene by ACDevkit is a trainer for GTA VI Xbox Series 1.0.2.1 story mode.
Enable **F10 → Gameplay → Kerosene mod menu** and restart Larp. The switch
is off by default and is saved as `kerosene` in the runtime's `settings.ini`.
In story mode press **F4**, or hold **RB** and tap **D-pad right**, to open
and close the trainer. The controller chord for WorldSmith is RB + D-pad left.

## Review the next version

Follow the [workspace guide](../AGENTS.md). Use `R:\` for review clones, build
output and backups. Check Larp's branch, remotes, and worktree before editing.
The current reviewed source pins are below. Kerosene's commit is also recorded by the
`third-party/kerosene` submodule.

| Source | Commit | Tree |
|---|---|---|
| [Kerosene v0.13.5-alpha](https://github.com/ACDevkit/Kerosene/releases/tag/v0.13.5-alpha) | `82374acb6b520dece58300832f698b4c13b481c9` | `8269b60d8072086c8ee44c2ee88819608119ac9f` |
| [ViceHook v0.15.0 (larp-support)](https://github.com/ACDevkit/vicehook/tree/kerosene-vicehook-0.15.0) | `bed5c23f0f6811815ebeaadcea11ee43540df1da` | `df26adcd2e58416cf3041d84e51a93d923599c94` |
| [MinHook v1.3.3](https://github.com/TsudaKageyu/minhook/tree/v1.3.3) | `9fbd087432700d73fc571118d6a9697a36443d88` | `d9f995c2ac605378a3a3e379f8cbb6e4ec7c25af` |

- Fetch the candidate and the previous pin into each review clone. Record
  `git rev-parse <candidate>^{tree}`, find the merge base with the previous
  pin, and read the history and diff between the trees. Confirm title version,
  ViceHook's export ABI, required assets, and MinHook's dependency pin.
- Trace Kerosene from `src/main.cpp` and ViceHook from `src/core.cpp` into their
  callers. Inspect native dispatch and hooks, foreground input, DLL resolution,
  settings and log writes, and potential file access, subprocesses, registry
  changes, downloads, outbound data, and persistence. Audit the SDK headers,
  generated catalogs, packaged assets, build scripts, and anything that gains
  execution during a build or at runtime. Stop before building if any required
  payload or sensitive access remains unexplained.
- Review the patches for [Kerosene](../tools/kerosene-larp.patch) and
  [ViceHook](../tools/vicehook-larp.patch) against the candidate. Their build
  uses Larp's identified, mapped title and loads one ASI by path. ViceHook
  binds the game's native handlers and runs trainer fibers on the script
  thread. The overlay and input reader use the game window, the system XInput
  DLL, and SDL3's existing controller reads. Native camera, body-shape,
  inventory transaction, and weather-fix hooks are game-build-specific.
  Kerosene reads vehicle preview textures from the game's `ttdb_ui.ttpf`
  store, guards text input key messages while a text box is open, and writes
  settings and logs alongside its shipped data. Generic mod loading defaults to
  disabled.
- Keep the standalone XInput proxy, automatic ASI and addon loading, hot
  reload, ViceHook console, WinHTTP update checks, `kerosene.gg` Workshop
  downloads, Wine registry helpers, and Kerosene diagnostic command files out of
  the Larp build. The native build uses Larp's existing controller path via
  ViceHook, excludes ViceHook's raw HID reader (`hidpad.cpp`), low-level mouse
  hook (`WH_MOUSE_LL`), DXGI Present hook (`present.cpp`), and Kerosene's raw
  HID reader and GameInput import and vtable hooks, and keeps `cameraPadKept()`
  false so Spooner and Freecam follow the game camera cleanly. ViceHook's audio
  decoder (`audio.cpp` for theme menu sounds) and Kerosene's Theme Studio
  folder-open helper (`studio.cpp`) resolve system DLLs with
  `LOAD_LIBRARY_SEARCH_SYSTEM32`. Keep the third-party notices, including the
  Body Shape credit to KLVS and Z-ROX. Treat any update to the scope of native
  execution as a fresh review.

## Build and verify

Use the x64 Visual Studio C++ Build Tools, MSVC and the Windows SDK. Work from
an x64 Native Tools Command Prompt, then start PowerShell. Use fresh source
checkouts at the exact reviewed commits under `R:\`. Apply the patches only in
those checkouts. For example, with the three source folders named `kerosene`,
`vicehook` and `minhook` under `R:\kerosene-review`, run from the Larp checkout.

```powershell
$review = 'R:\kerosene-review'
$repo = (Get-Location).Path
$env:TEMP = $review
$env:TMP = $review
$env:TMPDIR = $review
foreach ($name in 'kerosene', 'vicehook') {
    $source = Join-Path $review $name
    $patch = Join-Path $repo "tools\$name-larp.patch"
    git -C $source apply --check $patch
    if ($LASTEXITCODE) { throw "Patch check failed for $name" }
    git -C $source apply $patch
    if ($LASTEXITCODE) { throw "Patch failed for $name" }
    git -C $source diff --check
    if ($LASTEXITCODE) { throw "Diff check failed for $name" }
}
.\tools\build-kerosene.ps1 -KeroseneSource "$review\kerosene" `
    -ViceHookSource "$review\vicehook" -MinHookSource "$review\minhook" `
    -WorkDirectory "$review\build"
```

The script compiles MinHook from the pinned source and links it into
`larp_kerosene_hook.dll`. It links Kerosene against the import library from
that exact build. It stages both modules, data, licenses, `build-info.txt`,
and `SHA256SUMS.txt` under the work directory's `output` folder. This process
uses the compiler and local source inputs and has no download step.

Inspect the x64 machine headers, imports and exports with `dumpbin`. Confirm
that the hook exports `vh_start_larp` (plus `keyToText`,
`createTextureFromPixels`, `setTexturePixels`, and the overlay/audio exports
Kerosene uses), that the ASI imports `larp_kerosene_hook.dll`, and that both
modules have only the expected system imports (and no `winhttp.dll` or
`advapi32.dll`). Verify the SHA-256 manifest and data files. Update the submodule
and the guide to the exact reviewed sources and record the change in
[CHANGELOG.md](../CHANGELOG.md).
If the Larp integration changed, build Larp via
`.\build-larp.cmd -SkipRuntime -Destination 'R:\'` and verify its executable and replacement
shader set. Run relevant tests and record whether a game run was performed.

## Install

With Larp closed, back up files being replaced under `R:\` and install the
staged files in `<runtime>\bin\mods\kerosene\`. Keep user-created settings,
presets, and outfits under its `Kerosene\` data directory. Replace the ASI
and its hook DLL as a pair and verify the installed hashes. When the Larp
binary changes, install it with the matching `shader-replace\` set. Its
build information and hashes identify the set. The ViceHook startup log,
if produced, is `bin\mods\kerosene\ViceHook.log`.

Keep `data\7952987A\saves` and `data\7952987A\storage` together, along with
the runtime's `settings.ini`. A Kerosene-only update can reuse all existing Larp caches.
Assess shader, pipeline, prepared-image and DirectStorage caches if Larp
changed in the same update. Report what to replace, keep or clear before
launch, separately from any cleanup of temporary artifacts under `R:\`.
Launch the game only when requested.
