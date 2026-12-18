use super::*;
use std::io::Cursor;

#[test]
fn bound_requests_and_reject_nonlocal_or_ambiguous_sources_before_io() {
    let ids = (0..100).map(|i| format!("id{i}")).collect();
    assert_eq!(selection(ids).len(), LIMIT);
    assert_eq!(
        selection(vec!["".into(), "x".into(), "x".into(), "y\n".into()]),
        ["x"]
    );
    assert!(local_device(r"\Device\HarddiskVolume12"));
    for bad in [
        r"\Device\Mup\share",
        r"\??\C:\link",
        r"\Device\HarddiskVolume1\alias",
    ] {
        assert!(!local_device(bad));
    }
    assert_eq!(
        display_icon(r#""D:\Apps\Acme, Inc\ui.dll",-42"#),
        Some((PathBuf::from(r"D:\Apps\Acme, Inc\ui.dll"), -42))
    );
    assert_eq!(
        display_icon(r"D:\Apps\Acme.exe, 2"),
        Some((PathBuf::from(r"D:\Apps\Acme.exe"), 2))
    );
    assert!(display_icon(r"D:\Apps\Acme.ico,0").is_some());
    assert!(display_icon(r"D:\Apps\Acme.DLL").is_some());
    assert!(display_icon(r"D:\Apps\Acme.ICO").is_some());
    for bad in [
        r"\\server\app.exe",
        r"\\?\D:\Apps\app.exe",
        r"D:app.exe",
        r"D:\A\..\app.exe",
        r#""D:\Apps\Acme, Inc.\ui.dll",-42"#,
        r"D:\A\\B\app.exe",
        r"D:\A\app.exe:alt.exe",
        r"D:\App.exe /S",
        r"D:\app.lnk",
        r"D:\app.exe,0,1",
        r"D:\app.exe,-2147483648",
        r"D:\app.ico,1",
        r"D:\%HOME%\app.exe",
        r#""D:\app.exe"#,
        r#""D:\app.exe" arg"#,
        "D:\\app\0.exe",
        "https://example.org/a.exe",
    ] {
        assert!(display_icon(bad).is_none(), "{bad:?}");
    }
    let root = r"D:\Apps\Store";
    assert_eq!(
        store_logo(root, "Assets/Logo.png"),
        Some(PathBuf::from(r"D:\Apps\Store\Assets\Logo.png"))
    );
    for bad in [
        r"..\Logo.png",
        r"C:\Logo.png",
        r"\\host\Logo.png",
        r"Assets\Other:Logo.png",
        "Logo.ico",
    ] {
        assert!(store_logo(root, bad).is_none());
    }
}

#[test]
fn forward_slashes_are_local_to_display_icon_and_cannot_create_aliases() {
    for path in [
        "C:/Riot Games/Riot Client/Resources/icon.ico",
        "C:/ProgramData/Riot Games/Metadata/valorant.live/valorant.live.ico",
    ] {
        assert!(crate::inventory::reference_path(path).is_none());
        let expected = path.replace('/', "\\");
        for source in [path.to_string(), format!(r#""{path}",0"#)] {
            let (normalized, index) = display_icon(&source).unwrap();
            assert_eq!(normalized.to_str(), Some(expected.as_str()));
            assert_eq!(index, 0);
        }
    }
    for bad in [
        "//server/share/icon.ico",
        "//?/C:/Games/icon.ico",
        "file:///C:/Games/icon.ico",
        "C://Games/icon.ico",
        "C:/Games/../icon.ico",
        "C:/Games./icon.ico",
        "C:/Games/./icon.ico",
        r"C:/Games\icon.ico",
        "C:/Games/icon.ico:stream.ico",
        "C:/Games/icon.ico,1",
    ] {
        assert!(display_icon(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn ubisoft_accepts_one_duplicate_separator_only_before_the_icon_filename() {
    let dir = r"C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher";
    let expected = format!(r"{dir}\UbisoftConnect.exe");
    for separator in [r"\\", r"\/", r"/\", "//"] {
        let raw = format!("{dir}{separator}UbisoftConnect.exe");
        assert!(crate::inventory::reference_path(&raw).is_none());
        for source in [raw.clone(), format!(r#""{raw}",0"#)] {
            let (path, index) = display_icon(&source).unwrap();
            assert_eq!(path.to_str(), Some(expected.as_str()));
            assert_eq!(index, 0);
        }
    }
    for bad in [
        r"\\server\games\\icon.exe",
        r"\\?\C:\games\\icon.exe",
        r"C:\\icon.exe",
        r"C://icon.exe",
        r"C:\games\\\icon.exe",
        r"C:\games\/\icon.exe",
        r"C:\games\\bin\\icon.exe",
        r"C:\games\\bin\icon.exe",
        r"C:\games\..\\icon.exe",
        r"C:\games\\F:icon.exe",
        r"C:\games\\icon.exe:other.exe",
        r"C:\games\\",
    ] {
        assert!(display_icon(bad).is_none(), "{bad:?}");
    }
}

fn put16(bytes: &mut [u8], at: usize, n: u16) {
    bytes[at..at + 2].copy_from_slice(&n.to_le_bytes());
}

fn put32(bytes: &mut [u8], at: usize, n: u32) {
    bytes[at..at + 4].copy_from_slice(&n.to_le_bytes());
}

fn dib() -> Vec<u8> {
    let mut image = vec![0; 44];
    put32(&mut image, 0, 40);
    put32(&mut image, 4, 1);
    put32(&mut image, 8, 2);
    put16(&mut image, 12, 1);
    put16(&mut image, 14, 32);
    image[40..].copy_from_slice(&[11, 22, 33, 255]);
    image
}

#[test]
fn ico_pixels_are_reencoded_and_truncation_or_oversize_is_ignored() {
    let mut ico = vec![0; 22];
    ico[..8].copy_from_slice(&[0, 0, 1, 0, 1, 0, 1, 1]);
    put32(&mut ico, 14, 44);
    put32(&mut ico, 18, 22);
    ico.extend(dib());
    let frame = resource::ico(&mut Cursor::new(&ico)).unwrap();
    let (size, rgba) = resource::bitmap(&frame).unwrap();
    assert_eq!(rgba, [33, 22, 11, 255]);
    let url = encode(size, png::ColorType::Rgba, &rgba).unwrap();
    let png = STANDARD
        .decode(url.strip_prefix("data:image/png;base64,").unwrap())
        .unwrap();
    assert_eq!(png_pixels(&png), Some(url));
    assert!(png_pixels(&png[..12]).is_none());
    assert!(png_pixels(&vec![0; resource::MAX_IMAGE + 1]).is_none());
    assert!(resource::bitmap(&frame[..43]).is_none());
    assert!(resource::ico(&mut Cursor::new(&ico[..30])).is_none());
    put32(&mut ico, 14, u32::MAX);
    assert!(resource::ico(&mut Cursor::new(&ico)).is_none());
}

// Just the headers, a resource tree and one pixel. No filesystem or executable.
fn image(plus: bool) -> Vec<u8> {
    let mut bytes = vec![0; 0x400];
    bytes[..2].copy_from_slice(b"MZ");
    put32(&mut bytes, 60, 64);
    bytes[64..68].copy_from_slice(b"PE\0\0");
    put16(&mut bytes, 70, 1);
    let dirs = if plus { 112 } else { 96 };
    let opt = dirs + 16 * 8;
    put16(&mut bytes, 84, opt as u16);
    put16(&mut bytes, 88, if plus { 0x20b } else { 0x10b });
    put32(&mut bytes, 88 + dirs - 4, 16);
    put32(&mut bytes, 88 + dirs + 16, 0x1000);
    put32(&mut bytes, 88 + dirs + 20, 0x200);
    put32(&mut bytes, 88 + opt + 12, 0x1000);
    put32(&mut bytes, 88 + opt + 16, 0x200);
    put32(&mut bytes, 88 + opt + 20, 0x200);
    let r = &mut bytes[0x200..];
    put16(r, 14, 2);
    put32(r, 16, 3);
    put32(r, 20, 0x80000020);
    put32(r, 24, 14);
    put32(r, 28, 0x80000040);
    for (pos, id, child) in [
        (0x20, 9, 0x80000060),
        (0x40, 7, 0x80000080),
        (0x60, 0, 0xa0),
        (0x80, 0, 0xb0),
    ] {
        put16(r, pos + 14, 1);
        put32(r, pos + 16, id);
        put32(r, pos + 20, child);
    }
    put32(r, 0xa0, 0x1100);
    put32(r, 0xa4, 44);
    put32(r, 0xb0, 0x10d0);
    put32(r, 0xb4, 20);
    r[0xd0..0xd8].copy_from_slice(&[0, 0, 1, 0, 1, 0, 1, 1]);
    put32(r, 0xde, 44);
    put16(r, 0xe2, 9);
    r[0x100..0x12c].copy_from_slice(&dib());
    bytes
}

#[test]
fn pe32_and_pe64_read_the_requested_group_only_within_the_resource_directory() {
    for plus in [false, true] {
        let mut bytes = image(plus);
        for index in [0, -7] {
            assert_eq!(resource::pe(&mut Cursor::new(&bytes), index), Some(dib()));
        }
        for index in [1, -8] {
            assert!(resource::pe(&mut Cursor::new(&bytes), index).is_none());
        }
        assert!(resource::pe(&mut Cursor::new(&bytes[..0x302]), 0).is_none());
        put32(&mut bytes, 0x2a4, u32::MAX);
        assert!(resource::pe(&mut Cursor::new(&bytes), 0).is_none());
        put32(&mut bytes, 0x2a4, 44);
        put32(&mut bytes, 0x2a0, 0x11ff);
        assert!(resource::pe(&mut Cursor::new(&bytes), 0).is_none());
    }
}
