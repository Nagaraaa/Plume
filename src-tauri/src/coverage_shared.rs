//! Negative command tests against private application hives. All executables
//! below are text markers. Only the test host itself runs in the child process.
use super::*;

const TARGET: &str = PRODUCTS[0];
const LOCAL: &str = r"Local\Aster Reader";
const INSTALL: &str = r"Apps64\Pollen Labs\Aster Reader";
const USER_KEY: &str = r"HKCU\Software\Pollen Labs\Aster Reader";
const PC_KEY: &str = r"HKLM\Software\Aster Reader";
const CHILD_KEY: &str = r"Software\Pollen Labs\Aster Reader\Beta";

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    SameInstall,
    InsideCache,
    Reinstall,
}

fn deny(rows: &[&Item], live_error: Option<&str>) {
    let ids = rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
    // Already locked rows must be rejected before the confirmation hook.
    // Previously selectable rows must fail even with a positive answer.
    let reason = match change(&ids, false, live_error.map(|_| true)) {
        Err(reason) => reason,
        Ok(report) => {
            // A key that gained a child is rechecked at the rename boundary.
            assert!(live_error.is_some() && report.done.is_empty() && report.denied.is_empty());
            assert_eq!(report.errors.len(), 1);
            report.errors.into_iter().next().unwrap()
        }
    };
    assert!(
        reason.contains(live_error.unwrap_or("Sélection périmée")),
        "{reason}"
    );
    assert!(block_on(vault()).unwrap().is_empty());
}

fn exercise(case: &str, layout: Layout, late: bool) {
    with_hives(
        &format!("coverage::shared_locations::{case}"),
        |root, user, machine| {
            for (var, folder) in [
                ("APPDATA", "Roaming"),
                ("USERPROFILE", "User"),
                ("PUBLIC", "Public"),
                ("ProgramData", "Common"),
            ] {
                assert_eq!(cleanup::envpath(var), root.join(folder));
            }
            fs::create_dir(root.join(r"Local\FixtureTasks")).unwrap();
            machine
                .create_subkey(r"SYSTEM\CurrentControlSet\Services")
                .unwrap();
            let probes: Vec<_> = catalog()
                .into_iter()
                .filter(|p| {
                    matches!(p.path.as_str(), LOCAL | INSTALL | USER_KEY | PC_KEY)
                        || matches!(p.label, "shared key" | "shared install")
                        || (p.owner == SISTER && p.label == "cache key")
                })
                .collect();
            for row in &probes {
                row.verify_or_seed(root, true);
            }
            register(root, user, TARGET);

            let dir = root.join(INSTALL);
            let peer_dir = match layout {
                Layout::SameInstall | Layout::Reinstall => dir.clone(),
                Layout::InsideCache => root.join(LOCAL).join("Beta"),
            };
            fs::create_dir_all(&peer_dir).unwrap();
            let peer_stub = peer_dir.join("unins-beta.exe");
            // Only the registration changes after the scan, not the cache fingerprint.
            fs::write(&peer_stub, SISTER).unwrap();
            let enroll = || {
                if layout == Layout::Reinstall {
                    register(root, user, TARGET);
                    return;
                }
                let key = user
                    .create_subkey(format!(r"{CATALOG}\{SISTER}"))
                    .unwrap()
                    .0;
                key.set_value("DisplayName", &SISTER).unwrap();
                key.set_value("Publisher", &VENDOR).unwrap();
                key.set_value("InstallLocation", &peer_dir.display().to_string())
                    .unwrap();
                key.set_value("UninstallString", &format!(r#""{}""#, peer_stub.display()))
                    .unwrap();
                if layout == Layout::InsideCache {
                    user.create_subkey(CHILD_KEY)
                        .unwrap()
                        .0
                        .set_value("Owner", &SISTER)
                        .unwrap();
                }
            };
            if !late {
                enroll();
            }
            let apps = block_on(inventory_list(false)).unwrap();
            assert_eq!(apps.len(), if late { 1 } else { 2 });
            let app = apps.iter().find(|app| app.name == TARGET).unwrap();
            assert!(!app.missing && !app.protected);
            if !late && layout == Layout::SameInstall {
                assert_eq!(app.shared, SISTER);
            }

            let pending = pending::remember(app, None).unwrap();
            park_registration(user, TARGET);
            fs::rename(dir.join("unins000.exe"), root.join("inactive.txt")).unwrap();
            let result = block_on(recheck_uninstall(app.id.clone(), pending)).unwrap();
            assert_eq!(result["gone"], true);
            let receipt = result["receipt"].as_str().unwrap();
            let run = |mode: &str| {
                block_on(scan(
                    Some(app.id.clone()),
                    None,
                    Some(mode.into()),
                    None,
                    None,
                    None,
                    None,
                    Some(receipt.into()),
                    None,
                ))
            };
            let check = || {
                for row in &probes {
                    row.verify_or_seed(root, false);
                }
                let current = inventory::desktop();
                assert_eq!(current.len(), 1);
                let name = if layout == Layout::Reinstall {
                    TARGET
                } else {
                    SISTER
                };
                assert_eq!(current[0].name, name);
                assert_eq!(Path::new(&current[0].location), peer_dir);
                assert!(!current[0].missing && !current[0].protected);
                assert_eq!(fs::read_to_string(&peer_stub).unwrap(), SISTER);
                if layout == Layout::InsideCache {
                    assert_eq!(
                        inventory::value(&user.open_subkey(CHILD_KEY).unwrap(), "Owner"),
                        SISTER
                    );
                }
            };

            if late {
                let before = run("deep").unwrap();
                let rows = before
                    .hits
                    .iter()
                    .filter(|row| row.movable)
                    .collect::<Vec<_>>();
                assert_eq!(rows.len(), 2);
                let folder = rows.iter().find(|r| relative(root, r) == LOCAL).unwrap();
                let key = rows.iter().find(|r| r.path == USER_KEY).unwrap();
                assert!(rows.iter().all(|row| !row.reviewed && !row.system_bin));
                // No intervening inventory refresh or scan. The command must check
                // the live registration, even when the previous scan allowed both.
                enroll();
                let blocker = match layout {
                    Layout::SameInstall => "Dossier d’installation partagé",
                    Layout::InsideCache => "Une application a changé",
                    Layout::Reinstall => "L’application est de nouveau inscrite",
                };
                deny(&rows, Some(blocker));
                check();
                if layout == Layout::Reinstall {
                    assert!(run("standard")
                        .err()
                        .unwrap()
                        .starts_with("Analyse expirée"));
                    return;
                }
                deny(&[folder], Some(blocker));
                check();
                let key_blocker = if layout == Layout::InsideCache {
                    "Clé modifiée ou indisponible"
                } else {
                    blocker
                };
                deny(&[key], Some(key_blocker));
                check();
            }

            for mode in ["standard", "deep", "force"] {
                let report = run(mode).unwrap();
                assert!(report.local_folders.is_empty() && report.incomplete.is_empty());
                assert!(report
                    .hits
                    .iter()
                    .all(|i| !i.movable && !i.reviewed && !i.system_bin));
                let mut rows = vec![];
                for path in [LOCAL, INSTALL, USER_KEY, PC_KEY] {
                    let item = report
                        .hits
                        .iter()
                        .find(|r| relative(root, r) == path)
                        .expect(path);
                    deny(&[item], None);
                    rows.push(item);
                }
                deny(&rows, None);
                check();
            }
        },
    );
}

#[test]
fn shared_install() {
    exercise("shared_install", Layout::SameInstall, false);
}

#[test]
fn nested_sister_and_settings() {
    exercise("nested_sister_and_settings", Layout::InsideCache, false);
}

#[test]
fn shared_install_after_scan() {
    exercise("shared_install_after_scan", Layout::SameInstall, true);
}

#[test]
fn nested_sister_after_scan() {
    exercise("nested_sister_after_scan", Layout::InsideCache, true);
}

#[test]
fn reinstall_after_scan() {
    exercise("reinstall_after_scan", Layout::Reinstall, true);
}
