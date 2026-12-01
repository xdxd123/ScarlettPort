//! Play presets: Stable (the engine's own `play` setup), Look and Experimental (Stable plus
//! switches only a local build reads; the bundled runtime ignores them) and Custom (the
//! launcher's own World options). Pure functions, unit tested.
use std::path::Path;

pub const STABLE: &str = "stable";
pub const EXPERIMENTAL: &str = "experimental";
pub const CUSTOM: &str = "custom";
pub const LOOK: &str = "look";
pub const ALL: [&str; 4] = [STABLE, LOOK, EXPERIMENTAL, CUSTOM];

/// Look (opt-in, not part of Stable): Stable plus the picture fixes (`SCARLETT_LOOK`: ambient light
/// in dark rooms, texture and colour fixes, faces, boats that float) and the more accurate shader
/// translation (`SCARLETT_SHADER_FIXES`). Not yet measured on the RTX 3060.
pub const LOOK_ON: [(&str, &str); 2] = [("SCARLETT_LOOK", "1"), ("SCARLETT_SHADER_FIXES", "1")];

/// The runtime build the bundled runtime folder is made from (see the repository's runtime/).
pub const BUNDLED_BUILD: &str = concat!("v", env!("CARGO_PKG_VERSION"), " runtime");
/// The build the Experimental switches were merged into (fx-cand2); older builds ignore them.
pub const EXPERIMENTAL_BUILD: &str = "fx-cand2";

/// Variables play.ps1 clears before a plain run (so nothing left in the launcher's own
/// environment changes the run).
pub const CLEARED: [&str; 8] = [
    "SCARLETT_TEXTURES",
    "SCARLETT_HDR",
    "SCARLETT_PROFILE",
    "SCARLETT_FAST_BOOT",
    "SCARLETT_CAPTURE",
    "SCARLETT_CAPTURE_EVERY",
    "SCARLETT_PRESS_FILE",
    "SCARLETT_RENDER_SCALE",
];

/// Switches Experimental adds to Stable. Only a local build that has them reads them; the bundled
/// runtime reads none of the four (they are in [`NOT_IN_BUNDLED`]). `SCARLETT_INDIRECT_WINDOW`
/// and `SCARLETT_PIPELINE_BOOK` are not here: the engine's `play` sets both itself.
pub const EXPERIMENTAL_ON: [(&str, &str); 4] = [
    ("SCARLETT_INDIRECT_KEEP", "1"),
    ("SCARLETT_TABLED_SKIP_FRAMES", "2"),
    // 0.5.0 load work: booted cleanly in the REL050-ON run, but its load-time gain is inside the
    // boot-to-boot spread (199-404 s), so it stays opt-in.
    ("SCARLETT_LOAD_UNPACED", "1"),
    ("SCARLETT_PREFETCH", "1"),
];

/// fx-cand2 switches left out of Experimental, and why.
pub const EXPERIMENTAL_OFF: [(&str, &str); 6] = [
    ("SCARLETT_INDIRECT_DIRECT", "can hang the GPU"),
    ("SCARLETT_SHADER_OPT", "needs its own cache per value"),
    ("SCARLETT_WIDE_PAGE_SPLIT", "changes the translation, own cache"),
    ("SCARLETT_SAFE_COPY / SKIP_SAME / WRITE_BESIDE / FILL_FREE", "not measured yet, one at a time"),
    ("SCARLETT_COPY_FETCH / QUEUE2", "A/B against each other, not stacked"),
    ("SCARLETT_EARLY_PIPELINES=0", "diagnostic only"),
];

/// Switches the launcher can set that the bundled runtime (engine/ in this repository) does not
/// read: they matter only to a local build that has them (Settings, Runtime). Kept exact by the
/// `bundled_runtime_reads_every_other_switch` test, which reads the engine's sources.
///
/// Of Settings, Features the bundled runtime takes the frame cap (`play --fps`), the DLSS
/// upscaler and its quality (`play --dlss`) and mouse look off (`SCARLETT_NATIVE_MOUSE=0`,
/// `SCARLETT_MOUSE_STICK=0`). It has nothing for HDR output, rumble strength, the keyboard
/// hint legend, the Title, Stretch and FSR upscalers or sharpness, and the launcher no longer
/// sends those (`Tuning::env`). The names stay listed so a row that still names one is marked.
pub const NOT_IN_BUNDLED: [&str; 24] = [
    // Look and Experimental
    "SCARLETT_LOOK",
    "SCARLETT_SHADER_FIXES",
    "SCARLETT_INDIRECT_KEEP",
    "SCARLETT_TABLED_SKIP_FRAMES",
    "SCARLETT_LOAD_UNPACED",
    "SCARLETT_PREFETCH",
    // Custom
    "SCARLETT_RAYTRACING",
    "SCARLETT_FALLBACK_LIGHT",
    "SCARLETT_DEBUG_PS",
    "SCARLETT_SHOW_TARGET",
    "SCARLETT_AUTO_INPUT",
    // Settings, Features
    "SCARLETT_TEXTURES",
    "SCARLETT_HDR",
    "SCARLETT_PAD_PS",
    "SCARLETT_RUMBLE",
    "SCARLETT_RUMBLE_STRENGTH",
    "SCARLETT_KBM_HINTS",
    "SCARLETT_PACE",
    "SCARLETT_PACE_FPS",
    "SCARLETT_UPSCALER",
    "SCARLETT_UPSCALE_QUALITY",
    "SCARLETT_UPSCALE_SHARPNESS",
    "SCARLETT_MOUSE_LOOK",
    // The player name (`firstrun::NAME_SWITCH`): the engine's gamertag is fixed ("Player").
    "SCARLETT_GAMERTAG",
];

/// True when `text` (a row's explanation) names a switch the bundled runtime does not read.
pub fn names_unread_switch(text: &str) -> bool {
    NOT_IN_BUNDLED.iter().any(|n| text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == *n))
}

pub fn label(preset: &str) -> &'static str {
    match preset {
        EXPERIMENTAL => "Experimental",
        LOOK => "Look",
        CUSTOM => "Custom",
        _ => "Stable",
    }
}

pub fn blurb(preset: &str) -> &'static str {
    match preset {
        EXPERIMENTAL => "Stable plus four switches that only a local build reads (SCARLETT_INDIRECT_KEEP, SCARLETT_TABLED_SKIP_FRAMES, SCARLETT_LOAD_UNPACED, SCARLETT_PREFETCH). The bundled runtime ignores them, so it runs like Stable. Not measured. Uses the same cache as Stable.",
        LOOK => "Stable plus the picture fixes (SCARLETT_LOOK) and the shader translation fixes (SCARLETT_SHADER_FIXES) for a local build that has them; the bundled runtime ignores both. Not measured yet.",
        CUSTOM => "Stable plus your World options from Settings, Game (ray tracing; stand-in light and debug view need a local build).",
        _ => "The engine's default setup: full picture (ambient and sky light, complete textures), threaded submissions, buffers kept on the card, the upscaler's network in card memory, no save-folder retry wait.",
    }
}

/// The environment of a plain run: where the game, the cache and the data are, and the log
/// level. Everything else is the engine's own `play` setup (its tuned switch set), which a
/// switch set here would override.
pub fn stable_env(game: &Path, scarlett_cache: &Path) -> Vec<(&'static str, String)> {
    let home = crate::runtime::data_dir();
    vec![
        ("SCARLETT_GAME_DIR", game.display().to_string()),
        ("SCARLETT_CACHE_DIR", scarlett_cache.display().to_string()),
        // The same folder the Saves page opens and the PS5 import writes to (`cli::saves_dir`).
        ("SCARLETT_DATA_DIR", crate::cli::saves_dir().display().to_string()),
        ("SCARLETT_HOME", home.display().to_string()),
        ("SCARLETT_LOG", "warn".to_string()),
    ]
}

pub fn look_env(game: &Path, scarlett_cache: &Path) -> Vec<(&'static str, String)> {
    let mut v = stable_env(game, scarlett_cache);
    v.extend(LOOK_ON.iter().map(|(k, x)| (*k, x.to_string())));
    v
}

pub fn experimental_env(game: &Path, scarlett_cache: &Path) -> Vec<(&'static str, String)> {
    let mut v = stable_env(game, scarlett_cache);
    v.extend(EXPERIMENTAL_ON.iter().map(|(k, x)| (*k, x.to_string())));
    v
}

/// The cache a preset uses: the same folder for every preset. Experimental had a folder of its
/// own (`<cache>-experimental`), which cost a second full shader preparation and several GB for
/// no change: none of its switches changes what the translator makes, and the bundled runtime
/// reads none of them. A folder of that name left by an older launcher is not touched.
pub fn cache_for(_preset: &str, base: &Path) -> std::path::PathBuf {
    base.to_path_buf()
}

/// Sets `k=v`, replacing an earlier value of the same variable.
pub fn set(env: &mut Vec<(&'static str, String)>, k: &'static str, v: String) {
    env.retain(|(n, _)| *n != k);
    env.push((k, v));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn get(v: &[(&'static str, String)], k: &str) -> Option<String> {
        v.iter().find(|(n, _)| *n == k).map(|(_, x)| x.clone())
    }

    #[test]
    fn stable_is_the_engines_own_setup() {
        let e = stable_env(Path::new("D:/dump"), Path::new("F:/c"));
        assert_eq!(e.len(), 5);
        assert_eq!(get(&e, "SCARLETT_DATA_DIR").map(PathBuf::from), Some(crate::cli::saves_dir()));
        assert_eq!(get(&e, "SCARLETT_GAME_DIR").as_deref(), Some("D:/dump"));
        assert_eq!(get(&e, "SCARLETT_CACHE_DIR").as_deref(), Some("F:/c"));
        assert_eq!(get(&e, "SCARLETT_LOG").as_deref(), Some("warn"));
        let home = PathBuf::from(get(&e, "SCARLETT_HOME").unwrap());
        assert_eq!(get(&e, "SCARLETT_DATA_DIR").map(PathBuf::from), Some(home.join("data")));
        // The engine's `play` sets its own switches; one set here would override it.
        for k in ["SCARLETT_RELAY", "SCARLETT_PIPELINE_WAIT_MS", "SCARLETT_CARD_AWAKE", "SCARLETT_OWN_UPSCALER", "SCARLETT_CONFIG"] {
            assert!(get(&e, k).is_none(), "{k}");
        }
        for k in CLEARED {
            assert!(get(&e, k).is_none());
        }
    }

    #[test]
    fn experimental_adds_only_safe_switches() {
        let e = experimental_env(Path::new("D:/dump"), Path::new("F:/c"));
        assert_eq!(get(&e, "SCARLETT_INDIRECT_KEEP").as_deref(), Some("1"));
        assert_eq!(get(&e, "SCARLETT_TABLED_SKIP_FRAMES").as_deref(), Some("2"));
        assert!(get(&e, "SCARLETT_INDIRECT_DIRECT").is_none());
        assert!(get(&e, "SCARLETT_SHADER_OPT").is_none());
        // What the engine's `play` sets itself is not set again.
        assert!(get(&e, "SCARLETT_INDIRECT_WINDOW").is_none() && get(&e, "SCARLETT_PIPELINE_BOOK").is_none());
        assert_eq!(e.len(), stable_env(Path::new("D:/dump"), Path::new("F:/c")).len() + EXPERIMENTAL_ON.len());
        // Every preset shares one cache: no second shader preparation for Experimental.
        for p in ALL {
            assert_eq!(cache_for(p, Path::new("F:/S/cache-fast")), PathBuf::from("F:/S/cache-fast"), "{p}");
        }
        // Text the user reads: no long dash, and no internal branch name.
        for p in ALL {
            assert!(!blurb(p).contains('\u{2014}') && !blurb(p).contains("fx-"), "{p}");
        }
    }

    #[test]
    fn look_is_stable_plus_look() {
        let e = look_env(Path::new("D:/dump"), Path::new("F:/c"));
        assert_eq!(e.len(), stable_env(Path::new("D:/dump"), Path::new("F:/c")).len() + LOOK_ON.len());
        assert_eq!(get(&e, "SCARLETT_LOOK").as_deref(), Some("1"));
        assert_eq!(get(&e, "SCARLETT_SHADER_FIXES").as_deref(), Some("1"));
    }

    /// Every `SCARLETT_*` name in the engine's Rust sources (the former spelling counts too).
    fn engine_names() -> std::collections::HashSet<String> {
        fn walk(d: &Path, out: &mut std::collections::HashSet<String>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if p.file_name().is_some_and(|n| n != "target") {
                        walk(&p, out);
                    }
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let t = std::fs::read_to_string(&p).unwrap_or_default();
                    for w in t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
                        for pre in ["SCARLETT_", concat!("VIC", "TORY_")] {
                            if let Some(rest) = w.strip_prefix(pre) {
                                out.insert(format!("SCARLETT_{rest}"));
                            }
                        }
                    }
                }
            }
        }
        let mut out = std::collections::HashSet::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("engine"), &mut out);
        out
    }

    #[test]
    fn bundled_runtime_reads_every_other_switch() {
        let read = engine_names();
        if read.is_empty() {
            return; // the launcher was built outside the repository
        }
        let (g, c) = (Path::new("D:/dump"), Path::new("F:/c"));
        let mut cfg = crate::Config::default();
        (cfg.raytracing, cfg.debug_view, cfg.auto_menu) = (true, true, true);
        let mut t = crate::tuning::Tuning { full_textures: true, hdr: true, pad_ps: true, rumble: false, frame_cap: 30, upscaler: "fsr".into(), ray_tracing: true, overlay: true, gpu: "1".into(), ..Default::default() };
        t.kbm_hints = "off".into();
        (t.dlss_model, t.controls) = ("k".into(), "gamepad".into());
        // What main.rs adds after the presets: the player name, the engine's one window switch,
        // mouse and keyboard mode, and the picture settings the launcher owns.
        let mut set: Vec<&str> = vec![crate::firstrun::NAME_SWITCH, "SCARLETT_FULLSCREEN", "SCARLETT_MNK"];
        set.extend(t.owned_sets().iter().map(|(k, _)| *k));
        assert!(set.contains(&crate::tuning::LAUNCHER_SETTINGS) && set.contains(&"SCARLETT_DLSS_PRESET") && set.contains(&"SCARLETT_CONTROLS"));
        for e in [stable_env(g, c), look_env(g, c), experimental_env(g, c), crate::engine::world_env(&cfg, g, "F:/c"), t.env(true)] {
            set.extend(e.iter().map(|(k, _)| *k));
        }
        t.rumble = true;
        t.rumble_strength = 2.0;
        // Mouse look off sets the engine's own two switches beside the local builds' one.
        t.mouse_look = false;
        set.extend(t.env(true).iter().map(|(k, _)| *k));
        // On, at another speed: the engine's own sensitivity switch.
        t.mouse_look = true;
        t.mouse_sensitivity = 2.0;
        set.extend(t.env(true).iter().map(|(k, _)| *k));
        // Nothing for the Classic runtime (`XCL_*`) is in the World engine's environment.
        assert!(set.iter().all(|k| !k.starts_with("XCL_")), "{set:?}");
        // The settings the bundled runtime has nothing for are not sent at all.
        for k in ["SCARLETT_TEXTURES", "SCARLETT_HDR", "SCARLETT_PAD_PS", "SCARLETT_RUMBLE", "SCARLETT_KBM_HINTS", "SCARLETT_PACE", "SCARLETT_PACE_FPS", "SCARLETT_UPSCALER", "SCARLETT_MOUSE_LOOK"] {
            assert!(!set.contains(&k), "{k} is still sent");
        }
        for k in set {
            let listed = NOT_IN_BUNDLED.contains(&k);
            assert_eq!(read.contains(k), !listed, "{k}: {}", if listed { "listed as unread, but the engine reads it" } else { "the engine does not read it; add it to NOT_IN_BUNDLED" });
        }
        for k in NOT_IN_BUNDLED {
            assert!(!read.contains(k), "{k} is read by the engine now");
        }
        assert!(names_unread_switch("Ray tracing (SCARLETT_RAYTRACING)."));
        assert!(!names_unread_switch("overlay (SCARLETT_PANEL)."));
        assert!(!names_unread_switch("SCARLETT_PACE_FPSX"));
    }

    #[test]
    fn set_replaces() {
        let mut e = vec![("A", "1".to_string())];
        set(&mut e, "A", "2".into());
        assert_eq!(e, vec![("A", "2".to_string())]);
    }
}
