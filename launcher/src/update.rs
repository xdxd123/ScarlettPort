//! Updates from GitHub Releases (public API, no token). On request the release ZIP is downloaded
//! into `ScarlettPort.update\` in the launcher's own folder, checked against the release's
//! SHA256SUMS.txt and extracted to `ScarlettPort.update\staging`. Nothing from it runs until the
//! next start, which swaps the staged files in (each a rename on the same drive) and keeps the
//! replaced ones in `ScarlettPort.previous\` for a rollback. Nothing is written to %TEMP%.
//!
//! The checksum list comes from the same release as the ZIP, so it only shows that the download
//! arrived whole. It does not show who published the release (there is no signature check yet).
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

const API: &str = "https://api.github.com/repos/ZigZagBoi1/ScarlettPort/releases?per_page=10";
const AGENT: &str = concat!("ScarlettPort-launcher/", env!("CARGO_PKG_VERSION"));
/// Release assets are only taken from this repository's own release downloads.
const DOWNLOADS: &str = "https://github.com/ZigZagBoi1/ScarlettPort/releases/download/";
/// What the swap moves: the launcher, its runtime folder and the text files at the ZIP's top
/// level. (A `SHA256SUMS.txt` beside the launcher is the user's own download; the ZIP keeps its
/// list inside `runtime\`.)
const ITEMS: [&str; 4] = ["ScarlettPort.exe", "runtime", "README.txt", "LICENSE.md"];
/// The download and staging folder beside the launcher.
const UPDATE_DIR: &str = "ScarlettPort.update";
/// The replaced version, kept for a rollback.
const PREVIOUS_DIR: &str = "ScarlettPort.previous";
/// The name launchers up to 0.5.9 kept the replaced version under. It is still rolled back
/// from, and never deleted.
const OLD_PREVIOUS_DIR: &str = "previous";
/// Written into every folder this module makes. Only a folder with it (or an empty one) is
/// ever deleted.
const MARKER: &str = ".scarlettport-owned";
/// Why the last swap did not work: the number of tries, then the text for the user.
const FAILED: &str = "failed.txt";
/// A staged update that cannot be swapped in is dropped after this many starts.
const MAX_TRIES: u32 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub zip_name: String,
    pub zip_url: String,
    pub sums_url: String,
    pub page: String,
}

/// `v0.10.2` -> (0, 10, 2).
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches('v');
    let v = v.split(['-', '+']).next()?;
    let mut it = v.split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

pub fn newer(remote: &str, local: &str) -> bool {
    matches!((parse_version(remote), parse_version(local)), (Some(r), Some(l)) if r > l)
}

/// True when `name` is a bare file name. Asset names from the API are used as paths under
/// `update\`, so a name with a directory part must never be accepted.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && Path::new(name).file_name().is_some_and(|n| n.to_str() == Some(name))
}

/// The newest release in the API's JSON that has a launcher ZIP and a checksums file.
pub fn pick(json: &serde_json::Value) -> Option<Release> {
    let mut best: Option<Release> = None;
    for r in json.as_array()? {
        if r["draft"].as_bool() == Some(true) {
            continue;
        }
        let tag = r["tag_name"].as_str().unwrap_or_default();
        if !tag.starts_with('v') || parse_version(tag).is_none() {
            continue;
        }
        // One malformed release must not hide every older, usable one.
        let Some(assets) = r["assets"].as_array() else { continue };
        let find = |pred: &dyn Fn(&str) -> bool| {
            assets.iter().find(|a| pred(a["name"].as_str().unwrap_or_default())).map(|a| {
                (a["name"].as_str().unwrap_or_default().to_string(), a["browser_download_url"].as_str().unwrap_or_default().to_string())
            })
        };
        let (Some((zip_name, zip_url)), Some((_, sums_url))) = (find(&|n| plain_name(n) && n.ends_with("-win64.zip")), find(&|n| n == "SHA256SUMS.txt")) else { continue };
        if !zip_url.starts_with(DOWNLOADS) || !sums_url.starts_with(DOWNLOADS) {
            continue;
        }
        let cand = Release { version: tag.to_string(), zip_name, zip_url, sums_url, page: r["html_url"].as_str().unwrap_or_default().to_string() };
        if best.as_ref().is_none_or(|b| newer(&cand.version, &b.version)) {
            best = Some(cand);
        }
    }
    best
}

fn get(url: &str) -> Result<ureq::Response, String> {
    ureq::get(url).set("User-Agent", AGENT).set("Accept", "application/vnd.github+json").timeout(std::time::Duration::from_secs(30)).call().map_err(|e| explain(&e.to_string()))
}

/// For the release ZIP: no limit on the whole download (`get`'s 30 seconds would cut a slow
/// line off), only on connecting and on each read, so a stalled connection still ends.
fn get_big(url: &str) -> Result<ureq::Response, String> {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(60))
        .build()
        .get(url)
        .set("User-Agent", AGENT)
        .set("Accept", "application/octet-stream")
        .call()
        .map_err(|e| explain(&e.to_string()))
}

/// A short reason for a failed request: GitHub's hourly limit for unsigned requests (403/429)
/// and no connection get their own words; anything else is passed on.
pub fn explain(e: &str) -> String {
    if e.contains("status code 403") || e.contains("status code 429") {
        "GitHub's limit for update checks was reached; try again in an hour".into()
    } else if e.to_ascii_lowercase().contains("dns") || e.contains("Connection Failed") || e.to_ascii_lowercase().contains("timed out") {
        format!("no connection to GitHub ({e})")
    } else {
        e.to_string()
    }
}

/// Some(release) when one newer than this launcher is published.
/// GitHub's "Latest" release (full releases only; pre-releases never are).
const LATEST: &str = "https://api.github.com/repos/ZigZagBoi1/ScarlettPort/releases/latest";

/// Some(release) when one newer than this launcher is published: the newer of GitHub's Latest
/// release and the newest in the recent list (which also has pre-releases), so neither kind of
/// release is missed.
pub fn check() -> Result<Option<Release>, String> {
    let latest = get(LATEST).and_then(|r| r.into_json::<serde_json::Value>().map_err(|e| e.to_string()));
    let listed = get(API).and_then(|r| r.into_json::<serde_json::Value>().map_err(|e| e.to_string()));
    if let (Err(e), Err(_)) = (&latest, &listed) {
        return Err(e.clone());
    }
    let a = latest.ok().and_then(|j| pick(&serde_json::Value::Array(vec![j])));
    let b = listed.ok().and_then(|j| pick(&j));
    let best = match (a, b) {
        (Some(a), Some(b)) => Some(if newer(&b.version, &a.version) { b } else { a }),
        (a, b) => a.or(b),
    };
    Ok(best.filter(|r| newer(&r.version, env!("CARGO_PKG_VERSION"))))
}

pub fn base_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// True when `dir` was made by this module (it holds the marker) or is an empty folder.
fn is_owned(dir: &Path) -> bool {
    dir.join(MARKER).is_file() || std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none())
}

fn not_ours(dir: &Path) -> String {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    format!("A folder named {name} is already here and was not made by ScarlettPort. Move it and try again.")
}

/// Deletes `dir` only when this module made it. A folder of that name from elsewhere is an error.
fn remove_owned(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    if !is_owned(dir) {
        return Err(not_ours(dir));
    }
    std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Creates `dir` with the marker in it. A folder of that name from elsewhere is an error.
fn make_owned(dir: &Path) -> Result<(), String> {
    if dir.exists() && !is_owned(dir) {
        return Err(not_ours(dir));
    }
    std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(dir.join(MARKER), "made by ScarlettPort\r\n"))
        .map_err(|e| format!("{}: {e} (is the launcher's folder writable?)", dir.display()))
}

/// The folder holding the version to roll back to: this launcher's, else the one a launcher up
/// to 0.5.9 left.
fn previous_dir(base: &Path) -> Option<PathBuf> {
    [PREVIOUS_DIR, OLD_PREVIOUS_DIR].into_iter().map(|d| base.join(d)).find(|d| d.join("ScarlettPort.exe").is_file())
}

/// The expected SHA-256 of `name` in a SHA256SUMS.txt (`<hex>  <name>` lines).
pub fn expected_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (h, n) = l.trim().split_once(char::is_whitespace)?;
        (n.trim().trim_start_matches('*') == name && h.len() == 64).then(|| h.to_ascii_lowercase())
    })
}

/// Downloads, verifies and stages `r`. `progress` gets (bytes, total).
pub fn download(r: &Release, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    // `pick` filters these out; re-check here in case a caller built the Release itself.
    if !plain_name(&r.zip_name) {
        return Err("the release ZIP name is not a plain file name".into());
    }
    let base = base_dir().ok_or("the launcher's folder is unknown")?;
    let dir = base.join(UPDATE_DIR);
    remove_owned(&dir)?;
    make_owned(&dir)?;
    let mut sums = String::new();
    get(&r.sums_url)?.into_reader().take(1 << 20).read_to_string(&mut sums).map_err(|e| e.to_string())?;
    let want = expected_hash(&sums, &r.zip_name).ok_or("the release's SHA256SUMS.txt does not list its ZIP")?;
    let resp = get_big(&r.zip_url)?;
    let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let zip_path = dir.join(&r.zip_name);
    let mut out = std::fs::File::create(&zip_path).map_err(|e| e.to_string())?;
    let mut reader = resp.into_reader().take(2 << 30);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| explain(&e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        std::io::Write::write_all(&mut out, &buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        progress(got, total);
    }
    drop(out);
    let have: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if have != want {
        let _ = remove_owned(&dir);
        return Err(format!("checksum mismatch for {} (expected {want}, got {have}); nothing was changed", r.zip_name));
    }
    let staging = dir.join("staging");
    let file = std::fs::File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let to = staging.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut f = std::fs::File::create(&to).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(&zip_path);
    if !staging.join("ScarlettPort.exe").is_file() {
        let _ = remove_owned(&dir);
        return Err("the release ZIP has no ScarlettPort.exe".into());
    }
    if !staging.join("runtime").join(crate::runtime::RUNTIME_EXE).is_file() {
        let _ = remove_owned(&dir);
        return Err("the release ZIP has no runtime".into());
    }
    std::fs::write(dir.join("ready.txt"), &r.version).map_err(|e| e.to_string())?;
    Ok(())
}

/// The version staged for the next start, if any.
pub fn staged() -> Option<String> {
    let upd = base_dir()?.join(UPDATE_DIR);
    if !upd.join(MARKER).is_file() {
        return None;
    }
    std::fs::read_to_string(upd.join("ready.txt")).ok().map(|s| s.trim().to_string())
}

/// Moves `items` from `from` to `to` (each a rename), undoing the moves made if one fails.
fn move_items(items: &[&str], from: &Path, to: &Path) -> Result<(), String> {
    let mut moved = Vec::new();
    for item in items {
        let (a, b) = (from.join(item), to.join(item));
        if !a.exists() {
            continue;
        }
        if let Err(e) = std::fs::rename(&a, &b) {
            for (a, b) in moved.into_iter().rev() {
                let _ = std::fs::rename(b, a);
            }
            return Err(format!("{}: {e}", a.display()));
        }
        moved.push((a, b));
    }
    Ok(())
}

/// The swap: the current copies of what `incoming` brings go to `ScarlettPort.previous\`, the
/// incoming files into place. A running exe can be renamed on Windows, so this works from the
/// launcher being replaced. The version kept before is only deleted once the swap has worked;
/// when it fails every move is undone and that version stays where it was.
fn swap(base: &Path, incoming: &Path) -> Result<(), String> {
    let previous = base.join(PREVIOUS_DIR);
    let fresh = base.join(format!("{PREVIOUS_DIR}.new"));
    let old = base.join(format!("{PREVIOUS_DIR}.old"));
    // Only what the incoming version replaces is moved away.
    let items: Vec<&str> = ITEMS.iter().copied().filter(|i| incoming.join(i).exists()).collect();
    if !items.contains(&"ScarlettPort.exe") {
        return Err(format!("{}: no ScarlettPort.exe in it", incoming.display()));
    }
    if previous.exists() && !is_owned(&previous) {
        return Err(not_ours(&previous));
    }
    // Left by a swap that was cut short; both are this module's own.
    remove_owned(&fresh)?;
    remove_owned(&old)?;
    make_owned(&fresh)?;
    let had_previous = previous.exists();
    if had_previous {
        if let Err(e) = std::fs::rename(&previous, &old) {
            let _ = remove_owned(&fresh);
            return Err(format!("{}: {e}", previous.display()));
        }
    }
    let moved = move_items(&items, base, &fresh).and_then(|_| {
        move_items(&items, incoming, base).map_err(|e| {
            let _ = move_items(&items, &fresh, base);
            e
        })
    });
    if let Err(e) = moved {
        // Nothing of the current version is left in it, unless putting it back failed too.
        if !items.iter().any(|i| fresh.join(i).exists()) {
            let _ = remove_owned(&fresh);
        }
        if had_previous {
            let _ = std::fs::rename(&old, &previous);
        }
        return Err(e);
    }
    if std::fs::rename(&fresh, &previous).is_ok() {
        let _ = remove_owned(&old);
    }
    Ok(())
}

fn tries(upd: &Path) -> u32 {
    std::fs::read_to_string(upd.join(FAILED)).ok().and_then(|s| s.lines().next()?.trim().parse().ok()).unwrap_or(0)
}

fn note_failure(upd: &Path, tries: u32, text: &str) {
    let _ = std::fs::write(upd.join(FAILED), format!("{tries}\n{text}\n"));
}

/// Why the last start could not swap an update or a rollback in, in words for the user; `None`
/// when nothing failed. `clear_failure` forgets it once it has been shown.
#[allow(dead_code)] // for the launcher's update note (main.rs)
pub fn last_failure() -> Option<String> {
    let text = std::fs::read_to_string(base_dir()?.join(UPDATE_DIR).join(FAILED)).ok()?;
    let (_, why) = text.split_once('\n')?;
    Some(why.trim().to_string()).filter(|w| !w.is_empty())
}

/// Forgets the failure text. The count of tries stays while an update is still staged, so one
/// that never goes in is still dropped; with nothing staged the folder goes.
#[allow(dead_code)] // for the launcher's update note (main.rs)
pub fn clear_failure() {
    let Some(upd) = base_dir().map(|b| b.join(UPDATE_DIR)) else { return };
    if !upd.join(MARKER).is_file() {
        return;
    }
    if upd.join("ready.txt").is_file() || upd.join("rollback.txt").is_file() || upd.join("swap").exists() {
        let n = tries(&upd);
        let _ = std::fs::write(upd.join(FAILED), format!("{n}\n\n"));
    } else {
        let _ = remove_owned(&upd);
    }
}

/// previous <-> current through a scratch folder in the update folder. When the swap fails the
/// previous version goes back where it was.
fn roll_back(base: &Path, upd: &Path) -> Result<(), String> {
    let scratch = upd.join("swap");
    // A scratch folder that still holds a launcher is a rollback cut short: carry on from it.
    if !scratch.join("ScarlettPort.exe").is_file() {
        let prev = previous_dir(base).ok_or("No previous version is kept.")?;
        let items: Vec<&str> = ITEMS.iter().copied().filter(|i| prev.join(i).exists()).collect();
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
        move_items(&items, &prev, &scratch)?;
    }
    if let Err(e) = swap(base, &scratch) {
        let prev = base.join(PREVIOUS_DIR);
        let items: Vec<&str> = ITEMS.iter().copied().filter(|i| scratch.join(i).exists()).collect();
        if make_owned(&prev).is_ok() && move_items(&items, &scratch, &prev).is_ok() {
            let _ = std::fs::remove_dir(&scratch);
        }
        return Err(e);
    }
    let _ = std::fs::remove_dir(&scratch);
    Ok(())
}

/// Run first thing at start: applies a staged update (or a requested rollback). Returns the
/// exe to start instead of continuing, when files were swapped. When the swap fails nothing is
/// thrown away: the staged update (or the previous version) stays, and the reason is kept for
/// `last_failure`.
pub fn apply_pending() -> Option<PathBuf> {
    apply_pending_in(&base_dir()?)
}

fn apply_pending_in(base: &Path) -> Option<PathBuf> {
    let upd = base.join(UPDATE_DIR);
    // Only a folder this module made is acted on.
    if !upd.join(MARKER).is_file() {
        return None;
    }
    let rollback = upd.join("rollback.txt");
    let ready = upd.join("ready.txt");
    if rollback.is_file() {
        let _ = std::fs::remove_file(&rollback);
        return match roll_back(base, &upd) {
            Ok(()) => {
                let _ = remove_owned(&upd);
                Some(base.join("ScarlettPort.exe"))
            }
            Err(e) => {
                note_failure(&upd, tries(&upd), &format!("The previous version could not be put back: {e}. Close the game and any other ScarlettPort window, then try again."));
                None
            }
        };
    }
    if !ready.is_file() {
        return None;
    }
    match swap(base, &upd.join("staging")) {
        Ok(()) => {
            let _ = remove_owned(&upd);
            Some(base.join("ScarlettPort.exe"))
        }
        Err(e) => {
            let n = tries(&upd) + 1;
            if n >= MAX_TRIES {
                // A staged update that never goes in is not tried at every start for ever.
                let _ = std::fs::remove_file(&ready);
                let _ = std::fs::remove_dir_all(upd.join("staging"));
                note_failure(&upd, n, &format!("The update could not be installed after {n} tries and was removed: {e}. Download it again from Settings."));
            } else {
                note_failure(&upd, n, &format!("The update could not be installed: {e}. Close the game and any other ScarlettPort window, then start the launcher again."));
            }
            None
        }
    }
}

/// Asks the next start to swap the previous version back in.
pub fn request_rollback() -> Result<(), String> {
    let base = base_dir().ok_or("the launcher's folder is unknown")?;
    if previous_dir(&base).is_none() {
        return Err("No previous version is kept.".into());
    }
    let upd = base.join(UPDATE_DIR);
    make_owned(&upd)?;
    std::fs::write(upd.join("rollback.txt"), "rollback").map_err(|e| e.to_string())
}

pub fn has_previous() -> bool {
    base_dir().is_some_and(|b| previous_dir(&b).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A download address in this repository's releases.
    fn dl(name: &str) -> String {
        format!("{DOWNLOADS}{name}")
    }

    #[test]
    fn versions() {
        assert!(newer("v0.10.0", "0.2.0"));
        assert!(!newer("v0.2.0", "0.2.0"));
        assert!(!newer("launcher-v0.1.0", "0.0.1"));
        assert_eq!(parse_version("v1.2.3-rc1"), Some((1, 2, 3)));
    }

    #[test]
    fn picks_newest_release_with_assets() {
        let j = serde_json::json!([
            { "tag_name": "v0.2.0", "draft": false, "html_url": "p2", "assets": [
                { "name": "ScarlettPort-v0.2.0-win64.zip", "browser_download_url": dl("z2") },
                { "name": "SHA256SUMS.txt", "browser_download_url": dl("s2") } ] },
            { "tag_name": "v0.3.0", "draft": false, "html_url": "p3", "assets": [
                { "name": "ScarlettPort-v0.3.0-win64.zip", "browser_download_url": dl("z3") },
                { "name": "SHA256SUMS.txt", "browser_download_url": dl("s3") } ] },
            { "tag_name": "v0.4.0", "draft": true, "assets": [] },
            { "tag_name": "launcher-v0.1.0", "draft": false, "assets": [] }
        ]);
        let r = pick(&j).unwrap();
        assert_eq!((r.version.as_str(), r.zip_url, r.sums_url), ("v0.3.0", dl("z3"), dl("s3")));
    }

    #[test]
    fn skips_releases_without_assets() {
        let j = serde_json::json!([
            { "tag_name": "v9.0.0", "draft": false, "assets": null },
            { "tag_name": "v0.3.0", "draft": false, "assets": [
                { "name": "ScarlettPort-v0.3.0-win64.zip", "browser_download_url": dl("z3") },
                { "name": "SHA256SUMS.txt", "browser_download_url": dl("s3") } ] }
        ]);
        assert_eq!(pick(&j).unwrap().zip_url, dl("z3"));
    }

    #[test]
    fn rejects_asset_names_with_paths() {
        assert!(plain_name("ScarlettPort-v0.3.0-win64.zip"));
        assert!(!plain_name(""));
        assert!(!plain_name(".."));
        assert!(!plain_name("../evil-win64.zip"));
        assert!(!plain_name(r"..\evil-win64.zip"));
        assert!(!plain_name(r"C:\evil-win64.zip"));
        assert!(!plain_name("/evil-win64.zip"));
        let j = serde_json::json!([
            { "tag_name": "v9.0.0", "draft": false, "assets": [
                { "name": "../evil-win64.zip", "browser_download_url": dl("bad") },
                { "name": "SHA256SUMS.txt", "browser_download_url": dl("s") } ] }
        ]);
        assert!(pick(&j).is_none());
    }

    #[test]
    fn skips_assets_hosted_elsewhere() {
        let j = serde_json::json!([
            { "tag_name": "v9.0.0", "draft": false, "assets": [
                { "name": "ScarlettPort-v9.0.0-win64.zip", "browser_download_url": "https://example.com/ScarlettPort-v9.0.0-win64.zip" },
                { "name": "SHA256SUMS.txt", "browser_download_url": dl("s") } ] }
        ]);
        assert!(pick(&j).is_none());
    }

    #[test]
    fn explains_rate_limit_and_offline() {
        assert!(explain("https://api.github.com/repos/x: status code 403").contains("limit"));
        assert!(explain("https://api.github.com/repos/x: status code 429").contains("limit"));
        assert!(explain("https://api.github.com/: Dns Failed: resolve dns name").starts_with("no connection"));
        assert_eq!(explain("other"), "other");
        assert!(!newer("garbage", "0.4.8") && !newer("v0.4.8", "0.4.8") && newer("v0.4.9", "0.4.8") && newer("v0.4.10", "0.4.9"));
    }

    #[test]
    fn reads_checksums() {
        let h = "a".repeat(64);
        let sums = format!("{h}  ScarlettPort-v0.3.0-win64.zip\n{}  ScarlettPort.exe\n", "b".repeat(64));
        assert_eq!(expected_hash(&sums, "ScarlettPort-v0.3.0-win64.zip"), Some(h));
        assert_eq!(expected_hash(&sums, "other.zip"), None);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sp-upd-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn swap_keeps_previous_and_rolls_back_on_failure() {
        let d = tmp("swap");
        let inc = d.join("in");
        std::fs::create_dir_all(inc.join("runtime")).unwrap();
        std::fs::write(d.join("ScarlettPort.exe"), "old").unwrap();
        // The user's own files beside the launcher stay where they are.
        std::fs::write(d.join("SHA256SUMS.txt"), "mine").unwrap();
        std::fs::write(d.join("README.txt"), "mine too").unwrap();
        std::fs::write(inc.join("ScarlettPort.exe"), "new").unwrap();
        swap(&d, &inc).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(d.join(PREVIOUS_DIR).join("ScarlettPort.exe")).unwrap(), "old");
        assert!(d.join("runtime").is_dir());
        assert!(d.join("SHA256SUMS.txt").is_file() && d.join("README.txt").is_file());
        // A swap that cannot start leaves the kept version alone.
        let empty = d.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(swap(&d, &empty).is_err());
        assert_eq!(std::fs::read_to_string(d.join(PREVIOUS_DIR).join("ScarlettPort.exe")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "new");
        // The next swap replaces the kept version.
        let inc2 = d.join("in2");
        std::fs::create_dir_all(&inc2).unwrap();
        std::fs::write(inc2.join("ScarlettPort.exe"), "newer").unwrap();
        swap(&d, &inc2).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "newer");
        assert_eq!(std::fs::read_to_string(d.join(PREVIOUS_DIR).join("ScarlettPort.exe")).unwrap(), "new");
        assert!(!d.join(format!("{PREVIOUS_DIR}.old")).exists() && !d.join(format!("{PREVIOUS_DIR}.new")).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folders_from_elsewhere_are_never_deleted() {
        let d = tmp("foreign");
        // The names older launchers used are not touched at all.
        std::fs::create_dir_all(d.join("update")).unwrap();
        std::fs::write(d.join("update").join("mine.txt"), "x").unwrap();
        // A folder with this launcher's name that it did not make is refused, not deleted.
        let prev = d.join(PREVIOUS_DIR);
        std::fs::create_dir_all(&prev).unwrap();
        std::fs::write(prev.join("mine.txt"), "x").unwrap();
        assert!(remove_owned(&prev).unwrap_err().contains("not made by ScarlettPort"));
        assert!(make_owned(&prev).is_err());
        let inc = d.join("in");
        std::fs::create_dir_all(&inc).unwrap();
        std::fs::write(d.join("ScarlettPort.exe"), "old").unwrap();
        std::fs::write(inc.join("ScarlettPort.exe"), "new").unwrap();
        assert!(swap(&d, &inc).is_err());
        assert!(prev.join("mine.txt").is_file() && d.join("update").join("mine.txt").is_file());
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "old");
        assert!(inc.join("ScarlettPort.exe").is_file());
        // An update folder without the marker is not acted on.
        let upd = d.join(UPDATE_DIR);
        std::fs::create_dir_all(upd.join("staging")).unwrap();
        std::fs::write(upd.join("ready.txt"), "v9.9.9").unwrap();
        std::fs::write(upd.join("staging").join("ScarlettPort.exe"), "planted").unwrap();
        assert!(apply_pending_in(&d).is_none());
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_swap_keeps_the_staged_update() {
        let d = tmp("failed");
        std::fs::write(d.join("ScarlettPort.exe"), "old").unwrap();
        let upd = d.join(UPDATE_DIR);
        make_owned(&upd).unwrap();
        // A staging folder the swap refuses (no launcher in it).
        std::fs::create_dir_all(upd.join("staging").join("runtime")).unwrap();
        std::fs::write(upd.join("ready.txt"), "v9.9.9").unwrap();
        assert!(apply_pending_in(&d).is_none());
        assert!(upd.join("ready.txt").is_file() && upd.join("staging").is_dir(), "the download is kept");
        assert_eq!(tries(&upd), 1);
        assert!(std::fs::read_to_string(upd.join(FAILED)).unwrap().contains("could not be installed"));
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "old");
        // It is dropped after MAX_TRIES starts, with the reason kept.
        for _ in 1..MAX_TRIES {
            assert!(apply_pending_in(&d).is_none());
        }
        assert!(!upd.join("ready.txt").exists() && !upd.join("staging").exists());
        assert!(std::fs::read_to_string(upd.join(FAILED)).unwrap().contains("was removed"));
        // A good one goes in and the folder goes.
        std::fs::create_dir_all(upd.join("staging")).unwrap();
        std::fs::write(upd.join("staging").join("ScarlettPort.exe"), "new").unwrap();
        std::fs::write(upd.join("ready.txt"), "v9.9.9").unwrap();
        assert_eq!(apply_pending_in(&d), Some(d.join("ScarlettPort.exe")));
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "new");
        assert!(!upd.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rollback_swaps_the_previous_version_back() {
        let d = tmp("rollback");
        std::fs::write(d.join("ScarlettPort.exe"), "old").unwrap();
        let inc = d.join("in");
        std::fs::create_dir_all(&inc).unwrap();
        std::fs::write(inc.join("ScarlettPort.exe"), "new").unwrap();
        swap(&d, &inc).unwrap();
        let upd = d.join(UPDATE_DIR);
        make_owned(&upd).unwrap();
        std::fs::write(upd.join("rollback.txt"), "rollback").unwrap();
        assert_eq!(apply_pending_in(&d), Some(d.join("ScarlettPort.exe")));
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(d.join(PREVIOUS_DIR).join("ScarlettPort.exe")).unwrap(), "new");
        // The folder an older launcher left is rolled back from too, and not deleted.
        let _ = std::fs::remove_dir_all(d.join(PREVIOUS_DIR));
        std::fs::create_dir_all(d.join(OLD_PREVIOUS_DIR)).unwrap();
        std::fs::write(d.join(OLD_PREVIOUS_DIR).join("ScarlettPort.exe"), "older").unwrap();
        std::fs::write(d.join(OLD_PREVIOUS_DIR).join("SHA256SUMS.txt"), "kept").unwrap();
        make_owned(&upd).unwrap();
        std::fs::write(upd.join("rollback.txt"), "rollback").unwrap();
        assert_eq!(apply_pending_in(&d), Some(d.join("ScarlettPort.exe")));
        assert_eq!(std::fs::read_to_string(d.join("ScarlettPort.exe")).unwrap(), "older");
        assert!(d.join(OLD_PREVIOUS_DIR).join("SHA256SUMS.txt").is_file());
        let _ = std::fs::remove_dir_all(&d);
    }
}
