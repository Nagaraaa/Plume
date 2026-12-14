//! Each dialog or report snapshots the UI language once. Stored values stay unchanged.
use crate::Res;
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Fr,
    En,
}

impl Lang {
    pub fn current() -> Self {
        Self::read(&ENGLISH)
    }

    fn read(setting: &AtomicBool) -> Self {
        if setting.load(Ordering::Relaxed) {
            Self::En
        } else {
            Self::Fr
        }
    }

    pub fn text<'a>(self, fr: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Fr => fr,
            Self::En => en,
        }
    }
}

fn update(setting: &AtomicBool, language: &str) -> Res<()> {
    let english = match language {
        "fr" => false,
        "en" => true,
        _ => return Err("Langue inconnue.".into()),
    };
    setting.store(english, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn set_language(language: String) -> Res<()> {
    update(&ENGLISH, &language)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_changes_only_for_exact_supported_codes() {
        // Never change a parallel test's language.
        let setting = AtomicBool::new(false);
        assert_eq!(Lang::read(&setting), Lang::Fr);
        update(&setting, "en").unwrap();
        let snapshot = Lang::read(&setting);
        for invalid in ["", "EN", " en", "fr ", "fr-FR", "de"] {
            assert!(update(&setting, invalid).is_err());
            assert_eq!(Lang::read(&setting), Lang::En);
        }
        update(&setting, "fr").unwrap();
        assert_eq!(Lang::read(&setting).text("Oui", "Yes"), "Oui");
        assert_eq!(snapshot.text("Oui", "Yes"), "Yes");
    }
}
