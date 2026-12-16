<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Uninstall Windows apps and choose what to keep.</strong><br>
  English and French · <a href="LICENSE">MIT</a> · <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <a href="https://nagaraaa.github.io/Plume/?lang=en"><strong>Try the demo</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases/tag/v0.13.0"><strong>Download 0.13.0</strong></a><br>
  Windows x64 · <strong>Unsigned preview</strong>
</p>

Try uninstalling a sample app in your browser. You can quarantine and restore its files without giving the demo access to your PC.

![Plume showing installed apps and comparing reported size with folder size](docs/images/en/details.png)

Plume is an open-source uninstaller for Windows. It runs the app’s own uninstaller, checks that Windows no longer lists the app, then lets you review leftover files and registry keys. You can keep your settings for a future reinstall, exclude a folder or move selected items to quarantine.

[Build from source](#build-on-windows) · [Releases](https://github.com/Nagaraaa/Plume/releases) · [User guide (FR)](docs/guide.md)

## First run

Try measuring a folder without uninstalling anything. Plume requires WebView2 and Windows PowerShell 5.1.

1. Extract the portable ZIP (`Plume-v0.13.0-windows-x64.zip`) and run `Plume.exe` with your usual Windows account.
   On a new profile, you can **Skip** the four-step tutorial and reopen it from **Settings** or **Recovery**.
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

Using 0.7.0 or earlier? [Download 0.13.0 manually](https://github.com/Nagaraaa/Plume/releases/tag/v0.13.0). From 0.8.0 onward, open **Settings → Updates** and select **Check now**. **Check at startup** is off by default.

Review the changes, then select **Install and restart**. Plume verifies the update and keeps the previous executable in the same folder. Export any tracking report before restarting.

After restarting, Plume shows up to three highlights since your previous version. Open **Version history** for the full notes.

## Track an installation

Open **Tools → Track an installation** and select **Start tracking** before running the installer. Keep Plume open. When installation finishes, return to **Tracking in progress** and select **Compare** to see changes to files and registry entries.

![Installation report showing changes between two snapshots](docs/images/en/tracking.png)

After uninstalling, select **Verify additions** to see which paths still exist, which are missing and which Plume could not check. Other apps may have made changes between snapshots. Export the filtered list before closing Plume if you want to keep it.

When Plume detects a new app registration, it protects the folders and registry keys it recorded before installation. They remain read-only in that app’s scan results while the report is in memory.

## Reading the results

Choose **Uninstall** and check the command before confirming. To create a restore point first, right-click the app and choose **Uninstall options**. Plume also shows this step for batches, special precautions or a preset restore point.

Once Windows confirms an uninstall, choose **Normal** or **Advanced** and click **Scan**. Select the items you want under **Files and folders** and **Registry**, then click **Remove selected**. Review the paths and confirm.

![Files and folders selected for removal](docs/images/en/direct-results.png)

Both scan modes can offer verified personal desktop and Start menu shortcuts. **Restore** brings the shortcut back. It does not reinstall the application.

A verified HKLM key affects every Windows account. Select it individually in **Registry**, check the path and confirm. If Windows asks for permission, check the path again in Plume. Cancelling leaves the current key and selection intact. **Restore** reverses the rename. Recovery relies on the original key remaining under its backup name in the same branch.

Plume can also restore certain app caches, settings folders and user registry keys with subkeys. **Select all** skips items that need individual review, including machine keys and personal preferences. Leave the **items kept** alone. **See why** explains each decision.

An empty scan can miss a profile stored under a different name. Plume 0.13.0 checks more app profiles, registry settings and individual Windows history entries. Coverage depends on the app version and profile contents.

**Restore** opens **Recovery**. For folders handled by **Remove with Windows**, use the Windows Recycle Bin. If you decline a permission request, you can **Retry** or **Finish**.

If Windows still lists the app, leave the scan options open. Plume checks the last attempt automatically for up to 30 minutes. **Check again** runs an immediate check without rerunning the uninstaller. Both scans are read-only until removal is confirmed.

Open **Leftovers** to revisit recent uninstalls. Under **Check removal**, **Review** opens a read-only preview. If the app is no longer listed, **Scan** can search by name. Name-only results are read-only. Locked rows show the reason.

| Control | What it does |
| --- | --- |
| **Normal** | Checks common app folders and registry keys. Folders matched by dropping a version number from the app name are read-only. |
| **Advanced** | Checks file associations, startup entries, registered paths, vendor folders, compatibility references and local shortcut targets. After a confirmed removal, it can also flag the exact product folder in Temp as read-only. Temporary copies of the uninstaller are checked separately by SHA-256. |
| **System** | Shows read-only references found in Windows services, drivers and scheduled tasks during a deep scan. |
| **Manual removal** | Expand **Leftovers → Find another app** to choose a folder or EXE. Only eligible program folders in your user profile can be moved this way. |
| **Review orphaned entry** | If an EXE uninstaller is missing, open the app’s details. You can hide an eligible entry for your account without removing the app’s files. |
| **Available** | Shows only the results eligible for removal when a scan includes read-only items. |
| **Recovery → Restore** | Restores eligible items if the original parent exists and the destination is free. |

In the detailed **Leftovers** view, **Review needed** groups items that require a separate selection. Eligible empty installation folders and verified Logi Options+ folders go to the Windows Recycle Bin. The Options+ registry key can be restored in **Recovery**. Locked entries stay read-only.

**Select all** only checks the ordinary items in view. If a filter hides selected items, choose **Show all** before continuing. Press <kbd>F5</kbd> to rescan without rerunning the uninstaller.

![A selectable folder and two read-only registry references](docs/images/en/leftovers.png)

For supported Riot, Adobe, McAfee, Norton and Autodesk products, the uninstall dialog shows precautions and a link to the publisher’s guide. Plume keeps recognized McAfee folders and shared Autodesk material libraries read-only.

For recognized **Logi Options+** installations, Plume checks the uninstaller’s path, command and Logitech signature before requesting administrator approval from Windows.

<details>
<summary><strong>More tools</strong> · Batch uninstalls, startup, cleanup and reports</summary>

- Identify an app from a window or an executable.
- Uninstall apps in batches. Plume asks for confirmation before each uninstall and stops on failure or a restart request.
- Repair supported Windows Installer packages from the app’s details.
- Disable current-user startup entries under **Tools → Startup**.
- Review temporary files, browser caches and recent shortcuts under **Tools → Files and caches**.
- Open **Tools** for Windows shortcuts and **Create a restore point**.
- Export filtered lists to CSV, tab-separated text or offline HTML. Reports may contain personal file paths.

![Recent uninstalls in Leftovers](docs/images/en/cleanup.png)

</details>

<sub>Screenshots use sample apps, paths and icons.</sub>

## Build on Windows

Install Node.js 24 with npm, stable Rust for MSVC, Visual C++ Build Tools and the Windows SDK. From PowerShell in the repository root, run

```powershell
.\build.ps1
```

The script installs dependencies, runs tests and builds `src-tauri\target\release\plume.exe` by default. Use `npm.cmd run desktop` for development after installing dependencies.

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](NOTICES.txt)
