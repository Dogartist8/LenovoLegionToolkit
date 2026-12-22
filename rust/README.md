# Rust port of Lenovo Legion Toolkit

The toolkit is being rewritten in Rust here, in stages. The C# app in the rest of the repository
stays the complete version until this one has caught up.

| Path | Contents |
| --- | --- |
| `crates/llt-core` | Hardware access: WMI, Lenovo energy driver, RGB keyboard |
| `crates/llt-cli` | `llt-rs.exe`, command line |
| `crates/llt-gui` | `llt-gui.exe`, desktop app |
| `L5P-Keyboard-RGB` | [4JX/L5P-Keyboard-RGB](https://github.com/4JX/L5P-Keyboard-RGB) (GPL-3.0), imported unmodified; the original effects app, and the key input used by `llt-core` |

## Build

Needs [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
cd rust
cargo build --release
```

`L5P-Keyboard-RGB` is a separate workspace and also needs vcpkg and LLVM; follow its README. Put its
`legion-kb-rgb.exe` next to `llt-gui.exe`, or leave it in its `target/release` folder when running
from this source tree. GitHub Actions builds all three programs.

Most controls need administrator rights; the GUI offers to restart with them.

To work on the interface without touching the hardware, run a debug build with sample data:

```powershell
$env:LLT_DEMO = "dark"; cargo run -p llt-gui
```

Use `light` for the light theme. Without it, the app follows the Windows setting.

## Installer

Needs [Inno Setup 6](https://jrsoftware.org/isinfo.php). Put `llt-gui.exe`, `llt-rs.exe` and
`legion-kb-rgb.exe` in one folder, then run from `rust`:

```powershell
ISCC /DAppVersion=0.1.0 /DSourceDir=C:\path\to\folder installer.iss
```

Build the programs with `RUSTFLAGS=-Ctarget-feature=+crt-static` so they do not need the Visual C++
runtime. The setup program is written to the same folder. It installs beside the C# app.

## Keyboard lighting

- The Keyboard tab has any number of named presets, each with one of 15 effects. The keyboard plays
  Static, Breath, Smooth and Wave itself. The app plays the rest while it is open; they are ported
  from L5P-Keyboard-RGB (`effects.rs`, `player.rs`).
- Custom effects are lists of steps, edited in the app. Profiles, custom effects and `settings.json`
  from L5P-Keyboard-RGB can be opened, and presets can be saved in its format (`l5p.rs`).
- Brightness is a percentage. The keyboard only has a low and a high level, so the app picks one and
  darkens the colors for everything in between. Low is assumed to be half of high.
- "Match the power button" replaces the zone colors with the color of the power mode, also after
  Fn+Q. It needs administrator rights and only works while the app is open.
- Presets are in `%LOCALAPPDATA%\LenovoLegionToolkit\keyboard_presets.json`. The list starts with a
  copy of the C# app's four presets; later changes are not shared between the apps.

## Status

Ported: power mode, battery mode, night charge, always on USB, instant boot, flip to start
(capability-based models), display overdrive, Fn lock, Windows key, ports backlight, 4-zone RGB
presets and effects, temperatures, fan speeds, battery details.

Limited:

- GPU working mode is read-only.
- Custom power mode is shown but cannot be selected or left, because its presets and GPU power
  limits are not ported.
- Changing the power mode does not change the Windows power mode or plan. The C# app does this if
  it is running.

Not ported: custom mode presets and fan curves, GPU overclocking, Spectrum and white keyboards,
panel logo, touchpad lock, display settings (refresh rate, resolution, HDR), microphone and speaker,
automation, macros, on-screen display, notifications, special keys, tray icon, driver downloads,
app updates, Vantage disabling, translations.

## Updating L5P-Keyboard-RGB

`update-keyboard-rgb.yml` checks upstream every Monday and opens a pull request when there is a new
version that builds. Merge it with a merge commit, not squash. It only runs once it is on the default
branch, with Actions enabled and "Allow GitHub Actions to create and approve pull requests" turned
on in the repository settings.

To update by hand, from Git Bash with a clean working tree:

```sh
bash rust/update-keyboard-rgb.sh
```
