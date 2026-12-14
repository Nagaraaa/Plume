//! Windows integration tests. Each runs in a separate process with its own
//! application hives and profile directories. No installed product is launched.
use super::*;
use std::process::Command;
use windows_sys::Win32::System::Registry::RegOverridePredefKey;
use winreg::{enums::*, RegKey, HKEY};

const CATALOG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const NAME: &str = "Plume Fixture Suite";
const ID: &str = "HKCU:PlumeFixture";

fn test_process(case: &str, run: fn(&Path, &RegKey)) {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("qa");
    let Ok(tag) = std::env::var("PLUME_HIVE_CASE") else {
        let tag = stamp();
        let root = parent.join(&tag);
        fs::create_dir_all(&parent).unwrap();
        fs::create_dir(&root).unwrap();
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            &format!("isolated::{case}"),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("PLUME_HIVE_CASE", &tag);
        for (key, folder) in [
            ("LOCALAPPDATA", "Local"),
            ("APPDATA", "Roaming"),
            ("USERPROFILE", "User"),
            ("PUBLIC", "Public"),
            ("ProgramData", "Common"),
            ("ProgramFiles", "Apps64"),
            ("ProgramFiles(x86)", "Apps32"),
            ("TEMP", "Temp"),
            ("TMP", "Temp"),
        ] {
            fs::create_dir_all(root.join(folder)).unwrap();
            cmd.env(key, root.join(folder));
        }
        let output = cmd.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(root.join("complete").is_file(), "fixture did not run");
        return;
    };
    assert!(tag.len() >= 12 && tag.bytes().all(|c| c.is_ascii_digit() || c == b'-'));
    let root = parent.join(tag);
    assert!(cleanup::plain(&root));
    assert_eq!(cleanup::envpath("LOCALAPPDATA"), root.join("Local"));
    assert_eq!(std::env::temp_dir(), root.join("Temp"));
    let hive = RegKey::load_app_key(root.join("private.dat"), true).unwrap();
    let bind = |predefined: HKEY, label: &str| {
        let key = hive.create_subkey(label).unwrap().0;
        key.set_value("Lab", &label).unwrap();
        // Only this test process sees the replacement. Keep the handle alive
        // through all calls and verify the binding before invoking the engine.
        assert_eq!(
            unsafe { RegOverridePredefKey(predefined, key.raw_handle()) },
            0
        );
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let visible = RegKey::predef(predefined)
                .open_subkey_with_flags("", KEY_READ | view)
                .unwrap();
            assert_eq!(inventory::value(&visible, "Lab"), label);
        }
        key
    };
    let machine = bind(HKEY_LOCAL_MACHINE, "Machine");
    let user = bind(HKEY_CURRENT_USER, "User");
    let classes = bind(HKEY_CLASSES_ROOT, "Classes");
    assert!(inventory::desktop().is_empty());
    run(&root, &user);
    for predefined in [HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        assert_eq!(
            unsafe { RegOverridePredefKey(predefined, std::ptr::null_mut()) },
            0
        );
    }
    drop((user, machine, classes, hive));
    fs::write(root.join("complete"), case).unwrap();
}

fn fixture(root: &Path, user: &RegKey, orphan: bool) -> App {
    let dir = root.join("Local").join("Programs").join(NAME);
    fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("unins000.exe");
    if !orphan {
        fs::write(&exe, b"data, never executed").unwrap();
    }
    let key = user
        .create_subkey(format!(r"{CATALOG}\PlumeFixture"))
        .unwrap()
        .0;
    key.set_value("DisplayName", &NAME).unwrap();
    key.set_value("Publisher", &"Test Labs").unwrap();
    key.set_value("DisplayVersion", &"1.0").unwrap();
    key.set_value("InstallLocation", &dir.display().to_string())
        .unwrap();
    key.set_value("UninstallString", &format!("\"{}\"", exe.display()))
        .unwrap();
    let apps = tauri::async_runtime::block_on(inventory_list(false)).unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].id, ID);
    assert_eq!(apps[0].missing, orphan);
    apps[0].clone()
}

fn search(mode: &str, receipt: Option<&str>) -> Res<Vec<Item>> {
    tauri::async_runtime::block_on(scan(
        Some(ID.into()),
        None,
        Some(mode.into()),
        None,
        None,
        None,
        None,
        receipt.map(str::to_owned),
    ))
}

#[test]
fn private_versioned_program() {
    test_process("private_versioned_program", |root, user| {
        let programs = root.join(r"Local\Programs");
        let folder = programs.join(format!("{NAME} 6"));
        let location = format!("{}\\", folder.display());
        let exe = folder.join("unins000.exe");
        fs::create_dir_all(&folder).unwrap();
        fs::write(&exe, b"fixture only, never executed").unwrap();
        let key = user
            .create_subkey(format!(r"{CATALOG}\PlumeFixture"))
            .unwrap()
            .0;
        key.set_value("DisplayName", &format!("{NAME} version 6.7.3"))
            .unwrap();
        key.set_value("DisplayVersion", &"6.7.3").unwrap();
        key.set_value("InstallLocation", &location).unwrap();
        key.set_value("UninstallString", &format!("\"{}\"", exe.display()))
            .unwrap();

        let refresh = || {
            let apps = tauri::async_runtime::block_on(inventory_list(false)).unwrap();
            assert_eq!(apps.len(), 1);
            assert_eq!(apps[0].id, ID);
            assert!(!apps[0].protected && !apps[0].missing);
            apps.into_iter().next().unwrap()
        };
        let source = refresh();
        assert!(scope::local_uninstaller_present(&source));
        let check = |mode: &str| {
            let rows = search(mode, None).unwrap();
            assert_eq!(rows.len(), 1, "{mode}: {rows:?}");
            let row = rows.into_iter().next().unwrap();
            assert_eq!(Path::new(&row.path), folder.as_path());
            assert_eq!(row.movable, mode == "force");
            row
        };
        check("standard");
        check("deep");
        let selected = check("force");
        assert_eq!(selected.category, "Programme local");
        assert_eq!(selected.path, folder.display().to_string());

        let read_only = || {
            let rows = search("force", None).unwrap();
            // An orphaned registration may be hidden, never moved as a program.
            assert!(rows.iter().all(|r| !r.movable || r.category == "Registre"));
        };
        let parked = root.join("parked.bin");
        fs::rename(&exe, &parked).unwrap();
        assert!(!scope::local_uninstaller_present(&source));
        // Exercise the stale inventory directly, before the live orphan check.
        let mut stale = cleanup::leftovers(&source, false, true).unwrap();
        scope::extend(&mut stale, &source, "force");
        assert!(stale.iter().all(|r| !r.movable));
        read_only();
        assert!(scope::recheck(&[&selected], &source, &inventory::desktop()).is_err());
        fs::rename(&parked, &exe).unwrap();

        let other = programs.join(format!("{NAME} 7"));
        fs::create_dir(&other).unwrap();
        let other_exe = other.join("unins000.exe");
        fs::write(&other_exe, b"neighbor, never executed").unwrap();
        key.set_value("InstallLocation", &other.display().to_string())
            .unwrap();
        read_only();
        assert!(scope::recheck(&[&selected], &source, &inventory::desktop()).is_err());
        refresh();
        read_only();

        key.set_value("InstallLocation", &location).unwrap();
        key.set_value("UninstallString", &format!("\"{}\"", other_exe.display()))
            .unwrap();
        refresh();
        read_only();
        assert!(exe.is_file() && other_exe.is_file());
    });
}

#[test]
fn private_orphan() {
    test_process("private_orphan", |root, user| {
        let app = fixture(root, user, true);
        let items = search("force", None).unwrap();
        let selectable: Vec<_> = items.iter().filter(|i| i.movable).collect();
        assert_eq!(selectable.len(), 1);
        let orphan = selectable[0];
        assert_eq!(orphan.path, app.key);
        cleanup::hold(orphan).unwrap();
        assert!(inventory::desktop().is_empty());
        assert!(inventory::registered(&app).unwrap());
        let held = cleanup::saved().unwrap();
        assert_eq!(held.len(), 1);
        cleanup::restore(&held[0]).unwrap();
        assert_eq!(inventory::desktop()[0].id, ID);
        let key = user
            .open_subkey(format!(r"{CATALOG}\PlumeFixture"))
            .unwrap();
        assert_eq!(key.query_info().unwrap().values, 5);
        assert!(cleanup::saved().unwrap().is_empty());
        fs::write(Path::new(&app.location).join("unins000.exe"), b"returned").unwrap();
        assert!(cleanup::hold(orphan).is_err());
        assert_eq!(inventory::desktop().len(), 1);
    })
}

#[test]
fn private_reinstall() {
    test_process("private_reinstall", |root, user| {
        let app = fixture(root, user, false);
        let settings = user.create_subkey(format!(r"Software\{NAME}")).unwrap().0;
        settings.set_value("Option", &"Keep").unwrap();
        drop(settings);
        assert!(search("deep", None)
            .unwrap()
            .iter()
            .all(|it| !it.movable || it.category != "Registre"));
        let catalog = user
            .open_subkey_with_flags(CATALOG, KEY_ALL_ACCESS)
            .unwrap();
        catalog.rename_subkey("PlumeFixture", "Unrelated").unwrap();
        let previous = catalog
            .open_subkey_with_flags("Unrelated", KEY_ALL_ACCESS)
            .unwrap();
        previous.set_value("SystemComponent", &1u32).unwrap();
        assert!(inventory::wait_removed(&app).unwrap());
        let token = stamp();
        REMOVED.lock().unwrap().insert(
            ID.into(),
            Removal {
                app: app.clone(),
                receipt: token.clone(),
                snapshot: None,
            },
        );
        assert!(search("deep", None).is_err());
        assert!(search("deep", Some("expired")).is_err());
        let rows = search("deep", Some(&token)).unwrap();
        let forced = search("force", Some(&token)).unwrap();
        let program = forced.iter().find(|row| row.path == app.location).unwrap();
        assert!(!program.movable);
        let key = rows
            .iter()
            .find(|it| it.category == "Registre" && it.movable)
            .unwrap();
        cleanup::hold(key).unwrap();
        let data = format!(r"Software\{NAME}");
        assert!(user.open_subkey(&data).is_err());
        let held = cleanup::saved().unwrap();
        assert_eq!(held.len(), 1);
        cleanup::restore(&held[0]).unwrap();
        assert_eq!(
            inventory::value(&user.open_subkey(&data).unwrap(), "Option"),
            "Keep"
        );
        catalog.rename_subkey("Unrelated", "PlumeFixture").unwrap();
        // Filtered out of the catalogue, but present in the registry.
        assert!(inventory::desktop().is_empty());
        assert!(search("deep", Some(&token)).is_err());
        assert!(!REMOVED.lock().unwrap().contains_key(ID));
        previous.set_value("SystemComponent", &0u32).unwrap();
        assert!(search("force", Some(&token)).is_err());
        assert!(search("deep", None).is_ok());
    })
}
