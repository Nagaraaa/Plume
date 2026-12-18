//! Read-only association discovery. Never attribute a whole shared extension key to one app.
use crate::{
    cleanup::{allowed_name, Item},
    inventory::App,
};
use std::{collections::HashSet, io::ErrorKind, path::Path};
use winreg::{enums::*, RegKey};

const CLASSES: &str = r"Software\Classes";
const FILE_EXTS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts";
const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";
const REGISTERED: &str = r"Software\RegisteredApplications";
const READ: u32 = KEY_READ | KEY_WOW64_64KEY;
const MAX_CLASSES: usize = 20_000;
const MAX_EXTENSIONS: usize = 2_048;
const MAX_RESULTS: usize = 192;

fn product_names(a: &App) -> Vec<String> {
    if !matches!(a.kind.as_str(), "EXE" | "MSI" | "") {
        return vec![];
    }
    let display = a.name.trim();
    let base = display
        .strip_suffix(&a.version)
        .filter(|s| !a.version.is_empty() && s.ends_with(' '))
        .map(|s| s.trim_end().trim_end_matches(" version"))
        .unwrap_or(display);
    let mut names = Vec::new();
    let mut add = |s: &str| {
        if allowed_name(s)
            && !s.starts_with('.')
            && !names.iter().any(|n: &String| n.eq_ignore_ascii_case(s))
        {
            names.push(s.to_string())
        }
    };
    add(display);
    add(base);
    let icon = a
        .icon
        .rsplit_once(',')
        .filter(|(_, idx)| idx.trim().parse::<i32>().is_ok())
        .map_or(a.icon.as_str(), |(p, _)| p);
    let icon = Path::new(icon.trim().trim_matches('"'));
    if icon
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
    {
        if let Some(stem) = icon.file_stem().and_then(|s| s.to_str()) {
            let compact = |s: &str| s.replace([' ', '-', '_'], "").to_lowercase();
            if compact(stem) == compact(base)
                || crate::registry::value::binary(a).is_some_and(|exe| {
                    exe.file_stem()
                        .is_some_and(|s| s.eq_ignore_ascii_case(stem))
                })
            {
                add(stem);
            }
        }
    }
    names
}

fn extension(ext: &str) -> bool {
    (1..=24).contains(&ext.len())
        && ext.bytes().any(|b| b.is_ascii_alphabetic())
        && ext
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'_' | b'-'))
}

fn prog_id(key: &str, names: &[String]) -> bool {
    let Some((product, ext)) = key.rsplit_once('.') else {
        return false;
    };
    names.iter().any(|name| product.eq_ignore_ascii_case(name))
        && extension(ext)
        && !matches!(
            ext.to_ascii_lowercase().as_str(),
            "application" | "document" | "object" | "class" | "shell" | "control"
        )
}

fn has_value(key: &RegKey, name: &str) -> bool {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut size = 0;
    // Query only the size. OpenWithProgids values may be empty REG_NONE entries.
    unsafe {
        windows_sys::Win32::System::Registry::RegQueryValueExW(
            key.raw_handle(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        ) == 0
    }
}

fn add(out: &mut Vec<Item>, path: String, name: &str, note: &str, value: bool) {
    let path = if value {
        format!("{path} → {name}")
    } else {
        path
    };
    if out.iter().any(|it| it.path.eq_ignore_ascii_case(&path)) {
        return;
    }
    out.push(Item {
        id: path.clone(),
        path,
        name: name.into(),
        // The export command only accepts a dedicated key in the Registre category.
        category: if value {
            "Valeur de registre"
        } else {
            "Registre"
        }
        .into(),
        bytes: 0,
        partial: false,
        movable: false,
        modified: 0,
        digest: String::new(),
        reviewed: false,
        system_bin: false,
        safety: None,
        note: format!("{note} · lecture seule"),
        date: String::new(),
    });
}

// Explorer stores executable names under single-letter slots. Never attribute a
// document, an enclosing key or another handler to the selected application.
fn open_with_match(slot: &str, exe: &str, names: &[String]) -> bool {
    slot.len() == 1
        && slot.as_bytes()[0].is_ascii_alphabetic()
        && exe.len() <= 255
        && !exe.contains(['\\', '/', '\0', ':'])
        && names
            .iter()
            .any(|name| exe.eq_ignore_ascii_case(&format!("{name}.exe")))
}
fn default_match(prog_id: &str, ext: &str, names: &[String]) -> bool {
    names.iter().any(|name| {
        prog_id.eq_ignore_ascii_case(&format!("{name}{ext}"))
            || prog_id.eq_ignore_ascii_case(&format!(r"Applications\{name}.exe"))
    })
}
fn explorer_refs(items: &mut Vec<Item>, root: &RegKey, ext: &str, names: &[String], limit: usize) {
    let sub = format!(r"{FILE_EXTS}\{ext}\OpenWithList");
    if let Ok(key) = root.open_subkey_with_flags(&sub, READ) {
        for (slot, value) in key.enum_values().take(32).flatten() {
            if items.len() >= limit || crate::cancelled() {
                return;
            }
            if value.vtype != REG_SZ || value.bytes.len() > 512 || value.bytes.len() % 2 != 0 {
                continue;
            }
            let words = value
                .bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes(*p))
                .collect::<Vec<_>>();
            let Ok(exe) = String::from_utf16(&words) else {
                continue;
            };
            let exe = exe.trim_end_matches('\0');
            if open_with_match(&slot, exe, names) {
                add(
                    items,
                    format!(r"HKCU\{sub}"),
                    exe,
                    "Liste « Ouvrir avec » de Windows",
                    true,
                );
            }
        }
    }
    if items.len() >= limit {
        return;
    }
    let sub = format!(r"{FILE_EXTS}\{ext}\UserChoice");
    if let Ok(id) = root
        .open_subkey_with_flags(&sub, READ)
        .and_then(|k| k.get_value::<String, _>("ProgId"))
    {
        if default_match(&id, ext, names) {
            add(
                items,
                format!(r"HKCU\{sub}"),
                &id,
                "Application par défaut de Windows",
                true,
            );
        }
    }
}

pub fn extend(items: &mut Vec<Item>, a: &App) {
    let names = product_names(a);
    if names.is_empty() || crate::cancelled() {
        return;
    }
    let limit = items.len() + MAX_RESULTS;
    let roots = [
        ("HKCU", RegKey::predef(HKEY_CURRENT_USER)),
        ("HKLM", RegKey::predef(HKEY_LOCAL_MACHINE)),
    ];
    let mut seen = HashSet::new();
    let mut extensions = Vec::new();
    // Both hives must be inspected before treating a shared reference as an orphan.
    for (prefix, root) in &roots {
        let registered = root.open_subkey_with_flags(REGISTERED, READ).ok();
        for name in &names {
            let exe = format!("{name}.exe");
            for sub in [
                format!(r"{CLASSES}\Applications\{exe}"),
                format!(r"{APP_PATHS}\{exe}"),
            ] {
                if items.len() >= limit {
                    return;
                }
                if root.open_subkey_with_flags(&sub, READ).is_ok() {
                    add(
                        items,
                        format!(r"{prefix}\{sub}"),
                        &exe,
                        "Exécutable enregistré",
                        false,
                    );
                }
            }
            if items.len() >= limit {
                return;
            }
            if registered.as_ref().is_some_and(|reg| has_value(reg, name)) {
                add(
                    items,
                    format!(r"{prefix}\{REGISTERED}"),
                    name,
                    "Application enregistrée",
                    true,
                );
            }
        }
        for base in [CLASSES, FILE_EXTS] {
            if base == FILE_EXTS && *prefix != "HKCU" {
                continue;
            }
            let Ok(key) = root.open_subkey_with_flags(base, READ) else {
                continue;
            };
            let mut count = 0;
            let max = if base == CLASSES {
                MAX_CLASSES
            } else {
                MAX_EXTENSIONS
            };
            for name in key.enum_keys().take(max).flatten() {
                if crate::cancelled() || items.len() >= limit {
                    return;
                }
                if let Some(ext) = name.strip_prefix('.') {
                    if count < MAX_EXTENSIONS && extension(ext) {
                        extensions.push((*prefix, root, base, name));
                        count += 1;
                    }
                } else if base == CLASSES && prog_id(&name, &names) {
                    seen.insert(name.to_ascii_lowercase());
                    add(
                        items,
                        format!(r"{prefix}\{CLASSES}\{name}"),
                        &name,
                        "Association de fichier",
                        false,
                    );
                }
            }
        }
    }
    // Report only matching associations. Shared keys always stay read-only.
    for (prefix, root, base, ext) in extensions {
        if crate::cancelled() || items.len() >= limit {
            return;
        }
        if base == FILE_EXTS {
            explorer_refs(items, root, &ext, &names, limit);
            if items.len() >= limit || crate::cancelled() {
                return;
            }
        }
        let path = format!(r"{base}\{ext}\OpenWithProgids");
        let mut key = None;
        for name in &names {
            let id = format!("{name}{ext}");
            if !prog_id(&id, &names) || seen.contains(&id.to_ascii_lowercase()) {
                continue;
            }
            let shared = key.get_or_insert_with(|| root.open_subkey_with_flags(&path, READ).ok());
            if shared.as_ref().is_some_and(|k| has_value(k, &id))
                && roots.iter().all(|(_, hive)| {
                    matches!(hive.open_subkey_with_flags(format!(r"{CLASSES}\{id}"), READ),
                             Err(e) if e.kind()==ErrorKind::NotFound)
                })
            {
                add(
                    items,
                    format!(r"{prefix}\{path}"),
                    &id,
                    "Référence sans classe associée",
                    true,
                );
                if items.len() >= limit {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_open_with_slot_only() {
        let names = vec!["Acme".into()];
        assert!(open_with_match("a", "ACME.EXE", &names));
        for (slot, value) in [
            ("MRUList", "Acme.exe"),
            ("z", "AcmePreview.exe"),
            ("aa", "Acme.exe"),
            ("2", "Acme.exe"),
            ("b", r"C:\Acme.exe"),
            ("a", "Acme.exe\0other"),
        ] {
            assert!(!open_with_match(slot, value, &names));
        }
    }
    #[test]
    fn default_handlers_match_exact_extension_or_executable() {
        let names = vec!["Acme".into()];
        assert!(default_match("acme.PDF", ".pdf", &names));
        assert!(default_match(r"Applications\Acme.exe", ".pdf", &names));
        assert!(!default_match("Acme.txt", ".pdf", &names));
        assert!(!default_match(r"Applications\other.exe", ".pdf", &names));
    }
    #[test]
    #[ignore = "Read-only check on a machine with a known PDF OpenWithList entry for SumatraPDF"]
    fn check_known_pdf_reference_live() {
        let mut items = vec![];
        extend(
            &mut items,
            &App {
                name: "SumatraPDF".into(),
                kind: "EXE".into(),
                ..App::default()
            },
        );
        let hits: Vec<_> = items
            .iter()
            .filter(|x| {
                x.path
                    .to_lowercase()
                    .contains(r"\fileexts\.pdf\openwithlist")
                    && x.name.eq_ignore_ascii_case("SumatraPDF.exe")
            })
            .collect();
        assert_eq!(hits.len(), 1);
        assert!(hits
            .iter()
            .all(|i| !i.movable && i.category == "Valeur de registre"));
        println!(
            "PDF OpenWithList: 1 exact match, read only. Other matches: {}",
            items.len() - 1
        );
    }
    #[test]
    fn exact_product_and_extension_only() {
        let names = vec!["SumatraPDF".to_owned()];
        for ext in ["pdf", "XPS", "fb2", "7z", "cb7", "djvu", "epub"] {
            assert!(prog_id(&format!("sumatrapdf.{ext}"), &names));
        }
        for class in [
            "SumatraPDF",
            "SumatraPDF.",
            "SumatraPDFX.pdf",
            "OtherSumatraPDF.pdf",
            "SumatraPDF.Document.1",
            "SumatraPDF.1",
            r"SumatraPDF.pdf\shell",
            "SumatraPDF.Application",
        ] {
            assert!(!prog_id(class, &names), "{class}");
        }
    }
    #[test]
    fn aliases_require_corroboration() {
        let mut app = App {
            name: "Sumatra PDF 3.6.1".into(),
            kind: "EXE".into(),
            version: "3.6.1".into(),
            icon: r#""C:\Applications\SumatraPDF.exe",0"#.into(),
            ..App::default()
        };
        assert!(prog_id("SumatraPDF.pdf", &product_names(&app)));
        app.icon = r"C:\Applications\unins000.exe".into();
        assert!(!prog_id("unins000.pdf", &product_names(&app)));
        app.kind = "Store".into();
        assert!(product_names(&app).is_empty());
    }
    #[test]
    fn shared_values_never_expose_the_shared_key_for_export() {
        let mut items = Vec::new();
        let key = r"HKCU\Software\Classes\.pdf\OpenWithProgids";
        for id in ["SumatraPDF.pdf", "SUMATRAPDF.PDF"] {
            add(&mut items, key.into(), id, "Test", true);
        }
        assert_eq!(items.len(), 1);
        assert!(!items[0].movable);
        assert_eq!(items[0].category, "Valeur de registre");
        assert_eq!(items[0].path, format!("{key} → SumatraPDF.pdf"));
    }
}
