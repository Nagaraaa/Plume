use crate::{native::*, Res};
use serde::{Deserialize, Serialize};
use std::{os::windows::process::CommandExt, path::Path, process::Command};
use winreg::{enums::*, RegKey, HKEY};
#[path = "presence.rs"]
mod presence;
const APPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct App {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub location: String,
    pub family: String,
    pub protected: bool,
    pub missing: bool,
    #[serde(rename = "canHide")]
    pub can_hide: bool,
    pub repairable: bool,
    pub kind: String,
    pub scope: String,
    pub when: String,
    pub bytes: u64,
    pub key: String,
    pub uninstall: String,
    pub icon: String,
}
impl App {
    pub fn folder(&self) -> Option<&Path> {
        let p = Path::new(&self.location);
        if local(p) && p.is_dir() {
            Some(p)
        } else {
            None
        }
    }
    pub fn plan(&self) -> Res<(String, String)> {
        if self.protected {
            return Err("Application protégée ou sans désinstalleur.".into());
        }
        if self.kind == "Store" {
            return Ok((
                "Remove-AppxPackage".into(),
                self.id.trim_start_matches("store:").into(),
            ));
        }
        parse(&self.uninstall)
    }
}
pub fn value(k: &RegKey, name: &str) -> String {
    k.get_value::<String, _>(name)
        .unwrap_or_default()
        .trim()
        .to_string()
}
fn flag(k: &RegKey, name: &str) -> bool {
    k.get_value::<u32, _>(name).unwrap_or_default() == 1
}
pub fn roots() -> [(HKEY, u32, &'static str, &'static str); 3] {
    [
        (HKEY_CURRENT_USER, KEY_WOW64_64KEY, "HKCU", "Session"),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY, "HKLM", "PC"),
        (
            HKEY_LOCAL_MACHINE,
            KEY_WOW64_32KEY,
            "HKLM32",
            "PC · 32 bits",
        ),
    ]
}
pub fn desktop() -> Vec<App> {
    let mut list = Vec::new();
    for (root, view, tag, scope) in roots() {
        let Ok(keys) = RegKey::predef(root).open_subkey_with_flags(APPS, KEY_READ | view) else {
            continue;
        };
        for id in keys.enum_keys().flatten() {
            let Ok(key) = keys.open_subkey_with_flags(&id, KEY_READ | view) else {
                continue;
            };
            let name = value(&key, "DisplayName");
            if name.is_empty()
                || flag(&key, "SystemComponent")
                || !value(&key, "ParentKeyName").is_empty()
                || matches!(
                    value(&key, "ReleaseType").as_str(),
                    "Update" | "Security Update" | "Hotfix"
                )
            {
                continue;
            }
            let raw = expand(&value(&key, "UninstallString"));
            let install = value(&key, "InstallDate");
            let when = chrono::NaiveDate::parse_from_str(&install, "%Y%m%d")
                .map(|d| d.to_string())
                .unwrap_or_default();
            let mut icon = expand(&value(&key, "DisplayIcon"));
            let mut location = expand(value(&key, "InstallLocation").trim_matches('"'));
            let plan = parse(&raw);
            let missing=plan.as_ref().is_ok_and(|(file,_)|matches!(std::fs::metadata(file),Err(e) if e.kind()==std::io::ErrorKind::NotFound));
            let repairable = !flag(&key, "NoRepair")
                && plan.as_ref().is_ok_and(|(file, _)| {
                    file.eq_ignore_ascii_case(&system().join("msiexec.exe").display().to_string())
                });
            let protected =
                key.get_value::<u32, _>("NoRemove").unwrap_or(0) != 0 || plan.is_err() || missing;
            if let Ok((exe, _)) = plan {
                if !exe.to_lowercase().ends_with("msiexec.exe") {
                    if location.is_empty()
                        && Path::new(&exe).file_name().is_some_and(|s| {
                            s.to_string_lossy().to_lowercase().starts_with("unins")
                        })
                    {
                        if let Some(p) = Path::new(&exe).parent() {
                            location = p.display().to_string();
                        }
                    }
                    if icon.is_empty() {
                        icon = exe
                    }
                }
            }
            if !local(Path::new(&location)) {
                location.clear()
            }
            let kind = if flag(&key, "WindowsInstaller") || raw.to_lowercase().contains("msiexec") {
                "MSI"
            } else {
                "EXE"
            };
            list.push(App {
                id: format!("{tag}:{id}"),
                name,
                publisher: value(&key, "Publisher"),
                version: value(&key, "DisplayVersion"),
                location,
                kind: kind.into(),
                scope: scope.into(),
                when,
                bytes: key.get_value::<u32, _>("EstimatedSize").unwrap_or(0) as u64 * 1024,
                key: format!(
                    r"{}\{}\{}",
                    if tag == "HKCU" { "HKCU" } else { "HKLM" },
                    if tag == "HKLM32" {
                        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
                    } else {
                        APPS
                    },
                    id
                ),
                icon,
                uninstall: raw,
                protected,
                missing,
                can_hide: missing
                    && tag == "HKCU"
                    && kind == "EXE"
                    && crate::registry::can_flag(&key),
                repairable,
                ..Default::default()
            });
        }
    }
    list
}
pub fn powershell(script: &str, pkg: Option<&str>) -> Res<String> {
    let mut c = Command::new(system().join(r"WindowsPowerShell\v1.0\powershell.exe"));
    c.creation_flags(0x08000000).args([
        "-NonInteractive",
        "-NoLogo",
        "-NoProfile",
        "-Command",
        script,
    ]);
    if let Some(v) = pkg {
        c.env("PLUME_TARGET", v);
    }
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Échec du service Windows. Vérifiez les autorisations et fermez l’application concernée.".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .trim_start_matches('\u{feff}')
        .to_owned())
}
pub fn store() -> Res<Vec<App>> {
    let text = powershell(include_str!("store.ps1"), None)?;
    let mut apps: Vec<App> = serde_json::from_str(&text)
        .map_err(|_| "Inventaire Microsoft Store indisponible.".to_string())?;
    for a in &mut apps {
        a.kind = "Store".into();
        a.scope = "Session".into();
    }
    Ok(apps)
}

/// Confirm the disappearance of a Windows registration, not the removal of its files.
pub fn wait_removed(a: &App) -> Res<bool> {
    presence::wait_removed(a)
}

fn guid(s: &str) -> bool {
    s.len() == 38
        && s.bytes().enumerate().all(|(i, c)| match i {
            0 => c == b'{',
            37 => c == b'}',
            9 | 14 | 19 | 24 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}
pub fn parse(input: &str) -> Res<(String, String)> {
    let invalid = "Commande non prise en charge. Utilisez les paramètres Windows.".to_owned();
    let raw = input.trim();
    if raw.contains(['\0', '\r', '\n']) {
        return Err(invalid);
    }
    let (path, tail) = if let Some(part) = raw.strip_prefix('"') {
        part.split_once('"').ok_or_else(|| invalid.clone())?
    } else if raw.to_ascii_lowercase().starts_with("msiexec ") {
        ("msiexec", &raw[7..])
    } else {
        let at = raw
            .to_ascii_lowercase()
            .find(".exe")
            .ok_or_else(|| invalid.clone())?
            + 4;
        raw.split_at(at)
    };
    if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
        return Err(invalid);
    }
    let lower = path.to_ascii_lowercase();
    if path.contains('/')
        || path
            .split('\\')
            .any(|p| p == ".." || p.ends_with('.') || p.ends_with(' '))
    {
        return Err(invalid);
    }
    let fname = lower.rsplit('\\').next().unwrap_or("");
    if matches!(fname, "msiexec" | "msiexec.exe") {
        // Always use the actual Windows installer, only with a valid product code.
        let open = tail.find('{').ok_or_else(|| invalid.clone())?;
        let code = tail.get(open..open + 38).ok_or_else(|| invalid.clone())?;
        if !guid(code)
            || !matches!(
                tail[..open].trim().to_ascii_lowercase().as_str(),
                "/i" | "/x" | "/uninstall" | "-x" | "-i"
            )
        {
            return Err(invalid);
        }
        return Ok((
            system().join("msiexec.exe").display().to_string(),
            format!("/x {code} /norestart"),
        ));
    }
    if !local(Path::new(path))
        || !lower.ends_with(".exe")
        || matches!(
            fname,
            "cmd.exe"
                | "powershell.exe"
                | "pwsh.exe"
                | "wscript.exe"
                | "cscript.exe"
                | "rundll32.exe"
                | "reg.exe"
                | "mshta.exe"
                | "explorer.exe"
                | "regsvr32.exe"
                | "conhost.exe"
                | "wt.exe"
        )
    {
        return Err(invalid);
    }
    Ok((path.into(), tail.trim().into()))
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Completed,
    RestartRequested,
}
pub fn launch(app: &App) -> Res<Outcome> {
    let (program, params) = app.plan()?;
    if app.kind == "Store" {
        powershell(
            r#"$ErrorActionPreference='Stop'
        $target=@(Get-AppxPackage -PackageTypeFilter Main | Where-Object { $_.PackageFullName -eq $env:PLUME_TARGET -and !$_.NonRemovable -and !$_.IsFramework -and $_.SignatureKind -ne 'System' })
        if ($target.Count -ne 1) {throw 'App indisponible'}
        Remove-AppxPackage -Package $target[0].PackageFullName -ErrorAction Stop"#,
            Some(&params),
        )?;
    } else {
        if !Path::new(&program).is_file() {
            return Err("Désinstalleur introuvable. Essayez la recherche de résidus.".into());
        }
        let code = shell(&program, &params, true)?;
        match code {
            1602 => return Err("Désinstallation annulée.".into()),
            3010 | 1641 => return Ok(Outcome::RestartRequested),
            0 => (),
            _ => return Err(format!("Le désinstalleur a renvoyé le code {code}.")),
        }
    }
    Ok(Outcome::Completed)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn msi_arguments() {
        let g = "{12345678-ABCD-E012-9012-1234567890AB}";
        for exe in [
            "msiexec",
            "MSIEXEC.EXE",
            r#""C:\Windows\System32\msiexec.exe""#,
        ] {
            let (_, args) = parse(&format!("{exe} /I{g} /quiet")).unwrap();
            assert_eq!(args, format!("/x {g} /norestart"))
        }
    }
    #[test]
    fn deny_invalid() {
        for raw in [
            "msiexec /x {bad}",
            r"C:\Windows\System32\cmd.exe /c other",
            r"\\example\unins.exe",
            "uninstall.exe",
            "a.bat",
            "",
            r"C:\a.exeOther",
        ] {
            assert!(parse(raw).is_err(), "{raw}")
        }
    }
    #[test]
    fn native_fixture_exit_codes_and_arguments() {
        // This fixture never uninstalls anything and accepts only our test arguments.
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("qa")
            .join(crate::stamp());
        let dir = root.join("Espace Plume");
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("PlumeFixture.exe");
        let fixture = dir.join("Fixture.cs");
        std::fs::write(&fixture,r#"class Probe {
            public static int Main(string[] args) {
                if(args.Length!=2 || args[0]!="two words")return 51;
                switch(args[1]){case "ok":return 0; case "cancel":return 1602;case "restart":return 3010;default:return 77;}
            }
        }"#).unwrap();
        let compiler = system()
            .parent()
            .unwrap()
            .join(r"Microsoft.NET\Framework64\v4.0.30319\csc.exe");
        let status = Command::new(compiler)
            .args(["/nologo", "/target:winexe"])
            .creation_flags(0x08000000)
            .arg(format!("/out:{}", program.display()))
            .arg(&fixture)
            .status()
            .unwrap();
        assert!(status.success());
        let run = |kind: &str| {
            launch(&App {
                kind: "EXE".into(),
                uninstall: format!(r#""{}" "two words" {kind}"#, program.display()),
                ..App::default()
            })
        };
        assert_eq!(run("ok"), Ok(Outcome::Completed));
        assert!(run("cancel").unwrap_err().contains("annul"));
        assert_eq!(run("restart"), Ok(Outcome::RestartRequested));
        assert!(run("unknown").unwrap_err().contains("77"));
    }
    #[test]
    fn missing_file_is_never_executed() {
        let a = App {
            uninstall: format!(r"C:\PlumeFakeMissing-{}\probe.exe", crate::stamp()),
            ..App::default()
        };
        assert!(launch(&a).unwrap_err().contains("introuvable"));
        assert!(App {
            protected: true,
            ..a
        }
        .plan()
        .is_err());
    }
    #[test]
    fn quoted() {
        let raw = r#""C:\Program Files\Plume\remove.exe" /mode "one two""#;
        assert_eq!(parse(raw).unwrap().1, r#"/mode "one two""#)
    }
}
