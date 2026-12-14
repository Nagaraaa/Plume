use crate::{cleanup, data, i18n::Lang, native::*, Res};
use std::path::Path;

// Only fixed support articles. Neither the registry nor the WebView supplies a URL.
fn support_page(id: &str) -> Option<&'static str> {
    Some(match id {
        "riot-vanguard" => {
            "https://support.riotgames.com/fr-fr/riot/performance/uninstall-and-disable-vanguard"
        }
        "adobe-creative-cloud" => {
            "https://helpx.adobe.com/fr/creative-cloud/apps/manage-apps/creative-cloud-desktop-app/uninstall-creative-cloud-desktop-app.html"
        }
        "mcafee-uninstall" => "https://www.mcafee.com/support/s/article/000001616?language=fr",
        "norton-uninstall" => "https://support.norton.com/sp/fr/fr/home/current/solutions/v15972972",
        "autodesk-uninstall" => {
            "https://www.autodesk.com/fr/support/download-install/individuals/manage/uninstall-autodesk-software"
        }
        _ => return None,
    })
}

pub fn tools(id: &str) -> Res<()> {
    if id == "plume-releases" {
        return shell("https://github.com/Nagaraaa/Plume/releases", "", false).map(|_| ());
    }
    if let Some(page) = support_page(id) {
        return shell(page, "", false).map(|_| ());
    }
    let sys = system();
    let local = |s: &str| sys.join(s).display().to_string();
    let file = match id {
        "settings" => "ms-settings:appsfeatures".to_string(),
        "startup" => "ms-settings:startupapps".to_string(),
        "storage" => "ms-settings:storagesense".to_string(),
        "temp" => "ms-settings:storagesense".to_string(),
        "restore" => local("SystemPropertiesProtection.exe"),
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
fn confirmation_buttons(lang: Lang) -> rfd::MessageButtons {
    // RFD's Windows TaskDialog defaults to the first custom button. Enter must cancel.
    rfd::MessageButtons::OkCancelCustom(
        lang.text("Annuler", "Cancel").into(),
        lang.text("Confirmer", "Confirm").into(),
    )
}
fn accepted(lang: Lang, answer: rfd::MessageDialogResult) -> bool {
    matches!(answer, rfd::MessageDialogResult::Custom(text) if text == lang.text("Confirmer", "Confirm"))
}
pub fn confirm(lang: Lang, title: &str, description: &str) -> bool {
    if let Some(answer) = crate::confirmation::ask(lang, title, description) {
        return answer;
    }
    // Keep Windows' own dialog in High Contrast and if the themed one cannot open.
    let answer = rfd::MessageDialog::new()
        .set_title(title)
        .set_description(description)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(confirmation_buttons(lang))
        .show();
    accepted(lang, answer)
}
#[test]
fn only_the_explicit_second_button_confirms() {
    use rfd::MessageDialogResult::{Cancel, Custom, No, Ok, Yes};
    for lang in [Lang::Fr, Lang::En] {
        let rfd::MessageButtons::OkCancelCustom(first, second) = confirmation_buttons(lang) else {
            panic!("Expected two localized confirmation buttons");
        };
        assert_eq!(first, lang.text("Annuler", "Cancel"));
        assert!(accepted(lang, Custom(second)));
        for answer in [Custom(first), Cancel, No, Yes, Ok, Custom(String::new())] {
            assert!(!accepted(lang, answer));
        }
    }
}
#[test]
fn support_pages_are_fixed_and_reject_arbitrary_urls() {
    for (id, origin) in [
        ("riot-vanguard", "https://support.riotgames.com/"),
        ("adobe-creative-cloud", "https://helpx.adobe.com/"),
        ("mcafee-uninstall", "https://www.mcafee.com/"),
        ("norton-uninstall", "https://support.norton.com/"),
        ("autodesk-uninstall", "https://www.autodesk.com/"),
    ] {
        assert!(support_page(id).unwrap().starts_with(origin));
        assert!(support_page(&format!("{id}?redirect=example.org")).is_none());
    }
    for other in ["", "https://helpx.adobe.com/", "file:///test", "norton"] {
        assert!(support_page(other).is_none());
    }
}

#[test]
fn export_protects_formulas() {
    assert_eq!(csv_field(" =1;2"), "\"' =1;2\"");
    assert_eq!(csv_field("A\"b"), "\"A\"\"b\"");
}
