//! Some uninstallers exit before their worker has finished. Probe the actual registration
//! twice instead of treating a missing row in a filtered inventory as proof of removal.
use super::{roots, system, App, Res, APPS};
use std::{
    io::{self, ErrorKind},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use winreg::{enums::KEY_QUERY_VALUE, RegKey, HKEY};

const LIMIT: Duration = Duration::from_secs(13);
const RETRY_LIMIT: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_millis(500);
const CLEANUP_GRACE: Duration = Duration::from_secs(2);
const UNKNOWN: &str = "Désinstallation non vérifiée. Actualisez la liste des applications.";

fn registration(id: &str) -> Res<(HKEY, u32, &str)> {
    let (tag, leaf) = id.split_once(':').ok_or(UNKNOWN)?;
    if leaf.trim().is_empty() || leaf.contains(['\\', '\0']) {
        return Err(UNKNOWN.into());
    }
    let (root, view, _, _) = roots()
        .into_iter()
        .find(|(_, _, candidate, _)| *candidate == tag)
        .ok_or(UNKNOWN)?;
    Ok((root, view, leaf))
}

fn key_present<T>(result: io::Result<T>) -> Res<bool> {
    match result {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{UNKNOWN} {e}")),
    }
}

fn desktop_present(id: &str) -> Res<bool> {
    let (root, view, leaf) = registration(id)?;
    // A missing/inaccessible catalogue is not proof that this product was removed.
    let catalogue = RegKey::predef(root)
        .open_subkey_with_flags(APPS, KEY_QUERY_VALUE | view)
        .map_err(|e| format!("{UNKNOWN} {e}"))?;
    key_present(catalogue.open_subkey_with_flags(leaf, KEY_QUERY_VALUE | view))
}

fn store_present(a: &App, budget: Duration, exact: bool) -> Res<bool> {
    let package =
        a.id.strip_prefix("store:")
            .filter(|s| !s.is_empty())
            .ok_or(UNKNOWN)?;
    // Check the family too. A concurrent update can change the full package name.
    // A replacement in the same family still blocks removal. For a retry or
    // a preview, it cannot stand in for the original package.
    let script = r#"$ErrorActionPreference='Stop'
        $hits = @(Get-AppxPackage -PackageTypeFilter Main -ErrorAction Stop | Where-Object {
            $_.PackageFullName -eq $env:PLUME_TARGET -or
            ($env:PLUME_FAMILY -and $_.PackageFamilyName -eq $env:PLUME_FAMILY)
        })
        if (@($hits | Where-Object { $_.PackageFullName -ne $env:PLUME_TARGET }).Count) { exit 73 }
        if ($hits.Count) { exit 71 }
        exit 72"#;
    let start = Instant::now();
    let mut child = Command::new(system().join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .creation_flags(0x08000000)
        .args([
            "-NonInteractive",
            "-NoLogo",
            "-NoProfile",
            "-Command",
            script,
        ])
        .env("PLUME_TARGET", package)
        .env("PLUME_FAMILY", &a.family)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{UNKNOWN} {e}"))?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match status.code() {
                    Some(73) if exact => Err("L’application a changé. Actualisez la liste.".into()),
                    Some(71 | 73) => Ok(true),
                    Some(72) => Ok(false),
                    _ => Err(UNKNOWN.into()),
                }
            }
            Ok(None) if start.elapsed() < budget => {
                std::thread::sleep(
                    Duration::from_millis(40).min(budget.saturating_sub(start.elapsed())),
                );
            }
            _ => {
                // This child runs only the read-only probe, never the uninstaller itself.
                if child.kill().is_ok() {
                    let _ = child.wait();
                }
                return Err(UNKNOWN.into());
            }
        }
    }
}

fn poll(
    mut present: impl FnMut(Duration) -> Res<bool>,
    mut finishing: impl FnMut() -> bool,
    elapsed: impl Fn() -> Duration,
    mut pause: impl FnMut(Duration),
) -> Res<bool> {
    let mut absent_since = None;
    loop {
        let remaining = LIMIT.saturating_sub(elapsed());
        if remaining.is_zero() {
            return Err(UNKNOWN.into());
        }
        let found = present(remaining)?;
        if elapsed() > LIMIT {
            return Err(UNKNOWN.into());
        }
        if found {
            absent_since = None;
        } else if let Some(first) = absent_since {
            // Some per-user uninstallers remove the registry key before a
            // helper removes the EXE. Allow a short, bounded grace period.
            if elapsed().saturating_sub(first) >= INTERVAL + CLEANUP_GRACE
                || LIMIT.saturating_sub(elapsed()) <= INTERVAL
                || !finishing()
            {
                return Ok(true);
            }
        } else {
            absent_since = Some(elapsed());
        }
        if LIMIT.saturating_sub(elapsed()) <= INTERVAL {
            return if found {
                Ok(false)
            } else {
                Err(UNKNOWN.into())
            };
        }
        pause(INTERVAL);
    }
}

pub(super) fn registered(a: &App) -> Res<bool> {
    if a.kind == "Store" {
        store_present(a, LIMIT, false)
    } else {
        desktop_present(&a.id)
    }
}

pub(super) fn exact_registration(a: &App, budget: Duration) -> Res<bool> {
    if a.kind == "Store" {
        store_present(a, budget, true)
    } else {
        desktop_present(&a.id)
    }
}

fn retry(
    mut present: impl FnMut(Duration) -> Res<bool>,
    elapsed: impl Fn() -> Duration,
    pause: impl FnOnce(Duration),
) -> Res<bool> {
    let found = present(RETRY_LIMIT)?;
    if elapsed() >= RETRY_LIMIT {
        return Err(UNKNOWN.into());
    }
    if found {
        return Ok(false);
    }
    pause(INTERVAL);
    let remaining = RETRY_LIMIT.saturating_sub(elapsed());
    if remaining.is_zero() {
        return Err(UNKNOWN.into());
    }
    if present(remaining)? {
        // Never keep a pending attempt alive across an observed reinstallation.
        return Err("L’application a changé. Actualisez la liste.".into());
    }
    if elapsed() >= RETRY_LIMIT {
        return Err(UNKNOWN.into());
    }
    Ok(true)
}

pub(super) fn recheck_removed(a: &App) -> Res<bool> {
    let start = Instant::now();
    retry(
        |budget| exact_registration(a, budget),
        || start.elapsed(),
        std::thread::sleep,
    )
}

pub(super) fn wait_removed(a: &App, snapshot: Option<&crate::trace::Snapshot>) -> Res<bool> {
    let start = Instant::now();
    poll(
        |budget| {
            if a.kind == "Store" {
                store_present(a, budget, false)
            } else {
                desktop_present(&a.id)
            }
        },
        || {
            crate::scope::local_uninstaller_present(a)
                || snapshot.is_some_and(|s| s.values.iter().any(|entry| entry.finishing()))
        },
        || start.elapsed(),
        std::thread::sleep,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY};

    fn simulate(mut read: impl FnMut() -> Res<bool>) -> (Res<bool>, Duration) {
        let time = Cell::new(Duration::ZERO);
        let result = poll(
            |_| read(),
            || false,
            || time.get(),
            |d| time.set(time.get() + d),
        );
        (result, time.get())
    }

    #[test]
    fn retry_checks_present_once_and_requires_two_consecutive_absences() {
        let simulate = |values: Vec<Res<bool>>, delay: Duration| {
            let time = Cell::new(Duration::ZERO);
            let mut values = values.into_iter();
            let result = retry(
                |budget| {
                    assert_eq!(budget, RETRY_LIMIT - time.get());
                    time.set(time.get() + delay);
                    values.next().expect("unexpected probe")
                },
                || time.get(),
                |pause| time.set(time.get() + pause),
            );
            (result, time.get())
        };
        assert_eq!(
            simulate(vec![Ok(true)], Duration::ZERO),
            (Ok(false), Duration::ZERO)
        );
        assert_eq!(
            simulate(vec![Ok(false), Ok(false)], Duration::ZERO),
            (Ok(true), INTERVAL)
        );
        assert!(simulate(vec![Ok(false), Ok(true)], Duration::ZERO)
            .0
            .is_err());
        assert!(
            simulate(vec![Ok(false), Err("unavailable".into())], Duration::ZERO)
                .0
                .is_err()
        );
        assert!(simulate(vec![Ok(false)], RETRY_LIMIT).0.is_err());
        assert!(simulate(vec![Ok(false), Ok(false)], RETRY_LIMIT / 2)
            .0
            .is_err());
    }

    #[test]
    fn late_uninstaller_cleanup_is_bounded_and_checks_registration_again() {
        let run = |entries: &[bool], until: Duration| {
            let mut entries = entries.iter();
            let time = Cell::new(Duration::ZERO);
            let result = poll(
                |_| Ok(entries.next().copied().unwrap_or(false)),
                || time.get() < until,
                || time.get(),
                |d| time.set(time.get() + d),
            );
            (result, time.get())
        };
        assert_eq!(run(&[], INTERVAL * 2), (Ok(true), INTERVAL * 2));
        assert_eq!(run(&[], LIMIT), (Ok(true), INTERVAL + CLEANUP_GRACE));
        assert_eq!(
            run(&[false, false, true], INTERVAL * 2),
            (Ok(true), INTERVAL * 4)
        );
        let mut reinstalled = [true; 30];
        reinstalled[..2].fill(false);
        assert_eq!(run(&reinstalled, LIMIT), (Ok(false), LIMIT - INTERVAL));
    }

    #[test]
    fn uses_exact_inventory_view_and_one_leaf() {
        for (tag, root, view) in [
            ("HKCU", HKEY_CURRENT_USER, KEY_WOW64_64KEY),
            ("HKLM", HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
            ("HKLM32", HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        ] {
            assert_eq!(
                registration(&format!("{tag}:Example:1")).unwrap(),
                (root, view, "Example:1")
            );
        }
        for id in [
            "HKCU:",
            "HKCU:X\\Y",
            "HKLM:X\0Y",
            "HKCU32:Example",
            "store:Example",
        ] {
            assert!(registration(id).is_err());
        }
    }

    #[test]
    fn read_failure_never_counts_as_absence() {
        assert_eq!(key_present(Ok(())), Ok(true));
        assert_eq!(
            key_present::<()>(Err(ErrorKind::NotFound.into())),
            Ok(false)
        );
        assert!(key_present::<()>(Err(ErrorKind::PermissionDenied.into())).is_err());
        let mut probes = [Ok(false), Err("lecture impossible".into())].into_iter();
        assert!(simulate(|| probes.next().unwrap()).0.is_err());
    }

    #[test]
    fn consecutive_absences_required_after_reappearance() {
        let mut probes = [true, false, true, false, false].into_iter();
        assert_eq!(
            simulate(|| Ok(probes.next().unwrap())),
            (Ok(true), INTERVAL * 4)
        );
        assert_eq!(simulate(|| Ok(false)), (Ok(true), INTERVAL));
    }

    #[test]
    fn timeout_or_single_late_absence_is_not_success() {
        assert_eq!(simulate(|| Ok(true)), (Ok(false), LIMIT - INTERVAL));
        let mut calls = 0;
        let (result, elapsed) = simulate(|| {
            calls += 1;
            Ok(calls < 26)
        });
        assert!(result.is_err());
        assert!(elapsed < LIMIT);
    }
}
