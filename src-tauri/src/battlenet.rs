//! The launcher and individual games have different install folders but can
//! register the same uninstaller. Guidance never grants permission to clean.
use crate::{
    cleanup::{self, Item},
    inventory::{self, App},
};
use std::path::Path;

const LAUNCHER: &str = "Battle.net";
const AGENT: &str = r"Battle.net\Agent\Blizzard Uninstaller.exe";
const HELPER: &str = r"Battle.net_components\battlenet_helpersvc";
const SHARED: &str = "Désinstalleur partagé avec un autre programme Blizzard";
const SERVICE: &str = "Service de mise à jour de Battle.net";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Product {
    Launcher,
    Wow,
    ClassicEra,
}

// These are the machine registrations and product IDs observed in the agent.
// A game sharing a folder, a publisher or even the same EXE is not enough.
pub(crate) fn product(app: &App) -> Option<Product> {
    if !matches!(app.id.split_once(':'), Some(("HKLM" | "HKLM32", _))) {
        return None;
    }
    let (kind, uid) = match app.name.as_str() {
        LAUNCHER => (Product::Launcher, "--uid=battle.net"),
        "World of Warcraft" => (Product::Wow, "--uid=wow"),
        "World of Warcraft Classic Era" => (Product::ClassicEra, "--uid=wow_classic_era"),
        _ => return None,
    };
    // Unlike plan(), parse also works when the agent itself has gone missing.
    let args = agent_args(app, &cleanup::envpath("PROGRAMDATA"))?;
    let display = format!(r#" --displayname="{}""#, app.name);
    let mut args = args
        .strip_suffix(&display)
        .unwrap_or(&args)
        .split_ascii_whitespace();
    let first = args.next()?;
    let id = if first
        .strip_prefix("--lang=")
        .is_some_and(|s| s.len() == 4 && s.bytes().all(|c| c.is_ascii_alphabetic()))
    {
        args.next()?
    } else {
        first
    };
    (id.eq_ignore_ascii_case(uid) && args.next().is_none()).then_some(kind)
}

fn game(app: &App) -> bool {
    matches!(product(app), Some(Product::Wow | Product::ClassicEra))
}

#[tauri::command]
pub(crate) async fn open_battle_net(id: String) -> crate::Res<()> {
    let _guard = crate::operation()?;
    let apps = inventory::desktop();
    let selected = crate::candidate_from(&crate::app(&id)?, &apps)?;
    let launcher = lookup(LAUNCHER, &apps)
        .filter(|a| product(a) == Some(Product::Launcher) && game(&selected))
        .ok_or("Impossible de vérifier Battle.net.")?;
    crate::native::open_battle_net(Path::new(&launcher.location))
}

// The user, not Plume, initiated removal in the launcher. Only probe the
// original Windows key. Never create a pending uninstall or a cleanup receipt.
#[tauri::command]
pub(crate) async fn check_battle_net_game(id: String) -> crate::Res<bool> {
    let _guard = crate::operation()?;
    let selected = crate::app(&id)?;
    if !game(&selected) {
        return Err("Impossible de vérifier le jeu.".into());
    }
    inventory::recheck_removed(&selected)
}

fn uses_agent(app: &App, common: &Path) -> bool {
    agent_args(app, common).is_some()
}

fn agent_args(app: &App, common: &Path) -> Option<String> {
    if app.kind != "EXE"
        || app.id.is_empty()
        || !app
            .publisher
            .trim()
            .eq_ignore_ascii_case("Blizzard Entertainment")
        || !crate::fingerprint::valid_path(common)
    {
        return None;
    }
    let (path, args) = inventory::parse(&app.uninstall).ok()?;
    common
        .join(AGENT)
        .to_str()?
        .eq_ignore_ascii_case(&path)
        .then_some(args)
}

fn launcher_name(name: &str) -> bool {
    [LAUNCHER, "Battle net", "Battlenet"]
        .iter()
        .any(|alias| alias.eq_ignore_ascii_case(name.trim()))
}

// Only borrow metadata for a read-only search. A collision, a different
// publisher, or a command pointing to a game must not resolve the typed name.
pub(crate) fn lookup<'a>(name: &str, apps: &'a [App]) -> Option<&'a App> {
    if !launcher_name(name) {
        return None;
    }
    let mut matches = apps.iter().filter(|a| launcher_name(&a.name));
    let a = matches.next()?;
    if matches.next().is_some()
        || !a.name.eq_ignore_ascii_case(LAUNCHER)
        || a.protected
        || a.missing
        || !uses_agent(a, &cleanup::envpath("PROGRAMDATA"))
    {
        return None;
    }
    let (_, args) = a.plan().ok()?;
    let mut uid = false;
    for arg in args.split_ascii_whitespace() {
        if arg.eq_ignore_ascii_case("--uid=battle.net") && !uid {
            uid = true;
        } else if !arg.eq_ignore_ascii_case(r#"--displayname="Battle.net""#)
            && !arg.eq_ignore_ascii_case("--displayname=Battle.net")
            && !arg
                .strip_prefix("--lang=")
                .is_some_and(|s| s.len() == 4 && s.bytes().all(|c| c.is_ascii_alphabetic()))
        {
            return None;
        }
    }
    uid.then_some(a)
}

pub(crate) fn shared_agent(source: &App, apps: &[App]) -> bool {
    if !source.name.eq_ignore_ascii_case(LAUNCHER) {
        return false;
    }
    let common = cleanup::envpath("PROGRAMDATA");
    // A folder selected manually has no uninstaller. It still cannot remove
    // data while a game points to the common agent.
    (source.id.is_empty() || uses_agent(source, &common))
        && apps
            .iter()
            .any(|a| a.id != source.id && !launcher_name(&a.name) && uses_agent(a, &common))
}

pub(crate) fn protect(out: &mut Vec<Item>, source: &App, apps: &[App]) {
    if !source.name.eq_ignore_ascii_case(LAUNCHER) {
        return;
    }
    let common = cleanup::envpath("PROGRAMDATA");
    if shared_agent(source, apps) {
        let agent_dir = common.join(LAUNCHER);
        for item in out.iter_mut() {
            if agent_dir
                .to_str()
                .is_some_and(|p| p.eq_ignore_ascii_case(&item.path))
            {
                item.movable = false;
                item.note = SHARED.into();
            } else if item.movable {
                item.movable = false;
                item.note = "Autre application inscrite · lecture seule".into();
            }
        }
    }
    if !uses_agent(source, &common) {
        return;
    }
    // Unlike a prefix match on "*_components", this does not list the
    // vendor root, siblings or backups. Never run or parse the helper.
    let folder = common.join(HELPER);
    let helper = folder.join("AgentHelper.exe");
    if !crate::cancelled()
        && cleanup::local_directory(&folder)
        && cleanup::plain(&helper)
        && helper.is_file()
        && !out.iter().any(|i| {
            folder
                .to_str()
                .is_some_and(|p| p.eq_ignore_ascii_case(&i.path))
        })
    {
        if let Some(item) = cleanup::inspect(folder, "Emplacement", SERVICE, false) {
            out.push(item);
        }
    }
}
