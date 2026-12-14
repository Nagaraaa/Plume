<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Uninstall Windows apps and choose what to keep.</strong><br>
  Windows x64 · English and French · <a href="LICENSE">MIT</a> · <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <a href="#build-on-windows"><strong>Build Plume 0.7.0</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases">Releases</a> · <a href="docs/guide.md">User guide (FR)</a>
</p>

![Plume showing installed apps and comparing reported size with folder size](docs/images/en/details.png)

Plume is an open-source uninstaller for Windows. It runs the app’s own uninstaller, checks that Windows no longer lists the app, then lets you review leftover files and registry keys. You can keep your settings for a future reinstall, exclude a folder or move selected items to quarantine.

## First run

Extract the portable ZIP or [build Plume from source](#build-on-windows).

1. Run `Plume.exe` with your usual Windows account. You’ll need WebView2 and Windows PowerShell 5.1.
2. Press <kbd>Ctrl</kbd> + <kbd>F</kbd> to find an app and open its details.
3. Select **Scan for leftovers** to review files and registry keys without moving anything.

Switch languages in **Settings → Language**. If Plume opens in French, choose **Réglages → Langue → English**. Plume remembers your choice.

<details>
<summary>Language settings</summary>

![Settings with English selected](docs/images/en/settings.png)

</details>

> [!IMPORTANT]
> **Unsigned preview 0.7.0.** Use a test environment for uninstalls. Quarantine can restore items moved by Plume. It cannot undo changes made by a publisher’s uninstaller. Quarantined files still occupy disk space.

Use the magnifying glass to search a particular field. The **Shared folder** filter shows apps that share an installation folder. Plume lists the other programs in the details panel and protects shared data from quarantine.

## Track an installation

Open **Tracking** and select **Start tracking** before running the installer. Keep Plume open. Once the installation finishes, select **Compare** to see what changed.

![Installation report showing changes between two snapshots](docs/images/en/tracking.png)

After uninstalling, select **Verify additions** to see which paths still exist, which are missing and which Plume could not check. Other apps may have made changes between snapshots. Export the filtered list before closing Plume if you want to keep it.

When Plume detects a new app registration, it protects the folders and registry keys it recorded before installation. They remain read-only in that app’s scan results while the report is in memory.

## Reading the results

| Control | What it does |
| --- | --- |
| **Targeted scan** | Checks common application folders and registry keys. |
| **Deep scan** | Checks file associations, startup entries, registered paths, vendor folders, compatibility references and local shortcut targets. Looks for a newly created temporary copy of the uninstaller by SHA-256. |
| **System** | Shows read-only references found in Windows services, drivers and scheduled tasks during a deep scan. |
| **Manual removal** | Select an EXE or folder to inspect per-user program folders and orphaned entries. Files from protected applications remain read-only. |
| **Available** | Shows only the results eligible for quarantine when a scan includes read-only items. |
| **Quarantine → Restore** | Restores eligible items if the original parent exists and the destination is free. |

In this example, only the program folder is eligible for quarantine. File associations are read-only. Press <kbd>F5</kbd> to rescan without rerunning the uninstaller.

![A selectable folder and two read-only registry references](docs/images/en/leftovers.png)

For supported Riot, Adobe, McAfee, Norton and Autodesk products, the uninstall dialog shows precautions and a link to the publisher’s guide. Plume keeps recognized McAfee folders and shared Autodesk material libraries read-only.

<details>
<summary><strong>More tools</strong> · Batch uninstalls, startup, cleanup and reports</summary>

- Identify an app from a window or an executable.
- Uninstall apps in batches. Plume asks for confirmation before each uninstall and stops on failure or a restart request.
- Repair supported Windows Installer packages and disable startup entries for the current user.
- Review temporary files, browser caches and recent Windows or Office shortcuts.
- Export filtered lists to CSV, tab-separated text or offline HTML. Reports may contain personal file paths.

![Cleanup tools with filters for file age and type](docs/images/en/cleanup.png)

</details>

<sub>Screenshots use sample apps, paths and icons.</sub>

## Build on Windows

Install Node.js 24 with npm, stable Rust for MSVC, Visual C++ Build Tools and the Windows SDK. From PowerShell in the repository root, run

```powershell
.\build.ps1
```

The script installs dependencies, runs tests and builds `src-tauri\target\release\plume.exe` by default. Use `npm.cmd run desktop` for development after installing dependencies.

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](NOTICES.txt)
