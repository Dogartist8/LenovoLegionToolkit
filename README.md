<div align="center">
  <img height="128" src="assets/logo.png" alt="Lenovo Legion Toolkit Logo">
  

<p align="center">
  <b>🦀 Rust app</b> &nbsp;&nbsp;|&nbsp;&nbsp; <a href="docs/csharp-app.md">Original C# app</a> &nbsp;&nbsp;|&nbsp;&nbsp; <a href="docs/linux.md">🐧 Linux</a>
</p>

## 🚨 Project Status Notice

> [!IMPORTANT]
> - This project is actively developed by me **Dogartist8**
> - Source repository [LenovoLegionToolkit-Team/LenovoLegionToolkit]([https://github.com/LenovoLegionToolkit-Team/LenovoLegionToolkit]) is archived
> - Not officially affiliated with Lenovo or the LenovoLegionToolkit-Team



# Lenovo Legion Toolkit (Rust)

Lenovo Legion Toolkit (LLT) is a Windows desktop utility for Lenovo gaming laptops that replaces Lenovo Vantage / Legion Zone / Legion Space. This is the Rust version, and it is now the main version of the project.

The toolkit is being rewritten in Rust in stages. Until the Rust app has caught up, the [original C# app](docs/csharp-app.md) is still the more complete one.

## Disclaimer

**The tool comes with no warranty. Use at your own risk.**

## Download

[![Download](https://img.shields.io/badge/Download-Rust%20preview%200.1.0-success?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/Dogartist8/LenovoLegionToolkit/releases/tag/rust-v0.1.0)

- **To install:** download and run `LenovoLegionToolkit-rust-v0.1.0-setup.exe`. It installs next to the original app and can be removed from Windows Settings. Windows may warn that it is unsigned.
- **Without installing:** download the zip, extract it and run `llt-gui.exe`. `llt-rs.exe` is the command line.

Most controls need administrator rights; the app offers to restart with them.

## What works

**Ported:** power mode, battery mode, night charge, always on USB, instant boot, flip to start (capability-based models), display overdrive, Fn lock, Windows key, ports backlight, 4-zone RGB presets and effects, temperatures, fan speeds, battery details.

**Limited:**

- GPU working mode is read-only.
- Custom power mode is shown but cannot be selected or left, because its presets and GPU power limits are not ported.
- Changing the power mode does not change the Windows power mode or plan. The C# app does this if it is running.

**Not ported yet:** custom mode presets and fan curves, GPU overclocking, Spectrum and white keyboards, panel logo, touchpad lock, display settings (refresh rate, resolution, HDR), microphone and speaker, automation, macros, on-screen display, notifications, special keys, tray icon, driver downloads, app updates, Vantage disabling, translations.

## Keyboard lighting

The Keyboard tab has any number of named presets, each with one of 15 effects, ported from [L5P-Keyboard-RGB](https://github.com/4JX/L5P-Keyboard-RGB) by 4JX (GPL-3.0). Custom effects, profiles and settings from L5P-Keyboard-RGB can be opened, and brightness is set as a percentage.

## Build from source

The Rust code is in the [`rust`](rust) folder. See [rust/README.md](rust/README.md) for build and installer steps.

## Contribution

Pull Requests are welcome, but make sure to check out [CONTRIBUTING.md](CONTRIBUTING.md) first!
