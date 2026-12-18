//! Use a matched watch as a veto, never as authorization to move data.
use crate::{cleanup::Item, inventory::App, tracking, watch::Report, Res};
use std::collections::HashSet;

const REASON: &str = "Présent avant l’installation · lecture seule";

fn previous<'a>(report: &'a Report, key: &str) -> Option<&'a HashSet<String>> {
    if key.is_empty() || report.previous.is_empty() {
        return None;
    }
    report
        .items
        .iter()
        .any(|entry| {
            entry.change == "added"
                && entry.kind == "registration"
                && entry.path.to_lowercase() == key.to_lowercase()
        })
        .then_some(report.previous.as_ref())
}

fn known(paths: &HashSet<String>, item: &Item) -> bool {
    matches!(
        item.category.as_str(),
        "Dossier" | "Programme local" | "Registre" | "Raccourci" | "Réglages"
    ) && (paths.contains(&item.path.trim_end_matches('\\').to_lowercase())
        || (crate::residue::verified(item)
            && std::path::Path::new(&item.path)
                .parent()
                .and_then(|p| p.to_str())
                .is_some_and(|p| paths.contains(&p.to_lowercase()))))
}

pub fn protect(items: &mut [Item], app: &App) {
    let Some(measurement) = tracking::last() else {
        return;
    };
    let Some(paths) = previous(&measurement.report, &app.key) else {
        return;
    };
    for item in items
        .iter_mut()
        .filter(|row| row.movable && known(paths, row))
    {
        item.movable = false;
        item.note = REASON.into();
    }
}

pub fn recheck(chosen: &[&Item], app: &App) -> Res<()> {
    if let Some(measurement) = tracking::last() {
        if previous(&measurement.report, &app.key)
            .is_some_and(|paths| chosen.iter().any(|it| known(paths, it)))
        {
            return Err(REASON.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::{Change, Summary};

    #[test]
    fn only_a_new_matching_registration_can_protect_existing_data() {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Example";
        let summary = Summary {
            started_at: String::new(),
            scanned: 1,
            partial: true,
        };
        let mut report = Report {
            before: summary.clone(),
            after: summary,
            added: 1,
            changed: 0,
            removed: 0,
            truncated: false,
            previous: HashSet::from([r"c:\data\example".to_owned()]).into(),
            items: vec![Change {
                path: key.into(),
                kind: "registration",
                change: "added",
                bytes: 0,
            }],
        };
        let mut item = Item {
            id: "data".into(),
            name: "Example".into(),
            path: r"C:\Data\Example\".into(),
            category: "Dossier".into(),
            bytes: 0,
            partial: false,
            movable: true,
            modified: 0,
            note: String::new(),
            date: String::new(),
            digest: String::new(),
            reviewed: false,
            system_bin: false,
            safety: None,
        };
        let paths = previous(&report, &key.to_lowercase()).unwrap();
        assert!(known(paths, &item));
        let mut child = item.clone();
        child.category = "Réglages".into();
        child.digest = format!("profile-v1:{}", "a".repeat(64));
        child.path.push_str("prefs.txt");
        assert!(known(paths, &child));
        child.path = r"C:\Data\Example Beta\prefs.txt".into();
        assert!(!known(paths, &child));
        item.path = r"C:\Data\Example 2".into();
        assert!(!known(paths, &item));
        assert!(previous(&report, &format!("{key}2")).is_none());
        assert!(previous(&report, "").is_none());
        assert!(!serde_json::to_string(&report).unwrap().contains("data"));
        report.items[0].change = "changed";
        assert!(previous(&report, key).is_none());
    }
}
