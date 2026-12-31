<h1 align="center">GrassClient</h1>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
</p>

<p align="center">
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/commits/main/"><img alt="main 最近提交" src="https://img.shields.io/github/last-commit/SilverWolf-Lv-999/GrassClient/main?style=flat&amp;color=31966b"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/issues"><img alt="开放问题" src="https://img.shields.io/github/issues/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=478aca"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/stargazers"><img alt="GitHub 星标" src="https://img.shields.io/github/stars/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=ce9128"></a>
  <a href="LICENSE"><img alt="Apache License 2.0" src="https://img.shields.io/badge/license-Apache--2.0-637080"></a>
</p>

<p align="center">GrassClient 是一款 Windows 工具箱，界面设计灵感来自 Minecraft 黑客端。</p>

<p align="center">
  <img src="images/clickgui-1.png" width="720" alt="GrassClient 界面">
</p>

<p align="center">
  <img src="images/clickgui-2.png" width="45%" alt="面板细节">
  <img src="images/hud-1.png" width="45%" alt="桌面预览">
</p>

<p align="center">GrassClient 使用 Rust 开发，GUI 由 <strong>Skia</strong> 绘制，采用 <strong>Direct3D 12</strong> 作为渲染后端。</p>

## 从源码构建

在 64 位 Windows 上，安装支持 Edition 2024 的 Rust MSVC 工具链、Visual Studio C++ 生成工具、Windows SDK 和 LLVM。构建脚本会调用 `llvm-rc` 编译应用图标，请确保该命令在 `PATH` 中。

在仓库根目录打开 PowerShell，依次执行以下命令。

```powershell
.\build.ps1
.\target\release\GrassClient.exe
```

[build.ps1](build.ps1) 默认执行 `cargo build --release`。如需运行测试，执行 `.\build.ps1 test`。

## 图标来源

GrassClient 使用的图标来自 Nieobie 的 [Game-Icon-Pack](https://github.com/Nieobie/Game-Icon-Pack) 仓库。欢迎访问[作者的 Bilibili 主页](https://space.bilibili.com/3493118095657529)。

## 许可证

GrassClient 采用 [Apache License 2.0](LICENSE) 许可证。
