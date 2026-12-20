//! Only profiles in their initial state. Every child is pinned, included in
//! the digest and checked again at transfer. Never open a live SQLite database.
use super::{
    empty_install, fingerprint, hex, inventory, App, BTreeMap, Digest, File, Path, PathBuf,
    Product, Read, Sha256,
};
use crate::{cleanup, registry::value};

const NOMACS: &str = "{793004FB-425B-4AE8-AC3F-6DD1A4FF3F53}";
const GIT_EXT: &str = "{5530254F-DCAC-4C82-BD4B-F54D76024929}";

pub(super) fn msi(app: &App) -> Option<Product> {
    if matches!(app.name.as_str(), "KeePassXC" | "mRemoteNG") {
        value::msi_code(app)?;
        return match (
            app.id.as_str(),
            app.name.as_str(),
            app.publisher.as_str(),
            app.version.as_str(),
        ) {
            (
                "HKLM:{7B154FB8-DD64-452C-9B09-64AD98205DE1}",
                "KeePassXC",
                "KeePassXC Team",
                "2.8.0",
            ) if app.scope == "PC" => Some(Product::KeePassXc),
            (
                "HKLM32:{381B1560-3850-4E80-BD01-781486364F7B}",
                "mRemoteNG",
                "Next Generation Software",
                "1.76.20.24615",
            ) if app.scope == "PC · 32 bits" => Some(Product::MRemote),
            _ => None,
        };
    }
    if !app.id.starts_with("HKLM:") || !app.location.is_empty() {
        return None;
    }
    value::msi_code(app)?;
    match (
        app.name.as_str(),
        app.publisher.as_str(),
        app.version.as_str(),
    ) {
        ("nomacs - Image Lounge", "TU Wien", "3.22.5") => Some(Product::Nomacs),
        ("Git Extensions 7.2.1.7", "Git Extensions Team", "7.2.1.7") => {
            Some(Product::GitExtensions)
        }
        _ => None,
    }
}

fn component(product: Product) -> Option<(&'static str, &'static str, bool)> {
    match product {
        Product::Nomacs | Product::Theme => Some((NOMACS, r"nomacs\bin\nomacs.exe", true)),
        Product::GitExtensions => Some((GIT_EXT, r"GitExtensions\GitExtensions.exe", false)),
        Product::KeePassXc => Some((
            "{3C377483-041E-5086-8C81-CCE8B9E49F63}",
            r"KeePassXC\KeePassXC.exe",
            false,
        )),
        Product::MRemote => Some((
            "{9CC576E0-C6C4-51D7-98B2-0E13BC460DDF}",
            r"mremoteng\mremoteng.exe",
            false,
        )),
        _ => None,
    }
}

pub(super) fn removed(product: Product) -> bool {
    component(product).is_none_or(|(id, _, _)| value::unclaimed(id))
}

pub(super) fn executable(app: &App, product: Product, root: &Path) -> Option<PathBuf> {
    let (id, file, user) = component(product)?;
    let exe = inventory::reference_path(root.join(file).to_str()?)?;
    if product == Product::KeePassXc
        && inventory::reference_path(app.location.trim_end_matches('\\'))?.as_path()
            != exe.parent()?
    {
        return None;
    }
    (cleanup::plain(&exe)
        && exe.is_file()
        && fingerprint::valid_path(&exe)
        && value::component_owned(app, id, &exe, user))
    .then_some(exe)
}

// XnView MP 1.12.4.0, fresh catalogue (only built-in categories), no images,
// folders or thumbnails. Different page content or a sidecar vetoes the folder.
const CATALOG: &str = "636725adf057f134a0e79c701427440139b5129085fb035f6bfad0cad8c4d00f";
const THUMBS: &str = "c93cb32cdb4ef06f74e4a3628888abc228754cf3c9d68e9b1fd9dc590f5750fa";
// Git Extensions' single default TelemetryEnabled=True XML entry. Also
// preserve explicit opt-outs, recent repositories and any additional setting.
const INITIAL_XML: &str = "b2a7710d391a1c7a523b41ce852c2e3d920aa2bb311954ddb3d24299a6c7bace";
// Sorted (name, NUL, SHA256) of the ten generated default nomacs theme icons.
// The random theme directory is normalized here, never in the backup digest.
const ICONS: &str = "925e928795ba9ad69a9a89c105de60487a97a46cd437987011f333ee1d7b8567";
// Empty Kate session plus the 18 built-in tool definitions, sorted as
// (relative name, NUL, SHA256). Even one saved session vetoes this layout.
const KATE: &str = "bd735c02dde97638e26e30bc5c9b4241646b989e943e5d453f619f05018e7fca";
const KEE_INI: &str = "cfa04f3004eafb2bda8c61574de3086244a0c99147dee4d2ecd55daa7fc43d9b";
// The .NET configuration under Local only. Roaming may contain connections.
const REMOTE_CONFIG: &str = "f5ae466d776c396de6d7c1be910510da452c0d3ebc2f817f109fc3e42ebdec9b";
const REMOTE_PATH: &str =
    r"mRemoteNG.exe_Url_pjpxdehxpaaorqg2thmuhl11a34i3ave\1.76.20.24615\user.config";

fn initial_ini(data: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(data) else {
        return false;
    };
    let Some((date, uuid)) = s
        .strip_prefix("[Start]\r\npromo\\gallery1=1\r\nlastCheck=@Variant(\\0\\0\\0\\xe")
        .and_then(|s| s.strip_suffix("\r\n"))
        .and_then(|s| s.split_once(")\r\n\r\n[%General]\r\nuuid="))
    else {
        return false;
    };
    date.strip_prefix(r"\0%\x")
        .and_then(|bytes| bytes.split_once(r"\x"))
        .is_some_and(|(hi, lo)| {
            [hi, lo]
                .iter()
                .all(|n| n.len() == 2 && n.bytes().all(|c| c.is_ascii_hexdigit()))
        })
        && inventory::guid(uuid)
}

fn allowed(product: Product, file: &str, data: &[u8]) -> bool {
    match (product, file) {
        (Product::KeePassXc, "keepassxc.ini") => hex(&Sha256::digest(data)) == KEE_INI,
        (Product::MRemote, REMOTE_PATH) => hex(&Sha256::digest(data)) == REMOTE_CONFIG,
        (Product::Nomacs, r"Image Lounge\settings.ini") => {
            data == b"[General]\r\nfirstTime=false\r\n"
        }
        (Product::GitExtensions, r"GitExtensions\GitExtensions.settings") => {
            hex(&Sha256::digest(data)) == INITIAL_XML
        }
        (Product::XnView, "xnview.ini") => initial_ini(data),
        (Product::XnView, "XnView.db") => hex(&Sha256::digest(data)) == CATALOG,
        (Product::XnView, "Thumb.db") => hex(&Sha256::digest(data)) == THUMBS,
        _ => false,
    }
}

fn folder(product: Product, name: &str) -> bool {
    match product {
        Product::Nomacs => name == "Image Lounge",
        Product::Kate => matches!(name, "sessions" | "externaltools" | "lspclient"),
        Product::MRemote => Path::new(REMOTE_PATH)
            .ancestors()
            .skip(1)
            .any(|p| p == Path::new(name)),
        Product::GitExtensions => name == "GitExtensions",
        Product::Theme => name
            .strip_prefix("theme-")
            .is_some_and(|s| s.len() == 6 && s.bytes().all(|c| c.is_ascii_alphanumeric())),
        _ => false,
    }
}

pub(super) fn hash(product: Product, path: &Path) -> Option<String> {
    if !empty_install::no_streams(path) {
        return None;
    }
    let mut manifest = BTreeMap::new();
    let mut parent = None;
    let mut folders = 0;
    let mut files = 0;
    let count = match product {
        Product::XnView => 3,
        Product::Theme => 10,
        Product::Kate => 19,
        _ => 1,
    };
    let hash = fingerprint::checked_tree(path, 512 * 1024, |relative, directory| {
        let name = relative.to_str()?;
        let file = path.join(relative);
        if directory {
            // nomacs creates this empty directory on first launch. It stays
            // in the tree digest. No file or subdirectory below it is accepted.
            if product == Product::Nomacs && name == r"Image Lounge\translations" {
                return empty_install::no_streams(&file).then_some(true);
            }
            if !folder(product, name) || !empty_install::no_streams(&file) {
                return None;
            }
            folders += 1;
            if matches!(product, Product::Kate | Product::MRemote) {
                return Some(true);
            }
            if parent.is_some() {
                return None;
            }
            parent = Some(relative.to_owned());
            return Some(true);
        }
        files += 1;
        if files > count || !fingerprint::unnamed_only(&file) {
            return None;
        }
        let limit = match (product, name) {
            (Product::XnView, "Thumb.db" | "XnView.db") => 320 * 1024,
            (Product::Kate, "anonymous.katesession") => 4117,
            (Product::Kate, _)
                if relative.parent()? == Path::new("externaltools") && name.ends_with(".ini") =>
            {
                1024
            }
            (Product::MRemote, REMOTE_PATH) => 3612,
            (Product::KeePassXc, "keepassxc.ini") => 28,
            (Product::Kate | Product::KeePassXc | Product::MRemote, _) => return None,
            _ => 1024,
        };
        let mut bytes = Vec::new();
        File::open(file)
            .ok()?
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.is_empty() || bytes.len() as u64 > limit {
            return None;
        }
        if product == Product::Theme {
            let leaf = relative.file_name()?.to_str()?;
            if relative.parent()? != parent.as_deref()? || !leaf.ends_with(".svg") {
                return None;
            }
            manifest.insert(leaf.to_owned(), Sha256::digest(&bytes));
        } else if product == Product::Kate {
            manifest.insert(name.to_owned(), Sha256::digest(&bytes));
        } else if !allowed(product, name, &bytes) {
            return None;
        }
        Some(true)
    })
    .ok()?;
    if files != count
        || (product == Product::Kate && folders != 3)
        || (product == Product::MRemote && folders != 2)
    {
        return None;
    }
    if matches!(product, Product::Theme | Product::Kate) {
        let mut signature = Sha256::new();
        for (name, digest) in manifest {
            signature.update(name);
            signature.update([0]);
            signature.update(digest);
        }
        let expected = if product == Product::Theme {
            ICONS
        } else {
            KATE
        };
        if hex(&signature.finalize()) != expected {
            return None;
        }
    }
    Some(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modified_catalogues_and_user_preferences_are_never_defaults() {
        assert!(!allowed(Product::KeePassXc, "keepassxc.ini", &[0; 28]));
        assert!(!allowed(Product::MRemote, REMOTE_PATH, &[0; 3612]));
        assert!(!allowed(Product::MRemote, "confCons.xml", b"connections"));
        assert!(!folder(Product::Kate, r"sessions\personal"));
        assert!(!folder(Product::MRemote, "Shared"));
        let ini="[Start]\r\npromo\\gallery1=1\r\nlastCheck=@Variant(\\0\\0\\0\\xe\\0%\\x8e\\xd1)\r\n\r\n[%General]\r\nuuid={11111111-2222-3333-4444-555555555555}\r\n";
        assert!(initial_ini(ini.as_bytes()));
        assert!(!initial_ini(
            format!("{ini}recent=family.jpg\r\n").as_bytes()
        ));
        assert!(!allowed(Product::XnView, "Thumb.db", b"SQLite format 3\0"));
        assert!(!allowed(Product::XnView, "XnView.db", b"SQLite format 3\0"));
        let xml="\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<dictionary>\r\n  <item>\r\n    <key>\r\n      <string>TelemetryEnabled</string>\r\n    </key>\r\n    <value>\r\n      <string>True</string>\r\n    </value>\r\n  </item>\r\n</dictionary>";
        let approved = |contents: &str| {
            allowed(
                Product::GitExtensions,
                r"GitExtensions\GitExtensions.settings",
                contents.as_bytes(),
            )
        };
        assert!(approved(xml));
        assert!(!approved(&xml.replace("True", "False")));
        assert!(!approved(
            &xml.replace("TelemetryEnabled", "RecentRepositories")
        ));
        assert!(!folder(Product::Theme, "theme-Personal"));
        assert!(!folder(Product::Theme, "theme-123456.bak"));
    }

    #[test]
    fn changed_and_extra_files_veto_the_entire_profile() {
        use std::fs;
        let root = crate::isolated::fixture_dir()
            .join("target")
            .join("qa")
            .join(format!(
                "nomacs-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(root.parent().unwrap()).unwrap();
        fs::create_dir(&root).unwrap();
        let sub = root.join("Image Lounge");
        fs::create_dir(&sub).unwrap();
        let file = sub.join("settings.ini");
        let initial = b"[General]\r\nfirstTime=false\r\n";
        fs::write(&file, initial).unwrap();
        let valid = || hash(Product::Nomacs, &root).is_some();
        let original = hash(Product::Nomacs, &root).unwrap();
        let translations = sub.join("translations");
        fs::create_dir(&translations).unwrap();
        assert_ne!(hash(Product::Nomacs, &root).unwrap(), original);
        assert!(valid());
        fs::write(
            &file,
            b"[General]\r\nfirstTime=false\r\nrecent=private.jpg\r\n",
        )
        .unwrap();
        assert!(!valid());
        fs::write(&file, initial).unwrap();
        assert!(valid());
        fs::write(translations.join("personal.jpg"), b"keep").unwrap();
        assert!(!valid());
        assert_eq!(
            fs::read(translations.join("personal.jpg")).unwrap(),
            b"keep"
        );
        fs::create_dir(root.join("theme-abc123")).unwrap();
        assert!(hash(Product::Theme, &root).is_none());
    }
}
