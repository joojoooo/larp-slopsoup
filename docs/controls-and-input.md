# Controls, Mouse & Keyboard, DualSense & Trainer Guide

## Hotkeys

| Shortcut | Action |
|---|---|
| `F6` | Release or recapture the mouse when Darner mouse and keyboard is enabled. You can also click back into the game to recapture it. |
| `[` / `]` | Lower or raise Darner mouse sensitivity during this session. Each press divides or multiplies it by 1.15. |
| `F7` | Toggle first-person view on foot and while driving in the standard build. Requires game build **1.0.2.1**. The same setting is in **F10 → Gameplay → First-person view**. |
| `F9` | Cycle through the detailed performance overlay, FPS only, and hidden. Both visible modes show title FPS and, during frame generation, the measured presentation rate in parentheses. |
| `F10` | Open or close Larp's settings menu. Opening it releases the mouse. |
| `Alt+Enter` | Switch between borderless fullscreen and the previous windowed layout. |
| `Alt+Tab` | Switch away from the game and release the mouse. |
| `Alt+F4` | Close the game window. |

Enable the Darner mouse shortcuts under **F10 → Controls → Mouse and keyboard (Darner)**.
`LARP_MNK=1` enables the mode at startup and locks the menu setting. Mouse capture and the
sensitivity shortcuts require Darner's native mouse camera.

### F10 settings menu

On an Xbox controller, press **View + Menu** (Back + Start on older pads) or
**LB + RB + View** to open or close the menu. On PlayStation, use **Create/Share + Options**
or **L1 + R1 + Create/Share**. With native PlayStation HID input, a touchpad click can also serve as View.

**General → Performance overlay (F9)** cycles through detailed stats, FPS only, and hidden.
Select it and press **A**, **Cross**, or **Enter**. Output, frame pacing, and upscaling
settings are in **Graphics**. Set **Graphics → Vignette** to **Off** to remove the
post-processing vignette and screen gradient immediately on game build 1.0.2.1.
**Gameplay → Depth of field** defaults to Off and takes effect on restart.
**Experimental → Legacy shader multiply** also takes effect on restart.
Larp saves these preferences in the title's `settings.ini`.

Use **F10 → Gameplay → Weather fix** to recover stuck weather on game build 1.0.2.1.
It defaults to Off. Switch it On and restart Larp to let the weather follow its normal
schedule and the seasons follow the story. Subsequent saves can retain the new season.


| Action | Keyboard | Controller |
|---|---|---|
| Move between settings | `Up` / `Down` | D-pad or left stick up/down |
| Previous page | `Left` or `Page Up` | D-pad or left stick left, or `LB` / `L1` |
| Next page | `Right`, `Tab`, or `Page Down` | D-pad or left stick right, or `RB` / `R1` |
| Open a setting, apply a value, or activate a button | `Enter` | `A` / `Cross` |
| Cycle values while editing | Any arrow key | D-pad or left stick |
| Cancel an edit or close the menu | `Esc` | `B` / `Circle` |

### Diagnostics builds

| Shortcut | Action |
|---|---|
| `F7` | Request a frame capture with render targets. Set `LARP_CAPTURE` to the output folder. Use the F10 **First-person view** setting to change the camera in a diagnostics build. |
| `F8` | Start or stop continuous GPU pass recording when `LARP_RECORD` is set to a valid shader hash or list of hashes. |

---

## 1. Mouse & Keyboard (`LARP_CONTROLS=auto|mnk|pad`)

Stock `larp` only supported keyboard-as-gamepad buttons with no mouse input. Our **Enhanced Fork (v2+)** adds Raw Input (`WM_INPUT`) mouse camera look, mouse triggers, scroll-wheel cycling, PC keyboard key-cap prompts, and customizable `controls.ini` keybinds.

### Capturing & Releasing the Mouse
- **Capture mouse:** Wait for startup shader compilation to finish, then **left-click inside the game window** (when no controller is active, or anytime when `LARP_CONTROLS=mnk`).
- **Release mouse:** Press **`F10`** (opens the settings overlay) or **`Alt+Tab`** out of the window.

### Default Built-in Keyboard & Mouse Bindings

| Action | Default Key / Mouse Button | Xbox Equivalent |
|---|---|---|
| **Move / Steer** | `W` `A` `S` `D` | Left Stick |
| **Camera Look / Aim** | **Mouse Movement** *(or `I` `J` `K` `L` by default; rebindable in F10)* | Right Stick |
| **Shoot / Accelerate (Gas)** | **Left Mouse Button** *(or `X`)* | Right Trigger (`RT`) |
| **Aim / Brake / Reverse** | **Right Mouse Button** *(or `Z`)* | Left Trigger (`LT`) |
| **Sprint** | `Shift` | `A` |
| **Confirm / Accept** | `Enter` | `A` |
| **Jump / Handbrake** | `Space` | `X` |
| **Reload / Cancel / Back** | `R` / `Backspace` | `B` |
| **Enter / Exit Vehicle** | `F` | `Y` |
| **Interact / Context** | `E` | D-Pad Right |
| **Weapon Wheel** | `Tab` / **Mouse Side Button 4** | Left Bumper (`LB`) |
| **Take Cover** | `Q` / **Mouse Side Button 5** | Right Bumper (`RB`) |
| **Cycle Weapons / D-Pad Left-Right** | **Mouse Scroll Wheel** | D-Pad Left / Right |
| **Crouch / Stealth** | `Ctrl` | Left Stick Click (`L3`) |
| **Look Behind** | `C` / **Middle Mouse Click** | Right Stick Click (`R3`) |
| **Phone / D-Pad** | `1` `2` `3` `4` *(or Arrow Keys)* | D-Pad Up / Down / Left / Right |
| **Camera Mode / View** | `V` | View / Select |
| **Pause / Map** | `Esc` / `P` / `M` | Menu / Start |

Darner mode uses `bindings.ini` in the runtime folder next to `series-x.cmd`, or in `bin/`,
with `LARP_MNK_BINDINGS` as an explicit path override. While driving, the forward and backward
movement bindings control throttle and brake.

### Customizing Keybinds & Sensitivity (`controls.ini`)
`controls.ini` is **optional** (defaults work automatically without creating it). To customize bindings or sensitivity:
1. Copy [`docs/controls.example.ini`](controls.example.ini) into your main **`Larp\`** folder and rename it to **`controls.ini`** (next to `options.ini`).
2. Edit any key or sensitivity value and restart the game. The four right-stick directions can also be changed live in **F10 → Controls**. Choose Default to use the bindings file.

With Darner mouse and keyboard active, hold **Alt** while the game has captured the mouse to move
the right stick around its full circle. The stick stays where you move it until you release Alt.
While holding Alt in the driver's seat, **W** and **S** operate the left stick.

### Showing PC Key-Cap Button Prompts In-Game
To replace in-game Xbox controller icons with PC Keyboard key caps, set in `Larp\bin\launch.ps1`:
```powershell
$env:LARP_PROMPTS = 'keys'
```

---

## 2. PlayStation DualSense / DualSense Edge / DualShock 4

Enhanced `larp.exe` includes **native HID support** over **both USB and Bluetooth** — no third-party remappers needed!

1. **Close DS4Windows and Steam completely** before launching! Both tools intercept or create virtual Xbox controllers that conflict with native HID polling.
2. Connect your DualSense or DualShock 4 via USB or Bluetooth and launch `series-s.cmd` or `series-x.cmd`.
3. **PlayStation Prompts** (`Cross`, `Circle`, `Square`, `Triangle`, `L1`–`R2`, `Touchpad`) activate **automatically** when `LARP_PROMPTS=auto` detects a PlayStation controller.
4. **Adaptive Triggers** (`LARP_DS_TRIGGERS=1`) are enabled by default in `launch.ps1`.
5. **Optional Customization** (in `Larp\bin\launch.ps1`):
   - `$env:LARP_DS_LIGHTBAR = 'FF0080'` (hex RGB color, or `'off'` to turn off the LED bar)
   - `$env:LARP_DS_TRIGGER_RUMBLE = '1'` (mirrors game rumble motors onto adaptive triggers)
   - `$env:LARP_PROMPTS = 'xbox'` (if you prefer Xbox ABXY icons on a PlayStation pad)

---

## 3. Native `mods\` Loader & Trainers (WorldSmith / Z-ROX / Kerosene)

Enhanced `larp.exe` loads `.dll` and `.asi` mods natively at startup — no `xinput1_4.dll` proxy needed:

1. Create a **`mods`** folder inside your `Larp\` folder (`Larp\mods\`).
2. Drop your trainer `.dll` or `.asi` into `Larp\mods\`.
3. **Z-ROX Controller Hold (`LARP_TRAINER=1`):** When `LARP_TRAINER=1` is set, `larp.exe` maps the shared Z-ROX memory page (`0x5A52_4F58_0000`) so navigating the Z-ROX menu on a gamepad pauses D-Pad / A / B / LB / RB inputs in-game automatically.
4. Set `$env:LARP_NO_MODS = '1'` to skip automatic loading from the `mods` folders.

### WorldSmith in Larp settings

The optional WorldSmith integration supports the GTA VI Xbox Series 1.0.2.1
story-mode build. Press **View + Menu** on an Xbox controller or **F10** on a
keyboard to open Larp settings. Under **Gameplay → WorldSmith mod menu**, choose
**On**, then restart Larp. Choose **Off** and restart to disable it. The setting
is off by default and lives in the title's `settings.ini`. Close WorldSmith
before navigating Larp settings.

#### WorldSmith controls

In story mode, hold **RB** and tap **D-pad left** to open WorldSmith in
controller mode. Repeat the shortcut from any page to close it. WorldSmith
reads Xbox controllers through XInput.

| Action | Xbox controller | Keyboard |
|---|---|---|
| Open or close WorldSmith | Hold `RB` and tap D-pad left | `F8` |
| Move the selection | D-pad up/down. Hold to scroll. | Arrow up/down |
| Open a submenu, run an action, or toggle a feature | `A` or D-pad right | `Enter` or arrow right |
| Change a slider | D-pad left/right | Arrow left/right |
| Go back | `B` or D-pad left. `B` closes the menu at the top level. | `Backspace` or arrow left |
| Open search | `Y` | `Tab` |

Use the controller to browse and activate menu items. Search text is entered
with a keyboard. If you opened WorldSmith with **F8**, use **RB + D-pad left**
to hand menu navigation to the controller.

Larp loads `bin/worldsmith/worldsmith_core.dll` directly. The DLL contains all
11 catalogs, and WorldSmith stores its settings, logs, and other runtime files
beside the DLL in `bin/worldsmith/`. Larp stores the on/off preference in its
own `settings.ini`. The automatic `mods` loader can stay disabled.

To reproduce the core DLL build, initialize the pinned
[`third-party/worldsmith`](../third-party/worldsmith) submodule and export its
source to a fresh directory on `R:\`. Apply
[`tools/worldsmith-larp.patch`](../tools/worldsmith-larp.patch) there with
`git apply`. The patch limits WorldSmith's XInput lookup to System32, removes
the upstream loader's unload menu entry, and makes embedded builds read catalogs
from the DLL. From that directory, set `WORLDSMITH_DATA` to the verified catalog
source directory on `R:\`. Point `CARGO_TARGET_DIR` and your temporary directory
variables at `R:\`, then build with the workspace's pinned Windows toolchain.

```powershell
rustup run 1.98.1-x86_64-pc-windows-msvc cargo build --release --locked -p worldsmith-core --features embed --target x86_64-pc-windows-msvc
```

Copy the resulting `worldsmith_core.dll` into `bin/worldsmith/` next to the
upstream `NOTICE.md` and `LICENSE`. Keep your WorldSmith settings and other
runtime files in that folder when updating the DLL. The public source checkout
excludes the game-derived catalog inputs.

**worldsmith by worldsmithh** and the WorldSmith contributors
(GPL-3.0-or-later). Banner and menu art by **Cavs**. [Upstream notice](https://github.com/worldsmithh/WorldSmithTrainerVI/blob/994e3f07716ba1d6e956091bc7924fbbd9152bb0/NOTICE.md)
