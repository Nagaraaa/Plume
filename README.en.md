<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Uninstall Windows apps and choose what to keep.</strong><br>
  Windows x64 · French interface · <a href="LICENSE">MIT</a> · <a href="README.md">Français</a>
</p>

<p align="center">
  <a href="#build-on-windows"><strong>Build Plume 0.6.0</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases">Published releases</a> · <a href="docs/guide.md">French user guide</a>
</p>

![Plume showing installed applications and comparing reported size with folder size](docs/images/detail.png)

Plume runs the publisher’s uninstaller and checks that the Windows registration has disappeared. You can then scan for leftovers. Keep settings for a future reinstall, exclude a folder or move selected items to quarantine.

## First run

Extract the portable ZIP or [build Plume from source](#build-on-windows).

Run `Plume.exe` as your regular user. You need WebView2 and Windows PowerShell 5.1. Press <kbd>Ctrl</kbd> + <kbd>F</kbd>, open an application and choose **Rechercher les résidus** to inspect paths without moving anything.

> [!IMPORTANT]
> **Unsigned preview 0.6.0.** Use a test environment for uninstalls. Quarantine can restore items moved by Plume. It cannot undo changes made by a publisher’s uninstaller. Quarantined files still occupy disk space.

Use the magnifying glass to search a particular field. The **Dossier partagé** filter shows apps that share an installation folder. Plume identifies the other programs in the details panel and prevents quarantining ambiguous data.

## Track an installation

Open **Suivi** and select **Démarrer le suivi** before you run the installer. Keep Plume open. When the installation finishes, select **Comparer** to see what changed.

![Installation report showing changes between two snapshots](docs/images/suivi.png)

After uninstalling, select **Vérifier les ajouts** to see which paths still exist, which are missing and which Plume could not check. Other apps may have made changes between snapshots. Export the filtered list before closing Plume if you want to keep it.

When Plume detects a new app registration, it protects the folders and registry keys it recorded before installation. They remain read-only in that app’s scan results while the report is in memory.

## Reading the results

| French control | What it does |
| --- | --- |
| **Recherche ciblée** | Checks common application folders and registry keys. |
| **Recherche approfondie** | Checks file associations, startup entries, registered paths, vendor/product folders, compatibility references and local shortcut targets. Looks for a newly created temporary copy of the uninstaller by SHA-256. |
| **Système** | Shows read-only references found in Windows services, drivers and scheduled tasks during a deep scan. |
| **Retrait manuel** | Select an EXE or folder to inspect per-user program folders and orphaned entries. Files from protected applications remain read-only. |
| **Déplaçables** | Shows only the results eligible for quarantine when a scan includes read-only items. |
| **Quarantaine → Restaurer** | Restores eligible items if the original parent exists and the destination is free. |

Only the program folder can be selected in this example. File associations are read-only. Press <kbd>F5</kbd> to scan again without running the uninstaller again.

![A selectable folder and two read-only registry references](docs/images/apres-retrait.png)

<sub>Interface screenshots use sample apps, paths and icons.</sub>

For supported Riot, Adobe, McAfee, Norton and Autodesk products, the uninstall dialog shows precautions and a link to the publisher’s guide. Plume keeps recognized McAfee folders and shared Autodesk material libraries read-only.

Plume also identifies programs from a window or executable, handles batch uninstalls, lists startup entries and reviews temporary files, browser caches and recent shortcuts. You can export filtered lists to CSV, tab-separated text or offline HTML. Reports may contain personal paths.

## Build on Windows

Install Node.js 24 with npm, stable Rust for MSVC, Visual C++ Build Tools and the Windows SDK. From PowerShell in the repository root, run

```powershell
.\build.ps1
```

The script installs dependencies, runs tests and builds `src-tauri\target\release\plume.exe` by default. Use `npm.cmd run desktop` for development after installing dependencies.

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](NOTICES.txt)
