<h1 align="center">Grass Client</h1>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
</p>

<p align="center">
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/commits/main/"><img alt="main 最近提交" src="https://img.shields.io/github/last-commit/SilverWolf-Lv-999/GrassClient/main?style=flat&amp;color=31966b"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/issues"><img alt="开放问题" src="https://img.shields.io/github/issues/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=478aca"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/stargazers"><img alt="GitHub 星标" src="https://img.shields.io/github/stars/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=ce9128"></a>
  <a href="LICENSE"><img alt="Apache License 2.0" src="https://img.shields.io/badge/license-Apache--2.0-637080"></a>
</p>

Grass Client 是一款可自定义的 Windows 桌面悬浮工具。通过 **ClickGUI** 控制面板，你可以选择在桌面 HUD 上显示准星、实时按键、鼠标点击、歌词和时钟。

<p align="center">
  <img src="images/clickgui-1.png" width="720" alt="ClickGUI 的 Render 页面，已开启准星和通知">
</p>

## 设置桌面 HUD

1. 启动 `GrassClient.exe`。默认按 <kbd>Insert</kbd> 可显示或隐藏 ClickGUI。
2. 打开 **Render**，开启 **Crosshair**（准星）、**Keystrokes**（按键显示）或 **Mouse**（鼠标点击显示）。也可以在顶部搜索框中跨分类查找模块。
3. 点击模块旁的箭头进入设置。选中 **Bind** 后按下要绑定的快捷键。按 <kbd>Esc</kbd> 取消本次操作，按 <kbd>Delete</kbd> 清除绑定。
4. 在 **Theme** 中调整面板透明度、倾斜效果和边缘发光。隐藏 ClickGUI 后即可查看桌面 HUD。

| 歌词设置 | 桌面 HUD |
| :---: | :---: |
| ![歌词颜色、字号和时间偏移设置](images/clickgui-2.png) | ![显示时钟、准星、按键和通知的 HUD](images/hud-1.png) |
| 调整歌词颜色、字号和时间偏移，开启或关闭翻译与发光效果。 | 右上角列出已启用的模块，左下角显示键盘和鼠标状态。 |

## 浏览器设置保护

先在浏览器里设置好主页、启动页和默认搜索引擎，关闭浏览器让设置写入磁盘，再开启 **Web → WebProtect**。每次开启都以当时的设置为准，快照只保存在内存中。手动修改前请先关闭保护。关闭模块或退出 Grass Client 后停止保护。

模块监听当前用户的 Edge、Chrome、Brave 和 Chromium 策略及已有的 `Default`、`Profile *` 配置目录。便携版浏览器可在 **Extra Chromium profiles** 里添加包含 `Preferences` 的本地配置目录。新建配置后需重新开启模块。详情页显示受监控的配置数量和恢复次数。

收到 Windows 变更通知后，模块会恢复受保护的字段，手动修改也可能被恢复。浏览器可能需要重启才能显示恢复结果。保护无法阻止每一次写入，也无法修复开启前的篡改。计算机级策略、扩展、浏览器数据库和完整性校验信息已变化的设置不在保护范围内。若详情页提示恢复失败，请检查浏览器设置。

## 后台运行与配置

**Profiles → Keep Running in Background** 默认开启。右键点击系统托盘中的 Grass Client 图标，可以重新打开 ClickGUI，也可以选择 **Exit Grass Client** 完全退出。

快捷键、模块设置和主题偏好会自动保存到 `%LOCALAPPDATA%\GrassClient\binds.ini`。

## 从源码构建

Grass Client 使用 Rust、Skia 和 Direct3D 12。在 64 位 Windows 上，安装支持 Edition 2024 的 Rust MSVC 工具链、Visual Studio C++ 生成工具、Windows SDK 和 LLVM。构建脚本会调用 `llvm-rc` 编译应用图标，请确保该命令在 `PATH` 中。

在仓库根目录打开 PowerShell，依次执行以下命令。

```powershell
.\build.ps1
.\target\release\GrassClient.exe
```

[build.ps1](build.ps1) 默认执行 `cargo build --release`。如需运行测试，执行 `.\build.ps1 test`。

## 许可证

Grass Client 采用 [Apache License 2.0](LICENSE) 许可证。
