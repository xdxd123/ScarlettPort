//! Runtime features added on 2026-11-24/25 (full textures, HDR, PlayStation pads, rumble, keyboard
//! hints, frame cap, upscaler and frame generation): the launcher's settings for them, the
//! environment variables they set and the `scarlett.toml` keys they write. A setting at its
//! default sets nothing, so the Stable preset stays exactly play.ps1's environment. Only switches
//! the engine reads are sent (`Tuning::env`).
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Tuning {
    pub full_textures: bool,
    pub hdr: bool,
    /// PlayStation pads (DualSense, DualShock 4), which the engine reads directly. Off is the
    /// engine's own choice (only while no Xbox pad is connected); on reads them beside Xbox
    /// pads too (`SCARLETT_DUALSENSE=1`).
    pub pad_ps: bool,
    pub rumble: bool,
    pub rumble_strength: f32,
    /// "off", "auto" or "always".
    pub kbm_hints: String,
    /// 0 = no cap (the runtime's own pacing), else 30, 60 or 120.
    pub frame_cap: u32,
    /// "" = the runtime's default, else "title", "stretch", "fsr" or "dlss" (the engine's
    /// `play --dlss`, at `quality`: `crate::engine::dlss_mode_for`).
    pub upscaler: String,
    /// native | quality | balanced | performance | ultra
    pub quality: String,
    pub sharpness: f32,
    /// Frame generation on (`play --framegen`), at [`Self::fg_times`] and of [`Self::fg_type`].
    pub framegen: bool,
    /// Frames shown for each one rendered while frame generation is on: 2 to 6. FSR shows 2.
    pub fg_times: u32,
    /// Which frame generation (`play --fg-type`): "auto", "dlss", "fsr" or "fsr4".
    pub fg_type: String,
    /// The DLSS model (`SCARLETT_DLSS_PRESET`): "" is the default, else "auto", "k", "j", "m", "l".
    pub dlss_model: String,
    /// The Series X picture (`play --res`): "1440", "1080to1440" or "4k".
    pub res: String,
    /// What the title is played with (`SCARLETT_CONTROLS`): "" is auto, else "keyboard",
    /// "gamepad" or "dualsense".
    pub controls: String,
    /// Adds `scarlett_gpu::host=info` to the log level so the run log has frame times
    /// (the performance readout). Off keeps the log at play.ps1's `warn`.
    pub perf_log: bool,
    /// the title's own ray-traced indirect light (SCARLETT_BVH_BUILDER=1). Lit
    /// interiors, about a third slower.
    pub ray_tracing: bool,
    /// fps, frame time and the longest frame on the picture (SCARLETT_PANEL=1; F3
    /// shows and hides it in game).
    pub overlay: bool,
    /// The mouse turns the camera (the right stick) while the game window has focus. Off sets
    /// SCARLETT_NATIVE_MOUSE=0 and SCARLETT_MOUSE_STICK=0.
    pub mouse_look: bool,
    /// A multiplier of the engine's own mouse speed ([`MOUSE_SENS`]), sent as
    /// SCARLETT_MOUSE_SENS when it is not 1. A value saved in the game's F1 menu may still win.
    pub mouse_sensitivity: f32,
    /// The game is started below normal priority. Off by default: the game needs the processor
    /// more than the desktop does, and the engine raises its own priority anyway.
    pub friendly: bool,
    /// Leaves two logical cores to the desktop while the game plays (PCs with 6 or more). Off by
    /// default: it takes one of six physical cores from a game that runs at 11 to 17 fps, and
    /// its cost has not been measured.
    pub free_cores: bool,
    /// The card the game runs on (SCARLETT_ADAPTER): its index in the run log's list of cards,
    /// or a piece of its name. Empty: the runtime's own choice.
    pub gpu: String,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            full_textures: false,
            hdr: false,
            pad_ps: false,
            rumble: true,
            rumble_strength: 1.0,
            kbm_hints: "auto".into(),
            frame_cap: 0,
            upscaler: String::new(),
            quality: "quality".into(),
            sharpness: 0.2,
            framegen: false,
            fg_times: 2,
            fg_type: "auto".into(),
            dlss_model: String::new(),
            res: "1440".into(),
            controls: String::new(),
            perf_log: false,
            ray_tracing: false,
            overlay: false,
            mouse_look: true,
            mouse_sensitivity: 1.0,
            friendly: false,
            free_cores: false,
            gpu: String::new(),
        }
    }
}

pub const HINTS: [&str; 3] = ["off", "auto", "always"];
/// The qualities a saved setting can hold (the tests check that each has a DLSS mode).
#[cfg(test)]
pub const QUALITIES: [&str; 5] = ["native", "quality", "balanced", "performance", "ultra"];
pub const CAPS: [u32; 4] = [0, 30, 60, 120];
/// The upscaling choices of Settings, Features as `(upscaler, quality)`: Off, DLSS Quality,
/// Balanced, Performance, Ultra Performance and DLAA.
pub const UPSCALING: [(&str, &str); 6] = [("", "quality"), ("dlss", "quality"), ("dlss", "balanced"), ("dlss", "performance"), ("dlss", "ultra"), ("dlss", "native")];
/// `play --fg-type`: auto, DLSS, FSR 3 and FSR 4.
pub const FG_TYPES: [&str; 4] = ["auto", "dlss", "fsr", "fsr4"];
/// The steps of frame generation the page offers (0: off).
pub const FG_STEPS: [u32; 6] = [0, 2, 3, 4, 5, 6];
/// `SCARLETT_DLSS_PRESET`: the default, by mode, then NVIDIA's models by letter.
pub const DLSS_MODELS: [&str; 6] = ["", "auto", "k", "j", "m", "l"];
/// `play --res`, the Series X picture.
pub const RESOLUTIONS: [&str; 3] = ["1440", "1080to1440", "4k"];
/// The Series S picture heights and the upscaling quality of each (`S_SIZES` in the engine's
/// play.rs): on Series S the size and the DLSS mode are one choice.
pub const S_SIZES: [(&str, &str); 4] = [("720", "quality"), ("626", "balanced"), ("540", "performance"), ("360", "ultra")];
/// `SCARLETT_CONTROLS`: auto, keyboard, gamepad, DualSense.
pub const CONTROLS: [&str; 4] = ["", "keyboard", "gamepad", "dualsense"];
/// The launcher owns the picture settings: `play` does not read what the game's F1 menu saved
/// for them, and the menu leaves their lines out (`LAUNCHER_SETTINGS` in the engine's play.rs).
pub const LAUNCHER_SETTINGS: &str = "SCARLETT_LAUNCHER_SETTINGS";
/// The engine's own mouse speed (`SCARLETT_MOUSE_SENS`'s default in its gameinput.rs). The
/// launcher's speed steps multiply it; the engine holds the result to its own limits.
pub const MOUSE_SENS: f32 = 0.06;

/// Every key the launcher owns in `scarlett.toml`, including the ones it writes only in some
/// states. [`merge_toml`] drops the managed keys it is not asked to write, so turning a feature
/// back off cannot leave its old value in the file for a runtime that reads these sections.
pub const MANAGED: [(&str, &str); 10] = [
    ("display", "hdr"),
    ("game", "rumble"),
    ("game", "rumble_strength"),
    ("game", "kbm_hints"),
    ("pace", "pace"),
    ("pace", "fps"),
    ("upscale", "upscaler"),
    ("upscale", "quality"),
    ("upscale", "sharpness"),
    ("upscale", "framegen"),
];

/// FidelityFX DLLs the runtime loads for FSR (either the loader or an MIT-built API DLL).
pub const FSR_DLLS: [&str; 2] = ["amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_dx12.dll"];

/// FSR can run: a FidelityFX DLL beside the runtime, or the game's own AMD upscaler
/// (`amd_fidelityfx_upscaler*`) in the game folder, which is where the engine looks.
pub fn fsr_available(runtime_dir: &Path, game_dir: &Path) -> bool {
    FSR_DLLS.iter().any(|d| runtime_dir.join(d).is_file())
        || std::fs::read_dir(game_dir).is_ok_and(|entries| entries.flatten().any(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("amd_fidelityfx_upscaler")))
}

fn num(x: f32) -> String {
    let s = format!("{x:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.contains('.') { s.to_string() } else { format!("{s}.0") }
}

/// `SCARLETT_MOUSE_SENS` for a speed multiplier: [`MOUSE_SENS`] times it, never below zero.
fn sens(multiplier: f32) -> String {
    let x = (multiplier.max(0.) * MOUSE_SENS * 10_000.).round() / 10_000.;
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0');
    if s.ends_with('.') { format!("{s}0") } else { s.to_string() }
}

impl Tuning {
    /// The row of [`UPSCALING`] the upscaler and its quality make. The Title, Stretch and FSR
    /// upscalers of older settings are Off: the engine upscales by itself for them.
    pub fn upscaling(&self) -> usize {
        if self.upscaler != "dlss" {
            return 0;
        }
        UPSCALING.iter().position(|(u, q)| *u == "dlss" && *q == self.quality).unwrap_or(1)
    }

    pub fn set_upscaling(&mut self, row: usize) {
        let (u, q) = UPSCALING[row.min(UPSCALING.len() - 1)];
        self.upscaler = u.into();
        self.quality = q.into();
    }

    /// The most frames a type of frame generation shows for each one rendered: FSR 3 and
    /// FSR 4 make one frame between two (2x), DLSS up to 6x on the cards that have it.
    pub fn fg_most(fg_type: &str) -> u32 {
        if matches!(fg_type, "fsr" | "fsr4") { 2 } else { 6 }
    }

    /// Frames shown for each one rendered at the next start, or None for no frame generation.
    /// `nv`, `amd`: NVIDIA's and AMD's files are in. FSR 3 needs both (it runs on DLSS's
    /// upscaling), FSR 4 AMD's, DLSS and Auto NVIDIA's.
    pub fn framegen_times(&self, nv: bool, amd: bool) -> Option<u32> {
        let fg_type = if FG_TYPES.contains(&self.fg_type.as_str()) { self.fg_type.as_str() } else { "auto" };
        let files = match fg_type {
            "fsr" => nv && amd,
            "fsr4" => amd,
            _ => nv,
        };
        (self.framegen && files).then(|| self.fg_times.clamp(2, Self::fg_most(fg_type)))
    }

    /// `--set` switches of the picture settings the launcher owns: that it owns them, the DLSS
    /// model and the controls. Mouse and keyboard mode depends on the pads connected at Play,
    /// so `Launcher::play_args` adds it.
    pub fn owned_sets(&self) -> Vec<(&'static str, String)> {
        let mut v = vec![(LAUNCHER_SETTINGS, "1".to_string())];
        if DLSS_MODELS.contains(&self.dlss_model.as_str()) && !self.dlss_model.is_empty() {
            v.push(("SCARLETT_DLSS_PRESET", self.dlss_model.clone()));
        }
        if CONTROLS.contains(&self.controls.as_str()) && !self.controls.is_empty() {
            v.push(("SCARLETT_CONTROLS", self.controls.clone()));
        }
        v
    }

    /// Environment variables for the settings that differ from the default, and that the engine
    /// reads. Full textures, HDR, rumble, the keyboard hint legend and the Title, Stretch and FSR
    /// upscalers set nothing: the engine has no switch for them (`presets::NOT_IN_BUNDLED`).
    /// DLSS and the frame cap are options of the engine's `play` (`crate::engine::play_args`).
    /// `_fsr` (whether a FidelityFX DLL is present) is no longer needed here; [`Self::toml_keys`]
    /// still takes it.
    pub fn env(&self, _fsr: bool) -> Vec<(&'static str, String)> {
        let d = Tuning::default();
        let mut v = Vec::new();
        if self.pad_ps {
            // 1: PlayStation pads are read beside Xbox pads. Unset, the engine reads them only
            // while no Xbox pad is connected.
            v.push(("SCARLETT_DUALSENSE", "1".to_string()));
        }
        if self.ray_tracing {
            v.push(("SCARLETT_BVH_BUILDER", "1".to_string()));
        }
        if self.overlay {
            v.push(("SCARLETT_PANEL", "1".to_string()));
        }
        if !self.mouse_look {
            // The engine's two mouse paths: the camera hook and the mouse as the right stick.
            v.push(("SCARLETT_NATIVE_MOUSE", "0".to_string()));
            v.push(("SCARLETT_MOUSE_STICK", "0".to_string()));
        } else if (self.mouse_sensitivity - d.mouse_sensitivity).abs() > 0.001 {
            v.push(("SCARLETT_MOUSE_SENS", sens(self.mouse_sensitivity)));
        }
        if !self.gpu.trim().is_empty() {
            v.push(("SCARLETT_ADAPTER", self.gpu.trim().to_string()));
        }
        v
    }

    /// `(section, key, TOML value)` for `scarlett.toml`. Managed keys not returned here are
    /// removed by [`merge_toml`], so a setting turned back to its default is reset in the file too.
    pub fn toml_keys(&self, fsr: bool) -> Vec<(&'static str, &'static str, String)> {
        let q = |s: &str| format!("\"{s}\"");
        let mut v = vec![
            ("display", "hdr", self.hdr.to_string()),
            ("game", "rumble", self.rumble.to_string()),
            ("game", "rumble_strength", num(self.rumble_strength)),
            ("game", "kbm_hints", q(&self.kbm_hints)),
            ("pace", "pace", (self.frame_cap > 0).to_string()),
        ];
        if self.frame_cap > 0 {
            v.push(("pace", "fps", self.frame_cap.to_string()));
        }
        if !self.upscaler.is_empty() && (self.upscaler != "fsr" || fsr) {
            v.push(("upscale", "upscaler", q(&self.upscaler)));
            v.push(("upscale", "quality", q(&self.quality)));
            v.push(("upscale", "sharpness", num(self.sharpness)));
        }
        v
    }
}

/// Sets `keys` in TOML `text`, keeping every other line (comments, `[controls]`, what the F1
/// overlay saved). A key is replaced in its section, or added at the section's end; a missing
/// section is appended.
pub fn merge_toml(text: &str, keys: &[(&str, &str, String)]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = |l: &str| {
        let t = l.trim();
        (t.starts_with('[') && !t.starts_with("[[")).then(|| t.trim_start_matches('[').split(']').next().unwrap_or("").trim().to_string())
    };
    // A managed key that is absent from `keys` has been turned off (or its DLL is gone): remove
    // it rather than leaving a stale value the UI no longer shows. Everything else is kept.
    let wanted: Vec<(&str, &str)> = keys.iter().map(|(s, k, _)| (*s, *k)).collect();
    let mut kept: Vec<(String, String)> = Vec::new();
    let mut section = String::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim_start().starts_with("[[") {
            section.clear(); // an array of tables is not a section this launcher manages
        } else if let Some(s) = header(&lines[i]) {
            section = s;
        } else if let Some(k) = lines[i].trim_start().split('=').next() {
            let k = k.trim().trim_matches(['"', '\'']).to_string();
            if MANAGED.iter().any(|(s, m)| *s == section.as_str() && *m == k.as_str()) {
                // Keep the first line of a key that is still managed; drop the rest, and every
                // line of one that has been turned off.
                let keep = wanted.iter().any(|(s, w)| *s == section.as_str() && *w == k.as_str())
                    && !kept.iter().any(|(s, w)| s == &section && w == &k);
                if keep {
                    kept.push((section.clone(), k));
                } else {
                    lines.remove(i);
                    continue;
                }
            }
        }
        i += 1;
    }
    for (section, key, value) in keys {
        let start = lines.iter().position(|l| header(l).as_deref() == Some(*section));
        let line = format!("{key} = {value}");
        match start {
            Some(s) => {
                let end = lines[s + 1..].iter().position(|l| header(l).is_some()).map_or(lines.len(), |e| s + 1 + e);
                let hit = (s + 1..end).find(|&i| {
                    let t = lines[i].trim_start();
                    t.split('=').next().is_some_and(|k| k.trim() == *key) && t.contains('=')
                });
                match hit {
                    Some(i) => lines[i] = line,
                    None => {
                        // after the section's last non-blank line
                        let mut at = end;
                        while at > s + 1 && lines[at - 1].trim().is_empty() {
                            at -= 1;
                        }
                        lines.insert(at, line);
                    }
                }
            }
            None => {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(format!("[{section}]"));
                lines.push(line);
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Writes the managed keys into `path` (created when missing).
///
/// The Runtime page asks for this on every frame it draws, so an unchanged file is not written
/// again, and a write goes to a file beside it that is then renamed over it: a crash or a power
/// cut in the middle leaves the old file, not one full of zero bytes (#555). A file that is not
/// TOML at all is moved aside to `scarlett.toml.damaged` and a new one is started; the returned
/// line says so.
pub fn write_toml(path: &Path, keys: &[(&str, &str, String)]) -> std::io::Result<Option<String>> {
    const NEW: &str = "# Written by the ScarlettPort launcher (Settings, Features). Other lines are kept.\n";
    let mut note = None;
    let (old, there) = match std::fs::read(path) {
        Err(_) => (NEW.to_string(), false),
        Ok(bytes) => match toml_text(&bytes) {
            Some(text) => (text.to_string(), true),
            None => {
                let mut aside = path.as_os_str().to_owned();
                aside.push(".damaged");
                let aside = std::path::PathBuf::from(aside);
                std::fs::rename(path, &aside)?;
                note = Some(format!("{} was damaged (not TOML): it is kept as {} and a new one was written.", path.display(), aside.display()));
                (NEW.to_string(), false)
            }
        },
    };
    let new = merge_toml(&old, keys);
    if there && new == old {
        return Ok(None);
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    write_atomically(path, new.as_bytes())?;
    Ok(note)
}

/// The file's text without a UTF-8 byte-order mark, or `None` when it is not TOML at all (zero
/// bytes from a write cut short, or anything else that does not parse).
fn toml_text(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.parse::<toml::Table>().is_ok().then_some(text)
}

/// Writes `bytes` to a file beside `path`, flushes it to the disk, then renames it over `path`:
/// whoever reads `path` sees the old file or the new one, never a part.
fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".tmp-{}", std::process::id()));
    let tmp = path.with_file_name(name);
    let res = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    let res = res.and_then(|()| std::fs::rename(&tmp, path));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
mod tests {
    #[test]
    fn fsr_found_in_the_game_folder() {
        let base = std::env::temp_dir().join(format!("sp-fsr-{}", std::process::id()));
        let (rt, game) = (base.join("rt"), base.join("game"));
        std::fs::create_dir_all(&rt).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        assert!(!super::fsr_available(&rt, &game));
        std::fs::write(game.join("amd_fidelityfx_upscaler_xbox.dll"), b"x").unwrap();
        assert!(super::fsr_available(&rt, &game));
        let _ = std::fs::remove_dir_all(&base);
    }

    use super::*;

    /// A new folder holding `bytes` as `scarlett.toml`, and the file's path.
    fn toml_file(name: &str, bytes: &[u8]) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("sp-toml-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scarlett.toml");
        std::fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    #[test]
    fn a_damaged_toml_is_set_aside_and_written_new() {
        let keys = Tuning { frame_cap: 60, ..Tuning::default() }.toml_keys(false);
        for (name, bytes) in [("zeros", vec![0u8; 191]), ("garbage", b"\xff\xfe junk [[[".to_vec()), ("text", b"not toml at all\n".to_vec())] {
            let (dir, path) = toml_file(name, &bytes);
            let note = write_toml(&path, &keys).unwrap().expect("a line saying so");
            assert!(note.contains("scarlett.toml.damaged"), "{note}");
            assert_eq!(std::fs::read(dir.join("scarlett.toml.damaged")).unwrap(), bytes);
            let new = std::fs::read_to_string(&path).unwrap();
            assert!(new.contains("[pace]\npace = true\nfps = 60") && !new.contains('\0'), "{new}");
            assert!(toml_text(new.as_bytes()).is_some());
            // nothing is left beside it but the two files
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_byte_order_mark_is_not_damage() {
        let (dir, path) = toml_file("bom", b"\xEF\xBB\xBF[controls]\nmouse_sensitivity = 2.0\n");
        let keys = Tuning::default().toml_keys(false);
        assert_eq!(write_toml(&path, &keys).unwrap(), None);
        let new = std::fs::read_to_string(&path).unwrap();
        assert!(new.contains("[controls]\nmouse_sensitivity = 2.0"), "{new}");
        assert!(!dir.join("scarlett.toml.damaged").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unchanged_toml_is_not_written_again_and_a_missing_one_is() {
        let dir = std::env::temp_dir().join(format!("sp-toml-same-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("scarlett.toml");
        // with no keys, a missing file is still written, as the runtime is pointed at it
        assert_eq!(write_toml(&path, &[]).unwrap(), None);
        assert!(path.is_file());
        let keys = Tuning { frame_cap: 30, ..Tuning::default() }.toml_keys(false);
        write_toml(&path, &keys).unwrap();
        let first = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write_toml(&path, &keys).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), first);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn defaults_set_nothing() {
        assert!(Tuning::default().env(true).is_empty());
        // The game keeps every core and is not started below normal priority unless asked.
        let d = Tuning::default();
        assert!(!d.free_cores && !d.friendly);
        // A choice saved by an older launcher is kept.
        let old: Tuning = serde_json::from_str(r#"{"friendly": true, "free_cores": true}"#).unwrap();
        assert!(old.free_cores && old.friendly);
    }

    #[test]
    fn env_mapping() {
        let t = Tuning { full_textures: true, hdr: true, pad_ps: true, rumble_strength: 1.5, kbm_hints: "off".into(), frame_cap: 30, upscaler: "fsr".into(), framegen: true, ..Tuning::default() };
        // Of these the engine reads the PlayStation pad switch only; nothing else is sent.
        assert_eq!(t.env(true), vec![("SCARLETT_DUALSENSE", "1".to_string())]);
        assert_eq!(t.env(false), t.env(true));
        for e in [t.env(true), Tuning { rumble: false, ..t.clone() }.env(true)] {
            assert!(e.iter().all(|(k, _)| !crate::presets::NOT_IN_BUNDLED.contains(k)), "{e:?}");
        }
        let off = Tuning { rumble: false, ..Tuning::default() };
        assert!(off.env(false).is_empty());
    }

    #[test]
    fn dlss_and_mouse_look_for_the_bundled_engine() {
        // DLSS is `play --dlss` (`crate::engine::dlss_mode_for`), not a variable.
        let t = Tuning { upscaler: "dlss".into(), quality: "performance".into(), ..Tuning::default() };
        assert!(t.env(true).is_empty() && t.env(false).is_empty());
        let off = Tuning { mouse_look: false, mouse_sensitivity: 2.0, ..Tuning::default() };
        let e = off.env(false);
        let get = |k: &str| e.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!((get("SCARLETT_NATIVE_MOUSE"), get("SCARLETT_MOUSE_STICK"), get("SCARLETT_MOUSE_SENS")), (Some("0"), Some("0"), None));
        assert_eq!(e.len(), 2);
        // On: neither switch is set, and a speed step is the engine's own speed times it.
        let fast = Tuning { mouse_sensitivity: 2.0, ..Tuning::default() };
        assert_eq!(fast.env(false), vec![("SCARLETT_MOUSE_SENS", "0.12".to_string())]);
        let slow = Tuning { mouse_sensitivity: 0.5, ..Tuning::default() };
        assert_eq!(slow.env(false), vec![("SCARLETT_MOUSE_SENS", "0.03".to_string())]);
        assert_eq!((sens(1.5), sens(1.0), sens(0.0), sens(-1.0)), ("0.09".to_string(), "0.06".to_string(), "0.0".to_string(), "0.0".to_string()));
    }

    #[test]
    fn new_engine_switches() {
        let t = Tuning { ray_tracing: true, overlay: true, ..Tuning::default() };
        let e = t.env(false);
        let get = |k: &str| e.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("SCARLETT_BVH_BUILDER"), Some("1"));
        assert_eq!(get("SCARLETT_PANEL"), Some("1"));
        assert_eq!(e.len(), 2);
        // Settings saved before these existed load with them off.
        let old: Tuning = serde_json::from_str(r#"{"hdr": true}"#).unwrap();
        assert!(old.hdr && !old.ray_tracing && !old.overlay && old.gpu.is_empty());
    }

    #[test]
    fn picture_settings() {
        // The six upscaling choices go to the two saved fields and back.
        let mut t = Tuning::default();
        assert_eq!(t.upscaling(), 0);
        for row in 0..UPSCALING.len() {
            t.set_upscaling(row);
            assert_eq!(t.upscaling(), row);
        }
        // An upscaler only local builds had is Off, and an unknown quality is Quality.
        assert_eq!(Tuning { upscaler: "fsr".into(), quality: "performance".into(), ..Tuning::default() }.upscaling(), 0);
        assert_eq!(Tuning { upscaler: "dlss".into(), quality: "?".into(), ..Tuning::default() }.upscaling(), 1);
        // Frame generation: off, without the files, and held to what the type shows.
        assert_eq!(Tuning::default().framegen_times(true, true), None);
        let on = |fg_type: &str, fg_times: u32| Tuning { framegen: true, fg_type: fg_type.into(), fg_times, ..Tuning::default() };
        assert_eq!(on("auto", 4).framegen_times(true, false), Some(4));
        assert_eq!(on("auto", 4).framegen_times(false, true), None);
        assert_eq!(on("dlss", 9).framegen_times(true, false), Some(6));
        assert_eq!(on("dlss", 0).framegen_times(true, false), Some(2));
        assert_eq!(on("fsr", 4).framegen_times(true, true), Some(2));
        assert_eq!((on("fsr", 2).framegen_times(true, false), on("fsr", 2).framegen_times(false, true)), (None, None));
        assert_eq!((on("fsr4", 3).framegen_times(false, true), on("fsr4", 3).framegen_times(true, false)), (Some(2), None));
        assert_eq!(on("nonsense", 3).framegen_times(true, false), Some(3));
        // The launcher always says that it owns the picture settings.
        assert_eq!(Tuning::default().owned_sets(), vec![(LAUNCHER_SETTINGS, "1".to_string())]);
        let t = Tuning { dlss_model: "k".into(), controls: "dualsense".into(), ..Tuning::default() };
        assert_eq!(t.owned_sets(), vec![(LAUNCHER_SETTINGS, "1".to_string()), ("SCARLETT_DLSS_PRESET", "k".to_string()), ("SCARLETT_CONTROLS", "dualsense".to_string())]);
        assert_eq!(Tuning { dlss_model: "x y".into(), controls: "wheel".into(), ..Tuning::default() }.owned_sets().len(), 1);
        // Settings saved before these existed load with the engine's defaults.
        let old: Tuning = serde_json::from_str(r#"{"framegen": true}"#).unwrap();
        assert_eq!((old.fg_times, old.fg_type.as_str(), old.res.as_str()), (2, "auto", "1440"));
        assert!(old.dlss_model.is_empty() && old.controls.is_empty());
        assert!(S_SIZES.iter().all(|(_, q)| QUALITIES.contains(q)) && CAPS.contains(&120));
    }

    #[test]
    fn graphics_card() {
        assert!(Tuning { gpu: "  ".into(), ..Tuning::default() }.env(false).is_empty());
        let t = Tuning { gpu: " RTX 5060 ".into(), ..Tuning::default() };
        assert_eq!(t.env(false), vec![("SCARLETT_ADAPTER", "RTX 5060".to_string())]);
    }

    #[test]
    fn toml_merge_keeps_other_lines() {
        let text = "[paths]\ngame_dir = 'D:\\g'\n\n[controls]\nmouse_sensitivity = 2.0\n\n[game]\nrumble = true\n";
        let keys = Tuning { rumble: false, frame_cap: 60, ..Tuning::default() }.toml_keys(false);
        let out = merge_toml(text, &keys);
        assert!(out.contains("game_dir = 'D:\\g'"));
        assert!(out.contains("mouse_sensitivity = 2.0"));
        assert!(out.contains("rumble = false"));
        assert!(!out.contains("rumble = true"));
        assert!(out.contains("[pace]\npace = true\nfps = 60"));
        assert!(out.contains("[display]\nhdr = false"));
        // idempotent
        assert_eq!(merge_toml(&out, &keys), out);
    }

    #[test]
    fn toml_merge_removes_keys_when_a_feature_is_turned_off() {
        let text = "[paths]\ngame_dir = 'D:\\g'\n\n[controls]\nmouse_sensitivity = 2.0\n";
        let on = Tuning { frame_cap: 60, upscaler: "fsr".into(), framegen: true, ..Tuning::default() }.toml_keys(true);
        let enabled = merge_toml(text, &on);
        assert!(enabled.contains("[upscale]\nupscaler = \"fsr\"\nquality = \"quality\"\nsharpness = 0.2"));
        assert!(enabled.contains("[pace]\npace = true\nfps = 60"));

        let off = Tuning::default().toml_keys(true);
        let disabled = merge_toml(&enabled, &off);
        for key in ["upscaler", "quality", "sharpness", "framegen"] {
            assert!(!disabled.contains(&format!("{key} =")), "{key} was left behind:\n{disabled}");
        }
        assert!(!disabled.contains("fps ="), "pace.fps was left behind:\n{disabled}");
        assert!(disabled.contains("pace = false"));
        assert!(disabled.contains("game_dir = 'D:\\g'"));
        assert!(disabled.contains("mouse_sensitivity = 2.0"));
        // no stale keys to remove on a second pass
        assert_eq!(merge_toml(&disabled, &off), disabled);
    }

    #[test]
    fn toml_merge_removes_fsr_keys_when_the_dll_is_gone() {
        let on = Tuning { upscaler: "fsr".into(), ..Tuning::default() }.toml_keys(true);
        let enabled = merge_toml("[game]\nrumble = true\n", &on);
        // The launcher stops asking for FSR without the DLL; its old settings must go too.
        let without_dll = Tuning { upscaler: "fsr".into(), ..Tuning::default() }.toml_keys(false);
        let disabled = merge_toml(&enabled, &without_dll);
        assert!(!disabled.contains("upscaler ="));
        assert!(!disabled.contains("framegen ="));
        assert!(disabled.contains("rumble = true"));
    }

    #[test]
    fn toml_merge_is_section_scoped_and_deduplicates() {
        // `[controls] fps` is not the launcher's `pace.fps`; it must survive. A stale quoted
        // key and duplicate lines of a managed key must not survive.
        let text = "[pace]\npace = true # a comment\nfps = 30\n\"fps\" = 60\n\n[controls]\nfps = 30\n";
        let off = Tuning::default().toml_keys(true);
        let out = merge_toml(text, &off);
        let pace = out.split("[pace]\n").nth(1).unwrap().split("\n[").next().unwrap();
        assert!(pace.contains("pace = false"));
        assert!(!pace.contains("fps"), "{pace}");
        assert!(out.contains("[controls]\nfps = 30"));
        assert_eq!(merge_toml(&out, &off), out);

        let on = Tuning { frame_cap: 60, ..Tuning::default() }.toml_keys(true);
        let deduped = merge_toml("[pace]\nfps = 30\nfps = 45\nfps = 60\n", &on);
        assert_eq!(deduped.matches("fps = ").count(), 1, "{deduped}");
        assert!(deduped.contains("fps = 60"));
    }
}
