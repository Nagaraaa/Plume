//! Short-lived installation measurements. Reports are not a source of cleanup targets.
use crate::{operation, stamp, watch, Res};
use serde::Serialize;
use std::sync::{Arc, Mutex};

#[derive(Serialize, Clone)]
pub struct ResultSet {
    pub id: String,
    #[serde(flatten)]
    pub report: watch::Report,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification: Option<watch::Verification>,
}

static LAST: Mutex<Option<Arc<ResultSet>>> = Mutex::new(None);

pub fn last() -> Option<Arc<ResultSet>> {
    LAST.lock().unwrap().clone()
}

#[derive(Serialize)]
pub struct State {
    active: Option<watch::Summary>,
    report: Option<ResultSet>,
}

#[tauri::command]
pub fn watch_state() -> Res<State> {
    let _guard = operation()?;
    Ok(State {
        active: watch::status(),
        report: last().as_deref().cloned(),
    })
}

async fn measure<T: Send + 'static>(task: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = operation()?;
        task()
    })
    .await
    .map_err(|_| "Comparaison interrompue.".to_string())?
}

#[tauri::command]
pub async fn watch_start() -> Res<watch::Summary> {
    measure(watch::start).await
}

#[tauri::command]
pub async fn watch_finish() -> Res<ResultSet> {
    measure(|| {
        let result = ResultSet {
            id: stamp(),
            report: watch::finish()?,
            verification: None,
        };
        *LAST.lock().unwrap() = Some(Arc::new(result.clone()));
        Ok(result)
    })
    .await
}

fn verified(
    current: Option<&ResultSet>,
    id: &str,
    check: impl FnOnce(&watch::Report) -> Res<watch::Verification>,
) -> Res<ResultSet> {
    let original = current
        .filter(|data| data.id == id)
        .ok_or("Le rapport a changé. Rouvrez le suivi.")?;
    let verification = check(&original.report)?;
    Ok(ResultSet {
        id: stamp(),
        report: original.report.clone(),
        verification: Some(verification),
    })
}

#[tauri::command]
pub async fn watch_verify(id: String) -> Res<ResultSet> {
    measure(move || {
        // The global operation guard serializes publishers. A failed or
        // cancelled check leaves the original report and its token untouched.
        let result = verified(last().as_deref(), &id, watch::verify)?;
        *LAST.lock().unwrap() = Some(Arc::new(result.clone()));
        Ok(result)
    })
    .await
}

#[tauri::command]
pub fn watch_cancel() -> Res<()> {
    // A worker holding the global operation guard must still be interruptible.
    // The watch session has its own lock and checks the cancellation flag
    // again before committing any measurement.
    watch::cancel()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_refreshes_only_the_current_token_and_keeps_the_original_report() {
        let summary = watch::Summary {
            started_at: "14/12/2026 10:15:00".into(),
            scanned: 12,
            partial: false,
        };
        let original = ResultSet {
            id: "original".into(),
            verification: None,
            report: watch::Report {
                before: summary.clone(),
                after: summary,
                added: 1,
                changed: 0,
                removed: 0,
                truncated: false,
                items: vec![watch::Change {
                    path: r"C:\Demo".into(),
                    kind: "directory",
                    change: "added",
                    bytes: 0,
                }],
                previous: Arc::new([String::from("private")].into_iter().collect()),
            },
        };
        assert!(verified(None, "original", |_| panic!("empty")).is_err());
        assert!(verified(Some(&original), "invalid", |_| panic!("stale")).is_err());
        let updated = verified(Some(&original), "original", |_| {
            Ok(watch::Verification {
                checked_at: "14/12/2026 10:24:30".into(),
                partial: false,
                states: vec![Some("present")],
            })
        })
        .unwrap();
        assert_ne!(original.id, updated.id);
        assert!(original.verification.is_none());
        assert!(Arc::ptr_eq(
            &original.report.previous,
            &updated.report.previous
        ));
        assert_eq!(
            serde_json::to_value(&original.report).unwrap(),
            serde_json::to_value(&updated.report).unwrap()
        );
        assert!(verified(Some(&updated), "original", |_| panic!("expired")).is_err());
        assert!(verified(Some(&updated), &updated.id, |_| Err("cancelled".into())).is_err());
        let json = serde_json::to_value(&updated).unwrap();
        assert_eq!(json["verification"]["checkedAt"], "14/12/2026 10:24:30");
        assert_eq!(json["verification"]["states"][0], "present");
        assert!(!json.to_string().contains("private"));
    }

    #[test]
    fn active_watch_keeps_the_previous_report_in_the_ui_contract() {
        let summary = watch::Summary {
            started_at: "14/12/2026 10:15:00".into(),
            scanned: 12,
            partial: false,
        };
        let state = State {
            active: Some(summary.clone()),
            report: Some(ResultSet {
                id: "previous".into(),
                verification: None,
                report: watch::Report {
                    before: summary.clone(),
                    after: summary,
                    added: 0,
                    changed: 0,
                    removed: 0,
                    truncated: false,
                    items: vec![],
                    previous: Arc::default(),
                },
            }),
        };
        let json = serde_json::to_value(state).unwrap();
        assert_eq!(json["active"]["startedAt"], "14/12/2026 10:15:00");
        assert_eq!(json["report"]["id"], "previous");
        assert_eq!(json["report"]["before"]["scanned"], 12);
        assert_eq!(json["report"]["after"]["partial"], false);
        assert_eq!(json["report"]["items"], serde_json::json!([]));
        assert!(json["report"].get("report").is_none());
        assert!(json["report"].get("previous").is_none());
        assert!(json["report"].get("verification").is_none());
    }
}
