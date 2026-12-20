use crate::{native::*, Res};
use serde::{Deserialize, Serialize};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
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
    #[serde(skip_serializing_if = "String::is_empty")]
    pub website: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comments: String,
    pub version: String,
    pub location: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shared: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub(crate) blizzard: Option<crate::battlenet::Product>,
    #[serde(skip)]
    pub inferred_metadata: bool,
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

/// Lexical comparisons only, including after the executable has been removed.
pub(crate) fn reference_path(s: &str) -> Option<PathBuf> {
    let b = s.as_bytes();
    if b.len() < 4
        || !b[0].is_ascii_alphabetic()
        || !s[1..].starts_with(":\\")
        || s[3..].contains(['/', ':', '*', '?', '"', '<', '>', '|', '%'])
        || s.chars().any(char::is_control)
        || s[3..]
            .split('\\')
            .any(|p| p.is_empty() || p.ends_with(['.', ' ']))
    {
        return None;
    }
    Some(PathBuf::from(s.to_lowercase()))
}

fn unquote(s: &str) -> Option<&str> {
    let s = match s.strip_prefix('"') {
        Some(rest) => rest.strip_suffix('"')?,
        None => s,
    };
    (!s.contains('"')).then_some(s)
}

fn install_path(raw: &str) -> String {
    let path = expand(raw.trim_matches('"'));
    if path.contains('/') && unquote(raw).is_some() {
        let normalized = path.replace('/', "\\");
        // Only accept conventional absolute drive paths, never UNC or traversal.
        if reference_path(normalized.strip_suffix('\\').unwrap_or(&normalized)).is_some() {
            return normalized;
        }
    }
    path
}

pub(crate) fn compact(name: &str) -> String {
    name.replace([' ', '-', '_'], "").to_lowercase()
}

/// Evidence for read-only reports. Never used to authorize moving a file.
pub(crate) enum ReferenceTarget {
    Directory(PathBuf),
    Exact(PathBuf),
}

impl ReferenceTarget {
    // InstallLocation may be empty even when DisplayIcon and UninstallString
    // independently identify the same product. Only use this for read-only hints.
    pub(crate) fn product_folder_hint(app: &App) -> Option<PathBuf> {
        if app.kind != "EXE"
            || !app.location.is_empty()
            || app.inferred_metadata
            || !app.shared.is_empty()
            || app.protected
            || app.missing
        {
            return None;
        }
        let exe = Self::icon_executable(&app.icon)?;
        let folder = exe.parent()?;
        let leaf = folder.file_name()?.to_str()?;
        let label = app.name.trim();
        let base = label.strip_suffix('+').unwrap_or(label).trim_end();
        if !crate::scope::profile_product(base) {
            return None;
        }
        let product = compact(&label.replace('+', "plus"));
        if leaf != product
            || exe.file_stem()?.to_str()? != product
            || !Self::dedicated(folder, leaf)
        {
            return None;
        }
        let (uninstaller, _) = app.plan().ok()?;
        let other = reference_path(&uninstaller)?;
        if other == exe || other.parent()? != folder {
            return None;
        }
        let parent = folder.parent()?;
        let root = |name| reference_path(&crate::cleanup::envpath(name).to_string_lossy());
        [
            root("ProgramFiles"),
            root("ProgramFiles(x86)"),
            root("LOCALAPPDATA").map(|p| p.join("programs")),
        ]
        .into_iter()
        .flatten()
        .any(|path| path == parent)
        .then(|| folder.to_owned())
    }

    pub(crate) fn for_shortcut(app: &App) -> Option<Self> {
        if !app.location.is_empty() {
            return Self::identify(app);
        }
        // Some installers only publish DisplayIcon. Do not infer a directory or
        // use an uninstall command in place of the declared application binary.
        if app.inferred_metadata
            || !app.shared.is_empty()
            || !matches!(app.kind.as_str(), "EXE" | "MSI")
        {
            return None;
        }
        let exe = Self::icon_executable(&app.icon)?;
        let stem = exe.file_stem()?.to_str()?;
        let folder = exe.parent()?;
        let leaf = folder.file_name()?.to_str()?;
        if stem != app.name.trim().to_lowercase() || !Self::dedicated(folder, leaf) {
            return None;
        }
        // Allow a versioned child (Discord\app-1.0.0\Discord.exe).
        let versioned = leaf.strip_prefix("app-").is_some_and(|version| {
            version.contains('.')
                && version
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
        });
        if leaf != stem && !(versioned && folder.parent()?.file_name()? == stem) {
            return None;
        }
        Some(Self::Exact(exe))
    }

    pub(crate) fn identify(app: &App) -> Option<Self> {
        let name = app.name.trim();
        if !matches!(app.kind.as_str(), "EXE" | "MSI" | "")
            || !app.shared.is_empty()
            || !crate::cleanup::allowed_name(name)
        {
            return None;
        }
        let folder = reference_path(app.location.trim_end_matches('\\'))?;
        let leaf = folder.file_name()?.to_str()?;
        if !Self::dedicated(&folder, leaf) {
            return None;
        }
        let product = crate::scope::basic_name(name);
        if compact(leaf) == compact(product) || compact(leaf) == compact(name) {
            return Some(Self::Directory(folder));
        }

        // A shortened folder name does not authorize matching its other binaries.
        if app.inferred_metadata {
            return None;
        }
        let exe = Self::icon_executable(&app.icon)?;
        let stem = exe.file_stem()?.to_str()?;
        if exe.parent()? != folder || !Self::abbreviation(&product.to_lowercase(), leaf, stem) {
            return None;
        }
        Some(Self::Exact(exe))
    }

    // Every word must be accounted for. "VS" can stand for "Visual Studio",
    // while "Photo Editor" and "Video Editor" must remain distinct.
    fn abbreviation(product: &str, leaf: &str, stem: &str) -> bool {
        let mut title = product.split([' ', '-', '_']).filter(|s| !s.is_empty());
        let mut dir = leaf.split([' ', '-', '_']).filter(|s| !s.is_empty());
        if title.next_back() != Some(stem) || dir.next_back() != Some(stem) {
            return false;
        }
        for token in dir {
            let Some(word) = title.next() else {
                return false;
            };
            if token == word {
                continue;
            }
            let mut initials = token.chars();
            if !token.chars().all(char::is_alphabetic)
                || initials.next() != word.chars().next()
                || initials.as_str().is_empty()
                || !initials.all(|ch| title.next().is_some_and(|s| s.starts_with(ch)))
            {
                return false;
            }
        }
        title.next().is_none()
    }

    fn dedicated(folder: &Path, leaf: &str) -> bool {
        use crate::cleanup::{allowed_name, envpath};
        let root = |key| reference_path(&envpath(key).to_string_lossy());
        if !local(folder)
            || folder.components().count() < 4
            || !allowed_name(leaf)
            || matches!(
                leaf,
                "bin" | "tools" | "program files (x86)" | "apps" | "application"
            )
            || [
                "USERPROFILE",
                "APPDATA",
                "LOCALAPPDATA",
                "ProgramFiles",
                "ProgramFiles(x86)",
            ]
            .into_iter()
            .filter_map(root)
            .any(|p| p == folder)
            || [
                "WINDIR",
                "SystemRoot",
                "ProgramData",
                "PUBLIC",
                "TEMP",
                "TMP",
                "CommonProgramFiles",
                "CommonProgramFiles(x86)",
            ]
            .into_iter()
            .filter_map(root)
            .any(|p| folder.starts_with(p))
        {
            return false;
        }
        !folder.iter().any(|part| {
            matches!(
                part.to_str(),
                Some(
                    "windows"
                        | "system32"
                        | "syswow64"
                        | "windowsapps"
                        | "shared"
                        | "common"
                        | "common files"
                        | "programdata"
                        | "public"
                        | "temp"
                )
            )
        })
    }

    pub(crate) fn icon_executable(raw: &str) -> Option<PathBuf> {
        if raw.chars().any(char::is_control) {
            return None;
        }
        let icon = match raw.rsplit_once(',') {
            Some((path, index)) => {
                index.trim().parse::<i32>().ok()?;
                path
            }
            None => raw,
        };
        let exe = reference_path(unquote(icon.trim())?)?;
        let stem = exe.file_stem()?.to_str()?;
        if exe.extension()? != "exe"
            || !crate::cleanup::allowed_name(stem)
            || stem.chars().count() < 4
            || !stem.chars().all(char::is_alphanumeric)
            || stem.starts_with("unins")
            || matches!(
                stem,
                "setup"
                    | "launcher"
                    | "update"
                    | "updater"
                    | "install"
                    | "helper"
                    | "start"
                    | "application"
                    | "service"
                    | "program"
                    | "main"
                    | "tool"
                    | "tools"
                    | "runtime"
                    | "explorer"
                    | "powershell"
                    | "rundll32"
                    | "msiexec"
            )
        {
            return None;
        }
        Some(exe)
    }

    pub(crate) fn matches(&self, path: &Path) -> bool {
        match self {
            Self::Directory(dir) => path != dir && path.starts_with(dir),
            Self::Exact(exe) => path == exe,
        }
    }
}

pub fn value(k: &RegKey, name: &str) -> String {
    k.get_value::<String, _>(name)
        .unwrap_or_default()
        .trim()
        .to_string()
}
// Only display the domain, never open URLs or fetch favicons.
fn website(raw: &str) -> Option<String> {
    let url = tauri::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let domain = url.domain()?;
    (domain.len() <= 253 && domain.contains('.')).then(|| domain.to_owned())
}

#[test]
fn metadata_shows_only_a_web_domain() {
    assert_eq!(
        website("https://docs.example.org/page?key=hidden#ref").as_deref(),
        Some("docs.example.org")
    );
    for bad in [
        "file:///C:/Example",
        "https://a:b@example.org",
        "https://localhost/",
        "https://127.0.0.1",
        "shell:appsFolder",
        "",
    ] {
        assert!(website(bad).is_none());
    }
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
        // RegOverridePredefKey aliases both views of the private test hive.
        #[cfg(test)]
        if tag == "HKLM32" && std::env::var_os("PLUME_HIVE_CASE").is_some() {
            continue;
        }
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
            let install_location = value(&key, "InstallLocation");
            let mut location = install_path(&install_location);
            let declared_icon = !icon.is_empty();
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
            // A genuinely absent location permits an icon-only shortcut match.
            // Rejected or inferred paths and fallback icons do not.
            let inferred_metadata = !declared_icon
                || unquote(&install_location).is_none()
                || install_location.is_empty() != location.is_empty();
            let kind = if flag(&key, "WindowsInstaller") || raw.to_lowercase().contains("msiexec") {
                "MSI"
            } else {
                "EXE"
            };
            list.push(App {
                id: format!("{tag}:{id}"),
                name,
                publisher: value(&key, "Publisher"),
                website: website(&value(&key, "URLInfoAbout"))
                    .or_else(|| website(&value(&key, "HelpLink")))
                    .unwrap_or_default(),
                comments: value(&key, "Comments")
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(256)
                    .collect(),
                version: value(&key, "DisplayVersion"),
                location,
                inferred_metadata,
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
pub fn wait_removed(a: &App, snapshot: Option<&crate::trace::Snapshot>) -> Res<bool> {
    presence::wait_removed(a, snapshot)
}

pub fn registered(a: &App) -> Res<bool> {
    presence::registered(a)
}

pub fn recheck_removed(a: &App) -> Res<bool> {
    presence::recheck_removed(a)
}

pub fn exact_registration(a: &App) -> Res<bool> {
    presence::exact_registration(a, std::time::Duration::from_secs(5))
}

// A per-user MSI may be listed in the machine's 32-bit registry view.
// Query on inventory refresh only. Keep the actual key for all operations.
pub fn label_msi_scopes(apps: &mut [App]) {
    use windows_sys::Win32::System::ApplicationInstallationAndServicing::{
        MsiGetProductInfoW, INSTALLPROPERTY_ASSIGNMENTTYPE,
    };
    for app in apps.iter_mut().filter(|a| a.kind == "MSI") {
        let Some((tag, code)) = app.id.split_once(':') else {
            continue;
        };
        if !guid(code) {
            continue;
        }
        let code: Vec<_> = code.encode_utf16().chain([0]).collect();
        let mut buf = [0u16; 2];
        let mut len = buf.len() as u32;
        // The property is one digit plus a terminator. On success len excludes it.
        let status = unsafe {
            MsiGetProductInfoW(
                code.as_ptr(),
                INSTALLPROPERTY_ASSIGNMENTTYPE,
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        if status == 0 && len == 1 {
            if let Some(label) = assignment_label(tag, buf[0]) {
                app.scope = label.into();
            }
        }
    }
}

fn assignment_label(tag: &str, digit: u16) -> Option<&'static str> {
    match (tag, char::from_u32(u32::from(digit))?) {
        ("HKLM32", '0') => Some("Session · 32 bits"),
        ("HKLM32", '1') => Some("PC · 32 bits"),
        ("HKCU" | "HKLM", '0') => Some("Session"),
        ("HKCU" | "HKLM", '1') => Some("PC"),
        _ => None,
    }
}

pub(crate) fn guid(s: &str) -> bool {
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
        let code = if logi::product(app) {
            logi::launch(app)?
        } else {
            shell(&program, &params, true)?
        };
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
pub(crate) fn code_fixture() -> App {
    App {
        name: "Microsoft Visual Studio Code (User)".into(),
        kind: "EXE".into(),
        location: r"C:\Programs\Microsoft VS Code\".into(),
        icon: r#""C:\Programs\Microsoft VS Code\Code.exe",0"#.into(),
        ..App::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn msi_assignment_preserves_the_registry_view() {
        assert_eq!(
            assignment_label("HKLM32", '0' as u16),
            Some("Session · 32 bits")
        );
        assert_eq!(assignment_label("HKLM32", '1' as u16), Some("PC · 32 bits"));
        assert_eq!(assignment_label("HKLM", '0' as u16), Some("Session"));
        assert_eq!(assignment_label("HKLM", '1' as u16), Some("PC"));
        assert_eq!(assignment_label("HKLM", '2' as u16), None);
        assert_eq!(assignment_label("Other", '1' as u16), None);
    }
    #[test]
    fn abbreviated_names_account_for_all_words() {
        let identify = |name: &str, leaf: &str| {
            ReferenceTarget::identify(&App {
                name: name.into(),
                location: format!(r"C:\Programs\{leaf}"),
                icon: format!(r"C:\Programs\{leaf}\Editor.exe,0"),
                ..code_fixture()
            })
        };
        assert!(matches!(
            identify("Acme Video Studio Editor", "Acme VS Editor"),
            Some(ReferenceTarget::Exact(_))
        ));
        for (name, leaf) in [
            ("Acme Video Editor", "Acme Photo Editor"),
            ("Acme Video Editor", "Acme V Editor"),
            ("Acme Video Editor", "Editor"),
            ("Acme Video Studio Editor", "Acme SV Editor"),
            ("Acme Video Studio Pro Editor", "Acme VS Editor"),
            ("Acme Video Studio Editor", "Acme VS Pro Editor"),
        ] {
            assert!(identify(name, leaf).is_none());
        }
    }

    #[test]
    fn conventional_install_location_accepts_forward_slashes() {
        let app = App {
            location: install_path(r#""C:/Programs/Microsoft VS Code/""#),
            ..code_fixture()
        };
        assert_eq!(app.location, code_fixture().location);
        assert!(matches!(
            ReferenceTarget::identify(&app),
            Some(ReferenceTarget::Exact(_))
        ));
        for path in [
            "//server/share/App",
            "C:/Programs/../Other",
            "C:/Programs/App:stream",
            "C:relative/path",
        ] {
            assert!(!local(Path::new(&install_path(path))));
        }
    }

    #[test]
    fn compact_folder_requires_the_product_name_and_both_declared_executables() {
        let dir = crate::cleanup::envpath("ProgramFiles").join("PolarisStudioPlus");
        let app = App {
            kind: "EXE".into(),
            name: "Polaris Studio+".into(),
            icon: format!(r"{}\PolarisStudioPlus.exe,0", dir.display()),
            uninstall: format!(
                r#""{}\PolarisStudioPlus_helper.exe" --remove"#,
                dir.display()
            ),
            ..App::default()
        };
        assert_eq!(
            ReferenceTarget::product_folder_hint(&app),
            reference_path(&dir.to_string_lossy())
        );
        for invalid in [
            App {
                name: "Polaris Studio".into(),
                ..app.clone()
            },
            App {
                name: "Polaris Studio++".into(),
                ..app.clone()
            },
            App {
                icon: format!(r"{}\Other.exe", dir.display()),
                ..app.clone()
            },
            App {
                uninstall: format!(r#""{}\PolarisStudioPlus.exe""#, dir.display()),
                ..app.clone()
            },
            App {
                uninstall: r"C:\Other\remove.exe".into(),
                ..app.clone()
            },
            App {
                inferred_metadata: true,
                ..app.clone()
            },
            App {
                shared: "Second".into(),
                ..app.clone()
            },
            App {
                protected: true,
                ..app.clone()
            },
            App {
                location: dir.to_string_lossy().into(),
                ..app.clone()
            },
        ] {
            assert!(ReferenceTarget::product_folder_hint(&invalid).is_none());
        }
    }

    #[test]
    fn icon_requires_independent_unambiguous_metadata() {
        for icon in [
            r"C:\Programs\Microsoft VS Code\Code.exe,0",
            r#""C:\Programs\Microsoft VS Code\Code.exe", -42"#,
        ] {
            let app = App {
                icon: icon.into(),
                ..code_fixture()
            };
            assert!(matches!(
                ReferenceTarget::identify(&app),
                Some(ReferenceTarget::Exact(_))
            ));
        }
        for icon in [
            r"C:\Other\Microsoft VS Code\Code.exe",
            r"C:\Programs\Microsoft VS Code\bin\Code.exe",
            r"C:\Programs\Microsoft VS Code\..\Code.exe",
            r"C:\Programs\Microsoft VS Code\Code.dll,0",
            r"C:\Programs\Microsoft VS Code\Code.exe,0 --extra",
            r#""C:\Programs\Microsoft VS Code\Code.exe" --extra"#,
            r#""C:\Programs\Microsoft VS Code\Code.exe,0"#,
            r"C:\Programs\Microsoft VS Code\Barcode.exe",
            r"C:\Programs\Microsoft VS Code\helper.exe",
        ] {
            let app = App {
                icon: icon.into(),
                ..code_fixture()
            };
            assert!(ReferenceTarget::identify(&app).is_none());
        }
        for location in [
            r"C:\Windows\Microsoft VS Code",
            r"C:\Program Files\Common Files\Microsoft VS Code",
            r"C:\Users\Public\Microsoft VS Code",
            r"C:\Programs\Other Code",
            r"C:\Programs\Shared",
            r"\\server\Programs\Microsoft VS Code",
        ] {
            let app = App {
                location: location.into(),
                icon: format!(r"{location}\Code.exe,0"),
                ..code_fixture()
            };
            assert!(ReferenceTarget::identify(&app).is_none());
        }
        let inferred = App {
            inferred_metadata: true,
            ..code_fixture()
        };
        assert!(ReferenceTarget::identify(&inferred).is_none());
        let shared = App {
            shared: "Other product".into(),
            ..code_fixture()
        };
        assert!(ReferenceTarget::identify(&shared).is_none());
    }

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
