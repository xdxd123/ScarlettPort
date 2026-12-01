//! Engine choice and the mapping from launcher settings to the engines' command lines and
//! environment, plus parsing of their shader-build output (pure functions, unit tested).
use crate::tuning::Tuning;
use crate::Config;
use std::path::{Path, PathBuf};

pub const WORLD: &str = "world";
pub const CLASSIC: &str = "classic";

pub const WORLD_LABEL: &str = "World (furthest: 3D world + gameplay, slow)";
pub const CLASSIC_LABEL: &str = "Classic (menus at 30 fps)";

/// Distinct shader programs `scarlett warm` translates for the supported title (measured).
pub const WARM_TOTAL: u64 = 25_889;
/// Graphics records in the title's precompiled pipeline cache (measured; refined as chunks finish).
pub const GRAPHICS_TOTAL: u64 = 25_471;
/// Records per `scarlett precompile-graphics` run: each run saves the pipeline library when it
/// ends, so a stop loses at most one chunk.
pub const CHUNK: u64 = 1000;
/// The engine has no step that makes the title's precompiled graphics pipelines ahead of a run
/// (it makes pipelines as a run needs them and keeps them in its library), so the shader build
/// has one phase. The graphics phase follows this constant.
pub const PRECOMPILED_GRAPHICS: bool = false;

/// True when the config selects the World engine (anything else is Classic).
pub fn is_world(c: &Config) -> bool {
    c.engine == WORLD
}

/// The World engine's cache folder (translated shaders, pipeline library) inside the launcher's
/// cache. A path only: it touches no file (the UI asks for it on every frame, with whatever
/// text is in the cache field at that moment).
pub fn scarlett_cache(cache_dir: &str) -> PathBuf {
    Path::new(cache_dir.trim()).join("scarlett")
}

/// Gives a shader cache kept under the former name inside the cache folder the new name. To be
/// called once at start and when a run starts (before the cache folder is created), never while
/// the cache field is being typed in. Nothing is moved for an empty or relative cache folder, when
/// the new folder exists, or when the old folder does not look like the engine's cache (it has
/// neither `shaders` nor `pipelines` in it). True when the folder was moved.
#[allow(dead_code)] // main.rs calls it from Launcher::new and start()
pub fn migrate_cache(cache_dir: &str) -> bool {
    let text = cache_dir.trim();
    let cache = Path::new(text);
    if text.is_empty() || !cache.is_absolute() {
        return false;
    }
    let old = cache.join(concat!("vic", "tory"));
    let new = scarlett_cache(cache_dir);
    if new.exists() || !(old.join("shaders").is_dir() || old.join("pipelines").is_dir()) {
        return false;
    }
    crate::runtime::migrate_legacy_cache(cache, &new);
    new.is_dir()
}

/// The `--dlss` mode for the upscaling choice: DLSS at its quality (Native is DLAA on the
/// Series X profile and Quality on Series S, where the engine has no DLAA; Ultra is ultra
/// performance), `off` for every other choice (the title upscales). `framegen`: frame
/// generation will be asked for (`Tuning::framegen_times`). DLSS and FSR 3 frame generation
/// run on DLSS's upscaling, so with them `off` becomes `quality`; FSR 3 does not run on DLAA's
/// native scene, so with it DLAA becomes `quality` too. FSR 4 upscales by itself.
pub fn dlss_mode_for(t: &Tuning, framegen: bool, series_s: bool) -> &'static str {
    let mode = if t.upscaler != "dlss" {
        "off"
    } else {
        match t.quality.as_str() {
            "native" if series_s => "quality",
            "native" => "dlaa",
            "balanced" => "balanced",
            "performance" => "performance",
            "ultra" => "ultraperformance",
            _ => "quality",
        }
    };
    let needs_scaling = match t.fg_type.as_str() {
        "fsr4" => false,
        "fsr" => matches!(mode, "off" | "dlaa"),
        _ => mode == "off",
    };
    if framegen && needs_scaling { "quality" } else { mode }
}

/// Arguments after the executable: `play "<game exe>" [--series-s] --res <picture> --dlss <mode>
/// --fps N [--framegen N] --fg-type <type>`. `play` is the engine's own tuned setup.
/// `framegen`: frames shown for each one rendered, None for off (`Tuning::framegen_times`).
/// Every picture setting of Settings, Features is passed at every start, at its default too
/// (no cap is `--fps 1000`): the launcher owns them (`Tuning::owned_sets`), so nothing is left
/// to what the game's F1 menu saved before.
pub fn play_args(game: &Path, series_s: bool, framegen: Option<u32>, t: &Tuning) -> Vec<String> {
    let mut a = vec!["play".to_string(), game.join(crate::GAME_EXE).display().to_string()];
    if series_s {
        a.push("--series-s".into());
    }
    let res = if crate::tuning::RESOLUTIONS.contains(&t.res.as_str()) { t.res.as_str() } else { "1440" };
    a.extend(["--res".to_string(), res.to_string()]);
    a.extend(["--dlss".to_string(), dlss_mode_for(t, framegen.is_some(), series_s).to_string()]);
    a.extend(["--fps".to_string(), if t.frame_cap > 0 { t.frame_cap.min(1000) } else { 1000 }.to_string()]);
    if let Some(x) = framegen {
        a.extend(["--framegen".to_string(), x.clamp(2, 6).to_string()]);
    }
    let fg_type = if crate::tuning::FG_TYPES.contains(&t.fg_type.as_str()) { t.fg_type.as_str() } else { "auto" };
    a.extend(["--fg-type".to_string(), fg_type.to_string()]);
    a
}

/// Whether to ask for keyboard keys in the game's prompts (the engine's MOUSE AND KEYBOARD mode,
/// `SCARLETT_MNK=1`): Keyboard hints is `always`, or `auto` with no controller connected.
pub fn keyboard_prompts(hints: &str, pads: u32) -> bool {
    hints == "always" || (hints == "auto" && pads == 0)
}

/// [`play_args`] with the console profile of Settings (Series S, or Series X).
pub fn world_args(c: &Config, game: &Path, framegen: Option<u32>) -> Vec<String> {
    play_args(game, c.console_s, framegen, &c.tuning)
}

/// The `SCARLETT_*` variables the engine's `play` keeps from its surroundings (`KEPT` in the
/// engine's play.rs). It clears every other one before it puts its own settings in, so those
/// reach the game only as `--set NAME=VALUE` ([`set_args`]).
pub const KEPT: [&str; 18] = [
    "SCARLETT_HOME",
    "SCARLETT_ADAPTER",
    "SCARLETT_CONFIG",
    "SCARLETT_GAME_DIR",
    "SCARLETT_CACHE_DIR",
    "SCARLETT_DATA_DIR",
    "SCARLETT_STREAMLINE_DIR",
    "SCARLETT_FIDELITYFX_DIR",
    "SCARLETT_LOG",
    "SCARLETT_ALLOW_MODDED",
    "SCARLETT_MENU_PAD",
    "SCARLETT_NATIVE_MOUSE",
    "SCARLETT_MOUSE_SENS",
    "SCARLETT_MOUSE_INVERT_Y",
    "SCARLETT_WHEEL_SENS",
    "SCARLETT_WHEEL_SCROLL_INVERT",
    "SCARLETT_VEHICLE_AUTO_CENTER",
    "SCARLETT_PROMPTS",
];

/// `--set NAME=VALUE` for each `SCARLETT_*` switch of `env` that `play` would clear from the
/// environment (ray tracing, the overlay and the presets' switches among them).
pub fn set_args(env: &[(&'static str, String)]) -> Vec<String> {
    env.iter()
        .filter(|(k, _)| k.starts_with("SCARLETT_") && !KEPT.contains(k))
        .flat_map(|(k, v)| ["--set".to_string(), format!("{k}={v}")])
        .collect()
}

/// `warm "<game folder>" --jobs N`: translate every shader into the cache and make the compute pipelines.
pub fn warm_args(game: &Path, jobs: usize) -> Vec<String> {
    vec!["warm".into(), game.display().to_string(), "--jobs".into(), jobs.max(1).to_string()]
}

/// Distinct shader programs `scarlett shaders` translates (runtimes since 0.4.6; refined as it runs).
pub const SHADERS_TOTAL: u64 = 26_084;

/// True when `scarlett shaders` ended with far fewer shaders than the title has (under 5%):
/// a wrong folder or an engine that cannot read it, never a prepared cache.
pub fn too_few_shaders(n: u64) -> bool {
    n < SHADERS_TOTAL / 20
}

/// `shaders "<game>" --jobs N`: the translation step of runtimes since 0.4.6 (its `warm` no longer
/// translates).
pub fn shaders_args(game: &Path, jobs: usize) -> Vec<String> {
    vec!["shaders".into(), game.display().to_string(), "--jobs".into(), jobs.max(1).to_string()]
}

/// `warm --jobs N`: runtimes since 0.4.6 make the pipelines earlier runs recorded
/// (`SCARLETT_PIPELINE_BOOK=1`); the game and the cache come from the environment.
pub fn warm_book_args(jobs: usize) -> Vec<String> {
    vec!["warm".into(), "--jobs".into(), jobs.max(1).to_string()]
}

/// `preload "<game folder>" --jobs N`: the engine's own whole preparation (it translates what is
/// missing, makes the pipelines and stores them in the pipeline library).
pub fn preload_args(game: &Path, jobs: usize) -> Vec<String> {
    vec!["preload".into(), game.display().to_string(), "--jobs".into(), jobs.max(1).to_string()]
}

/// `scarlett shaders` progress and summary: `4000 shaders in the cache, 37 s` -> 4000.
pub fn parse_shaders(line: &str) -> Option<u64> {
    line.trim().split_once(" shaders in the cache")?.0.trim().parse().ok()
}

/// Where `scarlett shaders` is, from its own progress line (engines that print one):
/// `8000 shaders in the cache, file 29 of 4283 (0 %, 51 % of bytes), 22 s`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadersAt {
    /// Shaders this run has put in the cache or found there.
    pub shaders: u64,
    /// The game file being read, out of `files`.
    pub file: u64,
    pub files: u64,
    /// Share of the files reached, 0 to 100.
    pub files_pct: u8,
    /// Share of the files' bytes already read, 0 to 100: the best measure of how far the run is.
    pub bytes_pct: u8,
}

/// The engine's own progress line; None for the older `4000 shaders in the cache, 37 s` and
/// for every other line.
pub fn parse_shaders_at(line: &str) -> Option<ShadersAt> {
    let (shaders, rest) = line.trim().split_once(" shaders in the cache, file ")?;
    let (file, rest) = rest.split_once(" of ")?;
    let (files, rest) = rest.split_once(" (")?;
    let (files_pct, rest) = rest.split_once(" %, ")?;
    let (bytes_pct, _) = rest.split_once(" % of bytes)")?;
    let pct = |s: &str| s.trim().parse::<u64>().ok().map(|n| n.min(100) as u8);
    Some(ShadersAt {
        shaders: shaders.trim().parse().ok()?,
        file: file.trim().parse().ok()?,
        files: files.trim().parse().ok()?,
        files_pct: pct(files_pct)?,
        bytes_pct: pct(bytes_pct)?,
    })
}

/// `scarlett shaders`'s summary: `26084 shaders in the cache, 3 do not translate, 171 s` -> 3.
pub fn parse_shaders_failed(line: &str) -> Option<u64> {
    let (_, rest) = line.split_once(" shaders in the cache, ")?;
    rest.split_once(" do not translate")?.0.trim().parse().ok()
}

/// What `scarlett shaders` is on while no shader finishes (runtimes after 0.5.7):
/// `12 shaders in the cache, 709 s (reading D:/game/x.rpf)` -> `reading D:/game/x.rpf`.
pub fn parse_shaders_on(line: &str) -> Option<&str> {
    let (_, rest) = line.trim().split_once(" shaders in the cache, ")?;
    rest.split_once(" s (")?.1.strip_suffix(')')
}

/// `scarlett shaders` stopped by its watchdog: `stuck on translating #0123456789abcdef in
/// <file>@0x20: no shader finished for 120 s; ...` -> `translating #0123456789abcdef in <file>@0x20`.
pub fn parse_shaders_stuck(line: &str) -> Option<&str> {
    Some(line.trim().strip_prefix("stuck on ")?.split_once(": no shader finished for ")?.0)
}

/// `scarlett warm`'s plan: `120 pipelines known, 20 made before (f), 0 bad; 100 to make, 8 processes` -> 100.
pub fn parse_warm_plan(line: &str) -> Option<u64> {
    let (_, rest) = line.split_once(" bad; ")?;
    rest.split_once(" to make")?.0.trim().parse().ok()
}

/// `scarlett prepare` progress: `prepare progress library 1000 5200` -> (1000, 5200).
#[cfg(test)]
pub fn parse_prepare_progress(line: &str) -> Option<(u64, u64)> {
    parse_prepare_named(line).map(|(_, d, t)| (d, t))
}

/// Any `scarlett prepare` progress line with its step name:
/// `prepare progress shaders 300 26084` -> ("shaders", 300, 26084).
pub fn parse_prepare_named(line: &str) -> Option<(&str, u64, u64)> {
    let mut w = line.trim().strip_prefix("prepare progress ")?.split_whitespace();
    let (name, done, total) = (w.next()?, w.next()?, w.next()?);
    Some((name, done.parse().ok()?, total.parse().ok()?))
}

/// Translated shaders in a shader cache folder (`<cache>/shaders/xx/<rest of hash>`), counted
/// while the translation runs so the number moves between the engine's progress lines.
/// Temporary files (`.tmp-*`) are not counted.
pub fn count_cached_shaders(dir: &Path) -> u64 {
    let Ok(top) = std::fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for d in top.flatten() {
        if d.file_name().len() != 2 || !d.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if let Ok(files) = std::fs::read_dir(d.path()) {
            n += files.flatten().filter(|f| !f.file_name().to_string_lossy().starts_with('.')).count() as u64;
        }
    }
    n
}

/// `scarlett warm` progress: `1000 of 5200, 40 s` -> 1000.
pub fn parse_warm_made(line: &str) -> Option<u64> {
    let (n, rest) = line.trim().split_once(" of ")?;
    if !rest.ends_with(" s") {
        return None;
    }
    n.parse().ok()
}

/// The pipeline library's progress (`scarlett warm` and `preload`):
/// `250 of 5200 in the library, 40 s` -> (250, 5200).
pub fn parse_library_made(line: &str) -> Option<(u64, u64)> {
    let (n, rest) = line.trim().split_once(" of ")?;
    let (total, rest) = rest.split_once(" in the library, ")?;
    if !rest.ends_with(" s") {
        return None;
    }
    Some((n.parse().ok()?, total.trim().parse().ok()?))
}

/// `precompile-graphics "<shaders.rpf>" --jobs N --skip S --limit L`.
pub fn graphics_args(game: &Path, jobs: usize, skip: u64, limit: u64) -> Vec<String> {
    vec![
        "precompile-graphics".into(),
        game.join("shaders.rpf").display().to_string(),
        "--jobs".into(),
        jobs.max(1).to_string(),
        "--skip".into(),
        skip.to_string(),
        "--limit".into(),
        limit.to_string(),
    ]
}

/// Environment for a Custom play run (display settings are added separately): Stable's, plus
/// the World options that are switches.
pub fn world_env(c: &Config, game: &Path, cache_dir: &str) -> Vec<(&'static str, String)> {
    let mut v = crate::presets::stable_env(game, &scarlett_cache(cache_dir));
    if c.raytracing {
        // The switch the runtime reads for the title's own ray-traced light.
        v.push(("SCARLETT_BVH_BUILDER", "1".to_string()));
    }
    v
}

/// Parallel jobs for a build step: at most one per logical core but one (the PC stays usable), and
/// no more than free RAM allows at `per_job_mb` each. At least one.
pub fn jobs(cores: usize, free_mb: Option<u64>, per_job_mb: u64) -> usize {
    let by_cpu = cores.saturating_sub(1).max(1);
    let by_ram = free_mb.map_or(by_cpu, |f| (f.saturating_sub(2048) / per_job_mb.max(1)) as usize);
    by_cpu.min(by_ram).max(1)
}

/// `scarlett warm` progress: `   123 s  4000 shaders` -> 4000.
pub fn parse_warm(line: &str) -> Option<u64> {
    let t = line.trim();
    let rest = t.strip_suffix(" shaders")?;
    rest.rsplit(' ').next()?.parse().ok()
}

/// `scarlett warm`'s summary: `warm  25889 translated, 0 refused; ...` -> (translated, refused).
pub fn parse_warm_end(line: &str) -> Option<(u64, u64)> {
    let t = line.trim().strip_prefix("warm")?.trim_start();
    let (a, rest) = t.split_once(" translated, ")?;
    let (b, _) = rest.split_once(" refused")?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// `scarlett precompile-graphics` progress: `   40 s  500 records: 480 made, ...` -> 500.
pub fn parse_graphics(line: &str) -> Option<u64> {
    let t = line.trim();
    let (head, _) = t.split_once(" records:")?;
    if t.starts_with("precompile-graphics") {
        return None;
    }
    head.rsplit(' ').next()?.parse().ok()
}

/// `scarlett precompile-graphics`'s summary: `precompile-graphics  800 records: ...` -> 800.
pub fn parse_graphics_end(line: &str) -> Option<u64> {
    let t = line.trim().strip_prefix("precompile-graphics")?.trim_start();
    t.split_once(" records:")?.0.trim().parse().ok()
}

/// Frame rate from a log line: `12.5 fps`, `fps: 12.5` or `fps=12.5`. None without a rate.
pub fn parse_fps(line: &str) -> Option<f32> {
    let t = line.to_ascii_lowercase();
    let i = t.find("fps")?;
    let after = &t[i + 3..];
    if after.starts_with([':', '=']) {
        let n: String = after[1..].trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        return n.parse().ok();
    }
    let before = t[..i].trim_end();
    let n: String = before.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
    n.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(v: &[(&'static str, String)], k: &str) -> Option<String> {
        v.iter().find(|(n, _)| *n == k).map(|(_, x)| x.clone())
    }

    #[test]
    fn default_is_world_with_series_s() {
        let c = Config::default();
        assert!(is_world(&c));
        assert!(c.console_s && !c.raytracing && c.fallback_light && !c.debug_view);
    }

    #[test]
    fn keyboard_prompts_follow_the_hint_setting() {
        assert!(keyboard_prompts("always", 1));
        assert!(keyboard_prompts("auto", 0));
        assert!(!keyboard_prompts("auto", 1));
        assert!(!keyboard_prompts("off", 0));
    }

    #[test]
    fn play_args_follow_the_options() {
        let g = PathBuf::from("D:/game");
        let mut c = Config::default();
        c.console_s = false;
        let a = world_args(&c, &g, None);
        assert_eq!(a[0], "play");
        assert!(a[1].ends_with(crate::GAME_EXE));
        // Every picture setting is passed, at its default too.
        assert_eq!(&a[2..], ["--res", "1440", "--dlss", "off", "--fps", "1000", "--fg-type", "auto"]);
        c.console_s = true;
        assert_eq!(&world_args(&c, &g, None)[2..], ["--series-s", "--res", "1440", "--dlss", "off", "--fps", "1000", "--fg-type", "auto"]);
        // FSR 3 frame generation needs DLSS upscaling on.
        let t = Tuning { fg_type: "fsr".into(), ..Tuning::default() };
        assert_eq!(&play_args(&g, true, Some(2), &t)[2..], ["--series-s", "--res", "1440", "--dlss", "quality", "--fps", "1000", "--framegen", "2", "--fg-type", "fsr"]);
        // The upscaling, the picture and the frame cap of Settings, Features.
        c.tuning = Tuning { upscaler: "dlss".into(), quality: "balanced".into(), frame_cap: 60, res: "4k".into(), fg_type: "dlss".into(), ..Tuning::default() };
        assert_eq!(&world_args(&c, &g, Some(4))[2..], ["--series-s", "--res", "4k", "--dlss", "balanced", "--fps", "60", "--framegen", "4", "--fg-type", "dlss"]);
        // Values the engine would refuse are not passed on.
        let bad = Tuning { res: "8k".into(), fg_type: "x".into(), frame_cap: 5000, ..Tuning::default() };
        assert_eq!(&play_args(&g, false, Some(9), &bad)[2..], ["--res", "1440", "--dlss", "quality", "--fps", "1000", "--framegen", "6", "--fg-type", "auto"]);
    }

    #[test]
    fn upscaler_and_frame_cap_become_play_options() {
        let g = PathBuf::from("D:/game");
        let with = |upscaler: &str, quality: &str| Tuning { upscaler: upscaler.into(), quality: quality.into(), ..Tuning::default() };
        let dlss_of = |a: &[String]| a[a.iter().position(|x| x == "--dlss").unwrap() + 1].clone();
        // Only the DLSS choice turns DLSS on; the title upscales for every other one.
        for u in ["", "title", "stretch", "fsr"] {
            assert_eq!(dlss_mode_for(&with(u, "performance"), false, false), "off", "{u}");
            assert_eq!(dlss_mode_for(&with(u, "performance"), true, false), "quality", "{u}");
            assert_eq!(dlss_mode_for(&with(u, "native"), false, true), "off", "{u}");
        }
        for (q, mode) in [("native", "dlaa"), ("quality", "quality"), ("balanced", "balanced"), ("performance", "performance"), ("ultra", "ultraperformance"), ("?", "quality")] {
            assert_eq!(dlss_mode_for(&with("dlss", q), false, false), mode);
            // The Series S profile has no DLAA: Native is Quality there, the rest is the same.
            assert_eq!(dlss_mode_for(&with("dlss", q), false, true), if q == "native" { "quality" } else { mode });
        }
        assert_eq!(dlss_mode_for(&with("dlss", "native"), false, true), "quality");
        assert_eq!(dlss_mode_for(&with("dlss", "native"), false, false), "dlaa");
        assert_eq!(dlss_of(&play_args(&g, true, None, &with("dlss", "native"))), "quality");
        assert_eq!(dlss_of(&play_args(&g, false, None, &with("dlss", "native"))), "dlaa");
        // Every quality the page offers maps to a mode.
        assert!(crate::tuning::QUALITIES.iter().all(|q| dlss_mode_for(&with("dlss", q), false, false) != "off"));
        assert!(crate::tuning::UPSCALING.iter().all(|(u, q)| u.is_empty() || dlss_mode_for(&with(u, q), false, false) != "off"));
        // FSR 3 frame generation does not run on DLAA's native scene. DLSS's own does.
        let of = |fg_type: &str, quality: &str| Tuning { fg_type: fg_type.into(), ..with("dlss", quality) };
        assert_eq!(dlss_mode_for(&of("fsr", "native"), true, false), "quality");
        assert_eq!(dlss_mode_for(&of("dlss", "native"), true, false), "dlaa");
        assert_eq!(dlss_mode_for(&of("auto", "native"), true, false), "dlaa");
        assert_eq!(dlss_mode_for(&of("fsr", "ultra"), true, false), "ultraperformance");
        // FSR 4 upscales by itself: DLSS stays as chosen, off too.
        assert_eq!(dlss_mode_for(&Tuning { fg_type: "fsr4".into(), ..Tuning::default() }, true, false), "off");
        let t = Tuning { frame_cap: 30, ..with("dlss", "performance") };
        assert_eq!(&play_args(&g, true, None, &t)[2..], ["--series-s", "--res", "1440", "--dlss", "performance", "--fps", "30", "--fg-type", "auto"]);
        // No cap is said too, so a cap the F1 menu saved before cannot come back.
        let a = play_args(&g, true, None, &Tuning::default());
        assert_eq!(a[a.iter().position(|x| x == "--fps").unwrap() + 1], "1000");
    }

    #[test]
    fn switches_play_would_clear_go_on_the_command_line() {
        let env = vec![
            ("SCARLETT_GAME_DIR", "D:/game".to_string()),
            ("SCARLETT_LOG", "warn".to_string()),
            ("SCARLETT_BVH_BUILDER", "1".to_string()),
            ("SCARLETT_NATIVE_MOUSE", "0".to_string()),
            ("SCARLETT_MOUSE_STICK", "0".to_string()),
            ("XCL_WINDOW_MODE", "borderless".to_string()),
        ];
        assert_eq!(set_args(&env), ["--set", "SCARLETT_BVH_BUILDER=1", "--set", "SCARLETT_MOUSE_STICK=0"]);
        let (g, c) = (Path::new("D:/game"), Path::new("F:/c"));
        assert!(set_args(&crate::presets::stable_env(g, c)).is_empty());
        let t = Tuning { ray_tracing: true, overlay: true, gpu: "1".into(), ..Tuning::default() };
        assert_eq!(set_args(&t.env(false)), ["--set", "SCARLETT_BVH_BUILDER=1", "--set", "SCARLETT_PANEL=1"]);
    }

    /// [`KEPT`] is the engine's list: every name `play` keeps, and no other.
    #[test]
    fn kept_matches_the_engine() {
        let play = Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine/apps/scarlett/src/play.rs");
        let Ok(text) = std::fs::read_to_string(play) else { return }; // built outside the repository
        let list = text.split_once("const KEPT: &[&str] = &[").expect("the engine's KEPT list").1.split_once("];").unwrap().0;
        let theirs: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
        assert_eq!(theirs, KEPT);
    }

    #[test]
    fn cache_path_is_pure_and_the_old_cache_moves_only_when_asked() {
        let d = std::env::temp_dir().join(format!("sp-cache-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let old = d.join(concat!("vic", "tory"));
        std::fs::create_dir_all(&old).unwrap();
        let text = d.display().to_string();
        // The getter touches nothing, whatever the text is.
        assert_eq!(scarlett_cache(&format!("  {text} ")), d.join("scarlett"));
        assert!(old.is_dir() && !d.join("scarlett").exists());
        // A folder of that name that is not a shader cache stays.
        assert!(!migrate_cache(&text));
        assert!(old.is_dir() && !d.join("scarlett").exists());
        // An empty or relative cache folder never moves anything.
        assert!(!migrate_cache("") && !migrate_cache("   ") && !migrate_cache("relative"));
        std::fs::create_dir_all(old.join("shaders")).unwrap();
        assert!(migrate_cache(&text));
        assert!(!old.exists() && d.join("scarlett").join("shaders").is_dir());
        // Done once: nothing is left to move.
        assert!(!migrate_cache(&text));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn engine_progress_line() {
        let l = "8000 shaders in the cache, file 29 of 4283 (0 %, 51 % of bytes), 22 s";
        assert_eq!(parse_shaders_at(l), Some(ShadersAt { shaders: 8000, file: 29, files: 4283, files_pct: 0, bytes_pct: 51 }));
        // The older parsers still read the count from it, and nothing else.
        assert_eq!(parse_shaders(l), Some(8000));
        assert_eq!((parse_shaders_failed(l), parse_shaders_on(l), parse_shaders_stuck(l)), (None, None, None));
        // The engine's own test lines.
        let l = "25000 shaders in the cache, file 812 of 2410 (33 %, 41 % of bytes), 173 s";
        assert_eq!(parse_shaders_at(l), Some(ShadersAt { shaders: 25000, file: 812, files: 2410, files_pct: 33, bytes_pct: 41 }));
        let l = "  1000 shaders in the cache, file 1 of 1 (100 %, 0 % of bytes), 0 s\r";
        assert_eq!(parse_shaders_at(l), Some(ShadersAt { shaders: 1000, file: 1, files: 1, files_pct: 100, bytes_pct: 0 }));
        // A share above 100 is held to 100.
        assert_eq!(parse_shaders_at("1 shaders in the cache, file 3 of 2 (150 %, 101 % of bytes), 1 s").map(|a| (a.files_pct, a.bytes_pct)), Some((100, 100)));
        // Older engines' lines, the summary and anything else are not this line.
        for l in [
            "4000 shaders in the cache, 37 s",
            "26084 shaders in the cache, 3 do not translate, 171 s",
            "12 shaders in the cache, 709 s (reading D:/game/x.rpf)",
            "x shaders in the cache, file 29 of 4283 (0 %, 51 % of bytes), 22 s",
            "8000 shaders in the cache, file 29 of many (0 %, 51 % of bytes), 22 s",
            "8000 shaders in the cache, file 29 of 4283 (0 %, half of bytes), 22 s",
            "8000 shaders in the cache, file 29 of 4283",
            "",
        ] {
            assert_eq!(parse_shaders_at(l), None, "{l}");
        }
    }

    #[test]
    fn world_env_mapping() {
        let g = PathBuf::from("D:/game");
        let mut c = Config::default();
        let e = world_env(&c, &g, "E:/ScarlettCache");
        assert_eq!(get(&e, "SCARLETT_CACHE_DIR").map(PathBuf::from), Some(PathBuf::from("E:/ScarlettCache").join("scarlett")));
        assert!(get(&e, "SCARLETT_HOME").is_some());
        // The engine's own setup is left alone.
        for k in ["SCARLETT_RELAY", "SCARLETT_PIPELINE_WAIT_MS", "SCARLETT_PRECOMPILED_GRAPHICS", "SCARLETT_BVH_BUILDER"] {
            assert!(get(&e, k).is_none(), "{k}");
        }
        c.raytracing = true;
        assert_eq!(get(&world_env(&c, &g, "E:/c"), "SCARLETT_BVH_BUILDER").as_deref(), Some("1"));
    }

    #[test]
    fn build_commands() {
        let g = PathBuf::from("D:/game");
        assert_eq!(warm_args(&g, 0), ["warm", "D:/game", "--jobs", "1"]);
        let a = graphics_args(&g, 4, 2000, 1000);
        assert_eq!(a[0], "precompile-graphics");
        assert!(a[1].ends_with("shaders.rpf"));
        assert_eq!(&a[2..], ["--jobs", "4", "--skip", "2000", "--limit", "1000"]);
    }

    #[test]
    fn split_build_commands_and_output() {
        let g = PathBuf::from("D:/game");
        assert_eq!(shaders_args(&g, 0), ["shaders", "D:/game", "--jobs", "1"]);
        assert_eq!(warm_book_args(6), ["warm", "--jobs", "6"]);
        assert_eq!(parse_shaders("4000 shaders in the cache, 37 s"), Some(4000));
        let end = "26084 shaders in the cache, 3 do not translate, 171 s";
        assert_eq!(parse_shaders(end), Some(26084));
        assert_eq!(parse_shaders_failed(end), Some(3));
        assert_eq!(parse_shaders_failed("4000 shaders in the cache, 37 s"), None);
        // #550: the line names what the run is on while nothing finishes, and the watchdog's.
        let quiet = "12 shaders in the cache, 709 s (reading D:/my s (copy)/x.rpf)";
        assert_eq!(parse_shaders(quiet), Some(12));
        assert_eq!(parse_shaders_failed(quiet), None);
        assert_eq!(parse_shaders_on(quiet), Some("reading D:/my s (copy)/x.rpf"));
        assert_eq!(parse_shaders_on("4000 shaders in the cache, 37 s"), None);
        assert_eq!(parse_shaders_on(end), None);
        let stuck = "stuck on translating #0123456789abcdef in D:/game/x.rpf@0x20: no shader finished for 120 s; stopped so the game can start (the rest translate when first used)";
        assert_eq!(parse_shaders_stuck(stuck), Some("translating #0123456789abcdef in D:/game/x.rpf@0x20"));
        assert_eq!(parse_shaders_stuck(quiet), None);
        let passed = "25782 shaders in the cache, 5 do not translate, 198 passed over, 171 s";
        assert_eq!((parse_shaders(passed), parse_shaders_failed(passed)), (Some(25782), Some(5)));
        // v0.4.8 on an empty or unreadable folder: exit 0 with 0, or 29 shaders.
        assert!(too_few_shaders(0) && too_few_shaders(29));
        assert!(!too_few_shaders(26_084) && !too_few_shaders(20_000));
        assert_eq!(parse_warm_plan("120 pipelines known, 20 made before (ab12), 0 bad; 100 to make, 8 processes"), Some(100));
        assert_eq!(parse_warm_made("1000 of 5200, 40 s"), Some(1000));
        assert_eq!(parse_warm_made("pipeline 7 0123abcd: compiler ended of itself s"), None);
        assert_eq!(parse_warm_made("100 made in 12 s (0 have no host pipeline, 0 ended their process); ms each: median 1.0"), None);
        // The pipeline library's lines (the engine's warm.rs), and `preload`'s command.
        assert_eq!(parse_library_made("250 of 5200 in the library, 40 s"), Some((250, 5200)));
        assert_eq!(parse_library_made("1000 of 5200, 40 s"), None);
        assert_eq!(parse_library_made("x of 5200 in the library, 40 s"), None);
        assert_eq!(preload_args(&g, 0), ["preload", "D:/game", "--jobs", "1"]);
        assert_eq!(parse_prepare_progress("prepare progress library 1000 5200"), Some((1000, 5200)));
        assert_eq!(parse_prepare_progress("prepare step 2/3 library"), None);
    }

    #[test]
    fn jobs_are_bounded_by_cpu_and_ram() {
        assert_eq!(jobs(12, None, 1024), 11);
        assert_eq!(jobs(12, Some(2048 + 3 * 1536), 1536), 3);
        assert_eq!(jobs(12, Some(100), 1536), 1);
        assert_eq!(jobs(1, Some(64_000), 1024), 1);
    }

    #[test]
    fn parses_build_output() {
        assert_eq!(parse_warm("   123 s  4000 shaders"), Some(4000));
        assert_eq!(parse_warm("warm         25889 translated, 0 refused; 9000 compute pipelines, 0 refused; 171 s"), None);
        assert_eq!(parse_warm_end("warm         25889 translated, 3 refused; 9000 compute pipelines, 0 refused; 171 s"), Some((25889, 3)));
        assert_eq!(parse_graphics("    40 s  500 records: 480 made, 0 failed, 20 duplicates, 0 unmapped, 0 undecoded"), Some(500));
        let end = "precompile-graphics  471 records: 460 pipelines made, 1 failed, 0 left out, 10 duplicates, 0 with a shader not in the archive, 0 undecoded; 30 s";
        assert_eq!(parse_graphics(end), None);
        assert_eq!(parse_graphics_end(end), Some(471));
    }

    #[test]
    fn fps_parsing() {
        assert_eq!(parse_fps("D3D12.X: 600 frames presented, 27.2 fps over the last 300"), Some(27.2));
        assert_eq!(parse_fps("fps: 12.5"), Some(12.5));
        assert_eq!(parse_fps("nothing"), None);
    }
}
