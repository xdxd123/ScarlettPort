//! ScarlettPort launcher: native Rust (eframe/egui), fixed-size frameless window.
//! No network access except opening the project links in the browser.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod cli;
mod display;
mod pages;
mod perf;
mod presets;
mod tuning;
mod framegen;
mod verify;
mod engine;
mod flow;
mod game;
mod runtime;
mod discord;
mod report;
mod saves;
mod ps5save;
mod update;
mod controller;
mod prep;
mod firstrun;
mod shaderbuild;
mod idlefill;
mod tree;
mod theme;
mod view;

use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::Instant,
};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/ZigZagBoi1/ScarlettPort";
pub const PAYPAL_URL: &str = "https://www.paypal.me/SalwanStudios";
pub const KOFI_URL: &str = "https://ko-fi.com/ziggymar";
pub const PLAYABLE_PERCENT: f32 = 50.;
/// The status line from Play until the first frame rate line of the game.
const STARTING: &str = "Starting the game. Loading takes 1 to 2 minutes.";
const MAKING_SHADERS: &str = "Making shaders before the first start. This can take a while.";
const MAX_LOG: usize = 3000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Play,
    News,
    Setup,
    Logs,
    Links,
    Settings,
    Saves,
    Verify,
    /// The first-run wizard: game folder, verify, shaders, preset, Play.
    Welcome,
}

pub const BUNDLED: &str = "bundled";
pub const LOCAL: &str = "local";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Play,
    Precompile,
    Pipelines,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Info,
    Out,
    Error,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub game_path: String,
    #[serde(default)]
    pub auto_menu: bool,
    /// Where the DXIL cache lives (`<cache>\dxil`); empty until first run picks the default.
    #[serde(default)]
    pub cache_dir: String,
    /// Runtime hash the shader cache was built for; a different runtime makes it stale.
    #[serde(default)]
    pub shaders_hash: String,
    /// Size of the pipeline journal when the world pipelines were last built.
    #[serde(default)]
    pub world_len: u64,
    /// Window mode, resolution, frame rate cap, vsync and monitor (passed to the runtime).
    #[serde(default)]
    pub display: display::DisplayCfg,
    /// "classic" (XCL) or "world" (the 3D-world engine).
    #[serde(default = "default_engine")]
    pub engine: String,
    /// World engine: Series S console profile instead of Series X.
    #[serde(default)]
    pub console_s: bool,
    #[serde(default)]
    pub raytracing: bool,
    #[serde(default = "yes")]
    pub fallback_light: bool,
    #[serde(default)]
    pub debug_view: bool,
    /// World engine bundle hash the shaders were built for.
    #[serde(default)]
    pub world_shaders_hash: String,
    /// Set once the engine default moved to World (older settings files said Classic by default).
    #[serde(default)]
    pub engine_v2: bool,
    /// Shader build: stop a step that shows no progress for `slow_secs` and leave its shaders
    /// to compile on demand in game.
    #[serde(default = "yes")]
    pub skip_slow: bool,
    #[serde(default = "default_slow_secs")]
    pub slow_secs: u64,
    /// Discord Rich Presence (needs Discord running and the project's application ID).
    #[serde(default = "yes")]
    pub discord: bool,
    /// Check GitHub Releases for a newer launcher at start.
    #[serde(default = "yes")]
    pub auto_update: bool,
    /// Minimize the launcher while the game runs and bring it back when the game ends.
    #[serde(default = "yes")]
    pub minimize_on_play: bool,
    /// Play preset: "stable", "experimental" or "custom" (`presets`).
    #[serde(default = "default_preset")]
    pub preset: String,
    /// "bundled" (the runtime folder beside the launcher) or "local" (a scarlett.exe the user
    /// picked, e.g. their own newest build). Updates never touch a local build.
    #[serde(default = "default_runtime")]
    pub runtime_mode: String,
    #[serde(default)]
    pub local_exe: String,
    /// The local build's cache folder (SCARLETT_CACHE_DIR as is); empty: `<cache>\local`.
    #[serde(default)]
    pub local_cache: String,
    /// Shader build hash for the local build (kept apart from the bundled one's).
    #[serde(default)]
    pub local_shaders_hash: String,
    /// Settings, Features (`tuning`).
    #[serde(default)]
    pub tuning: tuning::Tuning,
    /// The first-run wizard was finished or skipped.
    #[serde(default)]
    pub wizard_done: bool,
    /// The name shown as the console player (empty: the engine's default).
    #[serde(default)]
    pub player_name: String,
    /// The first-run step last shown, so reopening mid-setup returns to it (None: a settings
    /// file from before the wizard remembered its step).
    #[serde(default)]
    pub wizard_step: Option<usize>,
    /// World engine: once the cache is prepared, make the rest of the title's pipelines while
    /// the launcher is open and nothing runs (`idlefill`).
    #[serde(default = "yes")]
    pub idle_fill: bool,
    /// The idle fill also on battery (off: only on AC power, or where that is not known).
    #[serde(default)]
    pub idle_fill_on_battery: bool,
}

fn default_preset() -> String {
    presets::STABLE.to_string()
}

fn default_runtime() -> String {
    BUNDLED.to_string()
}

fn default_engine() -> String {
    engine::WORLD.to_string()
}

fn default_slow_secs() -> u64 {
    60
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            game_path: String::new(),
            auto_menu: false,
            cache_dir: String::new(),
            shaders_hash: String::new(),
            world_len: 0,
            display: display::DisplayCfg::default(),
            engine: default_engine(),
            console_s: true,
            raytracing: false,
            fallback_light: true,
            debug_view: false,
            world_shaders_hash: String::new(),
            engine_v2: true,
            skip_slow: true,
            slow_secs: default_slow_secs(),
            discord: true,
            auto_update: true,
            minimize_on_play: true,
            preset: default_preset(),
            runtime_mode: default_runtime(),
            local_exe: String::new(),
            local_cache: String::new(),
            local_shaders_hash: String::new(),
            tuning: tuning::Tuning::default(),
            wizard_done: false,
            player_name: String::new(),
            wizard_step: None,
            idle_fill: true,
            idle_fill_on_battery: false,
        }
    }
}

/// The first-run step to reopen at: the saved one, but never past the game folder while none
/// is set.
pub fn resume_step(saved: Option<usize>, game_ok: bool) -> usize {
    let s = saved.unwrap_or(0).min(4);
    if game_ok { s } else { s.min(1) }
}

pub enum Message {
    Log(String, LogKind),
    Fps(f32),
    Shader { done: u64, total: u64, secs: u64 },
    Pipelines(u32),
    World { done: u64, left: u64 },
    /// A run ended: its kind, exit code, and whether the user asked for the stop.
    Ended(RunKind, Option<i32>, bool),
    /// The engines found beside the launcher.
    RuntimeReady(Result<runtime::Found, String>),
    /// Shader build progress and its end (a summary, or why it did not finish).
    Build(shaderbuild::Progress),
    BuildEnded(Result<String, String>),
    UpdateFound(Result<Option<update::Release>, String>),
    UpdateProgress(u64, u64),
    UpdateDone(Result<String, String>),
    Picked(Option<PathBuf>),
    PickedExe(Option<PathBuf>),
    PickedCache(Option<PathBuf>),
    /// A readable PS5 save file to bring over (Saves page).
    PickedPs5Save(Option<PathBuf>),
    /// The local build's hash and description.
    Local(Option<String>, String),
    /// The verify result, and the folder generation it was started for (`verify_gen`).
    Verified(u64, verify::Report),
    /// The save list, and true when the launcher read it from the folders itself.
    Saves(Result<Vec<cli::Slot>, String>, bool),
    Backups(String, Result<Vec<cli::Backup>, String>),
    SavesDone(Result<String, String>),
    Crashes(Result<Vec<String>, String>),
    /// The automatic game folder search found one, and its end (true: it ran to the end).
    GameFound(PathBuf),
    SearchEnded(bool),
    /// An engine's translator fingerprint (true: the local build's).
    Translator(bool, Option<String>),
    /// The idle fill's progress and end.
    Fill(idlefill::Event),
    /// Whether an engine (its path and hash) has `prepare --rest`.
    RestHelp(PathBuf, Option<String>, bool),
}

pub struct Launcher {
    pub page: Page,
    pub page_at: Instant,
    /// The lowest point the page drew this frame (pages taller than the window scroll).
    pub page_bottom: f32,
    pub started: Instant,
    pub config: Config,
    pub runtime_dir: Option<PathBuf>,
    pub runtime_note: String,
    /// Set when the ScarlettPort runtime (scarlett.exe) is in the runtime folder.
    pub world_dir: Option<PathBuf>,
    pub world_hash: Option<String>,
    /// The running (or last) shader build's progress.
    pub build: Option<shaderbuild::Progress>,
    /// The header picture from the selected game folder, and the folder it was loaded for.
    pub header: Option<egui::TextureHandle>,
    pub header_for: Option<String>,
    pub presence: discord::Presence,
    pub presence_last: Option<discord::Activity>,
    pub run_started: u64,
    pub gpu_name: String,
    pub update: Option<update::Release>,
    pub update_note: String,
    pub update_busy: bool,
    /// Restart into the update as soon as it is downloaded ("Update now").
    pub restart_after_update: bool,
    pub report_note: String,
    /// Scroll offset of the Settings, Game tab and the height of its content.
    pub game_scroll: f32,
    pub game_content: f32,
    pub game_ok: bool,
    pub game_checks: Vec<game::FileCheck>,
    pub runtime_hash: Option<String>,
    pub eta: flow::Eta,
    pub eta_secs: Option<u64>,
    pub world_progress: Option<(u64, u64)>,
    pub cache_free: Option<(Instant, Option<u64>)>,
    pub journal: Option<(Instant, Option<u64>)>,
    pub game_edit: String,
    pub folder_note: (String, bool),
    pub folder_busy: bool,
    pub settings_tab: usize,
    pub monitors: Vec<display::Monitor>,
    /// The open dropdown on the Display tab (0 resolution, 1 monitor) and its scroll offset.
    pub dd: Option<u8>,
    pub dd_scroll: usize,
    pub running: Option<RunKind>,
    pub stop: Option<Arc<AtomicBool>>,
    pub logs: Vec<(String, LogKind)>,
    pub fps: Option<f32>,
    pub shader: Option<(u64, u64, u64)>,
    pub pipelines: Option<u32>,
    pub status: String,
    pub confirm_precompile: bool,
    pub copied_at: Option<Instant>,
    pub tx: Sender<Message>,
    pub rx: Receiver<Message>,
    pub mark: egui::TextureHandle,
    pub art: egui::TextureHandle,
    pub shot: Option<(String, u32)>,
    /// Result line of the last save backup (Settings, Game).
    pub save_note: String,
    /// When the current Play run started (a crash report newer than this belongs to it).
    pub play_since: Option<std::time::SystemTime>,
    /// The crash report written by the last Play run, if it crashed.
    pub crash_report: Option<PathBuf>,
    /// The launcher minimized itself for the running game (restored when it ends).
    pub minimized_for_game: bool,
    /// The last Play run ended with an error: offer to send a report.
    pub crash_prompt: bool,
    /// A plain reason the last Play run stopped (missing or damaged game files), if known.
    pub stop_reason: Option<String>,
    pub local_hash: Option<String>,
    pub local_desc: String,
    pub verify: Option<verify::Report>,
    pub verify_busy: bool,
    pub saves: Option<Result<Vec<cli::Slot>, String>>,
    pub backups: Option<(String, Result<Vec<cli::Backup>, String>)>,
    pub saves_busy: bool,
    pub saves_msg: String,
    pub crashes: Option<Result<Vec<String>, String>>,
    pub crashes_busy: bool,
    pub log_filter: String,
    /// The last run's log tail (from its file) when nothing ran in this session.
    pub last_log: Vec<String>,
    pub run_log: Option<(PathBuf, perf::RunLog)>,
    /// Seconds of the UTC day when the current Play run started (for "time to world").
    pub run_tod: Option<f64>,
    pub perf: Option<perf::Perf>,
    pub wizard_step: usize,
    /// Features as they were when the running game started ("restart needed").
    pub tuning_at_start: Option<tuning::Tuning>,
    pub report_copied: Option<Instant>,
    pub shot_wait: u32,
    /// The GPU driver version (part of the preparation stamp).
    pub driver: String,
    /// Play asked for the one-time preparation first: start the game when it ends.
    pub play_after_build: bool,
    /// "Skip this time": the preparation was stopped to play now; the next Play prepares again.
    pub prep_skip: bool,
    /// Translator fingerprints of the bundled and the local engine (None: not reported).
    pub world_translator: Option<String>,
    pub local_translator: Option<String>,
    /// The automatic game folder search: its stop flag while it runs, what it found, how it ended.
    pub search: Option<Arc<AtomicBool>>,
    pub search_started: Option<Instant>,
    pub found_games: Vec<PathBuf>,
    pub search_end: Option<bool>,
    /// What the Setup step placed or checked, one line each (ok, text).
    pub setup_notes: Vec<(bool, String)>,
    /// Pause in the preparation: the engine process is suspended while set.
    pub pause: Arc<AtomicBool>,
    pub name_edit: String,
    /// The idle fill while it runs, its progress (done, total), since when it could run (the
    /// settle time), when it was last looked at, a key whose fill failed in this session, and
    /// whether the selected engine (path, hash) has `prepare --rest` (None: being asked).
    pub fill: Option<idlefill::Handle>,
    pub fill_progress: Option<(u64, u64)>,
    pub fill_since: Option<Instant>,
    pub fill_checked: Instant,
    pub fill_failed: Option<idlefill::Key>,
    pub rest_help: Option<(PathBuf, Option<String>, Option<bool>)>,
    pub fill_note: Option<String>,
    /// The save list came from the save folders: this runtime has no `saves` command.
    pub saves_native: bool,
    /// Counts game folder changes, so a verify result for an earlier folder is dropped.
    pub verify_gen: u64,
    /// Closing was asked for while something runs (the question is shown), and its answer.
    pub confirm_close: bool,
    pub close_confirmed: bool,
}

pub fn config_path() -> PathBuf {
    runtime::data_dir().join("launcher.json")
}

/// The settings file, or the defaults. A file that does not parse is kept as
/// `launcher.json.bad` (the next save would otherwise overwrite it) and the defaults are used.
pub fn load_config(path: &std::path::Path) -> Config {
    let Ok(bytes) = std::fs::read(path) else { return Config::default() };
    match serde_json::from_slice(&bytes) {
        Ok(c) => c,
        Err(_) => {
            let mut bad = path.with_extension("json.bad");
            if bad.exists() {
                // An earlier broken file is kept too.
                bad = path.with_extension(format!("json.bad-{}", saves::now_stamp()));
            }
            let _ = std::fs::rename(path, bad);
            Config::default()
        }
    }
}

pub fn valid_game(dir: &std::path::Path) -> bool {
    dir.join(GAME_EXE).is_file()
}

/// Walks up from a picked folder so choosing a subfolder still finds the game folder.
pub fn normalize(dir: &std::path::Path) -> Option<PathBuf> {
    let mut d = dir.to_path_buf();
    for _ in 0..4 {
        if valid_game(&d) {
            return Some(d);
        }
        if !d.pop() {
            break;
        }
    }
    None
}

/// Writes `bytes` to a file beside `path`, flushes it to the disk, then renames it over `path`,
/// so a cut write never leaves a part of the settings file (as `tuning` does for scarlett.toml).
fn write_atomically(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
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

/// The World engine's save folders under its data root: `saves` and `storage` of every title
/// folder, named `<title>-saves` and `<title>-storage` inside a backup.
pub fn world_save_sources(data_root: &std::path::Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(data_root) else { return out };
    let mut titles: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    titles.sort();
    for t in titles {
        let id = t.file_name().unwrap_or_default().to_string_lossy().into_owned();
        for part in ["saves", "storage"] {
            let dir = t.join(part);
            if dir.is_dir() {
                out.push((format!("{id}-{part}"), dir));
            }
        }
    }
    out
}

/// The save list read from the World data folders (title, `saves`, user, config, container),
/// for a runtime without a `saves` command: one entry per title.
pub fn slots_from_folders(data_root: &std::path::Path) -> Vec<cli::Slot> {
    fn dirs(p: &std::path::Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        v.sort();
        v
    }
    fn name(p: &std::path::Path) -> String {
        p.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
    let mut out = Vec::new();
    for title in dirs(data_root) {
        let mut users = Vec::new();
        for user in dirs(&title.join("saves")) {
            let mut containers = Vec::new();
            for config in dirs(&user) {
                for c in dirs(&config) {
                    containers.push(cli::Container { name: name(&c), state: "on disk".into(), backups: 0 });
                }
            }
            users.push(cli::User { id: name(&user), who: String::new(), containers });
        }
        if !users.is_empty() {
            out.push(cli::Slot { title: name(&title), name: name(&title), users });
        }
    }
    out
}

/// The settings the game's F1 menu saved (`scarlett-settings.txt` in the engine's home): each
/// `NAME=VALUE` line, the last one of a name wins, and an empty value is a saved choice too.
pub fn parse_f1_settings(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim().to_string(), v.trim().to_string());
        out.retain(|(n, _)| *n != k);
        out.push((k, v));
    }
    out
}

fn f1_settings() -> Vec<(String, String)> {
    parse_f1_settings(&std::fs::read_to_string(runtime::data_dir().join("scarlett-settings.txt")).unwrap_or_default())
}

/// Switches the F1 menu still has a line for (ray tracing, the stats panel): the launcher's
/// value is only a default for them, so it is not passed when the F1 file holds a choice. The
/// picture settings are not among them: the launcher owns those (`tuning::LAUNCHER_SETTINGS`).
const F1_OWNED: [&str; 2] = ["SCARLETT_BVH_BUILDER", "SCARLETT_PANEL"];

/// The launcher's switches that are left to the F1 menu's saved choice.
pub fn f1_decides(env: &[(&'static str, String)], f1: &[(String, String)]) -> Vec<&'static str> {
    env.iter().map(|(k, _)| *k).filter(|k| F1_OWNED.contains(k) && f1.iter().any(|(n, _)| n.as_str() == *k)).collect()
}

/// Hides the value of the player name switch in log text (logs of earlier versions hold it).
pub fn redact_name_switch(text: &str) -> String {
    let key = format!("{}=", firstrun::NAME_SWITCH);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(&key) {
        out.push_str(&rest[..at + key.len()]);
        out.push_str("<player>");
        let value = &rest[at + key.len()..];
        // The value ends at the next argument or switch, or at the end of the line.
        let end = ["\n", "\r", " --", " SCARLETT_", " XCL_"].iter().filter_map(|m| value.find(m)).min().unwrap_or(value.len());
        rest = &value[end..];
    }
    out.push_str(rest);
    out
}

/// A path as text, without the extended-length prefix `canonicalize` adds on Windows.
fn plain_path(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

/// Beside the preparation stamp: the stamp's text, then one `switches=` line per switch set the
/// cache was prepared with (ray tracing on or off changes what the engine translates).
const PREPARED_SWITCHES: &str = "prepared-switches.txt";

/// The switch sets recorded for exactly `stamp`; None when there is no record for it.
fn prepared_switch_lines(cache: &std::path::Path, stamp: &prep::Stamp) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(cache.join(PREPARED_SWITCHES)).ok()?.replace("\r\n", "\n");
    let rest = text.strip_prefix(&stamp.to_text())?;
    Some(rest.lines().filter_map(|l| l.strip_prefix("switches=")).map(|l| l.trim().to_string()).collect())
}

/// True when a cache whose stamp matches was also prepared with the switch set `now`. A cache
/// with no record (prepared by an earlier launcher) counts for the default set only.
pub fn switches_prepared(recorded: Option<&[String]>, now: &str) -> bool {
    match recorded {
        Some(lines) => lines.iter().any(|l| l == now),
        None => now.is_empty(),
    }
}

/// The switches the engine keys its shader translations on, as the run will have them: the F1
/// menu's saved choice, else the launcher's value. Unset ones are left out.
pub fn key_switch_text(env: &[(&'static str, String)], f1: &[(String, String)]) -> String {
    let mut out = Vec::new();
    for k in ["SCARLETT_BVH_BUILDER", "SCARLETT_EARLY_DEPTH"] {
        let v = match f1.iter().find(|(n, _)| n.as_str() == k) {
            Some((_, v)) => v.clone(),
            None => env.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_default(),
        };
        if !v.is_empty() {
            out.push(format!("{k}={v}"));
        }
    }
    out.join(" ")
}

/// Makes sure only one launcher runs: false when another one holds the mutex (its window is
/// brought to the front). The mutex is held until this process ends.
#[cfg(windows)]
fn single_instance() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attributes: *const core::ffi::c_void, initial_owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> isize;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (name, title) = (wide("Local\\ScarlettPort-launcher"), wide("ScarlettPort"));
    // SAFETY: NUL-terminated names; the mutex handle is kept open on purpose until the process
    // ends, and the window handle is only passed back to Windows.
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        let exists = GetLastError() == 183; // ERROR_ALREADY_EXISTS
        if h != 0 && !exists {
            return true;
        }
        if h == 0 && !exists {
            return true; // the mutex could not be made at all: do not lock the user out
        }
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd != 0 {
            ShowWindow(hwnd, 9); // SW_RESTORE: the first window is usually minimized for the game
            SetForegroundWindow(hwnd);
        }
        false
    }
}

#[cfg(not(windows))]
fn single_instance() -> bool {
    true
}

impl Launcher {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let (tx, rx) = channel();
        let mark = {
            let img = image::load_from_memory(include_bytes!("../assets/logo.png")).unwrap().to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            cc.egui_ctx.load_texture("mark", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
        };
        let art = cc.egui_ctx.load_texture("art", art::fallback(), egui::TextureOptions::LINEAR);
        let mut config = load_config(&config_path());
        if let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            // Settings moved over from the former data folder still point into it.
            for p in [&mut config.cache_dir, &mut config.local_cache] {
                *p = runtime::migrate_data_path(p, &base);
            }
        }
        if !config.engine_v2 {
            // The World engine is the default now: its shader build takes minutes, not hours.
            config.engine = engine::WORLD.to_string();
            config.console_s = true;
            config.engine_v2 = true;
        }
        let fresh_cache = config.cache_dir.trim().is_empty();
        if fresh_cache {
            config.cache_dir = game::default_cache();
        }
        let game_ok = !config.game_path.is_empty() && valid_game(std::path::Path::new(&config.game_path));
        let game_checks = if game_ok { game::verify(std::path::Path::new(&config.game_path)) } else { Vec::new() };
        let game_edit = config.game_path.clone();
        let sys = report::system();
        let l = Launcher {
            page: Page::Play,
            // in the past: the first frame is fully drawn (no fade-in), even if frames are throttled
            page_at: Instant::now() - std::time::Duration::from_secs(1),
            started: Instant::now(),
            config,
            runtime_dir: None,
            runtime_note: "Looking for the engines…".into(),
            world_dir: None,
            world_hash: None,
            build: None,
            header: None,
            header_for: None,
            presence: discord::Presence::new(),
            presence_last: None,
            run_started: 0,
            gpu_name: sys.gpu.clone(),
            driver: sys.driver.clone(),
            play_after_build: false,
            prep_skip: false,
            update: None,
            update_note: update::staged().map(|v| format!("{v} is downloaded and will be used the next time you start the launcher.")).unwrap_or_default(),
            update_busy: false,
            restart_after_update: false,
            report_note: String::new(),
            game_scroll: 0.,
            game_content: 0.,
            game_ok,
            game_checks,
            runtime_hash: None,
            eta: flow::Eta::default(),
            eta_secs: None,
            world_progress: None,
            cache_free: None,
            journal: None,
            game_edit,
            folder_note: (String::new(), true),
            folder_busy: false,
            settings_tab: 0,
            monitors: display::monitors(),
            dd: None,
            dd_scroll: 0,
            running: None,
            stop: None,
            logs: Vec::new(),
            fps: None,
            shader: None,
            pipelines: None,
            status: String::new(),
            confirm_precompile: false,
            copied_at: None,
            tx,
            rx,
            mark,
            art,
            shot: std::env::args().find_map(|a| a.strip_prefix("--screenshot=").map(|p| (p.to_string(), 0))),
            save_note: String::new(),
            play_since: None,
            crash_report: None,
            minimized_for_game: false,
            crash_prompt: false,
            stop_reason: None,
            local_hash: None,
            local_desc: String::new(),
            verify: None,
            verify_busy: false,
            saves: None,
            backups: None,
            saves_busy: false,
            saves_msg: String::new(),
            crashes: None,
            crashes_busy: false,
            log_filter: String::new(),
            last_log: perf::last_log().map(|p| perf::tail(&p, 400)).unwrap_or_default(),
            run_log: None,
            run_tod: None,
            perf: perf::last_log().map(|p| perf::parse(perf::tail(&p, 20_000).iter().map(String::as_str), None)).filter(|p| p.line().is_some()),
            wizard_step: 0,
            page_bottom: 0.,
            tuning_at_start: None,
            report_copied: None,
            shot_wait: 0,
            world_translator: None,
            local_translator: None,
            search: None,
            search_started: None,
            found_games: Vec::new(),
            search_end: None,
            setup_notes: Vec::new(),
            pause: Arc::new(AtomicBool::new(false)),
            name_edit: String::new(),
            fill: None,
            fill_progress: None,
            fill_since: None,
            fill_checked: Instant::now(),
            fill_failed: None,
            rest_help: None,
            fill_note: None,
            saves_native: false,
            verify_gen: 0,
            confirm_close: false,
            close_confirmed: false,
        };
        if fresh_cache {
            l.save();
        }
        l.unpack_runtime();
        let mut l = l;
        if l.config.auto_update && l.update_note.is_empty() {
            l.check_update();
        }
        l.name_edit = l.config.player_name.clone();
        // `--page=settings` opens Settings on its Display tab (`--tab=game|display|options|about`)
        if std::env::args().any(|a| a == "--page=settings") {
            l.page = Page::Settings;
            l.settings_tab = 1;
        }
        if let Some(t) = std::env::args().find_map(|a| a.strip_prefix("--tab=").map(str::to_string)) {
            l.settings_tab = ["game", "display", "options", "about", "runtime", "features"].iter().position(|n| *n == t).unwrap_or(l.settings_tab);
        }
        // A setup from before the wizard skips it; one left mid-way resumes where it was.
        if !l.config.wizard_done && l.game_ok && l.config.wizard_step.is_none() {
            l.config.wizard_done = true;
            l.save();
        }
        if !l.config.wizard_done {
            l.wizard_step = resume_step(l.config.wizard_step, l.game_ok);
            if !std::env::args().any(|a| a.starts_with("--page=")) {
                l.page = Page::Welcome;
            }
        }
        // `--page=<name>` opens a page (screenshots, support); `--wizard=N` a wizard step.
        if let Some(p) = std::env::args().find_map(|a| a.strip_prefix("--page=").map(str::to_string)) {
            l.page = match p.as_str() {
                "play" => Page::Play,
                "news" => Page::News,
                "setup" => Page::Setup,
                "logs" => Page::Logs,
                "links" => Page::Links,
                "saves" => Page::Saves,
                "verify" => Page::Verify,
                "welcome" => Page::Welcome,
                _ => l.page,
            };
            match l.page {
                Page::Saves => l.refresh_saves(),
                Page::Verify => l.run_verify(),
                Page::Logs => l.refresh_crashes(),
                _ => {}
            }
        }
        if let Some(n) = std::env::args().find_map(|a| a.strip_prefix("--wizard=").and_then(|n| n.parse().ok())) {
            l.page = Page::Welcome;
            l.wizard_step = n;
        }
        l.refresh_local();
        l
    }

    /// Checks GitHub Releases for a newer launcher (a background thread).
    pub fn check_update(&mut self) {
        self.update_note = "Checking for updates…".into();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Message::UpdateFound(update::check()));
        });
    }

    /// Downloads, verifies and stages the update found by check_update.
    pub fn download_update(&mut self) {
        let Some(rel) = self.update.clone() else { return };
        self.update_busy = true;
        self.update_note = "Downloading…".into();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let ptx = tx.clone();
            let r = update::download(&rel, &move |got, total| {
                let _ = ptx.send(Message::UpdateProgress(got, total));
            });
            let _ = tx.send(Message::UpdateDone(r.map(|_| rel.version.clone())));
        });
    }

    /// "Update now": downloads the update if needed, then restarts into it.
    pub fn update_now(&mut self, ctx: &egui::Context) {
        if update::staged().is_some() {
            self.restart_into_update(ctx);
        } else {
            self.restart_after_update = true;
            self.download_update();
        }
    }

    /// Starts a new launcher that waits for this one to close, swaps the staged update in
    /// (keeping this version for a rollback) and opens; then closes this one. Not while the
    /// game or a build runs.
    pub fn restart_into_update(&mut self, ctx: &egui::Context) {
        if self.running.is_some() {
            self.update_note = "The update installs when the game or the build has ended (or the next time you start the launcher).".into();
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        match Command::new(exe).arg(format!("--after={}", std::process::id())).spawn() {
            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.update_note = format!("Could not restart: {e}. The update is used the next time you start the launcher."),
        }
    }

    /// What Discord shows now: building, playing, or nothing.
    fn presence_now(&mut self) -> Option<discord::Activity> {
        if !self.config.discord {
            return None;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (details, state) = match self.running? {
            RunKind::Play => {
                let place = if self.fps.is_some() { "In game" } else { "Starting the game" };
                (place.to_string(), format!("{} engine", if self.world_selected() { "World" } else { "Classic" }))
            }
            RunKind::Precompile => ("Building shaders".to_string(), "Getting ready to play".to_string()),
            RunKind::Pipelines => ("Building pipelines".to_string(), "Getting ready to play".to_string()),
        };
        if self.run_started == 0 {
            self.run_started = now;
        }
        Some(discord::Activity { details, state, start: self.run_started, small: discord::vendor_key(&self.gpu_name) })
    }

    fn update_presence(&mut self) {
        let want = self.presence_now();
        if want.is_none() {
            self.run_started = 0;
        }
        if want != self.presence_last {
            self.presence.set(want.clone());
            self.presence_last = want;
        }
    }

    /// Gathers the hardware report and opens a prefilled GitHub issue (or copies it).
    pub fn hardware_report(&mut self, ctx: &egui::Context) {
        let sys = report::system();
        // A launcher opened after the run has no live log: the last run's log then (#170).
        let lines: Vec<String> = if self.logs.is_empty() { self.last_log.clone() } else { self.logs.iter().map(|(t, _)| t.clone()).collect() };
        let tail = lines[lines.len().saturating_sub(200)..].join("\n");
        let pairs = self.scrub_pairs();
        let folders: Vec<(&str, &str)> = pairs.iter().map(|(p, r)| (p.as_str(), *r)).collect();
        // The player name switch of older logs is hidden before the folders are replaced.
        let lines: Vec<String> = lines.iter().map(|l| redact_name_switch(l)).collect();
        let tail = redact_name_switch(&tail);
        let engine = if self.world_selected() { format!("World engine (ScarlettPort runtime), {}", self.world_hash.as_deref().map(|h| &h[..12]).unwrap_or("?")) } else { format!("Classic engine (XCL), {}", self.runtime_hash.as_deref().map(|h| &h[..12]).unwrap_or("?")) };
        let build = self.build.as_ref().map(|b| format!("\nLast shader build: {} in {}", b.name, flow::duration(b.started.elapsed().as_secs()))).unwrap_or_default();
        // Every field is scrubbed (fps lines can hold paths too), the log as well.
        let mut fields: Vec<(&str, String)> = vec![
            ("gpu", sys.gpu.clone()),
            ("driver", sys.driver.clone()),
            ("system", format!("{}; {} GB RAM; {}", sys.cpu, sys.ram_gb, sys.os)),
            ("runtime", format!("Launcher v{VERSION}; {engine}{build}; {} preset", presets::label(&self.config.preset))),
            ("fps", report::fps_summary_or(&lines, || perf::last_log().map(|p| perf::tail(&p, 200_000)).unwrap_or_default())),
        ];
        for f in &mut fields {
            f.1 = report::scrub(&f.1, &folders);
        }
        // The crash the last run left, and the newest entries of the crash list.
        let mut head = String::new();
        if let Some(r) = self.crash_report.as_ref().and_then(|r| r.file_name()) {
            head += &format!("The last run crashed: {}\n", r.to_string_lossy());
        }
        if let Some(Ok(v)) = &self.crashes {
            head += "Crashes:\n";
            v.iter().rev().take(5).for_each(|l| head += &format!("  {l}\n"));
        }
        if !head.is_empty() {
            head.push('\n');
        }
        let head = report::scrub(&head, &folders);
        let scrubbed: Vec<String> = lines[lines.len().saturating_sub(200)..].iter().map(|l| report::scrub(l, &folders)).collect();
        let full = report::scrub(&format!("{head}Last {} log lines:\n```\n{tail}\n```", tail.lines().count()), &folders);
        // As many of the newest log lines as fit the URL; the rest is never silently lost.
        let notes = report::notes_that_fit(&fields, &head, &scrubbed);
        let trimmed = !notes.contains(&format!("Last {} log lines", scrubbed.len()));
        fields.push(("notes", notes));
        let url = report::issue_url(&fields);
        ctx.open_url(egui::OpenUrl::new_tab(&url));
        if !trimmed {
            self.report_note = "Opened a prefilled hardware report in your browser. Check it, add how far the game got, then submit.".into();
        } else {
            let mut all = fields.clone();
            if let Some(n) = all.last_mut() {
                n.1 = full;
            }
            ctx.copy_text(report::as_text(&all));
            self.report_note = "Opened a prefilled hardware report with the newest log lines; the full log is on your clipboard to paste if needed.".into();
        }
        self.log(self.report_note.clone(), LogKind::Info);
    }

    pub fn unpack_runtime(&self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Message::RuntimeReady(runtime::locate()));
        });
    }

    /// Writes the settings file whole (never in place), and says so in the log when it fails.
    pub fn save(&self) {
        if let Some(dir) = config_path().parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(&self.config) {
            if let Err(e) = write_atomically(&config_path(), &json) {
                let _ = self.tx.send(Message::Log(format!("Could not save settings ({e}). Check free disk space."), LogKind::Error));
            }
        }
    }

    pub fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_at = Instant::now();
            // A failed folder pick is said on the page it was made on only.
            if !self.folder_note.1 {
                self.folder_note = (String::new(), true);
            }
        }
    }

    /// The cache folder in use: the one in Settings, or the default while that one is empty or
    /// not a full path (a relative one would land beside whatever the working folder is).
    pub fn cache_root(&self) -> String {
        let c = self.config.cache_dir.trim();
        if c.is_empty() || !std::path::Path::new(c).is_absolute() { game::default_cache() } else { c.to_string() }
    }

    /// The folder the selected engine keeps its saves in: the World data folder, or the
    /// Classic (XCL) title folder's `saves`.
    pub fn saves_folder(&self) -> PathBuf {
        if self.world_selected() { cli::saves_dir() } else { saves::saves_dir(&game::title_data_dir(std::path::Path::new(&self.config.game_path))) }
    }

    /// What a report replaces, longest first: the game, cache, local build and launcher
    /// folders, the local data folder and the player name.
    fn scrub_pairs(&self) -> Vec<(String, &'static str)> {
        let mut v: Vec<(String, &'static str)> = Vec::new();
        let mut add = |p: String, r: &'static str| {
            let p = p.trim().trim_end_matches(['\\', '/']).to_string();
            if p.len() > 3 && !v.iter().any(|(q, _)| q.eq_ignore_ascii_case(&p)) {
                v.push((p, r));
            }
        };
        for (p, r) in [(&self.config.game_path, "<game>"), (&self.config.cache_dir, "<cache>")] {
            if p.trim().is_empty() {
                continue;
            }
            add(p.clone(), r);
            if let Ok(c) = std::fs::canonicalize(p.trim()) {
                add(plain_path(&c), r);
            }
        }
        if let Some(d) = std::path::Path::new(self.config.local_exe.trim()).parent() {
            add(d.display().to_string(), "<local>");
        }
        add(self.config.local_cache.clone(), "<local>");
        if let Some(d) = update::base_dir() {
            add(d.display().to_string(), "<launcher>");
        }
        add(runtime::runtime_dir().display().to_string(), "<launcher>");
        if let Some(d) = std::env::var_os("LOCALAPPDATA") {
            add(d.to_string_lossy().into_owned(), "%LOCALAPPDATA%");
        }
        let name = firstrun::clean_name(&self.config.player_name);
        if name.chars().count() >= 3 {
            add(name, "<player>");
        }
        v.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        v
    }

    pub fn log(&mut self, text: impl Into<String>, kind: LogKind) {
        self.logs.push((text.into(), kind));
        if self.logs.len() > MAX_LOG {
            self.logs.drain(..self.logs.len() - MAX_LOG);
        }
    }

    pub fn use_folder(&mut self, dir: PathBuf) {
        match normalize(&dir) {
            Some(found) => {
                if found.display().to_string() != self.config.game_path {
                    // The verify result belongs to the folder it was made for.
                    self.verify = None;
                    self.verify_gen += 1;
                }
                self.config.game_path = found.display().to_string();
                self.game_edit = self.config.game_path.clone();
                self.game_ok = true;
                self.game_checks = game::verify(&found);
                let missing = game::missing(&self.game_checks);
                self.folder_note = if missing.is_empty() {
                    (format!("All game files found: {}", game::summary(&self.game_checks)), true)
                } else {
                    (format!("Found {GAME_EXE}, but missing {}.", missing.join(", ")), false)
                };
                self.save();
            }
            None => {
                // A wrong pick does not throw away a game folder that still works.
                let keep = !self.config.game_path.is_empty() && valid_game(std::path::Path::new(&self.config.game_path));
                if keep {
                    self.game_edit = self.config.game_path.clone();
                    self.folder_note = (format!("That folder does not contain {GAME_EXE}. Still using {}.", self.config.game_path), false);
                } else {
                    self.game_ok = false;
                    self.game_checks = Vec::new();
                    self.verify = None;
                    self.verify_gen += 1;
                    self.folder_note = (format!("That folder does not contain {GAME_EXE}."), false);
                }
            }
        }
    }

    /// Asks for a readable PS5 save file; it goes into the first free slot (`ps5save`).
    pub fn pick_ps5_save(&mut self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new().set_title("Select the save file copied from your PS5 (SARC0000, SARC0001, ...)");
            let _ = tx.send(Message::PickedPs5Save(d.pick_file()));
        });
    }

    pub fn pick_folder(&mut self) {
        self.folder_busy = true;
        let tx = self.tx.clone();
        let start = PathBuf::from(self.game_edit.trim());
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new().set_title("Select your game folder");
            if start.is_dir() {
                d = d.set_directory(&start);
            }
            let _ = tx.send(Message::Picked(d.pick_folder()));
        });
    }

    /// Copies the saves of the engine in use to `<cache>\save-backups\<date>` and keeps the
    /// newest `saves::KEEP`. World: `saves` and `storage` of each title in its data folder.
    /// Classic: the XCL title folder's `saves` and `pls`.
    pub fn backup_saves(&mut self) -> Option<String> {
        if !self.game_ok {
            return None;
        }
        let world = self.world_selected();
        let root = saves::backup_root(&self.cache_root());
        let stamp = saves::now_stamp();
        let (looked, result) = if world {
            let data = cli::saves_dir();
            let owned = world_save_sources(&data);
            let sources: Vec<(&str, PathBuf)> = owned.iter().map(|(n, p)| (n.as_str(), p.clone())).collect();
            (data, saves::backup(&sources, &root, &stamp))
        } else {
            let data = game::title_data_dir(std::path::Path::new(&self.config.game_path));
            let r = saves::backup(&saves::sources(&data), &root, &stamp);
            (data, r)
        };
        let engine = if world { "World" } else { "Classic" };
        let note = match result {
            Ok(Some((dest, files, bytes))) => {
                saves::prune(&root, saves::KEEP);
                format!("Backed up {files} files ({}, {engine} engine) to {}", game::human(bytes), dest.display())
            }
            Ok(None) => format!("No saves found in {} ({engine} engine). Nothing to back up yet.", looked.display()),
            Err(e) => format!("Backup failed: {e}"),
        };
        self.log(note.clone(), LogKind::Info);
        Some(note)
    }

    /// Checks the saved game folder again: a drive can go, or come back, while the launcher is
    /// open. The saved path is kept either way, so the same folder is offered again.
    fn recheck_game(&mut self) {
        if self.config.game_path.trim().is_empty() {
            return;
        }
        let dir = std::path::Path::new(&self.config.game_path);
        let ok = valid_game(dir);
        if ok && !self.game_ok {
            self.game_ok = true;
            self.game_checks = game::verify(dir);
        } else if !ok && self.game_ok {
            self.game_ok = false;
            self.game_checks = Vec::new();
        }
    }

    pub fn start(&mut self, kind: RunKind) {
        if self.running.is_some() {
            return;
        }
        if !self.engine_ready() {
            self.status = self.runtime_note.clone();
            return;
        }
        self.recheck_game();
        if !self.game_ok && !self.config.game_path.trim().is_empty() {
            // The folder was there before (an unplugged drive, a renamed folder): say that.
            self.status = format!("The game folder {} is not available. Connect its drive or pick the folder again.", self.config.game_path);
            let s = self.status.clone();
            self.log(s, LogKind::Error);
            self.go(Page::Settings);
            self.settings_tab = 0;
            return;
        }
        if !self.game_ok {
            self.status = format!("Pick a game folder containing {GAME_EXE} first.");
            self.go(Page::Settings);
            self.settings_tab = 0;
            return;
        }
        // The engine and its shader tools crash at once without the Agility SDK beside them:
        // stop here with the fix instead (#390).
        if self.world_selected() {
            if let Err(e) = firstrun::ensure_d3d12(&self.scarlett_dir(), &runtime::runtime_dir()) {
                self.status = e.clone();
                self.log(e, LogKind::Error);
                return;
            }
        }
        let game = PathBuf::from(&self.config.game_path);
        // An empty cache folder takes the default; a relative one is refused, since the launcher
        // and the engine would each resolve it against their own working folder.
        if self.config.cache_dir.trim().is_empty() {
            self.config.cache_dir = game::default_cache();
            self.save();
        } else if !std::path::Path::new(self.config.cache_dir.trim()).is_absolute() {
            self.status = "The cache folder must be a full path, like D:\\ScarlettCache. Pick one in Settings.".into();
            let status = self.status.clone();
            self.log(status, LogKind::Error);
            self.go(Page::Settings);
            return;
        }
        // The runtime's own folders under the cache too: a missing one stopped Prepare (#252).
        if let Err(e) = std::fs::create_dir_all(self.config.cache_dir.trim()).and_then(|_| std::fs::create_dir_all(self.scarlett_cache())) {
            self.status = format!("Cannot create the cache folder {}: {e}. Check that its drive is connected, or pick another cache folder in Settings.", self.config.cache_dir.trim());
            let status = self.status.clone();
            self.log(status, LogKind::Error);
            self.go(Page::Settings);
            return;
        }
        if game::is_network_path(self.config.cache_dir.trim()) {
            self.log(format!("The cache folder {} is on a network share. Windows will not run the game image from there, so it is loaded from a local temporary copy; a cache folder on a local disk (Settings) is faster and safer.", self.config.cache_dir.trim()), LogKind::Info);
        }
        if kind == RunKind::Precompile {
            return self.start_build(game);
        }
        if kind == RunKind::Play && self.world_selected() && !std::mem::take(&mut self.prep_skip) && !self.prepared() {
            // One-time preparation for this engine, driver and preset; the game starts after it.
            if prep::matches(&self.scarlett_cache(), &self.prep_stamp()) {
                self.log("The shader cache is not prepared for the current ray tracing and F1 shader settings yet. Preparing it once before the game starts.", LogKind::Info);
            } else {
                self.log("The shader cache is not prepared for this engine, driver and preset: preparing it once before the game starts.", LogKind::Info);
            }
            self.play_after_build = true;
            return self.start_build(game);
        }
        if kind == RunKind::Play {
            self.save_note = self.backup_saves().unwrap_or_default();
            self.play_since = Some(std::time::SystemTime::now());
            self.crash_report = None;
        }
        let rt = runtime::runtime_dir();
        if self.world_selected() {
            if kind != RunKind::Play {
                return;
            }
            let exe = self.scarlett_path();
            let mut cmd = Command::new(&exe);
            let args = self.play_args(&game);
            cmd.current_dir(self.scarlett_dir()).args(&args);
            for k in presets::CLEARED {
                runtime::clear_switch(&mut cmd, k);
            }
            let env = self.play_env(&game);
            for (k, v) in &env {
                runtime::set_switch(&mut cmd, k, v);
            }
            self.fps = None;
            self.perf = None;
            self.status = STARTING.into();
            self.tuning_at_start = Some(self.config.tuning.clone());
            self.run_tod = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| (d.as_secs_f64()).rem_euclid(86400.));
            let path = perf::new_log();
            let limit = perf::run_log_limit(std::env::var("SCARLETT_RUN_LOG_MB").ok().as_deref());
            self.run_log = std::fs::File::create(&path).ok().map(|f| (path, perf::RunLog::new(f, limit)));
            self.log(format!("> {} {}  [{} preset, {}]", exe.display(), args.join(" "), presets::label(&self.config.preset), self.build_label()), LogKind::Info);
            self.log(format!("  env: {}", env.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")), LogKind::Info);
            let left = f1_decides(&self.switches_env(&game), &f1_settings());
            if !left.is_empty() {
                self.log(format!("Left to the game's F1 menu, which has a saved choice: {}.", left.join(", ")), LogKind::Info);
            }
            return self.spawn(cmd, kind);
        }
        let _ = std::fs::create_dir_all(game::dxil_dir(&self.config.cache_dir));
        let mut cmd = Command::new(runtime::xcl_exe());
        cmd.current_dir(&rt)
            .env("XCL_NO_WATCHDOG", "1")
            .env("XCL_DXC_DIR", &rt)
            .env("XCL_DXIL_CACHE", game::dxil_dir(&self.config.cache_dir));
        match kind {
            RunKind::Play => {
                cmd.env("XCL_DXC_THREADS", "4").env("XCL_PSO_PRELOAD", "0").arg("run").arg(&game);
                for (k, v) in display::env(&self.config.display, self.monitors.len()) {
                    cmd.env(k, v);
                }
                if self.config.auto_menu {
                    let at: Vec<String> = (22..=70).step_by(6).map(|s| format!("{s}:A")).collect();
                    cmd.env("XCL_PRESS_AT", at.join(","));
                }
                self.fps = None;
                self.status = "Starting…".into();
                self.log(format!("> xcl.exe run \"{}\"", game.display()), LogKind::Info);
            }
            RunKind::Pipelines => {
                cmd.arg("pipelines").arg(&game).args(["--threads", "2"]);
                self.world_progress = None;
                self.status = "Building world pipelines…".into();
                self.log(format!("> xcl.exe pipelines \"{}\" --threads 2", game.display()), LogKind::Info);
            }
            RunKind::Precompile => return,
        }
        self.spawn(cmd, kind);
    }

    /// Starts the shader build of the selected engine on its own thread (`shaderbuild`).
    fn start_build(&mut self, game: PathBuf) {
        self.stop_fill("a preparation starts");
        let world = self.world_selected();
        // World: keyed on the translator, so an engine update that keeps it resumes the build.
        let hash = if world { Some(self.shader_key()) } else { self.runtime_hash.clone() }.unwrap_or_default();
        // Each preset has its own cache folder, so what was built is kept per folder too.
        // And each set of switches the engine keys its translations on (ray tracing): a build
        // with it off is not taken as done for a build with it on.
        let switches = if world { self.key_switches(&game) } else { String::new() };
        let hash = if switches.is_empty() { hash } else { format!("{hash} {switches}") };
        let hash = if world { shaderbuild::state_key(&hash, &self.scarlett_cache()) } else { hash };
        let stop = Arc::new(AtomicBool::new(false));
        let env = if world { self.play_env(&game) } else { Vec::new() };
        let job = shaderbuild::Job {
            world,
            exe: if world { self.scarlett_path() } else { runtime::xcl_exe() },
            runtime: if world { self.scarlett_dir() } else { runtime::runtime_dir() },
            game,
            cache_dir: self.cache_root(),
            hash,
            env,
            slow_secs: self.config.skip_slow.then_some(self.config.slow_secs.max(10)),
            stop: stop.clone(),
            pause: self.pause.clone(),
            tx: self.tx.clone(),
        };
        self.stop = Some(stop);
        self.pause.store(false, Ordering::Relaxed);
        self.running = Some(RunKind::Precompile);
        self.build = None;
        self.shader = None;
        self.pipelines = None;
        self.status = "Building shaders…".into();
        std::thread::spawn(move || shaderbuild::build(job));
    }

    /// What the selected preset's cache must have been prepared for.
    pub fn prep_stamp(&self) -> prep::Stamp {
        prep::Stamp {
            shaders: self.shader_key(),
            driver: self.driver.clone(),
            cache_key: format!("{}|{}", self.config.preset, self.scarlett_cache().display()),
        }
    }

    /// The selected World engine's shader key: its translator fingerprint, else its build hash.
    pub fn shader_key(&self) -> String {
        let t = if self.local_selected() { &self.local_translator } else { &self.world_translator };
        firstrun::shader_key(t.as_deref(), self.effective_world_hash())
    }

    /// Starts the automatic game folder search on a worker thread (`firstrun::search`).
    pub fn start_search(&mut self) {
        if self.search.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.search = Some(cancel.clone());
        self.search_started = Some(Instant::now());
        self.found_games.clear();
        self.search_end = None;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let starts = firstrun::starts(&firstrun::fixed_drives(), firstrun::home().as_deref());
            let ftx = tx.clone();
            let done = firstrun::search(&starts, GAME_EXE, Instant::now() + firstrun::SEARCH_LIMIT, &cancel, |p| {
                let _ = ftx.send(Message::GameFound(p));
            });
            let _ = tx.send(Message::SearchEnded(done));
        });
    }

    pub fn cancel_search(&mut self) {
        if let Some(c) = &self.search {
            c.store(true, Ordering::Relaxed);
        }
    }

    /// Setup: places what the runtime needs beside it and lists what is written where. Never
    /// writes into the game folder.
    pub fn run_setup(&mut self) {
        let mut notes = Vec::new();
        match firstrun::ensure_d3d12(&self.scarlett_dir(), &runtime::runtime_dir()) {
            Ok(Some(n)) => notes.push((true, n)),
            Ok(None) => notes.push((true, format!("D3D12 runtime found in {}", self.scarlett_dir().join("D3D12").display()))),
            Err(e) => notes.push((false, e)),
        }
        let cache = self.scarlett_cache();
        let created = std::fs::create_dir_all(&cache).is_ok();
        let free = game::free_space(&cache).map(|f| format!(", {} free", game::human(f))).unwrap_or_default();
        notes.push((created, format!("Shader cache: {}{free}", cache.display())));
        notes.push((true, format!("Settings: {}", config_path().display())));
        notes.push((true, format!("Game data and saves: {}", self.saves_folder().display())));
        notes.push((true, "Your game folder is only read; nothing is written there.".into()));
        self.setup_notes = notes;
        self.save();
    }

    /// Pause or resume the running preparation (the engine process is suspended, not stopped).
    pub fn toggle_pause(&mut self) {
        let p = !self.pause.load(Ordering::Relaxed);
        self.pause.store(p, Ordering::Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.pause.load(Ordering::Relaxed)
    }

    pub fn set_player_name(&mut self) {
        self.config.player_name = firstrun::clean_name(&self.name_edit);
        self.name_edit = self.config.player_name.clone();
        self.save();
    }

    /// True when the preset's cache was prepared for this translator, driver and preset, and
    /// with the current switches the engine keys its translations on.
    pub fn prepared(&self) -> bool {
        let (cache, stamp) = (self.scarlett_cache(), self.prep_stamp());
        prep::matches(&cache, &stamp) && switches_prepared(prepared_switch_lines(&cache, &stamp).as_deref(), &self.key_switches(std::path::Path::new(&self.config.game_path)))
    }

    /// The switches of a run that are part of the engine's shader cache key (`NAME=value`,
    /// joined by spaces); empty for the default set. A choice saved in the F1 menu wins, as it
    /// does in the game.
    fn key_switches(&self, game: &std::path::Path) -> String {
        key_switch_text(&self.switches_env(game), &f1_settings())
    }

    /// Writes down that the cache is prepared with the current switch set too. `had_default`:
    /// the cache was already prepared (by a launcher that kept no record) for the default set.
    fn record_prepared_switches(&self, had_default: bool) -> std::io::Result<()> {
        let (cache, stamp) = (self.scarlett_cache(), self.prep_stamp());
        let now = self.key_switches(std::path::Path::new(&self.config.game_path));
        let mut lines = prepared_switch_lines(&cache, &stamp).unwrap_or_else(|| if had_default { vec![String::new()] } else { Vec::new() });
        if !lines.contains(&now) {
            lines.push(now);
        }
        let mut text = stamp.to_text();
        for l in &lines {
            text += &format!("switches={l}\n");
        }
        std::fs::write(cache.join(PREPARED_SWITCHES), text)
    }

    /// "Skip this time": stop the preparation Play started and start the game now.
    pub fn skip_prep(&mut self) {
        if self.play_after_build {
            self.prep_skip = true;
            self.stop_run();
        }
    }

    /// True when the selected engine was found beside the launcher.
    pub fn engine_ready(&self) -> bool {
        if self.world_selected() {
            if self.local_selected() { self.local_ok() } else { self.world_dir.is_some() }
        } else {
            self.runtime_dir.is_some() && self.runtime_hash.is_some()
        }
    }

    /// True when the World engine is selected and present (else Classic is used).
    pub fn world_selected(&self) -> bool {
        (engine::is_world(&self.config) || self.runtime_hash.is_none()) && (self.world_dir.is_some() || self.local_selected())
    }

    /// "Local build" is chosen in Settings, Runtime.
    pub fn local_selected(&self) -> bool {
        self.config.runtime_mode == LOCAL
    }

    pub fn local_ok(&self) -> bool {
        let p = std::path::Path::new(self.config.local_exe.trim());
        !self.config.local_exe.trim().is_empty() && p.is_file()
    }

    /// The World engine executable that runs: the local build, else the bundled runtime.
    pub fn scarlett_path(&self) -> PathBuf {
        if self.local_selected() { PathBuf::from(self.config.local_exe.trim()) } else { runtime::scarlett_exe() }
    }

    pub fn scarlett_dir(&self) -> PathBuf {
        self.scarlett_path().parent().map(PathBuf::from).unwrap_or_else(runtime::runtime_dir)
    }

    /// SCARLETT_CACHE_DIR before the preset's own: the local build's cache folder, else `<cache>\scarlett`.
    pub fn scarlett_cache_base(&self) -> PathBuf {
        if self.local_selected() {
            if self.config.local_cache.trim().is_empty() { std::path::Path::new(&self.cache_root()).join("local") } else { PathBuf::from(self.config.local_cache.trim()) }
        } else {
            engine::scarlett_cache(&self.cache_root())
        }
    }

    pub fn scarlett_cache(&self) -> PathBuf {
        presets::cache_for(&self.config.preset, &self.scarlett_cache_base())
    }

    pub fn effective_world_hash(&self) -> Option<&str> {
        if self.local_selected() { self.local_hash.as_deref() } else { self.world_hash.as_deref() }
    }

    /// Which runtime build a run uses, for the Play page and the log.
    pub fn build_label(&self) -> String {
        if self.local_selected() {
            if !self.local_ok() {
                return "Local build: pick a scarlett.exe in Settings, Runtime".into();
            }
            let d = if self.local_desc.is_empty() { "reading the build…".to_string() } else { self.local_desc.clone() };
            format!("Local build ({d})")
        } else {
            format!("Bundled runtime ({})", presets::BUNDLED_BUILD)
        }
    }

    /// `play "<exe>"` with every picture setting of Settings, Features: the console profile, the
    /// picture, the upscaling, the frame cap, frame generation and its type
    /// (`engine::play_args`). Then `--set` for each switch of the run the engine would clear
    /// from its environment, and for the settings the launcher owns (`Tuning::owned_sets`:
    /// with them the engine does not read what the game's F1 menu saved for the picture).
    pub fn play_args(&self, game: &std::path::Path) -> Vec<String> {
        let t = &self.config.tuning;
        let framegen = t.framegen_times(pages::nvidia_installed(&self.scarlett_dir()), framegen::installed());
        let mut args = engine::world_args(&self.config, game, framegen);
        // `--set` wins over the F1 menu in the engine, so a switch the menu still has a line
        // for and a saved choice of is not passed: the launcher's value is its default only.
        let f1 = f1_settings();
        let env: Vec<(&'static str, String)> = self.switches_env(game).into_iter().filter(|(k, _)| !(F1_OWNED.contains(k) && f1.iter().any(|(n, _)| n.as_str() == *k))).collect();
        args.extend(engine::set_args(&env));
        args.extend(engine::set_args(&t.owned_sets()));
        // Mouse and keyboard mode: "always", or "auto" when nobody holds a pad at Play.
        let d = controller::detected();
        if engine::keyboard_prompts(&t.kbm_hints, d.xbox + d.ps.len() as u32) {
            args.extend(["--set".to_string(), "SCARLETT_MNK=1".to_string()]);
        }
        args
    }

    /// The World engine environment: the preset's, then Settings, Features. The launcher's
    /// `scarlett.toml` is still written (it keeps the settings beside the data), but the engine
    /// is not pointed at it: its config file takes `[paths]` only and refuses other sections.
    pub fn play_env(&self, game: &std::path::Path) -> Vec<(&'static str, String)> {
        let env = self.switches_env(game);
        let toml = runtime::data_dir().join("scarlett.toml");
        if let Ok(Some(note)) = tuning::write_toml(&toml, &self.config.tuning.toml_keys(tuning::fsr_available(&self.scarlett_dir(), std::path::Path::new(&self.config.game_path)))) {
            let _ = self.tx.send(Message::Log(note, LogKind::Info));
        }
        env
    }

    /// [`Launcher::play_env`] without `scarlett.toml` (nothing is written).
    fn switches_env(&self, game: &std::path::Path) -> Vec<(&'static str, String)> {
        let cache = self.scarlett_cache();
        let mut env = match self.config.preset.as_str() {
            presets::EXPERIMENTAL => presets::experimental_env(game, &cache),
            presets::LOOK => presets::look_env(game, &cache),
            presets::CUSTOM => {
                let mut e = engine::world_env(&self.config, game, &self.config.cache_dir);
                presets::set(&mut e, "SCARLETT_CACHE_DIR", cache.display().to_string());
                e
            }
            _ => presets::stable_env(game, &cache),
        };
        let t = &self.config.tuning;
        let fsr = tuning::fsr_available(&self.scarlett_dir(), std::path::Path::new(&self.config.game_path));
        for (k, v) in t.env(fsr) {
            presets::set(&mut env, k, v);
        }
        for (k, v) in framegen::env(t.framegen, &framegen::dir()) {
            presets::set(&mut env, k, v);
        }
        // The World engine has one display switch: borderless fullscreen (Settings, Features,
        // Fullscreen). It has no exclusive fullscreen, so both modes map to it; windowed sets
        // nothing. The launcher owns it: the F1 menu has no line for it at a launcher's start.
        if matches!(self.config.display.mode.as_str(), "borderless" | "fullscreen") {
            presets::set(&mut env, "SCARLETT_FULLSCREEN", "1".into());
        }
        // Every run logs the GPU host at info, so a report has enough to diagnose a black or slow
        // picture; the rest stays at the preset's level.
        let level = env.iter().find(|(k, _)| *k == "SCARLETT_LOG").map(|(_, v)| v.clone()).unwrap_or_else(|| "warn".into());
        if !level.contains("scarlett_gpu::host") {
            presets::set(&mut env, "SCARLETT_LOG", format!("{level},scarlett_gpu::host=info"));
        }
        // The player name is not passed: this engine does not read it, and it would end up in
        // the log and so in reports.
        env
    }

    /// What an idle fill for the selected engine and preset would be for; None when the World
    /// engine is not selected and found, or no game folder is set.
    fn fill_key(&self) -> Option<idlefill::Key> {
        if !self.world_selected() || !self.engine_ready() || !self.game_ok {
            return None;
        }
        let env = self.switches_env(std::path::Path::new(&self.config.game_path));
        Some(idlefill::Key::new(self.scarlett_path(), self.scarlett_cache(), self.prep_stamp(), &env))
    }

    /// The idle fill may run on this power: on AC (or not known), or on battery when allowed.
    fn fill_power(&self) -> bool {
        self.config.idle_fill_on_battery || idlefill::on_ac()
    }

    /// Stops the idle fill, if one runs: every process of it has ended when this returns (or
    /// a few seconds have passed). It starts again when the launcher has been idle a while.
    pub fn stop_fill(&mut self, why: &str) {
        self.fill_since = None;
        if let Some(f) = self.fill.take() {
            let ended = f.stop();
            self.fill_progress = None;
            self.log(format!("Idle fill: stopped after {}, since {why}; it resumes when nothing runs.", flow::duration(f.started.elapsed().as_secs())), LogKind::Info);
            if !ended {
                self.log("Idle fill: some of its processes had not ended 5 s after the stop.", LogKind::Error);
            }
        }
    }

    /// Starts, keeps or stops the idle fill (once a second): it runs while the launcher runs
    /// nothing, the cache is prepared and the rest is not made yet (`idlefill`).
    fn idle_fill(&mut self) {
        if self.fill_checked.elapsed() < std::time::Duration::from_secs(1) {
            return;
        }
        self.fill_checked = Instant::now();
        let key = self.fill_key();
        // The engine is asked once whether it has `prepare --rest`.
        if let Some(k) = &key {
            let hash = self.effective_world_hash().map(str::to_string);
            if self.rest_help.as_ref().is_none_or(|(exe, h, _)| *exe != k.exe || *h != hash) {
                self.rest_help = Some((k.exe.clone(), hash.clone(), None));
                let (tx, exe) = (self.tx.clone(), k.exe.clone());
                std::thread::spawn(move || {
                    let has = idlefill::engine_has_rest(&exe);
                    let _ = tx.send(Message::RestHelp(exe, hash, has));
                });
            }
        }
        let idle = self.running.is_none();
        if let Some(f) = &self.fill {
            let why = if !self.config.idle_fill {
                Some("it was turned off")
            } else if !self.fill_power() {
                Some("the PC runs on battery")
            } else if !idle {
                Some("a run starts")
            } else if key.as_ref() != Some(&f.key) {
                Some("the engine, preset, cache or Ray tracing changed")
            } else {
                None
            };
            if let Some(why) = why {
                self.stop_fill(why);
            }
            return;
        }
        let Some(key) = key else {
            self.fill_since = None;
            self.fill_note = None;
            return;
        };
        let inputs = idlefill::Inputs {
            on: self.config.idle_fill,
            idle,
            ready: true,
            prepared: self.prepared(),
            has_rest: self.rest_help.as_ref().is_some_and(|(_, _, h)| *h == Some(true)),
            filled: key.filled(),
            failed: self.fill_failed.as_ref() == Some(&key),
            power: self.fill_power(),
        };
        self.fill_note = (inputs.on && inputs.prepared && inputs.has_rest).then(|| {
            if inputs.filled {
                "the remaining pipelines are made".to_string()
            } else if inputs.failed {
                "the remaining pipelines: the next start of the launcher tries again".to_string()
            } else if !inputs.power {
                "the remaining pipelines are made on AC power while nothing runs".to_string()
            } else {
                "the remaining pipelines are made while nothing runs".to_string()
            }
        });
        // An engine without `prepare --rest`: the option is on but can do nothing. Say so.
        if inputs.on && inputs.prepared && self.rest_help.as_ref().is_some_and(|(_, _, h)| *h == Some(false)) {
            self.fill_note = Some("this runtime has no idle preparation".to_string());
        }
        if !idlefill::due(inputs.could(), &mut self.fill_since, Instant::now()) {
            return;
        }
        let env = self.play_env(std::path::Path::new(&self.config.game_path));
        self.log(format!("Idle fill: making the remaining pipelines while nothing runs (`scarlett prepare --rest --jobs {}`, at low priority; Play stops it). Engine output: {}", idlefill::JOBS, key.cache.join(idlefill::LOG).display()), LogKind::Info);
        self.fill_progress = None;
        self.fill = Some(idlefill::start(key, self.scarlett_dir(), env, self.tx.clone()));
    }

    /// The idle fill's state for the Setup and Play pages; None when it does not apply.
    pub fn fill_text(&self) -> Option<String> {
        if self.fill.is_some() {
            return Some(match self.fill_progress {
                Some((n, t)) if t > 0 => format!("making the remaining pipelines while idle ({n} of {t})"),
                _ => "making the remaining pipelines while idle".to_string(),
            });
        }
        self.fill_note.clone()
    }

    /// Hashes and describes the local build on a worker thread.
    pub fn refresh_local(&mut self) {
        self.local_hash = None;
        self.local_translator = None;
        self.local_desc.clear();
        // Only while Local build is selected: a path saved once is not run at every start.
        if !self.local_selected() || !self.local_ok() {
            return;
        }
        let exe = PathBuf::from(self.config.local_exe.trim());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Message::Local(runtime::file_hash(&exe), cli::describe(&exe)));
            let _ = tx.send(Message::Translator(true, firstrun::fingerprint(&exe)));
        });
    }

    pub fn pick_local_exe(&mut self) {
        let tx = self.tx.clone();
        let start = PathBuf::from(self.config.local_exe.trim());
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new().set_title("Select a scarlett.exe build").add_filter("scarlett.exe", &["exe"]);
            if let Some(dir) = start.parent().filter(|d| d.is_dir()) {
                d = d.set_directory(dir);
            }
            let _ = tx.send(Message::PickedExe(d.pick_file()));
        });
    }

    pub fn pick_local_cache(&mut self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Message::PickedCache(rfd::FileDialog::new().set_title("Select the local build's cache folder").pick_folder()));
        });
    }

    /// Environment for the runtime's own tools (saves, crashes): the game, the cache and the data.
    fn tool_env(&self) -> Vec<(&'static str, String)> {
        let game = PathBuf::from(&self.config.game_path);
        let mut env = presets::stable_env(&game, &self.scarlett_cache());
        env.retain(|(k, _)| *k != "SCARLETT_LOG");
        env
    }

    pub fn run_verify(&mut self) {
        if self.verify_busy {
            return;
        }
        self.recheck_game();
        if !self.game_ok {
            return;
        }
        self.verify_busy = true;
        let dir = PathBuf::from(&self.config.game_path);
        let (tx, generation) = (self.tx.clone(), self.verify_gen);
        std::thread::spawn(move || {
            let _ = tx.send(Message::Verified(generation, verify::run(&dir)));
        });
    }

    pub fn refresh_saves(&mut self) {
        if self.saves_busy {
            return;
        }
        self.saves_busy = true;
        let (exe, env, tx) = (self.scarlett_path(), self.tool_env(), self.tx.clone());
        std::thread::spawn(move || {
            let (r, native) = match cli::run(&exe, &["saves".into(), "list".into()], &env) {
                Ok(t) => (Ok(cli::parse_saves(&t)), false),
                // A runtime without a `saves` command: the launcher reads the save folders itself.
                Err(e) if cli::unknown_command(&e) => (Ok(slots_from_folders(&cli::saves_dir())), true),
                Err(e) => (Err(e), false),
            };
            let _ = tx.send(Message::Saves(r, native));
        });
    }

    pub fn list_backups(&mut self, slot: &str) {
        if self.saves_native {
            // No `saves` command to list them: the launcher's own dated backups are in a folder.
            self.backups = None;
            saves::open_folder(&saves::backup_root(&self.cache_root()));
            self.saves_msg = "Opened the backups folder. To restore one, close the game and copy its folders back by hand.".into();
            return;
        }
        let (exe, env, tx, slot) = (self.scarlett_path(), self.tool_env(), self.tx.clone(), slot.to_string());
        std::thread::spawn(move || {
            let r = cli::run(&exe, &["saves".into(), "restore".into(), slot.clone()], &env).map(|t| cli::parse_backups(&t));
            let _ = tx.send(Message::Backups(slot, r));
        });
    }

    /// `scarlett saves <args>` (backup = copy to a new slot, restore = a container's backup).
    pub fn saves_command(&mut self, args: Vec<String>) {
        if self.saves_busy {
            return;
        }
        if self.saves_native {
            // This runtime has no `saves` command. "Back up now" is the launcher's own backup;
            // a restore is a folder copy the user does while the game is closed.
            self.saves_msg = if args.first().is_some_and(|a| a == "copy") {
                self.backup_saves().unwrap_or_else(|| "Pick the game folder first.".into())
            } else {
                "This runtime cannot restore a save. Close the game and copy a backup folder back by hand.".into()
            };
            return;
        }
        self.saves_busy = true;
        self.saves_msg = format!("Running scarlett saves {}…", args.join(" "));
        let (exe, env, tx) = (self.scarlett_path(), self.tool_env(), self.tx.clone());
        std::thread::spawn(move || {
            let mut a = vec!["saves".to_string()];
            a.extend(args);
            let _ = tx.send(Message::SavesDone(cli::run(&exe, &a, &env)));
        });
    }

    pub fn refresh_crashes(&mut self) {
        if self.crashes_busy {
            return;
        }
        self.crashes_busy = true;
        let (exe, env, tx) = (self.scarlett_path(), self.tool_env(), self.tx.clone());
        std::thread::spawn(move || {
            let r = match cli::run(&exe, &["crashes".into(), "list".into()], &env) {
                Ok(t) => Ok(t.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect()),
                Err(e) if cli::unknown_command(&e) => {
                    // builds before fx-stable: read the crash folders and the old reports directly
                    let mut v = cli::crashes_from_folder(&cli::crash_dir());
                    if let Ok(rd) = std::fs::read_dir(saves::reports_dir()) {
                        let mut z: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".zip")).collect();
                        z.sort();
                        v.extend(z.into_iter().map(|n| format!("{n}  (crash report)")));
                    }
                    // The engine's own crash log, one per title folder of the data folder.
                    for title in std::fs::read_dir(cli::saves_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
                        let log = title.join("crashes.log");
                        let n = std::fs::read_to_string(&log).map(|t| t.lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(0);
                        if n > 0 {
                            v.push(format!("{}  ({n} lines, crash log)", log.display()));
                        }
                    }
                    // Nothing found is an empty list, not an error.
                    Ok(v)
                }
                Err(e) => Err(e),
            };
            let _ = tx.send(Message::Crashes(r));
        });
    }

    /// A text bundle for an issue: versions, preset, build, verify result, the readout, the
    /// crash list and the log tail, with personal folders removed.
    pub fn crash_report_text(&self) -> String {
        let mut t = format!("ScarlettPort launcher v{VERSION}\nPreset: {}\nRuntime: {}\nGPU: {}\n", presets::label(&self.config.preset), self.build_label(), self.gpu_name);
        if let Some(v) = &self.verify {
            t += &format!("Game files: {} problem(s){}\n", v.problems(), if v.pack_problem { ", pack\\ incomplete or split" } else { "" });
        }
        if let Some(p) = self.perf.as_ref().and_then(perf::Perf::line) {
            t += &format!("Last run: {p}\n");
        }
        t += "\nCrashes:\n";
        match &self.crashes {
            Some(Ok(v)) => v.iter().for_each(|l| t += &format!("  {l}\n")),
            Some(Err(e)) => t += &format!("  {e}\n"),
            None => t += "  (not listed)\n",
        }
        t += "\nLog (last 150 lines):\n";
        let lines: Vec<String> = if self.logs.is_empty() { self.last_log.clone() } else { self.logs.iter().map(|(l, _)| l.clone()).collect() };
        for l in &lines[lines.len().saturating_sub(150)..] {
            t += l;
            t.push('\n');
        }
        let pairs = self.scrub_pairs();
        let folders: Vec<(&str, &str)> = pairs.iter().map(|(p, r)| (p.as_str(), *r)).collect();
        report::scrub(&redact_name_switch(&t), &folders)
    }

    fn spawn(&mut self, mut cmd: Command, kind: RunKind) {
        // Every process of the idle fill has ended before the game (or a build) starts.
        self.stop_fill(if kind == RunKind::Play { "the game starts" } else { "a build starts" });
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
        // CREATE_NO_WINDOW (output goes to the Logs page), plus BELOW_NORMAL_PRIORITY_CLASS for builds
        let low = if kind == RunKind::Play && !self.config.tuning.friendly { 0 } else { 0x0000_4000 };
        let flags: u32 = 0x0800_0000 | low;
        // The game runs in a job of its own: a restart from its F1 menu starts a new process
        // and ends the first one, and the job is how the launcher still knows the game runs
        // and can stop it. The job ends its processes when the launcher ends.
        let started = if kind == RunKind::Play {
            tree::Tree::spawn(&mut cmd, flags).map(Proc::Job)
        } else {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(flags);
            }
            cmd.spawn().map(Proc::Alone)
        };
        let mut proc = match started {
            Ok(p) => p,
            Err(e) => {
                self.status = format!("Could not start the engine: {e}");
                self.log(self.status.clone(), LogKind::Error);
                return;
            }
        };
        if kind == RunKind::Play && self.config.tuning.free_cores && firstrun::leave_cores(proc.child(), shaderbuild::cores()) {
            self.log("The game runs on every core but the first two, so the desktop stays quick (Settings turns this off).", LogKind::Info);
        }
        let child = proc.child_mut();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        self.running = Some(kind);
        let tx = self.tx.clone();
        for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>)]
            .into_iter()
            .flatten()
        {
            let tx = tx.clone();
            std::thread::spawn(move || split_lines(stream, |l| {
                let _ = tx.send(Message::Log(l, LogKind::Out));
            }));
        }
        std::thread::spawn(move || {
            // Whether the user asked for the stop, and since when the first process is gone
            // while others of its job still run (the game restarted itself), and whether that
            // was said.
            let mut asked = false;
            let mut gone: Option<Instant> = None;
            let mut said = false;
            let code = loop {
                if stop.load(Ordering::Relaxed) {
                    asked = true;
                    break match &mut proc {
                        Proc::Job(t) => {
                            t.kill_and_wait(std::time::Duration::from_secs(5));
                            t.child.try_wait().ok().flatten().and_then(|s| s.code())
                        }
                        Proc::Alone(c) => {
                            let _ = c.kill();
                            c.wait().ok().and_then(|s| s.code())
                        }
                    };
                }
                let first = match &mut proc {
                    Proc::Job(t) => t.child.try_wait(),
                    Proc::Alone(c) => c.try_wait(),
                };
                match first {
                    Ok(Some(s)) => {
                        // Ended cleanly with processes left in its job: the F1 menu's restart.
                        // The run counts as going on until the job is empty.
                        let left = match &mut proc {
                            Proc::Job(t) if s.code() == Some(0) => t.running(),
                            _ => 0,
                        };
                        if left == 0 {
                            break s.code();
                        }
                        let since = *gone.get_or_insert_with(Instant::now);
                        if !said && since.elapsed() >= std::time::Duration::from_secs(1) {
                            said = true;
                            let _ = tx.send(Message::Log("The game restarted itself from the F1 menu. It now runs in its own window. Stop still ends it. The frame rate, the log and the core setting do not follow that run.".into(), LogKind::Info));
                        }
                        std::thread::sleep(std::time::Duration::from_millis(150));
                    }
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(150)),
                    Err(_) => break None,
                }
            };
            std::thread::sleep(std::time::Duration::from_millis(300)); // let the readers drain
            let _ = tx.send(Message::Ended(kind, code, asked));
        });
    }

    pub fn game_complete(&self) -> bool {
        self.game_ok && !self.game_checks.is_empty() && game::missing(&self.game_checks).is_empty()
    }

    /// The hash the shaders were built for and the hash of the selected engine.
    /// What the shaders were built for and what the engine needs now. World: the shader key
    /// (translator fingerprint), so an update that keeps the translator stays built.
    fn shader_hashes(&self) -> (String, Option<String>) {
        if self.world_selected() {
            let built = if self.local_selected() { &self.config.local_shaders_hash } else { &self.config.world_shaders_hash };
            (built.clone(), self.effective_world_hash().map(|_| self.shader_key()))
        } else {
            (self.config.shaders_hash.clone(), self.runtime_hash.clone())
        }
    }

    pub fn stage(&self) -> flow::Stage {
        let (built_hash, runtime_hash) = self.shader_hashes();
        let stage = flow::stage(&flow::Inputs {
            game_complete: self.game_complete(),
            precompiling: self.running == Some(RunKind::Precompile),
            built_hash: &built_hash,
            runtime_hash: runtime_hash.as_deref(),
            inline_shaders: false,
        });
        // World: "ready" also needs the cache prepared for this driver and preset, as the
        // Shaders view and Play check it, or the two disagree after a driver or preset change.
        if stage == flow::Stage::Ready && self.world_selected() && !self.prepared() {
            return flow::Stage::ShadersNotBuilt;
        }
        stage
    }

    pub fn world(&self) -> flow::World {
        if self.world_selected() {
            // World pipelines are a Classic feature; the World engine records its own as it runs.
            return if self.stage() == flow::Stage::Ready { flow::World::Done } else { flow::World::Waiting };
        }
        let len = self.journal.and_then(|(_, l)| l);
        flow::world(self.stage(), self.running == Some(RunKind::Pipelines), len, self.config.world_len)
    }

    /// True when shaders were built, but by a different engine build than the one beside the launcher.
    pub fn shaders_stale(&self) -> bool {
        let (built, now) = self.shader_hashes();
        !built.is_empty() && now.is_some_and(|h| h != built)
    }

    pub fn stop_run(&mut self) {
        if let Some(s) = &self.stop {
            s.store(true, Ordering::Relaxed);
            self.status = "Stopping…".into();
        }
    }

    /// Loads the header picture from the game folder when the folder changed (`art::from_game`).
    fn refresh_header(&mut self, ctx: &egui::Context) {
        let want = if self.game_ok { Some(self.config.game_path.clone()) } else { None };
        if self.header_for == want {
            return;
        }
        self.header_for = want.clone();
        self.header = want.and_then(|g| art::from_game(std::path::Path::new(&g))).map(|img| ctx.load_texture("game-art", img, egui::TextureOptions::LINEAR));
    }

    /// `--screenshot=FILE` renders the window to a PNG (the launcher's own framebuffer, so
    /// nothing in front of it can end up in the picture), then exits.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let busy = self.verify_busy || self.saves_busy || self.crashes_busy || self.local_desc.is_empty() && self.local_selected() && self.local_ok();
        let Some((path, frames)) = &mut self.shot else { return };
        *frames += 1;
        if *frames == 90 && busy {
            *frames = 89; // wait for the page's background work (up to the cap below)
            self.shot_wait += 1;
        }
        if *frames == 90 || self.shot_wait > 2400 {
            self.shot_wait = 0;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            let ppp = ctx.pixels_per_point();
            let _ = ppp;
            let [w, h] = img.size;
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, img.as_raw().to_vec()) {
                let _ = buf.save(&*path);
            }
            self.close_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }

    /// Minimizes the launcher while the game runs; restores it (and offers a report after a crash) when it ends.
    fn follow_game(&mut self, ctx: &egui::Context) {
        let playing = self.running == Some(RunKind::Play);
        if playing && self.config.minimize_on_play && !self.minimized_for_game {
            self.minimized_for_game = true;
            self.crash_prompt = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if !playing && self.minimized_for_game {
            self.minimized_for_game = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if !self.crash_prompt || playing {
            return;
        }
        let what = match self.crash_report.as_ref().and_then(|r| r.file_name()) {
            _ if self.stop_reason.is_some() => self.stop_reason.clone().unwrap_or_default(),
            Some(n) => format!("The game crashed. Its crash report was saved ({}).", n.to_string_lossy()),
            None => "The game stopped with an error.".to_string(),
        };
        let mut send = false;
        let mut close = false;
        egui::Modal::new(egui::Id::new("crash-prompt")).show(ctx, |ui| {
            ui.set_width(420.);
            ui.heading("The game stopped");
            ui.label(what);
            ui.label("Sending a report opens a prefilled GitHub issue with your GPU, driver, CPU, RAM, Windows version, fps and the last log lines. Your Windows user name, player name and folders are replaced. You can read and edit it before you submit. Nothing is sent until you do.");
            ui.horizontal(|ui| {
                send = ui.button("Send crash report").clicked();
                close = ui.button("Not now").clicked();
            });
        });
        if send {
            self.hardware_report(ctx);
        }
        if send || close {
            self.crash_prompt = false;
        }
    }

    /// Closing the window while the game or a build runs asks first (the close button, Alt+F4
    /// and the taskbar alike). With nothing running the launcher closes at once.
    fn confirm_closing(&mut self, ctx: &egui::Context) {
        if self.running.is_none() {
            self.confirm_close = false;
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_confirmed {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
            // The window is usually minimized for the game: the question has to be seen.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if !self.confirm_close {
            return;
        }
        let playing = self.running == Some(RunKind::Play);
        let (title, body, keep) = if playing {
            ("The game is running.", "Closing the launcher stops the game. Progress since your last save is lost.", "Keep playing")
        } else {
            ("A build is running.", "Closing the launcher stops it. It picks up where it stopped next time.", "Keep building")
        };
        let mut stay = false;
        let mut close = false;
        egui::Modal::new(egui::Id::new("confirm-close")).show(ctx, |ui| {
            ui.set_width(420.);
            ui.heading(title);
            ui.label(body);
            ui.horizontal(|ui| {
                stay = ui.button(keep).clicked();
                close = ui.button("Stop and close").clicked();
            });
        });
        if stay {
            self.confirm_close = false;
        }
        if close {
            self.confirm_close = false;
            self.close_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn pump(&mut self, ctx: &egui::Context) {
        if self.journal.is_none_or(|(t, _)| t.elapsed().as_secs() >= 2) {
            let len = if self.game_ok { game::journal_len(std::path::Path::new(&self.config.game_path)) } else { None };
            self.journal = Some((Instant::now(), len));
        }
        if self.cache_free.is_none_or(|(t, _)| t.elapsed().as_secs() >= 3) {
            self.cache_free = Some((Instant::now(), game::free_space(std::path::Path::new(self.config.cache_dir.trim()))));
        }
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Message::Log(t, k) => {
                    parse_line(&t, &self.tx);
                    if self.running == Some(RunKind::Play) {
                        if let Some((_, f)) = &mut self.run_log {
                            f.line(&t);
                        }
                        // Until the first frame rate line: say what the long wait is.
                        if self.fps.is_none() && self.status != "Stopping…" {
                            let line = t.trim_start();
                            if line.starts_with("First start of this version of scarlett.exe") || line.starts_with("Preloading shaders") {
                                self.status = MAKING_SHADERS.into();
                            } else if line.contains("Starting the game.") {
                                self.status = STARTING.into();
                            }
                        }
                    }
                    self.log(t, k);
                }
                Message::Fps(f) => {
                    self.fps = Some(f);
                    if self.running == Some(RunKind::Play) {
                        self.status = format!("Running  ·  {f:.1} fps");
                    }
                }
                Message::Shader { done, total, secs } => {
                    self.shader = Some((done, total, secs));
                    self.eta_secs = self.eta.remaining_secs(done, total, secs);
                }
                Message::World { done, left } => self.world_progress = Some((done, left)),
                Message::Pipelines(n) => self.pipelines = Some(n),
                Message::Ended(kind, code, asked) => {
                    self.running = None;
                    self.stop = None;
                    self.fps = None;
                    self.confirm_close = false;
                    if code == Some(0) && kind == RunKind::Pipelines {
                        if let Some(l) = game::journal_len(std::path::Path::new(&self.config.game_path)) {
                            self.config.world_len = l;
                            self.save();
                        }
                    }
                    // A stop the user asked for is not a crash: no prompt, no report, no reason.
                    if kind == RunKind::Play && !asked && code.is_some_and(|c| c != 0) {
                        self.crash_prompt = true;
                    }
                    if kind == RunKind::Play && !asked && code != Some(0) {
                        let since = self.play_since.unwrap_or(std::time::UNIX_EPOCH);
                        self.crash_report = saves::fresh_report(&saves::reports_dir(), since);
                    }
                    if kind == RunKind::Play {
                        self.tuning_at_start = None;
                        if let Some((path, f)) = self.run_log.take() {
                            drop(f);
                            let lines = perf::tail(&path, 200_000);
                            let p = perf::parse(lines.iter().map(String::as_str), self.run_tod);
                            self.last_log = lines[lines.len().saturating_sub(400)..].to_vec();
                            if let Some(l) = p.line() {
                                self.log(format!("Performance: {l}"), LogKind::Info);
                            }
                            self.perf = Some(p);
                        }
                    }
                    let note = match code {
                        _ if asked => "Stopped.".to_string(),
                        Some(0) => "Finished.".to_string(),
                        Some(c) => format!("Stopped (exit code {c})."),
                        None => "Stopped.".to_string(),
                    };
                    // A known problem with the game files reads as that, not as a crash (#341).
                    let reason = if kind == RunKind::Play && !asked && code.is_some_and(|c| c != 0) {
                        let lines: Vec<String> = self.logs.iter().rev().take(400).map(|(t, _)| t.clone()).collect::<Vec<_>>().into_iter().rev().collect();
                        flow::stop_reason(&lines)
                    } else {
                        None
                    };
                    self.stop_reason = reason.clone();
                    self.status = match &reason {
                        Some(r) => r.clone(),
                        None if self.crash_report.is_some() => "The game crashed - a report was saved.".to_string(),
                        None => note.clone(),
                    };
                    let what = if kind == RunKind::Play { "Game" } else { "World pipeline build" };
                    self.log(format!("{what} ended. {note}"), if code == Some(0) || asked { LogKind::Info } else { LogKind::Error });
                    if let Some(r) = reason {
                        self.log(r, LogKind::Error);
                    }
                }
                Message::Build(p) => self.build = Some(p),
                Message::BuildEnded(r) => {
                    self.running = None;
                    self.stop = None;
                    self.confirm_close = false;
                    let then_play = std::mem::take(&mut self.play_after_build);
                    let ok = r.is_ok();
                    match r {
                        Ok(note) => {
                            // Whatever the engine printed last, a finished build reads Done at 100%.
                            if let Some(b) = &mut self.build {
                                b.phase = b.phases;
                                b.name = "Done";
                                b.overall = 1.;
                                b.done = b.total;
                            }
                            if self.world_selected() {
                                // A cache an earlier launcher prepared has no record of its
                                // switches: it was prepared for the default set.
                                let had_default = prep::matches(&self.scarlett_cache(), &self.prep_stamp());
                                let written = prep::write(&self.scarlett_cache(), &self.prep_stamp()).and_then(|()| self.record_prepared_switches(had_default));
                                if let Err(e) = written {
                                    self.log(format!("Could not save the preparation stamp ({e}). The game starts now, but the next Play will prepare again. Check that the cache folder is writable."), LogKind::Error);
                                }
                            }
                            if self.world_selected() && self.local_selected() {
                                self.config.local_shaders_hash = self.shader_key();
                            } else if self.world_selected() {
                                self.config.world_shaders_hash = self.shader_key();
                            } else {
                                self.config.shaders_hash = self.runtime_hash.clone().unwrap_or_default();
                            }
                            self.save();
                            self.log(format!("Shader build ended. {note}"), LogKind::Info);
                            self.status = note;
                        }
                        Err(e) => {
                            self.log(format!("Shader build ended. {e}"), LogKind::Error);
                            self.status = e;
                        }
                    }
                    if then_play && (ok || self.prep_skip) {
                        if !ok {
                            self.log("Preparation skipped this time; shaders compile in game. The next Play prepares again.", LogKind::Info);
                        }
                        // The Play that follows a build never prepares again in the same chain, or
                        // a stamp that cannot be written would loop the preparation without end.
                        self.prep_skip = true;
                        self.start(RunKind::Play);
                    }
                    self.prep_skip = false;
                }
                Message::RuntimeReady(r) => match r {
                    Ok(found) => {
                        self.runtime_note = found.dir.display().to_string();
                        self.world_dir = found.world.is_some().then(|| found.dir.clone());
                        if found.world.is_some() {
                            let (tx, exe) = (self.tx.clone(), runtime::scarlett_exe());
                            std::thread::spawn(move || {
                                let _ = tx.send(Message::Translator(false, firstrun::fingerprint(&exe)));
                            });
                        }
                        self.world_hash = found.world;
                        self.runtime_hash = found.classic;
                        self.runtime_dir = Some(found.dir);
                    }
                    Err(e) => {
                        self.runtime_note = e;
                        self.log(self.runtime_note.clone(), LogKind::Error);
                    }
                },
                Message::UpdateFound(r) => match r {
                    Ok(Some(rel)) => {
                        self.log(format!("Update available: {} ({})", rel.version, rel.page), LogKind::Info);
                        self.update = Some(rel);
                    }
                    Ok(None) => self.update_note = format!("You have the newest launcher (v{VERSION})."),
                    Err(e) => self.update_note = format!("Could not check for updates: {e}"),
                },
                Message::UpdateProgress(got, total) => {
                    self.update_note = if total > 0 { format!("Downloading… {} of {}", game::human(got), game::human(total)) } else { format!("Downloading… {}", game::human(got)) };
                }
                Message::UpdateDone(r) => {
                    self.update_busy = false;
                    let restart = std::mem::take(&mut self.restart_after_update) && r.is_ok();
                    self.update_note = match r {
                        Ok(v) => format!("{v} downloaded and verified. It is used the next time you start the launcher (this version is kept for a rollback)."),
                        Err(e) => format!("Update failed: {e}"),
                    };
                    self.log(self.update_note.clone(), LogKind::Info);
                    if restart {
                        self.restart_into_update(ctx);
                    }
                }
                Message::Picked(p) => {
                    self.folder_busy = false;
                    if let Some(p) = p {
                        // `use_folder` clears the verify result when the folder changed.
                        self.use_folder(p);
                        if matches!(self.page, Page::Welcome | Page::Verify) && self.game_ok && self.verify.is_none() {
                            self.run_verify();
                        }
                    }
                }
                Message::PickedExe(p) => {
                    if let Some(p) = p {
                        self.config.local_exe = p.display().to_string();
                        self.config.runtime_mode = LOCAL.into();
                        self.save();
                        self.refresh_local();
                    }
                }
                Message::PickedPs5Save(p) => {
                    if let Some(p) = p {
                        self.saves_msg = match ps5save::import(&p, &cli::saves_dir()) {
                            Ok(said) => said,
                            Err(e) => format!("Failed to import the PS5 save: {e}"),
                        };
                        // The log can end up in a report: the picked file's folder stays out of it.
                        let said = match p.parent() {
                            Some(dir) if dir.as_os_str().len() > 3 => self.saves_msg.replace(&dir.display().to_string(), "<folder>"),
                            _ => self.saves_msg.clone(),
                        };
                        self.log(format!("Saves: {said}"), LogKind::Info);
                        self.refresh_saves();
                    }
                }
                Message::PickedCache(p) => {
                    if let Some(p) = p {
                        self.config.local_cache = p.display().to_string();
                        self.save();
                    }
                }
                Message::Local(hash, desc) => {
                    self.local_hash = hash;
                    self.local_desc = desc;
                }
                Message::Translator(local, t) => {
                    if local { self.local_translator = t } else { self.world_translator = t }
                }
                Message::GameFound(p) => {
                    if !self.found_games.contains(&p) {
                        self.found_games.push(p);
                    }
                    // the first one found is taken when no folder is set yet (Browse still changes it)
                    if !self.game_ok && self.found_games.len() == 1 {
                        self.use_folder(self.found_games[0].clone());
                        self.verify = None;
                        self.run_verify();
                    }
                }
                Message::SearchEnded(done) => {
                    self.search = None;
                    self.search_end = Some(done);
                }
                Message::Verified(generation, r) => {
                    self.verify_busy = false;
                    if generation != self.verify_gen {
                        // The folder changed while this check ran: its result is for the old one.
                        self.run_verify();
                        continue;
                    }
                    self.log(format!("Verify game files: {} problem(s){}", r.problems(), if r.pack_problem { "; pack\\ is incomplete or split" } else { "" }), if r.problems() > 0 { LogKind::Error } else { LogKind::Info });
                    self.verify = Some(r);
                }
                Message::Saves(r, native) => {
                    self.saves_busy = false;
                    self.saves_native = native;
                    if native {
                        self.backups = None;
                        if self.saves_msg.is_empty() {
                            self.saves_msg = "This runtime has no saves command. The launcher lists the save folders itself and backs them up before every Play.".into();
                        }
                    }
                    self.saves = Some(r);
                }
                Message::Backups(slot, r) => self.backups = Some((slot, r)),
                Message::SavesDone(r) => {
                    self.saves_busy = false;
                    self.saves_msg = match r {
                        Ok(t) => t.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("Done.").trim().to_string(),
                        Err(e) => format!("Failed: {e}"),
                    };
                    self.log(format!("Saves: {}", self.saves_msg), LogKind::Info);
                    let slot = self.backups.as_ref().map(|(s, _)| s.clone());
                    self.refresh_saves();
                    if let Some(s) = slot {
                        self.list_backups(&s);
                    }
                }
                Message::Crashes(r) => {
                    self.crashes_busy = false;
                    self.crashes = Some(r);
                }
                Message::Fill(idlefill::Event::Progress(n, t)) => self.fill_progress = Some((n, t)),
                Message::Fill(idlefill::Event::Ended(key, ended)) => {
                    // Made: written down even when the launcher stopped it as it ended.
                    if ended.filled() {
                        let _ = key.mark_filled();
                    }
                    // A fill this launcher stopped was written down by `stop_fill`.
                    if self.fill.as_ref().is_some_and(|f| f.key == key) {
                        let secs = self.fill.take().map_or(0, |f| f.started.elapsed().as_secs());
                        self.fill_progress = None;
                        self.fill_since = None;
                        if !ended.filled() && ended != idlefill::Ended::Stopped {
                            // Not again in this session: the next start of the launcher tries.
                            self.fill_failed = Some(key);
                        }
                        let (note, kind) = idlefill::ended_note(&ended, secs);
                        self.log(note, kind);
                    }
                }
                Message::RestHelp(exe, hash, has) => {
                    if self.rest_help.as_ref().is_some_and(|(e, h, _)| *e == exe && *h == hash) {
                        self.rest_help = Some((exe, hash, Some(has)));
                    }
                }
            }
            ctx.request_repaint();
        }
        self.idle_fill();
    }
}

/// A started run: the game in a job of its own (`tree`), or a build process alone.
enum Proc {
    Job(tree::Tree),
    Alone(std::process::Child),
}

impl Proc {
    fn child(&self) -> &std::process::Child {
        match self {
            Proc::Job(t) => &t.child,
            Proc::Alone(c) => c,
        }
    }

    fn child_mut(&mut self) -> &mut std::process::Child {
        match self {
            Proc::Job(t) => &mut t.child,
            Proc::Alone(c) => c,
        }
    }
}

/// Splits a byte stream into lines on \n and \r (progress lines are rewritten in place with \r).
pub fn split_lines(mut stream: Box<dyn Read + Send>, mut each: impl FnMut(String)) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut flush = |buf: &mut Vec<u8>| {
        if !buf.is_empty() {
            // Without colour codes, so the Logs page, the run log and the reports read cleanly.
            let text = perf::strip_ansi(&String::from_utf8_lossy(buf)).trim_end().to_string();
            buf.clear();
            if !text.trim().is_empty() {
                each(text);
            }
        }
    };
    while let Ok(n) = stream.read(&mut chunk) {
        if n == 0 {
            break;
        }
        for &b in &chunk[..n] {
            if b == b'\n' || b == b'\r' {
                flush(&mut buf);
            } else {
                buf.push(b);
            }
        }
    }
    flush(&mut buf);
}

/// Pulls progress out of runtime output: `  2600/26503 (718 s)`, `pipelines: 75 made`,
/// `... 27.2 fps over the last 300`.
fn parse_line(line: &str, tx: &Sender<Message>) {
    let t = line.trim();
    if let Some((done, total, secs)) = flow::parse_shader(t) {
        let _ = tx.send(Message::Shader { done, total, secs });
    }
    if let Some((done, left)) = flow::parse_pipelines_progress(t) {
        let _ = tx.send(Message::World { done, left });
    }
    if let Some(i) = t.find("pipelines:") {
        let n: String = t[i + 10..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = n.parse() {
            let _ = tx.send(Message::Pipelines(n));
        }
    }
    if let Some(f) = engine::parse_fps(t) {
        let _ = tx.send(Message::Fps(f));
    }
}

impl eframe::App for Launcher {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // opaque: a transparent window showed whatever was behind it when frames were late
        // (another D3D12 app holding the GPU); BG_000
        [14. / 255., 15. / 255., 18. / 255., 1.]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump(ctx);
        self.confirm_closing(ctx);
        self.follow_game(ctx);
        self.refresh_header(ctx);
        self.update_presence();
        self.draw(ctx);
        self.screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_fill("the launcher closes");
        self.stop_run();
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

fn icon() -> egui::IconData {
    match image::load_from_memory(include_bytes!("../assets/logo.png")).map(|i| i.to_rgba8()) {
        Ok(i) => egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() },
        Err(_) => egui::IconData::default(),
    }
}

/// Waits (up to 15 s) for the launcher that started this one to close ("Update now").
fn wait_for_previous() {
    let Some(pid) = std::env::args().find_map(|a| a.strip_prefix("--after=").and_then(|n| n.parse::<u32>().ok())) else { return };
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn WaitForSingleObject(h: isize, ms: u32) -> u32;
            fn CloseHandle(h: isize) -> i32;
        }
        // SAFETY: SYNCHRONIZE access to a process id; the handle is closed.
        unsafe {
            let h = OpenProcess(0x0010_0000, 0, pid);
            if h != 0 {
                WaitForSingleObject(h, 15_000);
                CloseHandle(h);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}

fn main() -> eframe::Result {
    wait_for_previous();
    // One launcher at a time: a second one would start a second game on the same cache and
    // saves, and overwrite the first one's settings. The screenshot mode is left out.
    if !std::env::args().any(|a| a.starts_with("--screenshot=")) && !single_instance() {
        return Ok(());
    }
    runtime::migrate_legacy_data();
    // A staged update (or a rollback) is swapped in at start; the new launcher then starts instead.
    if let Some(exe) = update::apply_pending() {
        // It waits for this one to end (`--after`), since this one still holds the launcher mutex.
        if Command::new(&exe).args(std::env::args().skip(1).filter(|a| !a.starts_with("--after="))).arg(format!("--after={}", std::process::id())).spawn().is_ok() {
            return Ok(());
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180., 660.])
            .with_icon(icon())
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(false),
        ..Default::default()
    };
    eframe::run_native("ScarlettPort", options, Box::new(|cc| Ok(Box::new(Launcher::new(cc)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_output_lines_lose_their_colour_codes() {
        // As the runtime prints it (see the reports in #51 and #56).
        let out = "\u{1b}[2m2026-11-26T23:38:37.414043Z\u{1b}[0m \u{1b}[33m WARN\u{1b}[0m \u{1b}[2mscarlett_gpu::draw\u{1b}[0m\u{1b}[2m:\u{1b}[0m uploaded again \u{1b}[3mslot\u{1b}[0m\u{1b}[2m=\u{1b}[0m33899\r\n\u{1b}[0m\n";
        let mut lines = Vec::new();
        split_lines(Box::new(std::io::Cursor::new(out.as_bytes().to_vec())), |l| lines.push(l));
        assert_eq!(lines, ["2026-11-26T23:38:37.414043Z  WARN scarlett_gpu::draw: uploaded again slot=33899"], "a line of only colour codes is dropped");
    }

    #[test]
    fn corrupt_settings_are_kept_and_defaults_used() {
        let d = std::env::temp_dir().join(format!("sp-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("launcher.json");
        let fresh = load_config(&p);
        assert_eq!(fresh.preset, presets::STABLE, "fresh install: defaults");
        assert!(fresh.auto_update && fresh.console_s && !fresh.wizard_done);
        std::fs::write(&p, br#"{"game_path": "D:/g", "preset": 3"#).unwrap();
        let c = load_config(&p);
        assert!(c.game_path.is_empty() && c.console_s);
        assert!(d.join("launcher.json.bad").is_file(), "the broken file is kept");
        // A second broken file does not overwrite the first one.
        std::fs::write(&p, b"{ second").unwrap();
        let _ = load_config(&p);
        assert_eq!(std::fs::read(d.join("launcher.json.bad")).unwrap(), br#"{"game_path": "D:/g", "preset": 3"#);
        let kept = std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("launcher.json.bad")).count();
        assert_eq!(kept, 2, "both broken files are kept");
        // The settings file is replaced whole, and no temporary file is left.
        write_atomically(&p, b"{}").unwrap();
        write_atomically(&p, br#"{"preset": "look"}"#).unwrap();
        assert_eq!(load_config(&p).preset, presets::LOOK);
        assert!(!std::fs::read_dir(&d).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".tmp-")));
        let mut c = Config::default();
        c.game_path = "D:/Spiele/Zoë's game".into();
        c.preset = presets::LOOK.into();
        c.tuning.overlay = true;
        std::fs::write(&p, serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        let back = load_config(&p);
        assert_eq!((back.game_path.as_str(), back.preset.as_str(), back.tuning.overlay), ("D:/Spiele/Zoë's game", presets::LOOK, true));
        std::fs::write(&p, b"{}").unwrap();
        assert!(load_config(&p).fallback_light, "missing fields take their defaults");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn wizard_resumes_at_its_step() {
        assert_eq!(super::resume_step(None, false), 0);
        assert_eq!(super::resume_step(Some(3), true), 3);
        assert_eq!(super::resume_step(Some(3), false), 1);
        assert_eq!(super::resume_step(Some(9), true), 4);
        let c: super::Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c.wizard_step, None);
    }

    #[test]
    fn world_saves_are_found_listed_and_backed_up() {
        let d = std::env::temp_dir().join(format!("sp-worldsaves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (data, root, empty) = (d.join("data"), d.join("backups"), d.join("empty"));
        std::fs::create_dir_all(data.join("7952987A/saves/0009000000000001/config/SLOT0")).unwrap();
        std::fs::write(data.join("7952987A/saves/0009000000000001/config/SLOT0/x"), b"abc").unwrap();
        std::fs::create_dir_all(data.join("7952987A/storage")).unwrap();
        std::fs::write(data.join("7952987A/storage/y"), b"de").unwrap();
        std::fs::create_dir_all(data.join("7952987A/temp")).unwrap();
        std::fs::write(data.join("7952987A/temp/big"), b"not a save").unwrap();
        std::fs::write(data.join("note.txt"), b"not a title folder").unwrap();
        std::fs::create_dir_all(&empty).unwrap();
        let owned = world_save_sources(&data);
        let names: Vec<&str> = owned.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["7952987A-saves", "7952987A-storage"]);
        let sources: Vec<(&str, PathBuf)> = owned.iter().map(|(n, p)| (n.as_str(), p.clone())).collect();
        let (dest, files, bytes) = saves::backup(&sources, &root, "2026-01-01_00-00-00").unwrap().unwrap();
        assert_eq!((files, bytes), (2, 5), "saves and storage, nothing else of the data folder");
        assert!(dest.join("7952987A-saves/0009000000000001/config/SLOT0/x").is_file());
        assert!(dest.join("7952987A-storage/y").is_file());
        // An empty data root, or one that is not there: nothing to back up, and no folder left.
        for none in [empty.clone(), d.join("missing")] {
            let owned = world_save_sources(&none);
            let sources: Vec<(&str, PathBuf)> = owned.iter().map(|(n, p)| (n.as_str(), p.clone())).collect();
            assert!(saves::backup(&sources, &root, "x").unwrap().is_none());
            assert!(!root.join("x").exists());
        }
        for i in 0..12 {
            std::fs::create_dir_all(root.join(format!("2026-02-{:02}_00-00-00", i + 1))).unwrap();
        }
        saves::prune(&root, saves::KEEP);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), saves::KEEP);
        // The same folders as a save list, for a runtime without a `saves` command.
        let slots = slots_from_folders(&data);
        assert_eq!(slots.len(), 1);
        assert_eq!((slots[0].title.as_str(), slots[0].users.len()), ("7952987A", 1));
        assert_eq!(slots[0].users[0].id, "0009000000000001");
        assert_eq!(slots[0].users[0].containers.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["SLOT0"]);
        assert!(slots_from_folders(&empty).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn f1_choices_win_over_the_launchers_defaults() {
        let f1 = parse_f1_settings("# saved by the menu\nSCARLETT_MNK=1\nSCARLETT_MNK=\nSCARLETT_PANEL=1\n\nnot a setting\n");
        assert_eq!(f1, [("SCARLETT_MNK".to_string(), String::new()), ("SCARLETT_PANEL".to_string(), "1".to_string())], "the last line of a name wins, an empty value is a choice");
        let none: Vec<(String, String)> = Vec::new();
        // The lines the menu still shows are left to it. The window is the launcher's.
        let env = vec![("SCARLETT_BVH_BUILDER", "1".to_string()), ("SCARLETT_PANEL", "1".to_string()), ("SCARLETT_MOUSE_STICK", "0".to_string()), ("SCARLETT_FULLSCREEN", "1".to_string())];
        assert_eq!(f1_decides(&env, &f1), ["SCARLETT_PANEL"]);
        assert!(f1_decides(&env, &none).is_empty());
        let saved = parse_f1_settings("SCARLETT_FULLSCREEN=\nSCARLETT_MNK=\nSCARLETT_BVH_BUILDER=\n");
        assert_eq!(f1_decides(&env, &saved), ["SCARLETT_BVH_BUILDER"]);
        // What the launcher owns goes on the command line whatever the menu saved.
        let sets = engine::set_args(&tuning::Tuning { dlss_model: "m".into(), ..Default::default() }.owned_sets());
        assert_eq!(sets, ["--set", "SCARLETT_LAUNCHER_SETTINGS=1", "--set", "SCARLETT_DLSS_PRESET=m"]);
    }

    #[test]
    fn the_player_name_switch_is_hidden_in_reports() {
        let key = firstrun::NAME_SWITCH;
        let line = format!("> D:\\rt\\scarlett.exe play D:\\game --set {key}=Max Power --set SCARLETT_PANEL=1\n  env: SCARLETT_LOG=warn {key}=Max Power\nnext line");
        let out = redact_name_switch(&line);
        assert!(!out.contains("Max") && !out.contains("Power"), "{out}");
        assert_eq!(out, format!("> D:\\rt\\scarlett.exe play D:\\game --set {key}=<player> --set SCARLETT_PANEL=1\n  env: SCARLETT_LOG=warn {key}=<player>\nnext line"));
        assert_eq!(redact_name_switch("nothing here"), "nothing here");
        assert_eq!(plain_path(std::path::Path::new(r"\\?\D:\Games\Dump")), r"D:\Games\Dump");
        assert_eq!(plain_path(std::path::Path::new(r"\\?\UNC\nas\share\Dump")), r"\\nas\share\Dump");
    }

    #[test]
    fn preparation_is_per_switch_set() {
        let none: Vec<(String, String)> = Vec::new();
        let off: Vec<(&'static str, String)> = vec![("SCARLETT_LOG", "warn".to_string())];
        let on = vec![("SCARLETT_BVH_BUILDER", "1".to_string())];
        assert_eq!(key_switch_text(&off, &none), "");
        assert_eq!(key_switch_text(&on, &none), "SCARLETT_BVH_BUILDER=1");
        // The F1 menu's saved choice is what the game runs with.
        let f1 = parse_f1_settings("SCARLETT_BVH_BUILDER=\nSCARLETT_EARLY_DEPTH=0\n");
        assert_eq!(key_switch_text(&on, &f1), "SCARLETT_EARLY_DEPTH=0");
        // Prepared with ray tracing off: on is not prepared. After a second preparation both are.
        let d = std::env::temp_dir().join(format!("sp-prepsw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let stamp = prep::Stamp { shaders: "translator:abc".into(), driver: "32.0".into(), cache_key: "stable|F:\\c".into() };
        // No record (an earlier launcher prepared it): the default set only.
        assert!(switches_prepared(prepared_switch_lines(&d, &stamp).as_deref(), ""));
        assert!(!switches_prepared(prepared_switch_lines(&d, &stamp).as_deref(), "SCARLETT_BVH_BUILDER=1"));
        std::fs::write(d.join(PREPARED_SWITCHES), format!("{}switches=\n", stamp.to_text())).unwrap();
        assert!(switches_prepared(prepared_switch_lines(&d, &stamp).as_deref(), ""));
        assert!(!switches_prepared(prepared_switch_lines(&d, &stamp).as_deref(), "SCARLETT_BVH_BUILDER=1"));
        std::fs::write(d.join(PREPARED_SWITCHES), format!("{}switches=\nswitches=SCARLETT_BVH_BUILDER=1\n", stamp.to_text())).unwrap();
        assert!(switches_prepared(prepared_switch_lines(&d, &stamp).as_deref(), ""));
        assert!(switches_prepared(prepared_switch_lines(&d, &stamp).as_deref(), "SCARLETT_BVH_BUILDER=1"));
        // A record for another stamp (a new driver) does not count.
        let other = prep::Stamp { driver: "33.0".into(), ..stamp.clone() };
        assert!(prepared_switch_lines(&d, &other).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn parse(s: &str) -> Vec<String> {
        let (tx, rx) = channel();
        parse_line(s, &tx);
        rx.try_iter()
            .map(|m| match m {
                Message::Shader { done, total, secs } => format!("shader {done}/{total} {secs}"),
                Message::Pipelines(n) => format!("pipes {n}"),
                Message::Fps(f) => format!("fps {f}"),
                _ => String::new(),
            })
            .collect()
    }

    #[test]
    fn parses_progress() {
        assert_eq!(parse("  2600/26503 (718 s)"), vec!["shader 2600/26503 718"]);
        assert_eq!(parse("pipelines: 75 made"), vec!["pipes 75"]);
        assert_eq!(parse("D3D12.X: 600 frames presented, 27.2 fps over the last 300"), vec!["fps 27.2"]);
        assert!(parse("hello world").is_empty());
    }
}
