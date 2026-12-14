use crate::{actions, app, cleanup, inventory, log, native, operation, Res};
use serde_json::{json, Value};
use std::path::Path;

#[tauri::command]
pub async fn checkpoint() -> Res<()> {
    let _guard = operation()?;
    if !actions::confirm("Créer un point de restauration ?", "Windows demandera une autorisation administrateur. La protection du système doit être active. Un point récent peut empêcher la création."){return Err("Création annulée.".into())}
    native::checkpoint()?;
    log("Windows", "Point de restauration vérifié");
    Ok(())
}

#[tauri::command]
pub async fn repair(id: String) -> Res<String> {
    let _guard = operation()?;
    let item = app(&id)?;
    let fresh = inventory::desktop()
        .into_iter()
        .find(|x| {
            x.id == id && x.repairable && x.uninstall == item.uninstall && x.name == item.name
        })
        .ok_or("Réparation non disponible.")?;
    let (path, args) = inventory::parse(&fresh.uninstall)?;
    let msi = native::system().join("msiexec.exe");
    if Path::new(&path) != msi {
        return Err("Produit MSI attendu.".into());
    }
    let code = args
        .strip_prefix("/x ")
        .and_then(|a| a.strip_suffix(" /norestart"))
        .ok_or("Identifiant de produit absent.")?;
    if !actions::confirm("Réparation Windows Installer",&format!("Réparer « {} » ?\nWindows peut réinstaller des fichiers ou demander le support d’installation.\n\n{code}",fresh.name)){return Err("Réparation annulée.".into())}
    let status = native::shell(&path, &format!("/fomus {code} /norestart"), true)?;
    let result = match status {
        0 => "Réparation terminée.",
        3010 => "Réparation terminée. Redémarrage demandé.",
        1602 => return Err("Annulation.".into()),
        _ => return Err(format!("Windows Installer · erreur {status}")),
    };
    log(&item.name, result);
    Ok(result.into())
}
#[tauri::command]
pub async fn inspect_install(id: String) -> Res<Value> {
    let a = app(&id)?;
    let dir = a.folder().ok_or("Dossier d’installation introuvable.")?;
    if !cleanup::plain(dir)
        || dir.components().count() < 3
        || dir.starts_with(cleanup::envpath("WINDIR"))
    {
        return Err("Emplacement commun ou non accessible.".into());
    }
    let (bytes, partial, _) = cleanup::measure(dir);
    Ok(json!({"bytes":bytes,"partial":partial}))
}
#[tauri::command]
pub async fn pick_folder() -> Res<Option<String>> {
    let Some(dir) = rfd::FileDialog::new()
        .set_title("Utiliser le nom du dossier")
        .pick_folder()
    else {
        return Ok(None);
    };
    let name = dir
        .file_name()
        .and_then(|p| p.to_str())
        .filter(|s| cleanup::allowed_name(s))
        .ok_or("Sélectionnez le dossier précis d’une application.")?;
    Ok(Some(name.to_string()))
}
#[tauri::command]
pub async fn export_application(id: String) -> Res<String> {
    let a = app(&id)?;
    if a.key.is_empty() {
        return Err("Aucune clé enregistrée.".into());
    }
    cleanup::export_key(&cleanup::Item {
        id: String::new(),
        name: a.name,
        path: a.key,
        category: "Registre".into(),
        bytes: 0,
        partial: false,
        movable: false,
        modified: 0,
        note: String::new(),
        date: String::new(),
        digest: String::new(),
    })
}

#[tauri::command]
pub async fn startup_files() -> Vec<Value> {
    let mut list = vec![];
    for (base, scope) in [
        (cleanup::envpath("APPDATA"), "Session"),
        (cleanup::envpath("PROGRAMDATA"), "PC"),
    ] {
        let dir = base.join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        if !cleanup::plain(&dir) {
            continue;
        }
        if let Ok(files) = std::fs::read_dir(dir) {
            for e in files.flatten() {
                let p = e.path();
                if !cleanup::plain(&p)
                    || !p.is_file()
                    || e.file_name().eq_ignore_ascii_case("desktop.ini")
                {
                    continue;
                }
                list.push(json!({"name":p.file_name().unwrap_or_default().to_string_lossy(),"path":p,"scope":scope}))
            }
        }
    }
    list
}
