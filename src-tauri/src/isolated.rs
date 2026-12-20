//! Windows integration tests. Each runs in a separate process with its own
//! application hives and profile directories. No installed product is launched.
use super::*;
use std::process::Command;
use windows_sys::Win32::System::Registry::RegOverridePredefKey;
use winreg::{enums::*, RegKey, HKEY};

#[path = "coverage.rs"]
mod coverage;

const CATALOG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const NAME: &str = "Plume Fixture Suite";
const ID: &str = "HKCU:PlumeFixture";

// A test executable copied to a disposable Windows guest runs next to
// its Cargo.toml fixture. Never create the build machine's path there.
pub(crate) fn fixture_dir() -> std::path::PathBuf {
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    if let Some(base) = dir
        .ancestors()
        .take(4)
        .find(|d| d.join("Cargo.toml").is_file())
    {
        return base.to_path_buf();
    }
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn test_process(case: &str, run: fn(&Path, &RegKey)) {
    with_hives(case, |root, user, _| run(root, user))
}

fn with_hives(case: &str, run: impl FnOnce(&Path, &RegKey, &RegKey)) {
    let parent = crate::isolated::fixture_dir().join("target").join("qa");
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
    // Windows can repopulate these two variables at process creation. Pin
    // both inside the isolated test child before any inventory or scan runs.
    for (name, dir) in [("ProgramFiles", "Apps64"), ("ProgramFiles(x86)", "Apps32")] {
        std::env::set_var(name, root.join(dir));
        assert_eq!(cleanup::envpath(name), root.join(dir));
    }
    let hive = if case.contains("transaction_history")
        && std::env::var("PLUME_LAB_TX").as_deref() == Ok("1")
    {
        // Application hives do not have a transaction resource manager on
        // Server. Opt in only in the disposable offline test guest. Redirect
        // all three roots below one unique new guest-only test key.
        assert_eq!(std::env::var("COMPUTERNAME").unwrap(), "PLUMELAB");
        assert_eq!(std::env::var("USERNAME").unwrap(), "LabUser");
        assert!(root.to_str().unwrap().starts_with(r"C:\a140-"));
        assert_eq!(
            fs::read_to_string(r"F:\tx.id").unwrap().trim(),
            "PLUME-0.14-TRANSACTION"
        );
        let (key, status) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(format!(
                r"Software\PlumeVmTests\{}",
                root.file_name().unwrap().to_str().unwrap()
            ))
            .unwrap();
        assert_eq!(status, REG_CREATED_NEW_KEY);
        key
    } else {
        RegKey::load_app_key(root.join("private.dat"), true).unwrap()
    };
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
    run(&root, &user, &machine);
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
        None,
    ))
    .map(|response| response.hits)
}

#[test]
fn private_external_vendor_check() {
    test_process("private_external_vendor_check", |root, user| {
        let target = fixture(root, user, false);
        let probe = |id: &str| tauri::async_runtime::block_on(check_external_removal(id.into()));
        assert!(probe("HKCU:Unknown").is_err());
        assert!(!probe(&target.id).unwrap());
        let leaf = format!(r"{CATALOG}\PlumeFixture");
        user.delete_subkey(&leaf).unwrap();
        assert!(probe(&target.id).unwrap());
        assert!(REMOVED.lock().unwrap().is_empty());
        user.create_subkey(&leaf).unwrap();
        assert!(!probe(&target.id).unwrap());
        assert!(REMOVED.lock().unwrap().is_empty());
    });
}

#[test]
fn private_name_only_scan() {
    with_hives("private_name_only_scan", |root, user, _| {
        let folders = ["Local", "Roaming", r"Local\Programs", "Common"];
        for dir in folders {
            fs::create_dir_all(root.join(dir).join(NAME)).unwrap();
        }
        let key = user.create_subkey(format!(r"Software\{NAME}")).unwrap().0;
        key.set_value("Example", &"fixture").unwrap();

        let run = |mode: &str, target: Option<String>| {
            tauri::async_runtime::block_on(scan(
                None,
                Some(NAME.into()),
                Some(mode.into()),
                None,
                None,
                None,
                target,
                None,
                None,
            ))
            .unwrap()
        };
        // Even while a valid token exists, a journal suggestion or typed text
        // sent without that token can never authorize a move.
        let program = root.join(r"Local\Programs").join(NAME);
        let token = manual::fixture_token(program.clone());
        for mode in ["standard", "deep", "force"] {
            let report = run(mode, None);
            let rows = &report.hits;
            assert!(report.local_folders.is_empty());
            assert_eq!(SCAN.lock().unwrap().as_slice(), rows.as_slice());
            for row in rows {
                assert!(
                    !row.movable && !row.reviewed && !row.system_bin,
                    "{mode}: {row:?}"
                );
            }
            for dir in folders {
                let path = root.join(dir).join(NAME);
                let row = rows.iter().find(|r| Path::new(&r.path) == path).unwrap();
                let expected = match dir {
                    "Common" => "Nom dérivé ou données partagées · lecture seule",
                    r"Local\Programs" if mode != "force" => "Programme local · lecture seule",
                    _ => "Nom seul · lecture seule",
                };
                assert_eq!(row.note, expected);
            }
            let path = format!(r"HKCU\Software\{NAME}");
            let row = rows.iter().find(|r| r.path == path).unwrap();
            assert_eq!(row.note, "1 valeur · lecture seule");

            let report = run(mode, Some(token.clone()));
            let rows = &report.hits;
            assert!(report.local_folders.is_empty());
            assert_eq!(SCAN.lock().unwrap().as_slice(), rows.as_slice());
            for dir in ["Local", "Roaming"] {
                let path = root.join(dir).join(NAME);
                let row = rows.iter().find(|r| Path::new(&r.path) == path).unwrap();
                assert!(!row.movable, "{mode}: {row:?}");
                assert_eq!(row.note, "Emplacement distinct · lecture seule");
            }
            let selected = rows.iter().find(|r| Path::new(&r.path) == program).unwrap();
            assert_eq!(selected.movable, mode == "force");
            assert_eq!(
                rows.iter().filter(|r| r.movable).count(),
                usize::from(mode == "force")
            );
        }
    });
}

#[test]
fn private_blizzard_preview() {
    with_hives("private_blizzard_preview", |root, user, machine| {
        let common = root.join("Common");
        assert_eq!(cleanup::envpath("PROGRAMDATA"), common);
        let agent = common.join(r"Battle.net\Agent\Blizzard Uninstaller.exe");
        let helper = common.join(r"Battle.net_components\battlenet_helpersvc");
        let cache = common.join(r"Blizzard Entertainment\Battle.net");
        for dir in [
            agent.parent().unwrap(),
            &helper,
            &cache,
            &common.join("Battle.net_components Backup"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(&agent, b"inert").unwrap();
        fs::write(helper.join("Other.exe"), b"unrelated").unwrap();
        let register = |name: &str, uid: &str, folder: &str| {
            let key = machine
                .create_subkey(format!(r"{CATALOG}\{name}"))
                .unwrap()
                .0;
            key.set_value("DisplayName", &name).unwrap();
            key.set_value("Publisher", &"Blizzard Entertainment")
                .unwrap();
            key.set_value(
                "InstallLocation",
                &root.join("Apps32").join(folder).display().to_string(),
            )
            .unwrap();
            key.set_value(
                "UninstallString",
                &format!(
                    r#""{}" --lang=frFR --uid={uid} --displayname="{name}""#,
                    agent.display()
                ),
            )
            .unwrap();
        };
        // The launcher folder is gone but its Windows registration survives.
        register("Battle.net", "battle.net", "Battle.net");
        for reg in [user, machine] {
            reg.create_subkey(r"Software\Blizzard Entertainment\Battle.net")
                .unwrap();
        }
        let apps = tauri::async_runtime::block_on(inventory_list(false)).unwrap();
        let source = battlenet::lookup("Battle.net", &apps).unwrap();
        use battlenet::Product;
        assert_eq!(source.blizzard, Some(Product::Launcher));
        for alias in ["battle net", "BATTLENET"] {
            assert_eq!(battlenet::lookup(alias, &apps).unwrap().id, source.id);
        }
        let collision = App {
            name: "Battle net".into(),
            ..source.clone()
        };
        assert!(battlenet::lookup("battle net", &[source.clone(), collision]).is_none());
        assert!(!battlenet::shared_agent(source, &apps));
        assert!(battlenet::lookup("Battle.net Beta", &apps).is_none());
        assert!(battlenet::lookup("Battle.net", &[source.clone(), source.clone()]).is_none());
        for cmd in [
            source.uninstall.replace("--uid=battle.net", "--uid=wow"),
            format!("{} --uid=wow", source.uninstall),
            format!(r#"{} "--uid=wow""#, source.uninstall),
            source.uninstall.replace("Agent\\", "Another\\"),
        ] {
            let other = App {
                uninstall: cmd,
                ..source.clone()
            };
            assert_eq!(battlenet::product(&other), None);
            assert!(battlenet::lookup("Battle.net", &[other]).is_none());
        }
        let other = App {
            publisher: "Someone Else".into(),
            ..source.clone()
        };
        assert!(battlenet::lookup("Battle.net", &[other]).is_none());
        let run = |by_name: bool, mode: &str| {
            tauri::async_runtime::block_on(scan(
                (!by_name).then(|| source.id.clone()),
                by_name.then(|| "battle net".into()),
                Some(mode.into()),
                None,
                None,
                None,
                None,
                None,
                Some(!by_name),
            ))
            .unwrap()
        };
        let before = run(false, "deep");
        assert!(before.hits.iter().all(|i| !i.path.contains("_components")));
        register("World of Warcraft", "wow", "World of Warcraft");
        register(
            "World of Warcraft Classic Era",
            "wow_classic_era",
            "World of Warcraft",
        );
        let games = tauri::async_runtime::block_on(inventory_list(false)).unwrap();
        assert!(battlenet::shared_agent(source, &games));
        let registered = |product| games.iter().find(|a| a.blizzard == Some(product)).unwrap();
        let retail = registered(Product::Wow);
        let classic = registered(Product::ClassicEra);
        assert_ne!(retail.id, classic.id);
        for different in [
            App {
                id: "HKCU:World of Warcraft".into(),
                ..retail.clone()
            },
            App {
                publisher: "Someone Else".into(),
                ..retail.clone()
            },
            App {
                name: "World of Warcraft Beta".into(),
                ..retail.clone()
            },
            App {
                uninstall: retail
                    .uninstall
                    .replace("--uid=wow", "--uid=wow_classic_era"),
                ..retail.clone()
            },
            App {
                uninstall: format!("{} --uid=wow", retail.uninstall),
                ..retail.clone()
            },
            App {
                uninstall: classic.uninstall.clone(),
                ..retail.clone()
            },
        ] {
            assert_eq!(battlenet::product(&different), None);
        }
        let check = |app: &App| {
            tauri::async_runtime::block_on(battlenet::check_battle_net_game(app.id.clone()))
        };
        assert!(check(source).is_err());
        assert!(!check(retail).unwrap());
        assert!(!check(classic).unwrap());
        // The private hive points at a test directory, never a trusted launcher.
        assert!(
            tauri::async_runtime::block_on(battlenet::open_battle_net(retail.id.clone())).is_err()
        );
        let locked = before
            .hits
            .iter()
            .find(|r| r.path.starts_with("HKCU"))
            .unwrap();
        // Another product can appear between a scan and confirmation.
        assert_eq!(
            validate_selection(&[locked]).unwrap_err(),
            "Désinstalleur Blizzard partagé. Relancez l’analyse."
        );
        fs::write(helper.join("AgentHelper.exe"), b"inert").unwrap();
        for (by_name, mode) in [
            (true, "standard"),
            (true, "deep"),
            (false, "deep"),
            (true, "force"),
        ] {
            let report = run(by_name, mode);
            assert!(report.local_folders.is_empty());
            assert!(report.hits.iter().all(|i| !i.movable
                && !i.reviewed
                && !i.system_bin
                && !i.path.contains("Backup")
                && !i.path.contains("World of Warcraft")));
            let helper_row = report
                .hits
                .iter()
                .find(|i| Path::new(&i.path) == helper)
                .unwrap();
            assert!(helper_row.note.contains("mise à jour"));
            assert!(report
                .hits
                .iter()
                .any(|i| i.note.contains("Désinstalleur partagé")));
            assert!(report
                .hits
                .iter()
                .any(|i| i.path == r"HKCU\Software\Blizzard Entertainment\Battle.net"));
            assert!(report
                .hits
                .iter()
                .any(|i| i.path == r"HKLM\Software\Blizzard Entertainment\Battle.net"));
            if mode != "standard" {
                assert!(report.hits.iter().any(|i| Path::new(&i.path) == cache));
            }
            assert!(tauri::async_runtime::block_on(change_files(
                vec![helper_row.id.clone()],
                false,
                None,
                None
            ))
            .is_err());
        }
        assert_eq!(fs::read(helper.join("AgentHelper.exe")).unwrap(), b"inert");
        assert_eq!(fs::read(agent).unwrap(), b"inert");
        machine
            .delete_subkey(format!(r"{CATALOG}\{}", classic.name))
            .unwrap();
        assert!(check(classic).unwrap());
        assert!(!check(retail).unwrap());
        assert!(REMOVED.lock().unwrap().is_empty());
        assert!(machine
            .open_subkey(format!(r"{CATALOG}\Battle.net"))
            .is_ok());
    });
}

#[test]
fn private_system_references() {
    with_hives("private_system_references", |root, user, machine| {
        let app = fixture(root, user, false);
        let dir = app.location.trim_end_matches('\\');
        let tasks = root.join(r"Local\FixtureTasks\Example");
        fs::create_dir_all(&tasks).unwrap();
        // Only inert metadata under the private hive and a temporary directory.
        // No service registration, scheduled task or executable is created.
        for (prefix, folder) in [
            ("match", dir.to_owned()),
            ("neighbor", format!("{dir} Beta")),
        ] {
            for (name, kind, image) in [
                (
                    "agent",
                    16u32,
                    format!(r#""{folder}\example.exe" --private"#),
                ),
                ("driver", 1u32, format!(r"{folder}\example.sys")),
            ] {
                let key = machine
                    .create_subkey(format!(
                        r"SYSTEM\CurrentControlSet\Services\{prefix}-{name}"
                    ))
                    .unwrap()
                    .0;
                key.set_value("Type", &kind).unwrap();
                key.set_value("ImagePath", &image).unwrap();
            }
            let folder = folder.replace('&', "&amp;");
            let xml = format!(
                r#"<Task xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><Actions><Exec><Command>{folder}\example.exe</Command><Arguments>--private</Arguments></Exec></Actions></Task>"#
            );
            fs::write(tasks.join(prefix), xml).unwrap();
        }
        let category = |item: &Item| item.category == "Référence système";
        assert!(!search("standard", None).unwrap().iter().any(category));
        for level in ["deep", "force"] {
            let refs = search(level, None)
                .unwrap()
                .into_iter()
                .filter(category)
                .collect::<Vec<_>>();
            assert_eq!(refs.len(), 3);
            for row in &refs {
                assert!(!row.movable && !row.partial);
                assert_eq!(row.note, "1 référence · lecture seule");
            }
            let json = serde_json::to_string(&refs).unwrap();
            assert!(
                !json.contains("--private")
                    && !json.contains("example.exe")
                    && !json.contains(NAME)
            );
        }
    });
}

#[test]
fn private_tracked_reinstall() {
    test_process("private_tracked_reinstall", |root, user| {
        let data = root.join("Local").join(NAME);
        fs::create_dir(&data).unwrap();
        fs::write(data.join("settings.ini"), b"keep").unwrap();
        let key = user.create_subkey(format!(r"Software\{NAME}")).unwrap().0;
        key.set_value("Preference", &"keep").unwrap();
        tauri::async_runtime::block_on(tracking::watch_start()).unwrap();

        let app = fixture(root, user, false);
        let new_folder = root.join("Roaming").join(NAME);
        fs::create_dir(&new_folder).unwrap();
        fs::write(new_folder.join("cache.dat"), b"new").unwrap();
        let install = tauri::async_runtime::block_on(tracking::watch_finish()).unwrap();
        let current = search("deep", None).unwrap();
        assert!(current
            .iter()
            .any(|it| it.path == data.to_string_lossy() && !it.movable));
        assert!(current
            .iter()
            .any(|it| it.path == new_folder.to_string_lossy() && it.movable));

        // Simulate the publisher's unregistration in this private hive.
        let catalog = user
            .open_subkey_with_flags(CATALOG, KEY_ALL_ACCESS)
            .unwrap();
        catalog
            .rename_subkey("PlumeFixture", "NotInstalled")
            .unwrap();
        catalog
            .open_subkey_with_flags("NotInstalled", KEY_ALL_ACCESS)
            .unwrap()
            .set_value("SystemComponent", &1u32)
            .unwrap();
        assert!(!inventory::registered(&app).unwrap());
        let receipt = stamp();
        REMOVED.lock().unwrap().insert(
            ID.into(),
            Removal {
                app: app.clone(),
                receipt: receipt.clone(),
                snapshot: None,
            },
        );
        let result = tauri::async_runtime::block_on(tracking::watch_verify(install.id)).unwrap();
        let check = result.verification.unwrap();
        let state = |p: &str| {
            let i = result
                .report
                .items
                .iter()
                .position(|row| row.path.eq_ignore_ascii_case(p))
                .unwrap();
            check.states[i]
        };
        assert_eq!(state(&app.key), Some("absent"));
        assert_eq!(state(new_folder.to_str().unwrap()), Some("present"));
        for mode in ["standard", "deep", "force"] {
            let rows = search(mode, Some(&receipt)).unwrap();
            let prior: Vec<_> = rows
                .iter()
                .filter(|row| row.note.starts_with("Présent avant"))
                .collect();
            assert_eq!(prior.len(), 2);
            assert!(prior.iter().all(|row| !row.movable));
            assert!(prior::recheck(&prior, &app).is_err());
            assert!(rows
                .iter()
                .any(|row| row.path == new_folder.to_string_lossy() && row.movable));
        }
        assert_eq!(fs::read(data.join("settings.ini")).unwrap(), b"keep");
        assert_eq!(inventory::value(&key, "Preference"), "keep");
    });
}

#[test]
fn private_compatibility_store() {
    test_process("private_compatibility_store", |root, user| {
        let app = fixture(root, user, false);
        let key = user.create_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store").unwrap().0;
        for n in 0..600 {
            key.set_value(format!(r"C:\Programs\Neighbor\mock{n}.exe"), &0u32)
                .unwrap();
        }
        let file = Path::new(&app.location)
            .join("unins000.exe")
            .display()
            .to_string();
        key.set_value(&file, &"private-sentinel").unwrap();
        let store = |row: &Item| row.path.ends_with(r"\Compatibility Assistant\Store");
        assert!(!search("standard", None).unwrap().iter().any(store));
        let results = search("deep", None).unwrap();
        let row = results.iter().find(|row| store(row)).unwrap();
        assert_eq!(row.category, "Valeur de registre");
        assert_eq!(
            row.note,
            "Compatibilité Windows · 1 référence · lecture seule"
        );
        assert!(!row.movable && !row.partial);
        let json = serde_json::to_string(row).unwrap();
        assert!(!json.contains("unins000") && !json.contains("private-sentinel"));
        assert_eq!(
            key.get_value::<String, _>(&file).unwrap(),
            "private-sentinel"
        );
    });
}

#[test]
fn private_program_requires_location() {
    test_process("private_program_requires_location", |root, user| {
        let folder = root.join(r"Local\Programs").join(NAME);
        fs::create_dir_all(&folder).unwrap();
        // A separate maintenance tool does not identify an installation folder.
        let exe = root.join(r"Temp\maintenance.exe");
        fs::write(&exe, b"fixture only, never executed").unwrap();
        let key = user
            .create_subkey(format!(r"{CATALOG}\PlumeFixture"))
            .unwrap()
            .0;
        key.set_value("DisplayName", &NAME).unwrap();
        key.set_value("UninstallString", &format!("\"{}\"", exe.display()))
            .unwrap();
        let check = |located: bool| {
            let apps = tauri::async_runtime::block_on(inventory_list(false)).unwrap();
            assert_eq!(apps.len(), 1);
            assert!(!apps[0].protected);
            assert_eq!(!apps[0].location.is_empty(), located);
            let rows = search("force", None).unwrap();
            let row = rows.iter().find(|r| Path::new(&r.path) == folder).unwrap();
            assert_eq!(row.category, "Programme local");
            assert_eq!(row.movable, located, "{row:?}");
            if !located {
                assert_eq!(row.note, "Nom seul · lecture seule");
            }
        };
        check(false);
        key.set_value("InstallLocation", &folder.display().to_string())
            .unwrap();
        check(true);
    });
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
        scope::extend(&mut stale, &source, "force", &[]);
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
fn private_recheck_completed_later() {
    test_process("private_recheck_completed_later", |root, user| {
        let app = fixture(root, user, false);
        let token = pending::remember(&app, None).unwrap();
        let check = || tauri::async_runtime::block_on(recheck_uninstall(ID.into(), token.clone()));
        let waiting = check().unwrap();
        assert_eq!(waiting["gone"], false);
        assert!(waiting["receipt"].is_null());
        assert!(REMOVED.lock().unwrap().is_empty());

        let preview = |mode: &str| {
            tauri::async_runtime::block_on(scan(
                Some(ID.into()),
                None,
                Some(mode.into()),
                None,
                None,
                None,
                None,
                None,
                Some(true),
            ))
        };
        let settings = root.join("Roaming").join(NAME);
        fs::create_dir_all(&settings).unwrap();
        assert!(search("standard", None).unwrap().iter().any(|i| i.movable));
        let report = preview("standard").unwrap();
        assert!(!report.hits.is_empty());
        assert!(report.hits.iter().all(|i| !i.movable));
        assert!(SCAN.lock().unwrap().iter().all(|i| !i.movable));
        assert!(preview("force").is_err());
        assert!(settings.is_dir());

        // Simulate the worker finishing only after the first verification.
        // Only this test process sees these two private registry keys.
        let catalog = user
            .open_subkey_with_flags(CATALOG, KEY_ALL_ACCESS)
            .unwrap();
        catalog
            .rename_subkey("PlumeFixture", "FinishedFixture")
            .unwrap();
        catalog
            .open_subkey_with_flags("FinishedFixture", KEY_ALL_ACCESS)
            .unwrap()
            .set_value("SystemComponent", &1u32)
            .unwrap();
        assert!(preview("standard").is_err());
        let done = check().unwrap();
        assert_eq!(done["gone"], true);
        let receipt = done["receipt"].as_str().unwrap();
        assert!(check().is_err());
        assert!(search("standard", Some(&token)).is_err());
        assert!(search("standard", Some(receipt)).is_ok());
        assert!(settings.is_dir());
    });
}

#[test]
fn private_shared_user_keys() {
    test_process("private_shared_user_keys", |root, user| {
        const PRODUCT: &str = "Aster Reader";
        const VENDOR: &str = "Éditeur";
        fixture(root, user, false);
        let catalog = user
            .open_subkey_with_flags(CATALOG, KEY_ALL_ACCESS)
            .unwrap();
        let entry = catalog
            .open_subkey_with_flags("PlumeFixture", KEY_WRITE)
            .unwrap();
        entry.set_value("DisplayName", &PRODUCT).unwrap();
        entry.set_value("Publisher", &VENDOR).unwrap();
        let app = inventory::desktop().pop().unwrap();
        catalog.rename_subkey("PlumeFixture", "Archived").unwrap();
        entry.set_value("SystemComponent", &1u32).unwrap();
        let token = stamp();
        REMOVED.lock().unwrap().insert(
            ID.into(),
            Removal {
                app,
                receipt: token.clone(),
                snapshot: None,
            },
        );
        let settings = format!(r"Software\{VENDOR}\{PRODUCT}");
        let path = format!(r"HKCU\{settings}");
        for sub in [&settings, &format!(r"Software\{PRODUCT}")] {
            let key = user.create_subkey(sub).unwrap().0;
            key.set_value("Option", &"Keep").unwrap();
        }
        let peer = catalog.create_subkey("OtherEdition").unwrap().0;
        peer.set_value("Publisher", &VENDOR).unwrap();
        peer.set_value(
            "InstallLocation",
            &root.join("Apps64").display().to_string(),
        )
        .unwrap();
        let scan_key = |path: &str| {
            search("standard", Some(&token))
                .unwrap()
                .into_iter()
                .find(|it| it.path == path)
                .unwrap()
        };
        // A separate product is not a match merely because it shares a prefix.
        peer.set_value("DisplayName", &"Aster Reader Beta").unwrap();
        let key = scan_key(&path);
        assert!(key.movable);
        validate_selection(&[&key]).unwrap();
        for display in [
            "Aster Reader (x64)",
            "Aster Reader version 3.2.1",
            "Aster Reader 3.2.1-417",
            "éditeur ASTER READER (x64)",
            "ÉDITEUR Aster Reader v3.2.1-417",
            "Éditeur Aster Reader v3.2.1-417 (x64)",
        ] {
            // A new edition can appear after the scan or after confirmation.
            peer.set_value("DisplayName", &display).unwrap();
            assert!(validate_selection(&[&key]).is_err(), "{display}");
            assert!(registry::exchange(&key, false).is_err(), "{display}");
            let row = scan_key(&path);
            assert!(!row.movable, "{display}");
            assert_eq!(row.note, "Autre application inscrite · lecture seule");
            assert_eq!(
                inventory::value(&user.open_subkey(&settings).unwrap(), "Option"),
                "Keep"
            );
        }
        peer.set_value("DisplayName", &"Editeur Aster Reader (x64)")
            .unwrap();
        assert!(scan_key(&path).movable); // Different accent, not just different case.
        peer.set_value("DisplayName", &"Aster Reader Beta").unwrap();
        peer.set_value("Publisher", &PRODUCT).unwrap();
        assert!(!scan_key(&format!(r"HKCU\Software\{PRODUCT}")).movable);
        assert!(scan_key(&path).movable);
        // Keep the backup isolated until the competing registration is gone.
        registry::exchange(&key, false).unwrap();
        peer.set_value("DisplayName", &"Aster Reader (x64)")
            .unwrap();
        assert!(registry::exchange(&key, true).is_err());
        assert!(user.open_subkey(&settings).is_err());
        peer.set_value("DisplayName", &"Aster Reader Beta").unwrap();
        registry::exchange(&key, true).unwrap();
        assert_eq!(
            inventory::value(&user.open_subkey(&settings).unwrap(), "Option"),
            "Keep"
        );
    });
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
        assert!(inventory::wait_removed(&app, None).unwrap());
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

#[test]
fn private_options_leftovers() {
    test_process("private_options_leftovers", |root, user| {
        let folders = [
            r"Common\Logi\LogiOptionsPlus",
            r"Common\Logishrd\LogiOptionsPlus",
            r"Temp\com.logi.optionsplus.agent.logs",
            r"Apps64\LogiOptionsPlus",
        ];
        for name in folders {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        let sibling = root.join(r"Common\Logi\LGHUB");
        fs::create_dir_all(&sibling).unwrap();
        user.create_subkey(r"Software\Logitech\LogiOptionsPlus\Data")
            .unwrap();
        user.create_subkey(r"Software\Logitech\LGHUB").unwrap();

        // Simulate reopening Plume after the vendor finished on its own.
        // No real process, installed application or vendor hive is involved.
        let run = |name: &str| {
            tauri::async_runtime::block_on(scan(
                None,
                Some(name.to_string()),
                Some("standard".into()),
                None,
                None,
                None,
                None,
                None,
                None,
            ))
            .unwrap()
            .hits
        };
        for name in ["Logi Options+", "LogiOptionsPlus"] {
            let hits = run(name);
            for folder in folders {
                let path = root.join(folder);
                let mut matches = hits.iter().filter(|row| Path::new(&row.path) == path);
                assert!(!matches.next().expect(folder).movable);
                assert!(matches.next().is_none());
            }
            assert!(hits
                .iter()
                .any(|row| row.path == r"HKCU\Software\Logitech\LogiOptionsPlus" && !row.movable));
            assert!(hits.iter().all(|row| !row.path.contains("LGHUB")));
        }
        assert!(run("Logi Options+ Beta")
            .iter()
            .all(|row| !row.path.contains("LogiOptionsPlus")));
        assert!(sibling.is_dir());
    });
}
