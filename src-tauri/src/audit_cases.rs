//! All filesystem and registry cases run below the isolated child profile.
use super::*;

fn isolated(name: &str, f: impl FnOnce(&Path, &RegKey)) {
    with_hives(&format!("coverage::audit::{name}"), |root, user, _| {
        assert!(cleanup::vault().unwrap().starts_with(root));
        f(root, user)
    })
}
fn folder(root: &Path, product: &str) -> Item {
    let app = App {
        name: product.to_owned(),
        id: format!("HKCU:{product}"),
        ..Default::default()
    };
    let dir = root.join("Local").join(product);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("payload.bin"), b"test").unwrap();
    let mut row = cleanup::leftovers(&app, false, false)
        .unwrap()
        .into_iter()
        .find(|it| Path::new(&it.path) == dir)
        .unwrap();
    safety::prepare(&mut row, Some(&app));
    assert!(row.movable && !row.safety.as_ref().unwrap().bulk);
    row
}
fn backup() -> Item {
    let rows = cleanup::saved().unwrap();
    assert_eq!(rows.len(), 1);
    rows.into_iter().next().unwrap()
}
fn hook(when: &'static str, action: impl FnOnce() + 'static) {
    assert!(safety::HOOK
        .replace(Some((when, Box::new(action))))
        .is_none());
}
fn held_path() -> std::path::PathBuf {
    let root = cleanup::vault().unwrap();
    fs::read_dir(root).unwrap().next().unwrap().unwrap().path()
}
fn altered(path: &Path) {
    let before = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, b"edit").unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(before)
        .unwrap();
}

#[test]
fn same_size_same_timestamp() {
    isolated("same_size_same_timestamp", |root, _| {
        let first = folder(root, "Amber Test");
        let file = Path::new(&first.path).join("payload.bin");
        altered(&file);
        assert!(cleanup::hold(&first).is_err());
        assert_eq!(fs::read(file).unwrap(), b"edit");
        let second = folder(root, "Cyan Test");
        cleanup::hold(&second).unwrap();
        let held = backup();
        let payload = cleanup::vault()
            .unwrap()
            .join(&held.id)
            .join(r"contenu\payload.bin");
        altered(&payload);
        assert!(cleanup::restore(&held).is_err());
        assert!(!Path::new(&held.path).exists());
        assert_eq!(fs::read(payload).unwrap(), b"edit");
        assert_eq!(backup(), held);
    })
}

#[test]
fn receipt_pinned_then_orphan_visible() {
    isolated("receipt_pinned_then_orphan_visible", |root, _| {
        let row = folder(root, "Amber Test");
        hook("rename", || {
            let d = held_path();
            assert!(fs::rename(d.join("origine.json"), d.join("offline")).is_err());
            assert!(fs::rename(&d, d.with_extension("other")).is_err());
        });
        cleanup::hold(&row).unwrap();
        assert!(safety::HOOK.take().is_none());
        let held = backup();
        let d = held_path();
        fs::rename(d.join("origine.json"), d.join("offline")).unwrap();
        let list = block_on(vault()).unwrap();
        assert_eq!(list.len(), 1);
        assert!(!list[0].item.movable && list[0].restore_only);
        assert!(cleanup::restore(&held).is_err());
        assert_eq!(fs::read(d.join(r"contenu\payload.bin")).unwrap(), b"test");
        fs::rename(d.join("offline"), d.join("origine.json")).unwrap();
        cleanup::restore(&held).unwrap();
        assert_eq!(
            fs::read(Path::new(&row.path).join("payload.bin")).unwrap(),
            b"test"
        );
    })
}

#[test]
fn arrival_before_rename() {
    isolated("arrival_before_rename", |root, _| {
        let row = folder(root, "Amber Test");
        let p = Path::new(&row.path).to_owned();
        hook("rename", move || {
            fs::write(p.join("late.docx"), b"keep").unwrap()
        });
        assert!(cleanup::hold(&row).is_err());
        assert_eq!(
            fs::read(Path::new(&row.path).join("late.docx")).unwrap(),
            b"keep"
        );
        assert_eq!(
            fs::read(Path::new(&row.path).join("payload.bin")).unwrap(),
            b"test"
        );
    })
}

#[test]
fn post_move_conflict_preserves_both() {
    isolated("post_move_conflict_preserves_both", |root, _| {
        let row = folder(root, "Amber Test");
        let p = Path::new(&row.path).to_owned();
        hook("moved", move || {
            fs::create_dir(&p).unwrap();
            fs::write(p.join("payload.bin"), b"new").unwrap();
            fs::write(held_path().join(r"contenu\late.docx"), b"keep").unwrap();
        });
        assert!(cleanup::hold(&row).is_err());
        assert_eq!(
            fs::read(Path::new(&row.path).join("payload.bin")).unwrap(),
            b"new"
        );
        assert_eq!(
            fs::read(held_path().join(r"contenu\payload.bin")).unwrap(),
            b"test"
        );
        assert_eq!(
            fs::read(held_path().join(r"contenu\late.docx")).unwrap(),
            b"keep"
        );
        assert!(cleanup::restore(&backup()).is_err());
    })
}

#[test]
fn batch_reinstalled_between_entries() {
    isolated("batch_reinstalled_between_entries", |root, user| {
        let name = PRODUCTS[0];
        let first = folder(root, name);
        user.create_subkey(CATALOG).unwrap();
        let second = root.join("Roaming").join(name);
        fs::create_dir(&second).unwrap();
        fs::write(second.join("payload.bin"), b"test").unwrap();
        let mut next = cleanup::inspect(second.clone(), "Dossier", &first.note, true).unwrap();
        let app = App {
            id: format!("HKCU:{name}"),
            name: name.into(),
            ..Default::default()
        };
        safety::prepare(&mut next, Some(&app));
        let receipt = record_removal(
            &mut REMOVED.lock().unwrap(),
            &app,
            None,
            inventory::Outcome::Completed,
            true,
        )
        .unwrap();
        *SCAN_APP.lock().unwrap() = Some(ScanOrigin {
            app,
            was_registered: false,
            receipt: Some(receipt),
        });
        let ids = [first.id.clone(), next.id.clone()];
        *SCAN.lock().unwrap() = vec![first, next];
        fs::create_dir_all(root.join("Apps64").join(VENDOR).join(name)).unwrap();
        let base = root.to_owned();
        hook("success", move || {
            register(&base, &RegKey::predef(HKEY_CURRENT_USER), name)
        });
        let report = change(&ids, false, Some(true)).unwrap();
        assert_eq!(report.done, ids[..1]);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(fs::read(second.join("payload.bin")).unwrap(), b"test");
        let held = backup();
        assert!(cleanup::restore(&held).is_err());
        park_registration(user, name);
        cleanup::restore(&held).unwrap();
        assert_eq!(
            fs::read(Path::new(&held.path).join("payload.bin")).unwrap(),
            b"test"
        );
    })
}

#[test]
fn first_error_stops_following_items() {
    isolated("first_error_stops_following_items", |root, _| {
        let rows: Vec<_> = ["Amber Test", "Cyan Test", "Green Test"]
            .into_iter()
            .map(|name| folder(root, name))
            .collect();
        let ids = rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        let second = Path::new(&rows[1].path).to_owned();
        let third = Path::new(&rows[2].path).to_owned();
        *SCAN.lock().unwrap() = rows;
        hook("success", move || {
            fs::write(second.join("work.docx"), b"document").unwrap()
        });
        let report = change(&ids, false, Some(true)).unwrap();
        assert_eq!(report.done, ids[..1]);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(fs::read(third.join("payload.bin")).unwrap(), b"test");
        cleanup::restore(&backup()).unwrap();
    })
}

#[test]
fn generic_key_seal_and_sharing() {
    isolated("generic_key_seal_and_sharing", |root, user| {
        let name = PRODUCTS[0];
        let app = App {
            id: format!("HKCU:{name}"),
            name: name.into(),
            publisher: VENDOR.into(),
            ..Default::default()
        };
        let parent = user.create_subkey(format!(r"Software\{VENDOR}")).unwrap().0;
        parent.set_value("unrelated", &7u32).unwrap();
        let k = parent.create_subkey(name).unwrap().0;
        k.set_value("Choice", &12u32).unwrap();
        k.set_value("", &"été").unwrap();
        let mut rows = cleanup::leftovers(&app, false, false).unwrap();
        registry::enable(&mut rows, &app);
        let row = rows
            .iter_mut()
            .find(|it| it.category == "Registre" && it.name == name)
            .unwrap();
        safety::prepare(row, Some(&app));
        assert!(safety::hash(row).is_some());
        cleanup::hold(row).unwrap();
        let held = backup();
        assert!(parent.open_subkey(name).is_err());
        k.set_value("Choice", &13u32).unwrap();
        assert!(cleanup::restore(&held).is_err());
        k.set_value("Choice", &12u64).unwrap();
        assert!(cleanup::restore(&held).is_err());
        k.set_value("Choice", &12u32).unwrap();
        fs::create_dir_all(root.join("Apps64").join(VENDOR).join(name)).unwrap();
        register(root, user, name);
        assert!(cleanup::restore(&held).is_err());
        park_registration(user, name);
        let occupied = parent.create_subkey(name).unwrap().0;
        occupied.set_value("Choice", &91u32).unwrap();
        assert!(cleanup::restore(&held).is_err());
        assert_eq!(occupied.get_value::<u32, _>("Choice").unwrap(), 91);
        parent.rename_subkey(name, "Preserved").unwrap();
        cleanup::restore(&held).unwrap();
        let original = parent.open_subkey(name).unwrap();
        assert_eq!(original.get_value::<u32, _>("Choice").unwrap(), 12);
        assert_eq!(original.get_value::<String, _>("").unwrap(), "été");
        assert_eq!(parent.get_value::<u32, _>("unrelated").unwrap(), 7);
    })
}

#[test]
fn transaction_history_never_overwrites_or_restores_to_a_new_owner() {
    isolated(
        "transaction_history_never_overwrites_or_restores_to_a_new_owner",
        |root, user| {
            let link = root.join(r"Roaming\Amber Test.lnk");
            let exe = root.join(r"Apps64\Amber Test\amber.exe");
            fs::create_dir_all(exe.parent().unwrap()).unwrap();
            let data = winreg::RegValue {
                vtype: REG_MULTI_SZ,
                bytes: format!("{}\0{}\0\0", link.display(), exe.display())
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            };
            let base = r"Software\Microsoft\Windows\CurrentVersion\UFH\SHC";
            let key = user.create_subkey(base).unwrap().0;
            key.set_raw_value("7", &data).unwrap();
            key.set_value("8", &"unrelated").unwrap();
            let row = registry::value::history_fixture(base, "7", &data, &exe, Some(&link));
            fs::write(&exe, b"inert").unwrap();
            assert!(cleanup::hold(&row).is_err());
            assert_eq!(key.get_raw_value("7").unwrap(), data);
            fs::rename(&exe, root.join("parked")).unwrap();
            // On Server the application hive has no transaction manager.
            // That failure must preserve both values. The VM also exercises
            // this case on a fresh transaction-capable guest subtree.
            if std::env::var("PLUME_LAB_TX").as_deref() != Ok("1") {
                let tx = winreg::transaction::Transaction::new().unwrap();
                if matches!(RegKey::predef(HKEY_CURRENT_USER).open_subkey_transacted_with_options_flags("Software",&tx,0,KEY_READ|KEY_WOW64_64KEY),
                    Err(e) if e.raw_os_error()==Some(6801))
                {
                    assert!(cleanup::hold(&row).is_err());
                    assert!(cleanup::saved().unwrap().is_empty());
                    assert_eq!(key.get_raw_value("7").unwrap(), data);
                    assert_eq!(key.get_value::<String, _>("8").unwrap(), "unrelated");
                    return;
                }
            }
            let reappearing = exe.clone();
            hook("transaction", move || {
                fs::write(reappearing, b"new installation").unwrap()
            });
            assert!(cleanup::hold(&row).is_err());
            assert!(safety::HOOK.take().is_none());
            assert!(cleanup::saved().unwrap().is_empty());
            assert_eq!(key.get_raw_value("7").unwrap(), data);
            fs::rename(&exe, root.join("parked-new")).unwrap();
            cleanup::hold(&row).unwrap();
            assert!(key.get_raw_value("7").is_err());
            let held = backup();
            fs::write(&link, b"new link").unwrap();
            assert!(cleanup::restore(&held).is_err());
            fs::rename(&link, root.join("parked-link")).unwrap();
            key.set_value("7", &"new owner").unwrap();
            assert!(cleanup::restore(&held).is_err());
            assert_eq!(key.get_value::<String, _>("7").unwrap(), "new owner");
            key.delete_value("7").unwrap();
            cleanup::restore(&held).unwrap();
            assert_eq!(key.get_raw_value("7").unwrap(), data);

            cleanup::hold(&row).unwrap();
            let mut older = backup();
            older.safety = None;
            let file = cleanup::vault()
                .unwrap()
                .join(&older.id)
                .join("origine.json");
            fs::write(file, serde_json::to_vec_pretty(&older).unwrap()).unwrap();
            assert!(safety::legacy(&older));
            fs::write(&exe, b"returned").unwrap();
            assert!(cleanup::restore(&older).is_err());
            assert!(key.get_raw_value("7").is_err());
            fs::rename(&exe, root.join("parked-again")).unwrap();
            fs::write(&link, b"returned link").unwrap();
            assert!(cleanup::restore(&older).is_err());
            fs::rename(&link, root.join("another-link")).unwrap();
            cleanup::restore(&older).unwrap();
            assert_eq!(key.get_raw_value("7").unwrap(), data);
            assert_eq!(key.get_value::<String, _>("8").unwrap(), "unrelated");
        },
    )
}

#[test]
fn shared_values_veto_both_depths_and_views() {
    isolated("shared_values_veto_both_depths_and_views", |_, user| {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let key = user
                .create_subkey(format!(r"Software\Audit\{view}"))
                .unwrap()
                .0;
            key.set_value("ProductName", &"Amber Test").unwrap();
            assert!(machine_key::eligible_snapshot_for_test(&key, view));
            for marker in ["SharedLicense", " CommonData", "Password", "ApiToken"] {
                key.set_value(marker, &1u32).unwrap();
                assert!(!machine_key::eligible_snapshot_for_test(&key, view));
                key.delete_value(marker).unwrap();
            }
            let child = key.create_subkey("Settings").unwrap().0;
            child.set_value("Color", &17u32).unwrap();
            assert!(machine_key::eligible_snapshot_for_test(&key, view));
            child.set_value("SharedSecret", &"keep").unwrap();
            assert!(!machine_key::eligible_snapshot_for_test(&key, view));
            assert_eq!(
                child.get_value::<String, _>("SharedSecret").unwrap(),
                "keep"
            );
        }
    })
}

#[test]
fn old_receipts_require_explicit_recovery() {
    isolated("old_receipts_require_explicit_recovery", |root, _| {
        let first = folder(root, "Amber Test");
        let second = folder(root, "Cyan Test");
        cleanup::hold(&first).unwrap();
        cleanup::hold(&second).unwrap();
        let held = cleanup::saved().unwrap();
        let dir = cleanup::vault().unwrap().join(&held[0].id);
        let mut old = held[0].clone();
        old.safety = None;
        fs::write(
            dir.join("origine.json"),
            serde_json::to_vec_pretty(&old).unwrap(),
        )
        .unwrap();
        let entries = block_on(vault()).unwrap();
        let legacy = entries.iter().find(|row| row.item.id == old.id).unwrap();
        assert!(legacy.unverified && legacy.restore_only);
        assert!(change(&[old.id.clone(), held[1].id.clone()], true, None).is_err());
        silent_cancel(&change(std::slice::from_ref(&old.id), true, Some(false)).unwrap());
        assert_eq!(cleanup::saved().unwrap().len(), 2);
        let result = change(std::slice::from_ref(&old.id), true, Some(true)).unwrap();
        assert_eq!(result.done, vec![old.id.clone()]);
        assert_eq!(
            fs::read(Path::new(&old.path).join("payload.bin")).unwrap(),
            b"test"
        );
        cleanup::restore(&held[1]).unwrap();
    })
}

#[test]
fn transaction_history_badge_exact_or_nothing() {
    isolated(
        "transaction_history_badge_exact_or_nothing",
        |root, user| {
            let exe = root.join(r"Apps64\Amber Test\amber.exe");
            let base =
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\FeatureUsage\AppBadgeUpdated";
            let slot = r"{6D809377-6AF0-444B-8957-A3773F02200E}\Amber Test\amber.exe";
            let key = user.create_subkey(base).unwrap().0;
            key.set_value(slot, &1193u32).unwrap();
            key.set_value("unrelated", &47u32).unwrap();
            let data = key.get_raw_value(slot).unwrap();
            let row = registry::value::history_fixture(base, slot, &data, &exe, None);
            if std::env::var("PLUME_LAB_TX").as_deref() != Ok("1") && cleanup::hold(&row).is_err() {
                let tx = winreg::transaction::Transaction::new().unwrap();
                assert!(
                    matches!(RegKey::predef(HKEY_CURRENT_USER).open_subkey_transacted_with_options_flags("Software",&tx,0,KEY_READ|KEY_WOW64_64KEY),
                    Err(e) if e.raw_os_error()==Some(6801))
                );
                assert_eq!(key.get_raw_value(slot).unwrap(), data);
                return;
            }
            if std::env::var("PLUME_LAB_TX").as_deref() == Ok("1") {
                cleanup::hold(&row).unwrap()
            }
            let held = backup();
            assert!(key.get_raw_value(slot).is_err());
            let target = user
                .open_subkey_with_flags(r"Software\Plume\SavedValues", KEY_ALL_ACCESS)
                .unwrap();
            target.set_value(&held.id, &5u32).unwrap();
            assert!(cleanup::restore(&held).is_err());
            assert!(key.get_raw_value(slot).is_err());
            assert!(!cleanup::listed().unwrap()[0].movable);
            target.set_raw_value(&held.id, &data).unwrap();
            cleanup::restore(&held).unwrap();
            assert_eq!(key.get_raw_value(slot).unwrap(), data);
            assert_eq!(key.get_value::<u32, _>("unrelated").unwrap(), 47);
        },
    )
}

#[test]
fn older_personal_profile_is_recoverable_but_never_a_new_removal() {
    isolated(
        "older_personal_profile_is_recoverable_but_never_a_new_removal",
        |root, _| {
            use sha2::{Digest, Sha256};
            let profile = root.join(r"Roaming\Notepad++");
            fs::create_dir(&profile).unwrap();
            let mut tree = Sha256::new();
            tree.update(b"Plume/roaming/v1\0");
            let files = [
                ("config.xml", "<NotepadPlus><GUIConfigs/></NotepadPlus>"),
                (
                    "session.xml",
                    "<NotepadPlus><Session activeView='0'/></NotepadPlus>",
                ),
                (
                    "shortcuts.xml",
                    "<NotepadPlus><Macros><Macro name='My macro'/></Macros></NotepadPlus>",
                ),
            ];
            for (name, data) in files {
                fs::write(profile.join(name), data).unwrap();
                tree.update(name.as_bytes());
                tree.update([0, 1]);
                tree.update(Sha256::digest(data.as_bytes()));
            }
            let mut row = cleanup::inspect(
                profile.clone(),
                "Dossier",
                "Préférences de l’application",
                true,
            )
            .unwrap();
            let mut digest = Sha256::new();
            digest.update(b"profile-v1:");
            digest.update(row.path.as_bytes());
            digest.update([0]);
            digest.update(residue::hex(&tree.finalize()));
            row.digest = format!("profile-v1:{}", residue::hex(&digest.finalize()));
            assert!(row.movable);
            assert!(cleanup::hold(&row).is_err());
            row.id = "123456789-640".into();
            let dir = cleanup::vault().unwrap().join(&row.id);
            fs::create_dir(&dir).unwrap();
            fs::write(
                dir.join("origine.json"),
                serde_json::to_vec_pretty(&row).unwrap(),
            )
            .unwrap();
            let stored = dir.join("contenu");
            fs::rename(&profile, &stored).unwrap();
            assert!(safety::legacy(&row));
            let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
            let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Notepad++";
            machine.create_subkey(key).unwrap();
            assert!(cleanup::restore(&row).is_err());
            assert!(!profile.exists());
            machine.delete_subkey(key).unwrap();
            let path = stored.join("shortcuts.xml");
            let original_time = fs::metadata(&path).unwrap().modified().unwrap();
            let replace_content = |text: &str| {
                fs::write(&path, text).unwrap();
                fs::File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(original_time)
                    .unwrap();
            };
            assert!(residue::validate(&row, &stored));
            assert!(safety::check(&row).is_ok());
            replace_content(&files[2].1.replace("My macro", "My other"));
            assert!(!residue::validate(&row, &stored));
            assert!(cleanup::restore(&row).is_err());
            assert!(!profile.exists());
            replace_content(files[2].1);
            assert!(residue::validate(&row, &stored));
            let result = change(std::slice::from_ref(&row.id), true, Some(true)).unwrap();
            assert_eq!(result.done, vec![row.id], "{:?}", result.errors);
            for (name, expected) in files {
                assert_eq!(fs::read_to_string(profile.join(name)).unwrap(), expected);
            }
        },
    )
}

// Let Windows close all handles while the operation is in flight. Unlike an
// injected error, this cannot run the caller's rollback or receipt retirement.
#[test]
fn process_exit_before_and_after_rename() {
    const CASE: &str = "process_exit_before_and_after_rename";
    const STAGE: &str = "PLUME_TEST_EXIT_STAGE";
    if let Ok(when) = std::env::var(STAGE) {
        let local = cleanup::envpath("LOCALAPPDATA");
        let parent = crate::isolated::fixture_dir().join("target").join("qa");
        assert_eq!(
            local.parent().and_then(Path::parent),
            Some(parent.as_path())
        );
        assert_eq!(local.file_name().unwrap(), "Local");
        assert!(cleanup::vault().unwrap().starts_with(&local));
        let dir = local.join("Exit Fixture");
        assert_eq!(fs::read(dir.join("payload.bin")).unwrap(), b"test");
        let mut row = cleanup::inspect(
            dir,
            "Dossier",
            "Nom exact · peut contenir des données personnelles",
            true,
        )
        .unwrap();
        safety::prepare(&mut row, None);
        match when.as_str() {
            "receipt" => hook("receipt", || std::process::exit(76)),
            "moved" => hook("moved", || std::process::exit(77)),
            _ => panic!("unknown checkpoint"),
        }
        cleanup::hold(&row).unwrap();
        panic!("child must exit without unwinding");
    }
    isolated(CASE, |root, _| {
        let source = root.join(r"Local\Exit Fixture");
        fs::create_dir(&source).unwrap();
        let data = source.join("payload.bin");
        fs::write(&data, b"test").unwrap();
        let run = |stage: &str| {
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    &format!("isolated::coverage::audit::{CASE}"),
                    "--test-threads=1",
                ])
                .env(STAGE, stage)
                .output()
                .unwrap()
        };
        let early = run("receipt");
        assert_eq!(early.status.code(), Some(76), "{early:?}");
        assert_eq!(fs::read(&data).unwrap(), b"test");
        assert!(cleanup::listed().unwrap().is_empty());
        let late = run("moved");
        assert_eq!(late.status.code(), Some(77), "{late:?}");
        assert!(!source.exists());
        let found = cleanup::listed().unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].movable);
        cleanup::restore(&found[0]).unwrap();
        assert_eq!(fs::read(&data).unwrap(), b"test");
        assert!(cleanup::listed().unwrap().is_empty());
    })
}
