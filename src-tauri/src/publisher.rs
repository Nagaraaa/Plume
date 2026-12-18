//! Exact vendor/product pairs. A vendor by itself never becomes a finding.
use super::{envpath, App, Item};
use crate::{inventory::roots, native::local, registry::allowed_part};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT,
};
use winreg::{enums::KEY_QUERY_VALUE, RegKey, HKEY};

fn component(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    s.chars().count() >= 4
        && !matches!(lower.as_str(), "profiles" | "profile" | "user data")
        && s.chars().next().is_some_and(char::is_alphanumeric)
        && s.chars().all(|c| c.is_alphanumeric() || " -_+".contains(c))
        && !((lower.starts_with("com") || lower.starts_with("lpt"))
            && s.chars().count() == 4
            && s.ends_with(|c: char| c.is_numeric()))
}

fn pair(app: &App) -> Option<(&str, &str)> {
    let (hive, key) = app.id.split_once(':')?;
    if !matches!(hive, "HKCU" | "HKLM" | "HKLM32")
        || key.is_empty()
        || !matches!(app.kind.as_str(), "EXE" | "MSI")
    {
        return None;
    }
    let mut vendor = app.publisher.trim();
    if let Some((base, suffix)) = vendor.rsplit_once(' ') {
        if matches!(
            suffix.trim_end_matches('.').to_ascii_lowercase().as_str(),
            "inc" | "corp" | "corporation" | "llc" | "ltd" | "gmbh"
        ) {
            vendor = base.trim_end_matches(',');
        }
    }
    // These shared parents are only valid as a namespace, never as a leaf.
    let shared = matches!(
        vendor.to_ascii_lowercase().as_str(),
        "mozilla" | "google" | "adobe" | "jetbrains" | "apple" | "nvidia" | "intel"
    );
    if !component(vendor) || !(shared || allowed_part(vendor)) {
        return None;
    }
    let name = app.name.trim();
    if !name.get(..vendor.len())?.eq_ignore_ascii_case(vendor) {
        return None;
    }
    let mut product = name[vendor.len()..].strip_prefix(' ')?;
    // Only strip architecture and optional locale. Never turn "(Beta)" into stable.
    if let Some((base, tag)) = product.rsplit_once(" (") {
        let tag = tag.strip_suffix(')')?;
        let (arch, locale) = tag.split_once(' ').unwrap_or((tag, ""));
        if !matches!(arch, "x64" | "x86" | "arm64" | "64-bit" | "32-bit")
            || !locale.is_empty()
                && !locale
                    .split('-')
                    .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
        {
            return None;
        }
        product = base;
    }
    if !app.version.is_empty() && app.version.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        if let Some(base) = product
            .strip_suffix(&app.version)
            .and_then(|s| s.strip_suffix(' '))
        {
            product = base;
        }
    }
    (component(product) && allowed_part(product) && !product.eq_ignore_ascii_case(vendor))
        .then_some((vendor, product))
}

fn directory(path: &Path) -> bool {
    const SKIP: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    local(path)
        && !path.components().any(|c| matches!(c, Component::ParentDir))
        && path
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(|p| {
                fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && m.file_attributes() & SKIP == 0)
            })
}

fn collect(
    out: &mut Vec<Item>,
    (vendor, product): (&str, &str),
    folders: impl IntoIterator<Item = PathBuf>,
    has_dir: impl Fn(&Path) -> bool,
    has_key: impl Fn(HKEY, u32, &str) -> bool,
) {
    let mut report = |path: String, category: &str| {
        if out.iter().any(|i| i.path.eq_ignore_ascii_case(&path)) {
            return;
        }
        // No inspect()/measure(), registry value reads, exports or selection.
        out.push(Item {
            id: path.clone(),
            path,
            name: product.into(),
            category: category.into(),
            note: "Éditeur et produit identifiés · lecture seule".into(),
            movable: false,
            modified: 0,
            bytes: 0,
            partial: false,
            date: String::new(),
            digest: String::new(),
            reviewed: false,
            system_bin: false,
            safety: None,
        });
    };
    for base in folders {
        if crate::cancelled() {
            return;
        }
        let path = base.join(vendor).join(product);
        if has_dir(&path) {
            if let Some(s) = path.to_str() {
                report(s.into(), "Emplacement");
            }
        }
    }
    let sub = format!(r"Software\{vendor}\{product}");
    for (hive, view, tag, _) in roots() {
        if crate::cancelled() {
            return;
        }
        if has_key(hive, view, &sub) {
            let path = if tag == "HKLM32" {
                format!(r"HKLM\Software\WOW6432Node\{vendor}\{product}")
            } else {
                format!(r"{tag}\{sub}")
            };
            report(path, "Valeur de registre");
        }
    }
}

pub(super) fn extend(out: &mut Vec<Item>, app: &App) {
    let Some(names) = pair(app) else { return };
    let folders = [
        envpath("APPDATA"),
        envpath("LOCALAPPDATA"),
        envpath("USERPROFILE").join(r"AppData\LocalLow"),
        envpath("PROGRAMDATA"),
    ];
    collect(out, names, folders, directory, |hive, view, key| {
        RegKey::predef(hive)
            .open_subkey_with_flags(key, KEY_QUERY_VALUE | view)
            .is_ok()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_WOW64_32KEY};

    fn app(name: &str, publisher: &str) -> App {
        App {
            id: "HKCU:fixture".into(),
            kind: "EXE".into(),
            name: name.into(),
            publisher: publisher.into(),
            ..App::default()
        }
    }

    #[test]
    fn corroborates_publisher_and_keeps_editions_separate() {
        assert_eq!(
            pair(&app("Mozilla Firefox (x64 fr)", "Mozilla")),
            Some(("Mozilla", "Firefox"))
        );
        assert_eq!(
            pair(&app("Google Chrome", "Google LLC")),
            Some(("Google", "Chrome"))
        );
        let mut msi = app("Acme Editor 2.4", "Acme, Inc.");
        msi.kind = "MSI".into();
        msi.version = "2.4".into();
        assert_eq!(pair(&msi), Some(("Acme", "Editor")));
        assert_eq!(
            pair(&app("Google Chrome Beta", "Google LLC")),
            Some(("Google", "Chrome Beta"))
        );
    }

    #[test]
    fn refuses_ambiguous_names_and_unregistered_sources() {
        for (name, publisher) in [
            ("Firefox", "Mozilla"),
            ("MozillaX Firefox", "Mozilla"),
            ("Mozilla Firefox (Beta)", "Mozilla"),
            ("Mozilla Firefox", "Other"),
            ("Mozilla Firefox", ""),
            (r"Mozilla ..\Firefox", "Mozilla"),
            (r"Acme\Bad Editor", r"Acme\Bad"),
            ("Classes Editor", "Classes"),
            ("Mozilla Profiles", "Mozilla"),
            ("Google User Data", "Google LLC"),
            ("Acme COM1", "Acme"),
            ("Acme Data", "Acme"),
        ] {
            assert!(pair(&app(name, publisher)).is_none(), "{name}");
        }
        let mut candidate = app("Acme Editor", "Acme");
        candidate.kind = "Store".into();
        assert!(pair(&candidate).is_none());
        candidate.kind = "EXE".into();
        candidate.id.clear();
        assert!(pair(&candidate).is_none());
    }

    #[test]
    fn probes_only_exact_roots_and_never_promotes_or_duplicates_rows() {
        let fixture = app("Mozilla Firefox (x64 fr)", "Mozilla");
        let mut rows = vec![];
        for _ in 0..2 {
            collect(
                &mut rows,
                pair(&fixture).unwrap(),
                [PathBuf::from(r"C:\Roaming")],
                |path| {
                    assert_eq!(path, Path::new(r"C:\Roaming\Mozilla\Firefox"));
                    true
                },
                |hive, view, key| {
                    assert_eq!(key, r"Software\Mozilla\Firefox");
                    hive == HKEY_CURRENT_USER || view == KEY_WOW64_32KEY
                },
            );
        }
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].path, r"HKCU\Software\Mozilla\Firefox");
        assert_eq!(rows[2].path, r"HKLM\Software\WOW6432Node\Mozilla\Firefox");
        assert!(rows
            .iter()
            .all(|r| !r.movable && r.bytes == 0 && r.category != "Registre"));
    }
}
