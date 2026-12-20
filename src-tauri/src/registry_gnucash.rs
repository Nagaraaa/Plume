//! GnuCash 5.17's Finance::Quote installer has no LinkInfo. Its PIDL,
//! relative target, working directory, arguments and extra blocks are fixed.
//! Match that exact format without resolving or executing a Shell command.
//! Only the stale UFH value can be selected. Never select the interpreter.
use super::{reference_path, shortcuts, Arguments, Link, Path};
use sha2::{Digest, Sha256};

const SCRIPT: &str = r"c:\program files (x86)\gnucash\bin\install-fq-mods.ps1";
const TARGET: &str = r"c:\windows\syswow64\windowspowershell\v1.0\powershell.exe";
const ARGS: &str =
    r#"-ExecutionPolicy Bypass -File "C:\Program Files (x86)\gnucash\bin\install-fq-mods.ps1""#;
const LINK_PREFIX: &str = "0a8eb9aec76904f248be8a5d5fffac7f4e051b8fe23d0ef9412a5cebb60572f3";
const SCRIPT_HASH: &str = "075d9cc4f7a11acb0a9476d3d3238bb739bb94c0553871dcaa6f9907b6e7fbcf";

pub(super) fn quote_link(dir: &Path, menu: &Path) -> Link {
    Link::new(
        dir,
        menu,
        r"bin\install-fq-mods.ps1",
        r"gnucash\install online price retrieval for gnucash",
        None,
        Some(Arguments::FinanceQuote),
    )
}

pub(super) fn exact(script: &Path, target: &Path, args: &str) -> bool {
    script == Path::new(SCRIPT)
        && target == Path::new(TARGET)
        && args == ARGS
        && reference_path(&crate::native::system().to_string_lossy()).as_deref()
            == Some(Path::new(r"c:\windows\system32"))
}

// The final PropertyStoreDataBlock contains just the installing account SID.
// Reconstruct it including all four sizes and terminators. Never ignore a
// variable-length suffix, accept extra properties or retain the SID.
fn property_store(sid: &str) -> Option<Vec<u8>> {
    if !sid.starts_with("S-1-5-21-")
        || sid.len() > 80
        || !sid[9..].bytes().all(|c| c.is_ascii_digit() || c == b'-')
    {
        return None;
    }
    let count = sid.len() as u32 + 1;
    let size = 59 + 2 * count;
    let mut store = Vec::new();
    for field in [size, 0xa0000009, size - 12, 0x53505331] {
        store.extend(field.to_le_bytes());
    }
    store.extend([
        0xe2, 0x8a, 0x58, 0x46, 0xbc, 0x4c, 0x38, 0x43, 0xbb, 0xfc, 0x13, 0x93, 0x26, 0x98, 0x6d,
        0xce,
    ]);
    store.extend((size - 40).to_le_bytes());
    store.extend(4u32.to_le_bytes());
    store.extend([0, 31, 0, 0, 0]);
    store.extend(count.to_le_bytes());
    store.extend(sid.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    store.extend([0; 14]);
    Some(store)
}

fn original(bytes: &[u8], sid: &str) -> Option<()> {
    let (fixed, suffix) = bytes.split_at_checked(1303)?;
    (crate::residue::hex(&Sha256::digest(fixed)) == LINK_PREFIX && suffix == property_store(sid)?)
        .then_some(())
}

pub(super) fn verified(link: &Link) -> Option<()> {
    let main = link.dir.join(r"bin\gnucash.exe");
    let direct = link.path.with_file_name("gnucash.lnk");
    if !crate::cleanup::plain(&main)
        || !main.is_file()
        || shortcuts::history_target(&direct, "")? != main
    {
        return None;
    }
    let script = shortcuts::read_bytes(&link.owned)?;
    if script.len() != 3686 || crate::residue::hex(&Sha256::digest(&script)) != SCRIPT_HASH {
        return None;
    }
    let origin = super::super::ordinary_name(&super::super::open(super::super::SHC)?)?;
    let sid = origin.split('\\').nth(3)?;
    original(&shortcuts::read_bytes(&link.path)?, sid)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_history_never_accepts_another_powershell_link_or_script() {
        let link = quote_link(
            Path::new(r"c:\program files (x86)\gnucash"),
            Path::new(r"c:\menu"),
        );
        let target = Path::new(TARGET);
        assert!(link.exact(&link.path, target, ARGS));
        for other in [
            String::new(),
            format!("{ARGS} extra"),
            ARGS.replace("gnucash", "gnucash beta"),
        ] {
            assert!(!link.exact(&link.path, target, &other));
        }
        assert!(!link.exact(&link.path.with_file_name("Personal.lnk"), target, ARGS));
        assert!(!link.exact(&link.path, Path::new(r"c:\other\powershell.exe"), ARGS));
        let sid = "S-1-5-21-1001-1002-1003-1004";
        let store = property_store(sid).unwrap();
        assert_eq!(
            store.len(),
            u32::from_le_bytes(store[..4].try_into().unwrap()) as usize + 4
        );
        assert_ne!(store, property_store(&format!("{sid}0")).unwrap());
        assert!(property_store("other").is_none());
        let mut fake = vec![0; 1303];
        fake.extend(store);
        assert!(original(&fake, sid).is_none());
    }
}
