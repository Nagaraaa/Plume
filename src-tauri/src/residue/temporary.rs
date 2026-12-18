//! A dedicated temporary cache must identify its product independently of
//! the already verified local profile. No searches in the rest of Temp.
use super::{bind, cache_entry, digest, App, Kind, Record};
use crate::{cleanup, empty_install, fingerprint, reviewed};
use serde::Deserialize;
use std::{io::Read, os::windows::fs::MetadataExt, path::Path};
use windows_sys::Win32::{
    Storage::FileSystem::{
        FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM,
    },
    UI::Shell::CSIDL_LOCAL_APPDATA,
};

const LABEL_LIMIT: u64 = 1024;
const UNSAFE: u32 = FILE_ATTRIBUTE_HIDDEN
    | FILE_ATTRIBUTE_SYSTEM
    | FILE_ATTRIBUTE_ENCRYPTED
    | FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_READONLY;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Local,
    Temporary,
}

impl Role {
    fn descriptions(self) -> &'static [&'static str] {
        match self {
            Self::Local => &["cache", "local cache", "application cache"],
            Self::Temporary => &["temp", "temporary", "temporary cache", "temporary files"],
        }
    }

    fn accepts(self, text: &str) -> bool {
        self.descriptions()
            .iter()
            .any(|s| s.eq_ignore_ascii_case(text))
    }
}

// Accept an exact, standalone label only. A JSON manifest may not contain
// additional fields (including duplicate properties) or user content.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Label<'a> {
    #[serde(alias = "productName")]
    product: &'a str,
    #[serde(rename = "type", alias = "kind")]
    role: &'a str,
}

fn identifies(bytes: &[u8], product: &str, role: Role) -> bool {
    if bytes.len() as u64 > LABEL_LIMIT || !crate::scope::profile_product(product) {
        return false;
    }
    let Ok(raw) = std::str::from_utf8(bytes) else {
        return false;
    };
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if raw.starts_with('{') {
        return serde_json::from_str::<Label>(raw)
            .is_ok_and(|label| label.product == product && role.accepts(label.role));
    }
    raw.strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .unwrap_or(raw)
        .strip_prefix(product)
        .and_then(|tail| tail.strip_prefix(' '))
        .is_some_and(|description| role.accepts(description))
}

fn acceptable_path(relative: &Path, directory: bool, role: Role) -> bool {
    match role {
        Role::Temporary => !directory && relative.as_os_str() == "cache.dat",
        Role::Local => cache_entry(relative, directory),
    }
}

fn inspect(root: &Path, product: &str, role: Role) -> Option<String> {
    if !fingerprint::valid_path(root)
        || !cleanup::plain(root)
        || root.symlink_metadata().ok()?.file_attributes() & UNSAFE != 0
    {
        return None;
    }
    let mut found = false;
    let tree = fingerprint::checked_tree(root, LABEL_LIMIT, |relative, directory| {
        let path = root.join(relative);
        if found
            || !acceptable_path(relative, directory, role)
            || path.symlink_metadata().ok()?.file_attributes() & UNSAFE != 0
            || !empty_install::no_streams(root)
        {
            return None;
        }
        if directory {
            return empty_install::no_streams(&path).then_some(true);
        }
        // checked_tree pins both objects through this read and the final hash.
        // Never consult another path from the contents of a candidate.
        if !fingerprint::unnamed_only(&path) {
            return None;
        }
        let mut bytes = vec![];
        std::fs::File::open(&path)
            .ok()?
            .take(LABEL_LIMIT + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        found = identifies(&bytes, product, role);
        found.then_some(true)
    })
    .ok()?;
    found.then_some(tree)
}

pub(super) fn known_parent(path: &Path) -> bool {
    reviewed::known_folder(CSIDL_LOCAL_APPDATA).is_some_and(|local| {
        local == cleanup::envpath("USERPROFILE").join(r"AppData\Local")
            && path.parent().is_some_and(|p| p == local.join("Temp"))
    })
}

pub(super) fn hash(path: &Path, product: &str) -> Option<String> {
    inspect(path, product, Role::Temporary)
}

pub(super) fn local_cache(app: &App) -> Option<String> {
    let root = Kind::Local.path(&app.name);
    if root.parent()? != reviewed::known_folder(CSIDL_LOCAL_APPDATA)? {
        return None;
    }
    bind(&root, &inspect(&root, &app.name, Role::Local)?)
}

// An otherwise valid flat label may itself be the name of a different
// application. Never allow the path or the other app's name to disambiguate.
fn unambiguous(app: &App, current: &[App]) -> bool {
    let labels: Vec<_> = Role::Temporary
        .descriptions()
        .iter()
        .chain(Role::Local.descriptions())
        .map(|role| format!("{} {role}", app.name))
        .collect();
    !current
        .iter()
        .filter(|other| other.id != app.id)
        .any(|other| {
            crate::scope::edition_conflict(&other.name, |name| {
                labels
                    .iter()
                    .any(|label| cleanup::same_windows_name(name, label) != Some(false))
            })
        })
}

pub(super) fn corroborated(app: &App, records: &[Record], current: &[App]) -> bool {
    let path = Kind::Temporary.path(&app.name);
    path.parent() == Some(std::env::temp_dir().as_path())
        && known_parent(&path)
        && records.iter().any(|r| {
            r.kind == Kind::Local
                && r.path == Kind::Local.path(&app.name)
                && r.exclusive(app, current)
                && local_cache(app).as_ref() == Some(&r.hash)
        })
        && unambiguous(app, current)
}

pub(super) fn capture(app: &App, records: &[Record], current: &[App]) -> Option<Record> {
    let kind = Kind::Temporary;
    let path = kind.path(&app.name);
    if app.scope != "Session"
        || app.version.trim().is_empty()
        || !empty_install::distinctive(&app.name, &app.publisher)
        || !records.iter().any(|r| r.kind == Kind::Install)
        || !cleanup::plain(&path)
        || !corroborated(app, records, current)
    {
        return None;
    }
    let record = Record {
        object: crate::fingerprint::object_id(&path)?,
        kind,
        hash: digest(kind, &path, &path, None)?,
        path,
        declaration: None,
    };
    record.exclusive(app, current).then_some(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_identify_the_whole_product_and_the_correct_role() {
        let name = "Étoile Verte";
        assert!(identifies(
            "Étoile Verte Temporary Cache".as_bytes(),
            name,
            Role::Temporary
        ));
        assert!(identifies(
            "Étoile Verte Cache\r\n".as_bytes(),
            name,
            Role::Local
        ));
        for value in [
            "Étoile Verte",
            "Étoile Verte Beta temporary",
            "Étoile Verte temporaRy\nPersonal notes",
            "Étoile Verte  temporary",
            "Étoile Verte temporary\0",
            "Étoile Verte temporary and notes",
            "Étoile Verte cache",
            "Etoile Verte temporary",
            "Étoile VertePro temporary",
            "Cache for Étoile Verte",
            "Étoile temporary",
            "temporary",
        ] {
            assert!(
                !identifies(value.as_bytes(), name, Role::Temporary),
                "{value}"
            );
        }
        assert!(!identifies(&[0xff, 0x00], name, Role::Local));
    }

    #[test]
    fn cache_manifest_is_bounded_and_contains_nothing_else() {
        let product = "Aurora Studio";
        let valid = br#"{"product":"Aurora Studio","type":"temporary files"}"#;
        assert!(identifies(valid, product, Role::Temporary));
        assert!(!identifies(valid, product, Role::Local));
        assert!(identifies(
            br#"{"kind":"cache","productName":"Aurora Studio"}"#,
            product,
            Role::Local
        ));
        let mut too_big = valid.to_vec();
        too_big.resize(LABEL_LIMIT as usize + 1, b' ');
        assert!(!identifies(&too_big, product, Role::Temporary));
        for raw in [
            r#"{"type":"temporary","product":"Aurora Studio","user":"notes"}"#,
            r#"{"type":"temp","product":"Aurora Studio","productName":"Aurora Studio"}"#,
            r#"{"type":"temp","product":"Aurora Studio Beta"}"#,
            r#"{"product":"Aurora Studio","kind":"temporary","type":"temporary"}"#,
            r#"{"type":"temp","product":"Aurora Studio"}{}"#,
        ] {
            assert!(!identifies(raw.as_bytes(), product, Role::Temporary));
        }
    }

    #[test]
    fn temporary_cannot_contain_a_subfolder_stream_or_personal_file() {
        let allowed = |file: &str, dir| acceptable_path(Path::new(file), dir, Role::Temporary);
        assert!(allowed("cache.dat", false));
        assert!(!allowed("cache.dat", true));
        for file in [
            "cache.dat.txt",
            "cache.dat:metadata",
            "notes.docx",
            r"Shared\cache.dat",
            "Cache.dat",
        ] {
            assert!(!allowed(file, false));
        }
    }

    #[test]
    fn another_installed_product_cannot_be_mistaken_for_a_flat_label() {
        let subject = App {
            id: "one".into(),
            name: "Aurora Studio".into(),
            ..App::default()
        };
        let peer = |name: &str| App {
            id: "two".into(),
            name: name.into(),
            ..App::default()
        };
        assert!(unambiguous(&subject, &[peer("Aurora Studio Beta")]));
        assert!(!unambiguous(&subject, &[peer("Aurora Studio Cache")]));
        assert!(!unambiguous(
            &subject,
            &[peer("Aurora Studio Temporary 2.3.8")]
        ));
    }
}
