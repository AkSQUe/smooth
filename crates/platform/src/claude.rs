//! The Claude app and Claude Code on this computer. Nothing of theirs is changed, and no password or token is read.
use smooth_core::claude::{link, session, Session};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

/// The folders of the app: as a package it may have one of its own that others see elsewhere.
fn roots() -> Vec<PathBuf> {
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
    let packages = var("LOCALAPPDATA").and_then(|l| std::fs::read_dir(l.join("Packages")).ok()).into_iter().flatten().flatten();
    let own = packages.filter(|e| e.file_name().to_string_lossy().starts_with("Claude_")).map(|e| e.path().join(r"LocalCache\Roaming\Claude"));
    var("APPDATA").map(|a| a.join("Claude")).into_iter().chain(own).filter(|p| p.is_dir()).collect()
}
fn inside(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

/// The sessions that something has happened in since then, Unix seconds.
fn sessions(since: i64) -> Vec<Session> {
    let since = UNIX_EPOCH + Duration::from_secs(since.max(0) as u64);
    let changed = |p: &PathBuf| p.metadata().and_then(|m| m.modified()).is_ok_and(|t: SystemTime| t >= since);
    let read = |p: PathBuf| {
        let id = p.file_stem()?.to_str()?.to_string();
        link(&id)?;
        Session::read(&id, &std::fs::read_to_string(&p).ok()?)
    };
    // An account, an organisation, and in there a file for each session.
    let files = roots().into_iter().flat_map(|r| inside(&r.join("claude-code-sessions"))).flat_map(|a| inside(&a)).flat_map(|o| inside(&o));
    files.filter(|p| p.extension().is_some_and(|e| e == "json")).filter(changed).filter_map(read).collect()
}
/// The address of the session that a notification is about. Reads files, so not for the thread of the interface.
pub fn about(title: &str, body: &str, at: i64) -> Option<String> {
    // The session is written down again when it says something, which may be a little before the notification.
    link(&session(title, body, at, &sessions(at - 600))?.id)
}

/// Claude Code: installed by itself, or the copy that came with the app.
fn program() -> Option<PathBuf> {
    let own = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".local\bin\claude.exe");
    let number = |p: &Path| p.file_name().map(|n| n.to_string_lossy().split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());
    let with_app = || roots().into_iter().flat_map(|r| inside(&r.join("claude-code"))).filter(|p| p.join("claude.exe").is_file()).max_by_key(|p| number(p));
    Some(own).filter(|p| p.is_file()).or_else(|| with_app().map(|p| p.join("claude.exe")))
}
/// What Claude Code answers to `/usage`. That goes through its own sign-in and asks no model, so it uses nothing up;
/// the budget makes sure of it. It goes through the sessions of the last week and takes its time.
pub fn usage(dir: &Path) -> Option<String> {
    let mut c = Command::new(program()?);
    c.args(["-p", "/usage", "--max-budget-usd", "0.01", "--no-session-persistence", "--strict-mcp-config", "--setting-sources", "", "--tools", ""]);
    c.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut p = c.creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0).spawn().ok()?;
    let mut out = p.stdout.take()?;
    let text = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = out.read_to_end(&mut b);
        b
    });
    let since = Instant::now();
    let done = loop {
        match p.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if since.elapsed() < Duration::from_secs(120) => std::thread::sleep(Duration::from_millis(250)),
            _ => {
                let _ = p.kill();
                let _ = p.wait();
                break false;
            }
        }
    };
    let text = text.join().ok()?;
    done.then(|| String::from_utf8_lossy(&text).into_owned())
}
