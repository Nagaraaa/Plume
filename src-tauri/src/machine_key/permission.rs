//! One native Windows permission request. No WebView, script, file from the
//! profile, registry path or value is accepted by the elevated entry point.
//! The parent keeps the inspected read-only key open until the worker exits.
use super::{
    checked, rename, saved_name, Item, Leaf, Namespace, RegKey, Res, CHANGED, DENIED, PERMISSION,
};
use crate::{i18n::Lang, ChangeError, ChangeResult};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{DuplicateHandle, DUPLICATE_SAME_ACCESS, HANDLE, WAIT_TIMEOUT},
    Security::{EqualSid, GetTokenInformation, TokenSessionId, TokenUser, TOKEN_QUERY, TOKEN_USER},
    System::Threading::*,
};

#[cfg(not(test))]
pub(crate) const SWITCH: &str = "--plume-machine-key";

// Reserved helper status. Unexpected exits and missing prompts are errors.
pub(crate) const CANCELLED: u32 = 0x504C_0004;

fn outcome(status: Res<u32>) -> ChangeResult {
    match status {
        Ok(0) => Ok(()),
        Ok(CANCELLED) => Err(ChangeError::Cancelled),
        Ok(2) => Err(CHANGED.into()),
        Ok(3) => Err(super::OCCUPIED.into()),
        _ => Err(DENIED.into()),
    }
}

struct Request {
    folder_hash: Option<String>,
    owner: u32,
    handle: usize,
    id: String,
    modified: u64,
    digest: String,
    restore: bool,
    lang: Lang,
}

impl Request {
    fn for_key(it: &Item, key: &RegKey, restore: bool) -> Res<Self> {
        saved_name(&it.id).ok_or(CHANGED)?;
        Leaf::from_item(it).ok_or(CHANGED)?;
        Ok(Self {
            folder_hash: None,
            owner: std::process::id(),
            handle: key.raw_handle() as usize,
            id: it.id.clone(),
            modified: it.modified,
            digest: it.digest.clone(),
            restore,
            lang: Lang::current(),
        })
    }

    fn encode(&self) -> String {
        format!(
            "{} {} {} {} {} {} {}{}",
            self.owner,
            self.handle,
            self.id,
            self.modified,
            self.digest,
            if self.restore { "undo" } else { "hold" },
            self.lang.text("fr", "en"),
            self.folder_hash
                .as_ref()
                .map(|h| format!(" data {h}"))
                .unwrap_or_default()
        )
    }

    // Keep the display context separate from the authorization request.
    fn with_window(args: &[String]) -> Option<(Self, usize, bool)> {
        let (raw, rest) = args.split_last()?;
        let (theme, fields) = rest.split_last()?;
        let dark = match theme.as_str() {
            "dark" => true,
            "light" => false,
            _ => return None,
        };
        let hwnd = raw.parse::<usize>().ok()?;
        if hwnd == 0 || hwnd >= isize::MAX as usize || hwnd.to_string() != *raw {
            return None;
        }
        Some((Self::parse(fields)?, hwnd, dark))
    }

    fn parse(args: &[String]) -> Option<Self> {
        let (fields, folder_hash) = match args {
            [fields @ .., tag, hash]
                if fields.len() == 7 && tag == "data" && super::data::valid_hash(hash) =>
            {
                (fields, Some(hash.clone()))
            }
            _ => (args, None),
        };
        let [pid, handle, id, time, digest, mode, language] = fields else {
            return None;
        };
        let req = Self {
            folder_hash,
            owner: pid.parse().ok()?,
            handle: handle.parse().ok()?,
            id: id.clone(),
            modified: time.parse().ok()?,
            digest: digest.clone(),
            restore: mode == "undo",
            lang: if language == "en" { Lang::En } else { Lang::Fr },
        };
        saved_name(id)?;
        (req.owner != 0
            && req.modified != 0
            && req.handle > 0
            && req.handle < isize::MAX as usize
            && digest.len() == 64
            && digest.bytes().all(|b| b.is_ascii_hexdigit())
            && req.encode() == args.join(" "))
        .then_some(req)
    }
}

fn account(process: HANDLE) -> Option<([usize; 16], u32)> {
    let mut raw = ptr::null_mut();
    let mut sid = [0usize; 16];
    let mut session = 0u32;
    let mut used = 0;
    // SAFETY: the token handle has one owner. Both aligned buffers cover
    // the requested token data including the maximum user SID on x64.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut raw) == 0 {
            return None;
        }
        let token = OwnedHandle::from_raw_handle(raw);
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenSessionId,
            ptr::from_mut(&mut session).cast(),
            4,
            &mut used,
        ) == 0
            || GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                sid.as_mut_ptr().cast(),
                std::mem::size_of_val(&sid) as u32,
                &mut used,
            ) == 0
        {
            return None;
        }
        let source = (*sid.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let mut copy = [0usize; 16];
        if windows_sys::Win32::Security::CopySid(
            std::mem::size_of_val(&copy) as u32,
            copy.as_mut_ptr().cast(),
            source,
        ) == 0
        {
            return None;
        }
        Some((copy, session))
    }
}

fn alive(owner: &OwnedHandle) -> bool {
    // SAFETY: this process handle stays open for the entire call.
    unsafe { WaitForSingleObject(owner.as_raw_handle(), 0) == WAIT_TIMEOUT }
}

fn requester(pid: u32) -> Option<OwnedHandle> {
    let mut image = vec![0u16; 32768];
    let mut size = image.len() as u32;
    // SAFETY: no process memory is read. Query the image, token and lifetime
    // of the requesting copy before duplicating its single read handle.
    unsafe {
        let raw = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_DUP_HANDLE | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if raw.is_null() {
            return None;
        }
        let owner = OwnedHandle::from_raw_handle(raw);
        if QueryFullProcessImageNameW(raw, 0, image.as_mut_ptr(), &mut size) == 0 || !alive(&owner)
        {
            return None;
        }
        let name = String::from_utf16(image.get(..size as usize)?).ok()?;
        if std::env::current_exe().ok()? != std::path::Path::new(&name) {
            return None;
        }
        let (mut me, session) = account(GetCurrentProcess())?;
        let (mut peer, other) = account(raw)?;
        #[cfg(test)]
        let other = tests::peer_identity(&mut peer, other);
        (session == other && EqualSid(me.as_mut_ptr().cast(), peer.as_mut_ptr().cast()) != 0)
            .then_some(owner)
    }
}

// Compare kernel names of two open handles. In particular a private hive,
// a different view and a similarly named HKCU key cannot name the HKLM leaf.
pub(super) fn name(handle: HANDLE) -> Option<Vec<u32>> {
    use windows_sys::Wdk::System::Registry::{KeyNameInformation, NtQueryKey};
    let mut data = vec![0u32; 1024];
    let mut length = 0;
    // SAFETY: NtQueryKey rejects non-key handles. The bounded, aligned
    // buffer is local to this call. No registry data is passed back to the UI.
    if unsafe {
        NtQueryKey(
            handle,
            KeyNameInformation,
            data.as_mut_ptr().cast(),
            4096,
            &mut length,
        )
    } != 0
        || !(6..=4096).contains(&length)
        || data[0] != length - 4
    {
        return None;
    }
    data.truncate((length as usize).div_ceil(4));
    Some(data)
}

fn source(owner: &OwnedHandle, handle: usize) -> Option<RegKey> {
    let mut result = ptr::null_mut();
    // SAFETY: the duplicated handle is never inherited and gets no additional
    // access. It is closed on every return path, including malformed requests.
    unsafe {
        if DuplicateHandle(
            owner.as_raw_handle(),
            handle as HANDLE,
            GetCurrentProcess(),
            &mut result,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        ) == 0
        {
            return None;
        }
        if name(result).is_none() {
            drop(OwnedHandle::from_raw_handle(result));
            return None;
        }
        Some(RegKey::predef(result))
    }
}

// The requester does not supply a view or a path. Derive a candidate only
// from machine metadata, then require kernel identity in exactly one view.
fn resolve<'a>(snap: &'a super::Snapshot, req: &Request, expected: &[u32]) -> Option<Leaf<'a>> {
    if snap.installer_language {
        // The worker still reopens this one fixed path and checks both
        // handles before prompting. No other direct Software child qualifies.
        return req.folder_hash.is_none().then(super::notepad::leaf);
    }
    let mut matched = None;
    for namespace in [Namespace::Native, Namespace::X86] {
        let leaf = Leaf {
            namespace,
            ..Leaf::new(&snap.publisher, &snap.product)?
        };
        let from = if req.restore && req.folder_hash.is_none() {
            leaf.saved(&req.id)?
        } else {
            leaf.product.to_owned()
        };
        if leaf
            .parent(false)
            .and_then(|base| leaf.open(&base, &from, 0))
            .is_ok_and(|key| name(key.raw_handle()).as_deref() == Some(expected))
        {
            if matched.is_some() {
                return None;
            }
            matched = Some(leaf);
        }
    }
    matched
}

fn worker(req: Request, confirm: impl FnOnce(Lang, &str, bool) -> Option<bool>) -> ChangeResult {
    let owner = requester(req.owner).ok_or(DENIED)?;
    let source = source(&owner, req.handle).ok_or(DENIED)?;
    let expected = name(source.raw_handle()).ok_or(CHANGED)?;
    let snap = super::snapshot::root_identity(&source).ok_or(CHANGED)?;
    let leaf = resolve(&snap, &req, &expected).ok_or(CHANGED)?;
    let item = Item {
        path: leaf.path(),
        name: leaf.product.to_string(),
        category: "Registre".into(),
        id: req.id,
        modified: req.modified,
        digest: req.digest,
        note: PERMISSION.into(),
        partial: false,
        movable: true,
        reviewed: false,
        system_bin: false,
        safety: None,
        bytes: 0,
        date: String::new(),
    };
    let verify = || -> Res<()> {
        let is_key = req.folder_hash.is_none();
        let (_, live) = checked(&item, req.restore && is_key, is_key)?;
        if !alive(&owner)
            || name(live.raw_handle()).as_ref() != Some(&expected)
            || name(source.raw_handle()).as_ref() != Some(&expected)
        {
            return Err(CHANGED.into());
        }
        Ok(())
    };
    verify()?;
    // The operator must explicitly approve the actual machine resource in this
    // process too. The request itself cannot authorize a privileged rename.
    let path = match &req.folder_hash {
        Some(hash) => super::data::prompt_path(&item, hash, req.restore)?,
        None => item.path.clone(),
    };
    if !confirm(req.lang, &path, req.restore).ok_or(DENIED)? {
        return Err(ChangeError::Cancelled);
    }
    verify()?;
    if let Some(hash) = &req.folder_hash {
        return super::data::rename(&item, hash, req.restore).map_err(Into::into);
    }
    rename(&item, req.restore).map_err(Into::into)
}

#[cfg(not(test))]
pub(crate) fn dispatch() {
    use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(SWITCH)) {
        return;
    }
    let run = || -> Option<ChangeResult> {
        // SAFETY: no arguments or buffers. Never request elevation recursively.
        if unsafe { IsUserAnAdmin() } == 0 {
            return None;
        }
        let args = args
            .map(|arg| arg.into_string().ok())
            .collect::<Option<Vec<_>>>()?;
        let (req, window, dark) = Request::with_window(&args)?;
        let pid = req.owner;
        let window = window as windows_sys::Win32::Foundation::HWND;
        if pid == std::process::id() {
            return None;
        }
        Some(worker(req, |lang, path, restore| {
            crate::confirmation::confirm_key(window, pid, dark, lang, path, restore)
        }))
    };
    let code = match run() {
        Some(Ok(())) => 0,
        Some(Err(ChangeError::Cancelled)) => CANCELLED as i32,
        Some(Err(ChangeError::Failed(e))) if e == CHANGED || e == super::data::CHANGED => 2,
        Some(Err(ChangeError::Failed(e))) if e == super::OCCUPIED => 3,
        _ => 1,
    };
    std::process::exit(code)
}

pub(super) fn folder(key: &Item, restore: bool, hash: &str) -> ChangeResult {
    let (_, source) = checked(key, false, false)?;
    let mut req = Request::for_key(key, &source, restore)?;
    req.folder_hash = Some(hash.to_owned());
    #[cfg(test)]
    {
        let _ = req.encode();
        Err(super::data::DENIED.into())
    }
    #[cfg(not(test))]
    match crate::native::machine_permission(&req.encode()) {
        Ok(0) => Ok(()),
        Ok(CANCELLED) => Err(ChangeError::Cancelled),
        Ok(2) => Err(super::data::CHANGED.into()),
        Ok(3) => Err(super::OCCUPIED.into()),
        _ => Err(super::data::DENIED.into()),
    }
}

pub(super) fn request(item: &Item, restore: bool) -> ChangeResult {
    let (_, source) = checked(item, restore, false)?;
    let req = Request::for_key(item, &source, restore)?;
    #[cfg(not(test))]
    {
        outcome(crate::native::machine_permission(&req.encode()))?;
    }
    #[cfg(test)]
    {
        let req = Request::parse(
            &req.encode()
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
        .ok_or(CHANGED)?;
        let id = req.id.clone();
        worker(req, |_, _, _| {
            use std::{fs::File, os::windows::fs::OpenOptionsExt};
            use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_FLAG_BACKUP_SEMANTICS};
            let dir = crate::cleanup::vault().unwrap().join(&id);
            // Probe for write/rename access only. No destructive operation.
            assert_eq!(
                File::options()
                    .write(true)
                    .open(dir.join("origine.json"))
                    .unwrap_err()
                    .raw_os_error(),
                Some(32)
            );
            assert_eq!(
                File::options()
                    .access_mode(DELETE)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                    .open(&dir)
                    .unwrap_err()
                    .raw_os_error(),
                Some(32)
            );
            TEST_PERMISSION.get()
        })?;
    }
    let leaf = Leaf::from_item(item).ok_or(CHANGED)?;
    let base = leaf.parent(false).map_err(|_| CHANGED)?;
    let saved = leaf.saved(&item.id).ok_or(CHANGED)?;
    let (from, to) = if restore {
        (&saved, &item.name)
    } else {
        (&item.name, &saved)
    };
    if !leaf.missing(&base, from)
        || !leaf
            .open(&base, to, 0)
            .is_ok_and(|k| leaf.read(&k).is_some_and(|s| s.digest == item.digest))
    {
        return Err(CHANGED.into());
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_PERMISSION: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;
    thread_local! {
        static DIFFERENT_USER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static DIFFERENT_SESSION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) fn peer_identity(copy: &mut [usize; 16], session: u32) -> u32 {
        if DIFFERENT_USER.take() {
            use windows_sys::Win32::Security::{CreateWellKnownSid, WinNullSid};
            let mut size = std::mem::size_of_val(copy) as u32;
            // Substitute only the private SID copy, never a Windows token.
            assert_ne!(
                unsafe {
                    CreateWellKnownSid(
                        WinNullSid,
                        ptr::null_mut(),
                        copy.as_mut_ptr().cast(),
                        &mut size,
                    )
                },
                0
            );
        }
        if DIFFERENT_SESSION.take() {
            session.wrapping_add(1)
        } else {
            session
        }
    }

    #[test]
    fn requester_rejects_a_different_identity_or_session() {
        let pid = std::process::id();
        assert!(requester(pid).is_some());
        DIFFERENT_USER.set(true);
        assert!(requester(pid).is_none());
        assert!(!DIFFERENT_USER.take());
        DIFFERENT_SESSION.set(true);
        assert!(requester(pid).is_none());
        assert!(!DIFFERENT_SESSION.take());
        assert!(requester(pid).is_some());
    }

    #[test]
    fn only_a_deliberate_cancel_is_silent() {
        assert!(outcome(Ok(0)).is_ok());
        assert!(matches!(
            outcome(Ok(CANCELLED)),
            Err(ChangeError::Cancelled)
        ));
        for status in [
            Ok(1),
            Ok(2),
            Ok(3),
            Ok(5),
            Ok(1223),
            Ok(u32::MAX),
            Err("failure".into()),
        ] {
            assert!(matches!(outcome(status), Err(ChangeError::Failed(_))));
        }
    }

    #[test]
    fn permission_accepts_only_canonical_requests() {
        let req = Request {
            folder_hash: None,
            owner: 123,
            handle: 128,
            id: "123456789012345-123".into(),
            modified: 42,
            digest: "ab".repeat(32),
            restore: false,
            lang: Lang::Fr,
        };
        let args: Vec<_> = req.encode().split_whitespace().map(str::to_owned).collect();
        assert!(Request::parse(&args).is_some());
        assert!(Request::with_window(&args).is_none());
        let mut prompt = args.clone();
        prompt.push("543210".into());
        assert!(Request::with_window(&prompt).is_none());
        prompt.insert(args.len(), "dark".into());
        let (decoded, window, dark) = Request::with_window(&prompt).unwrap();
        assert!(dark);
        for bad in ["", "system", "Dark", "light dark", "0"] {
            prompt[args.len()] = bad.into();
            assert!(Request::with_window(&prompt).is_none());
        }
        prompt[args.len()] = "light".into();
        assert!(!Request::with_window(&prompt).unwrap().2);
        assert_eq!(decoded.encode(), req.encode());
        assert_eq!(window, 543210);
        for bad in [
            "0",
            "-1",
            "+1",
            "001",
            "0x1234",
            "1 2",
            "18446744073709551615",
        ] {
            *prompt.last_mut().unwrap() = bad.into();
            assert!(Request::with_window(&prompt).is_none());
        }
        for (index, replacement) in [
            (0, "0"),
            (1, "-1"),
            (2, r"HKLM\Software\Other"),
            (3, "0"),
            (4, "abcdef"),
            (5, "delete"),
            (6, "fr -extra"),
        ] {
            let mut bad = args.clone();
            bad[index] = replacement.into();
            assert!(Request::parse(&bad).is_none());
        }
        let mut data = args.clone();
        data.extend(["data".into(), "ab".repeat(32)]);
        assert_eq!(
            Request::parse(&data).unwrap().folder_hash,
            Some("ab".repeat(32))
        );
        for bad in ["..", r"C:\ProgramData\Fake", "abcd", &"FF".repeat(32)] {
            *data.last_mut().unwrap() = bad.into();
            assert!(Request::parse(&data).is_none());
        }
        let mut extra = args;
        extra.push("extra".into());
        assert!(Request::parse(&extra).is_none());
    }
}
