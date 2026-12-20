//! Package-owned links with explicit launcher evidence. These checks are
//! exclusively for one UFH history value, never for a target, script or key.
use super::{reference_path, shortcuts, App, Path, PathBuf};
use crate::{cleanup, empty_install, inventory};
use windows_sys::Win32::{
    Foundation::{ERROR_NO_MORE_ITEMS, ERROR_UNKNOWN_COMPONENT},
    System::ApplicationInstallationAndServicing::{
        MsiEnumClientsW, MsiGetComponentPathExW, INSTALLSTATE_LOCAL, MSIINSTALLCONTEXT_MACHINE,
        MSIINSTALLCONTEXT_USERUNMANAGED,
    },
};

#[path = "registry_launchers.rs"]
mod launchers;
pub(crate) use launchers::msi_code;
#[path = "registry_gnucash.rs"]
mod gnucash;

#[derive(Clone, Copy)]
enum Arguments {
    UserDocs,
    Command(&'static str),
    FinanceQuote,
}

pub(super) struct Link {
    dir: PathBuf,
    pub owned: PathBuf,
    path: PathBuf,
    component: Option<&'static str>,
    switches: Option<Arguments>,
}

impl Link {
    fn new(
        dir: &Path,
        menu: &Path,
        file: &str,
        title: &str,
        component: Option<&'static str>,
        switches: Option<Arguments>,
    ) -> Self {
        Self {
            dir: dir.into(),
            owned: dir.join(file),
            path: menu.join(format!("{title}.lnk")),
            component,
            switches,
        }
    }

    fn exact(&self, path: &Path, target: &Path, args: &str) -> bool {
        if path != self.path {
            return false;
        }
        match self.switches {
            None => args.is_empty() && target == self.owned,
            Some(Arguments::UserDocs) => args == "--cd-to-userdocs" && target == self.owned,
            Some(Arguments::FinanceQuote) => gnucash::exact(&self.owned, target, args),
            // The interpreter belongs to Windows. Match the complete command
            // as data. The MSI-owned batch file is the only removal evidence.
            Some(Arguments::Command(prefix)) => {
                let cmd = crate::native::system().join("cmd.exe");
                reference_path(&cmd.to_string_lossy()).as_deref() == Some(target)
                    && args.eq_ignore_ascii_case(&format!("{prefix} \"{}\"", self.owned.display()))
            }
        }
    }

    pub(super) fn verified(&self, path: &Path, target: &Path, args: &str) -> bool {
        self.exact(path, target, args)
            && if matches!(self.switches, Some(Arguments::FinanceQuote)) {
                gnucash::verified(self).is_some()
            } else {
                shortcuts::history_target(path, args).as_deref() == Some(target)
            }
    }

    pub(super) fn available(&self, app: &App, current: &[App]) -> bool {
        if app.id == "HKLM32:KDiff3" {
            let icon = self.dir.join("kdiff3.ico");
            if !cleanup::plain(&icon) || !icon.is_file() {
                return false;
            }
        }
        launchers::corroborated(app, &self.dir)
            && cleanup::plain(&self.owned)
            && self.owned.is_file()
            && shortcuts::exclusive_directory(app, &self.dir, current)
            && self
                .component
                .is_none_or(|id| component_owned(app, id, &self.owned, app.name == "QuickLook"))
    }

    pub(super) fn removed(
        &self,
        app: &App,
        current: &[App],
        owned: &Path,
        path: Option<&Path>,
    ) -> bool {
        self.owned == owned
            && Some(self.path.as_path()) == path
            && shortcuts::exclusive_directory(app, &self.dir, current)
            && self.component.is_none_or(unclaimed)
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn sole_client(product: &str, component: &str) -> bool {
    let code = wide(component);
    let mut name = [0u16; 39];
    // SAFETY: the component code is terminated and MSI writes at most
    // 38 GUID characters and the terminator into the caller's buffer.
    unsafe {
        MsiEnumClientsW(code.as_ptr(), 0, name.as_mut_ptr()) == 0
            && String::from_utf16(&name[..38]).is_ok_and(|s| s.eq_ignore_ascii_case(product))
            && MsiEnumClientsW(code.as_ptr(), 1, name.as_mut_ptr()) == ERROR_NO_MORE_ITEMS
    }
}

pub(crate) fn unclaimed(component: &str) -> bool {
    let mut name = [0u16; 39];
    // SAFETY: same bounded buffer as sole_client. Any access error blocks.
    matches!(
        unsafe { MsiEnumClientsW(wide(component).as_ptr(), 0, name.as_mut_ptr()) },
        ERROR_NO_MORE_ITEMS | ERROR_UNKNOWN_COMPONENT
    )
}

pub(crate) fn component_owned(app: &App, component: &str, exe: &Path, user: bool) -> bool {
    launchers::msi_code(app).is_some_and(|product| {
        sole_client(product, component)
            && component_path(product, component, user).as_deref() == Some(exe)
    })
}

fn component_path(product: &str, component: &str, user: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: terminated input. A null SID selects this user or the machine. This query
    // never configures the package or starts the advertised shortcut.
    let state = unsafe {
        MsiGetComponentPathExW(
            wide(product).as_ptr(),
            wide(component).as_ptr(),
            std::ptr::null(),
            if user {
                MSIINSTALLCONTEXT_USERUNMANAGED
            } else {
                MSIINSTALLCONTEXT_MACHINE
            },
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if state != INSTALLSTATE_LOCAL || len as usize >= buf.len() {
        return None;
    }
    reference_path(&String::from_utf16(&buf[..len as usize]).ok()?)
}

pub(super) fn links(a: &App) -> Vec<Link> {
    if let Some(known) = launchers::links(a) {
        return known;
    }
    if !matches!(a.id.as_str(), "HKLM32:HandBrake" | "HKLM32:KDiff3")
        && !(a.kind == "MSI"
            && matches!(a.publisher.as_str(), "Simon Tatham" | "Node.js Foundation"))
    {
        return vec![];
    }
    let Some(programs) = empty_install::program_files(false) else {
        return vec![];
    };
    let Some(root) = reference_path(&programs.to_string_lossy()) else {
        return vec![];
    };
    let menu = cleanup::envpath("ProgramData").join(r"Microsoft\Windows\Start Menu\Programs");
    let Some(menu) = reference_path(&menu.to_string_lossy()) else {
        return vec![];
    };
    layout(a, &root, &menu).unwrap_or_default()
}

// Reuse the registration, exclusive installation and real direct shortcut
// checks for products whose displayed icon is not the application binary.
pub(crate) fn profile_launcher(app: &App, current: &[App], file: &str) -> Option<PathBuf> {
    let [link] = <[Link; 1]>::try_from(launchers::links(app)?).ok()?;
    (link.owned == link.dir.join(file)
        && link.available(app, current)
        && link.verified(&link.path, &link.owned, ""))
    .then_some(link.owned)
}

fn layout(a: &App, root: &Path, menu: &Path) -> Option<Vec<Link>> {
    if a.protected || a.missing || !a.shared.is_empty() || !a.family.is_empty() {
        return None;
    }
    let (exe, args) = a.plan().ok()?;
    if a.kind == "EXE" {
        // Both installers omit InstallLocation. Use independent, explicitly
        // registered paths for the icon and the original uninstall program.
        let (id, icon, uninstall, file) = match a.id.as_str() {
            "HKLM32:HandBrake"
                if a.publisher.is_empty()
                    && a.version == "1.11.2"
                    && a.name == "HandBrake 1.11.2" =>
            {
                ("HandBrake", "handbrake.exe", "uninst.exe", "handbrake.exe")
            }
            "HKLM32:KDiff3"
                if a.publisher == "KDE e.V." && a.version == "1.12.6" && a.name == "KDiff3" =>
            {
                ("KDiff3", "kdiff3.ico", "uninstall.exe", r"bin\kdiff3.exe")
            }
            _ => return None,
        };
        let name = id.to_ascii_lowercase();
        let dir = root.join(&name);
        if a.scope != "PC · 32 bits"
            || !args.is_empty()
            || a.key
                != format!(
                    r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{id}"
                )
            || reference_path(&exe)? != dir.join(uninstall)
            || reference_path(&a.location)? != dir
            || reference_path(&a.icon)? != dir.join(icon)
        {
            return None;
        }
        return Some(vec![Link::new(
            &dir,
            &menu.join(&name),
            file,
            &name,
            None,
            None,
        )]);
    }
    let code = a.id.strip_prefix("HKLM:")?;
    if a.kind != "MSI"
        || a.scope != "PC"
        || !a.location.is_empty()
        || !a.icon.is_empty()
        || !inventory::guid(code)
        || !args.eq_ignore_ascii_case(&format!("/x {code} /norestart"))
        || !Path::new(&exe)
            .file_name()?
            .eq_ignore_ascii_case("msiexec.exe")
        || a.key != format!(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{code}")
    {
        return None;
    }
    // Component IDs (not product codes) from the respective MSI File and
    // Component tables. Windows must independently confirm every key path.
    match (a.name.as_str(), a.publisher.as_str()) {
        ("PuTTY release 0.85 (64-bit)", "Simon Tatham") => {
            let dir = root.join("putty");
            let menu = menu.join("putty (64-bit)");
            Some(
                [
                    ("pageant", "{BA37328A-9A9C-4912-B84D-9C4A21B4E79A}"),
                    ("psftp", "{8BC2740F-CD4A-4076-8C33-2847ECA17B4E}"),
                    ("puttygen", "{4E3F554E-C9C9-419B-9816-94135D1F6EFF}"),
                ]
                .into_iter()
                .map(|(name, component)| {
                    Link::new(
                        &dir,
                        &menu,
                        &format!("{name}.exe"),
                        name,
                        Some(component),
                        None,
                    )
                })
                .collect(),
            )
        }
        ("Node.js", "Node.js Foundation") => {
            let dir = root.join("nodejs");
            let menu = menu.join("node.js");
            Some(vec![
                Link::new(
                    &dir,
                    &menu,
                    "node.exe",
                    "node.js",
                    Some("{BE71D092-38E4-5DED-B176-D60079E51615}"),
                    None,
                ),
                Link::new(
                    &dir,
                    &menu,
                    "nodevars.bat",
                    "node.js command prompt",
                    Some("{26837A22-55BA-5207-B2DE-0F7366E8FB8E}"),
                    Some(Arguments::Command("/k")),
                ),
                Link::new(
                    &dir,
                    &menu,
                    "install_tools.bat",
                    "install additional tools for node.js",
                    Some("{EE1FC8BD-57FF-514B-8950-359974C2C6B9}"),
                    Some(Arguments::Command("/d /c")),
                ),
            ])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CODE: &str = "{00112233-4455-6677-8899-AABBCCDDEEFF}";
    fn package() -> App {
        App {
            kind: "MSI".into(),
            name: "Node.js".into(),
            publisher: "Node.js Foundation".into(),
            id: format!("HKLM:{CODE}"),
            scope: "PC".into(),
            uninstall: format!("MsiExec.exe /I{CODE}"),
            key: format!(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{CODE}"),
            ..App::default()
        }
    }

    #[test]
    fn ambiguous_installations_supply_no_links() {
        let root = Path::new(r"c:\program files");
        let menu = Path::new(r"c:\shared\programs");
        assert_eq!(layout(&package(), root, menu).unwrap().len(), 3);
        for bad in [
            App {
                publisher: "Another".into(),
                ..package()
            },
            App {
                name: "Node.js Beta".into(),
                ..package()
            },
            App {
                shared: "Node.js LTS".into(),
                ..package()
            },
            App {
                location: r"C:\Different".into(),
                ..package()
            },
            App {
                protected: true,
                ..package()
            },
            App {
                uninstall: "MsiExec.exe /x{11223344-5566-7788-99AA-BBCCDDEEFF00}".into(),
                ..package()
            },
        ] {
            assert!(layout(&bad, root, menu).is_none());
        }
    }

    #[test]
    fn a_shell_path_is_never_proof() {
        let root = Path::new(r"c:\program files");
        let menu = Path::new(r"c:\shared\programs");
        let links = layout(&package(), root, menu).unwrap();
        let launch = &links[1];
        let cmd =
            reference_path(&crate::native::system().join("cmd.exe").to_string_lossy()).unwrap();
        let ok = r#"/k "C:\Program Files\nodejs\nodevars.bat""#;
        assert!(launch.exact(&launch.path, &cmd, ok));
        assert_ne!(launch.owned, cmd);
        assert!(!launch.exact(&launch.path, Path::new(r"c:\custom\cmd.exe"), ok));
        assert!(!launch.exact(&menu.join("other.lnk"), &cmd, ok));
        assert!(!launch.exact(&links[2].path, &cmd, ok));
        for other in [
            "",
            "/k",
            r#"/k "C:\Program Files\nodejs Beta\nodevars.bat""#,
            r#"/k "C:\Program Files\nodejs\nodevars.bat" extra"#,
            r#"/k "C:\Users\LabUser\document.txt""#,
        ] {
            assert!(!launch.exact(&launch.path, &cmd, other));
        }
    }

    #[test]
    fn missing_install_location_requires_both_declared_paths() {
        let root = Path::new(r"c:\program files");
        let menu = Path::new(r"c:\shared\programs");
        let mut a = App {
            id: "HKLM32:HandBrake".into(),
            version: "1.11.2".into(),
            name: "HandBrake 1.11.2".into(),
            key: r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\HandBrake"
                .into(),
            kind: "EXE".into(),
            scope: "PC · 32 bits".into(),
            inferred_metadata: true,
            location: r"C:\Program Files\HandBrake".into(),
            icon: r"C:\Program Files\HandBrake\HandBrake.exe".into(),
            uninstall: r"C:\Program Files\HandBrake\uninst.exe".into(),
            ..App::default()
        };
        let link = layout(&a, root, menu).unwrap().pop().unwrap();
        assert!(link.exact(&link.path, &link.owned, ""));
        assert!(!link.exact(&link.path, &link.owned, "movie.mp4"));
        a.icon = r"C:\Other\HandBrake.exe".into();
        assert!(layout(&a, root, menu).is_none());
    }
}
