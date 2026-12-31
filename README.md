<h1 align="center">GrassClient</h1>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/commits/main/"><img alt="Last commit on main" src="https://img.shields.io/github/last-commit/SilverWolf-Lv-999/GrassClient/main?style=flat&amp;color=31966b"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/issues"><img alt="Open issues" src="https://img.shields.io/github/issues/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=478aca"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=ce9128"></a>
  <a href="LICENSE"><img alt="Apache License 2.0" src="https://img.shields.io/badge/license-Apache--2.0-637080"></a>
</p>

<p align="center">GrassClient is a Windows toolbox inspired by the visual style of Minecraft hacked clients.</p>

<p align="center">
  <img src="images/clickgui-1.png" width="720" alt="GrassClient interface">
</p>

<p align="center">
  <img src="images/clickgui-2.png" width="45%" alt="Panel detail">
  <img src="images/hud-1.png" width="45%" alt="Desktop preview">
</p>

<p align="center">Written in Rust, GrassClient draws its GUI with <strong>Skia</strong> using the <strong>Direct3D 12</strong> backend.</p>

## Build from source

On 64-bit Windows, install a Rust MSVC toolchain with Edition 2024 support, Visual Studio C++ Build Tools, the Windows SDK and LLVM. Make sure `llvm-rc` is on your `PATH` so the build script can compile the application icon.

Run these commands in PowerShell from the repository root.

```powershell
.\build.ps1
.\target\release\GrassClient.exe
```

With no arguments, [build.ps1](build.ps1) runs `cargo build --release`. To run the tests, use `.\build.ps1 test`.

## Icon credits

GrassClient uses icons from [Game-Icon-Pack](https://github.com/Nieobie/Game-Icon-Pack) by [Nieobie](https://space.bilibili.com/3493118095657529) (Bilibili).

## License

GrassClient is licensed under the [Apache License 2.0](LICENSE).
