//! Fixed, per-user cleanup scopes. The WebView can choose a category, never an arbitrary path.
use crate::{
    cleanup::{self, envpath, inspect, plain, Item},
    inventory::App,
    Res,
};
use std::fs;
use std::path::{Path, PathBuf};

const ENGINES: &[(&str, &str)] = &[
    ("Chrome", r"Google\Chrome\User Data"),
    ("Edge", r"Microsoft\Edge\User Data"),
    ("Brave", r"BraveSoftware\Brave-Browser\User Data"),
    ("Vivaldi", r"Vivaldi\User Data"),
    ("Chromium", r"Chromium\User Data"),
];
const CACHE: &str = "Cache web";
fn chromium_profile(s: &str) -> bool {
    s == "Default"
        || s.strip_prefix("Profile ")
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
}
fn cache_destinations() -> Vec<(String, PathBuf)> {
    let mut list = vec![];
    let base = envpath("LOCALAPPDATA");
    for &(vendor, root) in ENGINES {
        let dir = base.join(root);
        if !plain(&dir) {
            continue;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for profile in entries.flatten().take(200) {
                let label = profile.file_name().to_string_lossy().to_string();
                if !chromium_profile(&label) || !plain(&profile.path()) {
                    continue;
                }
                let name = format!("{vendor} · {label}");
                list.push((name.clone(), profile.path().join("Cache")));
                list.push((name, profile.path().join("Code Cache")));
            }
        }
    }
    let moz = base.join(r"Mozilla\Firefox\Profiles");
    if plain(&moz) {
        if let Ok(entries) = fs::read_dir(moz) {
            for profile in entries.flatten().take(100) {
                if plain(&profile.path()) && profile.path().is_dir() {
                    list.push(("Firefox".to_string(), profile.path().join("cache2")));
                }
            }
        }
    }
    for name in ["Opera Stable", "Opera GX Stable"] {
        list.push((
            name.to_string(),
            base.join("Opera Software").join(name).join("Cache"),
        ));
    }
    list
}
fn recent(office: bool) -> PathBuf {
    envpath("APPDATA").join(if office {
        r"Microsoft\Office\Recent"
    } else {
        r"Microsoft\Windows\Recent"
    })
}
fn shortcut(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        && p.file_name()
            .is_some_and(|s| !s.to_string_lossy().contains(':'))
}
pub fn is_program_folder(p: &Path) -> bool {
    let root = envpath("LOCALAPPDATA").join("Programs");
    p.parent() == Some(root.as_path())
        && p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(cleanup::allowed_name)
}

// Keep these findings visible. This rule protects moves out of the installation,
// not the vendor's own uninstaller or restoration to a verified original path.
pub(crate) fn retained_folder(path: &Path) -> Option<&'static str> {
    if !path.is_absolute() {
        return None; // Registry entries have their own rules.
    }
    let leaf = path.file_name()?.to_str()?;
    let normalized = leaf
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['®', '™'], "")
        .to_lowercase();
    let name = normalized
        .strip_suffix(" (french)")
        .or_else(|| normalized.strip_suffix(" (x64)"))
        .or_else(|| normalized.strip_suffix(" (x86)"))
        .unwrap_or(&normalized);
    let name = name
        .strip_suffix(" - english")
        .or_else(|| name.strip_suffix(" - français"))
        .unwrap_or(name);
    let name = match name.rsplit_once(' ') {
        Some((base, n))
            if n.split('.')
                .all(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit())) =>
        {
            base.trim_end_matches(" version")
        }
        _ => name,
    };
    if matches!(
        name,
        "mcafee"
            | "mcafee total protection"
            | "mcafee livesafe"
            | "mcafee livesafe - internet security"
            | "mcafee internet security"
            | "mcafee antivirus plus"
    ) {
        return Some("Dossier McAfee à conserver · lecture seule");
    }
    let shared = matches!(name, "autodesk" | "autodesk shared");
    let library = name.strip_prefix("autodesk ").or_else(|| {
        let parent = path.parent()?.file_name()?.to_str()?;
        (parent.eq_ignore_ascii_case("Autodesk") || parent.eq_ignore_ascii_case("Autodesk Shared"))
            .then_some(name)
    });
    if shared
        || name == "bibliothèque de matériaux autodesk"
        || matches!(
            library,
            Some(
                "materials"
                    | "material library"
                    | "material library base resolution image library"
                    | "material library low resolution image library"
                    | "material library medium resolution image library"
                    | "advanced material library"
                    | "advanced material library image library"
                    | "bibliothèque de matériaux"
            )
        )
    {
        return Some("Dossier partagé Autodesk · lecture seule");
    }
    None
}

pub fn permitted(path: &Path, category: &str, directory: bool) -> bool {
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return false;
    }
    match category {
        CACHE => directory && cache_destinations().into_iter().any(|(_, p)| p == path),
        "Récents Windows" | "Récents Office" => {
            !directory
                && shortcut(path)
                && path.parent() == Some(recent(category == "Récents Office").as_path())
        }
        "Programme local" => directory && is_program_folder(path),
        // Application shortcuts require an origin-bound digest in cleanup::permitted_origin.
        _ => false,
    }
}
pub fn browse(scope: &str) -> Res<Vec<Item>> {
    let mut out = vec![];
    match scope {
        "browsers" => {
            for (browser, path) in cache_destinations() {
                if !plain(&path) || !path.is_dir() {
                    continue;
                }
                if let Some(mut item) = inspect(
                    path,
                    CACHE,
                    "Fermez le navigateur avant le déplacement",
                    true,
                ) {
                    if item.bytes == 0 && !item.partial {
                        continue;
                    }
                    item.note = format!("{browser} · fermez le navigateur");
                    out.push(item)
                }
            }
        }
        "office" | "recent" => {
            let office = scope == "office";
            let root = recent(office);
            if !root.exists() {
                return Ok(out);
            }
            if !plain(&root) {
                return Err("Le dossier des raccourcis est redirigé.".into());
            }
            for e in fs::read_dir(root).map_err(|e| e.to_string())?.flatten() {
                let p = e.path();
                if !shortcut(&p) || !p.is_file() {
                    continue;
                }
                if let Some(v) = inspect(
                    p,
                    if office {
                        "Récents Office"
                    } else {
                        "Récents Windows"
                    },
                    "Raccourci uniquement · document conservé",
                    true,
                ) {
                    out.push(v)
                }
            }
        }
        _ => return Err("Catégorie inconnue.".into()),
    }
    out.sort_by_key(|i| std::cmp::Reverse(i.bytes));
    Ok(out)
}

fn same_location(existing: &str, candidate: &Path) -> bool {
    existing
        .trim_end_matches('\\')
        .eq_ignore_ascii_case(candidate.to_string_lossy().trim_end_matches('\\'))
}

fn add(out: &mut Vec<Item>, p: PathBuf, category: &str, reason: &str, movable: bool) {
    if out.iter().any(|x| same_location(&x.path, &p)) || !plain(&p) {
        return;
    }
    if let Some(i) = inspect(p, category, reason, movable) {
        out.push(i)
    }
}
pub fn basic_name(n: &str) -> &str {
    let mut name = n.split(" (").next().unwrap_or(n).trim();
    if let Some((before, last)) = name.rsplit_once(' ') {
        let s = last.trim_start_matches(['V', 'v']);
        if s.contains('.')
            && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && before.len() >= 4
        {
            name = before.trim_end_matches(" version").trim()
        }
    }
    name
}

// Keep AppData hints separate from basic_name: that helper also identifies
// executables, registry references and shortcuts outside the profile.
pub(crate) fn profile_product(name: &str) -> bool {
    cleanup::allowed_name(name)
        && name.starts_with(char::is_alphabetic)
        && name.ends_with(char::is_alphanumeric)
        && name.chars().filter(|c| c.is_alphabetic()).count() >= 5
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "games"
                | "saved games"
                | "minecraft"
                | "modpacks"
                | "overwolf"
                | "profile"
                | "profiles"
                | "user data"
                | "updater"
                | "launcher"
        )
}

pub(crate) fn versioned_profile(display: &str) -> Option<&str> {
    let (base, suffix) = display.trim().rsplit_once(' ')?;
    let version = suffix.strip_prefix(['v', 'V']).unwrap_or(suffix);
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let dotted = match version.split_once('-') {
        Some((dotted, build)) if numeric(build) => dotted,
        Some(_) => return None,
        None => version,
    };
    if !dotted.contains('.')
        || !dotted.split('.').all(numeric)
        || version.bytes().filter(u8::is_ascii_digit).count() < 3
    {
        return None;
    }
    let product = base.strip_suffix(" version").unwrap_or(base);
    profile_product(product).then_some(product)
}

fn similar(candidate: &str, name: &str) -> bool {
    let lc = candidate.to_lowercase();
    let base = name.to_lowercase();
    base.chars().count() >= 5
        && lc
            .strip_prefix(&base)
            .is_some_and(|s| s.starts_with([' ', '-', '_', '.']) && s.len() < 64)
}
// A suffix can denote an unrelated edition, personal backup or another product.
// Only report recognizable accessory names or versions as secondary guesses.
fn related_hint(candidate: &str, name: &str) -> bool {
    if !similar(candidate, name) {
        return false;
    }
    let folded = candidate.to_lowercase();
    folded
        .strip_prefix(&name.to_lowercase())
        .is_some_and(|tail| {
            matches!(
                tail.trim_start_matches([' ', '-', '_', '.']),
                "cache" | "logs" | "updater" | "crash reports" | "crashdumps"
            ) || versioned_profile(candidate)
                .is_some_and(|product| cleanup::same_windows_name(product, name) == Some(true))
        })
}
// Some installers publish "Product version 6.7.3" but install under
// "Programs\Product 6". Never turn a prefix match into a move permission.
fn versioned_folder(app: &crate::inventory::App, programs: &Path) -> Option<PathBuf> {
    if app.kind != "EXE"
        || !app.id.starts_with("HKCU:")
        || app.protected
        || app.missing
        || !app.shared.is_empty()
    {
        return None;
    }
    let version = &app.version;
    if !version.contains('.')
        || !version
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let product = app.name.strip_suffix(&format!(" version {version}"))?;
    if !cleanup::allowed_name(product) || product.chars().count() < 5 {
        return None;
    }
    let expected = programs.join(format!("{} {}", product, version.split_once('.')?.0));
    if !same_location(&app.location, &expected) {
        return None;
    }
    let (binary, _) = app.plan().ok()?;
    let uninstall = Path::new(&binary);
    if !uninstall
        .parent()?
        .as_os_str()
        .eq_ignore_ascii_case(expected.as_os_str())
    {
        return None;
    }
    if !uninstall.extension()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    let stem = uninstall.file_stem()?.to_str()?.to_ascii_lowercase();
    let number = stem.strip_prefix("unins")?;
    (number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit())).then_some(expected)
}
pub fn local_uninstaller_present(app: &crate::inventory::App) -> bool {
    let dir = Path::new(&app.location);
    app.kind == "EXE"
        && app.id.starts_with("HKCU:")
        && is_program_folder(dir)
        && app.plan().is_ok_and(|(path, _)| {
            let exe = Path::new(&path);
            exe.parent()
                .is_some_and(|p| same_location(&app.location, p))
                && plain(exe)
                && exe.is_file()
        })
}
// Suppress only secondary guesses. Never discard an exact result, a known
// target path or a previously added row just because a product shares a prefix.
fn peer_hint(path: &Path, local: &Path, target: &App, current: &[App]) -> bool {
    let Some(leaf) = path.file_name().and_then(|part| part.to_str()) else {
        return false;
    };
    if leaf.eq_ignore_ascii_case(target.name.trim())
        || leaf.eq_ignore_ascii_case(basic_name(&target.name))
        || same_location(&target.location, path)
    {
        return false;
    }
    let profile = path.parent() == Some(local)
        && !target.publisher.trim().is_empty()
        && profile_product(leaf);
    current.iter().any(|peer| {
        !peer.id.is_empty()
            && peer.id != target.id
            && (same_location(peer.location.trim().trim_matches('"'), path)
                || (profile
                    && leaf.eq_ignore_ascii_case(peer.name.trim())
                    && target
                        .publisher
                        .trim()
                        .eq_ignore_ascii_case(peer.publisher.trim())))
    })
}

// An edition can leave its own settings after disappearing from the app
// catalogue. Suppress only prefix guesses, never an exact or declared path.
// The two product keys are negative evidence, not a permission to move data.
fn other_edition(path: &Path, target: &App, has_pair: impl FnOnce(&str, &str) -> bool) -> bool {
    let Some(leaf) = path.file_name().and_then(|part| part.to_str()) else {
        return false;
    };
    !target.id.is_empty()
        && !target.inferred_metadata
        && crate::registry::allowed_part(&target.publisher)
        && profile_product(leaf)
        && similar(leaf, basic_name(&target.name))
        && cleanup::same_windows_name(leaf, target.name.trim()) == Some(false)
        && cleanup::same_windows_name(leaf, basic_name(&target.name)) == Some(false)
        && !same_location(&target.location, path)
        && has_pair(&target.publisher, leaf)
}

fn product_pair(publisher: &str, leaf: &str) -> bool {
    use crate::registry::open_plain;
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        RegKey,
    };
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .all(|root| {
            open_plain(&RegKey::predef(root), "Software", 0)
                .and_then(|base| open_plain(&base, publisher, 0))
                .and_then(|vendor| open_plain(&vendor, leaf, 0))
                .is_some()
        })
}

pub fn extend(out: &mut Vec<Item>, a: &App, mode: &str, current: &[App]) {
    let name = a.name.trim();
    if !cleanup::allowed_name(name) {
        return;
    }
    let local = envpath("LOCALAPPDATA");
    let roaming = envpath("APPDATA");
    let programs = local.join("Programs");
    let p = versioned_folder(a, &programs)
        .filter(|_| local_uninstaller_present(a))
        .unwrap_or_else(|| programs.join(name));
    if p.is_dir() && is_program_folder(&p) {
        let manual =
            mode == "force" && !a.protected && a.kind != "Store" && retained_folder(&p).is_none();
        let eligible = manual
            && !a.location.is_empty()
            && Path::new(&a.location.to_lowercase())
                == Path::new(&p.to_string_lossy().to_lowercase());
        if let Some(it) = out.iter_mut().find(|it| same_location(&it.path, &p)) {
            if !it.partial && eligible && it.category == "Installation" {
                it.path = p.display().to_string();
                it.movable = true;
                it.category = "Programme local".into();
                it.note = "Retrait manuel · ne lance pas l’assistant de l’éditeur".into();
            }
        } else {
            add(
                out,
                p,
                "Programme local",
                if eligible {
                    "Retrait manuel · programme de la session"
                } else if manual && a.location.is_empty() {
                    "Nom seul · lecture seule"
                } else {
                    "Programme local · lecture seule"
                },
                eligible,
            );
        }
    }
    for row in out
        .iter_mut()
        .filter(|r| r.category == "Programme local" && r.movable && r.bytes > 512 * 1024 * 1024)
    {
        row.movable = false;
        row.note = "Programme de plus de 512 Mio · lecture seule".into();
    }
    let shortcut = roaming
        .join(r"Microsoft\Windows\Start Menu\Programs")
        .join(format!("{name}.lnk"));
    if shortcut.is_file() {
        add(
            out,
            shortcut,
            "Raccourci",
            "Menu Démarrer · nom seul · lecture seule",
            false,
        )
    }
    crate::residue::profile_hint(out, a, current);
    if mode == "standard" {
        return;
    }
    if mode == "deep" {
        crate::residue::theme_hint(out, a, current);
    }
    let short = basic_name(name);
    // Name-only shortcut matches are evidence, not proof of ownership.
    for dir in [
        envpath("USERPROFILE").join("Desktop"),
        envpath("PUBLIC").join("Desktop"),
        envpath("PROGRAMDATA").join(r"Microsoft\Windows\Start Menu\Programs"),
        roaming
            .join(r"Microsoft\Windows\Start Menu\Programs")
            .join(name),
    ] {
        if !plain(&dir) {
            continue;
        }
        for alias in [name, short] {
            if !cleanup::allowed_name(alias) {
                continue;
            }
            let link = dir.join(format!("{alias}.lnk"));
            if link.is_file() {
                add(
                    out,
                    link,
                    "Raccourci",
                    "Raccourci de même nom · lecture seule",
                    false,
                )
            }
        }
    }
    let name = short;
    if !cleanup::allowed_name(name) {
        return;
    }
    let low = envpath("USERPROFILE").join(r"AppData\LocalLow");
    let common = envpath("PROGRAMDATA");
    let mut lookups = 0;
    for base in [
        roaming,
        local.clone(),
        low.clone(),
        common.clone(),
        envpath("ProgramFiles"),
        envpath("ProgramFiles(x86)"),
        programs,
    ] {
        if !plain(&base) {
            continue;
        }
        if base.join(name).is_dir() {
            add(
                out,
                base.join(name),
                "Emplacement",
                "Nom du produit · lecture seule",
                false,
            )
        }
        let mut roots = vec![base.clone()];
        if cleanup::allowed_name(&a.publisher) {
            roots.push(base.join(&a.publisher));
        }
        for parent in roots {
            if !plain(&parent) {
                continue;
            }
            let Ok(entries) = fs::read_dir(&parent) else {
                continue;
            };
            for d in entries.flatten().take(3000) {
                let n = d.file_name().to_string_lossy().to_string();
                if out.len() >= 80 || crate::cancelled() {
                    return;
                }
                let exact = name.eq_ignore_ascii_case(&n);
                if !exact && !related_hint(&n, name) {
                    continue;
                }
                let candidate = d.path();
                if !exact && peer_hint(&candidate, &local, a, current) {
                    continue;
                }
                if candidate.is_dir() {
                    if !exact
                        && parent == base
                        && (base == low || base == common)
                        && lookups < 64
                        && other_edition(&candidate, a, |publisher, leaf| {
                            lookups += 1;
                            product_pair(publisher, leaf)
                        })
                    {
                        continue;
                    }
                    add(
                        out,
                        candidate,
                        "À vérifier",
                        "Nom proche · lecture seule",
                        false,
                    )
                }
            }
        }
    }
}

/// A cached registration can change while its details are open.
pub fn protect_registration(
    items: &mut [Item],
    app: &crate::inventory::App,
    current: Option<&crate::inventory::App>,
) {
    let reason = if app.protected || current.is_some_and(|a| a.protected) {
        "Application protégée · lecture seule"
    } else if current.is_some_and(|a| {
        a.name != app.name
            || a.version != app.version
            || a.location != app.location
            || a.uninstall != app.uninstall
            || a.publisher != app.publisher
    }) {
        "Application modifiée · actualisez la liste"
    } else {
        return;
    };
    for it in items.iter_mut().filter(|i| i.movable) {
        it.movable = false;
        it.note = reason.into();
    }
}

/// Re-check registrations after the native prompt. Orphan flags have their own live check.
pub fn recheck(
    chosen: &[&Item],
    source: &crate::inventory::App,
    current: &[crate::inventory::App],
) -> Res<()> {
    if let Some(reason) = chosen
        .iter()
        .find_map(|it| retained_folder(Path::new(&it.path)))
    {
        return Err(reason.into());
    }
    let mut files: Vec<_> = chosen
        .iter()
        .filter(|row| row.category != "Registre")
        .map(|row| (*row).clone())
        .collect();
    let fresh = current.iter().find(|app| app.id == source.id);
    if files
        .iter()
        .any(|it| it.category == "Programme local" && !it.name.eq_ignore_ascii_case(&source.name))
    {
        let expected = fresh.and_then(|app| {
            versioned_folder(app, &envpath("LOCALAPPDATA").join("Programs"))
                .filter(|_| local_uninstaller_present(app))
        });
        if files.iter().any(|it| {
            it.category == "Programme local"
                && !expected
                    .as_ref()
                    .is_some_and(|p| same_location(&it.path, p))
        }) {
            return Err("Le programme a changé. Relancez l’analyse.".into());
        }
    }
    protect_registration(&mut files, source, fresh);
    let others = current
        .iter()
        .filter(|app| app.id != source.id)
        .collect::<Vec<_>>();
    protect_shared(&mut files, &others);
    if files.iter().any(|row| !row.movable) {
        return Err("Une application a changé. Relancez l’analyse.".into());
    }
    Ok(())
}

// A possible match can only block a move. Keep the accents and compare the
// complete product name even when an edition combines a build number and (x64).
pub(crate) fn edition_conflict(display: &str, matches: impl Fn(&str) -> bool) -> bool {
    let display = display.trim();
    let basic = basic_name(display);
    matches(display)
        || (basic != display && matches(basic))
        || versioned_profile(display).is_some_and(&matches)
        || (basic != display && versioned_profile(basic).is_some_and(matches))
}

/// A distinct registration under the candidate folder makes ownership ambiguous.
pub fn protect_shared(items: &mut [Item], other: &[&crate::inventory::App]) {
    for it in items.iter_mut().filter(|i| {
        i.movable
            && matches!(
                i.category.as_str(),
                "Programme local" | "Dossier" | "Raccourci" | "Réglages"
            )
    }) {
        let folder = PathBuf::from(it.path.to_lowercase());
        if other.iter().any(|b| {
            let at = PathBuf::from(b.location.to_lowercase());
            let candidate = it.name.trim_end_matches(".lnk");
            edition_conflict(&b.name, |name| {
                cleanup::same_windows_name(candidate, name) != Some(false)
            }) || (!b.location.is_empty() && (at.starts_with(&folder) || folder.starts_with(&at)))
        }) {
            it.movable = false;
            it.note = "Autre application inscrite · lecture seule".into();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefix_alone_does_not_report_an_edition_or_backup() {
        for (candidate, product) in [
            ("Notepad++ Extra", "Notepad++"),
            ("Notepad++ Beta", "Notepad++"),
            ("VLC media player Backup", "VLC media player"),
            ("Reader Pro", "Reader"),
            ("Reader Cache Shared", "Reader"),
            ("Reader 2.3.4 Beta", "Reader"),
        ] {
            assert!(!related_hint(candidate, product), "{candidate}");
        }
        assert!(related_hint("Example Studio Cache", "Example Studio"));
        assert!(related_hint("Reader-updater", "Reader"));
        assert!(related_hint("Reader 2.3.4", "Reader"));
    }
    #[test]
    fn profile_hints_require_a_distinct_product_and_complete_numeric_suffix() {
        for name in [
            "PolarisNotes 3.12.4-127",
            "PolarisNotes 1.2.3",
            "PolarisNotes v12.4",
            "PolarisNotes version 1.2.3-456",
        ] {
            assert_eq!(versioned_profile(name), Some("PolarisNotes"));
        }
        assert_eq!(
            basic_name("PolarisNotes 3.12.4-127"),
            "PolarisNotes 3.12.4-127"
        );
        for invalid in [
            "PolarisNotes 2025",
            "PolarisNotes 1.2",
            "PolarisNotes 1..2.3",
            "PolarisNotes .1.23",
            "PolarisNotes 1.2.3.",
            "PolarisNotes 1.2.3-",
            "PolarisNotes 1.2.3-4-5",
            "PolarisNotes 1.2.3-beta",
            "PolarisNotes 1.2.3 (Beta)",
            "PolarisNotes vv1.2.3",
            "PolarisNotes-1.2.3",
            "PolarisNotes 1.2.3/456",
            r"Other\PolarisNotes 1.2.3",
            "123456 1.2.3",
            "Apps 1.2.3",
            "Overwolf 1.2.3",
            "Microsoft 1.2.3",
            "Games 1.2.3",
            "Profiles 1.2.3",
        ] {
            assert_eq!(versioned_profile(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn vendor_folders_have_exact_boundaries() {
        let root = Path::new(r"C:\Example");
        for folder in [
            "McAfee",
            "McAfee® Total Protection",
            "McAfee LiveSafe™ - Internet Security",
            "mcafee antivirus plus",
            "McAfee version 6.7.3",
            "Autodesk",
            "Autodesk Material Library 2023",
            "AUTODESK MATERIAL LIBRARY Medium Resolution Image Library 2020",
            "Autodesk Advanced Material Library Image Library 2022",
            "Bibliothèque de matériaux Autodesk 2023",
            r"Autodesk Shared\Materials",
            r"Autodesk\Material Library",
        ] {
            assert!(retained_folder(&root.join(folder)).is_some(), "{folder}");
        }
        for other in [
            "McAfeeNotes",
            "McAfee (copy).lnk",
            "Autodesk AutoCAD 2025",
            "Autodesk Material Library Viewer",
            "Materials",
            "Material Library",
            r"Other\Materials",
            r"McAfee\Uninstall.exe",
        ] {
            assert!(retained_folder(&root.join(other)).is_none(), "{other}");
        }
        assert!(retained_folder(Path::new(r"HKCU\Software\McAfee")).is_none());
    }

    #[test]
    fn major_version_folder_needs_three_agreeing_fields() {
        let programs = envpath("LOCALAPPDATA").join("Programs");
        let location = programs.join("Example Studio 6");
        let app = crate::inventory::App {
            id: "HKCU:Demo".into(),
            name: "Example Studio version 6.7.3".into(),
            kind: "EXE".into(),
            version: "6.7.3".into(),
            location: format!("{}\\", location.display()),
            uninstall: format!("\"{}\"", location.join("unins000.exe").display()),
            ..Default::default()
        };
        assert_eq!(versioned_folder(&app, &programs), Some(location.clone()));
        assert!(same_location(&app.location, &location));
        for invalid in [
            crate::inventory::App {
                version: "6.7.4".into(),
                ..app.clone()
            },
            crate::inventory::App {
                location: format!("{} Beta", location.display()),
                ..app.clone()
            },
            crate::inventory::App {
                uninstall: app.uninstall.replace("unins000", "launcher"),
                ..app.clone()
            },
            crate::inventory::App {
                uninstall: app.uninstall.replace("Studio 6", "Studio 7"),
                ..app.clone()
            },
            crate::inventory::App {
                shared: "Other".into(),
                ..app.clone()
            },
            crate::inventory::App {
                protected: true,
                ..app.clone()
            },
            crate::inventory::App {
                id: "HKLM:Demo".into(),
                ..app.clone()
            },
        ] {
            assert!(versioned_folder(&invalid, &programs).is_none());
        }
    }
    #[test]
    fn sibling_product_keys_only_filter_uncertain_directory_hints() {
        let target = App {
            id: "HKLM:Example".into(),
            name: "Aster Reader".into(),
            publisher: "Pollen Labs".into(),
            ..App::default()
        };
        let beta = Path::new(r"C:\ProgramData\Aster Reader Beta");
        let pair =
            |vendor: &str, leaf: &str| vendor == "Pollen Labs" && leaf == "Aster Reader Beta";
        assert!(other_edition(beta, &target, pair));
        assert!(!other_edition(beta, &target, |_, _| false));
        assert!(!other_edition(
            Path::new(r"C:\ProgramData\Aster Reader"),
            &target,
            |_, _| true
        ));
        assert!(!other_edition(
            beta,
            &App {
                location: beta.to_string_lossy().into(),
                ..target.clone()
            },
            pair
        ));
        assert!(!other_edition(
            beta,
            &App {
                name: "Aster Reader Beta (64-bit)".into(),
                ..target.clone()
            },
            pair
        ));
        assert!(!other_edition(
            beta,
            &App {
                inferred_metadata: true,
                ..target
            },
            pair
        ));
    }

    #[test]
    fn only_a_distinct_registered_peer_can_suppress_a_close_match() {
        let local = Path::new(r"C:\Local");
        let target = App {
            id: "original".into(),
            name: "Aster Reader".into(),
            publisher: "Pollen Labs".into(),
            location: r"C:\Apps\Aster Reader".into(),
            ..App::default()
        };
        let mut sister = App {
            id: "sister".into(),
            name: "ASTER READER BETA".into(),
            publisher: "pollen labs".into(),
            location: r"C:\Apps\Aster Reader Beta\".into(),
            ..App::default()
        };
        let owned = |path: &str, target: &App, peer: &App| {
            peer_hint(Path::new(path), local, target, std::slice::from_ref(peer))
        };
        assert!(owned(r"C:\Apps\Aster Reader Beta", &target, &sister));
        assert!(owned(r"C:\Local\Aster Reader Beta", &target, &sister));
        for keep in [
            r"C:\Apps\Aster Reader",
            r"C:\Local\Aster Reader",
            r"C:\Local\Aster Reader Beta Tools",
            r"C:\Local\Aster Reader Beta\Nested",
            r"C:\Other\Aster Reader Beta",
            r"C:\Apps",
        ] {
            assert!(!owned(keep, &target, &sister), "{keep}");
        }
        let declared = App {
            location: sister.location.clone(),
            ..target.clone()
        };
        assert!(!owned(r"C:\Apps\Aster Reader Beta", &declared, &sister));
        let named = App {
            name: "Aster Reader Beta (64-bit)".into(),
            ..target.clone()
        };
        assert!(!owned(r"C:\Local\Aster Reader Beta", &named, &sister));
        sister.publisher = "Other vendor".into();
        assert!(!owned(r"C:\Local\Aster Reader Beta", &target, &sister));
        assert!(owned(r"C:\Apps\Aster Reader Beta", &target, &sister));
        sister.id = target.id.clone();
        assert!(!owned(r"C:\Apps\Aster Reader Beta", &target, &sister));
    }

    #[test]
    fn ambiguous_profile_names_remain_protected_after_confirmation() {
        use crate::inventory::App;
        let mut folder = inspect(
            crate::isolated::fixture_dir().join("Cargo.toml"),
            "Dossier",
            "",
            true,
        )
        .unwrap();
        folder.path = r"C:\Example\Local\Épure Studio".into();
        folder.name = "Épure Studio".into();
        let source = App {
            id: "original".into(),
            name: folder.name.clone(),
            ..App::default()
        };
        for (edition, shared) in [
            ("Épure Studio Beta", false),
            ("Epure Studio", false),
            ("épure STUDIO (x64)", true),
            ("Épure Studio 3.2.1-417 (x64)", true),
        ] {
            let other = App {
                id: "edition".into(),
                name: edition.into(),
                location: r"C:\Example\Other".into(),
                ..App::default()
            };
            let mut scanned = folder.clone();
            protect_shared(std::slice::from_mut(&mut scanned), &[&other]);
            assert_eq!(!scanned.movable, shared, "{edition}");
            assert_eq!(
                recheck(&[&folder], &source, &[other]).is_err(),
                shared,
                "{edition}"
            );
        }
    }
    #[test]
    fn new_registration_during_confirmation_blocks_moving_shared_files() {
        use crate::inventory::App;
        let mut item = inspect(
            crate::isolated::fixture_dir().join("Cargo.toml"),
            "Programme local",
            "",
            true,
        )
        .unwrap();
        item.path = r"C:\Example\Studio".into();
        item.name = "Studio".into();
        let source = App {
            id: "original".into(),
            name: item.name.clone(),
            ..App::default()
        };
        assert!(recheck(&[&item], &source, &[]).is_ok());
        for path in [
            r"C:\Example\Studio\Beta",
            r"C:\Example",
            r"C:\Example\Studio",
        ] {
            let other = App {
                id: "another".into(),
                location: path.into(),
                ..App::default()
            };
            assert!(recheck(&[&item], &source, &[other]).is_err());
        }
        let other = App {
            id: "another".into(),
            location: r"C:\Example\Studio2".into(),
            ..App::default()
        };
        assert!(recheck(&[&item], &source, &[other]).is_ok());
    }
    #[test]
    fn protected_and_changed_entries_keep_files_read_only() {
        use crate::inventory::App;
        let app = App {
            name: "Example".into(),
            ..App::default()
        };
        let locked = App {
            protected: true,
            ..app.clone()
        };
        let changed = App {
            version: "2.0".into(),
            ..app.clone()
        };
        for (original, current, expected) in [
            (&app, Some(&app), true),
            (&locked, None, false),
            (&app, Some(&locked), false),
            (&app, Some(&changed), false),
        ] {
            let fixture = crate::isolated::fixture_dir().join("Cargo.toml");
            let mut rows = ["Raccourci", "Programme local", "Dossier"]
                .map(|category| inspect(fixture.clone(), category, "", true).unwrap());
            protect_registration(&mut rows, original, current);
            assert!(rows.iter().all(|i| i.movable == expected));
        }
    }
    #[test]
    fn safe_profile_names() {
        for s in ["Default", "Profile 1", "Profile 204"] {
            assert!(chromium_profile(s))
        }
        for s in [
            "Guest Profile",
            "Profile ",
            "Profile ..",
            "Profile 4/abc",
            "System Profile",
        ] {
            assert!(!chromium_profile(s))
        }
    }
    #[test]
    fn scoped_shortcuts() {
        let f = recent(true);
        assert!(permitted(&f.join("foo.LNK"), "Récents Office", false));
        assert!(!permitted(&f.join("foo.xlsx"), "Récents Office", false));
        assert!(!permitted(&f.join("foo.lnk"), "Récents Windows", false));
        assert!(!permitted(&f.join("sub\\foo.lnk"), "Récents Office", false))
    }
    #[test]
    fn matches_require_boundaries() {
        assert!(similar("Example Studio Cache", "Example Studio"));
        assert!(!similar("ExampleStudio Pro", "Example"));
        assert!(!similar("App-2", "App"));
        assert_eq!(basic_name("Éditeur 4.1 (64 bits)"), "Éditeur");
        assert_eq!(basic_name("Studio 2025"), "Studio 2025")
    }
    #[test]
    fn reject_shared_drives() {
        assert!(!is_program_folder(
            &envpath("LOCALAPPDATA").join("Programs\\Microsoft")
        ));
        assert!(!is_program_folder(
            &envpath("LOCALAPPDATA").join("Programs\\Editor\\Data")
        ));
        assert!(!permitted(
            &envpath("LOCALAPPDATA").join("Google\\Chrome\\User Data\\Default\\Cookies"),
            CACHE,
            false
        ))
    }
}
