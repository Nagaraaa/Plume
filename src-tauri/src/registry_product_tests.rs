//! Synthetic hives under target/qa only. No predefined registry key,
//! desktop inventory, shell integration, administrator prompt or real app.
use super::super::super::{exchange_in, leaf, reserved, saved_name, snapshot, Item};
use super::*;
use crate::inventory::App;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};
use winreg::{enums, RegValue};

#[test]
fn installer_requires_literal_command_even_when_the_field_can_expand() {
    let hive = fixture(WinDirStat, "msi");
    let entry = hive.create_subkey(r"Software\Fixture").unwrap().0;
    let code = WinDirStat.id().strip_prefix("HKLM:").unwrap();
    let app = App {
        name: "WinDirStat 2.9.3".into(),
        version: "2.9.3".into(),
        publisher: "WinDirStat Team".into(),
        location: r"C:\Program Files\WinDirStat\".into(),
        uninstall: format!("MsiExec.exe /X{code}"),
        ..Default::default()
    };
    for (field, text) in [
        ("Publisher", &app.publisher),
        ("DisplayName", &app.name),
        ("DisplayVersion", &app.version),
        ("InstallLocation", &app.location),
        ("UninstallString", &app.uninstall),
    ] {
        entry.set_value(field, text).unwrap();
    }
    entry.set_value("WindowsInstaller", &1u32).unwrap();
    assert!(WinDirStat.entry(&entry, &app));
    let raw = |text: &str| RegValue {
        vtype: enums::REG_EXPAND_SZ,
        bytes: text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect(),
    };
    entry
        .set_raw_value("UninstallString", &raw(&app.uninstall))
        .unwrap();
    assert!(WinDirStat.entry(&entry, &app));
    for wrong in [
        format!("%INSTALLER% /X{code}"),
        format!("MsiExec.exe /X{code} /quiet"),
        format!("MsiExec.exe /X{code}\0ignored"),
        "MsiExec.exe /X{00000000-0000-0000-0000-000000000000}".into(),
    ] {
        entry
            .set_raw_value("UninstallString", &raw(&wrong))
            .unwrap();
        assert!(!WinDirStat.entry(&entry, &app));
    }
}

#[test]
fn identity_requires_the_original_package_and_exact_layout() {
    for (product, name, version, publisher) in [
        (WinDirStat, "WinDirStat 2.9.3", "2.9.3", "WinDirStat Team"),
        (
            HeidiSql,
            "HeidiSQL 12.23.0.7453",
            "12.23.0.7453",
            "Ansgar Becker",
        ),
        (KDiff3, "KDiff3", "1.12.6", "KDE e.V."),
        (
            DbBrowser,
            "DB Browser for SQLite",
            "3.13.1",
            "DB Browser for SQLite Team",
        ),
    ] {
        let id = product.id().split_once(':').unwrap().1;
        let view = if product == KDiff3 {
            r"WOW6432Node\"
        } else {
            ""
        };
        let dir = format!(r"C:\Program Files\{}", product.folder());
        let (icon, uninstall) = match product {
            HeidiSql => (
                format!(r"{dir}\heidisql.exe"),
                format!(r#""{dir}\unins000.exe""#),
            ),
            KDiff3 => (
                format!(r"{dir}\kdiff3.ico"),
                format!(r#""{dir}\uninstall.exe""#),
            ),
            WinDirStat => (String::new(), format!("MsiExec.exe /X{id}")),
            DbBrowser => (String::new(), format!("MsiExec.exe /I{id}")),
        };
        let app = App {
            id: product.id().into(),
            key: format!(r"HKLM\Software\{view}Microsoft\Windows\CurrentVersion\Uninstall\{id}"),
            scope: if product == KDiff3 {
                "PC · 32 bits"
            } else {
                "PC"
            }
            .into(),
            kind: if matches!(product, WinDirStat | DbBrowser) {
                "MSI"
            } else {
                "EXE"
            }
            .into(),
            location: dir.clone(),
            name: name.into(),
            version: version.into(),
            publisher: publisher.into(),
            icon,
            uninstall,
            inferred_metadata: product != HeidiSql,
            ..Default::default()
        };
        let dir = dir.to_lowercase();
        let dir = Path::new(&dir);
        assert!(product.identity(&app, dir), "{product:?}");
        for bad in [
            App {
                name: format!("{name} Preview"),
                ..app.clone()
            },
            App {
                version: "other".into(),
                ..app.clone()
            },
            App {
                publisher: "other".into(),
                ..app.clone()
            },
            App {
                shared: "Other".into(),
                ..app.clone()
            },
            App {
                location: r"C:\Program Files\Other".into(),
                ..app.clone()
            },
            App {
                uninstall: r"C:\Program Files\Other\remove.exe".into(),
                ..app.clone()
            },
            App {
                icon: r"C:\Program Files\Other\other.exe".into(),
                ..app.clone()
            },
            App {
                protected: true,
                ..app.clone()
            },
            App {
                id: format!("HKCU:{id}"),
                ..app.clone()
            },
        ] {
            assert!(!product.identity(&bad, dir), "{bad:?}");
        }
    }
}

fn populate(key: &RegKey, fields: Fields) {
    for &(form, names) in fields {
        for &name in names {
            match form {
                Number => key.set_value(name, &1u32),
                Zero => key.set_value(name, &0u32),
                Fixed(n) => key.set_raw_value(
                    name,
                    &RegValue {
                        vtype: enums::REG_BINARY,
                        bytes: vec![0x45; n],
                    },
                ),
                Blank => key.set_value(name, &""),
                Layout => key.set_value(name, &"1,2,3"),
                Literal(text) => key.set_value(name, &text),
                Dword(n) => key.set_value(name, &n),
                EmptyList => key.set_raw_value(
                    name,
                    &RegValue {
                        vtype: enums::REG_MULTI_SZ,
                        bytes: vec![0; 4],
                    },
                ),
                QtDefault(_) => panic!("opaque defaults require the original Qt profile"),
            }
            .unwrap();
        }
    }
}

fn fixture(product: Product, scenario: &str) -> RegKey {
    let mut dir = crate::isolated::fixture_dir().to_owned();
    for component in ["target", "qa"] {
        dir.push(component);
        if let Err(e) = fs::create_dir(&dir) {
            assert_eq!(e.kind(), ErrorKind::AlreadyExists);
        }
        assert!(crate::cleanup::plain(&dir));
    }
    dir.push(format!(
        "product-{}-{scenario}-{}",
        product.name(),
        crate::stamp()
    ));
    fs::create_dir(&dir).unwrap();
    let hive = RegKey::load_app_key(dir.join("test.dat"), true).unwrap();
    let key = hive
        .create_subkey(product.path().strip_prefix(r"HKCU\").unwrap())
        .unwrap()
        .0;
    match product {
        DbBrowser => populate(
            &key.create_subkey("General").unwrap().0,
            fields(product, "General").unwrap(),
        ),
        HeidiSql => populate(&key, fields(product, "").unwrap()),
        WinDirStat => {
            for &view in VIEWS {
                populate(
                    &key.create_subkey(view).unwrap().0,
                    fields(product, view).unwrap(),
                );
            }
        }
        KDiff3 => {
            key.create_subkey(r"diff-ext\history").unwrap();
        }
    }
    let parent = product.parent(&hive, enums::KEY_CREATE_SUB_KEY).unwrap();
    parent
        .create_subkey("Sibling")
        .unwrap()
        .0
        .set_value("Keep", &42u32)
        .unwrap();
    hive
}

fn receipt(product: Product, key: &RegKey) -> Item {
    let state = snapshot(key, product.path(), None).unwrap();
    Item {
        id: "123456789012345-18".into(),
        name: product.name().into(),
        category: "Registre".into(),
        bytes: 0,
        date: String::new(),
        path: product.path().into(),
        note: String::new(),
        partial: false,
        movable: true,
        reviewed: false,
        system_bin: false,
        safety: None,
        digest: state.digest,
        modified: state.stamp,
    }
}

// Independent checks include empty descendants, original case, registry
// types and raw bytes, not just the fingerprint used by Plume.
type Contents = BTreeMap<String, BTreeMap<String, (u32, Vec<u8>)>>;
fn inventory(key: &RegKey, path: String, result: &mut Contents) {
    let values = key
        .enum_values()
        .map(|r| {
            let (name, v) = r.unwrap();
            (name, (v.vtype as u32, v.bytes))
        })
        .collect();
    result.insert(path.clone(), values);
    for name in key.enum_keys() {
        let name = name.unwrap();
        inventory(
            &key.open_subkey(&name).unwrap(),
            format!(r"{path}\{name}"),
            result,
        );
    }
}

#[test]
fn round_trip_preserves_every_value_empty_key_and_sibling() {
    for (product, keys, values) in [(WinDirStat, 12, 169), (HeidiSql, 1, 29), (KDiff3, 3, 0)] {
        let hive = fixture(product, "roundtrip");
        let base = product.parent(&hive, enums::KEY_CREATE_SUB_KEY).unwrap();
        let key = base.open_subkey(product.name()).unwrap();
        let mut original = Contents::new();
        inventory(&key, "".into(), &mut original);
        assert_eq!(original.len(), keys);
        assert_eq!(original.values().map(BTreeMap::len).sum::<usize>(), values);
        let row = receipt(product, &key);
        let saved = saved_name(&row).unwrap();
        drop(key);
        exchange_in(&base, &row, &saved, false).unwrap();
        assert_eq!(
            base.open_subkey(product.name()).unwrap_err().kind(),
            ErrorKind::NotFound
        );
        let mut held = Contents::new();
        inventory(&base.open_subkey(&saved).unwrap(), "".into(), &mut held);
        assert_eq!(held, original);
        assert_eq!(
            base.open_subkey("Sibling")
                .unwrap()
                .get_value::<u32, _>("Keep")
                .unwrap(),
            42
        );
        exchange_in(&base, &row, &saved, true).unwrap();
        let mut restored = Contents::new();
        inventory(
            &base.open_subkey(product.name()).unwrap(),
            "".into(),
            &mut restored,
        );
        assert_eq!(restored, original);
        assert_eq!(
            base.open_subkey(&saved).unwrap_err().kind(),
            ErrorKind::NotFound
        );
        assert_eq!(
            base.open_subkey("Sibling")
                .unwrap()
                .get_value::<u32, _>("Keep")
                .unwrap(),
            42
        );
    }
}

#[test]
fn sqlite_profile_excludes_recent_databases_and_personal_settings() {
    let hive = fixture(DbBrowser, "recent");
    let profile = DbBrowser
        .parent(&hive, 0)
        .unwrap()
        .open_subkey(DbBrowser.name())
        .unwrap();
    let general = profile
        .open_subkey_with_flags("General", enums::KEY_READ | enums::KEY_WRITE)
        .unwrap();
    let allowed = fields(DbBrowser, "General").unwrap();
    assert!(preferences(&general, allowed).is_some());
    assert!(validate(DbBrowser, &profile).is_none());
    general
        .set_value("recentFileList", &vec!["private.sqlite"])
        .unwrap();
    assert!(preferences(&general, allowed).is_none());
    populate(&general, allowed);
    general.set_value("language", &"fr_FR").unwrap();
    assert!(preferences(&general, allowed).is_none());
    assert!(DbBrowser.related("DB Browser for SQLCipher"));
    let geometry = fields(DbBrowser, "MainWindow").unwrap()[0].0;
    assert!(!accepted(geometry, REG_BINARY, &[1; 156]));
}

#[test]
fn blocks_sessions_credentials_shared_keys_and_unknown_data() {
    for (product, child, field) in [
        (HeidiSql, "Servers", "Host"),
        (HeidiSql, "", "Password"),
        (HeidiSql, "", "Session"),
        (KDiff3, "diff-ext\\history", "File"),
        (KDiff3, "Shared", "Unknown"),
        (WinDirStat, "SearchView", "SearchHistory"),
        (WinDirStat, "PermissionsView", "ColorAccount1"),
        (WinDirStat, "Cleanups", "Command"),
        (WinDirStat, "Options", "Unknown"),
    ] {
        let hive = fixture(product, field);
        let base = product.parent(&hive, enums::KEY_CREATE_SUB_KEY).unwrap();
        let key = base
            .open_subkey_with_flags(product.name(), enums::KEY_READ | enums::KEY_WRITE)
            .unwrap();
        let row = receipt(product, &key);
        let saved = saved_name(&row).unwrap();
        if child.is_empty() {
            key.set_value(field, &"synthetic").unwrap();
        } else {
            key.create_subkey(child)
                .unwrap()
                .0
                .set_value(field, &"synthetic")
                .unwrap();
        }
        assert!(snapshot(&key, product.path(), None).is_none());
        assert!(exchange_in(&base, &row, &saved, false).is_err());
        assert!(base.open_subkey(product.name()).is_ok());
        assert_eq!(
            base.open_subkey(&saved).unwrap_err().kind(),
            ErrorKind::NotFound
        );
    }
}

#[test]
fn refuses_changed_but_well_formed_value_and_recreated_destination() {
    let hive = fixture(HeidiSql, "changed");
    let base = HeidiSql.parent(&hive, enums::KEY_CREATE_SUB_KEY).unwrap();
    let key = base
        .open_subkey_with_flags("HeidiSQL", enums::KEY_READ | enums::KEY_WRITE)
        .unwrap();
    let old = receipt(HeidiSql, &key);
    key.set_value("MainWinWidth", &810u32).unwrap();
    let row = receipt(HeidiSql, &key);
    drop(key);
    assert_ne!(old.digest, row.digest);
    let saved = saved_name(&row).unwrap();
    assert!(exchange_in(&base, &old, &saved, false).is_err());
    exchange_in(&base, &row, &saved, false).unwrap();
    let recreated = base.create_subkey("HeidiSQL").unwrap().0;
    recreated.set_value("Keep", &2u32).unwrap();
    assert!(exchange_in(&base, &row, &saved, true).is_err());
    assert_eq!(recreated.get_value::<u32, _>("Keep").unwrap(), 2);
    assert_eq!(
        base.open_subkey(&saved)
            .unwrap()
            .get_value::<u32, _>("MainWinWidth")
            .unwrap(),
        810
    );
}

#[test]
fn unexpected_empty_branch_or_altered_backup_stays_in_place() {
    let hive = fixture(KDiff3, "empty-sibling");
    let base = KDiff3.parent(&hive, enums::KEY_CREATE_SUB_KEY).unwrap();
    let row = receipt(KDiff3, &base.open_subkey("KDiff3").unwrap());
    let saved = saved_name(&row).unwrap();
    exchange_in(&base, &row, &saved, false).unwrap();
    base.create_subkey(format!(r"{saved}\Shared")).unwrap();
    assert!(exchange_in(&base, &row, &saved, true).is_err());
    assert!(base.open_subkey(format!(r"{saved}\Shared")).is_ok());
    assert_eq!(
        base.open_subkey("KDiff3").unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        base.open_subkey("Sibling")
            .unwrap()
            .get_value::<u32, _>("Keep")
            .unwrap(),
        42
    );
}

#[test]
fn case_variations_parent_editions_and_bad_data_never_grant_a_move() {
    for product in [WinDirStat, HeidiSql, KDiff3, DbBrowser] {
        assert_eq!(Product::registered(product.id()), Some(product));
        assert!(Product::registered(&format!("{}-Beta", product.id())).is_none());
        assert!(product.related(&format!("{} Beta", product.name())));
        assert_eq!(leaf(product.path()), Some(product.name()));
        assert!(reserved(product.path()));
        assert!(leaf(&product.path().to_ascii_uppercase()).is_none());
    }
    for path in [
        r"HKCU\Software\WinDirStat",
        r"HKCU\Software\KDE e.V.",
        r"HKCU\Software\HeidiSQL\Servers",
        r"HKCU\Software\KDiff3",
        r"HKCU\Software\sqlitebrowser",
        r"HKCU\Software\sqlitebrowser\sqlitebrowser Beta",
    ] {
        assert!(reserved(path));
        assert!(Product::at(path).is_none());
    }
    assert!(!accepted(Zero, REG_DWORD, &1u32.to_le_bytes()));
    assert!(!accepted(Layout, REG_SZ, &[b'1', 0, 0, 0, b'2', 0, 0, 0]));
    assert!(!accepted(Layout, REG_SZ, &[b'1', 0]));
    assert!(!accepted(Number, REG_SZ, &[0; 4]));
    assert!(!accepted(Blank, REG_SZ, &[b'A', 0, 0, 0]));
    assert!(!accepted(Fixed(4), REG_BINARY, &[0; 8]));
}
