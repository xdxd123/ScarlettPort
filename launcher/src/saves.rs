//! Save folder, save backups and crash reports of the runtime (xcl).
//! The title's saves live under `<data>\<package>\saves` (connected storage) and `...\pls`
//! (persistent local storage); xcl writes crash reports to `%LOCALAPPDATA%\xcl\crash-reports`.
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Automatic backups kept (the newest ones).
pub const KEEP: usize = 10;

pub fn saves_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("saves")
}

/// Folders a backup copies, with their name inside the backup.
pub fn sources(data_dir: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![("saves", data_dir.join("saves")), ("pls", data_dir.join("pls"))]
}

pub fn backup_root(cache_dir: &str) -> PathBuf {
    let c = cache_dir.trim();
    if c.is_empty() {
        crate::runtime::data_dir().join("cache").join("save-backups")
    } else {
        Path::new(c).join("save-backups")
    }
}

pub fn reports_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("xcl").join("crash-reports")
}

/// `YYYY-MM-DD_HH-MM-SS` (UTC) from unix seconds; sorts by time.
pub fn stamp(secs: u64) -> String {
    let (days, rem) = ((secs / 86400) as i64, secs % 86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn now_stamp() -> String {
    stamp(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
}

/// Copies `from` into `to`; returns the number of files and bytes.
pub fn copy_tree(from: &Path, to: &Path) -> std::io::Result<(u64, u64)> {
    std::fs::create_dir_all(to)?;
    let (mut files, mut bytes) = (0, 0);
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            let (f, b) = copy_tree(&e.path(), &t)?;
            files += f;
            bytes += b;
        } else {
            bytes += std::fs::copy(e.path(), &t)?;
            files += 1;
        }
    }
    Ok((files, bytes))
}

/// True for a name of the shape `stamp` gives (`YYYY-MM-DD_HH-MM-SS`): the automatic backups.
pub fn is_stamp(name: &str) -> bool {
    name.len() == 19
        && name.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 | 13 | 16 => b == b'-',
            10 => b == b'_',
            _ => b.is_ascii_digit(),
        })
}

/// The files under `dir`, sorted: path inside it, size and time of the last change. Empty when
/// there is no such folder.
pub fn fingerprint(dir: &Path) -> std::io::Result<Vec<(PathBuf, u64, Option<SystemTime>)>> {
    fn walk(dir: &Path, rel: &Path, out: &mut Vec<(PathBuf, u64, Option<SystemTime>)>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let r = rel.join(e.file_name());
            if e.file_type()?.is_dir() {
                walk(&e.path(), &r, out)?;
            } else {
                let m = e.metadata()?;
                out.push((r, m.len(), m.modified().ok()));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    if dir.is_dir() {
        walk(dir, Path::new(""), &mut out)?;
    }
    out.sort();
    Ok(out)
}

/// True when `a` and `b` hold the same files: same paths, sizes and bytes. (The times are not
/// trusted for this: a save rewritten at the same size must never pass as unchanged.) False when
/// either cannot be read.
fn same_tree(a: &Path, b: &Path) -> bool {
    let (Ok(fa), Ok(fb)) = (fingerprint(a), fingerprint(b)) else { return false };
    fa.len() == fb.len()
        && fa.iter().zip(&fb).all(|(x, y)| x.0 == y.0 && x.1 == y.1)
        && fa.iter().all(|x| std::fs::read(a.join(&x.0)).is_ok_and(|bytes| std::fs::read(b.join(&x.0)).is_ok_and(|other| bytes == other)))
}

/// The newest automatic backup in `root`, if any.
fn newest_backup(root: &Path) -> Option<PathBuf> {
    std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && is_stamp(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .max()
}

/// Backs the existing source folders up to `<root>\<label>`. `None` when there was nothing to copy.
/// When the newest automatic backup already holds exactly these files, no copy is made and that
/// backup is returned with 0 files and 0 bytes, so a row of unchanged copies cannot push the
/// older backups out. The copy is made under `<label>.partial` and renamed when it is whole; a
/// copy that fails leaves no folder.
pub fn backup(sources: &[(&str, PathBuf)], root: &Path, label: &str) -> std::io::Result<Option<(PathBuf, u64, u64)>> {
    if let Some(last) = newest_backup(root) {
        let live = sources.iter().any(|(_, src)| fingerprint(src).is_ok_and(|f| !f.is_empty()));
        if live && sources.iter().all(|(name, src)| same_tree(src, &last.join(name))) {
            return Ok(Some((last, 0, 0)));
        }
    }
    let dest = root.join(label);
    let partial = root.join(format!("{label}.partial"));
    let _ = std::fs::remove_dir_all(&partial);
    fn copy_all(sources: &[(&str, PathBuf)], partial: &Path, dest: &Path) -> std::io::Result<(u64, u64)> {
        let (mut files, mut bytes) = (0u64, 0u64);
        for (name, src) in sources {
            if src.is_dir() {
                let (f, b) = copy_tree(src, &partial.join(name))?;
                files += f;
                bytes += b;
            }
        }
        if files > 0 {
            std::fs::rename(partial, dest)?;
        }
        Ok((files, bytes))
    }
    match copy_all(sources, &partial, &dest) {
        Ok((files, bytes)) if files > 0 => Ok(Some((dest, files, bytes))),
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&partial);
            Ok(None)
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&partial);
            Err(e)
        }
    }
}

/// Days that keep their newest backup whatever `keep` is.
pub const KEEP_DAYS: usize = 7;

/// Thins the automatic backups in `root` (folders named by `stamp`, which sort by time): the
/// newest `keep` stay, and so does the newest of each of the last `KEEP_DAYS` days that have one.
/// Folders with any other name are the user's own and are never touched. A `<stamp>.partial`
/// folder left by a copy that was cut short is removed.
pub fn prune(root: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    let mut dirs: Vec<(String, PathBuf)> = Vec::new();
    for e in rd.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        let name = e.file_name().to_string_lossy().into_owned();
        if is_stamp(&name) {
            dirs.push((name, e.path()));
        } else if name.strip_suffix(".partial").is_some_and(is_stamp) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    dirs.sort();
    let mut days: Vec<&str> = Vec::new();
    for (i, (name, path)) in dirs.iter().rev().enumerate() {
        let day = &name[..10];
        let newest_of_day = !days.contains(&day);
        if newest_of_day {
            days.push(day);
        }
        if i < keep || (newest_of_day && days.len() <= KEEP_DAYS) {
            continue;
        }
        let _ = std::fs::remove_dir_all(path);
    }
}

/// The newest crash report in `dir` written at or after `since`.
pub fn fresh_report(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(t, _)| *t >= since)
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// Windows Explorer by its full path. A bare `explorer` would be looked up in the launcher's own
/// folder first, where any file of that name would be run in its place.
fn explorer_exe() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").filter(|r| !r.is_empty()).unwrap_or_else(|| "C:\\Windows".into())).join("explorer.exe")
}

/// Opens a folder (created when missing) in Explorer.
pub fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::process::Command::new(explorer_exe()).arg(dir).spawn();
}

/// Opens Explorer with `file` selected.
pub fn reveal(file: &Path) {
    let mut cmd = std::process::Command::new(explorer_exe());
    // Only the path is quoted, so one with a comma or a space is still selected. (A Windows
    // path cannot hold a double quote.)
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(format!("/select,\"{}\"", file.display()));
    }
    #[cfg(not(windows))]
    cmd.arg(format!("/select,{}", file.display()));
    let _ = cmd.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sp-saves-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn stamps_sort_and_format() {
        assert_eq!(stamp(0), "1970-01-01_00-00-00");
        assert_eq!(stamp(1_700_000_000), "2023-11-14_22-13-20");
        assert!(stamp(1_700_000_000) < stamp(1_700_000_001));
    }

    #[test]
    fn backup_copies_and_prunes() {
        let data = tmp("data");
        std::fs::create_dir_all(data.join("saves/slot1")).unwrap();
        std::fs::write(data.join("saves/slot1/a.bin"), b"abc").unwrap();
        std::fs::write(data.join("saves/b.bin"), b"de").unwrap();
        let root = tmp("root");
        let (dest, files, bytes) = backup(&sources(&data), &root, "2026-01-01_00-00-00").unwrap().unwrap();
        assert_eq!((files, bytes), (2, 5));
        assert_eq!(std::fs::read(dest.join("saves/slot1/a.bin")).unwrap(), b"abc");
        // nothing to copy: no empty backup folder is left
        let empty = tmp("empty");
        assert!(backup(&sources(&empty), &root, "x").unwrap().is_none());
        assert!(!root.join("x").exists());
        for i in 0..12 {
            std::fs::create_dir_all(root.join(format!("2026-02-{:02}_00-00-00", i + 1))).unwrap();
        }
        prune(&root, KEEP);
        let left: Vec<String> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), KEEP);
        assert!(!left.contains(&"2026-01-01_00-00-00".to_string()));
        assert!(left.contains(&"2026-02-12_00-00-00".to_string()));
        for d in [data, root, empty] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_failed_backup_leaves_no_folder() {
        let data = tmp("fail-data");
        std::fs::create_dir_all(data.join("saves")).unwrap();
        std::fs::write(data.join("saves/a.bin"), b"abc").unwrap();
        let root = tmp("fail-root");
        // The label is taken by a folder with something in it, so the last step cannot work.
        std::fs::create_dir_all(root.join("label")).unwrap();
        std::fs::write(root.join("label/keep.txt"), b"k").unwrap();
        assert!(backup(&sources(&data), &root, "label").is_err());
        assert!(!root.join("label.partial").exists());
        assert_eq!(std::fs::read(root.join("label/keep.txt")).unwrap(), b"k");
        for d in [data, root] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn unchanged_saves_make_no_new_backup() {
        let data = tmp("same-data");
        std::fs::create_dir_all(data.join("saves")).unwrap();
        std::fs::write(data.join("saves/a.bin"), b"abc").unwrap();
        let root = tmp("same-root");
        let (first, files, _) = backup(&sources(&data), &root, "2026-03-01_10-00-00").unwrap().unwrap();
        assert_eq!(files, 1);
        // Nothing changed: the same backup is named, with nothing copied.
        assert_eq!(backup(&sources(&data), &root, "2026-03-01_10-05-00").unwrap(), Some((first.clone(), 0, 0)));
        assert!(!root.join("2026-03-01_10-05-00").exists());
        // Same size, other bytes: a new backup.
        std::fs::write(data.join("saves/a.bin"), b"abd").unwrap();
        let (second, files, _) = backup(&sources(&data), &root, "2026-03-01_10-10-00").unwrap().unwrap();
        assert_eq!(files, 1);
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first.join("saves/a.bin")).unwrap(), b"abc");
        for d in [data, root] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn prune_keeps_hand_named_folders_and_a_backup_a_day() {
        let root = tmp("prune");
        let mk = |n: &str| std::fs::create_dir_all(root.join(n)).unwrap();
        mk("1 before mission");
        mk("2026-01-01_00-00-00-before-import");
        mk("2026-03-09_08-00-00.partial");
        mk("mine.partial");
        // One backup on each of three earlier days, then twelve in one evening.
        for day in ["2026-03-01", "2026-03-02", "2026-03-03"] {
            mk(&format!("{day}_20-00-00"));
        }
        for i in 0..12 {
            mk(&format!("2026-03-09_21-{i:02}-00"));
        }
        prune(&root, KEEP);
        let left: Vec<String> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        for kept in ["1 before mission", "2026-01-01_00-00-00-before-import", "mine.partial", "2026-03-01_20-00-00", "2026-03-02_20-00-00", "2026-03-03_20-00-00", "2026-03-09_21-11-00", "2026-03-09_21-02-00"] {
            assert!(left.contains(&kept.to_string()), "{kept} stays");
        }
        for gone in ["2026-03-09_08-00-00.partial", "2026-03-09_21-00-00", "2026-03-09_21-01-00"] {
            assert!(!left.contains(&gone.to_string()), "{gone} goes");
        }
        assert!(is_stamp("2026-03-09_21-00-00") && !is_stamp("2026-03-09 21-00-00") && !is_stamp("1 before mission"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn finds_fresh_reports() {
        let d = tmp("reports");
        assert!(fresh_report(&d, SystemTime::UNIX_EPOCH).is_none());
        std::fs::write(d.join("a.zip"), b"z").unwrap();
        std::fs::write(d.join("note.txt"), b"t").unwrap();
        assert_eq!(fresh_report(&d, SystemTime::UNIX_EPOCH).unwrap().file_name().unwrap(), "a.zip");
        assert!(fresh_report(&d, SystemTime::now() + std::time::Duration::from_secs(60)).is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn backup_root_uses_cache() {
        assert_eq!(backup_root(" D:\\ScarlettCache "), Path::new("D:\\ScarlettCache").join("save-backups"));
    }
}
