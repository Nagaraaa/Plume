//! Recognize a small set of user profile layouts. An alias can
//! show a hint. Moving it additionally requires a live pre-uninstall record,
//! an exclusive installation and an unchanged, fully understood profile.
mod dedicated;

use super::{bind, hex, App, Kind, Proof, Record};
use crate::{
    cleanup::{self, envpath, Item},
    empty_install, fingerprint, inventory, reviewed, shortcuts,
};
use quick_xml::{events::Event, Reader};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use windows_sys::Win32::UI::Shell::{CSIDL_APPDATA, CSIDL_LOCAL_APPDATA};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Product {
    KeePass,
    Vlc,
    Notepad,
    Greenshot,
    GreenshotLocal,
    Mpc,
    Heidi,
}

const PRODUCTS: [Product; 7] = [
    Product::KeePass,
    Product::Vlc,
    Product::Notepad,
    Product::Greenshot,
    Product::GreenshotLocal,
    Product::Mpc,
    Product::Heidi,
];
const KEEP: &str = "Données personnelles possibles";
const KEE_XML: &str = "KeePass.config.xml";
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_PROFILE: u64 = 8 * 1024 * 1024;

impl Product {
    fn folder(self) -> &'static str {
        match self {
            Self::KeePass => "KeePass",
            Self::Vlc => "vlc",
            Self::Notepad => "Notepad++",
            Self::Greenshot | Self::GreenshotLocal => "Greenshot",
            Self::Mpc => "MPC-HC",
            Self::Heidi => "HeidiSQL",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::GreenshotLocal => "Journal de l’application",
            Self::Mpc => "Liste de lecture de l’application",
            Self::Heidi => "Dossier de profil vide",
            _ => "Préférences de l’application",
        }
    }

    fn layouts(self) -> impl Iterator<Item = Self> {
        std::iter::once(self).chain((self == Self::Greenshot).then_some(Self::GreenshotLocal))
    }

    pub(super) fn belongs_to(self, app: &App) -> bool {
        Self::identify(app).is_some_and(|p| p.layouts().any(|layout| layout == self))
    }

    pub(super) fn path(self) -> PathBuf {
        let root = if self == Self::GreenshotLocal {
            "LOCALAPPDATA"
        } else {
            "APPDATA"
        };
        envpath(root).join(self.folder())
    }

    pub(super) fn at(path: &Path) -> Option<Self> {
        PRODUCTS.into_iter().find(|p| p.path() == path)
    }

    // DisplayName and executable names alone are not authorization. Require
    // the original machine registration, architecture, publisher and version.
    pub(super) fn identify(app: &App) -> Option<Self> {
        if app.kind != "EXE"
            || app.protected
            || app.missing
            || !app.shared.is_empty()
            || !app.family.is_empty()
            || app.version.len() > 32
            || !app.version.contains('.')
            || !app
                .version
                .split('.')
                .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
        {
            return None;
        }
        let (tag, id) = app.id.split_once(':')?;
        let view = match (tag, app.scope.as_str()) {
            ("HKLM", "PC") => "",
            ("HKLM32", "PC · 32 bits") => r"WOW6432Node\",
            _ => return None,
        };
        if app.key
            != format!(r"HKLM\Software\{view}Microsoft\Windows\CurrentVersion\Uninstall\{id}")
        {
            return None;
        }
        match (app.id.as_str(), app.publisher.as_str(), app.name.as_str()) {
            ("HKLM32:KeePassPasswordSafe2_is1", "Dominik Reichl", name)
                if app.version.starts_with("2.")
                    && name == format!("KeePass Password Safe {}", app.version) =>
            {
                Some(Self::KeePass)
            }
            ("HKLM:VLC media player", "VideoLAN", "VLC media player")
                if app.version.starts_with("3.") =>
            {
                Some(Self::Vlc)
            }
            ("HKLM:Notepad++", "Notepad++ Team", "Notepad++ (64-bit x64)")
                if app.version.starts_with("8.") =>
            {
                Some(Self::Notepad)
            }
            ("HKLM:Greenshot_is1", "Greenshot", name)
                if !app.inferred_metadata
                    && app.version.starts_with("1.3.")
                    && name == format!("Greenshot {}", app.version) =>
            {
                Some(Self::Greenshot)
            }
            ("HKLM:{2ACBF1FA-F5C3-4B19-A774-B22A31F231B9}_is1", "MPC-HC Team", name)
                if !app.inferred_metadata
                    && app.version.starts_with("2.")
                    && name == format!("MPC-HC {} (64-bit)", app.version) =>
            {
                Some(Self::Mpc)
            }
            ("HKLM:HeidiSQL_is1", "Ansgar Becker", name)
                if !app.inferred_metadata
                    && app.version.starts_with("12.")
                    && name == format!("HeidiSQL {}", app.version) =>
            {
                Some(Self::Heidi)
            }
            _ => None,
        }
    }

    fn executable(self, app: &App, programs: &Path) -> Option<PathBuf> {
        let (dir, executable, uninstaller) = match self {
            Self::KeePass => ("KeePass Password Safe 2", "KeePass.exe", "unins000.exe"),
            Self::Vlc => (r"VideoLAN\VLC", "vlc.exe", "uninstall.exe"),
            Self::Notepad => ("Notepad++", "notepad++.exe", "uninstall.exe"),
            Self::Greenshot | Self::GreenshotLocal => {
                ("Greenshot", "Greenshot.exe", "unins000.exe")
            }
            Self::Mpc => ("MPC-HC", "mpc-hc64.exe", "unins000.exe"),
            Self::Heidi => ("HeidiSQL", "heidisql.exe", "unins000.exe"),
        };
        let dir = programs.join(dir);
        let exe = dir.join(executable);
        let remove = dir.join(uninstaller);
        let (plan, args) = app.plan().ok()?;
        // Notepad++ can omit InstallLocation. In that case the catalogue's
        // inferred path must still agree with BOTH registered executable paths.
        let icon = app.icon.strip_suffix(",0").unwrap_or(&app.icon);
        let icon = icon
            .strip_prefix('"')
            .and_then(|i| i.strip_suffix('"'))
            .unwrap_or(icon);
        if !args.is_empty()
            || !dir
                .to_str()?
                .eq_ignore_ascii_case(app.location.trim_end_matches('\\'))
            || !remove.to_str()?.eq_ignore_ascii_case(&plan)
            || !exe.to_str()?.eq_ignore_ascii_case(icon)
            || ![&exe, &remove]
                .iter()
                .all(|p| fingerprint::valid_path(p) && cleanup::plain(p) && p.is_file())
        {
            return None;
        }
        inventory::reference_path(exe.to_str()?)
    }

    pub(super) fn peer(self, app: &App, current: &[App]) -> bool {
        let token = inventory::compact(self.folder());
        current.iter().filter(|a| a.id != app.id).any(|a| {
            [&a.id, &a.name, &a.location, &a.icon, &a.uninstall]
                .iter()
                .any(|value| {
                    let name = inventory::compact(value);
                    name.contains(&token)
                        || (self == Self::Mpc
                            && (name.contains("mediaplayerclassic") || name.contains("mpcbe")))
                })
                && !(self == Self::KeePass && separate_keepassxc(app, a))
        })
    }

    pub(super) fn capture(self, app: &App) -> Option<Proof> {
        if reviewed::known_folder(CSIDL_APPDATA)? != envpath("APPDATA")
            || (self == Self::Greenshot
                && reviewed::known_folder(CSIDL_LOCAL_APPDATA)? != envpath("LOCALAPPDATA"))
            || !self.layouts().any(|product| product.path().is_dir())
        {
            return None;
        }
        self.capture_at(
            app,
            &empty_install::program_files(false)?,
            &inventory::desktop(),
        )
    }

    pub(super) fn capture_at(self, app: &App, programs: &Path, current: &[App]) -> Option<Proof> {
        let exe = self.executable(app, programs)?;
        if !shortcuts::exclusive_install(app, &exe, current) || self.peer(app, current) {
            return None;
        }
        let records: Vec<_> = self
            .layouts()
            .filter_map(|product| {
                let path = product.path();
                let hash = bind(&path, &product.hash(&path, Some(&app.version))?)?;
                let record = Record {
                    kind: Kind::Profile(product),
                    path,
                    hash,
                    declaration: None,
                };
                record.exclusive(app, current).then_some(record)
            })
            .collect();
        (!records.is_empty()).then_some(Proof { exe, records })
    }

    // checked_tree keeps the profile, every ancestor and all children pinned.
    // Hash a sorted projection so that the *empty* themes directory removed by
    // the Notepad++ uninstaller may be absent afterwards. No file is omitted.
    pub(super) fn hash(self, path: &Path, before: Option<&str>) -> Option<String> {
        if !fingerprint::valid_path(path) || !cleanup::plain(path) {
            return None;
        }
        if matches!(
            self,
            Self::Greenshot | Self::GreenshotLocal | Self::Mpc | Self::Heidi
        ) {
            return dedicated::hash(self, path, before);
        }
        let mut entries = BTreeMap::new();
        let mut budget = MAX_PROFILE;
        fingerprint::checked_tree(path, MAX_PROFILE, |relative, directory| {
            if entries.is_empty() && !empty_install::no_streams(path) {
                return None;
            }
            let name = relative.to_str()?;
            let file = path.join(relative);
            if directory {
                if !empty_install::no_streams(&file) {
                    return None;
                }
                match (self, name) {
                    // This directory is included in the hash. No nested path
                    // below it is accepted, even if a dump appears later.
                    (Self::Vlc, "crashdump") => {}
                    (Self::Notepad, "themes") if before.is_some() => return Some(true),
                    (
                        Self::Notepad,
                        "backup" | "plugins" | r"plugins\config" | "userDefineLangs",
                    ) => {}
                    _ => return None,
                }
                entries.insert(name.to_owned(), None);
            } else {
                if !self.permits(name) || !fingerprint::unnamed_only(&file) {
                    return None;
                }
                let mut bytes = vec![];
                File::open(file)
                    .ok()?
                    .take(MAX_FILE.min(budget) + 1)
                    .read_to_end(&mut bytes)
                    .ok()?;
                budget = budget.checked_sub(bytes.len() as u64)?;
                if bytes.len() as u64 > MAX_FILE || !self.recognizes(name, &bytes, before) {
                    return None;
                }
                entries.insert(name.to_owned(), Some(Sha256::digest(&bytes)));
            }
            Some(true)
        })
        .ok()?;
        if !self
            .required()
            .iter()
            .all(|name| entries.contains_key(*name))
        {
            return None;
        }
        let mut digest = Sha256::new();
        digest.update(b"Plume/roaming/v1\0");
        for (name, value) in entries {
            digest.update(name.as_bytes());
            digest.update([0, value.is_some() as u8]);
            if let Some(hash) = value {
                digest.update(hash);
            }
        }
        Some(hex(&digest.finalize()))
    }

    fn required(self) -> &'static [&'static str] {
        match self {
            Self::KeePass => &[KEE_XML],
            Self::Vlc => &["vlcrc", "vlc-qt-interface.ini"],
            Self::Notepad => &["config.xml", "session.xml", "shortcuts.xml"],
            Self::Greenshot => &["Greenshot.ini"],
            Self::GreenshotLocal => &["Greenshot.log", "greenshot.png"],
            Self::Mpc => &["default.mpcpl"],
            Self::Heidi => &[],
        }
    }

    fn permits(self, name: &str) -> bool {
        self.required().contains(&name)
            || match self {
                Self::KeePass
                | Self::Greenshot
                | Self::GreenshotLocal
                | Self::Mpc
                | Self::Heidi => false,
                Self::Vlc => name == "ml.xspf",
                Self::Notepad => matches!(
                    name,
                    "contextMenu.xml"
                        | "langs.xml"
                        | "stylers.xml"
                        | "session.xml.inCaseOfCorruption.bak"
                        | "tabContextMenu_example.xml"
                        | "toolbarButtonsConf_example.xml"
                        | r"plugins\config\converter.ini"
                        | r"userDefineLangs\markdown._preinstalled.udl.xml"
                        | r"userDefineLangs\markdown._preinstalled_DM.udl.xml"
                ),
            }
    }

    fn recognizes(self, name: &str, bytes: &[u8], before: Option<&str>) -> bool {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if bytes.is_empty() || bytes.contains(&0) {
            return false;
        }
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        match self {
            Self::Greenshot | Self::GreenshotLocal | Self::Mpc | Self::Heidi => false,
            Self::KeePass => {
                xml(bytes, "Configuration")
                    && text.contains("<PreferUserConfiguration>")
                    && text.contains("<OmitItemsWithDefaultValues>")
                    && text.contains("<Application>")
                    && before.is_none_or(|v| text.contains(&format!("<Version>{v}</Version>")))
            }
            Self::Vlc => match name {
                "vlcrc" => {
                    let mut lines = text.lines();
                    lines.next() == Some("###")
                        && lines
                            .next()
                            .and_then(|s| s.strip_prefix("###  vlc "))
                            .is_some_and(|version| {
                                version.starts_with("3.")
                                    && before.is_none_or(|v| v == version.trim())
                            })
                        && text.contains("[visual]")
                }
                "vlc-qt-interface.ini" => {
                    text.lines().any(|s| s == "[MainWindow]")
                        && text.lines().any(|s| s == "[General]")
                }
                "ml.xspf" => {
                    xml(bytes, "playlist")
                        && text
                            .contains(r#"xmlns:vlc="http://www.videolan.org/vlc/playlist/ns/0/""#)
                        && text
                            .split_once("<trackList>")
                            .and_then(|(_, s)| s.split_once("</trackList>"))
                            .is_some_and(|(tracks, _)| tracks.trim().is_empty())
                }
                _ => false,
            },
            Self::Notepad => {
                if name == r"plugins\config\converter.ini" {
                    return text.contains("Notepad++") && text.contains("ASCII");
                }
                xml(bytes, "NotepadPlus")
                    && match name {
                        "config.xml" => text.contains("<GUIConfigs>"),
                        "session.xml" | "session.xml.inCaseOfCorruption.bak" => {
                            text.contains("<Session ")
                        }
                        _ => true,
                    }
            }
        }
    }
}

// A common prefix does not make KeePassXC a second installation of KeePass.
// Only disregard it when its own machine registration, binary and separate
// Roaming folder all agree. Re-evaluated at capture, scan and confirmation.
fn separate_keepassxc(target: &App, other: &App) -> bool {
    let Some(code) = other
        .id
        .strip_prefix("HKLM:")
        .filter(|c| inventory::guid(c))
    else {
        return false;
    };
    if other.name != "KeePassXC"
        || other.publisher != "KeePassXC Team"
        || other.kind != "MSI"
        || other.scope != "PC"
        || !other.version.starts_with("2.")
        || !other
            .version
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
        || other.protected
        || other.missing
        || !other.shared.is_empty()
        || !other.family.is_empty()
        || !other.icon.is_empty()
        || other.key != format!(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{code}")
        || !other
            .uninstall
            .eq_ignore_ascii_case(&format!("MsiExec.exe /X{code}"))
    {
        return false;
    }
    let Some(programs) = Path::new(&target.location).parent() else {
        return false;
    };
    let install = programs.join("KeePassXC");
    let exe = install.join("KeePassXC.exe");
    let profile = envpath("APPDATA").join("KeePassXC");
    install
        .to_str()
        .is_some_and(|p| p.eq_ignore_ascii_case(other.location.trim_end_matches('\\')))
        && fingerprint::valid_path(&exe)
        && cleanup::plain(&exe)
        && exe.is_file()
        && cleanup::plain(&profile)
        && profile.is_dir()
}

// Read the XML as data only. Do not resolve DTDs or external entities.
fn xml(bytes: &[u8], root: &str) -> bool {
    let mut reader = Reader::from_reader(bytes);
    let mut depth = 0;
    let mut seen = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(node)) => {
                if depth == 0 && (seen || node.name().as_ref() != root) {
                    return false;
                }
                if depth >= 64 {
                    return false;
                }
                seen = true;
                depth += 1;
            }
            Ok(Event::End(_)) if depth > 0 => depth -= 1,
            Ok(Event::Eof) => return seen && depth == 0,
            Ok(Event::Text(txt)) if depth == 0 && txt.trim().is_empty() => {}
            Ok(Event::Decl(_) | Event::Comment(_)) => {}
            Ok(Event::Text(_) | Event::Empty(_) | Event::CData(_) | Event::GeneralRef(_))
                if depth > 0 => {}
            _ => return false,
        }
    }
}

// Protect exact-name matches too, including a manual search without a receipt.
pub(super) fn reserved(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    PRODUCTS
        .iter()
        .any(|p| p.folder().eq_ignore_ascii_case(name))
        || name.eq_ignore_ascii_case("VLC media player")
        || name
            .to_ascii_lowercase()
            .starts_with("keepass password safe ")
        || name.to_ascii_lowercase().starts_with("notepad++ (")
}

pub(crate) fn hint(rows: &mut Vec<Item>, app: &App, current: &[App]) {
    let Some(product) = Product::identify(app) else {
        return;
    };
    for layout in product.layouts() {
        hint_layout(rows, app, current, layout);
    }
}

fn hint_layout(rows: &mut Vec<Item>, app: &App, current: &[App], product: Product) {
    let path = product.path();
    if !cleanup::plain(&path)
        || !path.is_dir()
        || product
            .required()
            .first()
            .is_some_and(|file| !path.join(file).is_file())
    {
        return;
    }
    let reason = if product.peer(app, current) {
        // A plausible second user of the same settings is a reason to keep
        // them. Do not even suggest a path owned by a different installation.
        if product != Product::KeePass
            || !path
                .to_str()
                .and_then(inventory::reference_path)
                .is_some_and(|dir| shortcuts::exclusive_directory(app, &dir, current))
            || product.hash(&path, Some(&app.version)).is_none()
        {
            return;
        }
        "Autre application inscrite"
    } else {
        KEEP
    };
    if let Some(existing) = rows.iter_mut().find(|row| Path::new(&row.path) == path) {
        if existing.category == "Dossier" && !existing.reviewed && !existing.system_bin {
            existing.note = reason.into();
            existing.movable = false;
        } else if existing.category == "Emplacement"
            && existing.note == "Nom dérivé ou données partagées · lecture seule"
            && !existing.movable
            && !existing.partial
            && !existing.reviewed
            && !existing.system_bin
        {
            // Versioned-name hints have no size or fingerprint. Measure the
            // real directory first, still locked until the receipt is checked.
            if let Some(measured) = cleanup::inspect(path, "Dossier", reason, false) {
                *existing = measured;
            }
        }
    } else if let Some(row) = cleanup::inspect(path, "Dossier", reason, false) {
        rows.push(row);
    }
}
