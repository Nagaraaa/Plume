<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Uninstall Windows apps and choose what to keep.</strong><br>
  Windows x64 · Portable · <a href="LICENSE">Open source (MIT)</a> · <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <a href="https://github.com/Nagaraaa/Plume/releases/download/v0.15.0/Plume.exe"><strong>Download Plume.exe</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases/download/v0.15.0/Plume-v0.15.0-windows-x64.zip">Portable ZIP</a> · <a href="https://nagaraaa.github.io/Plume/?lang=en">Try the demo</a> · <a href="#build-on-windows">Build from source</a>
</p>

After the publisher’s uninstaller finishes, Plume can scan for leftover files, shortcuts and registry entries. Review them in one list, clear the cache and keep your settings for a future reinstall.

![Plume in dark mode with the Boreal Notes cache selected and both settings entries unchecked](docs/images/en/direct-results.png)

## Get started

Run `Plume.exe` directly or extract the ZIP first. Plume requires WebView2 and Windows PowerShell 5.1.

1. Select one or more apps, click **Uninstall** and follow the publisher’s instructions.
2. Choose **Normal** or **Advanced**, then **Scan**. If Normal offers nothing to remove, click **Run advanced scan**.
3. Check what you want to remove, click **Remove selected** and confirm the paths. Click **See why** to learn which items to leave in place.

While Plume is open, you can resume a recent uninstall from **Leftovers**.

## Restore an item

Open **Recovery**, select the items and click **Restore**. Restore history entries before reinstalling the app. For folders removed with **Remove with Windows**, use the Recycle Bin.

Recovery covers only items Plume backed up. It cannot undo changes made by the publisher’s uninstaller.

## Free up space

Items removed by Plume go to quarantine and still take up space. In **Recovery**, select them and click **Delete permanently**. Neither Plume nor the Recycle Bin can restore them afterwards. Registry entries, shortcuts, protected folders and older backups without a hash can only be restored.

## Updates

Go to **Settings → Updates → Check now**. Review the changes, then choose **Install and restart**.

[Plume 0.15.0](https://github.com/Nagaraaa/Plume/releases/tag/v0.15.0) is a preview. The EXE has no Authenticode signature. Plume verifies in-app updates against a signed manifest. [Security and reporting](SECURITY.md)

## Build on Windows

Install Node.js 24 with npm, stable Rust for MSVC, Visual C++ Build Tools and the Windows SDK. Run the following in PowerShell from the repository root.

```powershell
.\build.ps1
```

The script installs dependencies, runs tests and builds `src-tauri\target\release\plume.exe` by default.

[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Third-party notices](NOTICES.txt)
