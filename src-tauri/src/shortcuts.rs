//! Read local LinkInfo records as data. Never resolve a shortcut or open its target.
use crate::{
    cleanup::{envpath, Item},
    inventory::{reference_path as absolute, App, ReferenceTarget},
    native::local,
};
use std::{
    fs,
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

const HEADER: &[u8] = &[
    76, 0, 0, 0, 1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46,
];
mod verified;
pub(crate) use verified::{
    absent as executable_absent, exclusive as exclusive_install, exclusive_directory,
};
pub(crate) use verified::{capture, move_verified, offer, recheck, rename_handle, validate, Proof};

const MAX_LINK: u64 = 65536;
pub(crate) const CATEGORY: &str = "Raccourci";
const PUBLIC_LINK: &str = "Raccourci commun aux comptes Windows · lecture seule";
const MATCH: &str = "Cible liée à l’application · lecture seule";

fn number(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn field(data: &[u8], wide: bool) -> Option<String> {
    if wide {
        let pairs = data.as_chunks::<2>().0;
        let n = pairs.iter().position(|p| *p == [0, 0])?;
        let units: Vec<_> = pairs[..n].iter().map(|p| u16::from_le_bytes(*p)).collect();
        return String::from_utf16(&units).ok();
    }
    let bytes = &data[..data.iter().position(|&b| b == 0)?];
    // Unknown legacy code pages must not yield speculative matches.
    bytes
        .is_ascii()
        .then(|| String::from_utf8_lossy(bytes).into_owned())
}

fn target(data: &[u8]) -> Option<PathBuf> {
    // MS-SHLLINK §2.1–2.3. Skip the optional IDList. Reject alternate targets,
    // network-relative paths, and all offsets outside the bounded LinkInfo block.
    let flags = number(data, 20)?;
    if !data.starts_with(HEADER) || flags & 2 == 0 || flags & 0x0200_1300 != 0 {
        return None;
    }
    let mut at = 76;
    if flags & 1 != 0 {
        at += 2 + u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize;
    }
    let tail = data.get(at..)?;
    let info = tail.get(..number(tail, 0)?)?;
    let header = number(info, 4)?;
    if !matches!(header, 28 | 36) || number(info, 8)? != 1 || number(info, 20)? != 0 {
        return None;
    }
    let volume = number(info, 12)?;
    if volume < header {
        return None;
    }
    let vol = info.get(volume..)?;
    let size = number(vol, 0)?;
    if size < 17 || size > vol.len() || number(vol, 4)? != 3 {
        return None;
    }
    let wide = header == 36;
    let base = number(info, if wide { 28 } else { 16 })?;
    let suffix = number(info, if wide { 32 } else { 24 })?;
    if base < volume + size || suffix < base {
        return None;
    }
    let mut path = field(info.get(base..suffix)?, wide)?;
    let end = field(info.get(suffix..)?, wide)?;
    if !end.is_empty() {
        if end.starts_with(r"\\") || end.contains(':') {
            return None;
        }
        if !path.ends_with('\\') && !end.starts_with('\\') {
            path.push('\\');
        }
        path.push_str(&end);
    }
    let path = absolute(&path)?;
    path.extension()?
        .eq_ignore_ascii_case("exe")
        .then_some(path)
}

fn safe(m: &fs::Metadata) -> bool {
    // No junctions, offline content, recall-on-open or recall-on-data-access.
    m.file_attributes()
        & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE | 0x40000 | 0x400000)
        == 0
}

fn plain(path: &Path) -> bool {
    // Check ancestors from the drive down, before probing any child.
    local(path)
        && absolute(&path.to_string_lossy()).is_some()
        && path
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(|p| fs::symlink_metadata(p).is_ok_and(|m| safe(&m)))
}

pub(crate) fn history_target(path: &Path, expected_args: &str) -> Option<PathBuf> {
    let bytes = read_bytes(path)?;
    if !history_arguments(&bytes, expected_args)? {
        return None;
    }
    target(&bytes)
}

// MS-SHLLINK §2.4: compare the stored argument string, never execute it.
fn history_arguments(bytes: &[u8], expected_args: &str) -> Option<bool> {
    let flags = number(bytes, 20)?;
    if flags & 0x20 == 0 {
        return Some(expected_args.is_empty());
    }
    if expected_args.is_empty() || flags & 0x82 != 0x82 {
        return Some(false);
    }
    let word =
        |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize);
    let mut at = 76;
    if flags & 1 != 0 {
        at += 2 + word(at)?;
    }
    at += number(bytes, at)?;
    for field in [4, 8, 16] {
        if flags & field != 0 {
            at += 2 + 2 * word(at)?;
        }
    }
    let count = word(at)?;
    let raw = bytes.get(at + 2..at + 2 + 2 * count)?;
    Some(
        raw.iter()
            .copied()
            .eq(expected_args.encode_utf16().flat_map(u16::to_le_bytes)),
    )
}

fn read_target(path: &Path) -> Option<PathBuf> {
    if !path.extension()?.eq_ignore_ascii_case("lnk") {
        return None;
    }
    target(&read_bytes(path)?)
}

pub(crate) fn read_bytes(path: &Path) -> Option<Vec<u8>> {
    if !plain(path) {
        return None;
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    read_handle(&file)
}

fn read_handle(file: &fs::File) -> Option<Vec<u8>> {
    let m = file.metadata().ok()?;
    if !safe(&m) || !m.is_file() || m.len() > MAX_LINK {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_LINK + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != m.len() {
        return None;
    }
    Some(bytes)
}

pub fn extend(out: &mut Vec<Item>, app: &App) {
    // A name alone is not proof of ownership, even if a scan limit is reached.
    for it in out.iter_mut().filter(|it| it.category == CATEGORY) {
        it.movable = false;
        it.note = "Cible non vérifiée · lecture seule".into();
    }
    let Some(identity) = ReferenceTarget::for_shortcut(app) else {
        return;
    };
    let menu = r"Microsoft\Windows\Start Menu\Programs";
    let public_desktop = envpath("PUBLIC").join("Desktop");
    let public_menu = envpath("PROGRAMDATA").join(menu);
    let mut pending = vec![
        (envpath("APPDATA").join(menu), 5),
        (public_menu.clone(), 5),
        (envpath("USERPROFILE").join("Desktop"), 0),
        (public_desktop.clone(), 0),
    ];
    let mut budget = 6000;
    let limit = out.len() + 64;
    while let Some((dir, depth)) = pending.pop() {
        if crate::cancelled() || budget == 0 || out.len() >= limit {
            return;
        }
        if !plain(&dir) {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries {
            if crate::cancelled() || budget == 0 || out.len() >= limit {
                return;
            }
            budget -= 1;
            let Ok(entry) = entry else { continue };
            let Ok(m) = entry.metadata() else { continue };
            if !safe(&m) {
                continue;
            }
            let path = entry.path();
            if m.is_dir() {
                if depth > 0 {
                    pending.push((path, depth - 1));
                }
                continue;
            }
            if !m.is_file() || m.len() > MAX_LINK {
                continue;
            }
            let Some(exe) = read_target(&path) else {
                continue;
            };
            let matched = identity.matches(&exe);
            let reason = if path.starts_with(&public_desktop) || path.starts_with(&public_menu) {
                PUBLIC_LINK
            } else {
                MATCH
            };
            let Some(path) = path.to_str() else { continue };
            if let Some(it) = out
                .iter_mut()
                .find(|it| it.category == CATEGORY && it.path.eq_ignore_ascii_case(path))
            {
                it.note = if matched {
                    reason
                } else {
                    "Cible différente · lecture seule"
                }
                .into();
            } else if matched {
                if let Some(item) = crate::cleanup::inspect(path.into(), CATEGORY, reason, false) {
                    out.push(item);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(path: &str, wide: bool) -> Vec<u8> {
        let mut data = vec![0u8; 76];
        data[..20].copy_from_slice(HEADER);
        data[20] = 0x23; // IDList, LinkInfo and arguments (never inspected).
        data.extend([2, 0, 0, 0]);
        let header = if wide { 36 } else { 28 };
        let mut block = vec![0u8; header + 17];
        block[4] = header as u8;
        block[8] = 1;
        block[12] = header as u8;
        block[header] = 17;
        block[header + 4] = 3;
        block[header + 12] = 16;
        block[16] = block.len() as u8;
        block.extend(b"C:\\Demo\\Tool.exe\0");
        block[24] = block.len() as u8;
        block.push(0);
        if wide {
            block[28] = block.len() as u8;
            block.extend(path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
            block[32] = block.len() as u8;
            block.extend([0, 0]);
        }
        let len = block.len() as u32;
        block[..4].copy_from_slice(&len.to_le_bytes());
        data.extend(block);
        data.extend(b"unrelated arguments");
        data
    }

    #[test]
    fn history_needs_the_exact_stored_arguments() {
        let mut bytes = fixture(r"C:\Demo\Tool.exe", true);
        bytes.truncate(bytes.len() - b"unrelated arguments".len());
        bytes[20] = 0x83;
        assert_eq!(history_arguments(&bytes, ""), Some(true));
        assert_eq!(history_arguments(&bytes, "-Iskins"), Some(false));
        bytes[20] |= 0x20 | 0x04;
        for field in ["Éditeur", "-Iskins"] {
            bytes.extend((field.encode_utf16().count() as u16).to_le_bytes());
            bytes.extend(field.encode_utf16().flat_map(u16::to_le_bytes));
        }
        assert_eq!(history_arguments(&bytes, "-Iskins"), Some(true));
        assert_eq!(history_arguments(&bytes, "-Iskin"), Some(false));
        assert_eq!(history_arguments(&bytes, ""), Some(false));
        bytes.pop();
        assert_eq!(history_arguments(&bytes, "-Iskins"), None);
    }

    #[test]
    fn parses_only_local_exe_paths() {
        assert_eq!(target(&fixture("", false)), absolute(r"C:\Demo\Tool.exe"));
        let exe = r"C:\Éditeur\Outil.exe";
        assert_eq!(target(&fixture(exe, true)), absolute(exe));
        for s in [
            r"\\server\share\x.exe",
            r"C:\a\..\b.exe",
            r"C:\file.pdf",
            r"C:\file.exe:x.exe",
        ] {
            assert!(target(&fixture(s, true)).is_none());
        }
    }

    #[test]
    fn refuses_truncated_or_ambiguous_data() {
        let mut data = fixture("", false);
        for end in 0..data.len() - b"unrelated arguments".len() {
            assert!(target(&data[..end]).is_none());
        }
        data[80 + 8] = 3;
        assert!(target(&data).is_none());
        data[80 + 8] = 1;
        data[80 + 16..80 + 20].fill(255);
        assert!(target(&data).is_none());
    }

    #[test]
    fn missing_install_location_requires_a_declared_full_name_icon() {
        let mut app = App {
            name: "Discord".into(),
            kind: "EXE".into(),
            icon: r#""C:\Programs\Discord\app-1.0.0\Discord.exe",0"#.into(),
            ..App::default()
        };
        assert!(ReferenceTarget::identify(&app).is_none());
        let id = ReferenceTarget::for_shortcut(&app).unwrap();
        let matches = |s| id.matches(&target(&fixture(s, true)).unwrap());
        assert!(matches(r"C:\Programs\Discord\app-1.0.0\DISCORD.EXE"));
        assert!(!matches(r"C:\Programs\Discord\app-2.0.0\Discord.exe"));
        assert!(!matches(r"C:\Programs\Discord\app-1.0.0\helper.exe"));
        assert!(!matches(r"C:\Other\Discord\app-1.0.0\Discord.exe"));
        for icon in [
            r"C:\Windows\Discord\Discord.exe",
            r"C:\Programs\Other\Discord.exe",
            r"C:\Programs\Discord\app-next\Discord.exe",
            r"C:\Programs\Discord\helper.exe",
            r"C:\Programs\Discord\Discord.exe --argument",
        ] {
            app.icon = icon.into();
            assert!(ReferenceTarget::for_shortcut(&app).is_none());
        }
        app.icon = r"C:\Programs\Discord\Discord.exe,0".into();
        assert!(matches!(
            ReferenceTarget::for_shortcut(&app),
            Some(ReferenceTarget::Exact(_))
        ));
        app.inferred_metadata = true;
        assert!(ReferenceTarget::for_shortcut(&app).is_none());
        app.inferred_metadata = false;
        app.name = "Discord (Beta)".into();
        assert!(ReferenceTarget::for_shortcut(&app).is_none());
    }

    #[test]
    fn abbreviated_installation_matches_only_the_icon_target() {
        let id = ReferenceTarget::for_shortcut(&crate::inventory::code_fixture()).unwrap();
        let matches = |s| id.matches(&target(&fixture(s, true)).unwrap());
        assert!(matches(r"C:\Programs\Microsoft VS Code\CODE.EXE"));
        assert!(!matches(r"C:\Programs\Microsoft VS Code\helper.exe"));
        assert!(!matches(r"C:\Programs\Microsoft VS Code\bin\Code.exe"));
        assert!(!matches(r"C:\Programs\Other Code\Code.exe"));
    }

    #[test]
    fn target_boundaries() {
        let id = ReferenceTarget::Directory(absolute(r"C:\Programs\Demo").unwrap());
        let exact = ReferenceTarget::Exact(absolute(r"C:\Other\Demo.exe").unwrap());
        assert!(id.matches(&absolute(r"C:\PROGRAMS\DEMO\bin\tool.exe").unwrap()));
        assert!(exact.matches(&absolute(r"C:\Other\Demo.exe").unwrap()));
        assert!(!id.matches(&absolute(r"C:\Programs\Demo Beta\tool.exe").unwrap()));
        assert!(!exact.matches(&absolute(r"C:\Other\tool.exe").unwrap()));
    }
}
