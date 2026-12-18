//! Read-only references. Reports identify the registry container, never the command,
//! its arguments, the value name or the spelling of a user's installation path.
use crate::{
    cleanup::{allowed_name, envpath, Item},
    inventory::{compact, reference_path as absolute, roots, App, ReferenceTarget},
    native::{expand, local},
};
use std::path::PathBuf;
use winreg::{enums::*, RegKey, RegValue};

const BASE: &str = r"Microsoft\Windows\CurrentVersion";
const MAX_ENTRIES: usize = 512;
// This history is shared by many applications. Only enumerate the names.
const MAX_COMPAT_NAMES: usize = 8192;
const COMPAT: &str = r"Microsoft\Windows NT\CurrentVersion\AppCompatFlags";

fn executable(raw: &str, app_path: bool) -> Option<PathBuf> {
    if raw.contains(['\0', '\n', '\r']) {
        return None;
    }
    let raw = raw.trim();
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

enum Product {
    Installed(ReferenceTarget),
    Manual {
        folders: Vec<PathBuf>,
        required_stem: String,
    },
}

impl Product {
    fn identify(a: &App) -> Option<Self> {
        let name = a.name.trim();
        if !a.location.is_empty() {
            return ReferenceTarget::identify(a).map(Self::Installed);
        }
        if !a.shared.is_empty()
            || !matches!(a.kind.as_str(), "EXE" | "MSI" | "")
            || !allowed_name(name)
        {
            return None;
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
        (!folders.is_empty()).then_some(Self::Manual {
            folders,
            required_stem: stem,
        })
    }

    fn matches(&self, raw: &str, app_path: bool) -> bool {
        let Some(file) = executable(raw, app_path) else {
            return false;
        };
        match self {
            Self::Installed(target) => target.matches(&file),
            Self::Manual {
                folders,
                required_stem,
            } => {
                folders
                    .iter()
                    .any(|dir| file != *dir && file.starts_with(dir))
                    && file
                        .file_stem()
                        .and_then(|x| x.to_str())
                        .is_some_and(|s| compact(s) == *required_stem)
            }
        }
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

    fn compatibility_path(&self, name: &str) -> bool {
        // A compatibility entry is named with the path, never a command line.
        !name.contains('"') && name.trim() == name && self.matches(name, true)
    }
}

fn compatibility_count(key: &RegKey, product: &Product) -> (usize, bool) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS},
        System::Registry::RegEnumValueW,
    };
    let mut buffer = vec![0u16; 4096];
    let mut count = 0;
    let mut partial = false;
    for index in 0..=MAX_COMPAT_NAMES {
        if crate::cancelled() {
            return (count, true);
        }
        let mut size = buffer.len() as u32;
        // The size is in UTF-16 code units. Null data and type pointers keep
        // compatibility settings out of memory, the report and the log.
        let status = unsafe {
            RegEnumValueW(
                key.raw_handle(),
                index as u32,
                buffer.as_mut_ptr(),
                &mut size,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        match status {
            ERROR_NO_MORE_ITEMS => return (count, partial),
            _ if index == MAX_COMPAT_NAMES => break,
            ERROR_MORE_DATA => partial = true,
            ERROR_SUCCESS if (size as usize) < buffer.len() => {
                match String::from_utf16(&buffer[..size as usize]) {
                    Ok(name) if product.compatibility_path(&name) => count += 1,
                    Ok(_) => {}
                    Err(_) => partial = true,
                }
            }
            _ => break,
        }
    }
    (count, true)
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
        reviewed: false,
        system_bin: false,
        safety: None,
        date: String::new(),
        note: format!("{kind} · {count} référence{suffix} · lecture seule"),
    });
}

pub fn extend(out: &mut Vec<Item>, app: &App) -> bool {
    let Some(product) = Product::identify(app) else {
        return false;
    };
    let mut incomplete = false;
    for (hive, view, tag, _) in roots() {
        let root = RegKey::predef(hive);
        let prefix = match tag {
            "HKCU" => r"HKCU\Software",
            "HKLM32" => r"HKLM\Software\WOW6432Node",
            _ => r"HKLM\Software",
        };
        let flags = KEY_READ | view;
        if tag != "HKLM32" {
            for leaf in [
                "Layers",
                r"Compatibility Assistant\Persisted",
                r"Compatibility Assistant\Store",
            ] {
                if crate::cancelled() {
                    return true;
                }
                if tag != "HKCU" && leaf != "Layers" {
                    continue;
                }
                let compat = root.open_subkey_with_flags(
                    format!(r"Software\{COMPAT}\{leaf}"),
                    KEY_QUERY_VALUE | view,
                );
                if let Ok(key) = compat {
                    let (count, partial) = compatibility_count(&key, &product);
                    incomplete |= partial;
                    let next = out.len();
                    report(
                        out,
                        format!(r"{prefix}\{COMPAT}\{leaf}"),
                        "Compatibilité Windows",
                        count,
                    );
                    if let Some(item) = out.get_mut(next) {
                        item.partial = partial;
                    }
                } else if compat.is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
                    incomplete = true;
                }
            }
        }
        for (leaf, kind) in [
            ("Run", "Démarrage"),
            ("RunOnce", "Prochain démarrage"),
            ("App Paths", "Chemin d’application"),
        ] {
            if crate::cancelled() {
                return true;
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
                        return true;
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
                        return true;
                    }
                    if product.matches_value(&v, false) {
                        count += 1;
                    }
                }
            }
            report(out, path, kind, count);
        }
    }
    incomplete
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(manual: bool) -> Product {
        let folder = PathBuf::from(r"c:\program files\atlas studio");
        if manual {
            Product::Manual {
                folders: vec![folder],
                required_stem: "atlasstudio".into(),
            }
        } else {
            Product::Installed(ReferenceTarget::Directory(folder))
        }
    }
    #[test]
    fn compatibility_requires_an_exe_path_and_never_reports_its_name() {
        let p = example(false);
        assert!(p.compatibility_path(r"C:\Program Files\Atlas Studio\Bin\Atlas.exe"));
        for invalid in [
            r"C:\Program Files\Atlas Studio Lite\Atlas.exe",
            r"C:\Program Files\Atlas Studio\..\Other\Atlas.exe",
            r"C:\Program Files\Atlas Studio\Atlas.dll",
            r#""C:\Program Files\Atlas Studio\Atlas.exe" /open"#,
            r"C:\Other.exe C:\Program Files\Atlas Studio\Atlas.exe",
            r"\\Server\Atlas Studio\Atlas.exe",
        ] {
            assert!(!p.compatibility_path(invalid));
        }
        let mut rows = vec![];
        let path = format!(r"HKCU\Software\{COMPAT}\Layers");
        report(&mut rows, path.clone(), "Compatibilité Windows", 2);
        assert_eq!(rows[0].path, path);
        assert!(!rows[0].movable);
        assert!(!serde_json::to_string(&rows).unwrap().contains("Atlas"));
    }
    #[test]
    fn app_paths_and_run_require_the_correlated_exe() {
        let p = Product::identify(&crate::inventory::code_fixture()).unwrap();
        let value = |s: &str| RegValue {
            vtype: REG_SZ,
            bytes: s
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect(),
        };
        let exe = r"C:\Programs\Microsoft VS Code\CODE.EXE";
        assert!(p.matches_value(&value(exe), true));
        let command = value(&format!(r#""{exe}" --start"#));
        assert!(p.matches_value(&command, false));
        assert!(!p.matches_value(&command, true));
        assert!(!p.matches_value(&value(exe), false));
        for other in [
            r"C:\Programs\Microsoft VS Code\helper.exe",
            r"C:\Programs\Microsoft VS Code\bin\Code.exe",
            r"C:\Programs\Microsoft VS Code Beta\Code.exe",
            r"C:\Other\Code.exe",
        ] {
            assert!(!p.matches_value(&value(other), true));
            let misleading = value(&format!(r#""{other}" "{exe}""#));
            assert!(!p.matches_value(&misleading, false));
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
