//! Runs group launches on a background thread and keeps their progress where
//! the settings window and the tray menu can both reach it.

use super::launch::{run_group, EntryResult, LaunchOptions, PlatformHost};
use super::Group;
use displaywise_platform::Platform;
use std::sync::{Arc, Mutex, MutexGuard};

/// Progress of the running or last finished launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunState {
    /// Group that was started.
    pub group_id: u64,
    /// Name of the group when it was started.
    pub group_name: String,
    /// File name of each entry's program, in entry order.
    pub entry_names: Vec<String>,
    /// Result of each entry; `None` while it is still waiting.
    pub results: Vec<Option<EntryResult>>,
    /// True when every entry has its result.
    pub done: bool,
}

/// Where a launch was started, which decides where its result shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The settings window, which shows the result in the group card.
    Settings,
    /// The tray menu: the result shows as a toast.
    Tray,
    /// The quick panel: the result shows in the panel and as a toast.
    Panel,
}

#[derive(Default)]
struct Shared {
    groups: Vec<Group>,
    timeout_secs: u32,
    run: Option<RunState>,
    origin: Option<Origin>,
}

/// Starts group launches. Cloning gives another handle to the same state.
#[derive(Clone)]
pub struct GroupRunner {
    platform: Arc<dyn Platform>,
    shared: Arc<Mutex<Shared>>,
    on_change: Arc<dyn Fn() + Send + Sync>,
}

impl GroupRunner {
    /// Creates a runner. `on_change` is called whenever progress changes, for
    /// example to repaint the settings window.
    pub fn new(platform: Arc<dyn Platform>, on_change: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            platform,
            shared: Arc::new(Mutex::new(Shared {
                timeout_secs: 15,
                ..Shared::default()
            })),
            on_change: Arc::new(on_change),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Gives the runner the current groups and the wait time per entry.
    pub fn sync(&self, groups: &[Group], timeout_secs: u32) {
        let mut shared = self.lock();
        shared.groups = groups.to_vec();
        shared.timeout_secs = timeout_secs;
    }

    /// Starts a group from the settings window on a background thread.
    /// Fails when the group is unknown or another launch is still running.
    pub fn start(&self, group_id: u64) -> Result<(), String> {
        self.start_from(group_id, Origin::Settings)
    }

    /// Starts a group on a background thread and remembers where it was
    /// started.
    pub fn start_from(&self, group_id: u64, origin: Origin) -> Result<(), String> {
        let (group, options) = {
            let mut shared = self.lock();
            if shared.run.as_ref().is_some_and(|r| !r.done) {
                return Err("another group is still starting".to_owned());
            }
            let group = shared
                .groups
                .iter()
                .find(|g| g.id == group_id)
                .cloned()
                .ok_or_else(|| "the group no longer exists".to_owned())?;
            shared.run = Some(RunState {
                group_id,
                group_name: group.name.clone(),
                entry_names: group
                    .entries
                    .iter()
                    .map(|e| e.exe_name().to_owned())
                    .collect(),
                results: vec![None; group.entries.len()],
                done: group.entries.is_empty(),
            });
            shared.origin = Some(origin);
            (group, LaunchOptions::with_timeout_secs(shared.timeout_secs))
        };
        (self.on_change)();
        let runner = self.clone();
        std::thread::Builder::new()
            .name("displaywise-group-launch".to_owned())
            .spawn(move || runner.run(&group, &options))
            .map(|_| ())
            .map_err(|e| {
                self.lock().run = None;
                format!("could not start the launch: {e}")
            })
    }

    fn run(&self, group: &Group, options: &LaunchOptions) {
        let host = PlatformHost::new(self.platform.as_ref());
        run_group(&host, group, options, &mut |index, result| {
            if let Some(run) = self.lock().run.as_mut() {
                run.results[index] = Some(result.clone());
            }
            (self.on_change)();
        });
        if let Some(run) = self.lock().run.as_mut() {
            run.done = true;
        }
        (self.on_change)();
    }

    /// Progress of the running or last finished launch.
    pub fn snapshot(&self) -> Option<RunState> {
        self.lock().run.clone()
    }

    /// Where the running or last finished launch was started.
    pub fn origin(&self) -> Option<Origin> {
        self.lock().origin
    }

    /// True while a launch is running.
    pub fn is_running(&self) -> bool {
        self.lock().run.as_ref().is_some_and(|r| !r.done)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::groups::{add_group, Entry};
    use std::time::{Duration, Instant};

    fn wait_done(runner: &GroupRunner) -> RunState {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let snap = runner.snapshot().expect("a run exists");
            if snap.done {
                return snap;
            }
            assert!(Instant::now() < deadline, "the run did not finish");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn missing_entry() -> Entry {
        // a path in the temp folder that holds no program: nothing is started
        let exe = std::env::temp_dir().join("dw-runner-no-such-program.exe");
        Entry {
            exe_path: exe.to_string_lossy().into_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn a_run_reports_each_entry_and_finishes() {
        let runner = GroupRunner::new(Arc::from(displaywise_platform::current()), || {});
        let mut groups = Vec::new();
        let id = add_group(&mut groups, "Test", vec![missing_entry(), missing_entry()]);
        runner.sync(&groups, 1);
        assert!(runner.snapshot().is_none());
        runner.start(id).unwrap();
        let snap = wait_done(&runner);
        assert_eq!(snap.group_name, "Test");
        assert_eq!(snap.results.len(), 2);
        assert!(snap
            .results
            .iter()
            .all(|r| matches!(r, Some(EntryResult::LaunchFailed(_)))));
        assert!(!runner.is_running());
    }

    #[test]
    fn unknown_groups_and_empty_groups_are_handled() {
        let runner = GroupRunner::new(Arc::from(displaywise_platform::current()), || {});
        let mut groups = Vec::new();
        let id = add_group(&mut groups, "Empty", Vec::new());
        runner.sync(&groups, 1);
        assert!(runner.start(99).is_err());
        runner.start(id).unwrap();
        assert!(wait_done(&runner).results.is_empty());
    }
}
