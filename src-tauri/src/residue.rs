//! User-scoped residues. Keep the pre-uninstall evidence in the receipt, never
//! infer ownership from a display name, a directory extension or the UI.
mod low;
mod profiles;
mod temporary;

pub(crate) use profiles::{hint as profile_hint, theme_hint};

use crate::{
    cleanup::{self, envpath, Item},
    fingerprint,
    inventory::{self, App, ReferenceTarget},
    scope, shortcuts, Res,
};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    io::Read,
    path::{Path, PathBuf},
};

const PREFIX: &str = "profile-v1:";
const LIMIT: u64 = 32 * 1024 * 1024;
const SETTINGS: &str = "SumatraPDF-settings.txt";
const CACHE: &str = "sumatrapdfcache";
const INVALID: &str = "Une application a changé. Relancez l’analyse.";

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut result, "{byte:02x}").expect("write string");
    }
    result
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Kind {
    Install,
    Local,
    Low,
    Temporary,
    Roaming,
    Profile(profiles::Product),
    Thumbnails,
    Settings,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Install => "Dossier d’installation vérifié",
            Self::Local => "Cache de l’application",
            Self::Low => "Cache local vérifié",
            Self::Temporary => "Cache temporaire vérifié",
            Self::Profile(product) => product.label(),
            Self::Roaming => "Préférences de l’application",
            Self::Thumbnails => "Cache de miniatures",
            Self::Settings => "Préférences de l’application",
        }
    }

    fn category(self) -> &'static str {
        match self {
            Self::Settings => "Réglages",
            _ => "Dossier",
        }
    }

    fn path(self, name: &str) -> PathBuf {
        let local = envpath("LOCALAPPDATA");
        match self {
            Self::Install => local.join("Programs").join(name),
            Self::Local => local.join(name),
            Self::Low => envpath("USERPROFILE").join(r"AppData\LocalLow").join(name),
            Self::Temporary => local.join("Temp").join(name),
            Self::Roaming => envpath("APPDATA").join(name),
            Self::Profile(product) => product.path(),
            Self::Thumbnails => local.join("SumatraPDF").join(CACHE),
            Self::Settings => local.join("SumatraPDF").join(SETTINGS),
        }
    }
}

fn thumbnail(name: &str) -> bool {
    name.strip_suffix(".png")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit()))
}

fn settings_format(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}');
    text.starts_with("# For documentation, see https://www.sumatrapdfreader.org/settings/")
        && !text.contains('\0')
        && ["DefaultDisplayMode = ", "DefaultZoom = "]
            .iter()
            .all(|prefix| text.lines().any(|line| line.starts_with(prefix)))
}

fn png(path: &Path) -> bool {
    fingerprint::with_pinned_file(path, |mut file| {
        let mut header = [0_u8; 16];
        file.read_exact(&mut header).map_err(|_| INVALID)?;
        Ok(header == *b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
    })
    .unwrap_or(false)
}

fn cache_entry(relative: &Path, directory: bool) -> bool {
    if directory {
        return relative == Path::new("Cache");
    }
    relative.parent() == Some(Path::new("Cache"))
        && relative
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| {
                matches!(name, "cache.bin" | "index.dat" | "items.bin" | "cache.dat")
                    || name.split_once('.').is_some_and(|(key, ext)| {
                        matches!(key.len(), 32 | 40 | 64)
                            && key.bytes().all(|c| c.is_ascii_hexdigit())
                            && matches!(ext, "bin" | "dat" | "cache")
                    })
            })
}

pub(crate) fn install_entry(name: &str, primary: Option<&str>) -> Option<bool> {
    if primary.is_some_and(|s| name.eq_ignore_ascii_case(s)) {
        return Some(false);
    }
    matches!(
        name.to_ascii_lowercase().as_str(),
        "uninstall.exe" | "index.dat" | "cache.dat" | "install.log" | "uninstall.log"
    )
    .then_some(true)
}

// No unrecognized file, subdirectory or hard link is allowed. Hash the exact expected
// remainder before starting the vendor's uninstaller, omitting only the app EXE.
fn content_hash(kind: Kind, path: &Path, primary: Option<&str>) -> Option<String> {
    if !fingerprint::valid_path(path) || !cleanup::plain(path) {
        return None;
    }
    if kind == Kind::Settings {
        return fingerprint::with_pinned_file(path, |file| {
            let mut bytes = vec![];
            file.take(1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| INVALID)?;
            if bytes.len() > 1024 * 1024 || !settings_format(&bytes) {
                return Err(INVALID.into());
            }
            Ok(hex(&Sha256::digest(&bytes)))
        })
        .ok();
    }
    let mut count = 0;
    let mut skipped = false;
    let hash = fingerprint::checked_tree(path, LIMIT, |relative, directory| {
        if kind == Kind::Low {
            // Both the cache and its parent are pinned by checked_tree here.
            // The hash covers the primary data stream only.
            if count != 0
                || !low::cache_file(relative, directory)
                || !crate::empty_install::no_streams(path)
                || !fingerprint::unnamed_only(&path.join(relative))
            {
                return None;
            }
            count += 1;
            return Some(true);
        }
        if kind == Kind::Local {
            if !cache_entry(relative, directory) {
                return None;
            }
            count += usize::from(!directory);
            return Some(true);
        }
        if directory || relative.components().count() != 1 {
            return None;
        }
        let name = relative.to_str()?;
        let include = match kind {
            Kind::Install => install_entry(name, primary)?,
            Kind::Local | Kind::Low | Kind::Temporary | Kind::Profile(_) => return None,
            Kind::Roaming => {
                matches!(name, "prefs.ini" | "preferences.ini" | "settings.ini").then_some(true)?
            }
            Kind::Thumbnails => (thumbnail(name) && png(&path.join(relative))).then_some(true)?,
            Kind::Settings => return None,
        };
        if include {
            count += 1;
        } else if std::mem::replace(&mut skipped, true) {
            return None;
        }
        Some(include)
    })
    .ok()?;
    (count > 0 && skipped == primary.is_some()).then_some(hash)
}

fn digest(kind: Kind, origin: &Path, content: &Path, primary: Option<&str>) -> Option<String> {
    let tree = match kind {
        Kind::Temporary => temporary::hash(content, origin.file_name()?.to_str()?)?,
        Kind::Profile(product) => product.hash(content, None)?,
        _ => content_hash(kind, content, primary)?,
    };
    bind(origin, &tree)
}

fn bind(origin: &Path, tree: &str) -> Option<String> {
    let mut hash = Sha256::new();
    hash.update(PREFIX);
    hash.update(origin.to_str()?.as_bytes());
    hash.update([0]);
    hash.update(tree);
    Some(format!("{PREFIX}{}", hex(&hash.finalize())))
}

pub(crate) fn verified(item: &Item) -> bool {
    matches!(item.category.as_str(), "Dossier" | "Réglages") && item.digest.starts_with(PREFIX)
}

fn kind_of(item: &Item) -> Option<Kind> {
    let path = Path::new(&item.path);
    [
        Kind::Install,
        Kind::Local,
        Kind::Low,
        Kind::Temporary,
        Kind::Roaming,
        Kind::Thumbnails,
        Kind::Settings,
    ]
    .into_iter()
    .find(|&kind| {
        path == kind.path(&item.name)
            && kind.category() == item.category
            && (kind.label() == item.note || (kind == Kind::Low && item.note == low::COPY))
            && (kind != Kind::Low || low::known_parent(path))
            && (kind != Kind::Temporary || temporary::known_parent(path))
            && (kind != Kind::Install || scope::is_program_folder(path))
            && (matches!(kind, Kind::Settings | Kind::Thumbnails)
                || (scope::profile_product(&item.name) && scope::retained_folder(path).is_none()))
    })
}

// No owner was persisted in v1. The original catalogue IDs for these
// three products were fixed. Use them only as vetoes on older restores.
pub(crate) fn older_product(item: &Item) -> Option<(&'static str, &'static str)> {
    if item.safety.is_some() || !verified(item) {
        return None;
    }
    match profiles::Product::at(Path::new(&item.path))? {
        profiles::Product::Notepad => Some(("HKLM:Notepad++", "Notepad++")),
        profiles::Product::KeePass => Some(("HKLM32:KeePassPasswordSafe2_is1", "KeePass")),
        profiles::Product::Vlc => Some(("HKLM:VLC media player", "VLC media player")),
        _ => None,
    }
}

pub(crate) fn validate(item: &Item, content: &Path) -> bool {
    let origin = Path::new(&item.path);
    let unchanged = |kind| digest(kind, origin, content, None).as_ref() == Some(&item.digest);
    item.movable
        && !item.partial
        && !item.system_bin
        && !item.reviewed
        && verified(item)
        && origin.file_name().and_then(|n| n.to_str()) == Some(&item.name)
        // Keep the older generic settings digest restorable on a name collision.
        && (profiles::Product::at(origin).is_some_and(|product| {
            let kind = Kind::Profile(product);
            if product==profiles::Product::Theme && !temporary::known_parent(origin){return false;}
            if item.category != kind.category() || item.note != kind.label() { return false; }
            if origin != content && older_product(item).is_some()
                && cleanup::vault().is_ok_and(|base| base.join(&item.id).join("contenu") == content)
            {
                return product.recovery_hash(content)
                    .and_then(|tree| bind(origin, &tree)).as_ref() == Some(&item.digest)
            }
            unchanged(kind)
        }) || kind_of(item).is_some_and(unchanged))
}

struct Record {
    object: [u32; 3],
    kind: Kind,
    path: PathBuf,
    hash: String,
    declaration: Option<low::Declaration>,
}

pub(crate) struct Proof {
    exe: PathBuf,
    records: Vec<Record>,
}

fn pdf(app: &App) -> bool {
    app.id == "HKCU:SumatraPDF"
        && app.name == "SumatraPDF"
        && app.publisher == "Krzysztof Kowalczyk"
}

fn pdf_peer(app: &App, current: &[App]) -> bool {
    pdf(app)
        && current.iter().any(|other| {
            other.id != app.id
                && (inventory::compact(&other.name).contains("sumatrapdf")
                    || other.icon.to_lowercase().contains("sumatrapdf.exe")
                    || other.uninstall.to_lowercase().contains("sumatrapdf.exe"))
        })
}

pub(crate) fn capture(app: &App) -> Option<Proof> {
    if let Some(product) = profiles::Product::identify(app) {
        return product.capture(app);
    }
    if app.kind != "EXE"
        || app.inferred_metadata
        || app.protected
        || app.missing
        || !app.shared.is_empty()
        || !scope::profile_product(&app.name)
        || !cleanup::allowed_name(&app.publisher)
        || inventory::compact(&app.name) == inventory::compact(&app.publisher)
    {
        return None;
    }
    let dir = match app.scope.as_str() {
        "Session" if app.id.strip_prefix("HKCU:")? == crate::registry::orphan_leaf(&app.key)? => {
            Kind::Install.path(&app.name)
        }
        "PC" => low::machine_dir(app)?,
        _ => return None,
    };
    if dir != Path::new(app.location.trim_end_matches('\\'))
        || !fingerprint::valid_path(&dir)
        || scope::retained_folder(&dir).is_some()
        || !cleanup::plain(&dir)
    {
        return None;
    }
    let folder = inventory::reference_path(dir.to_str()?)?;
    let exe = ReferenceTarget::icon_executable(&app.icon)?;
    let uninstall = inventory::reference_path(&app.plan().ok()?.0)?;
    if exe.parent()? != folder
        || uninstall.parent()? != folder
        || exe.file_stem()?.to_str()? != inventory::compact(&app.name)
        || !cleanup::plain(&exe)
        || !exe.is_file()
    {
        return None;
    }
    let mut records = vec![];
    let mut remember = |kind: Kind, skip| {
        let path = kind.path(&app.name);
        if let (Some(object), Some(hash)) = (
            fingerprint::object_id(&path),
            digest(kind, &path, &path, skip),
        ) {
            records.push(Record {
                object,
                kind,
                path,
                hash,
                declaration: None,
            });
        }
    };
    if app.scope == "Session" && pdf(app) && uninstall == exe {
        remember(Kind::Thumbnails, None);
        remember(Kind::Settings, None);
    } else if uninstall != exe && !app.name.eq_ignore_ascii_case("SumatraPDF") {
        if app.scope == "Session" {
            if uninstall.file_name()? == "uninstall.exe" {
                remember(Kind::Install, Some(exe.file_name()?.to_str()?));
            }
            remember(Kind::Local, None);
            if !profiles::reserved(&Kind::Roaming.path(&app.name)) {
                remember(Kind::Roaming, None);
            }
        }
        records.extend(low::capture(app, &uninstall));
    }
    if records.is_empty() {
        return None;
    }
    let current = inventory::desktop();
    if pdf_peer(app, &current) || !shortcuts::exclusive_install(app, &exe, &current) {
        return None;
    }
    records.retain(|record| record.exclusive(app, &current));
    if let Some(record) = temporary::capture(app, &records, &current) {
        records.push(record);
    }
    if records.is_empty() {
        return None;
    }
    Some(Proof { exe, records })
}

impl Proof {
    fn valid(&self, app: &App, current: &[App]) -> bool {
        crate::reviewed::unique(app, current)
            && !pdf_peer(app, current)
            && shortcuts::executable_absent(&self.exe)
            && shortcuts::exclusive_install(app, &self.exe, current)
    }
}

impl Record {
    fn exclusive(&self, app: &App, current: &[App]) -> bool {
        if let Kind::Profile(product) = self.kind {
            if !product.belongs_to(app) || product.peer(app, current) {
                return false;
            }
        }
        if matches!(self.kind, Kind::Low | Kind::Temporary)
            && !low::exclusive(app, &self.path, current)
        {
            return false;
        }
        let exclusive = |path: &Path| {
            path.to_str()
                .and_then(inventory::reference_path)
                .is_some_and(|dir| shortcuts::exclusive_directory(app, &dir, current))
        };
        if self.kind == Kind::Low
            && self
                .declaration
                .as_ref()
                .is_some_and(low::Declaration::is_copy)
            && (!exclusive(&Kind::Local.path(&app.name))
                || !exclusive(&Kind::Roaming.path(&app.name)))
        {
            return false;
        }
        let folder = if matches!(self.kind, Kind::Thumbnails | Kind::Settings) {
            if !pdf(app) {
                return false;
            }
            self.path.parent()
        } else {
            Some(self.path.as_path())
        };
        folder.is_some_and(exclusive)
    }

    fn item(&self, app: &App, current: &[App], records: &[Record]) -> Option<Item> {
        let kind = self.kind;
        if self.path != kind.path(&app.name)
            || !self.exclusive(app, current)
            || fingerprint::object_id(&self.path)? != self.object
        {
            return None;
        }
        if matches!(kind,Kind::Profile(product) if !product.removed()) {
            return None;
        }
        if kind == Kind::Low && !self.declaration.as_ref()?.valid(app, &self.path) {
            return None;
        }
        if kind == Kind::Temporary && !temporary::corroborated(app, records, current) {
            return None;
        }
        let mut item = cleanup::inspect(self.path.clone(), kind.category(), kind.label(), true)?;
        if kind == Kind::Low && self.declaration.as_ref()?.is_copy() {
            item.note = low::COPY.into();
        }
        item.digest.clone_from(&self.hash);
        validate(&item, &self.path).then_some(item)
    }
}

pub(crate) fn restrict(rows: &mut [Item]) {
    // The profile can contain user files or an unknown cache format. Never fall
    // back to moving it wholesale when a narrower proof is missing or stale.
    let local = envpath("LOCALAPPDATA");
    let roaming = envpath("APPDATA");
    for row in rows
        .iter_mut()
        .filter(|r| r.category == "Dossier" && r.movable && !r.reviewed && !r.system_bin)
    {
        let root = Path::new(&row.path);
        let local_profile = root.parent() == Some(local.as_path())
            && (row.name.eq_ignore_ascii_case("SumatraPDF")
                || root.join("Cache").try_exists().unwrap_or(true));
        if profiles::reserved(root)
            || local_profile
            || (root.parent() == Some(roaming.as_path())
                && ["prefs.ini", "preferences.ini", "settings.ini"]
                    .iter()
                    .any(|name| root.join(name).try_exists().unwrap_or(true)))
        {
            row.movable = false;
            row.note = "Données personnelles possibles".into();
        }
    }
}

pub(crate) fn offer(rows: &mut Vec<Item>, app: &App, current: &[App], proof: Option<&Proof>) {
    let Some(proof) = proof.filter(|p| p.valid(app, current)) else {
        return;
    };
    for record in &proof.records {
        // Only corroborate advanced-scan locations when this scan found them.
        if matches!(record.kind, Kind::Low | Kind::Temporary)
            && !rows.iter().any(|row| Path::new(&row.path) == record.path)
        {
            continue;
        }
        let Some(item) = record.item(app, current, &proof.records) else {
            continue;
        };
        match record.kind {
            Kind::Install
            | Kind::Local
            | Kind::Roaming
            | Kind::Low
            | Kind::Temporary
            | Kind::Profile(_) => {
                if let Some(existing) = rows.iter_mut().find(|row| {
                    (if record.kind == Kind::Install {
                        row.category == "Installation"
                    } else if record.kind == Kind::Low {
                        row.category == "Emplacement"
                            && row.note == "Nom du produit · lecture seule"
                    } else if record.kind == Kind::Temporary {
                        row.category == "Emplacement"
                            && row.note == "Dossier temporaire · nom exact · lecture seule"
                    } else {
                        row.category == "Dossier" && row.note == "Données personnelles possibles"
                    }) && !row.partial
                        && !row.movable
                        && !row.reviewed
                        && !row.system_bin
                        && row.path.trim_end_matches('\\') == item.path
                }) {
                    *existing = item;
                    if record.kind == Kind::Low
                        && !record
                            .declaration
                            .as_ref()
                            .is_some_and(low::Declaration::is_copy)
                    {
                        let anchor = format!(r"HKCU\Software\{}\{}", app.publisher, app.name);
                        if let Some(key) = rows.iter_mut().find(|row| {
                            row.movable && row.category == "Registre" && row.path == anchor
                        }) {
                            key.note = "Réglages du cache".into();
                        }
                    }
                }
            }
            _ => {
                let root = record.path.parent().unwrap();
                // Only replace an exact, complete parent discovered in this scan.
                if rows.iter().any(|row| {
                    row.category == "Dossier"
                        && Path::new(&row.path) == root
                        && !row.partial
                        && !row.movable
                        && !row.system_bin
                        && !row.reviewed
                }) || rows
                    .iter()
                    .any(|row| verified(row) && Path::new(&row.path).parent() == Some(root))
                {
                    rows.retain(|row| Path::new(&row.path) != root);
                    if !rows
                        .iter()
                        .any(|row| row.path.eq_ignore_ascii_case(&item.path))
                    {
                        rows.push(item);
                    }
                }
            }
        }
    }
}

pub(crate) fn recheck(
    chosen: &[&Item],
    app: &App,
    current: &[App],
    proof: Option<&Proof>,
) -> Res<()> {
    let proof = proof.filter(|p| p.valid(app, current)).ok_or(INVALID)?;
    for item in chosen.iter().copied().filter(|it| verified(it)) {
        let fresh = proof
            .records
            .iter()
            .find(|r| r.path == Path::new(&item.path))
            .and_then(|r| r.item(app, current, &proof.records))
            .ok_or(INVALID)?;
        let mut expected = item.clone();
        expected.id = fresh.id.clone();
        expected.safety = None;
        if expected != fresh {
            return Err(INVALID.into());
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn capture_profile_fixture(
    app: &App,
    programs: &Path,
    current: &[App],
) -> Option<Proof> {
    profiles::Product::identify(app)?.capture_at(app, programs, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_or_shared_subfolder_vetoes_a_cache() {
        assert!(cache_entry(Path::new("Cache"), true));
        assert!(cache_entry(Path::new(r"Cache\items.bin"), false));
        for path in [
            r"Cache\memo.docx",
            r"Cache\shared.bin",
            r"cache.dat",
            r"Cache\Shared\items.bin",
            r"Cache\..\items.bin",
            r"Cache\items.bin.txt",
            r"Cache\items.bin:extra",
        ] {
            assert!(!cache_entry(Path::new(path), false));
        }
        assert!(!cache_entry(Path::new(r"Cache\Shared"), true));
    }

    #[test]
    fn only_a_declared_executable_can_be_omitted_from_the_installation() {
        let app = Some("Reader.exe");
        assert_eq!(install_entry("Reader.exe", app), Some(false));
        assert_eq!(install_entry("Reader.exe", None), None);
        assert_eq!(install_entry("Uninstall.exe", app), Some(true));
        assert_eq!(install_entry("index.dat", None), Some(true));
        for name in [
            "MyFile.txt",
            "Shared",
            "Reader Beta.exe",
            "Uninstall.exe.bak",
            "backup.zip",
        ] {
            assert_eq!(install_entry(name, app), None);
        }
    }

    #[test]
    fn thumbnail_name_cannot_be_a_document_or_unknown_png() {
        assert!(thumbnail("5258ed1aaa32b18f8a7be8e881f28181.png"));
        assert!(!thumbnail("user.png"));
        assert!(!thumbnail("5258ed1aaa32b18f8a7be8e881f28181.pdf"));
    }

    #[test]
    fn require_reader_settings_not_arbitrary_user_text() {
        assert!(settings_format(b"\xef\xbb\xbf# For documentation, see https://www.sumatrapdfreader.org/settings/settings.html\r\nDefaultDisplayMode = automatic\r\nDefaultZoom = fit page\r\n"));
        assert!(!settings_format(b"Personal text"));
        assert!(!settings_format(
            b"# For documentation, see https://www.sumatrapdfreader.org/settings/"
        ));
    }

    #[test]
    fn another_edition_can_use_the_same_pdf_profile() {
        let app = App {
            id: "HKCU:SumatraPDF".into(),
            name: "SumatraPDF".into(),
            publisher: "Krzysztof Kowalczyk".into(),
            ..App::default()
        };
        assert!(!pdf_peer(&app, std::slice::from_ref(&app)));
        for other in [
            App {
                name: "SumatraPDF Beta".into(),
                ..App::default()
            },
            App {
                icon: r"C:\Elsewhere\SumatraPDF.exe,0".into(),
                ..App::default()
            },
        ] {
            assert!(pdf_peer(&app, &[other]));
        }
    }
}
