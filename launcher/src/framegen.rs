//! Frame generation (Settings, Features): AMD's FidelityFX frame generation files, fetched from
//! AMD's own GitHub release of the FidelityFX SDK into the user's data folder (this project never
//! ships them), and the switches that point the runtime at them.
//!
//! The file list and checksums follow trustno1-coder/VIctory-NVIDIA's `scripts/get-amd-fsr.ps1`
//! (FidelityFX SDK v2.4.0).
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The FidelityFX SDK release the files come from.
pub const TAG: &str = "v2.4.0";
const BASE: &str = "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK";
/// Where AMD publishes them, for the page.
pub const SOURCE: &str = "github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK";

/// What the runtime loads, and the SHA-256 of the copies tested.
pub const FILES: [(&str, &str); 2] = [
    ("amd_fidelityfx_loader_dx12.dll", "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),
    ("amd_fidelityfx_framegeneration_dx12.dll", "e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6"),
];
/// AMD's licence, saved beside the files.
pub const LICENCE: &str = "amd-fidelityfx-license.md";

/// What the launcher tells the player about frame generation.
pub const ABOUT: &str = "Frame generation looks smoother. It does not respond faster. It needs about 30 real frames a second to look right.";

/// The folder: `%LOCALAPPDATA%\ScarlettPort\amd-fidelityfx`, which is also where the engine's own
/// `get-fsr` puts the files and where it looks for them, so either program finds what the other
/// fetched. Files an earlier launcher put in `fidelityfx` are moved over once; while that cannot
/// be done, that folder is the one named.
pub fn dir() -> PathBuf {
    let data = crate::runtime::data_dir();
    dir_in(&data.join("amd-fidelityfx"), &data.join("fidelityfx"))
}

/// `dir` for these two folders: `new`, after adopting what `old` holds; `old` only while the
/// files are there and could not be brought over.
fn dir_in(new: &Path, old: &Path) -> PathBuf {
    if installed_in(new) {
        return new.to_path_buf();
    }
    adopt_old(old, new);
    if !installed_in(new) && installed_in(old) { old.to_path_buf() } else { new.to_path_buf() }
}

/// Brings the files (and the licence) from the former folder to `new`: copied first, and removed
/// from `old` only once all of them are in place.
fn adopt_old(old: &Path, new: &Path) {
    if installed_in(new) || !installed_in(old) || std::fs::create_dir_all(new).is_err() {
        return;
    }
    let names = || FILES.into_iter().map(|(name, _)| name).chain([LICENCE]);
    for name in names() {
        let (from, to) = (old.join(name), new.join(name));
        if !from.is_file() || to.is_file() {
            continue;
        }
        let part = new.join(format!("{name}.part"));
        if std::fs::copy(&from, &part).and_then(|_| std::fs::rename(&part, &to)).is_err() {
            let _ = std::fs::remove_file(&part);
            return;
        }
    }
    for name in names() {
        let _ = std::fs::remove_file(old.join(name));
    }
    let _ = std::fs::remove_dir(old);
}

/// Both files are in `dir`.
pub fn installed_in(dir: &Path) -> bool {
    FILES.iter().all(|(name, _)| dir.join(name).is_file())
}

pub fn installed() -> bool {
    installed_in(&dir())
}

/// AMD's licence text, once fetched.
pub fn licence_text() -> Option<String> {
    std::fs::read_to_string(dir().join(LICENCE)).ok()
}

/// Environment for a run: where AMD's files are, whenever they are in. The engine only uses the
/// folder when frame generation of a type that needs it is chosen, so it is named whether or
/// not the launcher's switch is on.
/// (That it is on, its steps and its type go on the command line: `engine::play_args`.)
pub fn env(_on: bool, dir: &Path) -> Vec<(&'static str, String)> {
    if installed_in(dir) {
        vec![("SCARLETT_FIDELITYFX_DIR", dir.display().to_string())]
    } else {
        Vec::new()
    }
}

/// The fetch, as the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Fetch {
    Idle,
    Running { got: u64, total: u64 },
    Done,
    Failed(String),
}

static FETCH: Mutex<Fetch> = Mutex::new(Fetch::Idle);

pub fn state() -> Fetch {
    FETCH.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set(f: Fetch) {
    *FETCH.lock().unwrap_or_else(|e| e.into_inner()) = f;
}

/// Starts fetching the files on a thread of its own (once at a time).
pub fn start() {
    if matches!(state(), Fetch::Running { .. }) {
        return;
    }
    set(Fetch::Running { got: 0, total: 0 });
    std::thread::spawn(|| {
        let r = fetch(&dir(), &|got, total| set(Fetch::Running { got, total }));
        set(match r {
            Ok(()) => Fetch::Done,
            Err(e) => Fetch::Failed(e),
        });
    });
}

fn get(url: &str) -> Result<ureq::Response, String> {
    // No limit on the whole download (a slow line needs longer for the files), only on
    // connecting and on each read.
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(60))
        .build()
        .get(url)
        .set("User-Agent", "ScarlettPort-launcher")
        .call()
        .map_err(|e| crate::update::explain(&e.to_string()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of a file, if it can be read.
fn file_hash(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(hex(&Sha256::digest(&bytes)))
}

/// Fetches AMD's files and licence into `dir`; a file is kept only with the checksum of the copy
/// tested. The runtime also checks AMD's signature before it loads them.
pub fn fetch(dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut got = 0u64;
    for (name, want) in FILES {
        let to = dir.join(name);
        if file_hash(&to).as_deref() == Some(want) {
            continue;
        }
        let resp = get(&format!("{BASE}/{TAG}/Kits/FidelityFX/signedbin/{name}"))?;
        let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
        let mut reader = resp.into_reader().take(256 << 20);
        let mut bytes = Vec::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = reader.read(&mut buf).map_err(|e| crate::update::explain(&e.to_string()))?;
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            progress(got + bytes.len() as u64, got + total);
        }
        let have = hex(&Sha256::digest(&bytes));
        if have != want {
            return Err(format!("{name} is not the file this launcher was tested with (SHA-256 {have}); it was not kept"));
        }
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &to).map_err(|e| e.to_string())?;
        got += bytes.len() as u64;
    }
    let mut licence = String::new();
    get(&format!("{BASE}/{TAG}/Kits/FidelityFX/docs/license.md"))?
        .into_reader()
        .take(1 << 20)
        .read_to_string(&mut licence)
        .map_err(|e| format!("AMD's licence could not be read: {e}"))?;
    std::fs::write(dir.join(LICENCE), licence).map_err(|e| e.to_string())?;
    // The engine's note that its own offer of these files was turned down; they are here now.
    let _ = std::fs::remove_file(dir.join("declined"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_only_with_the_files() {
        let d = std::env::temp_dir().join(format!("sp-fg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(env(true, &d).is_empty());
        for (name, _) in FILES {
            std::fs::write(d.join(name), b"x").unwrap();
        }
        // Named with the launcher's switch off too: the engine uses it only when it is asked to.
        assert_eq!(env(false, &d), env(true, &d));
        let e = env(true, &d);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].0, "SCARLETT_FIDELITYFX_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn files_in_the_former_folder_are_moved_over() {
        let d = std::env::temp_dir().join(format!("sp-fg-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (new, old) = (d.join("amd-fidelityfx"), d.join("fidelityfx"));
        assert_eq!(dir_in(&new, &old), new, "nothing anywhere: the new folder");
        std::fs::create_dir_all(&old).unwrap();
        for (name, _) in FILES {
            std::fs::write(old.join(name), b"x").unwrap();
        }
        std::fs::write(old.join(LICENCE), b"l").unwrap();
        assert_eq!(dir_in(&new, &old), new);
        assert!(installed_in(&new) && new.join(LICENCE).is_file());
        assert!(!old.exists(), "the former folder is emptied and removed");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn checksums_are_sha256() {
        for (_, h) in FILES {
            assert_eq!(h.len(), 64);
            assert!(h.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        }
    }
}
