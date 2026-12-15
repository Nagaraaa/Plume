//! Public releases only. The WebView never supplies a URL, a path or a trust key.
#[path = "update_http.rs"]
mod http;
#[path = "update_install.rs"]
mod install;
#[cfg(not(test))]
pub(crate) use install::locked_self;
pub(crate) use install::{remember_executable, swapping};
#[path = "update_signature.rs"]
mod signature;

use crate::{actions, i18n::Lang, operation, tracking, watch};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://api.github.com/repos/Nagaraaa/Plume/releases?per_page=20";
const MANIFEST: &str = "plume-update.json";
const BINARY: &str = "Plume.exe";
const MAX_MANIFEST: usize = 16384;
const MAX_BINARY: usize = 64 * 1024 * 1024;
static OFFER: Mutex<Option<Offer>> = Mutex::new(None);
static UPDATING: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: String,
    fr: Vec<String>,
    en: Vec<String>,
    size: usize,
    sha256: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Offer {
    #[serde(flatten)]
    manifest: Manifest,
    preview: bool,
}

// Supplemental notes are display-only and never part of the install authorization.
#[derive(Serialize)]
pub struct UpdatePreview {
    #[serde(flatten)]
    offer: Offer,
    previous: Vec<PreviousNotes>,
}

#[derive(Serialize)]
struct PreviousNotes {
    version: String,
    fr: Vec<String>,
    en: Vec<String>,
}

// Plume tags use vMAJOR.MINOR.PATCH, including GitHub pre-releases.
fn number(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut value = [0; 3];
    for field in &mut value {
        let part = parts.next()?;
        *field = part.parse().ok()?;
        if field.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(value)
}

fn candidates(data: &[u8], current: &str) -> Result<impl Iterator<Item = Release>> {
    let releases: Vec<Release> = serde_json::from_slice(data).map_err(|_| "invalid")?;
    let installed = number(current).ok_or("invalid")?;
    Ok(releases
        .into_iter()
        .filter_map(|release| {
            let v = number(release.tag_name.strip_prefix('v')?)?;
            (v > installed && !release.draft).then_some((v, release))
        })
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .rev())
}

fn asset_size(release: &Release, name: &str) -> Result<usize> {
    let mut list = release.assets.iter().filter(|a| a.name == name);
    let Some(asset) = list.next() else {
        return Err("unavailable");
    };
    if asset.state != "uploaded" || asset.size == 0 || list.next().is_some() {
        return Err("invalid");
    }
    Ok(asset.size)
}

fn verify_notes(data: &[u8], version: &str, size: usize) -> Result<Manifest> {
    if data.len() > MAX_MANIFEST {
        return Err("limit");
    }
    let envelope: Envelope = serde_json::from_slice(data).map_err(|_| "invalid")?;
    let payload = STANDARD.decode(envelope.payload).map_err(|_| "invalid")?;
    let sig = STANDARD.decode(envelope.signature).map_err(|_| "invalid")?;
    if !signature::verify(&payload, &sig) {
        return Err("signature");
    }
    validate(
        serde_json::from_slice(&payload).map_err(|_| "invalid")?,
        version,
        size,
    )
}

fn validate(m: Manifest, version: &str, size: usize) -> Result<Manifest> {
    if m.version != version
        || number(&m.version).is_none()
        || m.size != size
        || !(1..=MAX_BINARY).contains(&size)
        || m.sha256.len() != 64
        || !m
            .sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || [&m.en, &m.fr].iter().any(|lines| {
            !(1..=3).contains(&lines.len())
                || lines.iter().any(|line| {
                    line.trim().is_empty()
                        || line.chars().count() > 180
                        || line.chars().any(char::is_control)
                })
        })
    {
        return Err("invalid");
    }
    Ok(m)
}

fn asset(version: &str, name: &str, limit: usize) -> Result<Vec<u8>> {
    let url = format!("https://github.com/Nagaraaa/Plume/releases/download/v{version}/{name}");
    http::get(&url, limit)
}

fn available(current: &str) -> Result<impl Iterator<Item = Release>> {
    candidates(&http::get(RELEASES, 1024 * 1024)?, current)
}

fn verified_offer(release: Release) -> Result<Offer> {
    let version = &release.tag_name[1..];
    let len = asset_size(&release, MANIFEST)?;
    let size = asset_size(&release, BINARY)?;
    if len > MAX_MANIFEST || size > MAX_BINARY {
        return Err("limit");
    }
    let bytes = asset(version, MANIFEST, len)?;
    if bytes.len() != len {
        return Err("invalid");
    }
    let manifest = verify_notes(&bytes, version, size)?;
    Ok(Offer {
        manifest,
        preview: release.prerelease,
    })
}

fn find(current: &str) -> Result<Option<Offer>> {
    available(current)?.next().map(verified_offer).transpose()
}

fn preview(
    mut releases: impl Iterator<Item = Release>,
    load: fn(Release) -> Result<Offer>,
) -> Result<Option<UpdatePreview>> {
    let Some(latest) = releases.next() else {
        return Ok(None);
    };
    let offer = load(latest)?;
    // Both optional requests share one short wait. Late replies are discarded.
    let deadline = Instant::now() + Duration::from_secs(2);
    let (tx, rx) = mpsc::channel();
    for (index, release) in releases.take(2).enumerate() {
        let tx = tx.clone();
        let _ = std::thread::Builder::new().spawn(move || {
            if let Ok(Offer { manifest, .. }) = load(release) {
                let Manifest {
                    version, fr, en, ..
                } = manifest;
                let _ = tx.send((index, PreviousNotes { version, fr, en }));
            }
        });
    }
    drop(tx);
    let mut notes = [None, None];
    while let Ok((index, entry)) =
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        notes[index] = Some(entry);
    }
    Ok(Some(UpdatePreview {
        offer,
        previous: notes.into_iter().flatten().collect(),
    }))
}

fn digest(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        write!(&mut result, "{byte:02x}").expect("write string");
    }
    result
}
fn verify_file(data: &[u8], m: &Manifest) -> Result<()> {
    if data.len() != m.size || !data.starts_with(b"MZ") || digest(data) != m.sha256 {
        return Err("integrity");
    }
    Ok(())
}

#[tauri::command]
pub async fn check_update() -> Result<Option<UpdatePreview>> {
    tauri::async_runtime::spawn_blocking(|| {
        let _lock = UPDATING.try_lock().map_err(|_| "busy")?;
        let mut offer = OFFER.lock().map_err(|_| "busy")?;
        *offer = None;
        let update = preview(available(VERSION)?, verified_offer)?;
        *offer = update.as_ref().map(|u| u.offer.clone());
        Ok(update)
    })
    .await
    .map_err(|_| "invalid")?
}

fn confirm_update(m: &Manifest) -> bool {
    let lang = Lang::current();
    let mut message = lang.text(
        "Plume va remplacer son exécutable et redémarrer. Une copie de la version actuelle restera dans le même dossier.",
        "Plume will replace its executable and restart. A copy of the current version will remain in the same folder."
    ).to_string();
    if tracking::last().is_some() {
        message.push_str(lang.text(
            "\n\nLe rapport de suivi ouvert sera perdu. Exportez-le avant de continuer.",
            "\n\nThe current tracking report will be lost. Export it before continuing.",
        ));
    }
    actions::confirm(lang, &format!("Plume {VERSION} → {}", m.version), &message)
}

#[tauri::command]
pub async fn install_update(app: tauri::AppHandle, version: String) -> Result<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = UPDATING.try_lock().map_err(|_| "busy")?;
        let _guard = operation().map_err(|_| "busy")?;
        if watch::status().is_some() {
            return Err("tracking");
        }
        let offer = OFFER.lock().map_err(|_| "busy")?.clone().ok_or("changed")?;
        let m = &offer.manifest;
        if m.version != version || number(&version) <= number(VERSION) {
            return Err("changed");
        }
        let current = install::location()?;
        if !confirm_update(m) {
            return Ok(false);
        }
        // A release may have been withdrawn or replaced since the user read its notes.
        if find(VERSION)?.as_ref() != Some(&offer) {
            return Err("changed");
        }
        let data = asset(&m.version, BINARY, m.size)?;
        install::apply(&current, m, &data)?;
        app.exit(0);
        Ok(true)
    })
    .await
    .map_err(|_| "install")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn release_order_is_numeric_without_drafts_or_non_release_tags() {
        let tags = [
            "v0.9.9",
            "v0.10.0",
            "v0.11.0",
            "v0.10.2-rc",
            "v1.0.0/extra",
            "v01.1.1",
            "v+1.0.0",
            "v1.0",
            "v4294967296.0.0",
        ];
        let releases: Vec<_> = tags
            .iter()
            .map(|t| json!({"tag_name":t,"draft":*t=="v0.11.0","prerelease":true,"assets":[]}))
            .collect();
        let data = serde_json::to_vec(&releases).unwrap();
        let r = candidates(&data, "0.8.0").unwrap().next().unwrap();
        assert_eq!(r.tag_name, "v0.10.0");
        assert!(r.prerelease);
        assert!(candidates(&data, "0.10.0").unwrap().next().is_none());
        assert!(candidates(&data, "1.0.0").unwrap().next().is_none());
        assert_eq!(asset_size(&r, MANIFEST), Err("unavailable"));
        assert!(candidates(b"{}", "0.1.0").is_err());
    }

    fn sample_offer(release: Release) -> Result<Offer> {
        Ok(Offer {
            manifest: Manifest {
                version: release.tag_name[1..].into(),
                fr: vec!["Nouveauté".into()],
                en: vec!["New".into()],
                size: 9,
                sha256: "a".repeat(64),
            },
            preview: release.prerelease,
        })
    }

    fn sample_releases(current: &str) -> impl Iterator<Item = Release> {
        let releases: Vec<_> = [
            "v0.9.2", "v0.12.6", "v0.10.0", "v0.12.6", "v0.12.5", "v0.11.0",
        ]
        .iter()
        .map(|t| json!({"tag_name":t,"draft":false,"prerelease":true,"assets":[]}))
        .collect();
        candidates(&serde_json::to_vec(&releases).unwrap(), current).unwrap()
    }

    #[test]
    fn preview_adds_only_two_skipped_versions_and_keeps_offer_flat() {
        let update = preview(sample_releases("0.9.2"), sample_offer)
            .unwrap()
            .unwrap();
        let mut encoded = serde_json::to_value(&update).unwrap();
        assert_eq!(encoded["version"], "0.12.6");
        assert_eq!(encoded["preview"], true);
        assert_eq!(
            encoded.as_object_mut().unwrap().remove("previous").unwrap(),
            json!([
                {"version":"0.12.5","fr":["Nouveauté"],"en":["New"]},
                {"version":"0.11.0","fr":["Nouveauté"],"en":["New"]}
            ])
        );
        assert_eq!(encoded, serde_json::to_value(&update.offer).unwrap());
        let adjacent = preview(sample_releases("0.12.5"), sample_offer)
            .unwrap()
            .unwrap();
        assert!(adjacent.previous.is_empty());
        assert_eq!(adjacent.offer, update.offer);
    }

    #[test]
    fn invalid_history_is_optional_but_invalid_latest_is_fatal() {
        let update = preview(sample_releases("0.9.2"), |r| match r.tag_name.as_str() {
            "v0.12.5" => Err("signature"),
            _ => sample_offer(r),
        })
        .unwrap()
        .unwrap();
        assert_eq!(update.previous.len(), 1);
        assert_eq!(update.previous[0].version, "0.11.0");
        assert!(matches!(
            preview(sample_releases("0.9.2"), |_| Err("signature")),
            Err("signature")
        ));
    }
    #[test]
    fn malformed_or_forged_manifests_are_rejected() {
        let bytes = serde_json::to_vec(
            &json!({"payload":STANDARD.encode(b"{}"),"signature":STANDARD.encode([0;64])}),
        )
        .unwrap();
        assert_eq!(verify_notes(&bytes, "0.9.0", 9), Err("signature"));
        assert_eq!(
            verify_notes(&[0; MAX_MANIFEST + 1], "0.9.0", 9),
            Err("limit")
        );
        assert_eq!(verify_notes(b"{}", "0.9.0", 9), Err("invalid"));
    }
    #[test]
    fn rejects_version_substitution_bad_notes_and_modified_downloads() {
        let data = b"MZsigned";
        let mut m = Manifest {
            version: "0.9.0".into(),
            fr: vec!["Une nouveauté.".into()],
            en: vec!["New feature.".into()],
            size: data.len(),
            sha256: digest(data),
        };
        assert_eq!(validate(m.clone(), "0.9.0", data.len()).unwrap(), m);
        assert!(validate(m.clone(), "0.9.1", data.len()).is_err());
        assert!(validate(m.clone(), "0.9.0", data.len() + 1).is_err());
        assert_eq!(verify_file(data, &m), Ok(()));
        assert_eq!(verify_file(b"MZSIGNED", &m), Err("integrity"));
        assert!(verify_file(&data[..6], &m).is_err());
        m.fr.clear();
        assert!(validate(m.clone(), "0.9.0", data.len()).is_err());
    }
    #[test]
    #[ignore = "Verify the locally prepared release and a tampered copy without running either"]
    fn packaged_release() {
        let dir = std::path::PathBuf::from(std::env::var_os("PLUME_TEST_PACKAGE").unwrap());
        let data = std::fs::read(dir.join(BINARY)).unwrap();
        let file = std::fs::read(dir.join(MANIFEST)).unwrap();
        let manifest = verify_notes(&file, VERSION, data.len()).unwrap();
        verify_file(&data, &manifest).unwrap();
        let mut envelope: serde_json::Value = serde_json::from_slice(&file).unwrap();
        let mut payload = STANDARD
            .decode(envelope["payload"].as_str().unwrap())
            .unwrap();
        payload[0] ^= 1;
        envelope["payload"] = json!(STANDARD.encode(payload));
        assert_eq!(
            verify_notes(&serde_json::to_vec(&envelope).unwrap(), VERSION, data.len()),
            Err("signature")
        );
    }
    #[test]
    #[ignore = "Read the published version with a simulated older client, verify the EXE, never execute it"]
    fn live_signed_release() {
        let offer = find("0.7.0").unwrap().unwrap();
        let m = offer.manifest;
        let bytes = asset(&m.version, BINARY, m.size).unwrap();
        verify_file(&bytes, &m).unwrap();
        assert!(find(&m.version).unwrap().is_none());
    }
}
