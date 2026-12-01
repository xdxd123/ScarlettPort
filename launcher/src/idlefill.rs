//! The idle fill: once the cache is prepared, the rest of the title's pipelines
//! (`scarlett prepare --rest`: those Prepare did not make) are made while the launcher is open
//! and nothing runs. Play, Prepare or any other run stops it first (its whole process tree,
//! `tree`), and it starts again once the launcher has been idle for [`SETTLE`]; what was made
//! is kept (the engine skips it), so a stop costs only what was in progress. No user input is
//! read: idle means the launcher runs nothing.
use crate::prep::Stamp;
use crate::tree::Tree;
use crate::{LogKind, Message};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the launcher must have run nothing before the fill starts (not an input timer:
/// it lets the launcher's own start, or a game's end, settle first).
pub const SETTLE: Duration = Duration::from_secs(30);
/// Processes making pipelines at once. Most of the rest are mesh pipelines, which on AMD are
/// made one at a time across the processes of a run anyway; each process holds a device.
pub const JOBS: usize = 2;
/// Written in the preset's cache folder when the rest was made for a stamp and switches.
pub const FILLED: &str = "rest-filled.txt";
/// The engine's output of the last fill, in the preset's cache folder (kept out of the
/// launcher's log, so a report's last lines stay the game's).
pub const LOG: &str = "idle-fill.log";
/// How long a stopped fill's processes may take to end.
const STOP_WAIT: Duration = Duration::from_secs(5);
/// The switches that decide which pipelines a run leaves out (`make::left_out`).
const LEFT_OUT_SWITCHES: [&str; 3] = ["SCARLETT_BVH_BUILDER", "SCARLETT_RT_RESOLVE", "SCARLETT_ACTIVATE_RAYS"];

/// What a fill is for: the engine, the preset's cache, what it was prepared for and the
/// switches that decide what a run leaves out. Another one stops a running fill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub exe: PathBuf,
    pub cache: PathBuf,
    pub stamp: Stamp,
    pub switches: String,
}

impl Key {
    pub fn new(exe: PathBuf, cache: PathBuf, stamp: Stamp, env: &[(&str, String)]) -> Key {
        Key { exe, cache, stamp, switches: switches(env) }
    }

    fn switches_line(&self) -> String {
        format!("switches={}", self.switches)
    }

    /// The rest was made for this key: the file holds its stamp, then a line for each set of
    /// switches the rest was made with (so turning Ray tracing off and on again does not fill
    /// again).
    pub fn filled(&self) -> bool {
        let stamp = self.stamp.to_text();
        std::fs::read_to_string(self.cache.join(FILLED)).is_ok_and(|t| t.strip_prefix(&stamp).is_some_and(|rest| rest.lines().any(|l| l == self.switches_line())))
    }

    /// Writes down that the rest was made for this key; another stamp's lines are dropped.
    pub fn mark_filled(&self) -> std::io::Result<()> {
        let stamp = self.stamp.to_text();
        let path = self.cache.join(FILLED);
        let mut lines: Vec<String> = std::fs::read_to_string(&path).ok().and_then(|t| t.strip_prefix(&stamp).map(|r| r.lines().filter(|l| l.starts_with("switches=")).map(str::to_string).collect())).unwrap_or_default();
        if !lines.contains(&self.switches_line()) {
            lines.push(self.switches_line());
        }
        std::fs::write(path, format!("{stamp}{}\n", lines.join("\n")))
    }
}

/// `SCARLETT_BVH_BUILDER=1 SCARLETT_RT_RESOLVE= SCARLETT_ACTIVATE_RAYS=` from a run's
/// environment.
pub fn switches(env: &[(&str, String)]) -> String {
    LEFT_OUT_SWITCHES
        .iter()
        .map(|k| format!("{k}={}", env.iter().rev().find(|(e, _)| e == k).map_or("", |(_, v)| v.as_str())))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a fill can run now, apart from the settle time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    /// Settings, Options: on.
    pub on: bool,
    /// The launcher runs nothing (no game, no preparation).
    pub idle: bool,
    /// The World engine is selected and found, and the game folder is set.
    pub ready: bool,
    /// The preset's cache is prepared for this engine, driver and preset.
    pub prepared: bool,
    /// The engine has `prepare --rest`.
    pub has_rest: bool,
    /// The rest was made already for this key.
    pub filled: bool,
    /// A fill for this key failed or left some for later in this session.
    pub failed: bool,
    /// On AC power, or the fill may run on battery too.
    pub power: bool,
}

impl Inputs {
    pub fn could(&self) -> bool {
        self.on && self.idle && self.ready && self.prepared && self.has_rest && !self.filled && !self.failed && self.power
    }
}

/// True once a fill could run for [`SETTLE`] without a break; `since` is when that began.
pub fn due(could: bool, since: &mut Option<Instant>, now: Instant) -> bool {
    if !could {
        *since = None;
        return false;
    }
    now.saturating_duration_since(*since.get_or_insert(now)) >= SETTLE
}

/// `prepare --help` lists `--rest`.
pub fn has_rest(help: &str) -> bool {
    help.split(|c: char| c.is_whitespace() || c == ',').any(|w| w == "--rest")
}

/// Whether the engine `exe` has `prepare --rest` (runs `exe prepare --help`).
pub fn engine_has_rest(exe: &Path) -> bool {
    let mut cmd = Command::new(exe);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.args(["prepare", "--help"]).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.output().is_ok_and(|o| has_rest(&String::from_utf8_lossy(&o.stdout)))
}

/// Whether the PC runs on AC power, from GetSystemPowerStatus's ACLineStatus (None: the call
/// failed). Only 0 is on battery; 1 is on AC, 255 not known (most desktops).
pub fn ac_power(line: Option<u8>) -> bool {
    line != Some(0)
}

#[cfg(windows)]
pub fn on_ac() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: a struct for the call to fill.
    let ok = unsafe { GetSystemPowerStatus(&mut s) } != 0;
    ac_power(ok.then_some(s.ACLineStatus))
}

#[cfg(not(windows))]
pub fn on_ac() -> bool {
    true
}

/// `prepare rest left 12` -> 12.
pub fn parse_left(line: &str) -> Option<u64> {
    line.trim().strip_prefix("prepare rest left ")?.trim().parse().ok()
}

/// How a fill ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The engine ended by itself: its exit code, and how many it left (its last line).
    Exited { code: Option<i32>, left: Option<u64> },
    /// Stopped by the launcher.
    Stopped,
    /// It did not start.
    Failed(String),
}

impl Ended {
    /// Everything was made: the key is marked filled.
    pub fn filled(&self) -> bool {
        matches!(self, Ended::Exited { code: Some(0), left: Some(0) })
    }
}

/// What the fill thread tells the launcher.
pub enum Event {
    /// Pipelines told of so far, and of how many.
    Progress(u64, u64),
    Ended(Key, Ended),
}

/// The fill's process tree while it runs, and whether the launcher stopped it. A tree is
/// started, and taken and killed, only with this locked, so a [`Handle::stop`] that returns has
/// seen every process of the fill end (or, before the start, kept it from starting).
#[derive(Default)]
struct Slot {
    tree: Option<Tree>,
    stopped: bool,
    /// The engine process's id once started (for the tests).
    #[cfg(test)]
    pid: Option<u32>,
}

/// A running fill.
pub struct Handle {
    pub key: Key,
    pub started: Instant,
    slot: Arc<Mutex<Slot>>,
}

impl Handle {
    /// Stops it: every process of it is killed, and waited for (at most [`STOP_WAIT`]). False
    /// when some had not ended by then.
    pub fn stop(&self) -> bool {
        let mut slot = lock(&self.slot);
        slot.stopped = true;
        slot.tree.take().is_none_or(|mut t| t.kill_and_wait(STOP_WAIT))
    }
}

fn lock(m: &Mutex<Slot>) -> std::sync::MutexGuard<'_, Slot> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts `exe prepare --rest --jobs JOBS` in `runtime` with `env` (Play's environment) on a
/// thread of its own; its lines go to [`LOG`] in the key's cache folder.
pub fn start(key: Key, runtime: PathBuf, env: Vec<(&'static str, String)>, tx: Sender<Message>) -> Handle {
    let mut cmd = Command::new(&key.exe);
    cmd.current_dir(runtime).args(["prepare", "--rest", "--jobs", &JOBS.to_string()]);
    for (k, v) in &env {
        crate::runtime::set_switch(&mut cmd, k, v);
    }
    start_with(key, cmd, tx)
}

/// [`start`] with the command made.
fn start_with(key: Key, cmd: Command, tx: Sender<Message>) -> Handle {
    let slot = Arc::new(Mutex::new(Slot::default()));
    let handle = Handle { key: key.clone(), started: Instant::now(), slot: slot.clone() };
    std::thread::spawn(move || {
        let ended = run(&key, cmd, &slot, &tx);
        let _ = tx.send(Message::Fill(Event::Ended(key, ended)));
    });
    handle
}

fn run(key: &Key, mut cmd: Command, slot: &Mutex<Slot>, tx: &Sender<Message>) -> Ended {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let mut log = std::fs::File::create(key.cache.join(LOG)).ok();
    let (ltx, lrx) = channel::<String>();
    {
        let mut s = lock(slot);
        if s.stopped {
            return Ended::Stopped;
        }
        let mut spawned = match Tree::spawn(&mut cmd, crate::shaderbuild::BUILD_FLAGS) {
            Ok(t) => t,
            Err(e) => return Ended::Failed(format!("could not start {}: {e}", key.exe.display())),
        };
        // (The tests widen the time between the start and the tree being kept.)
        #[cfg(test)]
        std::thread::sleep(Duration::from_millis(tests::SPAWN_PAUSE_MS.load(std::sync::atomic::Ordering::Relaxed)));
        for out in [spawned.child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>), spawned.child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>)].into_iter().flatten() {
            let ltx = ltx.clone();
            std::thread::spawn(move || crate::split_lines(out, |l| {
                let _ = ltx.send(l);
            }));
        }
        #[cfg(test)]
        {
            s.pid = Some(spawned.child.id());
        }
        s.tree = Some(spawned);
    }
    drop(ltx);
    let (mut left, mut code) = (None, None);
    // When the engine process ended: its output is read until it closes, or for a moment
    // more (a process it started may still hold it).
    let mut exited: Option<Instant> = None;
    let mut told: Option<Instant> = None;
    loop {
        match lrx.recv_timeout(Duration::from_millis(250)) {
            Ok(l) => {
                if let Some(f) = &mut log {
                    let _ = writeln!(f, "{l}");
                }
                if let Some(n) = parse_left(&l) {
                    left = Some(n);
                }
                if let Some((_, n, t)) = crate::engine::parse_prepare_named(&l).filter(|(s, _, _)| *s == "rest") {
                    if told.is_none_or(|at| at.elapsed() >= Duration::from_secs(1)) || n == t {
                        told = Some(Instant::now());
                        let _ = tx.send(Message::Fill(Event::Progress(n, t)));
                    }
                }
                continue;
            }
            // Both outputs closed: the process tree has ended or was killed.
            Err(RecvTimeoutError::Disconnected) if exited.is_some() => break,
            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(50)),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if exited.is_some_and(|at| at.elapsed() >= Duration::from_secs(2)) {
            break;
        }
        let mut s = lock(slot);
        match s.tree.as_mut() {
            // Stopped; after the engine ended by itself, what it said still counts.
            None if exited.is_some() => return Ended::Exited { code, left },
            None => return Ended::Stopped,
            Some(t) if exited.is_none() => {
                if let Ok(Some(status)) = t.child.try_wait() {
                    code = status.code();
                    exited = Some(Instant::now());
                }
            }
            Some(_) => {}
        }
    }
    // Ended by itself: what it started ends with its job (with the slot locked, so a stop
    // meanwhile waits for it).
    let mut s = lock(slot);
    if let Some(mut t) = s.tree.take() {
        t.kill_and_wait(STOP_WAIT);
    }
    Ended::Exited { code, left }
}

/// The launcher's log line for how a fill ended.
pub fn ended_note(e: &Ended, secs: u64) -> (String, LogKind) {
    let took = crate::flow::duration(secs);
    match e {
        Ended::Exited { code: Some(0), left: Some(0) } => (format!("Idle fill: the remaining pipelines are made ({took}); details in {LOG}."), LogKind::Info),
        Ended::Exited { code: Some(0), left: Some(n) } => (format!("Idle fill: ended after {took} with {n} pipelines not made (the next start of the launcher tries again); details in {LOG}."), LogKind::Info),
        Ended::Exited { code, .. } => {
            let how = code.map_or_else(|| "with no exit code".to_string(), |c| format!("with exit code {c}"));
            (format!("Idle fill: the engine ended {how} after {took}; not tried again until the launcher starts again. Details in {LOG}."), LogKind::Error)
        }
        Ended::Stopped => (format!("Idle fill: stopped after {took}; it resumes when nothing runs."), LogKind::Info),
        Ended::Failed(why) => (format!("Idle fill: {why}"), LogKind::Error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How long a fill waits after starting its process before it keeps its tree.
    pub static SPAWN_PAUSE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn all() -> Inputs {
        Inputs { on: true, idle: true, ready: true, prepared: true, has_rest: true, filled: false, failed: false, power: true }
    }

    #[test]
    fn a_fill_could_run_only_when_everything_holds() {
        assert!(all().could());
        for off in [
            Inputs { on: false, ..all() },
            Inputs { idle: false, ..all() },
            Inputs { ready: false, ..all() },
            Inputs { prepared: false, ..all() },
            Inputs { has_rest: false, ..all() },
            Inputs { filled: true, ..all() },
            Inputs { failed: true, ..all() },
            Inputs { power: false, ..all() },
        ] {
            assert!(!off.could(), "{off:?}");
        }
    }

    #[test]
    fn a_fill_is_due_after_the_settle_time_without_a_break() {
        let t0 = Instant::now();
        let mut since = None;
        assert!(!due(true, &mut since, t0));
        assert!(!due(true, &mut since, t0 + SETTLE - Duration::from_secs(1)));
        assert!(due(true, &mut since, t0 + SETTLE));
        // A break (a run, a setting) starts the time again.
        assert!(!due(false, &mut since, t0 + SETTLE));
        assert_eq!(since, None);
        assert!(!due(true, &mut since, t0 + SETTLE + Duration::from_secs(1)));
        assert!(due(true, &mut since, t0 + SETTLE * 2 + Duration::from_secs(1)));
    }

    fn stamp(driver: &str) -> Stamp {
        Stamp { shaders: "translator:ab".into(), driver: driver.into(), cache_key: "stable|F:/c".into() }
    }

    #[test]
    fn filled_is_kept_per_stamp_and_switches() {
        let d = std::env::temp_dir().join(format!("sp-fill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let env = vec![("SCARLETT_CACHE_DIR", "x".to_string())];
        let k = Key::new("s.exe".into(), d.clone(), stamp("1"), &env);
        assert!(!k.filled(), "nothing written yet");
        k.mark_filled().unwrap();
        assert!(k.filled());
        assert!(!Key::new("s.exe".into(), d.clone(), stamp("2"), &env).filled(), "another driver");
        let rt = vec![("SCARLETT_BVH_BUILDER", "1".to_string())];
        assert!(!Key::new("s.exe".into(), d.clone(), stamp("1"), &rt).filled(), "ray tracing turned on");
        // Made with it too: both are kept, until another stamp.
        let k_rt = Key::new("s.exe".into(), d.clone(), stamp("1"), &rt);
        k_rt.mark_filled().unwrap();
        assert!(k.filled() && k_rt.filled());
        k_rt.mark_filled().unwrap();
        assert_eq!(std::fs::read_to_string(d.join(FILLED)).unwrap().lines().count(), 5, "a set of switches once");
        let k2 = Key::new("s.exe".into(), d.clone(), stamp("2"), &env);
        k2.mark_filled().unwrap();
        assert!(k2.filled() && !k.filled() && !k_rt.filled(), "a new stamp drops the old one's");
        std::fs::write(d.join(FILLED), "garbage").unwrap();
        assert!(!k.filled(), "a corrupt file means not filled");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_switches_are_those_that_leave_pipelines_out() {
        assert_eq!(switches(&[]), "SCARLETT_BVH_BUILDER= SCARLETT_RT_RESOLVE= SCARLETT_ACTIVATE_RAYS=");
        let env = vec![("SCARLETT_BVH_BUILDER", "0".to_string()), ("SCARLETT_HDR", "1".to_string()), ("SCARLETT_BVH_BUILDER", "1".to_string())];
        // The last setting of a switch counts, as for the engine's environment.
        assert_eq!(switches(&env), "SCARLETT_BVH_BUILDER=1 SCARLETT_RT_RESOLVE= SCARLETT_ACTIVATE_RAYS=");
    }

    #[test]
    fn the_engine_says_what_it_left_and_whether_it_has_the_rest() {
        assert_eq!(parse_left("prepare rest left 0"), Some(0));
        assert_eq!(parse_left("  prepare rest left 12 "), Some(12));
        assert_eq!(parse_left("prepare progress rest 1 2"), None);
        assert!(Ended::Exited { code: Some(0), left: Some(0) }.filled());
        assert!(!Ended::Exited { code: Some(0), left: Some(3) }.filled());
        assert!(!Ended::Exited { code: Some(0), left: None }.filled(), "no end line: not known to be made");
        assert!(!Ended::Exited { code: Some(1), left: Some(0) }.filled());
        assert!(!Ended::Stopped.filled());
        let help = "Usage: scarlett prepare [OPTIONS]\n\nOptions:\n      --jobs <JOBS>  Threads\n      --all          Also every other pipeline\n      --rest         Only the pipelines of the title's records not made yet\n  -h, --help\n";
        assert!(has_rest(help));
        assert!(!has_rest("Options:\n      --jobs <JOBS>\n      --all   not the --restless kind\n"));
    }

    #[test]
    fn only_a_known_battery_state_keeps_the_fill_off() {
        assert!(ac_power(Some(1)));
        assert!(!ac_power(Some(0)));
        assert!(ac_power(Some(255)), "not known (most desktops)");
        assert!(ac_power(None), "the call failed");
    }

    /// A stand-in for the engine: writes its id to `pids` in the folder SP_FILL_ENGINE names,
    /// starts a process that does the same (in a job of its own, as warm's are) and waits.
    #[test]
    #[ignore = "started by a_stopped_fill_has_no_process_left"]
    fn a_fake_engine() {
        let Some(dir) = std::env::var_os("SP_FILL_ENGINE").or_else(|| std::env::var_os("SP_FILL_CHILD")) else { return };
        let note = |what: &str| {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(Path::new(&dir).join("pids")).unwrap();
            let _ = writeln!(f, "{what} {}", std::process::id());
        };
        if std::env::var_os("SP_FILL_ENGINE").is_some() {
            note("engine");
            let mut c = Command::new(std::env::current_exe().unwrap());
            c.args(["--ignored", "--exact", "--test-threads=1", "idlefill::tests::a_fake_engine"]).env_remove("SP_FILL_ENGINE").env("SP_FILL_CHILD", &dir);
            let mut child = Tree::spawn(&mut c, 0).unwrap();
            let _ = child.child.wait();
        } else {
            note("child");
            std::thread::sleep(Duration::from_secs(120));
        }
    }

    /// Whether process `id` still runs.
    #[cfg(windows)]
    fn alive(id: u32) -> bool {
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        // SAFETY: a process id; only waited on, then closed.
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) };
        if h.is_null() {
            return false;
        }
        // SAFETY: a live handle.
        let running = unsafe { WaitForSingleObject(h, 0) } == WAIT_TIMEOUT;
        // SAFETY: as above.
        unsafe { CloseHandle(h) };
        running
    }

    /// However soon after its start a fill is stopped (before its process starts, while it
    /// starts, while it runs), no process of it runs once `stop` has returned: what Play waits
    /// for before the game starts.
    #[cfg(windows)]
    #[test]
    fn a_stopped_fill_has_no_process_left() {
        let base = std::env::temp_dir().join(format!("sp-fill-stop-{}", std::process::id()));
        for (round, ms) in [0u64, 0, 1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000].into_iter().enumerate() {
            let dir = base.join(round.to_string());
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let key = Key::new(std::env::current_exe().unwrap(), dir.clone(), stamp("1"), &[]);
            let mut cmd = Command::new(&key.exe);
            cmd.args(["--ignored", "--exact", "--test-threads=1", "idlefill::tests::a_fake_engine"]).env("SP_FILL_ENGINE", &dir);
            let (tx, rx) = std::sync::mpsc::channel();
            let fill = start_with(key, cmd, tx);
            std::thread::sleep(Duration::from_millis(ms));
            assert!(fill.stop(), "round {round}: processes left after the stop's wait");
            if let Some(id) = lock(&fill.slot).pid {
                assert!(!alive(id), "round {round} ({ms} ms): the fill's engine process {id} runs after stop returned");
            }
            let pids = std::fs::read_to_string(dir.join("pids")).unwrap_or_default();
            for (what, id) in pids.lines().filter_map(|l| l.split_once(' ')).filter_map(|(w, n)| Some((w, n.trim().parse::<u32>().ok()?))) {
                assert!(!alive(id), "round {round} ({ms} ms): the fill's {what} {id} runs after stop returned");
            }
            // The fill thread reports the end.
            let ended = rx.recv_timeout(Duration::from_secs(10)).expect("no end reported");
            assert!(matches!(ended, Message::Fill(Event::Ended(_, Ended::Stopped | Ended::Exited { .. }))), "round {round}");
        }
        // A stop while the process starts (made 300 ms long here) waits for it, then kills it.
        SPAWN_PAUSE_MS.store(300, std::sync::atomic::Ordering::Relaxed);
        let dir = base.join("slow");
        std::fs::create_dir_all(&dir).unwrap();
        let key = Key::new(std::env::current_exe().unwrap(), dir.clone(), stamp("1"), &[]);
        let mut cmd = Command::new(&key.exe);
        cmd.args(["--ignored", "--exact", "--test-threads=1", "idlefill::tests::a_fake_engine"]).env("SP_FILL_ENGINE", &dir);
        let (tx, _rx) = std::sync::mpsc::channel();
        let fill = start_with(key, cmd, tx);
        std::thread::sleep(Duration::from_millis(100));
        assert!(fill.stop());
        SPAWN_PAUSE_MS.store(0, std::sync::atomic::Ordering::Relaxed);
        let id = lock(&fill.slot).pid.expect("the process was started before the stop");
        assert!(!alive(id), "the fill's engine process {id} runs after a stop made while it started");
        // The later rounds got as far as the child, so the stop was tried on a whole tree.
        let last = std::fs::read_to_string(base.join("12").join("pids")).unwrap_or_default();
        assert!(last.contains("child "), "the slowest round started no child: {last}");
        let _ = std::fs::remove_dir_all(&base);
    }
}
