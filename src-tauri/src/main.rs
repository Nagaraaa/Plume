#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app_icons;
mod associations;
mod battlenet;
mod cleanup;
mod confirmation;
mod empty_install;
mod fingerprint;
mod i18n;
mod inventory;
#[cfg(test)]
mod isolated;
mod machine_key;
mod maintenance;
mod manual;
mod native;
mod pending;
mod prior;
mod references;
mod registry;
mod reports;
mod residue;
mod reviewed;
mod safety;
mod scope;
mod shared;
mod shortcuts;
mod startup;
mod system_links;
mod trace;
mod tracking;
mod ubisoft;
mod updates;
mod watch;
use cleanup::Item;
use i18n::Lang;
use inventory::App;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

type Res<T> = Result<T, String>;
static APPS: LazyLock<Mutex<HashMap<String, App>>> = LazyLock::new(Default::default);
struct Removal {
    app: App,
    receipt: String,
    snapshot: Option<trace::Snapshot>,
}
static REMOVED: LazyLock<Mutex<HashMap<String, Removal>>> = LazyLock::new(Default::default);
static SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use std::sync::atomic::Ordering;
fn cancelled() -> bool {
    SCANNING.load(Ordering::Acquire) && CANCEL.load(Ordering::Acquire)
}
#[tauri::command]
fn cancel_scan() {
    if SCANNING.load(Ordering::Acquire) {
        CANCEL.store(true, Ordering::Release)
    }
}
struct ScanGuard;
impl Drop for ScanGuard {
    fn drop(&mut self) {
        SCANNING.store(false, Ordering::Release)
    }
}
static SCAN: Mutex<Vec<Item>> = Mutex::new(Vec::new());
// SCAN and its source are updated under the operation guard.
struct ScanOrigin {
    app: App,
    was_registered: bool,
    receipt: Option<String>,
}
static SCAN_APP: Mutex<Option<ScanOrigin>> = Mutex::new(None);
static ACTION: Mutex<()> = Mutex::new(());
fn data() -> Res<PathBuf> {
    let d = cleanup::envpath("LOCALAPPDATA").join("Plume-Data");
    if !native::local(&d) {
        return Err("Profil Windows indisponible.".into());
    }
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    if !cleanup::plain(&d) {
        return Err("Dossier de données redirigé.".into());
    }
    Ok(d)
}
fn stamp() -> String {
    // The Windows clock may return one tick to several workers. Preserve
    // the timestamp-PID format used by vault manifests and removal receipts.
    use std::sync::atomic::AtomicI64;
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
    let next = |last: i64| now.max(last.saturating_add(1));
    let previous = LAST
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |last| {
            Some(next(last))
        })
        .expect("stamp update always succeeds");
    format!("{}-{}", next(previous), std::process::id())
}
#[test]
fn stamps_are_distinct_across_concurrent_requests() {
    let sets: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(|| (0..512).map(|_| stamp()).collect::<Vec<_>>()))
        .collect();
    let ids: std::collections::HashSet<_> = sets
        .into_iter()
        .flat_map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(ids.len(), 4096);
}
fn log(name: &str, action: &str) {
    if let Ok(d) = data() {
        let path = d.join("activite.jsonl");
        if path.exists() && !cleanup::plain(&path) {
            return;
        }
        if let Ok(mut f) = fs::OpenOptions::new().append(true).create(true).open(path) {
            let _ = writeln!(
                f,
                "{}",
                json!({"date":chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(),"name":name,"action":action})
            );
        }
    }
}
fn app(id: &str) -> Res<App> {
    APPS.lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or("Actualisez la liste des applications.".into())
}
fn operation() -> Res<std::sync::MutexGuard<'static, ()>> {
    ACTION
        .try_lock()
        .map_err(|_| "Une opération est déjà en cours.".into())
}
#[tauri::command]
async fn inventory_list(store: bool) -> Res<Vec<App>> {
    let mut apps = if store {
        inventory::store()?
    } else {
        inventory::desktop()
    };
    if !store {
        inventory::label_msi_scopes(&mut apps);
        shared::annotate(&mut apps);
        for item in &mut apps {
            item.blizzard = battlenet::product(item);
        }
    }
    pending::observe(store, &apps);
    // A reinstall invalidates the previous removal even if Windows reuses
    // the same key, product name and version.
    {
        let mut removed = REMOVED.lock().unwrap();
        for item in &apps {
            removed.remove(&item.id);
        }
    }
    let mut m = APPS.lock().unwrap();
    m.retain(|_, a| (a.kind == "Store") != store);
    for a in &apps {
        m.insert(a.id.clone(), a.clone());
    }
    Ok(apps)
}
#[tauri::command]
async fn icons(ids: Vec<String>) -> HashMap<String, String> {
    // Older builds of the UI use this command name.
    app_icons::app_icons(ids).await.unwrap_or_default()
}
#[tauri::command]
async fn tool(id: String) -> Res<()> {
    actions::tools(&id)
}
#[tauri::command]
async fn open_app(id: String) -> Res<()> {
    let item = app(&id)?;
    let dir = item.folder().ok_or("Dossier inaccessible.")?;
    native::shell(&dir.display().to_string(), "", false).map(|_| ())
}
#[tauri::command]
async fn identify(file: bool, pointer: Option<bool>) -> Res<Value> {
    let exe = if file {
        let Some(p) = rfd::FileDialog::new()
            .set_title(
                Lang::current().text("Identifier une application", "Identify an application"),
            )
            .add_filter("Application", &["exe"])
            .pick_file()
        else {
            return Ok(Value::Null);
        };
        p.display().to_string()
    } else {
        native::foreground(pointer.unwrap_or(false))
            .ok_or("Aucune fenêtre identifiable. Sélectionnez une autre fenêtre.")?
    };
    let exe_lower = exe.to_lowercase();
    let mut matches: Vec<(usize, String)> = APPS
        .lock()
        .unwrap()
        .values()
        .filter_map(|a| {
            let folder = a.location.trim_end_matches('\\').to_lowercase();
            let same = a
                .icon
                .split(',')
                .next()
                .unwrap_or("")
                .trim_matches('"')
                .eq_ignore_ascii_case(&exe);
            let hit = folder.len() > 4
                && Path::new(&folder).components().count() >= 3
                && Path::new(&exe_lower).starts_with(&folder);
            if same || hit {
                Some((if same { usize::MAX } else { folder.len() }, a.id.clone()))
            } else {
                None
            }
        })
        .collect();
    matches.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(json!({"path":exe,"ids":matches.into_iter().map(|x|x.1).collect::<Vec<_>>()}))
}
fn confirmed_candidate(item: &App) -> Res<App> {
    let current = if item.kind == "Store" {
        inventory::store()?
    } else {
        inventory::desktop()
    };
    pending::observe(item.kind == "Store", &current);
    candidate_from(item, &current)
}

fn candidate_from(item: &App, current: &[App]) -> Res<App> {
    let mut fresh = current
        .iter()
        .find(|a| a.id == item.id)
        .cloned()
        .ok_or("Application introuvable. Actualisez la liste.")?;
    if item.uninstall != fresh.uninstall
        || item.name != fresh.name
        || item.version != fresh.version
        || item.publisher != fresh.publisher
        || item.location != fresh.location
        || item.kind != fresh.kind
        || item.protected != fresh.protected
        || item.family != fresh.family
    {
        return Err("L’application a changé. Actualisez la liste.".into());
    }
    fresh.shared = shared::peers(&fresh, current);
    Ok(fresh)
}

fn uninstall_question(lang: Lang, name: &str, shared: &str, exe: &str, args: &str) -> String {
    let warning = if shared.is_empty() {
        String::new()
    } else {
        match lang {
            Lang::Fr => format!("Dossier partagé avec {shared}. Ces applications peuvent être affectées.\n\n"),
            Lang::En => format!("This folder is shared with {shared}. Uninstalling may affect these applications.\n\n"),
        }
    };
    match lang {
        Lang::Fr => format!("Désinstaller « {name} » ?\n\n{exe} {args}\n\n{warning}Plume ne pourra pas restaurer les données supprimées par le désinstalleur."),
        Lang::En => format!("Uninstall “{name}”?\n\n{exe} {args}\n\n{warning}Plume cannot restore data deleted by the uninstaller."),
    }
}

#[tauri::command]
async fn uninstall(id: String) -> Res<Value> {
    let _guard = operation()?;
    let fresh = confirmed_candidate(&app(&id)?)?;
    let (exe, args) = fresh.plan()?;
    let lang = Lang::current();
    let mut question = uninstall_question(lang, &fresh.name, &fresh.shared, &exe, &args);
    if native::logi::product(&fresh) {
        question.push_str(lang.text(
            "\n\nWindows demandera une autorisation administrateur.",
            "\n\nWindows will ask for administrator approval.",
        ));
    }
    if !actions::confirm(
        lang,
        lang.text("Plume · Désinstallation", "Plume · Uninstall"),
        &question,
    ) {
        return Err("Désinstallation annulée.".into());
    }
    let verified = confirmed_candidate(&fresh)?;
    if verified.shared != fresh.shared {
        return Err("Le dossier d’installation a changé. Actualisez la liste.".into());
    }
    run_uninstaller(verified)
}

// The caller holds ACTION, has refreshed the catalogue and obtained native confirmation.
fn run_uninstaller(fresh: App) -> Res<Value> {
    pending::clear();
    let (exe, _) = fresh.plan()?;
    let snapshot = if fresh.kind == "EXE" {
        trace::Snapshot::capture(Path::new(&exe)).map(|mut snapshot| {
            snapshot.capture_shortcuts(&fresh);
            snapshot.capture_machine(&fresh);
            snapshot.user_tree = registry::tree::capture(&fresh);
            snapshot.residues = residue::capture(&fresh);
            if native::logi::product(&fresh) {
                snapshot.capture_options(Path::new(&exe));
            }
            snapshot
        })
    } else {
        trace::Snapshot::for_msi(&fresh)
    };
    REMOVED.lock().unwrap().remove(&fresh.id);
    log(&fresh.name, "Désinstallation demandée");
    let status = inventory::launch(&fresh)
        .inspect_err(|_| log(&fresh.name, "Désinstallation interrompue"))?;
    let gone = inventory::wait_removed(&fresh, snapshot.as_ref())
        .inspect_err(|_| log(&fresh.name, "Vérification impossible"))?;
    let restart = status == inventory::Outcome::RestartRequested;
    let (receipt, pending) = if !gone && !restart {
        (None, Some(pending::remember(&fresh, snapshot)?))
    } else {
        (
            record_removal(&mut REMOVED.lock().unwrap(), &fresh, snapshot, status, gone),
            None,
        )
    };
    log(
        &fresh.name,
        if gone {
            "Entrée retirée de Windows"
        } else {
            "Entrée toujours présente"
        },
    );
    if restart {
        log(&fresh.name, "Redémarrage demandé");
    }
    Ok(json!({"gone":gone,"restart":restart,"receipt":receipt,"pending":pending}))
}

#[tauri::command]
async fn check_external_removal(id: String) -> Res<bool> {
    // An external wizard cannot supply the evidence required for cleanup.
    // Check the exact desktop key twice, without writing a receipt or a log.
    let _guard = operation()?;
    let selected = app(&id)?;
    if !matches!(selected.kind.as_str(), "MSI" | "EXE") {
        return Err("Vérification indisponible.".into());
    }
    inventory::recheck_removed(&selected)
}

#[tauri::command]
async fn recheck_uninstall(id: String, pending: String) -> Res<Value> {
    let _guard = operation()?;
    pending::recheck(&id, &pending)
}

fn record_removal(
    removed: &mut HashMap<String, Removal>,
    app: &App,
    snapshot: Option<trace::Snapshot>,
    status: inventory::Outcome,
    gone: bool,
) -> Option<String> {
    if !gone || status != inventory::Outcome::Completed {
        return None;
    }
    let receipt = stamp();
    removed.insert(
        app.id.clone(),
        Removal {
            app: app.clone(),
            receipt: receipt.clone(),
            snapshot,
        },
    );
    Some(receipt)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentRemoval {
    app: App,
    receipt: String,
}

fn recent_from(removed: &HashMap<String, Removal>) -> Vec<RecentRemoval> {
    // stamp() starts with UTC nanoseconds. Sort references, never copy the
    // uninstall snapshots or evict receipts still in use by a large batch.
    let mut entries: Vec<_> = removed
        .iter()
        .filter(|(id, r)| **id == r.app.id && !r.receipt.is_empty())
        .map(|(_, r)| r)
        .collect();
    entries.sort_unstable_by_key(|r| {
        std::cmp::Reverse(
            r.receipt
                .split_once('-')
                .and_then(|(n, _)| n.parse::<u64>().ok()),
        )
    });
    entries
        .into_iter()
        .take(20)
        .map(|r| RecentRemoval {
            app: r.app.clone(),
            receipt: r.receipt.clone(),
        })
        .collect()
}

#[tauri::command]
fn recent_removals() -> Vec<RecentRemoval> {
    // Only list the current session. A scan and a subsequent move still each
    // require removed_app() to check the live registration and the receipt.
    recent_from(&REMOVED.lock().unwrap())
}

fn removed_app(id: &str, receipt: &str) -> Res<App> {
    let item = REMOVED
        .lock()
        .unwrap()
        .get(id)
        .filter(|r| r.receipt == receipt)
        .map(|r| r.app.clone())
        .ok_or("Analyse expirée. Actualisez les applications.")?;
    if inventory::registered(&item)? {
        REMOVED.lock().unwrap().remove(id);
        return Err("L’application est de nouveau inscrite. Actualisez la liste.".into());
    }
    Ok(item)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanReport {
    hits: Vec<Item>,
    local_folders: Vec<String>,
    incomplete: Vec<&'static str>,
}

const PREVIEW_UNAVAILABLE: &str = "Aperçu indisponible. Actualisez la liste des applications.";

fn validate_preview(
    id: Option<&str>,
    level: &str,
    receipt: Option<&str>,
    query: Option<&str>,
    source: Option<&str>,
    target: Option<&str>,
) -> Res<()> {
    if id.is_none_or(|key| key.trim().is_empty())
        || !matches!(level, "standard" | "deep")
        || receipt.is_some()
        || query.is_some()
        || source.is_some()
        || target.is_some()
    {
        return Err("Sélection incohérente.".into());
    }
    Ok(())
}

fn protect_preview(items: &mut [Item]) {
    for item in items {
        item.movable = false;
    }
}

fn removal_scan_action(
    removed: &HashMap<String, Removal>,
    source: &ScanOrigin,
    level: &str,
    count: usize,
    partial: bool,
) -> Option<String> {
    let receipt = source.receipt.as_deref()?;
    if receipt.is_empty() || removed.get(&source.app.id)?.receipt != receipt {
        return None;
    }
    let mode = match level {
        "standard" => "Analyse ciblée",
        "deep" => "Analyse approfondie",
        "force" => "Retrait manuel",
        _ => return None,
    };
    let plural = if count > 1 { "s" } else { "" };
    let suffix = if partial { " · Partielle" } else { "" };
    Some(format!("{mode} · {count} résultat{plural}{suffix}"))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn scan(
    id: Option<String>,
    query: Option<String>,
    mode: Option<String>,
    source: Option<String>,
    days: Option<u64>,
    types: Option<Vec<String>>,
    target: Option<String>,
    receipt: Option<String>,
    preview: Option<bool>,
) -> Res<ScanReport> {
    let mut incomplete = vec![];
    let _guard = operation()?;
    CANCEL.store(false, Ordering::Release);
    SCANNING.store(true, Ordering::Release);
    let _scan = ScanGuard;
    let level = mode.as_deref().unwrap_or("standard");
    let preview = preview.unwrap_or(false);
    if preview {
        // A failed preview must not leave movable rows from an earlier scan.
        SCAN.lock().unwrap().clear();
        *SCAN_APP.lock().unwrap() = None;
        validate_preview(
            id.as_deref(),
            level,
            receipt.as_deref(),
            query.as_deref(),
            source.as_deref(),
            target.as_deref(),
        )?;
    }
    if !matches!(level, "standard" | "deep" | "force") {
        return Err("Niveau inconnu.".into());
    }
    let mut origin = None;
    if receipt.is_some()
        && (id.is_none() || query.is_some() || source.is_some() || target.is_some())
    {
        return Err("Référence de désinstallation invalide.".into());
    }
    if target.is_some() && (query.is_none() || id.is_some() || source.is_some()) {
        return Err("Sélection incohérente.".into());
    }
    let mut result = if let Some(source) = source {
        crate::scope::browse(&source)?
    } else if id.is_some() || query.is_some() {
        let manual = id.is_none();
        let name_only = manual && target.is_none();
        let mut a = match id {
            Some(key) => match receipt.as_deref() {
                Some(token) => removed_app(&key, token)?,
                None => app(&key)?,
            },
            None if target.is_some() => manual::resolve(
                target.as_deref().unwrap_or_default(),
                query.as_deref().unwrap_or_default(),
            )?,
            None => App {
                name: query.unwrap_or_default().trim().to_owned(),
                ..App::default()
            },
        };
        let current = inventory::desktop();
        pending::observe(false, &current);
        // Keep name_only and manual set throughout. Verified launcher metadata
        // may improve discovery, but a typed name never creates a receipt.
        let linked = name_only
            .then(|| battlenet::lookup(&a.name, &current))
            .flatten();
        if let Some(launcher) = linked {
            a = launcher.clone();
        }
        if preview {
            a = if a.kind == "Store" {
                confirmed_candidate(&a)
            } else {
                candidate_from(&a, &current)
            }
            .map_err(|_| PREVIEW_UNAVAILABLE)?;
        }
        a.shared = shared::peers(&a, &current);
        let mut out = cleanup::leftovers(&a, manual && linked.is_none(), level != "standard")?;
        crate::scope::extend(&mut out, &a, level, &current);
        if target.is_some() {
            manual::constrain(&mut out, &a);
        }
        if level != "standard" && a.kind != "Store" {
            associations::extend(&mut out, &a);
            if references::extend(&mut out, &a) {
                incomplete.push("Compatibilité Windows");
            }
            shortcuts::extend(&mut out, &a);
            system_links::extend(&mut out, &a, &mut incomplete);
        }
        let removed = receipt.is_some() && a.kind != "Store";
        if removed && scope::local_uninstaller_present(&a) {
            for item in out
                .iter_mut()
                .filter(|row| row.category == "Programme local" && row.movable)
            {
                item.movable = false;
                item.note = "Désinstalleur encore présent · lecture seule".into();
            }
        }
        let fresh = current.iter().find(|b| b.id == a.id);
        if !manual && a.kind != "Store" && fresh.is_some() == removed {
            return Err("L’installation a changé. Actualisez la liste.".into());
        }
        let other = current.iter().filter(|b| b.id != a.id).collect::<Vec<_>>();
        // Hints remain locked without a matching, live receipt.
        if removed || name_only {
            cleanup::logi_hints::extend(&mut out, &a);
        }
        if removed
            && !current
                .iter()
                .any(|b| b.id == a.id || b.name.eq_ignore_ascii_case(&a.name))
        {
            registry::enable(&mut out, &a);
            if level != "standard" {
                if let Some(snapshot) = REMOVED
                    .lock()
                    .unwrap()
                    .get(&a.id)
                    .and_then(|r| r.snapshot.as_ref())
                {
                    snapshot.extend(&mut out)
                }
            }
        }
        residue::restrict(&mut out);
        if removed && !a.protected && a.shared.is_empty() && reviewed::unique(&a, &current) {
            if level == "deep" {
                cleanup::temp_product_hint(&mut out, &a, &current);
            }
            let removed_apps = REMOVED.lock().unwrap();
            let proof = removed_apps.get(&a.id).and_then(|r| r.snapshot.as_ref());
            reviewed::extend(&mut out, &a, proof, level != "standard");
            machine_key::offer(&mut out, &a, proof.and_then(|s| s.machine.as_ref()));
            if let Some(snapshot) = proof {
                machine_key::data::offer(&mut out, &a, snapshot);
                if level == "deep" {
                    registry::value::offer(&mut out, &a, &current, &snapshot.values);
                    if let Some(alias) = &snapshot.user_alias {
                        alias.offer(&mut out, &a, &current);
                    }
                }
                if let Some(tree) = &snapshot.user_tree {
                    tree.offer(&mut out, &a, &current);
                }
                shortcuts::offer(&mut out, &snapshot.shortcuts, &a, &current);
            }
            residue::offer(
                &mut out,
                &a,
                &current,
                proof.and_then(|s| s.residues.as_ref()),
            );
        }
        if removed {
            registry::protect_shared(&mut out, &current);
        }
        scope::protect_shared(&mut out, &other);
        scope::protect_registration(&mut out, &a, fresh);
        shared::protect(&mut out, &a);
        // The orphan flag is separately verified against the live HKCU entry.
        if level == "force" && !manual && fresh.is_some_and(|b| b.can_hide) {
            registry::include_orphan(&mut out, &a);
        }
        prior::protect(&mut out, &a);
        battlenet::protect(&mut out, &a, &current);
        if linked.is_some() {
            let latest = inventory::desktop();
            if battlenet::lookup(&a.name, &latest).is_none_or(|app| app.id != a.id)
                || candidate_from(&a, &latest).is_err()
            {
                return Err(PREVIEW_UNAVAILABLE.into());
            }
        }
        if preview || linked.is_some() {
            if !inventory::exact_registration(&a)? {
                pending::note_absence(&a.id);
                return Err(PREVIEW_UNAVAILABLE.into());
            }
            // Apply this last so no detector or later mode can promote a preview row.
            protect_preview(&mut out);
        } else if name_only {
            // Typed names and journal suggestions never establish ownership, even in
            // force mode. Keep more specific reasons on rows that were already locked.
            for row in out.iter_mut().filter(|row| row.movable) {
                row.movable = false;
                row.note = "Nom seul · lecture seule".into();
            }
        }
        for row in out.iter_mut().filter(|row| !row.movable) {
            row.reviewed = false;
            row.system_bin = false;
        }
        origin = Some(ScanOrigin {
            app: a,
            was_registered: fresh.is_some(),
            receipt,
        });
        out
    } else {
        cleanup::temps(days.unwrap_or(7), types.as_deref())?
    };
    if cancelled() {
        return Err("Analyse annulée.".into());
    }
    let seq = stamp();
    for (i, row) in result.iter_mut().enumerate() {
        row.id = format!("{seq}-{i}");
        safety::prepare(
            row,
            origin
                .as_ref()
                .filter(|s| s.receipt.is_some())
                .map(|s| &s.app),
        );
    }
    if cancelled() {
        return Err("Analyse annulée.".into());
    }
    let mut local_folders = Vec::new();
    if let Some(source) = origin.as_ref().filter(|s| s.receipt.is_some()) {
        let partial = !incomplete.is_empty() || result.iter().any(|row| row.partial);
        let action = removal_scan_action(
            &REMOVED.lock().unwrap(),
            source,
            level,
            result.len(),
            partial,
        );
        if let Some(action) = action {
            log(&source.app.name, &action);
        }
        local_folders.extend(
            result
                .iter()
                .filter(|r| r.safety.as_ref().is_some_and(|s| s.bulk))
                .map(|r| r.id.clone()),
        );
    }
    *SCAN.lock().unwrap() = result.clone();
    *SCAN_APP.lock().unwrap() = origin;
    Ok(ScanReport {
        local_folders,
        hits: result,
        incomplete,
    })
}
#[tauri::command]
async fn reveal(id: String) -> Res<()> {
    let it = SCAN
        .lock()
        .unwrap()
        .iter()
        .find(|it| it.id == id)
        .cloned()
        .ok_or("Relancez la recherche.")?;
    if it.category == "Référence système" {
        return Err("Référence en lecture seule.".into());
    }
    actions::reveal(Path::new(&it.path))
}
#[tauri::command]
async fn backup_key(id: String) -> Res<String> {
    let it = SCAN
        .lock()
        .unwrap()
        .iter()
        .find(|it| it.id == id)
        .cloned()
        .ok_or("Relancez la recherche.")?;
    cleanup::export_key(&it)
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultRow {
    #[serde(flatten)]
    item: Item,
    restore_only: bool,
    unverified: bool,
}

#[tauri::command]
async fn vault() -> Res<Vec<VaultRow>> {
    if let Ok(_guard) = operation() {
        cleanup::finish_purges();
    }
    Ok(cleanup::listed()?
        .into_iter()
        .map(|item| VaultRow {
            unverified: safety::legacy(&item),
            restore_only: cleanup::purge_block(&item).is_some(),
            item,
        })
        .collect())
}
fn quarantine_notice(lang: Lang, chosen: &[&Item], restore: bool, purge: bool) -> String {
    if purge {
        let mut notice = lang.text(
            "Suppression définitive. Ni Plume ni la Corbeille Windows ne pourront restaurer ces éléments.",
            "These items will be deleted permanently. Neither Plume nor the Recycle Bin can restore them.",
        ).to_owned();
        if chosen.iter().any(|i| {
            i.category == "Réglages"
                || (i.category == "Dossier" && !i.note.to_lowercase().contains("cache"))
        }) {
            notice.push_str(lang.text(
                " Certains peuvent contenir des réglages ou des données personnelles.",
                " Some may contain settings or personal data.",
            ));
        }
        return notice;
    }
    if restore {
        if chosen
            .iter()
            .any(|i| safety::legacy(i) && !i.digest.is_empty())
        {
            return lang.text(
                "Plume ne peut pas confirmer le propriétaire de cette ancienne sauvegarde. Restaurer quand même ?",
                "Plume can’t confirm which app owns this older backup. Restore anyway?",
            ).into();
        }
        if chosen.iter().any(|i| safety::legacy(i)) {
            return lang.text(
                "Ancienne sauvegarde sans empreinte SHA-256. Son contenu ne peut pas être vérifié. Restaurer quand même ?",
                "This older backup has no SHA-256 hash. Its contents cannot be verified. Restore anyway?",
            ).into();
        }
        return lang
            .text(
                "Restaurer à l’emplacement d’origine ?",
                "Restore to the original location?",
            )
            .into();
    }
    let recycled = chosen.iter().filter(|i| i.system_bin).count();
    if recycled > 0 {
        let held = chosen.len() - recycled;
        return match lang {
            Lang::Fr => format!("Corbeille Windows : {recycled} · Quarantaine : {held}. Annulez si Windows propose une suppression définitive."),
            Lang::En => format!("Recycle Bin: {recycled} · Quarantine: {held}. Cancel if Windows offers to delete permanently."),
        };
    }
    held_notice(lang, chosen, false)
}

fn held_notice(lang: Lang, chosen: &[&Item], selection: bool) -> String {
    let has = |category: &str| chosen.iter().any(|i| i.category == category);
    if has("Cache web") {
        return lang
            .text(
                "Fermez les navigateurs concernés. Les caches resteront sur le disque.",
                "Close the affected browsers. Their caches will remain on disk.",
            )
            .into();
    }
    if has("Récents Windows") || has("Récents Office") {
        return lang
            .text(
                "Seuls les raccourcis seront déplacés. Vos documents resteront en place.",
                "Only shortcuts will be moved. Your documents will stay where they are.",
            )
            .into();
    }
    let mut notes = Vec::new();
    if has("Programme local") {
        notes.push(lang.text(
            "Vérifiez les chemins. Les programmes déplacés ne pourront plus démarrer.",
            "Check the paths. Moved programs will no longer start.",
        ));
    }
    if chosen
        .iter()
        .any(|i| i.category == "Registre" && registry::orphan_leaf(&i.path).is_some())
    {
        notes.push(lang.text(
            "Les entrées orphelines seront masquées.",
            "Orphaned entries will be hidden.",
        ));
    }
    if chosen.iter().any(|i| {
        i.category == "Registre"
            && !registry::value::matches(i)
            && registry::orphan_leaf(&i.path).is_none()
    }) {
        notes.push(lang.text(
            "Les clés sélectionnées seront renommées.",
            "The selected registry keys will be renamed.",
        ));
    }
    if chosen.iter().any(|i| registry::value::matches(i)) {
        notes.push(lang.text(
            "Seules les valeurs sélectionnées seront retirées des clés partagées.",
            "Only the selected values will be removed from shared keys.",
        ));
    }
    if has("Réglages")
        || chosen
            .iter()
            .any(|it| it.note == "Préférences de l’application")
        || chosen
            .iter()
            .any(|it| it.category == "Dossier" && !residue::verified(it))
    {
        notes.push(lang.text(
            "Fermez les applications concernées. Leurs réglages peuvent être réinitialisés.",
            "Close the affected applications. Their settings may be reset.",
        ));
    }
    if chosen.iter().any(|i| i.category != "Registre") {
        notes.push(if selection {
            lang.text(
                "L’espace disque ne sera libéré qu’après une suppression définitive dans Récupération, si elle est disponible.",
                "Disk space is only freed after you delete items permanently in Recovery, where available.",
            )
        } else {
            lang.text(
                "La quarantaine ne libère pas d’espace.",
                "Quarantine does not free up disk space.",
            )
        });
    }
    notes.join(" ")
}

fn selection_details(lang: Lang, chosen: &[&Item]) -> String {
    // Keep every path under its actual recovery method, including mixed requests.
    let (windows, plume): (Vec<_>, Vec<_>) = chosen.iter().copied().partition(|i| i.system_bin);
    let paths = |rows: &[&Item]| {
        rows.iter()
            .map(|i| i.path.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut sections = Vec::new();
    if !windows.is_empty() {
        let warning = lang.text(
            "Récupération dans la Corbeille Windows. Annulez si Windows propose une suppression définitive.",
            "Recover these items from the Windows Recycle Bin. Cancel if Windows offers to delete them permanently.",
        );
        sections.push(format!("{warning}\n\n{}", paths(&windows)));
    }
    if !plume.is_empty() {
        let recovery = lang.text(
            "Pour récupérer ces éléments, cliquez sur « Restaurer » dans Plume.",
            "To recover these items, click Restore in Plume.",
        );
        let warning = held_notice(lang, &plume, true);
        sections.push(format!("{recovery}\n{warning}\n\n{}", paths(&plume)));
    }
    sections.join("\n\n")
}

fn file_dialog(
    lang: Lang,
    chosen: &[&Item],
    restore: bool,
    purge: bool,
    selection: bool,
) -> (String, String) {
    let selection = selection && !restore && !purge;
    let action = if purge {
        lang.text("Supprimer définitivement", "Delete permanently")
    } else if restore {
        lang.text("Restaurer", "Restore")
    } else if selection {
        lang.text("Supprimer la sélection", "Remove selected")
    } else if chosen.iter().any(|i| i.system_bin) {
        lang.text("Retirer la sélection", "Remove selected")
    } else {
        lang.text("Mettre en quarantaine", "Quarantine")
    };
    let count = chosen.len();
    let unit = if count == 1 {
        lang.text("élément", "item")
    } else {
        lang.text("éléments", "items")
    };
    let title = format!("Plume · {action} · {count} {unit}");
    let machine_data = chosen.iter().any(|i| machine_key::data::matches(i));
    if machine_data || chosen.iter().any(|i| machine_key::is_machine(i)) {
        let detail = if machine_data {
            lang.text(
                "Cette action concerne tous les comptes Windows.",
                "This affects all Windows accounts.",
            )
        } else if restore {
            lang.text(
                "Les réglages HKLM seront restaurés pour tous les comptes Windows.",
                "HKLM settings will be restored for all Windows accounts.",
            )
        } else {
            lang.text(
                "Les réglages HKLM concernent tous les comptes Windows.",
                "HKLM settings affect all Windows accounts.",
            )
        };
        let body = if restore {
            chosen
                .iter()
                .map(|it| it.path.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            selection_details(lang, chosen)
        };
        return (title, format!("{detail}\n\n{body}"));
    }
    if selection {
        return (title, selection_details(lang, chosen));
    }
    let detail = quarantine_notice(lang, chosen, restore, purge);
    // Nothing brings an erased item back: show every path.
    let shown = if purge { count } else { 6 };
    let desc = chosen
        .iter()
        .take(shown)
        .map(|x| x.path.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let mut message = format!("{detail}\n\n{desc}");
    if count > shown {
        let more = count - shown;
        message.push_str(&match lang {
            Lang::Fr => format!("\n… et {more} autre{}", if more > 1 { "s" } else { "" }),
            Lang::En => format!("\n… and {more} more"),
        });
    }
    (title, message)
}

fn validate_selection(chosen: &[&Item]) -> Res<()> {
    let origin = SCAN_APP.lock().unwrap();
    let has_links = chosen.iter().any(|it| it.category == shortcuts::CATEGORY);
    let has_machine = chosen.iter().any(|it| machine_key::is_machine(it));
    let has_tree = chosen.iter().any(|it| registry::tree::is_tree(it));
    let has_residues = chosen.iter().any(|it| residue::verified(it));
    let has_data = chosen.iter().any(|it| machine_key::data::matches(it));
    let has_alias = chosen.iter().any(|it| registry::alias::is_alias(it));
    let has_values = chosen.iter().any(|it| registry::value::matches(it));
    let requires_receipt =
        has_links || has_machine || has_tree || has_residues || has_data || has_alias || has_values;
    if requires_receipt && origin.as_ref().and_then(|s| s.receipt.as_ref()).is_none() {
        return Err("Analyse expirée. Actualisez les applications.".into());
    }
    if let Some(source) = origin.as_ref() {
        if let Some(receipt) = &source.receipt {
            removed_app(&source.app.id, receipt)?;
        }
        let current = inventory::desktop();
        if source.was_registered != current.iter().any(|a| a.id == source.app.id) {
            return Err("L’installation a changé. Relancez l’analyse.".into());
        }
        shared::recheck(chosen, &source.app, &current)?;
        if battlenet::shared_agent(&source.app, &current) {
            return Err("Désinstalleur Blizzard partagé. Relancez l’analyse.".into());
        }
        registry::recheck_shared(chosen, &current)?;
        scope::recheck(chosen, &source.app, &current)?;
        prior::recheck(chosen, &source.app)?;
        if requires_receipt {
            let removed = REMOVED.lock().unwrap();
            let proof = removed
                .get(&source.app.id)
                .filter(|r| source.receipt.as_ref() == Some(&r.receipt))
                .and_then(|r| r.snapshot.as_ref())
                .ok_or("Analyse expirée. Actualisez les applications.")?;
            if has_links {
                shortcuts::recheck(chosen, &proof.shortcuts, &source.app, &current)?;
            }
            if has_machine {
                machine_key::recheck(chosen, &source.app, proof.machine.as_ref())?;
            }
            for item in chosen.iter().filter(|it| machine_key::data::matches(it)) {
                machine_key::data::recheck(item, &source.app, proof)?;
            }
            if has_tree {
                registry::tree::recheck(chosen, &source.app, &current, proof.user_tree.as_ref())?;
            }
            if has_alias {
                registry::alias::recheck(chosen, &source.app, &current, proof.user_alias.as_ref())?;
            }
            if has_values {
                registry::value::recheck(chosen, &source.app, &current, &proof.values)?;
            }
            if has_residues {
                residue::recheck(chosen, &source.app, &current, proof.residues.as_ref())?;
            }
        }
        if chosen.iter().any(|i| i.reviewed || i.system_bin) {
            let receipts = REMOVED.lock().unwrap();
            let removal = receipts
                .get(&source.app.id)
                .ok_or("Analyse expirée. Actualisez les applications.")?;
            reviewed::recheck(chosen, &removal.app, &current, removal.snapshot.as_ref())?;
        }
    }
    Ok(())
}

// A deliberate cancellation stops this batch without discarding earlier successes.
#[derive(Debug)]
enum ChangeError {
    Cancelled,
    Failed(String),
}
type ChangeResult = Result<(), ChangeError>;

impl From<String> for ChangeError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}
impl From<&str> for ChangeError {
    fn from(message: &str) -> Self {
        Self::Failed(message.to_owned())
    }
}

#[derive(Default, serde::Serialize)]
struct ChangeReport {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    cancelled: bool,
    done: Vec<String>,
    denied: Vec<String>,
    errors: Vec<String>,
}

impl ChangeReport {
    fn interrupted(&self) -> bool {
        self.cancelled || !self.errors.is_empty() || !self.denied.is_empty()
    }

    fn shell_result(&mut self, system: &[&Item], outcome: reviewed::ShellResult) {
        for it in system {
            match outcome.moved(it) {
                Ok(true) => self.done.push(it.id.clone()),
                Ok(false) => self.denied.push(it.id.clone()),
                Err(reason) => self.errors.push(format!("{} · {reason}", it.path)),
            }
        }
        // Keep a batch-level error even if all the source paths disappeared.
        if !self.interrupted() {
            match outcome {
                reviewed::ShellResult::Failed(reason) => self.errors.push(reason),
                reviewed::ShellResult::Interrupted => {
                    self.errors.push("Déplacement annulé.".into())
                }
                reviewed::ShellResult::Complete => {}
            }
        }
    }
}

// Test binaries never open a native file confirmation.
#[cfg(test)]
thread_local! {
    static TEST_FILE_ANSWER: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static TEST_FILE_DIALOG: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

#[tauri::command]
async fn change_files(
    ids: Vec<String>,
    restore: bool,
    purge: Option<bool>,
    selection: Option<bool>,
) -> Res<ChangeReport> {
    let _guard = operation()?;
    let purge = purge.unwrap_or(false);
    if purge && !restore {
        return Err("Action incorrecte.".into());
    }
    let pool = if restore {
        cleanup::saved()?
    } else {
        SCAN.lock().unwrap().clone()
    };
    let ids_len = ids.len();
    let ids: std::collections::HashSet<_> = ids.into_iter().collect();
    if ids.len() != ids_len {
        return Err("Sélection en double.".into());
    }
    let chosen: Vec<_> = pool
        .iter()
        .filter(|x| ids.contains(&x.id) && x.movable && x.category != "Référence système")
        .collect();
    if chosen.is_empty() || chosen.len() != ids.len() {
        return Err("Sélection périmée. Relancez la recherche.".into());
    }
    if restore && (purge || chosen.len() != 1) && chosen.iter().any(|i| safety::legacy(i)) {
        return Err("Restaurez cette ancienne sauvegarde séparément.".into());
    }
    let reviewed = chosen.iter().any(|i| i.reviewed || i.system_bin);
    if (!restore
        && reviewed
        && SCAN_APP
            .lock()
            .unwrap()
            .as_ref()
            .is_none_or(|s| s.receipt.is_none() || s.was_registered))
        || (restore && chosen.iter().any(|i| i.system_bin))
    {
        return Err("Sélection périmée. Relancez la recherche.".into());
    }
    if purge {
        if let Some(reason) = chosen.iter().find_map(|it| cleanup::purge_block(it)) {
            return Err(reason.into());
        }
    }
    let lang = Lang::current();
    // The UI can request different wording, never a different destination.
    let (title, mut msg) = file_dialog(lang, &chosen, restore, purge, selection.unwrap_or(false));
    if !restore
        && pool.iter().any(|folder| {
            folder.movable
                && !ids.contains(&folder.id)
                && chosen.iter().any(|key| {
                    key.name == folder.name
                        && ((machine_key::data::matches(folder) && machine_key::is_machine(key))
                            || (matches!(
                                folder.note.as_str(),
                                "Copie des préférences" | "Cache temporaire vérifié"
                            ) && key.note == "Cache de l’application")
                            || (folder.note == "Copie des préférences"
                                && (key.note == "Préférences de l’application"
                                    || (key.category == "Registre"
                                        && key.path.starts_with("HKCU\\"))))
                            || (folder.note == "Cache local vérifié"
                                && key.note == "Réglages du cache"))
                })
        })
    {
        msg.push_str(lang.text(
            "\n\nAprès ce retrait, Plume ne pourra plus vérifier certains dossiers non cochés.",
            "\n\nAfter removal, Plume will no longer be able to verify some unchecked folders.",
        ));
    }
    #[cfg(test)]
    let confirmed = {
        assert!(std::env::var_os("PLUME_HIVE_CASE").is_some() && !purge && !reviewed);
        assert!(!title.is_empty() && !msg.is_empty());
        TEST_FILE_DIALOG.set(Some((title, msg)));
        TEST_FILE_ANSWER.take().expect("missing isolated response")
    };
    #[cfg(not(test))]
    let confirmed = actions::confirm(lang, &title, &msg);
    let mut report = ChangeReport::default();
    if !confirmed {
        report.cancelled = true;
        return Ok(report);
    }
    if !restore {
        validate_selection(&chosen)?;
    }
    // Fail closed on a denied machine operation before starting the rest of the batch.
    let mut chosen = chosen;
    // Machine data relies on the live product key. Move the folder first,
    // and restore the key first, regardless of UI order.
    while let Some(index) = chosen
        .iter()
        .position(|it| {
            if restore {
                machine_key::is_machine(it)
            } else {
                machine_key::data::matches(it)
            }
        })
        .or_else(|| {
            chosen
                .iter()
                .position(|it| machine_key::is_machine(it) || machine_key::data::matches(it))
        })
    {
        let key = chosen.remove(index);
        if !restore {
            if let Err(e) = validate_selection(&[key]) {
                report.errors.push(e);
                return Ok(report);
            }
        }
        let result = if restore {
            cleanup::restore(key)
        } else {
            cleanup::hold(key)
        };
        match result {
            Ok(()) => {
                if !restore {
                    SCAN.lock().unwrap().retain(|it| it.id != key.id);
                }
                log(
                    &key.name,
                    if restore {
                        "Restauration"
                    } else {
                        "Mise en quarantaine"
                    },
                );
                report.done.push(key.id.clone());
            }
            Err(ChangeError::Cancelled) => {
                report.cancelled = true;
                return Ok(report);
            }
            Err(ChangeError::Failed(e)) => {
                report.errors.push(format!("{} · {e}", key.name));
                return Ok(report);
            }
        }
        if !restore && !chosen.is_empty() {
            if let Err(e) = validate_selection(&chosen) {
                report.errors.push(e);
                return Ok(report);
            }
        }
    }
    let system: Vec<_> = chosen.iter().copied().filter(|it| it.system_bin).collect();
    if !system.is_empty() {
        for &it in &system {
            if let Err(e) = validate_selection(&[it]) {
                report.errors.push(e);
                break;
            }
            match reviewed::recycle(&[it]) {
                Ok(outcome) => report.shell_result(&[it], outcome),
                Err(e) => report.errors.push(e),
            }
            if report.interrupted() {
                break;
            }
        }
        for it in system {
            if report.done.contains(&it.id) {
                log(&it.name, "Corbeille Windows");
            }
        }
        // A Windows permission prompt can stay open for a long time. Validate
        // the remaining selection again before touching the user's profile.
        let remaining: Vec<_> = chosen.iter().copied().filter(|it| !it.system_bin).collect();
        if !report.interrupted() && !remaining.is_empty() {
            if let Err(reason) = validate_selection(&remaining) {
                report.errors.push(reason);
            }
        }
    }
    // A cancelled or partial shell operation stops the rest of the selection.
    if !restore {
        // Move the dependent items before their corroborating settings.
        chosen.sort_by_key(|item| match item.note.as_str() {
            "Cache temporaire vérifié" | "Copie des préférences" => 0,
            _ if registry::alias::is_alias(item) => 1,
            "Réglages du cache" => 3,
            _ => 2,
        });
    }
    for it in chosen.into_iter().filter(|it| !it.system_bin) {
        if report.interrupted() {
            break;
        }
        if !restore {
            if let Err(e) = validate_selection(&[it]) {
                report.errors.push(e);
                break;
            }
        }
        match if purge {
            cleanup::purge(it).map_err(Into::into)
        } else if restore {
            cleanup::restore(it)
        } else {
            cleanup::hold(it)
        } {
            Ok(()) => {
                log(
                    &it.name,
                    if purge {
                        "Suppression définitive"
                    } else if restore {
                        "Restauration"
                    } else {
                        "Mise en quarantaine"
                    },
                );
                report.done.push(it.id.clone());
                #[cfg(test)]
                safety::checkpoint("success");
            }
            Err(ChangeError::Cancelled) => {
                report.cancelled = true;
                break;
            }
            Err(ChangeError::Failed(e)) => report.errors.push(format!("{} · {e}", it.name)),
        }
    }
    if !restore {
        let stale: std::collections::HashSet<_> = report.done.iter().collect();
        SCAN.lock().unwrap().retain(|it| !stale.contains(&it.id));
    }
    Ok(report)
}
#[tauri::command]
async fn history() -> Res<Vec<Value>> {
    let path = data()?.join("activite.jsonl");
    if !path.exists() {
        return Ok(vec![]);
    }
    if !cleanup::plain(&path) {
        return Err("Journal inaccessible.".into());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(text
        .lines()
        .rev()
        .take(500)
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect())
}
#[tauri::command]
async fn startup_list() -> Vec<startup::Entry> {
    startup::list()
}
#[tauri::command]
async fn startup_toggle(id: String, command: String) -> Res<()> {
    let _guard = operation()?;
    let it = startup::list()
        .into_iter()
        .find(|x| x.id == id && x.command == command)
        .ok_or("Actualisez la liste.")?;
    let lang = Lang::current();
    let verb = if it.parked {
        lang.text("Réactiver", "Re-enable")
    } else {
        lang.text("Suspendre", "Disable")
    };
    let question = match lang {
        Lang::Fr => format!(
            "{verb} « {} » à l’ouverture de session ?\n\n{}",
            it.name, it.command
        ),
        Lang::En => format!("{verb} “{}” at sign-in?\n\n{}", it.name, it.command),
    };
    if !actions::confirm(
        lang,
        lang.text("Plume · Démarrage", "Plume · Startup"),
        &question,
    ) {
        return Err("Opération annulée.".into());
    }
    startup::toggle(&it)?;
    log(
        &it.name,
        if it.parked {
            "Démarrage réactivé"
        } else {
            "Démarrage suspendu"
        },
    );
    Ok(())
}
#[tauri::command]
fn diagnostic_mode() -> bool {
    diagnostic()
}
fn diagnostic() -> bool {
    std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--diagnostic")
}
#[tauri::command]
fn rendered(app: tauri::AppHandle, rows: usize, complete: bool) {
    if diagnostic() {
        app.exit(if rows == 0 {
            3
        } else if !complete {
            4
        } else {
            0
        });
    }
}
fn main() {
    #[cfg(not(test))]
    machine_key::dispatch();
    use tauri::Manager;
    updates::remember_executable();
    tauri::Builder::default()
        .on_window_event(|_, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if updates::swapping() {
                    api.prevent_close();
                }
            }
        })
        .setup(|app| {
            if diagnostic() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(32));
                    handle.exit(5);
                });
            } else if let Some(window) = app.get_webview_window("main") {
                confirmation::set_owner(window.hwnd()?.0);
                // Keep the bottom action bar above the taskbar on small
                // displays. Both measurements use physical pixels.
                if let (Ok(Some(monitor)), Ok(size)) =
                    (window.current_monitor(), window.outer_size())
                {
                    let area = monitor.work_area().size;
                    if size.width > area.width || size.height > area.height {
                        let _ = window.maximize();
                    }
                }
                window.show()?
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            rendered,
            confirmation::set_dialog_theme,
            i18n::set_language,
            updates::check_update,
            updates::install_update,
            cancel_scan,
            diagnostic_mode,
            maintenance::checkpoint,
            maintenance::repair,
            maintenance::inspect_install,
            manual::pick_target,
            maintenance::export_application,
            maintenance::startup_files,
            inventory_list,
            app_icons::app_icons,
            icons,
            reports::export_list,
            tracking::watch_state,
            tracking::watch_start,
            tracking::watch_finish,
            tracking::watch_verify,
            tracking::watch_cancel,
            tool,
            battlenet::open_battle_net,
            battlenet::check_battle_net_game,
            ubisoft::show_ubisoft_saves,
            check_external_removal,
            open_app,
            identify,
            uninstall,
            recheck_uninstall,
            recent_removals,
            scan,
            reveal,
            backup_key,
            vault,
            change_files,
            history,
            startup_list,
            startup_toggle
        ])
        .run(tauri::generate_context!())
        .expect("Démarrage de Plume impossible");
}

#[cfg(test)]
mod removal_tests {
    use super::*;
    use inventory::Outcome::{Completed, RestartRequested};

    fn example(index: usize) -> App {
        App {
            id: format!("HKCU:fixture-{index}"),
            name: format!("Demo {index}"),
            kind: "EXE".into(),
            ..App::default()
        }
    }

    #[test]
    fn preview_requires_a_current_registration_and_cannot_use_another_source() {
        let app = example(1);
        let id = Some(app.id.as_str());
        for level in ["standard", "deep"] {
            assert!(validate_preview(id, level, None, None, None, None).is_ok());
        }
        for (key, mode, receipt, query, source, target) in [
            (None, "deep", None, None, None, None),
            (Some(" "), "deep", None, None, None, None),
            (id, "force", None, None, None, None),
            (id, "standard", Some("token"), None, None, None),
            (id, "deep", None, Some("name"), None, None),
            (id, "deep", None, None, Some("recent"), None),
            (id, "deep", None, None, None, Some("pick")),
        ] {
            assert!(validate_preview(key, mode, receipt, query, source, target).is_err());
        }
        assert!(candidate_from(&app, std::slice::from_ref(&app)).is_ok());
        assert!(candidate_from(&app, &[]).is_err());
        let changed = App {
            version: "new".into(),
            ..app.clone()
        };
        assert!(candidate_from(&app, &[changed]).is_err());
    }

    #[test]
    fn preview_never_promotes_or_moves_rows_and_preserves_notes() {
        let mut rows = [
            "Dossier",
            "Programme local",
            "Registre",
            "Référence système",
        ]
        .into_iter()
        .map(|category| Item {
            id: category.into(),
            category: category.into(),
            name: String::new(),
            path: String::new(),
            bytes: 42,
            partial: false,
            movable: category != "Référence système",
            modified: 0,
            note: format!("Note · {category}"),
            date: String::new(),
            digest: String::new(),
            reviewed: false,
            system_bin: false,
            safety: None,
        })
        .collect::<Vec<_>>();
        let expected = rows.clone();
        protect_preview(&mut rows);
        for (mut before, after) in expected.into_iter().zip(rows) {
            before.movable = false;
            assert_eq!(after, before);
        }
    }

    #[test]
    fn only_a_completed_and_verified_removal_issues_a_receipt() {
        let mut removed = HashMap::new();
        let app = example(1);
        for (status, gone) in [
            (Completed, false),
            (RestartRequested, false),
            (RestartRequested, true),
        ] {
            assert!(record_removal(&mut removed, &app, None, status, gone).is_none());
            assert!(recent_from(&removed).is_empty());
        }
        let token = record_removal(&mut removed, &app, None, Completed, true).unwrap();
        let rows = serde_json::to_value(recent_from(&removed)).unwrap();
        assert_eq!(rows, json!([{"app": app, "receipt": token}]));
        assert_eq!(recent_from(&removed)[0].receipt, token);
        removed.remove(&app.id);
        assert!(recent_from(&removed).is_empty());
    }

    #[test]
    fn recent_list_is_newest_first_and_does_not_invalidate_larger_batches() {
        let mut removed = HashMap::new();
        for i in 0..22 {
            let app = example(i);
            removed.insert(
                app.id.clone(),
                Removal {
                    app,
                    receipt: format!("{i}-42"),
                    snapshot: None,
                },
            );
        }
        let rows = recent_from(&removed);
        assert_eq!(rows.len(), 20);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.app.id, example(21 - index).id);
            assert_eq!(row.receipt, removed[&row.app.id].receipt);
        }
        assert_eq!(removed.len(), 22);
        removed.remove(&example(21).id);
        removed.get_mut(&example(20).id).unwrap().receipt.clear();
        assert_eq!(recent_from(&removed)[0].app.id, example(19).id);
    }

    #[test]
    fn scan_history_requires_a_current_receipt_and_only_reports_totals() {
        let mut removed = HashMap::new();
        let app = example(2);
        let receipt = record_removal(&mut removed, &app, None, Completed, true);
        let mut source = ScanOrigin {
            app,
            was_registered: false,
            receipt,
        };
        for (mode, count, partial, label) in [
            ("standard", 1, false, "Analyse ciblée · 1 résultat"),
            (
                "deep",
                0,
                true,
                "Analyse approfondie · 0 résultat · Partielle",
            ),
            ("force", 2, false, "Retrait manuel · 2 résultats"),
        ] {
            assert_eq!(
                removal_scan_action(&removed, &source, mode, count, partial).as_deref(),
                Some(label)
            );
        }
        assert!(removal_scan_action(&HashMap::new(), &source, "deep", 1, false).is_none());
        for invalid in [None, Some("expired".to_owned())] {
            source.receipt = invalid;
            assert!(removal_scan_action(&removed, &source, "deep", 1, false).is_none());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{file_dialog, quarantine_notice, uninstall_question, Lang};

    #[test]
    fn uninstall_prompt_keeps_application_names_paths_and_arguments() {
        let command = r"C:\Dossier\Éditeur.exe";
        let prompt = uninstall_question(
            Lang::En,
            "Registre",
            "Récents Office",
            command,
            "/Démarrage",
        );
        assert!(prompt.starts_with("Uninstall “Registre”?"));
        assert!(prompt.contains("shared with Récents Office"));
        assert!(prompt.contains(&format!("{command} /Démarrage")));
        assert!(prompt.contains("cannot restore data"));
        let french = uninstall_question(Lang::Fr, "Example", "", command, "");
        assert!(french.starts_with("Désinstaller « Example » ?"));
        assert!(!french.contains("partagé"));
    }

    #[test]
    fn selection_dialog_separates_recovery_methods() {
        let fixture = crate::isolated::fixture_dir().join("Cargo.toml");
        let mut folder = super::cleanup::inspect(fixture, "Dossier", "", true).unwrap();
        folder.path = r"C:\PlumeLab\Local\Aster Reader".into();
        let mut windows = folder.clone();
        windows.path = r"C:\PlumeLab\Apps64\Aster Reader".into();
        windows.system_bin = true;
        windows.reviewed = true;
        let mut key = folder.clone();
        key.category = "Registre".into();
        key.path = r"HKCU\Software\Pollen Labs\Aster Reader".into();
        for lang in [Lang::Fr, Lang::En] {
            let action = lang.text("Supprimer la sélection", "Remove selected");
            let restore = lang.text("Restaurer", "Restore");
            let bin = lang.text("Corbeille Windows", "Windows Recycle Bin");
            let warning = lang.text("suppression définitive", "permanently");
            let (title, mixed) = file_dialog(lang, &[&folder, &windows, &key], false, false, true);
            assert!(title.contains(action));
            assert!(mixed.contains(warning) && mixed.contains(bin));
            let (shell, local) = mixed.split_once(restore).unwrap();
            assert!(shell.contains(&windows.path) && !shell.contains(&folder.path));
            assert!(local.contains(&folder.path) && local.contains(&key.path));
            assert!(!local.contains(&windows.path));
            assert!(local.contains(lang.text("renommées", "renamed")));
            assert!(local.contains(lang.text("réglages", "settings")));
            let (_, only_windows) = file_dialog(lang, &[&windows], false, false, true);
            assert!(only_windows.contains(warning) && !only_windows.contains(restore));
            let (_, local) = file_dialog(lang, &[&folder], false, false, true);
            assert!(local.contains(restore) && !local.contains(bin));
            for text in [&title, &mixed, &only_windows, &local] {
                assert!(!text.to_lowercase().contains("quarant"));
            }
            // A presentation flag must not change restore or permanent-removal warnings.
            for purge in [false, true] {
                assert_eq!(
                    file_dialog(lang, &[&folder], true, purge, true),
                    file_dialog(lang, &[&folder], true, purge, false)
                );
            }
        }
    }

    #[test]
    fn quarantine_warnings_match_the_selection() {
        use super::cleanup;
        let fixture = crate::isolated::fixture_dir().join("Cargo.toml");
        let mut item = cleanup::inspect(fixture, "Programme local", "", true).unwrap();
        assert!(quarantine_notice(Lang::Fr, &[&item], false, false).contains("démarrer"));
        assert!(quarantine_notice(Lang::Fr, &[&item], true, false).contains("SHA-256"));
        assert!(quarantine_notice(Lang::Fr, &[&item], true, true).contains("définitive"));
        assert!(quarantine_notice(Lang::En, &[&item], false, false).contains("no longer start"));
        assert!(quarantine_notice(Lang::En, &[&item], true, false).contains("no SHA-256"));
        assert!(quarantine_notice(Lang::En, &[&item], true, true).contains("permanently"));
        item.category = "Récents Office".into();
        let recent = quarantine_notice(Lang::Fr, &[&item], false, false);
        assert!(recent.contains("raccourcis") && !recent.contains("réglages"));
        assert!(quarantine_notice(Lang::En, &[&item], false, false).contains("Only shortcuts"));
        item.category = "Registre".into();
        item.path = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Example".into();
        let orphan = quarantine_notice(Lang::Fr, &[&item], false, false);
        assert!(orphan.contains("masquées") && !orphan.contains("renommées"));
        assert!(quarantine_notice(Lang::En, &[&item], false, false).contains("hidden"));
        item.path = r"HKCU\Software\Example".into();
        let key = quarantine_notice(Lang::Fr, &[&item], false, false);
        assert!(key.contains("renommées") && !key.contains("masquées"));
        let (title, msg) = file_dialog(Lang::En, &[&item], false, false, false);
        assert!(title.ends_with("1 item") && msg.contains("renamed") && msg.ends_with(&item.path));
        let (title, msg) = file_dialog(Lang::En, &[&item; 7], true, false, false);
        assert!(title.ends_with("7 items") && msg.ends_with("and 1 more"));
        assert_eq!(msg.matches(&item.path).count(), 6);
        let (title, msg) = file_dialog(Lang::En, &[&item; 7], true, true, false);
        assert!(title.contains("Delete permanently"));
        assert_eq!(msg.matches(&item.path).count(), 7);
        assert!(file_dialog(Lang::Fr, &[&item; 8], true, false, false)
            .1
            .ends_with("et 2 autres"));
    }
    #[test]
    #[ignore = "Reads installed apps, startup items and temporary files on a live Windows profile"]
    fn live_readonly() {
        let mut apps = crate::inventory::desktop();
        crate::shared::annotate(&mut apps);
        for item in &apps {
            assert!(item.shared == crate::shared::peers(item, &apps));
        }
        let mut inspected = 0;
        for item in apps
            .iter()
            .filter(|a| crate::inventory::ReferenceTarget::identify(a).is_some())
            .take(3)
        {
            let mut rows = vec![];
            crate::references::extend(&mut rows, item);
            assert!(rows
                .iter()
                .all(|r| !r.movable && r.category == "Valeur de registre"));
            inspected += 1;
        }
        println!(
            "Shared={} read-only reference scans={inspected}",
            apps.iter().filter(|a| !a.shared.is_empty()).count()
        );
        let count = apps.iter().filter_map(crate::app_icons::app_icon).count();
        let store = crate::inventory::store().expect("Windows Store");
        let store_icons = store.iter().filter_map(crate::app_icons::app_icon).count();
        println!("Store icons={store_icons}");
        let starts = crate::startup::list();
        let temps = crate::cleanup::temps(7, None).unwrap();
        println!(
            "Inventory={} icons={} store={} startup={} temps={}",
            apps.len(),
            count,
            store.len(),
            starts.len(),
            temps.len()
        );
        assert!(!apps.is_empty());
    }
}
