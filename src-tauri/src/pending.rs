//! One short-lived continuation of the last completed uninstall attempt.
//! Neither a catalogue row nor an entry in the history can create a retry.
use crate::{inventory, log, record_removal, trace, App, Res, REMOVED};
use serde_json::{json, Value};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

const LIFETIME: Duration = Duration::from_secs(30 * 60);
const EXPIRED: &str = "Vérification expirée. Actualisez la liste des applications.";
const CHANGED: &str = "L’application a changé. Actualisez la liste.";
static PENDING: Mutex<Option<Attempt>> = Mutex::new(None);

struct Attempt {
    app: App,
    snapshot: Option<trace::Snapshot>,
    token: String,
    issued: Instant,
    unlisted: bool,
}

pub(super) fn clear() {
    *PENDING.lock().unwrap() = None;
}

pub(super) fn note_absence(id: &str) {
    let mut slot = PENDING.lock().unwrap();
    if let Some(attempt) = slot.as_mut().filter(|a| a.app.id == id) {
        attempt.unlisted = true;
    }
}

pub(super) fn remember(app: &App, snapshot: Option<trace::Snapshot>) -> Res<String> {
    let mut bytes = [0u8; 16];
    // SAFETY: the system RNG fills the supplied, writable 16-byte buffer.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err("Désinstallation non vérifiée. Actualisez la liste des applications.".into());
    }
    let token = format!("{:032x}", u128::from_le_bytes(bytes));
    *PENDING.lock().unwrap() = Some(Attempt {
        app: app.clone(),
        snapshot,
        token: token.clone(),
        issued: Instant::now(),
        unlisted: false,
    });
    Ok(token)
}

impl Attempt {
    fn matches(&self, current: &App) -> bool {
        let a = &self.app;
        // The helper may already have removed the uninstaller executable.
        // In that case the same registration can temporarily become protected.
        !self.unlisted
            && current.id == a.id
            && current.kind == a.kind
            && current.name == a.name
            && current.key == a.key
            && current.publisher == a.publisher
            && current.version == a.version
            && current.when == a.when
            && current.location == a.location
            && current.uninstall == a.uninstall
            && current.family == a.family
            && current.icon == a.icon
            && (current.protected == a.protected || current.missing)
    }

    fn observe(&mut self, store: bool, apps: &[App]) -> bool {
        if (self.app.kind == "Store") != store {
            return true;
        }
        let mut listed = false;
        for app in apps {
            if app.id == self.app.id
                || app.name.eq_ignore_ascii_case(&self.app.name)
                || (!self.app.family.is_empty() && app.family == self.app.family)
            {
                if !self.matches(app) {
                    return false;
                }
                listed = true;
            }
        }
        // A missing catalogue row is not proof of removal. If it comes back,
        // even with identical metadata, the old attempt is no longer valid.
        self.unlisted = !listed;
        true
    }
}

pub(super) fn observe(store: bool, apps: &[App]) {
    let mut slot = PENDING.lock().unwrap();
    if let Some(attempt) = slot.as_mut() {
        if attempt.issued.elapsed() >= LIFETIME || !attempt.observe(store, apps) {
            *slot = None;
        }
    }
}

fn active<'a>(
    slot: &'a mut Option<Attempt>,
    id: &str,
    token: &str,
    now: Instant,
) -> Res<&'a Attempt> {
    let attempt = slot.as_ref().ok_or(EXPIRED)?;
    // An obsolete request must never consume the newer attempt.
    if token.is_empty() || attempt.token != token {
        return Err(EXPIRED.into());
    }
    if id != attempt.app.id || now.duration_since(attempt.issued) >= LIFETIME {
        *slot = None;
        return Err(EXPIRED.into());
    }
    slot.as_ref().ok_or_else(|| EXPIRED.into())
}

fn finish(
    slot: &mut Option<Attempt>,
    id: &str,
    token: &str,
    result: Res<bool>,
    now: Instant,
) -> Res<Option<Attempt>> {
    let attempt = active(slot, id, token, now)?;
    match result {
        Ok(true) => Ok(slot.take()),
        Ok(false) if !attempt.unlisted => Ok(None),
        other => {
            *slot = None;
            Err(other.err().unwrap_or_else(|| CHANGED.into()))
        }
    }
}

pub(super) fn recheck(id: &str, token: &str) -> Res<Value> {
    // ACTION serializes retries and launches. Release the pending lock during
    // the probes so inventory refreshes can invalidate an obsolete attempt.
    let app = active(&mut PENDING.lock().unwrap(), id, token, Instant::now())?
        .app
        .clone();
    if app.kind != "Store" {
        observe(false, &inventory::desktop());
    }
    let result = inventory::recheck_removed(&app);
    let mut slot = PENDING.lock().unwrap();
    let Some(attempt) = finish(&mut slot, id, token, result, Instant::now())? else {
        return Ok(json!({"gone":false,"restart":false,"receipt":null,"pending":token}));
    };
    let receipt = record_removal(
        &mut REMOVED.lock().unwrap(),
        &attempt.app,
        attempt.snapshot,
        inventory::Outcome::Completed,
        true,
    )
    .ok_or(EXPIRED)?;
    drop(slot);
    log(&app.name, "Entrée retirée de Windows");
    Ok(json!({"gone":true,"restart":false,"receipt":receipt,"pending":null}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(now: Instant) -> Attempt {
        Attempt {
            app: App {
                id: "HKCU:fixture".into(),
                name: "Fixture Studio".into(),
                kind: "EXE".into(),
                version: "3.0".into(),
                ..App::default()
            },
            snapshot: None,
            token: "current".into(),
            issued: now,
            unlisted: false,
        }
    }

    #[test]
    fn retry_is_bound_to_one_live_attempt_and_consumed_only_once() {
        let now = Instant::now();
        let mut slot = Some(example(now));
        let id = "HKCU:fixture";
        assert!(active(&mut slot, id, "old", now).is_err());
        assert!(active(&mut slot, id, "", now).is_err());
        assert!(finish(&mut slot, id, "current", Ok(false), now)
            .unwrap()
            .is_none());
        let later = now + Duration::from_secs(1799);
        assert!(finish(&mut slot, id, "current", Ok(true), later)
            .unwrap()
            .is_some());
        assert!(finish(&mut slot, id, "current", Ok(true), later).is_err());
        assert!(active(&mut None, id, "current", later).is_err());
    }

    #[test]
    fn mismatched_id_expiry_during_probe_and_probe_failure_never_confirm() {
        let now = Instant::now();
        assert_eq!(LIFETIME, Duration::from_secs(1800));
        for (id, when, result) in [
            ("HKCU:other", now, Ok(true)),
            ("HKCU:fixture", now + LIFETIME, Ok(true)),
            ("HKCU:fixture", now, Err("Unavailable".into())),
        ] {
            let mut slot = Some(example(now));
            assert!(active(&mut slot, "HKCU:fixture", "current", now).is_ok());
            assert!(finish(&mut slot, id, "current", result, when).is_err());
            assert!(slot.is_none());
        }
    }

    #[test]
    fn empty_install_folder_metadata_does_not_override_verified_absence() {
        let now = Instant::now();
        let mut attempt = example(now);
        attempt.app.location = r"C:\Program Files\Fixture Studio".into();
        let id = attempt.app.id.clone();
        let mut slot = Some(attempt);
        assert!(slot.as_mut().unwrap().observe(false, &[]));
        let after = now + Duration::from_secs(600);
        // The probe checks only the registration. A leftover directory cannot
        // attest to a live installation or extend the initial time limit.
        assert!(finish(&mut slot, &id, "current", Ok(true), after)
            .unwrap()
            .is_some());
        assert!(slot.is_none());
    }

    #[test]
    fn changed_installation_or_reappearing_registration_invalidates_a_retry() {
        let now = Instant::now();
        let mut attempt = example(now);
        let app = attempt.app.clone();
        let current = std::slice::from_ref(&app);
        assert!(attempt.observe(true, &[]));
        assert!(attempt.observe(false, current));
        for changed in [
            App {
                version: "4.0".into(),
                ..app.clone()
            },
            App {
                id: "HKLM:fixture".into(),
                ..app.clone()
            },
            App {
                uninstall: "changed".into(),
                ..app.clone()
            },
        ] {
            assert!(!attempt.observe(false, &[changed]));
        }
        assert!(attempt.observe(false, &[]));
        assert!(!attempt.observe(false, current));
        let mut slot = Some(attempt);
        assert!(finish(&mut slot, &app.id, "current", Ok(false), now).is_err());
        assert!(slot.is_none());

        let mut store = example(now);
        store.app.kind = "Store".into();
        store.app.family = "fixture-family".into();
        let mut other = store.app.clone();
        other.id = "store:replacement".into();
        other.name = "Other name".into();
        assert!(!store.observe(true, &[other]));
    }
}
