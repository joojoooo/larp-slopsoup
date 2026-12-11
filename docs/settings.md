# Larp settings

Open `start.cmd` to play. On first launch, Larp asks for the folder containing
`game_scarlett_master.exe` and your preferred console mode. It saves both in the
runtime's `settings.ini` and uses them on later launches.

- **F10 → Startup → Launch & paths → Console mode** switches between Series S
  and Series X after restart. You can also edit `console = series-s` or
  `console = series-x` under `[launch]`.
- **F10 → General → Reset settings to defaults** clears the saved game folder,
  console mode, bindings, and options after confirmation. The next launch asks
  for the game folder and console again. Saves and caches stay on disk.
- The F10 pages describe each setting and indicate when it takes effect.
  Settings under **Startup** take effect after restart. Edit the keyboard
  sections of the same file to customize [bindings](controls-and-input.md).

Each Larp process reads and parses its settings file when it starts. During
play, settings and bindings use the cached configuration. F10 writes changes
to disk and merges external edits if the file changed while the game was open.

## Editing the file

`[launch]` holds the game folder, console mode, streaming budget, and other
startup options tied to launching the title. `[startup]` holds runtime options
such as `preload_threads`. The usual F10 pages save their options in sections
such as `[graphics]` and `[gameplay]`. Omit a setting or choose **Default** to
use Larp's default. Startup switches accept `on` and `off`.

The standard runtime starts with these defaults. Each row gives the setting
name in F10 and its key in the file.

| F10 | INI key | Default |
|---|---|---|
| Graphics → Frame-rate cap | `[graphics] frame_rate` | 60 FPS |
| Startup → Launch & paths → Show intro | `[launch] show_intro` | Off. `start.cmd` skips to the title menu. |
| Startup → Launch & paths → Disable generic mods | `[startup] no_mods` | On. Automatic DLL and ASI loading from the generic mod folders is disabled. |
| Startup → Launch & paths → Streaming budget (MB) | `[launch] stream_budget` | The selected console's budget |
| Startup → Launch & paths → Cache folder / Save and data folder | `[startup] cache_dir` / `data_dir` | `cache\` and `data\` next to `settings.ini` |
| Startup → Launch & paths → SDK folders | `[startup] dlss_path`, `fsr_path`, `xess_path` | `bin/dlss`, `bin/fsr`, and `bin/xess` when present. XeSS falls back to `bin`. |
| Startup → Shaders → Shader wave width | `[launch] wave_lanes` | Automatic |
| Controls → Darner mouse | `[controls] darner_mouse` | Off |
| Startup → Display → FSR frame generation version | `[launch] fsr_fg_version` | Automatic |
| Startup → Diagnostics → GPU crash breadcrumbs | `[launch] gpu_debug` | Off |

The [startup catalogue](../crates/larp-core/src/startup-settings.txt) lists the
keys, valid inputs, and descriptions behind the Startup page.

## Command line

| Command | Purpose |
|---|---|
| `larp.exe play` | Starts the game with the saved game folder and console mode. |
| `larp.exe play --setup-only` | Saves first-run choices and exits. |
| `larp.exe run "<game-exe>" --execute` | Starts a specific executable using the same settings. |
| `larp.exe config` | Prints the configured directories. |
| `larp.exe zip-logs` | Bundles logs, crash reports, and settings. Configured paths are redacted from the INI copy. |
| `larp.exe nv-profile` | Shows the optional NVIDIA driver shader heap profile. |

Commands use the runtime's `settings.ini` by default. Pass `--settings <file>`
to select a settings file for a separate test run.
