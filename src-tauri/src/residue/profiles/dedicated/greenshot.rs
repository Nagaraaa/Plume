//! Greenshot 1.3.328 x64. Only the stock icon, first-run settings and
//! startup diagnostics are recognized. A single screenshot, custom command,
//! credential or unfamiliar line must keep the corresponding directory.
use super::{envpath, hex, Digest, Sha256};
use chrono::{DateTime, NaiveDateTime};

const VERSION: &str = "1.3.328";
const ICON: &str = "e3d3698ef42414f2263ba7b9a919a9fc74132b68d7adbb305d72c84715b98386";
// Reference templates contain no user name, timestamp or installation path.
const DEFAULTS: &str = "84b0ad1f5cd0186512d50cdf7176d2b8026d49fdddb33d20307ec951717a06d5";
const FIRST_LAUNCH: &str = "2ab562454ef5ab894f0d3e5899b89680bc273fce18ea3c6b5c3dc5f2a3f0c8f3";
const OFFLINE_TRACE: &str = "2d74af009151ab43c677ab6a23610ffaddcfdd8b57d8aaae4dbefa132eabd4a1";

fn matches(bytes: &[u8], hash: &str) -> Option<()> {
    (hex(&Sha256::digest(bytes)) == hash).then_some(())
}

pub(super) fn recognize(name: &str, bytes: &[u8], version: Option<&str>) -> Option<()> {
    if version.is_some_and(|v| v != VERSION) {
        return None;
    }
    if name == "greenshot.png" {
        return matches(bytes, ICON);
    }
    let text = std::str::from_utf8(bytes).ok()?;
    if text.contains('\0') {
        return None;
    }
    match name {
        "Greenshot.ini" => {
            let desktop = envpath("USERPROFILE").join("Desktop");
            let dir = desktop.to_str()?;
            if text.contains("<DESKTOP>") || text.matches(dir).count() != 2 {
                return None;
            }
            matches(text.replace(dir, "<DESKTOP>").as_bytes(), DEFAULTS)
        }
        "Greenshot.log" => startup(text.strip_prefix('\u{feff}')?),
        _ => None,
    }
}

fn session(line: &str) -> Option<()> {
    let (time, os) = line
        .strip_prefix("Software version: 1.3.328 - a771a8c7c1 (64 bit), .NET runtime version: 4.0.30319.42000+, Time: ")?
        .split_once(", OS: Windows ")?;
    DateTime::parse_from_str(time, "%Y-%m-%d %H:%M:%S %:z").ok()?;
    let (windows, os) = os.split_once(" x64 build ")?;
    let (build, counts) = os.split_once(", GDI object count: ")?;
    let (gdi, objects) = counts
        .strip_suffix(", ")?
        .split_once(", User object count: ")?;
    (matches!(windows, "10" | "11")
        && [build, gdi, objects]
            .iter()
            .all(|n| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit())))
    .then_some(())
}

fn startup(text: &str) -> Option<()> {
    let app = envpath("ProgramFiles").join("Greenshot");
    let profile = envpath("APPDATA").join("Greenshot");
    if text.contains("<PROGRAM>") || text.contains("<PROFILE>") {
        return None;
    }
    let mut messages = vec![];
    let mut lines = text.lines();
    let (mut started, mut ended) = (false, false);
    while let Some(line) = lines.next() {
        let (stamp, rest) = line.split_at_checked(23)?;
        NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M:%S,%3f").ok()?;
        let (thread, entry) = rest.strip_prefix(" [")?.split_once("] ")?;
        let (level, msg) = entry.split_once(" - ")?;
        if thread != "Greenshot" && thread.parse::<u16>().is_err() {
            return None;
        }
        match msg {
            "[Greenshot.Helpers.UpdateService] Checking for updates from https://getgreenshot.org/update-feed.json" |
            "[Greenshot.Helpers.UpdateService] Starting background task to check for updates" if level == "INFO " => {}
            "[Greenshot.Helpers.UpdateService] Error occurred when trying to check for updates." if level == "ERROR" => {
                // Only the known offline exception, with no arbitrary payload.
                let trace = lines.by_ref().take(18).collect::<Vec<_>>().join("\n");
                matches(trace.as_bytes(), OFFLINE_TRACE)?;
            }
            _ if thread != "Greenshot" || !matches!(level, "INFO " | "WARN ") => return None,
            _ => {
                if let Some(fields) = msg.strip_prefix("[Greenshot.Forms.MainForm] Starting: ") {
                    if started { return None; }
                    session(fields)?;
                    started = true;
                } else if let Some(fields) = msg.strip_prefix("[Greenshot.Forms.MainForm] Exit: ") {
                    if !started || ended { return None; }
                    session(fields)?;
                    ended = true;
                } else {
                    messages.push(msg.replace(app.to_str()?, "<PROGRAM>").replace(profile.to_str()?, "<PROFILE>"));
                }
            }
        }
    }
    if !ended {
        return None;
    }
    messages.sort_unstable();
    matches(messages.join("\n").as_bytes(), FIRST_LAUNCH)
}
