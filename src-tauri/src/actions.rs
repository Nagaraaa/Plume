use crate::{cleanup, data, native::*, Res};
use std::path::Path;
pub fn tools(id: &str) -> Res<()> {
    let sys = system();
    let local = |s: &str| sys.join(s).display().to_string();
    let file = match id {
        "settings" => "ms-settings:appsfeatures".to_string(),
        "startup" => "ms-settings:startupapps".to_string(),
        "storage" => "ms-settings:storagesense".to_string(),
        "temp" => "ms-settings:storagesense".to_string(),
        "restore" => local("SystemPropertiesProtection.exe"),
        // A fixed support page, never a URL from a registry entry or the WebView.
        "riot-vanguard" => {
            "https://support.riotgames.com/fr-fr/riot/performance/uninstall-and-disable-vanguard"
                .into()
        }
        "manager" => local("Taskmgr.exe"),
        "programs" => local("appwiz.cpl"),
        "services" => local("services.msc"),
        "monitor" => local("resmon.exe"),
        "disk" => local("cleanmgr.exe"),
        "info" => local("msinfo32.exe"),
        "partitions" => local("diskmgmt.msc"),
        "optimize" => local("dfrgui.exe"),
        "scheduler" => local("taskschd.msc"),
        "resources" => local("perfmon.exe"),
        "stability" => return shell(&local("perfmon.exe"), "/rel", false).map(|_| ()),
        "recovery" => local("rstrui.exe"),
        "updates" => "ms-settings:windowsupdate-history".into(),
        "defaultapps" => "ms-settings:defaultapps".into(),
        "fileoptions" => return shell(&local("control.exe"), "folders", false).map(|_| ()),
        "event" => local("eventvwr.msc"),
        "components" => local("OptionalFeatures.exe"),
        "drivers" => local("devmgmt.msc"),
        "vault" => cleanup::vault_folder()?,
        "data" => data()?.display().to_string(),
        "startupFolder" => cleanup::envpath("APPDATA")
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup")
            .display()
            .to_string(),
        _ => return Err("Outil inconnu.".into()),
    };
    shell(&file, "", false).map(|_| ())
}
pub fn reveal(path: &Path) -> Res<()> {
    if !local(path) || !path.exists() {
        return Err("Emplacement introuvable.".into());
    }
    let explorer = system().parent().unwrap().join("explorer.exe");
    shell(
        &explorer.display().to_string(),
        &format!("/select,\"{}\"", path.display()),
        false,
    )
    .map(|_| ())
}
pub fn csv_field(s: &str) -> String {
    let clean = s.replace(['\r', '\n', '\t'], " ").replace('"', "\"\"");
    let escape = if clean.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{escape}{clean}\"")
}
pub fn confirm(title: &str, description: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(description)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}
#[test]
fn export_protects_formulas() {
    assert_eq!(csv_field(" =1;2"), "\"' =1;2\"");
    assert_eq!(csv_field("A\"b"), "\"A\"\"b\"");
}
