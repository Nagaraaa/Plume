//! Coverage of post-uninstall scans in a private Windows profile and registry.
use super::*;
use std::time::Instant;
use tauri::async_runtime::block_on;

#[path = "audit_cases.rs"]
mod audit;

#[path = "coverage_machine.rs"]
mod machine;

#[path = "coverage_shared.rs"]
mod shared_locations;

#[path = "coverage_profiles.rs"]
mod profiles;

const VENDOR: &str = "Pollen Labs";
const PRODUCTS: [&str; 2] = ["Aster Reader", "Beryl Notes"];
const SISTER: &str = "Aster Reader Beta";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Policy {
    Eligible,
    ReadOnly,
    Ignore,
}

struct Probe {
    owner: &'static str,
    label: &'static str,
    path: String,
    expected: Policy,
}

// These are the known products' artifacts, not paths inferred from scan results.
// A Temp cache is worth reporting even when a name alone cannot authorize a move.
fn catalog() -> Vec<Probe> {
    use Policy::*;
    let menu = r"Roaming\Microsoft\Windows\Start Menu\Programs";
    let mut list = Vec::new();
    for owner in PRODUCTS {
        for (label, path, expected) in [
            ("local cache", format!(r"Local\{owner}"), Eligible),
            ("temp cache", format!(r"Temp\{owner}"), ReadOnly),
            (
                "temp copy",
                format!(r"Temp\uninstall-{owner}.exe"),
                Eligible,
            ),
            (
                "preferences",
                format!(r"Roaming\{VENDOR}\{owner}"),
                ReadOnly,
            ),
            ("machine data", format!(r"Common\{owner}"), ReadOnly),
            ("install", format!(r"Apps64\{VENDOR}\{owner}"), ReadOnly),
            ("menu", format!(r"{menu}\{owner}.lnk"), ReadOnly),
            ("desktop", format!(r"User\Desktop\{owner}.lnk"), ReadOnly),
            (
                "cache key",
                format!(r"HKCU\Software\{VENDOR}\{owner}"),
                Eligible,
            ),
            ("machine key", format!(r"HKLM\Software\{owner}"), ReadOnly),
        ] {
            list.push(Probe {
                owner,
                label,
                path,
                expected,
            });
        }
    }
    for (owner, label, path) in [
        (SISTER, "temp cache", format!(r"Temp\{SISTER}")),
        (VENDOR, "shared temp", format!(r"Temp\{VENDOR}")),
        (VENDOR, "shared temp root", r"Temp\Shared".into()),
        (
            VENDOR,
            "shared product prefix",
            r"Temp\Beryl Notes Shared".into(),
        ),
        ("Unknown", "concatenation", r"Temp\AsterReader".into()),
        ("Unknown", "prefix", r"Temp\Aster ReaderX".into()),
        ("Unknown", "suffix", r"Temp\Aster Reader-cache".into()),
        ("Unknown", "version", r"Temp\Aster Reader 2.0".into()),
        ("Unknown", "underscore", r"Temp\Beryl Notes_Backup".into()),
        ("Unknown", "partial name", r"Temp\Beryl".into()),
        (SISTER, "local cache", format!(r"Local\{SISTER}")),
        (SISTER, "install", format!(r"Apps64\{VENDOR}\{SISTER}")),
        (
            SISTER,
            "cache key",
            format!(r"HKCU\Software\{VENDOR}\{SISTER}"),
        ),
        (VENDOR, "shared install", format!(r"Apps64\{VENDOR}")),
        (VENDOR, "shared profile", format!(r"Roaming\{VENDOR}")),
        (VENDOR, "shared key", format!(r"HKCU\Software\{VENDOR}")),
    ] {
        list.push(Probe {
            owner,
            label,
            path,
            expected: Ignore,
        });
    }
    list
}

impl Probe {
    fn verify_or_seed(&self, root: &Path, seed: bool) {
        let marker = format!("{} {}", self.owner, self.label);
        if let Some((hive, key)) = self.path.split_once('\\').and_then(|(tag, key)| match tag {
            "HKCU" => Some((HKEY_CURRENT_USER, key)),
            "HKLM" => Some((HKEY_LOCAL_MACHINE, key)),
            _ => None,
        }) {
            // with_hives verifies both redirected registry views before this function runs.
            let hive = RegKey::predef(hive);
            if seed {
                hive.create_subkey(key)
                    .unwrap()
                    .0
                    .set_value("Marker", &marker)
                    .unwrap();
            }
            assert_eq!(
                inventory::value(&hive.open_subkey(key).unwrap(), "Marker"),
                marker
            );
            return;
        }
        let mut path = root.join(&self.path);
        assert!(path.starts_with(root));
        // Shortcut stubs test name-only matches. They contain no shell command.
        if !matches!(self.label, "temp copy" | "menu" | "desktop") {
            path.push(if self.label == "preferences" {
                "settings.ini"
            } else {
                "payload.bin"
            });
        }
        if seed && self.label == "temp copy" {
            return; // Created only after capturing the uninstall snapshot.
        }
        if seed {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &marker).unwrap();
        }
        assert_eq!(fs::read_to_string(path).unwrap(), marker);
    }

    fn result(&self, hits: &[Item], root: &Path) -> Policy {
        match hits
            .iter()
            .find(|it| relative(root, it).eq_ignore_ascii_case(&self.path))
        {
            None => Policy::Ignore,
            Some(it) if it.movable => Policy::Eligible,
            Some(_) => Policy::ReadOnly,
        }
    }
}

fn relative<'a>(root: &Path, row: &'a Item) -> &'a str {
    let path = row.path.trim_end_matches('\\');
    if path.starts_with("HKCU\\") || path.starts_with("HKLM\\") {
        return path;
    }
    Path::new(path)
        .strip_prefix(root)
        .unwrap()
        .to_str()
        .unwrap()
}

fn register(root: &Path, user: &RegKey, name: &str) {
    let dir = root.join("Apps64").join(VENDOR).join(name);
    let stub = dir.join("unins000.exe");
    fs::write(&stub, format!("{name} temp copy")).unwrap(); // Plain text, never executed.
    let key = user.create_subkey(format!(r"{CATALOG}\{name}")).unwrap().0;
    key.set_value("DisplayName", &name).unwrap();
    key.set_value("Publisher", &VENDOR).unwrap();
    key.set_value("InstallLocation", &dir.display().to_string())
        .unwrap();
    key.set_value("UninstallString", &format!(r#""{}""#, stub.display()))
        .unwrap();
}

fn park_registration(user: &RegKey, registration: &str) {
    let key = user
        .open_subkey_with_flags(CATALOG, KEY_ALL_ACCESS)
        .unwrap();
    let parked = format!("Archived-{registration}");
    key.rename_subkey(registration, &parked).unwrap();
    key.open_subkey_with_flags(&parked, KEY_WRITE)
        .unwrap()
        .set_value("SystemComponent", &1u32)
        .unwrap();
}

fn simulate_removal(root: &Path, user: &RegKey, app: &App) -> String {
    let dir = root.join("Apps64").join(VENDOR).join(&app.name);
    assert_eq!(Path::new(&app.location), dir);
    let stub = dir.join("unins000.exe");
    let mut snapshot = trace::Snapshot::capture(&stub).unwrap();
    snapshot.capture_shortcuts(app);
    let pending = pending::remember(app, Some(snapshot)).unwrap();
    park_registration(user, &app.name);
    fs::rename(stub, root.join(format!(r"Temp\uninstall-{}.exe", app.name))).unwrap();
    let result = block_on(recheck_uninstall(app.id.clone(), pending)).unwrap();
    assert_eq!(result["gone"], true);
    result["receipt"].as_str().unwrap().to_owned()
}

#[test]
fn independent_catalog() {
    super::with_hives("coverage::independent_catalog", |root, user, machine| {
        for (var, folder) in [
            ("APPDATA", "Roaming"),
            ("USERPROFILE", "User"),
            ("PUBLIC", "Public"),
            ("ProgramData", "Common"),
        ] {
            assert_eq!(cleanup::envpath(var), root.join(folder));
        }
        // system_links uses these private sources in the isolated test child.
        fs::create_dir(root.join(r"Local\FixtureTasks")).unwrap();
        machine
            .create_subkey(r"SYSTEM\CurrentControlSet\Services")
            .unwrap();
        let probes = catalog();
        for row in &probes {
            row.verify_or_seed(root, true);
        }
        for name in PRODUCTS.into_iter().chain([SISTER]) {
            register(root, user, name);
        }
        let apps = block_on(inventory_list(false)).unwrap();
        assert_eq!(apps.len(), 3);
        let removed = PRODUCTS.map(|name| {
            let app = apps.iter().find(|app| app.name == name).unwrap();
            (app, simulate_removal(root, user, app))
        });
        let check = |held: Option<&str>| {
            let installed = inventory::desktop();
            assert_eq!(installed.len(), 1);
            assert_eq!(installed[0].name, SISTER);
            assert!(!installed[0].missing);
            for row in &probes {
                if Some(row.path.as_str()) != held {
                    row.verify_or_seed(root, false);
                }
            }
        };
        check(None);
        let mut report = fs::File::create(root.join("coverage.tsv")).unwrap();
        writeln!(
            report,
            "target\towner\titem\tpath\texpected\tstandard\tdeep"
        )
        .unwrap();
        for (app, receipt) in removed {
            let [standard, deep] = ["standard", "deep"].map(|mode| {
                let started = Instant::now();
                let result = block_on(scan(
                    Some(app.id.clone()),
                    None,
                    Some(mode.into()),
                    None,
                    None,
                    None,
                    None,
                    Some(receipt.clone()),
                    None,
                ))
                .unwrap();
                writeln!(
                    report,
                    "# {} {mode} {} us",
                    app.name,
                    started.elapsed().as_micros()
                )
                .unwrap();
                assert!(result.incomplete.is_empty(), "{:?}", result.incomplete);
                let local = format!(r"Local\{}", app.name);
                let cache = result
                    .hits
                    .iter()
                    .find(|r| relative(root, r) == local)
                    .unwrap();
                assert!(cache.movable);
                assert!(
                    result.local_folders.is_empty(),
                    "An exact folder name is not proof of cache contents"
                );
                check(None); // No change to either product, its sister, or shared data.
                let mut seen = std::collections::HashSet::new();
                for hit in &result.hits {
                    let path = relative(root, hit);
                    assert!(seen.insert(path.to_lowercase()), "duplicate: {path}");
                    assert!(
                        probes.iter().any(|p| p.path.eq_ignore_ascii_case(path)),
                        "unclassified {mode}: {path}"
                    );
                    assert!(!hit.partial && !hit.reviewed && !hit.system_bin, "{path}");
                }
                result.hits
            });
            let mut found = 0;
            for row in &probes {
                let expected = if row.owner == app.name {
                    row.expected
                } else {
                    Policy::Ignore
                };
                let basic = row.result(&standard, root);
                let full = row.result(&deep, root);
                writeln!(
                    report,
                    "{}\t{}\t{}\t{}\t{expected:?}\t{basic:?}\t{full:?}",
                    app.name, row.owner, row.label, row.path
                )
                .unwrap();
                if expected != Policy::Ignore && basic == expected {
                    found += 1;
                }
                if expected == Policy::Ignore {
                    assert_eq!(
                        (basic, full),
                        (Policy::Ignore, Policy::Ignore),
                        "foreign: {}",
                        row.path
                    );
                }
                if expected != Policy::Eligible {
                    assert!(
                        ![basic, full].contains(&Policy::Eligible),
                        "unsafe {}",
                        row.path
                    );
                }
                if expected != Policy::Ignore {
                    assert_eq!(full, expected, "deep: {}", row.path);
                }
            }
            assert!(
                found >= 6,
                "regression in the targeted scan for {}",
                app.name
            );
            let temp = format!(r"Temp\{}", app.name);
            assert!(!standard.iter().any(|r| relative(root, r) == temp));
            let hint = deep.iter().find(|r| relative(root, r) == temp).unwrap();
            assert_eq!(hint.category, "Emplacement");
            assert_eq!(hint.bytes, 0);
            assert!(!hint.movable && !hint.system_bin && !hint.reviewed);
            let mut forged = hint.clone();
            forged.movable = true;
            assert!(cleanup::hold(&forged).is_err());
            let cache = format!(r"Local\{}", app.name);
            let local_cache = |row: &Item| relative(root, row) == cache && row.movable;
            assert!(standard.iter().any(local_cache));
            let selected = deep.iter().find(|r| local_cache(r)).unwrap();
            assert!(cleanup::saved().unwrap().is_empty());
            validate_selection(&[selected]).unwrap();
            cleanup::hold(selected).unwrap();
            assert!(!root.join(&cache).exists());
            check(Some(&cache));
            let saved = cleanup::saved().unwrap();
            assert_eq!(saved.len(), 1);
            assert_eq!(saved[0].path, selected.path);
            cleanup::restore(&saved[0]).unwrap();
            assert!(cleanup::saved().unwrap().is_empty());
            check(None);
        }
    });
}

#[test]
fn temp_requires_receipt_and_distinct_owner() {
    super::with_hives(
        "coverage::temp_requires_receipt_and_distinct_owner",
        |root, user, machine| {
            fs::create_dir(root.join(r"Local\FixtureTasks")).unwrap();
            machine
                .create_subkey(r"SYSTEM\CurrentControlSet\Services")
                .unwrap();
            let name = PRODUCTS[0];
            let folder = root.join("Temp").join(name);
            fs::create_dir(&folder).unwrap();
            fs::create_dir_all(root.join("Apps64").join(VENDOR).join(name)).unwrap();
            register(root, user, name);
            let installed = block_on(inventory_list(false)).unwrap();
            let app = installed.iter().find(|app| app.name == name).unwrap();
            let scan_without_removal = |id, query| {
                let hits = block_on(scan(
                    id,
                    query,
                    Some("deep".into()),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ))
                .unwrap()
                .hits;
                assert!(hits.iter().all(|hit| Path::new(&hit.path) != folder));
            };
            scan_without_removal(Some(app.id.clone()), None);
            scan_without_removal(None, Some(name.to_string()));
            let mut rows = vec![];
            for peer in [
                App {
                    name: format!("{name} 3.12.4-127"),
                    ..App::default()
                },
                App {
                    name: format!("{name} (x64)"),
                    ..App::default()
                },
                App {
                    publisher: name.into(),
                    ..App::default()
                },
                App {
                    location: folder.join("bin").display().to_string(),
                    ..App::default()
                },
                App {
                    location: folder.display().to_string(),
                    ..App::default()
                },
            ] {
                cleanup::temp_product_hint(&mut rows, app, &[peer]);
                assert!(rows.is_empty());
            }
            let mut mismatched = app.clone();
            mismatched.location.push_str(" Beta");
            cleanup::temp_product_hint(&mut rows, &mismatched, &[]);
            assert!(rows.is_empty());
            let mut shared = app.clone();
            shared.publisher = name.into();
            cleanup::temp_product_hint(&mut rows, &shared, &[]);
            assert!(rows.is_empty());
            let mut trailing = app.clone();
            trailing.location.push('\\');
            cleanup::temp_product_hint(&mut rows, &trailing, &[]);
            cleanup::temp_product_hint(&mut rows, app, &[]);
            assert_eq!(rows.len(), 1);
            assert_eq!(Path::new(&rows[0].path), folder);
            assert!(!rows[0].movable);
        },
    );
}

// Use the same command and opaque IDs as the UI. A missing answer is a test
// failure, never a request to show a dialog. There is no recycle path here.
fn change(ids: &[String], restore: bool, answer: Option<bool>) -> Res<ChangeReport> {
    assert!(TEST_FILE_ANSWER.replace(answer).is_none());
    let result = block_on(change_files(
        ids.to_owned(),
        restore,
        Some(false),
        (!restore).then_some(true),
    ));
    assert!(
        TEST_FILE_ANSWER.take().is_none(),
        "confirmation was bypassed"
    );
    result
}

fn silent_cancel(report: &ChangeReport) {
    assert!(report.cancelled && report.interrupted());
    assert!(report.done.is_empty() && report.denied.is_empty() && report.errors.is_empty());
}

#[test]
fn command_journey() {
    super::with_hives("coverage::command_journey", |root, user, machine| {
        const NAME: &str = PRODUCTS[0];
        const CACHE: &str = r"Local\Aster Reader";
        const KEY: &str = r"Software\Pollen Labs\Aster Reader";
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
                (p.owner == NAME && p.label != "temp copy") || [SISTER, VENDOR].contains(&p.owner)
            })
            .collect();
        for row in &probes {
            row.verify_or_seed(root, true);
        }
        register(root, user, NAME);
        register(root, user, SISTER);
        let apps = block_on(inventory_list(false)).unwrap();
        assert_eq!(apps.len(), 2);
        let app = apps.iter().find(|a| a.name == NAME).unwrap();
        let sister = apps.iter().find(|a| a.name == SISTER).unwrap();
        assert!(!app.protected && !app.missing);
        let cache_bytes = fs::read(root.join(CACHE).join("payload.bin")).unwrap();
        let marker = |path: &str| {
            user.open_subkey(path)
                .unwrap()
                .get_raw_value("Marker")
                .unwrap()
                .bytes
        };
        let key_bytes = marker(KEY);

        // Only the vendor's step is simulated. Reuse the real two-probe check.
        let token = pending::remember(app, None).unwrap();
        park_registration(user, NAME);
        let install = root.join("Apps64").join(VENDOR).join(NAME);
        fs::rename(install.join("unins000.exe"), root.join("inactive.txt")).unwrap();
        let uninstall = block_on(recheck_uninstall(app.id.clone(), token)).unwrap();
        assert_eq!(uninstall["gone"], true);
        let receipt = uninstall["receipt"].as_str().unwrap();
        let check = |held: &[&str]| {
            let remaining = inventory::desktop();
            assert_eq!(remaining.len(), 1);
            assert_eq!(serde_json::to_value(&remaining[0]).unwrap(), json!(sister));
            for row in &probes {
                if !held.contains(&row.path.as_str()) {
                    row.verify_or_seed(root, false);
                }
            }
        };
        check(&[]);
        let run_scan = |mode: &str| {
            let result = block_on(scan(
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
            .unwrap();
            assert!(result.incomplete.is_empty());
            for hit in &result.hits {
                let path = relative(root, hit);
                let probe = probes.iter().find(|p| p.path == path).expect(path);
                assert_ne!(probe.expected, Policy::Ignore);
                assert_eq!(hit.movable, probe.expected == Policy::Eligible, "{path}");
                assert!(!hit.reviewed && !hit.system_bin && !hit.partial);
            }
            assert_eq!(result.hits.iter().filter(|hit| hit.movable).count(), 2);
            let folder = result
                .hits
                .iter()
                .find(|f| relative(root, f) == CACHE)
                .unwrap();
            assert!(folder.movable);
            assert!(
                result.local_folders.is_empty(),
                "An exact folder name is not proof of cache contents"
            );
            check(&[]);
            result
        };
        let [standard, deep] = ["standard", "deep"].map(run_scan);
        for row in &probes {
            assert_eq!(row.result(&deep.hits, root), row.expected, "{}", row.path);
        }
        let mut refused = vec![];
        for hit in deep.hits.iter().filter(|r| !r.movable) {
            let error = change(std::slice::from_ref(&hit.id), false, None)
                .err()
                .expect("locked item accepted");
            assert!(error.starts_with("Sélection périmée"));
            refused.push(json!({"id":hit.id, "error":error}));
        }
        check(&[]);
        let folder = deep
            .hits
            .iter()
            .find(|it| relative(root, it) == CACHE)
            .unwrap();
        let key = deep
            .hits
            .iter()
            .find(|it| it.path == format!(r"HKCU\{KEY}"))
            .unwrap();
        let cancelled = change(std::slice::from_ref(&folder.id), false, Some(false)).unwrap();
        silent_cancel(&cancelled);
        check(&[]);
        assert!(block_on(vault()).unwrap().is_empty());

        let round_trip = |rows: &[&Item]| {
            let ids: Vec<_> = rows.iter().map(|row| row.id.clone()).collect();
            let held = change(&ids, false, Some(true)).unwrap();
            assert!(!held.interrupted(), "{:?}", held.errors);
            assert_eq!(held.done, ids);
            let dialog = |lang| {
                let (title, message) = file_dialog(lang, rows, false, false, true);
                assert!(!title.to_lowercase().contains("quarant"));
                assert!(!message.to_lowercase().contains("quarant"));
                assert!(rows.iter().all(|row| message.contains(&row.path)));
                json!({"title":title,"message":message})
            };
            let (title, message) = TEST_FILE_DIALOG.take().unwrap();
            assert_eq!(
                json!({"title":title,"message":message}),
                dialog(Lang::current())
            );
            let saved = block_on(vault()).unwrap();
            assert_eq!(saved.len(), rows.len());
            check(&rows.iter().map(|r| relative(root, r)).collect::<Vec<_>>());
            for row in rows {
                let item = &saved.iter().find(|r| r.item.path == row.path).unwrap().item;
                if relative(root, row) == CACHE {
                    assert!(!root.join(CACHE).try_exists().unwrap());
                    let content = cleanup::vault()
                        .unwrap()
                        .join(&item.id)
                        .join(r"contenu\payload.bin");
                    assert_eq!(fs::read(content).unwrap(), cache_bytes);
                } else {
                    assert_eq!(row.path, key.path);
                    assert!(
                        matches!(user.open_subkey(KEY), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
                    );
                    assert_eq!(
                        marker(&format!(r"Software\{VENDOR}\Plume-Saved-{}", item.id)),
                        key_bytes
                    );
                }
            }
            let restore_ids: Vec<_> = saved.iter().map(|row| row.item.id.clone()).collect();
            let restored = change(&restore_ids, true, Some(true)).unwrap();
            assert!(!restored.interrupted(), "{:?}", restored.errors);
            assert_eq!(restored.done, restore_ids);
            assert!(block_on(vault()).unwrap().is_empty());
            check(&[]);
            assert_eq!(
                fs::read(root.join(CACHE).join("payload.bin")).unwrap(),
                cache_bytes
            );
            assert_eq!(marker(KEY), key_bytes);
            let mut proof = json!({
                "held":held, "vault":saved, "restored":restored,
                "dialog":{"fr":dialog(Lang::Fr),"en":dialog(Lang::En)}
            });
            if rows.len() == 1 {
                proof["id"] = json!(ids[0]);
            } else {
                proof["ids"] = json!(ids);
            }
            proof
        };
        let folder_result = round_trip(&[folder]);
        let key_result = round_trip(&[key]);
        // Restoration invalidates earlier scan IDs. Obtain fresh native IDs and timestamps.
        let [group_standard, group] = ["standard", "deep"].map(|mode| {
            let report = run_scan(mode);
            let rows: Vec<_> = report.hits.iter().filter(|row| row.movable).collect();
            assert_eq!(rows.len(), 2);
            let ids: Vec<_> = rows.iter().map(|row| row.id.clone()).collect();
            let declined = change(&ids, false, Some(false)).unwrap();
            silent_cancel(&declined);
            check(&[]);
            assert!(block_on(vault()).unwrap().is_empty());
            let mut proof = round_trip(&rows);
            proof["scan"] = json!(report);
            proof["cancelled"] = json!(declined);
            proof
        });
        let evidence = json!({
            "app":app, "sister":sister, "uninstall":uninstall, "standard":standard, "deep":deep,
            "cancelled":cancelled, "folder":folder_result, "key":key_result, "refused":refused,
            "groupStandard":group_standard, "group":group
        });
        let private = root.to_str().unwrap().replace('\\', r"\\");
        let text = serde_json::to_string_pretty(&evidence)
            .unwrap()
            .replace(&private, r"C:\\PlumeLab");
        assert!(!text.replace(r"C:\\PlumeLab", "").contains(r":\\"));
        fs::write(root.join("journey.json"), text).unwrap();
    });
}

const TITLE: &str = "Éditeur Lumière";

#[test]
fn accented_temp_install_case() {
    check_accented_cache("coverage::accented_temp_install_case", "éditeur LUMIÈRE");
}

#[test]
fn accented_temp_peer_case() {
    check_accented_cache("coverage::accented_temp_peer_case", TITLE);
}

// Use actual Windows name resolution and unique marker contents as the oracle.
// Comparing the strings here would repeat the exact bug under test.
fn check_accented_cache(case: &str, install: &str) {
    super::with_hives(case, |root, user, machine| {
        const PLAIN: &str = "Editeur Lumiere";
        const CACHE: &str = "ÉDITEUR lumière";
        const PEER: &str = "ÉDITEUR LUMIÈRE";
        fs::create_dir(root.join(r"Local\FixtureTasks")).unwrap();
        machine
            .create_subkey(r"SYSTEM\CurrentControlSet\Services")
            .unwrap();
        let temp = root.join("Temp");
        let seed = |leaf: &str| {
            let folder = temp.join(leaf);
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("marker"), leaf).unwrap();
        };
        let install_dir = root.join("Apps64").join(VENDOR).join(install);
        fs::create_dir_all(&install_dir).unwrap();
        register(root, user, install);
        user.open_subkey_with_flags(format!(r"{CATALOG}\{install}"), KEY_WRITE)
            .unwrap()
            .set_value("DisplayName", &TITLE)
            .unwrap();
        let inventory = block_on(inventory_list(false)).unwrap();
        assert_eq!(inventory.len(), 1);
        let app = &inventory[0];
        assert_eq!(app.name, TITLE);
        assert_eq!(Path::new(&app.location), install_dir);
        assert!(!app.protected && !app.missing);
        let pending = pending::remember(app, None).unwrap();
        park_registration(user, install);
        fs::rename(install_dir.join("unins000.exe"), root.join("inactive.txt")).unwrap();
        let result = block_on(recheck_uninstall(app.id.clone(), pending)).unwrap();
        assert_eq!(result["gone"], true);
        let receipt = result["receipt"].as_str().unwrap();
        let mut report = fs::File::create(root.join("accented.tsv")).unwrap();
        writeln!(
            report,
            "install\tcase\tmode\tcoexisting_cache\tmatched_marker\tmovable"
        )
        .unwrap();
        let mut probe = |label: &str, mode: &str| {
            let result = block_on(scan(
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
            .unwrap();
            assert!(result.incomplete.is_empty());
            assert!(result.local_folders.is_empty());
            assert!(result
                .hits
                .iter()
                .all(|r| !r.movable && !r.reviewed && !r.system_bin));
            let mut found = None;
            for row in result.hits {
                let folder = Path::new(&row.path);
                if folder.parent() == Some(temp.as_path()) {
                    assert_eq!(row.category, "Emplacement");
                    assert_eq!(row.bytes, 0);
                    let marker = fs::read_to_string(folder.join("marker")).unwrap();
                    assert!(found.replace(marker).is_none());
                }
            }
            writeln!(
                report,
                "{install}\t{label}\t{mode}\t{PLAIN}\t{}\tfalse",
                found.as_deref().unwrap_or("-")
            )
            .unwrap();
            found
        };
        seed(PLAIN);
        let unaccented_only = probe("unaccented folder only", "deep");
        seed(CACHE);
        let verify = |leaf: &str| fs::read_to_string(temp.join(leaf).join("marker")).unwrap();
        assert_eq!(
            verify(TITLE),
            CACHE,
            "fixture needs a case-insensitive directory"
        );
        assert_eq!(verify(PLAIN), PLAIN);
        let targeted = probe("both folders", "standard");
        let exact = probe("both folders", "deep");

        fs::create_dir_all(root.join("Apps64").join(VENDOR).join(PLAIN)).unwrap();
        register(root, user, PLAIN);
        let peer = user
            .open_subkey_with_flags(format!(r"{CATALOG}\{PLAIN}"), KEY_WRITE)
            .unwrap();
        let with_peer = |display: &str, publisher: &str| {
            peer.set_value("DisplayName", &display).unwrap();
            peer.set_value("Publisher", &publisher).unwrap();
            let current = inventory::desktop();
            assert_eq!(current.len(), 1);
            assert_eq!(current[0].name, display);
            assert!(!current[0].missing);
        };
        with_peer(PLAIN, VENDOR);
        let distinct = probe("unaccented peer", "deep");
        with_peer(PEER, VENDOR);
        let collision = probe("same accented peer", "deep");
        with_peer(&format!("{PEER} 3.12.4-127"), VENDOR);
        let version = probe("versioned accented peer", "deep");
        with_peer(PLAIN, PEER);
        let publisher = probe("accented peer publisher", "deep");
        // Also check the source publisher veto and a genuinely different install leaf.
        let mut rows = vec![];
        let mut source = app.clone();
        source.location = root
            .join("Apps64")
            .join(VENDOR)
            .join(PLAIN)
            .display()
            .to_string();
        cleanup::temp_product_hint(&mut rows, &source, &[]);
        assert!(rows.is_empty());
        let mut source = app.clone();
        source.publisher = PEER.into();
        cleanup::temp_product_hint(&mut rows, &source, &[]);
        assert!(rows
            .iter()
            .all(|row| !row.movable && !row.system_bin && !row.reviewed));
        let own_publisher = rows
            .first()
            .map(|row| fs::read_to_string(Path::new(&row.path).join("marker")).unwrap());
        writeln!(
            report,
            "{install}\taccented source publisher\thint\t{PLAIN}\t{}\tfalse",
            own_publisher.as_deref().unwrap_or("-")
        )
        .unwrap();
        assert_eq!(verify(TITLE), CACHE);
        assert_eq!(verify(PLAIN), PLAIN);
        assert!(cleanup::saved().unwrap().is_empty());
        assert_eq!(
            [
                unaccented_only,
                targeted,
                exact,
                distinct,
                collision,
                version,
                publisher,
                own_publisher
            ],
            [
                None,
                None,
                Some(CACHE.into()),
                Some(CACHE.into()),
                None,
                None,
                None,
                None
            ],
            "installation {install}"
        );
    });
}

#[test]
fn windows_shell_shortcuts() {
    shell_shortcuts(false);
}

#[test]
fn windows_shell_shortcuts_verified() {
    shell_shortcuts(true);
}

fn shell_shortcuts(verified: bool) {
    use windows::{
        core::{Interface, HSTRING},
        Win32::{
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
            },
            UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH},
        },
    };

    super::with_hives(
        if verified {
            "coverage::windows_shell_shortcuts_verified"
        } else {
            "coverage::windows_shell_shortcuts"
        },
        |root, user, machine| {
            let desktop = root.join(r"User\Desktop");
            let menu = root.join(r"Roaming\Microsoft\Windows\Start Menu\Programs");
            assert_eq!(cleanup::envpath("USERPROFILE"), root.join("User"));
            assert_eq!(cleanup::envpath("APPDATA"), root.join("Roaming"));
            assert_eq!(cleanup::envpath("PUBLIC"), root.join("Public"));
            assert_eq!(cleanup::envpath("ProgramData"), root.join("Common"));
            fs::create_dir(&desktop).unwrap();
            fs::create_dir_all(&menu).unwrap();
            fs::create_dir(root.join(r"Local\FixtureTasks")).unwrap();
            machine
                .create_subkey(r"SYSTEM\CurrentControlSet\Services")
                .unwrap();
            let install = |product: &str| {
                let dir = root.join("Apps64").join(VENDOR).join(product);
                fs::create_dir_all(&dir).unwrap();
                register(root, user, product);
                let target = dir.join("reader.exe");
                fs::write(&target, product).unwrap(); // Inert text, same file name for both editions.
                target
            };
            let product = PRODUCTS[0];
            let target = install(product);
            let own = menu.join(format!("{product}.lnk"));
            let desktop_link = desktop.join(format!("{product}.lnk"));

            struct Apartment;
            impl Drop for Apartment {
                fn drop(&mut self) {
                    // SAFETY: balances the successful call on this test thread.
                    unsafe { CoUninitialize() };
                }
            }
            // SAFETY: this child owns the test thread. Shell objects never leave it.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
            let _apartment = Apartment;
            let make_link = |path: &Path, exe: &Path, arguments: bool| {
                assert!(path.starts_with(root) && exe.starts_with(root));
                let file = HSTRING::from(path.as_os_str());
                // SAFETY: only local files created above. Ask a second Shell object
                // for the persisted raw path. Never call Resolve or launch a target.
                unsafe {
                    let new_link = || -> IShellLinkW {
                        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap()
                    };
                    let link = new_link();
                    link.SetPath(&HSTRING::from(exe.as_os_str())).unwrap();
                    if arguments {
                        link.SetArguments(&HSTRING::from("sample.txt")).unwrap();
                    }
                    link.cast::<IPersistFile>()
                        .unwrap()
                        .Save(&file, true)
                        .unwrap();
                    let loaded = new_link();
                    loaded
                        .cast::<IPersistFile>()
                        .unwrap()
                        .Load(&file, STGM_READ)
                        .unwrap();
                    let mut raw = [0u16; 1024];
                    loaded
                        .GetPath(&mut raw, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
                        .unwrap();
                    let n = raw.iter().position(|u| *u == 0).unwrap();
                    assert_eq!(Path::new(&String::from_utf16(&raw[..n]).unwrap()), exe);
                }
                // Some Server images omit LinkInfo when the Shell runs
                // under an empty HKCR/HKLM. Never relax the real parser.
                if fs::read(path).unwrap()[20] & 2 == 0 {
                    assert!(shortcuts::history_target(path, "").is_none());
                    fs::rename(path, root.join(format!("unsupported-{}.lnk", stamp()))).unwrap();
                    let output=std::process::Command::new(crate::native::system().join(r"WindowsPowerShell\v1.0\powershell.exe"))
                        .env("LINK_FIXTURE",path).env("EXE_FIXTURE",exe)
                        .env("ARGS_FIXTURE",if arguments{"sample.txt"}else{""})
                        .args(["-NoProfile","-NonInteractive","-Command",r#"$ErrorActionPreference='Stop'; $s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:LINK_FIXTURE); $s.TargetPath=$env:EXE_FIXTURE; if($env:ARGS_FIXTURE){$s.Arguments=$env:ARGS_FIXTURE}; $s.Save()"#]).output().unwrap();
                    assert!(
                        output.status.success(),
                        "{}",
                        String::from_utf8_lossy(&output.stderr)
                    );
                }
                fs::read(path).unwrap()
            };
            let write_link = |path: &Path, exe: &Path| make_link(path, exe, false);
            let original = write_link(&own, &target);
            if verified {
                let entry = user
                    .open_subkey_with_flags(format!(r"{CATALOG}\{product}"), KEY_WRITE)
                    .unwrap();
                entry
                    .set_value("DisplayIcon", &format!(r#""{}",0"#, target.display()))
                    .unwrap();
                let app = inventory::desktop().pop().unwrap();

                // A custom link with arguments cannot become eligible merely by
                // pointing at the correct program and using the product name.
                make_link(&desktop_link, &target, true);
                assert_eq!(shortcuts::capture(&app).len(), 1);
                write_link(&desktop_link, &target);
                // The normal command may run on a worker without a Shell apartment.
                assert_eq!(
                    std::thread::spawn(move || shortcuts::capture(&app).len())
                        .join()
                        .unwrap(),
                    2
                );
                return exercise_verified_links(
                    root,
                    user,
                    &target,
                    [&own, &desktop_link],
                    write_link,
                );
            }

            let peer = install(SISTER);
            let misleading = desktop_link;
            let changed = desktop.join("Ouvrir un livre.lnk");
            let sibling = write_link(&misleading, &peer);
            let previous = write_link(&changed, &target);
            let run = shortcut_scanner(root, user, &target);
            let check = |rows: &[Item], path: &Path, reason: &str| {
                let row = rows
                    .iter()
                    .find(|it| Path::new(&it.path) == path)
                    .expect("missing link");
                assert_eq!(row.note, reason);
                assert!(!row.movable && !row.reviewed && !row.system_bin);
                row.id.clone()
            };
            let refuse = |ids: &[String]| {
                assert!(change(ids, false, None)
                    .err()
                    .unwrap()
                    .starts_with("Sélection périmée"));
                assert!(block_on(vault()).unwrap().is_empty());
            };
            let normal = run("standard");
            assert_eq!(normal.len(), 1);
            refuse(&[check(
                &normal,
                &own,
                "Menu Démarrer · nom seul · lecture seule",
            )]);

            let matched = "Cible liée à l’application · lecture seule";
            let different = "Cible différente · lecture seule";
            let deep = run("deep");
            assert_eq!(deep.len(), 3, "{deep:?}");
            let own_id = check(&deep, &own, matched);
            let peer_id = check(&deep, &misleading, different);
            let changed_id = check(&deep, &changed, matched);
            // No shortcut is eligible, so even a stale request must stop before confirmation.
            let replacement = write_link(&changed, &peer);
            assert_ne!(previous, replacement);
            for id in [&own_id, &peer_id, &changed_id] {
                refuse(std::slice::from_ref(id));
            }
            refuse(&[own_id, peer_id, changed_id]);
            let again = run("deep");
            assert_eq!(again.len(), 2);
            check(&again, &own, matched);
            check(&again, &misleading, different);
            assert_eq!(fs::read(&own).unwrap(), original);
            assert_eq!(fs::read(&misleading).unwrap(), sibling);
            assert_eq!(fs::read(&changed).unwrap(), replacement);
            assert_eq!(fs::read_to_string(peer).unwrap(), SISTER);
            assert_eq!(inventory::desktop()[0].name, SISTER);
        },
    );
}

fn shortcut_scanner(root: &Path, user: &RegKey, target: &Path) -> impl Fn(&str) -> Vec<Item> {
    let product = PRODUCTS[0];
    let apps = block_on(inventory_list(false)).unwrap();
    let app = apps.into_iter().find(|a| a.name == product).unwrap();
    assert!(app.shared.is_empty());
    let receipt = simulate_removal(root, user, &app);
    fs::rename(target, root.join("inactive.txt")).unwrap();
    move |mode: &str| {
        let report = block_on(scan(
            Some(app.id.clone()),
            None,
            Some(mode.into()),
            None,
            None,
            None,
            None,
            Some(receipt.clone()),
            None,
        ))
        .unwrap();
        report
            .hits
            .into_iter()
            .filter(|row| row.category == "Raccourci")
            .collect::<Vec<_>>()
    }
}

fn exercise_verified_links(
    root: &Path,
    user: &RegKey,
    target: &Path,
    links: [&Path; 2],
    write_link: impl Fn(&Path, &Path) -> Vec<u8>,
) {
    let declare_icon = |name: &str| {
        user.open_subkey_with_flags(format!(r"{CATALOG}\{name}"), KEY_WRITE)
            .unwrap()
            .set_value("DisplayIcon", &format!(r#""{}",0"#, target.display()))
            .unwrap();
    };
    let public = root.join(r"Public\Desktop\Aster Reader.lnk");
    fs::create_dir(public.parent().unwrap()).unwrap();
    let shared = write_link(&public, target);
    let read = || links.map(|path| fs::read(path).unwrap());
    let original = read();
    let run = shortcut_scanner(root, user, target);
    let verified = |mode: &str| {
        let mut rows = run(mode);
        if mode == "deep" {
            let item = rows.iter().find(|r| Path::new(&r.path) == public).unwrap();
            assert!(!item.movable && !item.reviewed && !item.system_bin);
            assert_eq!(
                item.note,
                "Raccourci commun aux comptes Windows · lecture seule"
            );
            assert!(change(std::slice::from_ref(&item.id), false, None).is_err());
            rows.retain(|r| Path::new(&r.path) != public);
        }
        assert_eq!(fs::read(&public).unwrap(), shared);
        assert_eq!(rows.len(), 2, "{mode}");
        for (path, bytes) in links.iter().zip(&original) {
            let item = rows.iter().find(|r| Path::new(&r.path) == *path).unwrap();
            assert_eq!(item.note, "Raccourci vérifié", "{mode}");
            assert!(item.movable && !item.reviewed && !item.system_bin && !item.partial);
            assert_eq!(item.bytes, bytes.len() as u64);
            assert_eq!(item.digest.len(), 64);
            assert!(item.digest.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        assert_eq!(read(), original);
        rows
    };
    let ids = |rows: &[Item]| rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    // Even an unregistered program is not considered gone while its target remains.
    let inactive = root.join("inactive.txt");
    fs::rename(&inactive, target).unwrap();
    let live = run("deep");
    assert_eq!(live.len(), 3);
    assert!(live.iter().all(|it| !it.movable));
    fs::rename(target, &inactive).unwrap();

    let standard = verified("standard");
    silent_cancel(&change(&ids(&standard), false, Some(false)).unwrap());
    assert_eq!(read(), original);
    assert!(block_on(vault()).unwrap().is_empty());

    let deep = verified("deep");
    let held = change(&ids(&deep), false, Some(true)).unwrap();
    assert!(!held.interrupted(), "{:?}", held.errors);
    assert_eq!(held.done, ids(&deep));
    let saved = block_on(vault()).unwrap();
    assert_eq!(saved.len(), 2);
    for (path, bytes) in links.iter().zip(&original) {
        assert!(!path.try_exists().unwrap());
        let row = saved
            .iter()
            .find(|r| Path::new(&r.item.path) == *path)
            .unwrap();
        assert!(row.restore_only);
        let content = cleanup::vault().unwrap().join(&row.item.id).join("contenu");
        assert_eq!(&fs::read(content).unwrap(), bytes);
    }
    let restore_ids: Vec<_> = saved.iter().map(|r| r.item.id.clone()).collect();
    // A changed backup cannot overwrite a missing shortcut, even when the
    // length and original write time match. Keep the intact bytes for recovery.
    let content = cleanup::vault()
        .unwrap()
        .join(&saved[0].item.id)
        .join("contenu");
    let clean = root.join("untouched-link.bin");
    fs::rename(&content, &clean).unwrap();
    let mut broken = fs::read(&clean).unwrap();
    broken[60] ^= 1;
    fs::write(&content, broken).unwrap();
    fs::File::options()
        .write(true)
        .open(&content)
        .unwrap()
        .set_modified(fs::metadata(&clean).unwrap().modified().unwrap())
        .unwrap();
    let denied = change(&restore_ids[..1], true, Some(true)).unwrap();
    assert!(denied.done.is_empty() && denied.errors.len() == 1);
    assert!(links.iter().all(|p| !p.try_exists().unwrap()));
    fs::rename(&content, root.join("changed-link.bin")).unwrap();
    fs::rename(clean, &content).unwrap();
    let mut swapped = saved[0].item.clone();
    swapped.path.clone_from(&saved[1].item.path);
    assert!(!shortcuts::validate(&swapped, &content));

    let occupied = Path::new(&saved[0].item.path);
    assert!(links.contains(&occupied));
    fs::write(occupied, b"occupied").unwrap();
    let blocked = change(&restore_ids[..1], true, Some(true)).unwrap();
    assert!(blocked.done.is_empty() && blocked.errors.len() == 1);
    assert_eq!(fs::read(occupied).unwrap(), b"occupied");
    assert_eq!(block_on(vault()).unwrap().len(), 2);
    fs::rename(occupied, root.join("occupant.txt")).unwrap();
    let restored = change(&restore_ids, true, Some(true)).unwrap();
    assert!(!restored.interrupted(), "{:?}", restored.errors);
    assert_eq!(restored.done, restore_ids);
    assert_eq!(read(), original);
    assert!(block_on(vault()).unwrap().is_empty());

    // Replace the second item after the scan. Post-confirmation validation
    // must stop the batch before moving the still valid first item.
    let rows = verified("standard");
    let second = Path::new(&rows[1].path);
    let parked = root.join("parked.lnk");
    fs::rename(second, &parked).unwrap();
    let peer = root.join("Apps64").join(VENDOR).join(SISTER);
    fs::create_dir_all(&peer).unwrap();
    let other = peer.join("reader.exe");
    fs::write(&other, SISTER).unwrap();
    write_link(second, &other);
    let replaced = read();
    assert_ne!(replaced, original);
    assert!(change(&ids(&rows), false, Some(true)).is_err());
    assert_eq!(read(), replaced);
    assert!(block_on(vault()).unwrap().is_empty());
    fs::rename(second, root.join("replacement.lnk")).unwrap();
    fs::rename(parked, second).unwrap();

    // A newly registered sibling claims the exact original icon path.
    let rows = verified("deep");
    register(root, user, SISTER);
    declare_icon(SISTER);
    let current = inventory::desktop();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].name, SISTER);
    assert!(change(&ids(&rows), false, Some(true)).is_err());
    assert_eq!(read(), original);
    assert!(block_on(vault()).unwrap().is_empty());
    assert_eq!(fs::read_to_string(other).unwrap(), SISTER);
    assert_eq!(fs::read(public).unwrap(), shared);
    assert!(run("deep").iter().all(|it| !it.movable));
}
