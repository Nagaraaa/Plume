//! Synchronous WinHTTP transport for the update worker. Never expose a signed
//! redirect URL, request header or server response in an error or log message.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::{GetLastError, ERROR_INSUFFICIENT_BUFFER},
        Networking::WinHttp::*,
    },
};

type HttpResult<T> = Result<T, &'static str>;
const MAX_URL: usize = 8192;
const MAX_REDIRECTS: usize = 4;
const BUDGET: Duration = Duration::from_secs(90);
const API: &str = "api.github.com";
const RELEASES: &str = "/repos/Nagaraaa/Plume/releases";
const ASSETS: &str = "/Nagaraaa/Plume/releases/download/";

// Keep the signed query byte-for-byte. WinHTTP gets a separately validated DNS
// name, port 443 and an origin-form request target, never a full URL.
fn endpoint(url: &str, redirected: bool) -> HttpResult<(&str, &str)> {
    if url.len() > MAX_URL
        || !url.bytes().all(|c| c.is_ascii_graphic())
        || url.contains(['#', '\\', '"', '<', '>'])
    {
        return Err("invalid");
    }
    let raw = url.strip_prefix("https://").ok_or("invalid")?;
    let (host, object) = raw.split_at(raw.find('/').ok_or("invalid")?);
    let (path, query) = object.split_once('?').unwrap_or((object, ""));
    if path[1..].split('/').any(|s| {
        matches!(s, "" | "." | "..")
            || !s
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.+".contains(&c))
    }) {
        return Err("invalid");
    }
    let allowed = match host {
        API if path == RELEASES => {
            query.is_empty()
                || query.strip_prefix("per_page=").is_some_and(|n| {
                    n.bytes().all(|c| c.is_ascii_digit())
                        && n.parse::<u8>().is_ok_and(|v| (1..=100).contains(&v))
                })
        }
        API => {
            query.is_empty()
                && path
                    .strip_prefix(RELEASES)
                    .and_then(|s| s.strip_prefix("/assets/"))
                    .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
        }
        "github.com" => {
            query.is_empty()
                && path
                    .strip_prefix(ASSETS)
                    .and_then(|s| s.split_once('/'))
                    .is_some_and(|(version, name)| version.starts_with('v') && !name.contains('/'))
        }
        "release-assets.githubusercontent.com" | "objects.githubusercontent.com" => redirected,
        _ => false,
    };
    allowed.then_some((host, object)).ok_or("invalid")
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        // Each non-null handle is owned exactly once, in request/connection/session order.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

impl Handle {
    fn new(raw: *mut c_void) -> HttpResult<Self> {
        if raw.is_null() {
            return Err("network");
        }
        Ok(Self(raw))
    }

    fn option(&self, key: u32, value: u32) -> HttpResult<()> {
        // All options used here take a DWORD, copied by WinHTTP during this call.
        check(unsafe { WinHttpSetOption(self.0, key, std::ptr::from_ref(&value).cast(), 4) })
    }

    fn header(&self, key: u32) -> HttpResult<Option<String>> {
        let mut buf = [0u16; MAX_URL + 1];
        let mut bytes = size_of_val(&buf) as u32;
        // String query lengths are in bytes and exclude the trailing NUL on success.
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.0,
                key,
                null(),
                buf.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            )
        };
        if ok == 0 {
            return match unsafe { GetLastError() } {
                ERROR_WINHTTP_HEADER_NOT_FOUND => Ok(None),
                ERROR_INSUFFICIENT_BUFFER => Err("limit"),
                _ => Err("network"),
            };
        }
        if !bytes.is_multiple_of(2) || bytes as usize > MAX_URL * 2 {
            return Err("invalid");
        }
        String::from_utf16(&buf[..bytes as usize / 2])
            .map(Some)
            .map_err(|_| "invalid")
    }
}

fn check(ok: i32) -> HttpResult<()> {
    if ok == 0 {
        Err("network")
    } else {
        Ok(())
    }
}

fn redirect(status: &str, hops: usize) -> HttpResult<bool> {
    match status {
        "200" => Ok(false),
        "301" | "302" | "303" | "307" | "308" if hops < MAX_REDIRECTS => Ok(true),
        "403" | "429" => Err("rate"),
        "500" | "502" | "503" | "504" => Err("network"),
        _ => Err("invalid"),
    }
}

fn body(
    length: Option<&str>,
    limit: usize,
    mut read: impl FnMut(&mut [u8]) -> HttpResult<usize>,
) -> HttpResult<Vec<u8>> {
    let expected = match length {
        Some(s) if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) => return Err("invalid"),
        Some(s) => Some(s.parse::<usize>().map_err(|_| "limit")?),
        None => None, // A chunked response has no declared length.
    };
    if expected.is_some_and(|n| n > limit) {
        return Err("limit");
    }
    let mut out = Vec::new();
    let mut chunk = [0u8; 32 * 1024];
    loop {
        // Read at most one extra byte to detect an overlong chunked transfer.
        let capacity = chunk.len().min((limit - out.len()).saturating_add(1));
        let n = read(&mut chunk[..capacity])?;
        if n == 0 {
            break;
        }
        if n > capacity || n > limit - out.len() {
            return Err("limit");
        }
        if expected.is_some_and(|len| out.len() + n > len) {
            return Err("invalid");
        }
        out.try_reserve(n).map_err(|_| "limit")?;
        out.extend_from_slice(&chunk[..n]);
    }
    if out.is_empty() || expected.is_some_and(|n| n != out.len()) {
        return Err("invalid");
    }
    Ok(out)
}

pub(super) fn get(url: &str, limit: usize) -> Result<Vec<u8>, &'static str> {
    if limit == 0 {
        return Err("limit");
    }
    endpoint(url, false)?;
    let deadline = Instant::now() + BUDGET;
    // Synchronous mode. Keep the system's HTTPS certificate and hostname checks.
    let session = Handle::new(unsafe {
        WinHttpOpen(
            w!("Plume"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        )
    })?;
    check(unsafe { WinHttpSetTimeouts(session.0, 5_000, 8_000, 8_000, 12_000) })?;
    session.option(WINHTTP_OPTION_CONNECT_RETRIES, 1)?;
    session.option(WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, 15_000)?;
    let mut current = url.to_owned();
    for hops in 0..=MAX_REDIRECTS {
        if Instant::now() >= deadline {
            return Err("network");
        }
        let (host, object) = endpoint(&current, hops != 0)?;
        let list = host == API && object.split('?').next() == Some(RELEASES);
        let hostname: Vec<u16> = host.encode_utf16().chain([0]).collect();
        let target: Vec<u16> = object.encode_utf16().chain([0]).collect();
        // All UTF-16 buffers outlive the synchronous request. The referrer is
        // deliberately null, including on cross-host redirects.
        let connection = Handle::new(unsafe {
            WinHttpConnect(session.0, hostname.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0)
        })?;
        let request = Handle::new(unsafe {
            WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                target.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY,
            )
        })?;
        request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS,
        )?;
        request.option(
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
        )?;
        let headers = if list {
            w!("Accept: application/vnd.github+json\r\nAccept-Encoding: identity\r\n")
        } else {
            w!("Accept: application/octet-stream\r\nAccept-Encoding: identity\r\n")
        };
        check(unsafe { WinHttpSendRequest(request.0, headers, u32::MAX, null(), 0, 0, 0) })?;
        check(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;
        let status = request
            .header(WINHTTP_QUERY_STATUS_CODE)?
            .ok_or("invalid")?;
        if redirect(&status, hops)? {
            current = request.header(WINHTTP_QUERY_LOCATION)?.ok_or("invalid")?;
            continue;
        }
        if request
            .header(WINHTTP_QUERY_CONTENT_ENCODING)?
            .is_some_and(|s| !s.eq_ignore_ascii_case("identity"))
        {
            return Err("invalid");
        }
        let length = request.header(WINHTTP_QUERY_CONTENT_LENGTH)?;
        return body(length.as_deref(), limit, |buf| {
            if Instant::now() >= deadline {
                return Err("network");
            }
            let mut n = 0;
            // body() supplies a nonempty buffer of at most 32 KiB.
            check(unsafe {
                WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)
            })?;
            Ok(n as usize)
        });
    }
    Err("invalid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    const LIST: &str = "https://api.github.com/repos/Nagaraaa/Plume/releases?per_page=20";
    const EXE: &str = "https://github.com/Nagaraaa/Plume/releases/download/v0.7.0/Plume.exe";

    #[test]
    fn only_project_releases_and_signed_github_redirects() {
        assert!(endpoint(LIST, false).is_ok());
        assert!(endpoint(EXE, false).is_ok());
        assert!(endpoint(
            "https://api.github.com/repos/Nagaraaa/Plume/releases/assets/123",
            false
        )
        .is_ok());
        for host in [
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
        ] {
            let path = "/github-production-release-asset/42/x-1?sig=a%2Bb%2Fc%3D&v=1";
            let url = format!("https://{host}{path}");
            assert!(endpoint(&url, false).is_err());
            assert_eq!(endpoint(&url, true), Ok((host, path)));
        }
        for bad in [
            "http://github.com",
            "https://github.com.attacker.test",
            "https://user@github.com",
            "https://github.com@attacker.test",
            "https://github.com:8080",
            "https://github.com.",
            "https://evil.github.com",
            "https://github.com\\@attacker.test",
            "//github.com",
        ] {
            assert!(endpoint(&format!("{bad}{ASSETS}v0.7.0/Plume.exe"), true).is_err());
        }
        for bad in [
            EXE.replace("Plume/", "Other/"),
            EXE.replace("v0.7.0", ".."),
            EXE.replace("v0.7.0", "%2e%2e"),
            format!("{LIST}&token=ignored"),
            format!("{EXE}#fragment"),
            format!("{EXE}\r\nAuthorization: x"),
            format!("{EXE}\0"),
            format!("{EXE}{}", "x".repeat(MAX_URL)),
        ] {
            assert_eq!(endpoint(&bad, false), Err("invalid"));
        }
    }

    #[test]
    fn status_and_redirect_budget_are_strict() {
        assert_eq!(redirect("200", MAX_REDIRECTS), Ok(false));
        assert_eq!(redirect("302", 0), Ok(true));
        assert_eq!(redirect("307", MAX_REDIRECTS), Err("invalid"));
        for status in ["204", "206", "304", "401", "404"] {
            assert_eq!(redirect(status, 0), Err("invalid"));
        }
        for status in ["403", "429"] {
            assert_eq!(redirect(status, 0), Err("rate"));
        }
        assert_eq!(redirect("503", 0), Err("network"));
    }

    #[test]
    fn body_checks_declared_and_actual_size_even_without_a_length() {
        let sample = |len, limit| {
            let mut data = b"abcd".as_slice();
            body(len, limit, |buf| data.read(buf).map_err(|_| "network"))
        };
        assert_eq!(sample(Some("4"), 4).unwrap(), b"abcd");
        assert_eq!(sample(None, 4).unwrap(), b"abcd");
        assert_eq!(sample(None, 3), Err("limit"));
        assert_eq!(sample(Some("5"), 6), Err("invalid"));
        assert_eq!(sample(Some("3"), 6), Err("invalid"));
        assert_eq!(sample(Some("+4"), 6), Err("invalid"));
        assert_eq!(
            body(Some("100"), 2, |_| panic!("unexpected read")),
            Err("limit")
        );
        assert_eq!(body(None, 3, |_| Ok(0)), Err("invalid"));
        assert_eq!(body(None, 3, |_| Err("network")), Err("network"));
    }

    #[test]
    #[ignore = "Reads public GitHub release metadata and the 0.7.0 EXE into memory only"]
    fn live_public_releases_and_published_exe() {
        use sha2::{Digest, Sha256};
        use std::fmt::Write as _;
        let json = get(LIST, 4 * 1024 * 1024).expect("release list");
        let releases: Vec<serde_json::Value> = serde_json::from_slice(&json).expect("release JSON");
        assert!(!releases.is_empty());
        let bytes = get(EXE, 16 * 1024 * 1024).expect("published EXE");
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(&bytes) {
            write!(&mut digest, "{byte:02x}").unwrap();
        }
        assert_eq!(
            digest,
            "f8350bee5ab1771dc661d48d6ef2bde91378679cbe746d4d31e1df1bc10a6400"
        );
    }
}
