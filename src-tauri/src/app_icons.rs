//! Catalog IDs only. Read a bounded resource from an existing, pinned local
//! file and encode fresh PNG pixels, never the source file or its metadata.
mod resource;

use crate::{fingerprint, inventory::App, Res};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;

const LIMIT: usize = 40;
const MAX_PNG: usize = 64 * 1024;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

fn selection(ids: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    ids.into_iter()
        .take(LIMIT)
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 1024
                && !id.chars().any(char::is_control)
                && seen.insert(id.clone())
        })
        .collect()
}

#[tauri::command]
pub(crate) async fn app_icons(ids: Vec<String>) -> Res<HashMap<String, String>> {
    // Drop the catalog lock before doing any IO. Desktop and Store can ask
    // for icons concurrently, independently of the destructive action guard.
    let ids = selection(ids);
    tauri::async_runtime::spawn_blocking(move || {
        let mut result = HashMap::new();
        for id in ids {
            if let Some(icon) = crate::app(&id).ok().as_ref().and_then(app_icon) {
                result.insert(id, icon);
            }
        }
        result
    })
    .await
    .map_err(|_| "Icônes indisponibles.".into())
}

// Reject UNC/device names, substitutions and network providers before any
// filesystem probe. The pin also requires a fixed drive and checks ancestors.
fn local_device(target: &str) -> bool {
    target
        .strip_prefix(r"\Device\HarddiskVolume")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

fn local_drive(path: &Path) -> bool {
    let Some(s) = path.to_str() else { return false };
    if s.len() > 1024 || crate::inventory::reference_path(s).is_none() {
        return false;
    }
    let drive = [u16::from(s.as_bytes()[0]), 58, 0];
    let mut target = [0u16; 512];
    // SAFETY: drive is NUL-terminated. Query only the local DOS device mapping.
    let n = unsafe { QueryDosDeviceW(drive.as_ptr(), target.as_mut_ptr(), target.len() as u32) };
    n != 0
        && target
            .split(|c| *c == 0)
            .next()
            .and_then(|v| String::from_utf16(v).ok())
            .is_some_and(|s| local_device(&s))
}

fn display_icon(source: &str) -> Option<(PathBuf, i32)> {
    if source.len() > 1050 || source.chars().any(char::is_control) {
        return None;
    }
    let source = source.trim();
    let (path, suffix) = if let Some(quoted) = source.strip_prefix('"') {
        let (path, rest) = quoted.split_once('"')?;
        (
            path,
            if rest.is_empty() {
                None
            } else {
                Some(rest.trim_start().strip_prefix(',')?)
            },
        )
    } else {
        source
            .split_once(',')
            .map_or((source, None), |(path, index)| (path, Some(index)))
    };
    let index = suffix.map_or(Some(0), |value| {
        let value = value.trim();
        let n = value.parse::<i32>().ok()?;
        (n.unsigned_abs() <= 65535 && !value.starts_with('+')).then_some(n)
    })?;
    // Ubisoft sometimes doubles the final separator. Preserve every earlier
    // component for validation and never collapse a drive root or UNC prefix.
    let doubled = path
        .rsplit_once(['\\', '/'])
        .and_then(|(dir, file)| Some((dir.strip_suffix(['\\', '/'])?, file)));
    let prefix = doubled.map_or(path, |(dir, _)| dir);
    // Riot registers drive-absolute DisplayIcon paths with forward slashes.
    let mut normalized = if prefix.contains('/') {
        if prefix.get(1..3) != Some(":/") || prefix.contains('\\') {
            return None;
        }
        prefix.replace('/', "\\")
    } else {
        prefix.to_owned()
    };
    if let Some((_, file)) = doubled {
        if normalized.len() <= 3 || normalized.ends_with('\\') || file.is_empty() {
            return None;
        }
        normalized.push('\\');
        normalized.push_str(file);
    }
    let path = PathBuf::from(normalized);
    let ext = path.extension()?.to_str()?;
    if !(ext.eq_ignore_ascii_case("exe")
        || ext.eq_ignore_ascii_case("dll")
        || (index == 0 && ext.eq_ignore_ascii_case("ico")))
    {
        return None;
    }
    crate::inventory::reference_path(path.to_str()?)?;
    Some((path, index))
}

fn encode(size: u32, color: png::ColorType, pixels: &[u8]) -> Option<String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size, size);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().ok()?.write_image_data(pixels).ok()?;
    (out.len() <= MAX_PNG).then(|| format!("data:image/png;base64,{}", STANDARD.encode(out)))
}

fn png_pixels(bytes: &[u8]) -> Option<String> {
    if bytes.len() > resource::MAX_IMAGE || !bytes.starts_with(PNG) {
        return None;
    }
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_limits(png::Limits {
        bytes: 2 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.width != info.height
        || !(1..=256).contains(&info.width)
        || info.animation_control.is_some()
    {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut pixels).ok()?;
    reader.finish().ok()?;
    encode(
        frame.width,
        frame.color_type,
        pixels.get(..frame.buffer_size())?,
    )
}

fn desktop(source: &str) -> Option<String> {
    let (path, index) = display_icon(source)?;
    if !local_drive(&path) {
        return None;
    }
    let data = fingerprint::with_pinned_file(&path, |mut file| {
        let image = if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ico"))
        {
            resource::ico(&mut file)
        } else {
            resource::pe(&mut file, index)
        };
        Ok(image)
    })
    .ok()??;
    if data.starts_with(PNG) {
        return png_pixels(&data);
    }
    let (size, rgba) = resource::bitmap(&data)?;
    encode(size, png::ColorType::Rgba, &rgba)
}

fn store_logo(root: &str, relative: &str) -> Option<PathBuf> {
    if root.len() > 1024
        || relative.len() > 512
        || relative.starts_with(['/', '\\'])
        || relative.contains(':')
        || relative.is_empty()
    {
        return None;
    }
    let folder = root.strip_suffix('\\').unwrap_or(root);
    let path = Path::new(folder).join(relative.replace('/', "\\"));
    crate::inventory::reference_path(path.to_str()?)?;
    path.extension()?
        .eq_ignore_ascii_case("png")
        .then_some(path)
}

fn store(app: &App) -> Option<String> {
    let path = store_logo(&app.location, &app.icon)?;
    if !local_drive(&path) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    // Only the manifest asset and specific Windows scale variants. Never
    // enumerate an install directory or accept a prefix/near-name match.
    for qualifier in [
        "",
        ".targetsize-64_altform-unplated",
        ".targetsize-48_altform-unplated",
        ".targetsize-32_altform-unplated",
        ".targetsize-48",
        ".targetsize-32",
        ".scale-100",
        ".scale-150",
        ".scale-200",
    ] {
        let candidate = path.with_file_name(format!("{stem}{qualifier}.png"));
        let image = fingerprint::with_pinned_file(&candidate, |file| {
            let size = file.metadata().map_err(|e| e.to_string())?.len();
            if size > resource::MAX_IMAGE as u64 {
                return Ok(None);
            }
            let mut data = Vec::with_capacity(size as usize);
            file.take(size)
                .read_to_end(&mut data)
                .map_err(|e| e.to_string())?;
            Ok(Some(data))
        });
        if let Ok(Some(bytes)) = image {
            return png_pixels(&bytes);
        }
    }
    None
}

pub(crate) fn app_icon(app: &App) -> Option<String> {
    match app.kind.as_str() {
        "Store" => store(app),
        // inventory::desktop already supplies the registered EXE when
        // DisplayIcon is absent. Never guess a binary from the product name.
        "EXE" | "MSI" => desktop(&app.icon),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
