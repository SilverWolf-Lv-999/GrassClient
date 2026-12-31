<h1 align="center">Grass Client</h1>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/commits/main/"><img alt="Last commit on main" src="https://img.shields.io/github/last-commit/SilverWolf-Lv-999/GrassClient/main?style=flat&amp;color=31966b"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/issues"><img alt="Open issues" src="https://img.shields.io/github/issues/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=478aca"></a>
  <a href="https://github.com/SilverWolf-Lv-999/GrassClient/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/SilverWolf-Lv-999/GrassClient?style=flat&amp;color=ce9128"></a>
  <a href="LICENSE"><img alt="Apache License 2.0" src="https://img.shields.io/badge/license-Apache--2.0-637080"></a>
</p>

Grass Client is a customizable desktop overlay for Windows. Use **ClickGUI** to choose what appears on your HUD, from a crosshair and live keyboard and mouse input to song lyrics and a clock.

<p align="center">
  <img src="images/clickgui-1.png" width="720" alt="ClickGUI showing the Render modules with Crosshair and Notification enabled">
</p>

## Set up your HUD

1. Launch `GrassClient.exe`. Press <kbd>Insert</kbd> to show or hide ClickGUI with the default key binding.
2. Open **Render** and switch on **Crosshair**, **Keystrokes** or **Mouse**. You can also search for a module by name across all categories.
3. Click the arrow next to a module to edit its settings. Select **Bind** and press a key to assign a shortcut. Press <kbd>Esc</kbd> to cancel or <kbd>Delete</kbd> to clear the binding.
4. Open **Theme** to adjust panel opacity, tilt and edge glow. Hide ClickGUI to see the HUD on your desktop.

| Lyrics settings | Desktop HUD |
| :---: | :---: |
| ![Lyrics color, size and timing controls](images/clickgui-2.png) | ![HUD with a clock, crosshair, input display and notifications](images/hud-1.png) |
| Adjust text color, size and timing. Toggle translation and glow. | See active modules in the top right and input in the bottom left. |

## Browser settings protection

Set your home page, startup pages and default search engine in the browser first. Close the browser to let it save those settings, then enable **Web → WebProtect**. Turn it off before making intentional changes. Each activation takes a fresh snapshot in memory. Protection stops when disabled or when Grass Client exits.

WebProtect watches the current user's Chrome, Edge, Brave and Chromium policy keys and existing `Default` and `Profile *` folders. For a portable browser, add its local profile folder containing `Preferences` under **Extra Chromium profiles** before enabling protection. Re-enable the module to discover newly created profiles. Its settings panel shows the number of profiles and repairs.

Changes to protected fields are reverted after Windows reports them, including manual edits. The browser may need a restart. This cannot block every write or repair pre-existing changes. Machine policies, extensions, browser databases and settings with changed integrity metadata are outside its scope. Check the browser if the panel reports a failed repair.

## Background mode and settings

**Profiles → Keep Running in Background** is on by default. Right-click the Grass Client tray icon to reopen ClickGUI or choose **Exit Grass Client** to quit.

Grass Client saves shortcuts, module settings and theme preferences to `%LOCALAPPDATA%\GrassClient\binds.ini`.

## Build from source

Grass Client uses Rust, Skia and Direct3D 12. On 64-bit Windows, install a Rust MSVC toolchain with Edition 2024 support, Visual Studio C++ Build Tools, the Windows SDK and LLVM. Make sure `llvm-rc` is on your `PATH` so the build script can compile the application icon.

Run these commands in PowerShell from the repository root.

```powershell
.\build.ps1
.\target\release\GrassClient.exe
```

With no arguments, [build.ps1](build.ps1) runs `cargo build --release`. To run the tests, use `.\build.ps1 test`.

## License

Grass Client is licensed under the [Apache License 2.0](LICENSE).
