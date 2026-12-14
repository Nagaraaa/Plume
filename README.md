<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Uninstall Windows apps and choose what to keep.</strong><br>
  English and French · <a href="LICENSE">MIT</a> · <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <a href="https://nagaraaa.github.io/Plume/?lang=en"><strong>Try the demo</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases/tag/v0.9.2"><strong>Download 0.9.2</strong></a><br>
  Windows x64 · <strong>Unsigned preview</strong>
</p>

Try uninstalling a sample app in your browser. You can quarantine and restore its files without giving the demo access to your PC.

![Plume showing installed apps and comparing reported size with folder size](docs/images/en/details.png)

Plume is an open-source uninstaller for Windows. It runs the app’s own uninstaller, checks that Windows no longer lists the app, then lets you review leftover files and registry keys. You can keep your settings for a future reinstall, exclude a folder or move selected items to quarantine.

[Build from source](#build-on-windows) · [Releases](https://github.com/Nagaraaa/Plume/releases) · [User guide (FR)](docs/guide.md)

## First run

Try measuring a folder without uninstalling anything. Plume requires WebView2 and Windows PowerShell 5.1.

1. Extract the portable ZIP (`Plume-v0.9.2-windows-x64.zip`) and run `Plume.exe` with your usual Windows account.
   On a new profile, you can **Skip** the four-step tutorial and reopen it from **Settings** or **Quarantine**.
2. In **Apps**, click an app’s name. Choose one that shows a **Location** in its details.
3. Under **On disk**, select **Measure**. Compare the folder size with **Reported size**. The `≥` symbol means the measurement is incomplete.

**Scan for leftovers** lists paths without moving anything. An installed app may still use the files it finds. Press <kbd>Esc</kbd> to go back without selecting anything.

<sub>Unexpected result? [Tell us which step and what you expected](https://github.com/Nagaraaa/Plume/issues/new?template=bug.md). Use sample names and paths.</sub>

Switch languages in **Settings → Language**. If Plume opens in French, choose **Réglages → Langue → English**. Plume remembers your choice.

<details>
<summary>Language and theme</summary>

![Settings with English selected](docs/images/en/settings.png)

Plume’s confirmation dialogs for sensitive actions match its light or dark theme. **Cancel** is the default. Press <kbd>Esc</kbd> or close the dialog to cancel. Plume uses a Windows dialog in high contrast mode or if the themed dialog is unavailable.

File pickers, User Account Control prompts, other Windows dialogs and third-party uninstallers keep their own appearance.

</details>

> [!IMPORTANT]
> Use a test environment for uninstalls. Quarantine can restore items moved by Plume. It cannot undo changes made by a publisher’s uninstaller. Quarantined files still occupy disk space.

Press <kbd>Ctrl</kbd> + <kbd>F</kbd> to search. Use the magnifying glass to choose a field. The **Shared folder** filter shows apps that share an installation folder. Plume lists the other programs in the details panel and protects shared data from quarantine.

## Update Plume

Using 0.7.0 or earlier? [Download 0.9.2 manually](https://github.com/Nagaraaa/Plume/releases/tag/v0.9.2). From 0.8.0 onward, open **Settings → Updates** and select **Check now**. **Check at startup** is off by default.

Review the changes, then select **Install and restart**. Plume verifies the update and keeps the previous executable in the same folder. Export any tracking report before restarting.

## Track an installation

In **Tracking**, select **Start tracking** before running the installer. Keep Plume open. When installation finishes, select **Compare** to see changes to files and registry entries.

![Installation report showing changes between two snapshots](docs/images/en/tracking.png)

After uninstalling, select **Verify additions** to see which paths still exist, which are missing and which Plume could not check. Other apps may have made changes between snapshots. Export the filtered list before closing Plume if you want to keep it.

When Plume detects a new app registration, it protects the folders and registry keys it recorded before installation. They remain read-only in that app’s scan results while the report is in memory.

## Reading the results

When confirming a single uninstall, set **Leftovers after uninstall** to **Ask me**, **Targeted scan**, **Deep scan** or **Skip scan**. With **Ask me**, you can choose a scan or select **Later** once Plume confirms removal.

![Scan options after uninstalling Boreal Notes](docs/images/en/uninstall-complete.png)

If Windows still lists the app, both scans are read-only. You have up to five minutes to select **Check again** without rerunning the uninstaller. If Plume confirms removal, it asks which scan to run.

Open **Cleanup → App leftovers** to revisit recent uninstalls. After restarting Plume, check each path when searching by name. Under **Unconfirmed uninstalls**, choose **Review** to inspect matching apps in read-only mode.

| Control | What it does |
| --- | --- |
| **Targeted scan** | Checks common app folders and registry keys. Folders matched by dropping a version number from the app name are read-only. |
| **Deep scan** | Checks file associations, startup entries, registered paths, vendor folders, compatibility references and local shortcut targets. Looks for a newly created temporary copy of the uninstaller by SHA-256. |
| **System** | Shows read-only references found in Windows services, drivers and scheduled tasks during a deep scan. |
| **Manual removal** | In **App leftovers**, select a folder or EXE. Only eligible program folders in your user profile can be moved this way. |
| **Review orphaned entry** | If an EXE uninstaller is missing, open the app’s details. You can hide an eligible entry for your account without removing the app’s files. |
| **Available** | Shows only the results eligible for quarantine when a scan includes read-only items. |
| **Quarantine → Restore** | Restores eligible items if the original parent exists and the destination is free. |

Here, Windows no longer lists Boreal Notes. Only the program folder is eligible for quarantine. File associations are read-only. Press <kbd>F5</kbd> to rescan without rerunning the uninstaller.

![A selectable folder and two read-only registry references](docs/images/en/leftovers.png)

For supported Riot, Adobe, McAfee, Norton and Autodesk products, the uninstall dialog shows precautions and a link to the publisher’s guide. Plume keeps recognized McAfee folders and shared Autodesk material libraries read-only.

<details>
<summary><strong>More tools</strong> · Batch uninstalls, startup, cleanup and reports</summary>

- Identify an app from a window or an executable.
- Uninstall apps in batches. Plume asks for confirmation before each uninstall and stops on failure or a restart request.
- Repair supported Windows Installer packages and disable startup entries for the current user.
- Review temporary files, browser caches and recent shortcuts under **Cleanup → Files and caches**.
- Open **Windows tools** for system shortcuts and **Create a restore point**.
- Export filtered lists to CSV, tab-separated text or offline HTML. Reports may contain personal file paths.

![Manual search and recent uninstalls in Cleanup](docs/images/en/cleanup.png)

</details>

<sub>Screenshots use sample apps, paths and icons.</sub>

## Build on Windows

Install Node.js 24 with npm, stable Rust for MSVC, Visual C++ Build Tools and the Windows SDK. From PowerShell in the repository root, run

```powershell
.\build.ps1
```

The script installs dependencies, runs tests and builds `src-tauri\target\release\plume.exe` by default. Use `npm.cmd run desktop` for development after installing dependencies.

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](NOTICES.txt)
