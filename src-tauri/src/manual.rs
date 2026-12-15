//! Only the native file chooser can supply a path. A scan can reuse its opaque token.
use crate::{cleanup, inventory::App, native, scope, stamp, Res};
use serde::Serialize;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
};

static LAST: Mutex<Option<Selection>> = Mutex::new(None);

#[derive(Clone, Serialize)]
pub struct Choice {
    name: String,
    path: String,
    token: String,
}

struct Selection {
    choice: Choice,
    executable: bool,
    created: u64,
    modified: u64,
    size: u64,
}

fn location(path: &Path, executable: bool) -> Res<&Path> {
    let bad = "Choisissez un dossier d’application local ou un fichier .exe.";
    if !native::local(path) || !cleanup::plain(path) || path.components().count() < 3 {
        return Err(bad.into());
    }
    let dir = if executable {
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Err(bad.into());
        }
        path.parent().ok_or(bad)?
    } else {
        path
    };
    let folder = dir.to_string_lossy().to_lowercase();
    // Never use a drive root, an entire account or the home of a shared installer.
    if dir.components().count() < 4
        || [
            "downloads",
            "music",
            "pictures",
            "videos",
            "onedrive",
            "bin",
            "program files (x86)",
            "bureau",
            "téléchargements",
            "images",
            "vidéos",
            "musique",
        ]
        .contains(
            &dir.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .as_str(),
        )
    {
        return Err("Choisissez le dossier propre à l’application.".into());
    }
    let win = cleanup::envpath("WINDIR");
    if !dir.is_dir()
        || !dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(cleanup::allowed_name)
        || (!win.as_os_str().is_empty()
            && Path::new(&folder).starts_with(win.to_string_lossy().to_lowercase()))
        || [
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "PROGRAMDATA",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "TEMP",
            "PUBLIC",
        ]
        .iter()
        .any(|k| cleanup::envpath(k).to_string_lossy().to_lowercase() == folder)
    {
        return Err("Choisissez le dossier propre à l’application.".into());
    }
    Ok(dir)
}

impl Selection {
    fn new(path: PathBuf, executable: bool) -> Res<Self> {
        let dir = location(&path, executable)?;
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Nom illisible.")?
            .to_owned();
        let m = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        let choice = Choice {
            name,
            path: path.to_str().ok_or("Chemin illisible.")?.into(),
            token: stamp(),
        };
        Ok(Self {
            choice,
            executable,
            created: m.creation_time(),
            modified: m.last_write_time(),
            size: m.len(),
        })
    }
    fn resolve(&self, token: &str, name: &str) -> Res<App> {
        let changed = "Sélection modifiée. Choisissez à nouveau le fichier ou le dossier.";
        if self.choice.token != token || self.choice.name != name {
            return Err(changed.into());
        }
        let path = Path::new(&self.choice.path);
        let dir = location(path, self.executable)?;
        let m = fs::symlink_metadata(path).map_err(|_| changed)?;
        if m.creation_time() != self.created
            || self.executable && (m.last_write_time() != self.modified || m.len() != self.size)
        {
            return Err(changed.into());
        }
        Ok(App {
            name: name.to_owned(),
            kind: "EXE".into(),
            location: dir.display().to_string(),
            icon: if self.executable {
                self.choice.path.clone()
            } else {
                String::new()
            },
            ..App::default()
        })
    }
}

#[tauri::command]
pub async fn pick_target(executable: bool) -> Res<Option<Choice>> {
    let lang = crate::i18n::Lang::current();
    let picker = rfd::FileDialog::new();
    let picked = if executable {
        picker
            .set_title(lang.text("Choisir le programme", "Select the program"))
            .add_filter(lang.text("Programme Windows", "Windows program"), &["exe"])
            .pick_file()
    } else {
        picker
            .set_title(lang.text(
                "Choisir le dossier de l’application",
                "Select the application folder",
            ))
            .pick_folder()
    };
    let Some(path) = picked else { return Ok(None) };
    let selection = Selection::new(path, executable)?;
    let choice = selection.choice.clone();
    *LAST.lock().unwrap() = Some(selection);
    Ok(Some(choice))
}

pub fn resolve(token: &str, name: &str) -> Res<App> {
    LAST.lock()
        .unwrap()
        .as_ref()
        .ok_or("Sélection expirée.")?
        .resolve(token, name)
}

#[cfg(test)]
pub(crate) fn fixture_token(dir: PathBuf) -> String {
    let selection = Selection::new(dir, false).unwrap();
    let token = selection.choice.token.clone();
    *LAST.lock().unwrap() = Some(selection);
    token
}

// A picker token only identifies the selected program directory. Its name
// cannot authorize moves of sibling profiles, even in manual removal mode.
pub fn constrain(rows: &mut Vec<cleanup::Item>, app: &App) {
    let dir = Path::new(&app.location);
    let program = scope::is_program_folder(dir);
    for row in rows.iter_mut().filter(|r| r.movable) {
        if !program || row.category != "Programme local" || Path::new(&row.path) != dir {
            row.movable = false;
            row.note = "Emplacement distinct · lecture seule".into();
        }
    }
    if !rows
        .iter()
        .any(|r| r.path.eq_ignore_ascii_case(&app.location))
    {
        if let Some(item) = cleanup::inspect(
            dir.to_owned(),
            "Emplacement",
            "Dossier choisi · lecture seule",
            false,
        ) {
            rows.insert(0, item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chooser_binds_path_and_rejects_changed_executables() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("qa")
            .join(stamp())
            .join("Studio Test");
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("client.exe");
        fs::write(&exe, b"placeholder").unwrap();
        let file = Selection::new(exe.clone(), true).unwrap();
        let id = &file.choice.token;
        let app = file.resolve(id, "Studio Test").unwrap();
        assert_eq!(Path::new(&app.icon), exe);
        assert_eq!(Path::new(&app.location), dir);
        assert!(file.resolve("old", "Studio Test").is_err());
        assert!(file.resolve(id, "Other").is_err());
        assert!(Selection::new(dir.clone(), true).is_err());
        assert!(Selection::new(exe.clone(), false).is_err());
        let mut rows = vec![cleanup::inspect(exe.clone(), "Raccourci", "", true).unwrap()];
        constrain(&mut rows, &app);
        assert_eq!(rows.len(), 2);
        assert!(!rows.iter().any(|r| r.movable));
        fs::write(&exe, b"changed").unwrap();
        assert!(file.resolve(id, "Studio Test").is_err());
        let folder = Selection::new(dir, false).unwrap();
        assert!(folder
            .resolve(&folder.choice.token, "Studio Test")
            .unwrap()
            .icon
            .is_empty());
    }
}
