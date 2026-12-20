//! Explicit Start Menu layouts, used only to corroborate individual history
//! values. No file in the install tree is selected by these rules.
use super::{cleanup, empty_install, inventory, reference_path, App, Link, Path, PathBuf};

const MENU: &str = r"Microsoft\Windows\Start Menu\Programs";

fn canonical(path: &Path) -> Option<PathBuf> {
    reference_path(path.to_str()?)
}

fn programs(user: bool, x86: bool) -> Option<(PathBuf, PathBuf)> {
    let (root, menu) = if user {
        use windows_sys::Win32::UI::Shell::{CSIDL_APPDATA, CSIDL_LOCAL_APPDATA};
        let local = crate::reviewed::known_folder(CSIDL_LOCAL_APPDATA)?;
        let roaming = crate::reviewed::known_folder(CSIDL_APPDATA)?;
        if local != cleanup::envpath("LOCALAPPDATA") || roaming != cleanup::envpath("APPDATA") {
            return None;
        }
        (local.join("Programs"), roaming)
    } else {
        (
            empty_install::program_files(x86)?,
            cleanup::envpath("ProgramData"),
        )
    };
    Some((canonical(&root)?, canonical(&menu.join(MENU))?))
}

fn registration(a: &App) -> Option<&str> {
    if a.protected
        || a.missing
        || !a.shared.is_empty()
        || !a.family.is_empty()
        || a.version.len() > 32
        || !a.version.contains('.')
        || !a
            .version
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let (tag, id) = a.id.split_once(':')?;
    let base = match (tag, a.scope.as_str()) {
        ("HKLM", "PC") => r"HKLM\Software",
        ("HKLM32", "PC · 32 bits") => r"HKLM\Software\WOW6432Node",
        ("HKCU", "Session") => r"HKCU\Software",
        // An MSI assignment label may differ from the actual registry view.
        ("HKLM", "Session") if a.kind == "MSI" => r"HKLM\Software",
        ("HKLM32", "Session · 32 bits") if a.kind == "MSI" => r"HKLM\Software\WOW6432Node",
        _ => return None,
    };
    (a.key == format!(r"{base}\Microsoft\Windows\CurrentVersion\Uninstall\{id}")).then_some(id)
}

pub(crate) fn msi_code(a: &App) -> Option<&str> {
    let code = registration(a)?;
    if a.kind != "MSI" || a.id.starts_with("HKCU:") || !inventory::guid(code) || !a.icon.is_empty()
    {
        return None;
    }
    let (exe, args) = a.plan().ok()?;
    (Path::new(&exe)
        .file_name()?
        .eq_ignore_ascii_case("msiexec.exe")
        && args.eq_ignore_ascii_case(&format!("/x {code} /norestart")))
    .then_some(code)
}

fn msi_links(a: &App) -> Option<Vec<Link>> {
    let (folder, titles, user, x86): (_, &[(&str, &str, &str)], _, _) = match (
        a.name.as_str(),
        a.publisher.as_str(),
        a.id.starts_with("HKLM32:"),
    ) {
        ("mRemoteNG", "Next Generation Software", true) => (
            "mremoteng",
            &[(
                "mremoteng.exe",
                r"mremoteng\mremoteng",
                "{9CC576E0-C6C4-51D7-98B2-0E13BC460DDF}",
            )],
            false,
            true,
        ),
        ("WinSCP", "Martin Prikryl", true) => (
            "winscp",
            &[(
                "winscp.exe",
                "winscp",
                "{551F72A2-51F7-54B2-AEBC-49F35F94D2C5}",
            )],
            false,
            true,
        ),
        ("QuickLook", "QL-Win", true) => (
            "quicklook",
            &[(
                "quicklook.exe",
                "quicklook",
                "{C0F96951-B7AD-49E4-BE1F-5B3F10F8961C}",
            )],
            true,
            false,
        ),
        ("Inkscape", "Inkscape", false) => (
            "inkscape",
            &[
                (
                    r"bin\inkscape.exe",
                    r"inkscape\inkscape",
                    "{6928E5EF-7262-57BA-BBDA-959DBAF47B61}",
                ),
                (
                    r"bin\inkview.exe",
                    r"inkscape\inkview",
                    "{DE354E3D-721A-5E08-8722-71F4B24562A7}",
                ),
            ],
            false,
            false,
        ),
        _ => return None,
    };
    msi_code(a)?;
    let (root, menu) = programs(user, x86)?;
    let dir = root.join(folder);
    if user {
        if !a.location.is_empty() {
            return None;
        }
    } else if reference_path(a.location.trim_end_matches('\\'))? != dir {
        return None;
    }
    Some(
        titles
            .iter()
            .map(|(file, title, id)| Link::new(&dir, &menu, file, title, Some(id), None))
            .collect(),
    )
}

// An absent icon can be replaced by the uninstaller, and an absent
// location by its parent. Such a fallback is never an independent anchor.
// Re-read the second declared value while the original registration is live.
pub(super) fn corroborated(a: &App, dir: &Path) -> bool {
    if !a.inferred_metadata
        || a.kind != "EXE"
        || matches!(a.id.as_str(), "HKLM32:KDiff3" | "HKLM32:HandBrake")
    {
        return true;
    }
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let Some(key) = a
        .key
        .strip_prefix("HKLM\\")
        .and_then(|path| crate::registry::open_plain(&RegKey::predef(HKEY_LOCAL_MACHINE), path, 0))
    else {
        return false;
    };
    if matches!(a.id.as_str(), "HKLM32:Kate" | "HKLM32:Filelight") {
        // The layout already checked the exact .ico relative to this directory.
        let icon = inventory::value(&key, "DisplayIcon");
        return icon == a.icon && reference_path(&icon).is_some_and(|p| p.parent() == Some(dir));
    }
    reference_path(inventory::value(&key, "InstallLocation").trim_end_matches('\\')).as_deref()
        == Some(dir)
}

pub(super) fn links(a: &App) -> Option<Vec<Link>> {
    if a.kind == "MSI" {
        return msi_links(a);
    }
    if a.kind != "EXE" {
        return None;
    }
    let v = a.version.as_str();
    let (folder, icon, remove, pairs): (&str, &str, &str, &[(&str, &str)]) =
        match (a.id.as_str(), a.publisher.as_str(), a.name.as_str()) {
            ("HKLM:CrystalDiskInfo_is1", "Crystal Dew World", n)
                if n == format!("CrystalDiskInfo {v}") =>
            {
                (
                    "crystaldiskinfo",
                    "diskinfo64.exe",
                    "unins000.exe",
                    &[("diskinfo64.exe", r"crystaldiskinfo\crystaldiskinfo")],
                )
            }
            ("HKLM:CrystalDiskMark9_is1", "Crystal Dew World", n)
                if v.starts_with("9.") && n == format!("CrystalDiskMark {v}") =>
            {
                (
                    "crystaldiskmark9",
                    "diskmark64.exe",
                    "unins000.exe",
                    &[("diskmark64.exe", r"crystaldiskmark9\crystaldiskmark 9")],
                )
            }
            ("HKLM:doxygen_is1", "Dimitri van Heesch", n) if n == format!("doxygen {v}") => (
                "doxygen",
                r"system\unins000.exe",
                r"system\unins000.exe",
                &[(r"bin\doxywizard.exe", r"doxygen\doxywizard")],
            ),
            ("HKLM:{40c97d3e-7763-4b88-8c6a-0901befee4af}_is1", "OpenMPT", n)
                if n == format!("OpenMPT {v}") =>
            {
                (
                    "openmpt",
                    "openmpt app icon.ico",
                    "unins000.exe",
                    &[
                        (r"bin\amd64\openmpt.exe", r"openmpt\openmpt (amd64)"),
                        (r"bin\x86\openmpt.exe", r"openmpt\openmpt (x86)"),
                        (r"bin\amd64\openmpt.exe", r"openmpt\openmpt"),
                    ],
                )
            }
            ("HKLM32:GnuCash_is1", "GnuCash Development Team", n)
                if n == format!("GnuCash {v}") =>
            {
                (
                    "gnucash",
                    r"uninstall\gnucash\unins000.exe",
                    r"uninstall\gnucash\unins000.exe",
                    &[(r"bin\gnucash.exe", r"gnucash\gnucash")],
                )
            }
            ("HKLM:XnView MP (x64)_is1", "Pierre-e Gougelet", "XnView MP (x64)") => (
                "xnviewmp",
                "xnviewmp.exe",
                "unins000.exe",
                &[("xnviewmp.exe", r"xnview mp\xnview mp")],
            ),
            ("HKCU:Meld", "Meld Project", "Meld") => (
                "meld",
                "meld.ico",
                "uninstall.exe",
                &[("meld.exe", r"meld\meld")],
            ),
            ("HKLM32:Kate", "KDE e.V.", "Kate") => (
                "kate",
                "icons_sources.ico",
                "uninstall.exe",
                &[(r"bin\kate.exe", r"kate\kate")],
            ),
            ("HKLM32:Filelight", "KDE e.V.", "Filelight") => (
                "filelight",
                "filelight.ico",
                "uninstall.exe",
                &[(r"bin\filelight.exe", r"filelight\filelight")],
            ),
            ("HKLM:Krita_x64", "Krita Foundation", n)
                if n.strip_prefix("Krita (x64) ")
                    .and_then(|n| n.split_once(" (git "))
                    .is_some_and(|(version, git)| {
                        v.strip_suffix(".0") == Some(version)
                            && git.strip_suffix(')').is_some_and(|s| {
                                (7..=40).contains(&s.len())
                                    && s.bytes().all(|c| c.is_ascii_hexdigit())
                            })
                    }) =>
            {
                (
                    "krita (x64)",
                    r"shellex\krita.ico",
                    "uninstall.exe",
                    &[(r"bin\krita.exe", r"krita\krita (x64)")],
                )
            }
            (id, "R Core Team", n)
                if n == format!("R for Windows {v}") && id == format!("HKLM:{n}_is1") =>
            {
                (
                    &format!(r"r\r-{v}"),
                    "unins000.exe",
                    "unins000.exe",
                    &[(r"bin\x64\rgui.exe", &format!(r"r\r {v}"))],
                )
            }
            _ => return None,
        };
    registration(a)?;
    let (root, menu) = programs(a.id == "HKCU:Meld", a.id == "HKLM32:GnuCash_is1")?;
    let dir = root.join(folder);
    let (exe, args) = a.plan().ok()?;
    let raw = a.icon.strip_suffix(",0").unwrap_or(&a.icon);
    let registered_icon = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    if (a.inferred_metadata
        && icon != remove
        && !matches!(a.id.as_str(), "HKLM32:Kate" | "HKLM32:Filelight"))
        || !args.is_empty()
        || reference_path(&exe)? != dir.join(remove)
        || reference_path(a.location.trim_end_matches('\\'))? != dir
        || reference_path(registered_icon)? != dir.join(icon)
    {
        return None;
    }
    let mut links: Vec<_> = pairs
        .iter()
        .map(|(file, title)| {
            let args = (*file == r"bin\x64\rgui.exe").then_some(super::Arguments::UserDocs);
            Link::new(&dir, &menu, file, title, None, args)
        })
        .collect();
    if a.id == "HKLM32:GnuCash_is1" && v == "5.17" {
        links.push(super::gnucash::quote_link(&dir, &menu));
    }
    Some(links)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r_app() -> App {
        let dir = empty_install::program_files(false)
            .unwrap()
            .join(r"R\R-4.6.2");
        let exe = dir.join("unins000.exe").display().to_string();
        App {
            id: "HKLM:R for Windows 4.6.2_is1".into(),
            name: "R for Windows 4.6.2".into(),
            publisher: "R Core Team".into(),
            version: "4.6.2".into(),
            scope: "PC".into(),
            kind: "EXE".into(),
            location: dir.display().to_string(),
            icon: exe.clone(),
            uninstall: format!("\"{exe}\""),
            key:
                r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\R for Windows 4.6.2_is1"
                    .into(),
            ..App::default()
        }
    }

    #[test]
    fn exact_program_menu_and_arguments_only() {
        let a = r_app();
        let link = links(&a).unwrap().pop().unwrap();
        let args = "--cd-to-userdocs";
        assert!(link.exact(&link.path, &link.owned, args));
        assert!(!link.exact(&link.path, &link.owned, "--cd-to-userdocs report.R"));
        assert!(!link.exact(&link.path, &link.owned, ""));
        assert!(!link.exact(&link.path.with_file_name("user.lnk"), &link.owned, args));
        assert!(!link.exact(&link.path, &link.owned.with_file_name("other.exe"), args));
        for other in [
            App {
                version: "4.6.1".into(),
                ..a.clone()
            },
            App {
                publisher: "Different".into(),
                ..a.clone()
            },
            App {
                location: r"C:\Different".into(),
                ..a.clone()
            },
            App {
                icon: r"C:\Different\unins000.exe".into(),
                ..a.clone()
            },
            App {
                shared: "Beta".into(),
                ..a.clone()
            },
            App {
                key: r"HKCU\Software\Other".into(),
                ..a.clone()
            },
        ] {
            assert!(links(&other).is_none());
        }
        let peer = App {
            id: "HKLM:other".into(),
            name: "Other".into(),
            location: link.dir.display().to_string(),
            ..App::default()
        };
        assert!(!link.removed(&a, &[peer], &link.owned, Some(&link.path)));
    }
}
