//! An engine process and every process it starts, in a job object of its own.
//!
//! `scarlett prepare` and the idle fill start processes of their own (warm's, which make the
//! pipelines). Suspending or killing only the engine process leaves those running: a paused
//! Prepare went on compiling until their output pipes were full, then held their devices for
//! the whole pause, and a stopped fill's processes ended only once the engine's own job closed,
//! with nothing to wait on before the game started. In a job, all of them are suspended, killed
//! and waited for together, and they end with the launcher however it ends (the job kills what
//! is in it when its last handle closes; the launcher holds the only one). The engine's own job
//! for its processes nests inside this one.
use std::process::{Child, Command};
use std::time::{Duration, Instant};

pub struct Tree {
    pub child: Child,
    /// None where no job could be made or the process not put in one: it then runs alone.
    job: Option<sys::Handle>,
    /// What [`Tree::suspend`] suspended: the engine process first, then the others of its job.
    held: Option<Vec<sys::Handle>>,
}

impl Tree {
    /// Starts `cmd` with the creation `flags` in a job of its own (suspended, put in the job,
    /// then let run, so nothing runs outside it).
    pub fn spawn(cmd: &mut Command, flags: u32) -> std::io::Result<Tree> {
        sys::set_flags(cmd, flags | sys::CREATE_SUSPENDED);
        let mut child = cmd.spawn()?;
        let job = sys::job_for(&child);
        if !sys::let_run(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::other("the engine process was started suspended and could not run"));
        }
        Ok(Tree { child, job, held: None })
    }

    /// Whether the processes it starts are in its job too.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn in_job(&self) -> bool {
        self.job.is_some()
    }

    /// Processes still running in the tree (without a job: the engine process alone).
    pub fn running(&mut self) -> u32 {
        match &self.job {
            Some(job) => sys::active(job),
            None => u32::from(matches!(self.child.try_wait(), Ok(None))),
        }
    }

    /// Suspends every process of the tree: the engine's first, so it starts no more, then the
    /// others in its job. True when the engine process is suspended.
    pub fn suspend(&mut self) -> bool {
        if self.held.is_some() {
            return true;
        }
        let Some(me) = sys::reopen(&self.child) else { return false };
        if !sys::suspend(&me) {
            return false;
        }
        let mut held = vec![me];
        if let Some(job) = &self.job {
            let mine = self.child.id();
            held.extend(sys::ids(job).into_iter().filter(|&id| id != mine).filter_map(|id| sys::open_in(job, id)).filter(sys::suspend));
        }
        self.held = Some(held);
        true
    }

    /// Resumes what [`Tree::suspend`] suspended: the others first, so that what they said
    /// meanwhile is there when the engine process looks, then the engine process.
    pub fn resume(&mut self) {
        if let Some(held) = self.held.take() {
            for h in held.iter().rev() {
                sys::resume(h);
            }
        }
    }

    /// Kills every process of the tree and waits, at most `limit` (also for the engine process,
    /// which a thread held in a driver call can keep from ending), until none runs. True when
    /// none does.
    pub fn kill_and_wait(&mut self, limit: Duration) -> bool {
        // The job's count reaches 0 before its processes have quite ended (seen when they were
        // killed as they started): each is waited for as well.
        let mut each = Vec::new();
        if let Some(job) = &self.job {
            each = sys::ids(job).into_iter().filter_map(|id| sys::open_in(job, id)).collect();
            sys::terminate(job);
        }
        let _ = self.child.kill();
        self.held = None;
        let until = Instant::now() + limit;
        loop {
            each.retain(|h| !sys::ended(h));
            if self.running() == 0 && each.is_empty() && matches!(self.child.try_wait(), Ok(Some(_))) {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        // Resumed, so that a process without a job is not left suspended; closing the job's
        // handle (the field, after this) kills what is in it.
        self.resume();
    }
}

#[cfg(windows)]
mod sys {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation,
        QueryInformationJobObject, SetInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME, PROCESS_SYNCHRONIZE};
    pub use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;

    /// A handle closed when dropped.
    pub struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: a handle this owns, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    // SAFETY: kernel handles may be used and closed from any thread.
    unsafe impl Send for Handle {}

    #[link(name = "ntdll")]
    extern "system" {
        fn NtSuspendProcess(h: HANDLE) -> i32;
        fn NtResumeProcess(h: HANDLE) -> i32;
    }

    pub fn set_flags(cmd: &mut std::process::Command, flags: u32) {
        cmd.creation_flags(flags);
    }

    pub fn let_run(child: &std::process::Child) -> bool {
        // SAFETY: the handle of a process we started and have not waited on.
        unsafe { NtResumeProcess(child.as_raw_handle() as HANDLE) >= 0 }
    }

    pub fn suspend(h: &Handle) -> bool {
        // SAFETY: a live process handle with PROCESS_SUSPEND_RESUME.
        unsafe { NtSuspendProcess(h.0) >= 0 }
    }

    pub fn resume(h: &Handle) -> bool {
        // SAFETY: as above.
        unsafe { NtResumeProcess(h.0) >= 0 }
    }

    /// A job that kills its processes when its handle closes, with `child` in it.
    pub fn job_for(child: &std::process::Child) -> Option<Handle> {
        // SAFETY: no security attributes (not inherited), no name.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return None;
        }
        let job = Handle(job);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: a live job; the buffer and size describe the limits.
        let set = unsafe { SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) };
        // SAFETY: a live job and the handle of a process we started.
        (set != 0 && unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) } != 0).then_some(job)
    }

    /// The child's process, opened again with the right to suspend it.
    pub fn reopen(child: &std::process::Child) -> Option<Handle> {
        // SAFETY: a process id; the handle is owned by the result.
        let h = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, 0, child.id()) };
        (!h.is_null()).then(|| Handle(h))
    }

    /// Process `id`, if it is still one of `job`'s.
    pub fn open_in(job: &Handle, id: u32) -> Option<Handle> {
        // SAFETY: a process id; the handle is owned by the result.
        let h = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, id) };
        if h.is_null() {
            return None;
        }
        let h = Handle(h);
        let mut inside = 0;
        // SAFETY: live handles; `inside` is written.
        (unsafe { IsProcessInJob(h.0, job.0, &mut inside) } != 0 && inside != 0).then_some(h)
    }

    /// The ids of the processes in `job` (at most 1,024).
    pub fn ids(job: &Handle) -> Vec<u32> {
        /// JOBOBJECT_BASIC_PROCESS_ID_LIST with room for 1,024 ids.
        #[repr(C)]
        struct List {
            assigned: u32,
            listed: u32,
            ids: [usize; 1024],
        }
        let mut list = List { assigned: 0, listed: 0, ids: [0; 1024] };
        // SAFETY: a live job; the buffer and its size.
        let ok = unsafe { QueryInformationJobObject(job.0, JobObjectBasicProcessIdList, (&raw mut list).cast(), size_of::<List>() as u32, std::ptr::null_mut()) };
        if ok == 0 {
            return Vec::new();
        }
        let _ = list.assigned;
        list.ids[..(list.listed as usize).min(1024)].iter().map(|&id| id as u32).collect()
    }

    pub fn active(job: &Handle) -> u32 {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: a live job; the buffer and its size.
        let ok = unsafe { QueryInformationJobObject(job.0, JobObjectBasicAccountingInformation, (&raw mut info).cast(), size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32, std::ptr::null_mut()) };
        if ok == 0 {
            0
        } else {
            info.ActiveProcesses
        }
    }

    /// The process has ended.
    pub fn ended(h: &Handle) -> bool {
        // SAFETY: a live process handle with PROCESS_SYNCHRONIZE.
        (unsafe { WaitForSingleObject(h.0, 0) }) == windows_sys::Win32::Foundation::WAIT_OBJECT_0
    }

    pub fn terminate(job: &Handle) {
        // SAFETY: a live job.
        unsafe { TerminateJobObject(job.0, 1) };
    }
}

#[cfg(not(windows))]
mod sys {
    pub struct Handle;
    pub const CREATE_SUSPENDED: u32 = 0;
    pub fn set_flags(_: &mut std::process::Command, _: u32) {}
    pub fn let_run(_: &std::process::Child) -> bool {
        true
    }
    pub fn suspend(_: &Handle) -> bool {
        false
    }
    pub fn resume(_: &Handle) -> bool {
        false
    }
    pub fn job_for(_: &std::process::Child) -> Option<Handle> {
        None
    }
    pub fn reopen(_: &std::process::Child) -> Option<Handle> {
        None
    }
    pub fn open_in(_: &Handle, _: u32) -> Option<Handle> {
        None
    }
    pub fn ids(_: &Handle) -> Vec<u32> {
        Vec::new()
    }
    pub fn active(_: &Handle) -> u32 {
        0
    }
    pub fn ended(_: &Handle) -> bool {
        true
    }
    pub fn terminate(_: &Handle) {}
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    use std::sync::mpsc::Receiver;

    /// This test binary running one of the ignored tests below, with `switch` set.
    fn this(test: &str, switch: &str) -> Command {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args(["--ignored", "--exact", "--nocapture", "--test-threads=1", test]).env(switch, "1");
        c
    }

    /// The engine's part: starts a process counting on the same output (as warm's processes
    /// are to the launcher, a grandchild) in a job of its own, nested in the tree's as the
    /// engine's (`scarlett_core::job`) is, and waits for it.
    #[test]
    #[ignore = "started by the tests below"]
    fn a_parent_of_a_counter() {
        if std::env::var_os("SP_TREE_PARENT").is_some() {
            let mut c = this("tree::tests::a_counter", "SP_TREE_CHILD");
            c.env_remove("SP_TREE_PARENT");
            let mut nested = Tree::spawn(&mut c, 0).unwrap();
            assert!(nested.in_job(), "a job nested in the tree's");
            let _ = nested.child.wait();
        }
    }

    #[test]
    #[ignore = "started by a_parent_of_a_counter"]
    fn a_counter() {
        if std::env::var_os("SP_TREE_CHILD").is_some() {
            let mut n = 0u64;
            loop {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "count {n}");
                let _ = out.flush();
                drop(out);
                n += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    /// A counting tree, once the grandchild counts.
    fn started() -> (Tree, Receiver<u64>) {
        let mut c = this("tree::tests::a_parent_of_a_counter", "SP_TREE_PARENT");
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut tree = Tree::spawn(&mut c, 0x0800_0000).unwrap();
        let out = tree.child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(n) = l.trim().strip_prefix("count ").and_then(|n| n.parse().ok()) {
                    let _ = tx.send(n);
                }
            }
        });
        rx.recv_timeout(Duration::from_secs(60)).expect("the grandchild did not start");
        (tree, rx)
    }

    /// Nothing more comes once what was on its way has been read.
    fn quiet(rx: &Receiver<u64>) -> bool {
        std::thread::sleep(Duration::from_millis(500));
        while rx.try_recv().is_ok() {}
        rx.recv_timeout(Duration::from_millis(1000)).is_err()
    }

    #[test]
    fn a_tree_is_killed_with_every_process_in_it() {
        let (mut tree, rx) = started();
        assert!(tree.in_job());
        assert!(tree.running() >= 2, "the parent and its child are in the job");
        assert!(tree.kill_and_wait(Duration::from_secs(10)));
        assert_eq!(tree.running(), 0);
        assert!(quiet(&rx), "the grandchild outlived the kill");
    }

    #[test]
    fn a_suspended_tree_stops_its_grandchildren_too() {
        let (mut tree, rx) = started();
        assert!(tree.suspend());
        assert!(quiet(&rx), "the grandchild kept counting while suspended");
        tree.resume();
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_ok(), "the grandchild did not go on after resume");
        assert!(tree.kill_and_wait(Duration::from_secs(10)));
    }

    #[test]
    fn a_dropped_tree_ends_its_processes() {
        let (tree, rx) = started();
        drop(tree);
        assert!(quiet(&rx), "the grandchild outlived the tree");
    }
}
