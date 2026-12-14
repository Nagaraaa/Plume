use crate::{inventory::roots, Res};
use serde::Serialize;
use winreg::{enums::*, RegKey};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const PARKED: &str = r"Software\Plume\Suspended";
#[derive(Serialize, Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub scope: String,
    pub parked: bool,
    pub writable: bool,
    pub blocked: bool,
}
pub fn list() -> Vec<Entry> {
    let mut result = vec![];
    for (root, view, tag, scope) in roots() {
        for parked in [false, true] {
            if tag != "HKCU" && parked {
                continue;
            }
            let base = RegKey::predef(root);
            let Ok(key) =
                base.open_subkey_with_flags(if parked { PARKED } else { RUN }, KEY_READ | view)
            else {
                continue;
            };
            let approved = base
                .open_subkey_with_flags(
                    if tag == "HKLM32" {
                        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32"
                    } else {
                        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
                    },
                    KEY_READ | KEY_WOW64_64KEY,
                )
                .ok();
            for (name, raw) in key.enum_values().flatten() {
                if name.is_empty() || !matches!(raw.vtype, REG_SZ | REG_EXPAND_SZ) {
                    continue;
                }
                let Ok(command) = key.get_value::<String, _>(&name) else {
                    continue;
                };
                let blocked = approved
                    .as_ref()
                    .and_then(|k| k.get_raw_value(&name).ok())
                    .is_some_and(|v| matches!(v.bytes.first(), Some(3 | 7)));
                result.push(Entry {
                    id: format!("{tag}:{parked}:{name}"),
                    name,
                    command,
                    scope: scope.into(),
                    parked,
                    writable: tag == "HKCU" && !blocked,
                    blocked,
                });
            }
        }
    }
    result.sort_by_key(|x| x.name.to_lowercase());
    result
}
pub fn toggle(it: &Entry) -> Res<()> {
    if !it.writable {
        return Err("Utilisez les paramètres de démarrage de Windows.".into());
    }
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let (from, to) = if it.parked {
        (PARKED, RUN)
    } else {
        (RUN, PARKED)
    };
    let src = root
        .open_subkey_with_flags(from, KEY_READ | KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    let (dst, _) = root.create_subkey(to).map_err(|e| e.to_string())?;
    let val = src.get_raw_value(&it.name).map_err(|e| e.to_string())?;
    if src.get_value::<String, _>(&it.name).ok().as_ref() != Some(&it.command)
        || !matches!(dst.get_raw_value(&it.name),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
    {
        return Err("Entrée modifiée ou déjà présente. Actualisez la liste.".into());
    }
    dst.set_raw_value(&it.name, &val)
        .map_err(|e| e.to_string())?;
    let ok = [&src, &dst].iter().all(|k| {
        k.get_raw_value(&it.name)
            .is_ok_and(|r| r.bytes == val.bytes && r.vtype == val.vtype)
    });
    if !ok {
        return Err("La copie n’a pas pu être vérifiée. L’original a été conservé.".into());
    }
    src.delete_value(&it.name).map_err(|e| e.to_string())
}
