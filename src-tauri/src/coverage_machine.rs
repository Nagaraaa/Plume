//! Machine-key command tests. Only the private hives and inert test files
//! provisioned in the isolated child are used. No process requests elevation.
use super::*;
use std::collections::BTreeMap;

const PRODUCT: &str = PRODUCTS[0];
const VERSION: &str = "2.4.0";
const ENTRY: &str = "PlumeMachine";
const ID: &str = "HKLM:PlumeMachine";
const PARENT: &str = r"Software\Pollen Labs";
const PATH: &str = r"HKLM\Software\Pollen Labs\Aster Reader";

fn binary(key: &RegKey, byte: u8) {
    key.set_raw_value(
        "Payload",
        &winreg::RegValue {
            vtype: REG_BINARY,
            bytes: vec![0, 0xff, byte, 0, 0x80],
        },
    )
    .unwrap();
}

fn values(parent: &RegKey, name: &str) -> BTreeMap<String, (u32, Vec<u8>)> {
    let key = parent.open_subkey(name).unwrap();
    let mut result = BTreeMap::new();
    for row in key.enum_values() {
        let (name, value) = row.unwrap();
        assert!(result
            .insert(name, (value.vtype as u32, value.bytes))
            .is_none());
    }
    assert_eq!(result.len(), key.query_info().unwrap().values as usize);
    result
}

fn absent(parent: &RegKey, name: &str) {
    assert!(matches!(parent.open_subkey(name), Err(e) if e.kind() == std::io::ErrorKind::NotFound));
}

fn fixture(case: &str, existed: bool, exercise: impl FnOnce(&Path, &RegKey, &RegKey, &str)) {
    super::super::with_hives(
        &format!("coverage::machine::{case}"),
        |root, user, machine| {
            for (var, folder) in [
                ("APPDATA", "Roaming"),
                ("USERPROFILE", "User"),
                ("PUBLIC", "Public"),
                ("ProgramData", "Common"),
                ("ProgramFiles", "Apps64"),
            ] {
                assert_eq!(cleanup::envpath(var), root.join(folder));
            }
            fs::create_dir(root.join(r"Local\FixtureTasks")).unwrap();
            machine
                .create_subkey(r"SYSTEM\CurrentControlSet\Services")
                .unwrap();
            user.create_subkey(CATALOG).unwrap();
            let dir = root.join("Apps64").join(VENDOR).join(PRODUCT);
            fs::create_dir_all(&dir).unwrap();
            let stub = dir.join("unins000.exe");
            let reader = dir.join("reader.exe");
            fs::write(&stub, b"fixture only").unwrap();
            fs::write(&reader, b"inert reader").unwrap();
            let register = machine
                .create_subkey(format!(r"{CATALOG}\{ENTRY}"))
                .unwrap()
                .0;
            let identify = |key: &RegKey| {
                key.set_value("Publisher", &VENDOR).unwrap();
                key.set_value("DisplayVersion", &VERSION).unwrap();
                key.set_value("InstallLocation", &dir.display().to_string())
                    .unwrap();
            };
            identify(&register);
            register.set_value("DisplayName", &PRODUCT).unwrap();
            register
                .set_value("DisplayIcon", &format!(r#""{}",0"#, reader.display()))
                .unwrap();
            register
                .set_value("UninstallString", &format!(r#""{}""#, stub.display()))
                .unwrap();
            drop(register);

            let vendor = machine.create_subkey(PARENT).unwrap().0;
            vendor.set_value("Keep", &7u32).unwrap();
            let seed = || {
                let key = vendor.create_subkey(PRODUCT).unwrap().0;
                identify(&key);
                key.set_value("ProductName", &PRODUCT).unwrap();
                key.set_value("", &"Réglages privés").unwrap();
                key.set_value("Choice", &17u32).unwrap();
                binary(&key, 42);
            };
            if existed {
                seed();
            }
            let app = block_on(inventory_list(false))
                .unwrap()
                .into_iter()
                .find(|a| a.id == ID)
                .unwrap();
            assert_eq!(app.kind, "EXE");
            assert!(!app.protected && !app.missing && app.shared.is_empty());
            let mut snapshot = trace::Snapshot::capture(&stub).unwrap();
            snapshot.capture_machine(&app);
            assert_eq!(snapshot.machine.is_some(), existed, "pre-removal proof");
            let token = pending::remember(&app, Some(snapshot)).unwrap();

            // Preserve the registration in the private hive without presenting
            // the archive as a second, hidden installation of the same product.
            park_registration(machine, ENTRY);
            let archived = machine
                .open_subkey_with_flags(format!(r"{CATALOG}\Archived-{ENTRY}"), KEY_WRITE)
                .unwrap();
            for field in [
                "DisplayName",
                "Publisher",
                "InstallLocation",
                "DisplayIcon",
                "UninstallString",
                "DisplayVersion",
            ] {
                archived.set_value(field, &"").unwrap();
            }
            fs::rename(&dir, root.join("inactive")).unwrap();
            let result = block_on(recheck_uninstall(app.id, token)).unwrap();
            assert_eq!(result["gone"], true);
            if !existed {
                seed();
                machine
                    .create_subkey(r"Software\Aster Reader")
                    .unwrap()
                    .0
                    .set_value("Keep", &91u32)
                    .unwrap();
            }
            exercise(root, user, &vendor, result["receipt"].as_str().unwrap());
            if !existed {
                assert_eq!(
                    machine
                        .open_subkey(r"Software\Aster Reader")
                        .unwrap()
                        .get_value::<u32, _>("Keep")
                        .unwrap(),
                    91
                );
            }
            assert_eq!(
                machine
                    .open_subkey(PARENT)
                    .unwrap()
                    .get_value::<u32, _>("Keep")
                    .unwrap(),
                7
            );
            assert_eq!(
                fs::read(root.join(r"inactive\reader.exe")).unwrap(),
                b"inert reader"
            );
        },
    );
}

fn scanned(receipt: &str, mode: &str) -> Item {
    let report = block_on(scan(
        Some(ID.into()),
        None,
        Some(mode.into()),
        None,
        None,
        None,
        None,
        Some(receipt.into()),
        None,
    ))
    .unwrap();
    let mut matches = report.hits.into_iter().filter(|row| row.path == PATH);
    let row = matches.next().expect(PATH);
    assert!(matches.next().is_none());
    assert_eq!(row.category, "Registre");
    row
}

fn verified(receipt: &str, mode: &str) -> Item {
    let row = scanned(receipt, mode);
    assert_eq!(row.note, "Clé de l’application vérifiée");
    assert!(row.movable && !row.partial && !row.reviewed && !row.system_bin);
    assert_eq!(row.digest.len(), 64);
    assert!(row.digest.bytes().all(|c| c.is_ascii_hexdigit()));
    row
}

fn saved() -> Item {
    let rows = block_on(vault()).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].restore_only);
    let item = rows.into_iter().next().unwrap().item;
    assert_eq!(item.path, PATH);
    item
}

fn apply(item: &Item, restore: bool) {
    let ids = std::slice::from_ref(&item.id);
    let report = change(ids, restore, Some(true)).unwrap();
    assert!(!report.interrupted(), "{:?}", report.errors);
    assert_eq!(report.done, ids);
}

fn refused(item: &Item, restore: bool) {
    // Preflight may reject the selection, or the final handle check may
    // reject a single key. Neither may report a completed move.
    match change(std::slice::from_ref(&item.id), restore, Some(true)) {
        Err(reason) => assert_ne!(reason, "Opération annulée."),
        Ok(report) => {
            assert!(report.done.is_empty() && report.denied.is_empty());
            assert_eq!(report.errors.len(), 1);
        }
    }
}

fn locked(row: &Item) {
    assert!(!row.movable && !row.system_bin && !row.reviewed);
    assert!(change(std::slice::from_ref(&row.id), false, None)
        .err()
        .unwrap()
        .starts_with("Sélection périmée"));
}

#[test]
fn round_trip() {
    fixture("round_trip", true, |_, _, vendor, receipt| {
        let before = values(vendor, PRODUCT);
        let standard = verified(receipt, "standard");
        silent_cancel(&change(std::slice::from_ref(&standard.id), false, Some(false)).unwrap());
        assert_eq!(values(vendor, PRODUCT), before);
        assert!(block_on(vault()).unwrap().is_empty());

        let deep = verified(receipt, "deep");
        assert_eq!(deep.digest, standard.digest);
        apply(&deep, false);
        absent(vendor, PRODUCT);
        let held = saved();
        // Recovery must work with only the synced receipt and the saved key.
        SCAN.lock().unwrap().clear();
        *SCAN_APP.lock().unwrap() = None;
        REMOVED.lock().unwrap().clear();
        let mut wrong = held.clone();
        wrong.path = r"HKLM\Software\Microsoft\Aster Reader".into();
        assert!(registry::exchange(&wrong, true).is_err());
        assert_eq!(saved(), held);
        let marker = format!("Plume-Saved-{}-Machine64", held.id);
        assert_eq!(values(vendor, &marker), before);
        assert_eq!(saved(), held);

        let occupant = vendor.create_subkey(PRODUCT).unwrap().0;
        occupant.set_value("Keep", &99u32).unwrap();
        drop(occupant);
        let occupied = values(vendor, PRODUCT);
        refused(&held, true);
        assert_eq!(values(vendor, PRODUCT), occupied);
        assert_eq!(values(vendor, &marker), before);
        assert_eq!(saved(), held);

        vendor.rename_subkey(PRODUCT, "OccupiedFixture").unwrap();
        apply(&saved(), true);
        assert_eq!(values(vendor, PRODUCT), before);
        assert_eq!(values(vendor, "OccupiedFixture"), occupied);
        absent(vendor, &marker);
        assert!(block_on(vault()).unwrap().is_empty());
    });
}

#[test]
fn altered_backup() {
    fixture("altered_backup", true, |_, _, vendor, receipt| {
        let before = values(vendor, PRODUCT);
        apply(&verified(receipt, "standard"), false);
        let held = saved();
        let marker = format!("Plume-Saved-{}-Machine64", held.id);
        assert_eq!(values(vendor, &marker), before);
        binary(
            &vendor.open_subkey_with_flags(&marker, KEY_WRITE).unwrap(),
            43,
        );
        let changed = values(vendor, &marker);
        assert_ne!(before, changed);
        assert_eq!(saved(), held);
        refused(&held, true);
        absent(vendor, PRODUCT);
        assert_eq!(values(vendor, &marker), changed);
        assert_eq!(saved(), held);
    });
}

#[test]
fn late_sister() {
    fixture("late_sister", true, |root, user, vendor, receipt| {
        let before = values(vendor, PRODUCT);
        let row = verified(receipt, "standard");
        let dir = root.join("Apps64").join(VENDOR).join(SISTER);
        fs::create_dir_all(&dir).unwrap();
        register(root, user, SISTER);
        refused(&row, false);
        locked(&scanned(receipt, "deep"));
        assert_eq!(values(vendor, PRODUCT), before);
        assert!(inventory::desktop()
            .iter()
            .any(|a| a.name == SISTER && a.publisher == VENDOR));
        assert_eq!(
            fs::read_to_string(dir.join("unins000.exe")).unwrap(),
            format!("{SISTER} temp copy")
        );
        assert!(block_on(vault()).unwrap().is_empty());
    });
}

fn modified_after_scan(case: &str, child: bool) {
    fixture(case, true, |_, _, vendor, receipt| {
        let row = verified(receipt, "deep");
        let path = if child { r"Aster Reader\Beta" } else { PRODUCT };
        let target = vendor.create_subkey(path).unwrap().0;
        target.set_value("Added", &42u32).unwrap();
        drop(target);
        let changed = values(vendor, PRODUCT);
        refused(&row, false);
        assert_eq!(values(vendor, PRODUCT), changed);
        assert_eq!(
            vendor
                .open_subkey(path)
                .unwrap()
                .get_value::<u32, _>("Added")
                .unwrap(),
            42
        );
        locked(&scanned(receipt, "standard"));
        assert!(block_on(vault()).unwrap().is_empty());
    });
}

#[test]
fn late_child() {
    modified_after_scan("late_child", true);
}

#[test]
fn late_value() {
    modified_after_scan("late_value", false);
}

#[test]
fn no_prior_proof() {
    fixture("no_prior_proof", false, |_, _, vendor, receipt| {
        let before = values(vendor, PRODUCT);
        locked(&scanned(receipt, "standard"));
        locked(&scanned(receipt, "deep"));
        // A manual name search must not reuse the previous receipt.
        let result = block_on(scan(
            None,
            Some(PRODUCT.into()),
            Some("force".into()),
            None,
            None,
            None,
            None,
            None,
            None,
        ))
        .unwrap();
        locked(
            result
                .hits
                .iter()
                .find(|r| r.path == r"HKLM\Software\Aster Reader")
                .unwrap(),
        );
        assert!(result
            .hits
            .iter()
            .all(|r| !r.movable && !r.reviewed && !r.system_bin));
        assert_eq!(values(vendor, PRODUCT), before);
        assert!(block_on(vault()).unwrap().is_empty());
    });
}

#[test]
fn permission_cancel_and_retry() {
    fixture(
        "permission_cancel_and_retry",
        true,
        |_, _, vendor, receipt| {
            let before = values(vendor, PRODUCT);
            machine_key::TEST_PERMISSION.set(Some(false));
            let item = scanned(receipt, "standard");
            assert!(item.movable);
            assert!(item.note.contains("autorisation Windows"));
            silent_cancel(&change(std::slice::from_ref(&item.id), false, Some(true)).unwrap());
            assert!(SCAN.lock().unwrap().iter().any(|row| row.id == item.id));
            assert!(block_on(vault()).unwrap().is_empty());
            assert_eq!(values(vendor, PRODUCT), before);
            assert_eq!(fs::read_dir(cleanup::vault().unwrap()).unwrap().count(), 0);
            machine_key::TEST_PERMISSION.set(Some(true));
            apply(&item, false);
            absent(vendor, PRODUCT);
            let held = saved();
            machine_key::TEST_PERMISSION.set(Some(false));
            silent_cancel(&change(std::slice::from_ref(&held.id), true, Some(false)).unwrap());
            silent_cancel(&change(std::slice::from_ref(&held.id), true, Some(true)).unwrap());
            absent(vendor, PRODUCT);
            assert_eq!(saved(), held);
            machine_key::TEST_PERMISSION.set(Some(true));
            apply(&held, true);
            assert_eq!(values(vendor, PRODUCT), before);
            assert!(block_on(vault()).unwrap().is_empty());
            machine_key::TEST_PERMISSION.set(None);
        },
    );
}

#[test]
fn mirrored_product() {
    fixture("mirrored_product", true, |_, _, vendor, receipt| {
        let before = values(vendor, PRODUCT);
        let item = verified(receipt, "standard");
        let mirror = RegKey::predef(HKEY_LOCAL_MACHINE)
            .create_subkey(r"Fixture32\Pollen Labs\Aster Reader")
            .unwrap()
            .0;
        mirror.set_value("Keep", &22u32).unwrap();
        refused(&item, false);
        locked(&scanned(receipt, "deep"));
        assert_eq!(values(vendor, PRODUCT), before);
        assert_eq!(mirror.get_value::<u32, _>("Keep").unwrap(), 22);
        assert!(block_on(vault()).unwrap().is_empty());
    });
}

#[test]
fn late_registration_before_restore() {
    fixture(
        "late_registration_before_restore",
        true,
        |root, user, vendor, receipt| {
            let before = values(vendor, PRODUCT);
            apply(&verified(receipt, "standard"), false);
            let held = saved();
            let marker = format!("Plume-Saved-{}-Machine64", held.id);
            let dir = root.join("Apps64").join(VENDOR).join(SISTER);
            fs::create_dir_all(&dir).unwrap();
            register(root, user, SISTER);
            refused(&held, true);
            absent(vendor, PRODUCT);
            assert_eq!(saved(), held);
            assert_eq!(values(vendor, &marker), before);
        },
    );
}
