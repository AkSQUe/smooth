//! Where new versions of this fork come from: the repository it was built from, on this computer. Whatever is committed
//! to `main` there is the newest version. It is taken out of the repository and built apart from it, so neither unfinished
//! work in the folder nor the public repository ever ends up in the program.
use smooth_core::i18n::tr;
use smooth_core::release::{Note, Release, Version};
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

/// The commit this program was built from; empty for a build of whatever was in the folder.
pub const BUILD: &str = env!("SMOOTH_COMMIT");
const REPO: &str = env!("SMOOTH_REPO");
const BRANCH: &str = "refs/heads/main";

/// What `--version` says.
pub fn own() -> String {
    smooth_core::release::label(Version::own(), BUILD)
}

fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The newest version, if the repository can be read.
pub fn newest() -> Option<Release> {
    look(Path::new(REPO), BUILD)
}
fn look(repo: &Path, own: &str) -> Option<Release> {
    let build = git(repo, &["rev-parse", "--verify", BRANCH])?;
    let manifest = git(repo, &["show", &format!("{build}:Cargo.toml")])?;
    let version = manifest.lines().find_map(|l| l.strip_prefix("version = ")).and_then(|v| Version::parse(v.trim_matches('"')))?;
    let log = |range: &str| git(repo, &["log", "--no-merges", "--format=%s", "-n", "30", range]);
    // A build of something that is not in the repository has nothing to be compared with.
    let since = Some(own).filter(|o| !o.is_empty()).and_then(|o| log(&format!("{o}..{build}")));
    let list = since.or_else(|| log(&build))?;
    let notes = list.lines().map(|l| Note::Item(l.into())).collect();
    Some(Release { version, notes, build, url: String::new(), api: String::new(), size: 0, sum: String::new(), page: String::new() })
}

/// Build that version. `told` hears how far it is, from 0 to 1.
pub fn build(r: &Release, told: impl FnMut(f32)) -> Result<Vec<u8>, String> {
    let work = Path::new(REPO).join("target").join("update");
    let src = work.join("src");
    unpack(Path::new(REPO), &r.build, &src)?;
    compile(&src, &work, &r.build, told)?;
    std::fs::read(work.join("release").join("smooth.exe")).map_err(|e| e.to_string())
}

fn unpack(repo: &Path, commit: &str, to: &Path) -> Result<(), String> {
    let wrong = |e: std::io::Error| e.to_string();
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(wrong)?;
    }
    std::fs::create_dir_all(to).map_err(wrong)?;
    let tar = to.with_extension("tar");
    let file = format!("--output={}", tar.display());
    git(repo, &["archive", "--format=tar", &file, commit, "Cargo.toml", "Cargo.lock", "crates"]).ok_or(tr("The repository on this computer cannot be read"))?;
    // `-m`: the files are new now. With the time of their commit cargo could take them for what it has built before.
    let program = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\tar.exe");
    let ok = Command::new(program).arg("-xmf").arg(&tar).arg("-C").arg(to).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).status().map_err(wrong)?.success();
    let _ = std::fs::remove_file(tar);
    ok.then_some(()).ok_or_else(|| tr("The repository on this computer cannot be read").into())
}

/// Smooth may have been started before the tools were installed, so it does not count on `PATH`.
fn cargo() -> PathBuf {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".cargo")));
    home.map(|h| h.join(r"bin\cargo.exe")).filter(|p| p.exists()).unwrap_or_else(|| "cargo".into())
}

fn compile(src: &Path, target: &Path, commit: &str, mut told: impl FnMut(f32)) -> Result<(), String> {
    // Half of the processor and behind everything else: somebody is using this computer.
    let jobs = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1)).to_string();
    let mut p = Command::new(cargo())
        .args(["build", "--release", "--locked", "--package", "smooth-shell", "--jobs", &jobs, "--target-dir"])
        .arg(target)
        .current_dir(src)
        .env("SMOOTH_COMMIT", commit)
        .env("SMOOTH_REPO", REPO)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0)
        .spawn()
        .map_err(|e| format!("cargo: {e}"))?;
    let (mut steps, mut wrong) = (0, None);
    for l in p.stderr.take().map(BufReader::new).into_iter().flat_map(|r| r.lines().map_while(Result::ok)) {
        if l.trim_start().starts_with("Compiling") {
            steps += 1;
            told(share(steps));
        } else if wrong.is_none() && l.starts_with("error") {
            wrong = Some(l);
        }
    }
    let ok = p.wait().is_ok_and(|s| s.success());
    ok.then_some(()).ok_or_else(|| format!("{} {}", tr("The new version could not be built:"), wrong.unwrap_or_default()))
}
/// Nobody knows how many steps there will be, only that the last one takes the longest.
fn share(steps: u32) -> f32 {
    0.9 * steps as f32 / (steps as f32 + 6.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("smooth-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("crates")).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]).unwrap();
        std::fs::write(dir.join("Cargo.lock"), "").unwrap();
        dir
    }
    fn commit(dir: &Path, version: &str, text: &str, subject: &str) -> String {
        std::fs::write(dir.join("Cargo.toml"), format!("[workspace.package]\nversion = \"{version}\"\n")).unwrap();
        std::fs::write(dir.join("crates").join("a.rs"), text).unwrap();
        git(dir, &["add", "Cargo.toml", "Cargo.lock", "crates"]).unwrap();
        git(dir, &["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "commit", "-q", "-m", subject]).unwrap();
        git(dir, &["rev-parse", "HEAD"]).unwrap()
    }
    #[test]
    fn what_is_committed_is_the_newest_version() {
        let dir = repo("look");
        assert!(look(&dir, "").is_none());
        let a = commit(&dir, "1.2.3", "one", "First");
        let b = commit(&dir, "1.2.3", "two", "Second");
        let items = |own: &str| look(&dir, own).unwrap().notes;
        assert_eq!(items(&a), [Note::Item("Second".into())]);
        assert_eq!(items("").len(), 2);
        assert_eq!(items("0123456789012345678901234567890123456789").len(), 2);
        let r = look(&dir, &b).unwrap();
        assert_eq!((r.version, r.build.as_str(), r.notes.len()), (Version(1, 2, 3), b.as_str(), 0));
        assert!(!r.newer(Version(1, 2, 3), &b) && r.newer(Version(1, 2, 3), &a) && r.newer(Version(1, 2, 3), ""));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn unfinished_work_stays_out_of_it() {
        let dir = repo("unpack");
        let a = commit(&dir, "1.0.0", "committed", "First");
        std::fs::write(dir.join("crates").join("a.rs"), "not yet").unwrap();
        std::fs::write(dir.join("crates").join("b.rs"), "not yet").unwrap();
        let to = dir.join("target").join("src");
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("left.rs"), "from the last time").unwrap();
        unpack(&dir, &a, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to.join("crates").join("a.rs")).unwrap(), "committed");
        assert!(!to.join("crates").join("b.rs").exists() && !to.join("left.rs").exists());
        // Newer than anything built from it before.
        assert!(to.join("Cargo.toml").metadata().unwrap().modified().unwrap().elapsed().unwrap().as_secs() < 60);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn progress_never_goes_back_or_claims_to_be_done() {
        assert!((1..500).all(|n| share(n) < share(n + 1) && share(n) < 0.9));
    }
    #[test]
    #[ignore = "builds the program"]
    fn the_newest_version_can_be_built_and_says_so() {
        let r = newest().unwrap();
        let exe = std::env::temp_dir().join(format!("smooth-built-{}.exe", std::process::id()));
        let mut last = 0.0;
        std::fs::write(&exe, build(&r, |v| last = v).unwrap()).unwrap();
        let out = Command::new(&exe).arg("--version").output().unwrap();
        let _ = std::fs::remove_file(&exe);
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), format!("Smooth {}", r.label()));
        assert!(last > 0.0);
    }
}
