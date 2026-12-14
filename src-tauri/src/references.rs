//! Read-only references. Reports identify the registry container, never the command,
//! its arguments, the value name or the spelling of a user's installation path.
use crate::{
    cleanup::{allowed_name, envpath, Item},
    inventory::{roots, App},
    native::{expand, local},
};
use std::path::PathBuf;
use winreg::{enums::*, RegKey, RegValue};

const BASE: &str = r"Microsoft\Windows\CurrentVersion";
const MAX_ENTRIES: usize = 512;

fn absolute(s: &str) -> Option<PathBuf> {
    let b = s.as_bytes();
    if b.len() < 4
        || !b[0].is_ascii_alphabetic()
        || !s[1..].starts_with(":\\")
        || s[3..].contains(['/', ':', '*', '?', '"', '<', '>', '|', '%'])
        || s.chars().any(char::is_control)
        || s[3..]
            .split('\\')
            .any(|p| p.is_empty() || p.ends_with(['.', ' ']))
    {
        return None;
    }
    Some(PathBuf::from(s.to_lowercase()))
}

fn executable(raw: &str, app_path: bool) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.contains(['\0', '\n', '\r']) {
        return None;
    }
    let candidate = if let Some(quoted) = raw.strip_prefix('"') {
        let (file, tail) = quoted.split_once('"')?;
        if !tail.is_empty() && (app_path || !tail.starts_with([' ', '\t'])) {
            return None;
        }
        file
    } else if app_path {
        // The default App Paths value is an executable path, not a command line.
        if raw.to_ascii_lowercase().contains(".exe ") {
            return None;
        }
        raw
    } else {
        // Do not guess the end of an unquoted executable containing spaces.
        raw.split_ascii_whitespace().next()?
    };
    let file = absolute(candidate)?;
    (file.extension()?.eq_ignore_ascii_case("exe")).then_some(file)
}

fn compact(name: &str) -> String {
    name.replace([' ', '-', '_'], "").to_lowercase()
}

struct Product {
    folders: Vec<PathBuf>,
    required_stem: Option<String>,
}

impl Product {
    fn identify(a: &App) -> Option<Self> {
        let name = a.name.trim();
        if !matches!(a.kind.as_str(), "EXE" | "MSI" | "") || !allowed_name(name) {
            return None;
        }
        if !a.location.is_empty() {
            let folder = absolute(a.location.trim_end_matches('\\'))?;
            let leaf = folder.file_name()?.to_str()?;
            let shared = [
                "USERPROFILE",
                "APPDATA",
                "LOCALAPPDATA",
                "ProgramFiles",
                "ProgramFiles(x86)",
                "ProgramData",
            ]
            .into_iter()
            .any(|key| absolute(&envpath(key).to_string_lossy()).as_ref() == Some(&folder));
            if !local(&folder)
                || shared
                || absolute(&envpath("WINDIR").to_string_lossy())
                    .is_some_and(|win| folder.starts_with(win))
                || folder.components().count() < 4
                || !allowed_name(leaf)
                || compact(leaf) != compact(crate::scope::basic_name(name))
                    && compact(leaf) != compact(name)
            {
                return None;
            }
            return Some(Self {
                folders: vec![folder],
                required_stem: None,
            });
        }
        // Manual searches need an exact product directory AND a matching EXE stem.
        let stem = compact(name);
        if stem.chars().count() < 4 {
            return None;
        }
        let folders = [
            envpath("LOCALAPPDATA").join("Programs"),
            envpath("LOCALAPPDATA"),
            envpath("ProgramFiles"),
            envpath("ProgramFiles(x86)"),
        ]
        .into_iter()
        .filter_map(|root| absolute(root.join(name).to_str()?))
        .filter(|root| local(root))
        .collect::<Vec<_>>();
        (!folders.is_empty()).then_some(Self {
            folders,
            required_stem: Some(stem),
        })
    }

    fn matches(&self, raw: &str, app_path: bool) -> bool {
        let Some(file) = executable(raw, app_path) else {
            return false;
        };
        self.folders
            .iter()
            .any(|dir| file != *dir && file.starts_with(dir))
            && self.required_stem.as_ref().is_none_or(|name| {
                file.file_stem()
                    .and_then(|x| x.to_str())
                    .is_some_and(|s| compact(s) == *name)
            })
    }

    fn matches_value(&self, v: &RegValue, app_path: bool) -> bool {
        if !matches!(v.vtype, REG_SZ | REG_EXPAND_SZ)
            || v.bytes.len() > 16384
            || !v.bytes.len().is_multiple_of(2)
        {
            return false;
        }
        let words = v
            .bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect::<Vec<_>>();
        let Ok(raw) = String::from_utf16(&words) else {
            return false;
        };
        let raw = raw.trim_end_matches('\0');
        if raw.contains('\0') {
            return false;
        }
        if v.vtype == REG_EXPAND_SZ && raw.contains('%') {
            self.matches(&expand(raw), app_path)
        } else {
            self.matches(raw, app_path)
        }
    }
}

fn report(out: &mut Vec<Item>, path: String, kind: &str, count: usize) {
    if count == 0 || out.iter().any(|i| i.path.eq_ignore_ascii_case(&path)) {
        return;
    }
    let suffix = if count == 1 { "" } else { "s" };
    out.push(Item {
        id: path.clone(),
        path,
        name: kind.into(),
        category: "Valeur de registre".into(),
        bytes: 0,
        partial: false,
        movable: false,
        modified: 0,
        digest: String::new(),
        date: String::new(),
        note: format!("{kind} · {count} référence{suffix} · lecture seule"),
    });
}

pub fn extend(out: &mut Vec<Item>, app: &App) {
    let Some(product) = Product::identify(app) else {
        return;
    };
    for (hive, view, tag, _) in roots() {
        let root = RegKey::predef(hive);
        let prefix = match tag {
            "HKCU" => r"HKCU\Software",
            "HKLM32" => r"HKLM\Software\WOW6432Node",
            _ => r"HKLM\Software",
        };
        let flags = KEY_READ | view;
        for (leaf, kind) in [
            ("Run", "Démarrage"),
            ("RunOnce", "Prochain démarrage"),
            ("App Paths", "Chemin d’application"),
        ] {
            if crate::cancelled() {
                return;
            }
            // App Paths is shared across the two machine views.
            if leaf == "App Paths" && tag == "HKLM32" {
                continue;
            }
            let Ok(key) = root.open_subkey_with_flags(format!(r"Software\{BASE}\{leaf}"), flags)
            else {
                continue;
            };
            let path = format!(r"{prefix}\{BASE}\{leaf}");
            let mut count = 0;
            if leaf == "App Paths" {
                for alias in key.enum_keys().take(MAX_ENTRIES).flatten() {
                    if crate::cancelled() {
                        return;
                    }
                    let registration = format!(r"{path}\{alias}");
                    if !alias.to_ascii_lowercase().ends_with(".exe")
                        || out
                            .iter()
                            .any(|it| it.path.eq_ignore_ascii_case(&registration))
                    {
                        continue;
                    }
                    if key
                        .open_subkey_with_flags(&alias, flags)
                        .and_then(|k| k.get_raw_value(""))
                        .is_ok_and(|v| product.matches_value(&v, true))
                    {
                        count += 1;
                    }
                }
            } else {
                for (_, v) in key.enum_values().take(MAX_ENTRIES).flatten() {
                    if crate::cancelled() {
                        return;
                    }
                    if product.matches_value(&v, false) {
                        count += 1;
                    }
                }
            }
            report(out, path, kind, count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(manual: bool) -> Product {
        Product {
            folders: vec![PathBuf::from(r"c:\program files\atlas studio")],
            required_stem: manual.then(|| "atlasstudio".into()),
        }
    }
    #[test]
    fn reference_requires_the_actual_command_target() {
        let p = example(false);
        assert!(p.matches(
            r#""C:\Program Files\Atlas Studio\bin\helper.exe" --start"#,
            false
        ));
        assert!(p.matches(r"C:\Program Files\Atlas Studio\atlas.exe", true));
        for raw in [
            r#""C:\Other\app.exe" "C:\Program Files\Atlas Studio\bin\helper.exe""#,
            r#""C:\Program Files\Atlas Studio Plus\helper.exe""#,
            r#""C:\Program Files\Atlas Studio\..\Other\helper.exe""#,
            r#""C:\Program Files\Atlas Studio\file.txt:app.exe""#,
            r#""C:\Program Files\Atlas Studio\file.dll""#,
            r"\\server\Atlas Studio\helper.exe",
            r"C:\Program Files\Atlas Studio\helper.exe",
        ] {
            assert!(!p.matches(raw, false));
        }
    }
    #[test]
    fn manual_reference_needs_matching_binary() {
        let p = example(true);
        assert!(p.matches(r"C:\Program Files\Atlas Studio\AtlasStudio.exe", true));
        assert!(!p.matches(r"C:\Program Files\Atlas Studio\helper.exe", true));
        assert!(!p.matches(
            r#""C:\Program Files\Atlas Studio\AtlasStudio.exe" --extra"#,
            true
        ));
    }
    #[test]
    fn result_contains_only_the_container_and_count() {
        let mut out = vec![];
        let path = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        for n in [0, 2, 2] {
            report(&mut out, path.into(), "Démarrage", n);
        }
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].path, path);
        assert_eq!(out[0].category, "Valeur de registre");
        assert!(!out[0].movable);
    }
}
