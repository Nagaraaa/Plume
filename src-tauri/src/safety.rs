//! Evidence kept with a recovery entry. Never trust a selection supplied by the UI.
use crate::{cleanup::Item, inventory::App, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Proof {
    pub hash: String,
    pub owner: String,
    pub registration: String,
    pub owned: Option<PathBuf>,
    pub link: Option<PathBuf>,
    pub bulk: bool,
}

fn registration(id: &str) -> String {
    crate::residue::hex(&Sha256::digest(id.to_lowercase().as_bytes()))
}

fn file(it: &Item) -> bool {
    it.category != "Registre"
        && it.category != crate::shortcuts::CATEGORY
        && !it.system_bin
        && !crate::machine_key::data::matches(it)
}

pub fn hash(it: &Item) -> Option<&str> {
    it.safety
        .as_ref()
        .map(|p| p.hash.as_str())
        .filter(|s| !s.is_empty())
}

pub fn legacy(it: &Item) -> bool {
    it.safety.is_none()
        && (crate::residue::older_product(it).is_some()
            || (file(it) && it.digest.is_empty())
            || (it.category == "Registre"
                && it.digest.is_empty()
                && crate::registry::orphan_leaf(&it.path).is_none())
            || crate::registry::value::matches(it))
}

pub fn seal_file(it: &mut Item) -> Res<()> {
    if file(it) && hash(it).is_none() {
        let path = Path::new(&it.path);
        let hash = crate::fingerprint::seal(path, path)?;
        it.safety.get_or_insert_default().hash = hash;
    }
    Ok(())
}

pub fn prepare(it: &mut Item, removed: Option<&App>) {
    if !it.movable
        || it.partial
        || it.system_bin
        || crate::machine_key::is_machine(it)
        || crate::machine_key::data::matches(it)
    {
        return;
    }
    if seal_file(it).is_err() {
        it.movable = false;
        it.note = "Contenu impossible à vérifier".into();
        return;
    }
    if let Some(app) = removed {
        let cache = crate::residue::verified(it)
            && hash(it).is_some()
            && matches!(
                it.note.as_str(),
                "Cache de l’application" | "Cache de miniatures"
            );
        let p = it.safety.get_or_insert_default();
        p.owner = app.name.clone();
        p.registration = registration(&app.id);
        p.bulk = cache;
    }
}

// Re-read ownership even when the path or registry slot itself is still empty.
pub fn check(it: &Item) -> Res<()> {
    const CHANGED: &str = "Application réinstallée ou partagée. Élément conservé.";
    let previous;
    let p = if let Some(proof) = &it.safety {
        proof
    } else if let Some((id, owner)) = crate::residue::older_product(it) {
        previous = Proof {
            registration: registration(id),
            owner: owner.to_owned(),
            ..Proof::default()
        };
        &previous
    } else {
        return Ok(());
    };
    if p.owner.is_empty() && p.registration.is_empty() && p.owned.is_none() {
        return Ok(());
    }
    if p.owner.is_empty() || p.registration.len() != 64 {
        return Err(CHANGED.into());
    }
    if it.category == "Registre" || crate::residue::verified(it) || it.category == "Dossier" {
        // Hidden entries do not appear in the application list. A newly
        // present registration still invalidates the original ownership.
        use winreg::{enums::KEY_ENUMERATE_SUB_KEYS, RegKey};
        for (root, view, tag, _) in crate::inventory::roots() {
            let catalog = match RegKey::predef(root).open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                KEY_ENUMERATE_SUB_KEYS | view,
            ) {
                Ok(k) => k,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err(CHANGED.into()),
            };
            for entry in catalog.enum_keys() {
                if registration(&format!("{tag}:{}", entry.map_err(|_| CHANGED)?)) == p.registration
                {
                    return Err(CHANGED.into());
                }
            }
        }
    }
    let current = crate::inventory::desktop();
    if current.iter().any(|a| {
        registration(&a.id) == p.registration
            || crate::scope::edition_conflict(&a.name, |n| {
                crate::cleanup::same_windows_name(n, &p.owner) != Some(false)
            })
    }) {
        return Err(CHANGED.into());
    }
    let mut row = it.clone();
    crate::scope::protect_shared(
        std::slice::from_mut(&mut row),
        &current.iter().collect::<Vec<_>>(),
    );
    if !row.movable {
        return Err(CHANGED.into());
    }
    if crate::registry::value::matches(it) {
        let exe = p.owned.as_deref().ok_or(CHANGED)?;
        let app = App {
            name: p.owner.clone(),
            ..Default::default()
        };
        if !crate::registry::value::owned_absent(exe)
            || !crate::shortcuts::exclusive_install(&app, exe, &current)
            || p.link
                .as_ref()
                .is_some_and(|x| !crate::shortcuts::executable_absent(x))
        {
            return Err(CHANGED.into());
        }
    }
    Ok(())
}

#[cfg(test)]
type Hook = (&'static str, Box<dyn FnOnce()>);
#[cfg(test)]
thread_local! {pub static HOOK:std::cell::RefCell<Option<Hook>>=const{std::cell::RefCell::new(None)};}
#[cfg(test)]
pub fn checkpoint(stage: &str) {
    if HOOK.with_borrow(|h| h.as_ref().is_some_and(|(key, _)| *key == stage)) {
        let (_, action) = HOOK.take().unwrap();
        action();
    }
}
