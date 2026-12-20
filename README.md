<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Uninstall Windows apps and choose what to keep.</strong><br>
  Portable · Windows x64 · English and French · <a href="LICENSE">MIT</a> · <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <a href="https://github.com/Nagaraaa/Plume/releases/tag/v0.15.0"><strong>Download 0.15.0</strong></a> · <a href="https://nagaraaa.github.io/Plume/?lang=en"><strong>Try the browser demo</strong></a> · <a href="#build-on-windows">Build from source</a>
</p>

Plume runs the publisher’s uninstaller, then scans for leftover files, shortcuts and registry entries. Review each result, keep your preferences for a future reinstall and remove only what you select.

![Plume showing a selected cache folder and a folder with personal settings left unchecked](docs/images/en/direct-results.png)

## Run Plume

Download `Plume.exe` or extract the [portable ZIP](https://github.com/Nagaraaa/Plume/releases/download/v0.15.0/Plume-v0.15.0-windows-x64.zip). Run the EXE with your usual Windows account. Plume requires WebView2 and Windows PowerShell 5.1.

**0.15.0 is a preview without a Windows Authenticode signature.** In-app updates verify a signed manifest and the downloaded EXE. [Security and reporting](SECURITY.md)

1. Select an app, choose **Uninstall** and finish the publisher’s wizard.
2. Choose **Normal** or **Advanced**, then **Scan**. If Normal offers nothing to remove, choose **Run advanced scan**.
3. Review the files and registry entries, click **Remove selected** and confirm the paths.

**Recovery → Restore** brings back supported items removed by Plume. Restore history entries before reinstalling the app. Plume cannot undo the publisher’s uninstall. Folders removed with **Remove with Windows** go to the Recycle Bin. Leave locked items in place.

## Build on Windows

Install Node.js 24 with npm, stable Rust for MSVC, Visual C++ Build Tools and the Windows SDK. Run the following in PowerShell from the repository root.

```powershell
.\build.ps1
```

The script installs dependencies, runs tests and builds `src-tauri\target\release\plume.exe` by default.

[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Third-party notices](NOTICES.txt)
