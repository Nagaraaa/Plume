//! A matching install directory is a reason for caution, never proof of ownership.
use crate::{cleanup::Item, inventory::App};
use std::collections::HashMap;

fn directory(app: &App) -> Option<String> {
    if app.kind == "Store" {
        return None;
    }
    let path = app.location.trim().trim_matches('"').replace('/', "\\");
    let bytes = path.as_bytes();
    if bytes.len() < 4 || !bytes[0].is_ascii_alphabetic() || &bytes[1..3] != b":\\" {
        return None;
    }
    let mut parts = vec![&path[..2]];
    for part in path[3..].split('\\') {
        match part {
            "" | "." => continue,
            ".." if parts.len() > 1 => {
                parts.pop();
            }
            ".." => return None,
            _ if part.contains([':', '"', '<', '>', '|', '*', '?']) => return None,
            _ => parts.push(part),
        }
    }
    (parts.len() > 1).then(|| parts.join("\\").to_lowercase())
}

fn summary<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut parts = Vec::new();
    for name in names.take(4) {
        if parts.len() == 3 {
            parts.push("…".to_string());
            break;
        }
        let short = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut label: String = short.chars().take(64).collect();
        if label.len() < short.len() {
            label.push('…');
        }
        if label.is_empty() {
            label.push_str("Application sans nom");
        }
        parts.push(label);
    }
    parts.join(", ")
}

pub fn annotate(apps: &mut [App]) {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, app) in apps.iter_mut().enumerate() {
        app.shared.clear();
        if let Some(path) = directory(app) {
            groups.entry(path).or_default().push(i);
        }
    }
    for group in groups.values().filter(|v| v.len() > 1) {
        for &idx in group {
            apps[idx].shared = summary(
                group
                    .iter()
                    .copied()
                    .filter(|&j| j != idx)
                    .map(|j| apps[j].name.as_str()),
            );
        }
    }
}

// Also works when the source has already disappeared from the refreshed inventory.
pub fn peers(source: &App, current: &[App]) -> String {
    let Some(path) = directory(source) else {
        return String::new();
    };
    let matches = current
        .iter()
        .filter(|a| a.id != source.id && directory(a).as_ref() == Some(&path))
        .map(|a| a.name.as_str());
    // A manually selected folder has no registration ID. Its sole occupant
    // may be the target itself. scope::protect_shared still locks its files.
    if source.id.is_empty() && matches.clone().nth(1).is_none() {
        return String::new();
    }
    summary(matches)
}

pub fn protect(items: &mut [Item], source: &App) {
    if !source.shared.is_empty() {
        for row in items.iter_mut().filter(|row| row.movable) {
            row.movable = false;
            row.note = "Installation partagée · lecture seule".into();
        }
    }
}

pub fn recheck(chosen: &[&Item], source: &App, current: &[App]) -> crate::Res<()> {
    // Hiding the exact uninstall registration has its own live ownership check.
    let touches_data = chosen
        .iter()
        .any(|i| i.category != "Registre" || crate::registry::orphan_leaf(&i.path).is_none());
    if touches_data && !peers(source, current).is_empty() {
        return Err("Dossier d’installation partagé. Relancez l’analyse.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, path: &str) -> App {
        App {
            id: id.into(),
            name: id.into(),
            location: path.into(),
            kind: "EXE".into(),
            ..App::default()
        }
    }

    #[test]
    fn groups_exact_locations_and_ignores_neighbors_and_empty_locations() {
        let mut apps = [
            app("Suite", r"C:\Studio\Suite\"),
            app("Extension", r"c:/Studio/./suite"),
            app("Other", r"C:\Studio\Suite 2"),
            app("Nested", r"C:\Studio\Suite\Bin"),
            app("Unknown", ""),
            app("Missing", ""),
            app("Root", r"D:\"),
            app("Root2", r"d:/"),
            App {
                kind: "Store".into(),
                ..app("Store", r"C:\Studio\Suite")
            },
        ];
        annotate(&mut apps);
        assert_eq!(apps[0].shared, "Extension");
        assert_eq!(apps[1].shared, "Suite");
        assert!(apps[2..].iter().all(|a| a.shared.is_empty()));
        assert_eq!(peers(&apps[0], &apps[1..]), "Extension");
        assert!(peers(&apps[0], &apps[2..]).is_empty());
        annotate(&mut apps[1..]);
        assert!(apps[1].shared.is_empty());
    }

    #[test]
    fn manual_folder_needs_two_distinct_registrations() {
        let target = app("", r"C:\Programs\Studio");
        let apps = [
            app("Player", &target.location),
            app("Recorder", &target.location),
        ];
        assert!(peers(&target, &apps[..1]).is_empty());
        assert_eq!(peers(&target, &apps), "Player, Recorder");
        let removed = app("Studio", &target.location);
        assert_eq!(peers(&removed, &apps[..1]), "Player");
    }

    #[test]
    fn late_peer_blocks_user_data_and_keys_but_not_the_orphan_flag_alone() {
        let target = app("Studio", r"C:\Programs\Studio");
        let after = [app("Player", &target.location)];
        let mut item = crate::cleanup::inspect(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
            "Dossier",
            "",
            true,
        )
        .unwrap();
        assert!(recheck(&[&item], &target, &[]).is_ok());
        assert!(recheck(&[&item], &target, &after).is_err());
        item.category = "Registre".into();
        item.path = r"HKCU\Software\Studio".into();
        let mut orphan = item.clone();
        orphan.path = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Studio".into();
        assert!(recheck(&[&orphan], &target, &after).is_ok());
        assert!(recheck(&[&orphan, &item], &target, &after).is_err());
    }

    #[test]
    fn shared_install_locks_residue_outside_install_dir() {
        let mut source = app("Studio", r"C:\Programs\Studio");
        let extension = app("Extension\r\nAudio", r"C:\Programs\Studio");
        let mut items = [crate::cleanup::inspect(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
            "Dossier",
            "",
            true,
        )
        .unwrap()];
        protect(&mut items, &source);
        assert!(items[0].movable);
        source.shared = peers(&source, &[extension]);
        assert_eq!(source.shared, "Extension Audio");
        protect(&mut items, &source);
        assert!(!items[0].movable);
        assert!(items[0].note.contains("partagée"));
    }
}
