//! The one elevated vendor command is built from constants and the machine's
//! Program Files directory. No executable or argument is supplied by the UI.
use super::signature::Vendor;
use crate::{fingerprint, inventory::App, Res};
use std::{path::PathBuf, ptr::null_mut};
use windows_sys::Win32::UI::Shell::{SHGetFolderPathW, CSIDL_PROGRAM_FILES, SHGFP_TYPE_CURRENT};
use winreg::{enums::*, RegKey};

const PRODUCT: &str = "{850cdc16-85df-4052-b06e-4e3e9e83c5c6}";
const CURRENT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion";
const NAME: &str = "Logi Options+";
const PUBLISHER: &str = "Logitech";
const UPDATER: &str = r"LogiOptionsPlus\logioptionsplus_updater.exe";
const ARGS: &str = "--uninstall --full --shadow";
const UNVERIFIED: &str =
    "Impossible de vérifier le désinstalleur de Logi Options+. Utilisez les paramètres Windows.";

pub(crate) fn product(app: &App) -> bool {
    app.id
        .strip_prefix("HKLM:")
        .is_some_and(|id| id.eq_ignore_ascii_case(PRODUCT))
}

fn matches(app: &App, path: &str) -> bool {
    product(app)
        && app.kind == "EXE"
        && !app.protected
        && !app.missing
        && app.name == NAME
        && app.publisher == PUBLISHER
        && app
            .key
            .eq_ignore_ascii_case(&format!(r"HKLM\{CURRENT}\Uninstall\{PRODUCT}"))
        && app.uninstall == format!(r#""{path}" {ARGS}"#)
}

fn expected_path(app: &App) -> Option<PathBuf> {
    let mut buffer = [0u16; 260];
    // SAFETY: SHGetFolderPathW takes a writable MAX_PATH buffer. No creation flags.
    let status = unsafe {
        SHGetFolderPathW(
            null_mut(),
            CSIDL_PROGRAM_FILES as i32,
            null_mut(),
            SHGFP_TYPE_CURRENT as u32,
            buffer.as_mut_ptr(),
        )
    };
    if status != 0 {
        return None;
    }
    let end = buffer.iter().position(|c| *c == 0)?;
    let folder = String::from_utf16(&buffer[..end]).ok()?;
    // Do not trust an inherited ProgramFiles environment variable. Cross-check
    // the native, machine-wide folder and the unexpanded uninstall command.
    let view = KEY_QUERY_VALUE | KEY_WOW64_64KEY;
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let current = machine.open_subkey_with_flags(CURRENT, view).ok()?;
    let root: String = current.get_value("ProgramFilesDir").ok()?;
    if !root.eq_ignore_ascii_case(&folder) {
        return None;
    }
    let path = PathBuf::from(root).join(UPDATER);
    if !matches(app, path.to_str()?) {
        return None;
    }
    let key = current
        .open_subkey_with_flags(format!(r"Uninstall\{PRODUCT}"), view)
        .ok()?;
    if key.get_value::<String, _>("DisplayName").ok()? != NAME
        || key.get_value::<String, _>("Publisher").ok()? != PUBLISHER
        || key.get_value::<String, _>("UninstallString").ok()? != app.uninstall
    {
        return None;
    }
    Some(path)
}

pub(crate) fn launch(app: &App) -> Res<u32> {
    let path = expected_path(app).ok_or(UNVERIFIED)?;
    let program = path.to_str().ok_or(UNVERIFIED)?;
    let process = fingerprint::with_pinned_file(&path, |file| {
        if !Vendor::Logitech.verified(&path, file) {
            return Err(UNVERIFIED.into());
        }
        // The helper inherits the working directory. Keeping the installation
        // directory open here can prevent the helper removing that directory.
        super::start(program, ARGS, true, "runas", Some(&super::system()))
    })?;
    super::process_status(process)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "read-only check requiring a real installation of Logi Options+"]
    fn installed_vendor_readonly() {
        let app = crate::inventory::desktop()
            .into_iter()
            .find(product)
            .expect("Options+ missing");
        let path = expected_path(&app).expect("unexpected vendor command");
        fingerprint::with_pinned_file(&path, |file| {
            assert!(Vendor::Logitech.verified(&path, file));
            Ok(())
        })
        .unwrap();
        let mut snapshot = crate::trace::Snapshot::capture(&path).expect("no snapshot");
        snapshot.capture_options(&path);
        assert!(snapshot.companions.is_some());
        // Diagnostic only. Do not issue a receipt, populate the scan cache or mutate files.
        let mut rows = vec![];
        crate::cleanup::logi_hints::extend(&mut rows, &app);
        crate::reviewed::extend(&mut rows, &app, Some(&snapshot), true);
        for row in rows {
            eprintln!(
                "{} {} eligible={} bytes={}",
                row.category,
                if row.name.starts_with("Logi") {
                    "Options+"
                } else {
                    "temp"
                },
                row.reviewed,
                row.bytes
            );
        }
    }

    const PATH: &str = r"C:\Program Files\LogiOptionsPlus\logioptionsplus_updater.exe";

    fn example() -> App {
        App {
            id: format!("HKLM:{PRODUCT}"),
            key: format!(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{PRODUCT}"),
            name: "Logi Options+".into(),
            publisher: "Logitech".into(),
            kind: "EXE".into(),
            uninstall: format!(r#""{PATH}" --uninstall --full --shadow"#),
            ..App::default()
        }
    }

    #[test]
    fn only_the_registered_machine_product_can_request_vendor_elevation() {
        assert!(matches(&example(), PATH));
        for app in [
            App {
                id: format!("HKCU:{PRODUCT}"),
                ..example()
            },
            App {
                id: format!("HKLM32:{PRODUCT}"),
                ..example()
            },
            App {
                id: "HKLM:other".into(),
                ..example()
            },
            App {
                key: "HKCU:other".into(),
                ..example()
            },
            App {
                name: "Logitech G HUB".into(),
                ..example()
            },
            App {
                publisher: "Logitech Ltd".into(),
                ..example()
            },
            App {
                kind: "MSI".into(),
                ..example()
            },
            App {
                protected: true,
                ..example()
            },
            App {
                missing: true,
                ..example()
            },
        ] {
            assert!(!matches(&app, PATH));
        }
    }

    #[test]
    fn paths_arguments_and_quoting_must_equal_the_fixed_command() {
        let expected = example().uninstall;
        for uninstall in [
            expected.replace("Program Files", "Program Files (x86)"),
            expected.replace("LogiOptionsPlus", r"Temp\LogiOptionsPlus"),
            expected.replace("LogiOptionsPlus", r"LogiOptionsPlus\..\Different"),
            expected.replace("logioptionsplus_updater", "another"),
            expected.replace('"', ""),
            expected.replace(" --full", ""),
            expected.replace("--full --shadow", "--shadow --full"),
            format!("{expected} --extra"),
        ] {
            assert!(!matches(
                &App {
                    uninstall,
                    ..example()
                },
                PATH
            ));
        }
    }

    #[test]
    fn certificate_common_name_is_exact_and_null_terminated() {
        let signer_matches = |name: &[u16], count| Vendor::Logitech.signer_matches(name, count);
        let valid = super::super::wide(std::ffi::OsStr::new("Logitech Inc"));
        assert!(signer_matches(&valid, valid.len()));
        for bad in [
            "Logitech",
            "Logitech Inc.",
            "Other Logitech Inc",
            "Logitech Inc\0other",
        ] {
            let name = super::super::wide(std::ffi::OsStr::new(bad));
            assert!(!signer_matches(&name, name.len()));
        }
        assert!(!signer_matches(&valid, 0));
        assert!(!signer_matches(&valid, valid.len() - 1));
        assert!(!signer_matches(&valid[..2], valid.len()));
    }
}
