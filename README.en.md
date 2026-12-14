<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Uninstall Windows apps and choose what to keep.</strong><br>
  Windows x64 · French interface · <a href="LICENSE">MIT</a> · <a href="README.md">Français</a>
</p>

<p align="center">
  <a href="https://github.com/Nagaraaa/Plume/releases/download/v0.3.2/Plume-v0.3.2-windows-x64.zip"><strong>Download for Windows x64</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases/tag/v0.3.2">Preview 0.3.2</a> · <a href="docs/guide.md">French user guide</a>
</p>

![Plume showing installed applications and comparing reported size with folder size](docs/images/detail.png)

Plume runs the publisher’s uninstaller and checks that the Windows registration has disappeared. You can then scan for leftovers. Keep settings for a future reinstall, exclude a folder or move selected items to quarantine.

## First run

Compare the ZIP file’s SHA-256 checksum with the one on the [release page](https://github.com/Nagaraaa/Plume/releases/tag/v0.3.2), then extract the archive. You can also [build Plume from source](#build-on-windows).

Run `Plume.exe` as your regular user. You need WebView2 and Windows PowerShell 5.1. Press <kbd>Ctrl</kbd> + <kbd>F</kbd>, open an application and choose **Rechercher les résidus** to inspect paths without moving anything.

> [!IMPORTANT]
> **Unsigned preview 0.3.2.** Use a test environment for uninstalls. Quarantine can restore items moved by Plume. It cannot undo changes made by a publisher’s uninstaller. Quarantined files still occupy disk space.

## Reading the results

| French control | What it does |
| --- | --- |
| **Recherche ciblée** | Checks common application folders and registry keys. |
| **Recherche approfondie** | Adds file associations and checks for a newly created temporary copy of the uninstaller by SHA-256. |
| **Retrait manuel** | Reviews eligible per-user program folders and orphaned entries. Files from protected applications remain read-only. |
| **Quarantaine → Restaurer** | Restores eligible items if the original parent exists and the destination is free. |

Only the program folder can be selected in this example. File associations are read-only. Press <kbd>F5</kbd> to scan again without running the uninstaller again.

![A selectable folder and two read-only registry references](docs/images/apres-retrait.png)

<sub>Interface screenshots use sample apps, paths and icons.</sub>

Plume also identifies programs from a window or executable, handles batch uninstalls, lists startup entries and reviews temporary files, browser caches and recent shortcuts. Inventory and results can be exported to CSV, tab-separated text or offline HTML. Reports may contain personal paths.

## Build on Windows

Install Node.js 24 with npm, stable Rust for MSVC, Visual C++ Build Tools and the Windows SDK. From PowerShell in the repository root, run

```powershell
.\build.ps1
```

The script installs dependencies, runs tests and builds `src-tauri\target\release\plume.exe` by default. Use `npm.cmd run desktop` for development after installing dependencies.

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](NOTICES.txt)
