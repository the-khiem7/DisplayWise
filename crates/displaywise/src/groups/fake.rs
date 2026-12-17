//! A scripted [`Host`] with a simulated clock, for the launch tests.

use super::launch::Host;
use super::ShowState;
use displaywise_platform::cmdline::file_name;
use displaywise_platform::geometry::PxRect;
use displaywise_platform::{DisplayInfo, WindowId, WindowInfo};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What a fake program does after it was started.
#[derive(Debug, Clone)]
pub struct Script {
    appear_ms: Option<u64>,
    other_process: bool,
    windows: usize,
    moves_once: bool,
    silent_arg: Option<String>,
}

impl Script {
    /// Opens a window this many milliseconds after the start.
    pub fn appear(ms: u64) -> Self {
        Self {
            appear_ms: Some(ms),
            other_process: false,
            windows: 1,
            moves_once: false,
            silent_arg: None,
        }
    }

    /// Opens no window when started with this argument.
    pub fn silent_with_arg(mut self, arg: &str) -> Self {
        self.silent_arg = Some(arg.to_owned());
        self
    }

    /// Never opens a window.
    pub fn never() -> Self {
        Self {
            appear_ms: None,
            ..Self::appear(0)
        }
    }

    /// The window belongs to a process other than the one started.
    pub fn owned_by_other_process(mut self) -> Self {
        self.other_process = true;
        self
    }

    /// Opens this many windows.
    pub fn windows(mut self, count: usize) -> Self {
        self.windows = count;
        self
    }

    /// The window moves itself shortly after it was placed, once.
    pub fn moves_itself_once(mut self) -> Self {
        self.moves_once = true;
        self
    }
}

struct Spawn {
    at_ms: u64,
    exe: String,
    pid: u32,
    script: Script,
}

struct FakeWindow {
    id: WindowId,
    pid: u32,
    exe: String,
    frame: PxRect,
    moves_once: bool,
    move_at: Option<u64>,
}

#[derive(Default)]
struct State {
    clock_ms: u64,
    displays: Vec<DisplayInfo>,
    scripts: HashMap<String, Script>,
    spawns: Vec<Spawn>,
    windows: Vec<FakeWindow>,
    next_pid: u32,
    next_id: WindowId,
    launches: Vec<(String, Vec<String>, u32)>,
    placed: Vec<(WindowId, PxRect, ShowState)>,
    fail_launch: Vec<String>,
    fail_place: bool,
}

/// Fake system: displays, scripted programs, a clock that only moves when
/// the code under test sleeps.
pub struct FakeHost {
    state: RefCell<State>,
}

fn key(exe: &str) -> String {
    file_name(exe).to_ascii_lowercase()
}

impl FakeHost {
    /// A host with the given displays and no programs.
    pub fn new(displays: Vec<DisplayInfo>) -> Self {
        Self {
            state: RefCell::new(State {
                displays,
                next_pid: 1_000,
                next_id: 100,
                ..State::default()
            }),
        }
    }

    /// Sets what the program with this file name does when started.
    pub fn script(&self, exe: &str, script: Script) {
        self.state.borrow_mut().scripts.insert(key(exe), script);
    }

    /// A window that is open before anything starts.
    pub fn add_existing(&self, exe: &str, id: WindowId, pid: u32) {
        self.state.borrow_mut().windows.push(FakeWindow {
            id,
            pid,
            exe: key(exe),
            frame: PxRect::from_size(5, 5, 300, 200),
            moves_once: false,
            move_at: None,
        });
    }

    /// Makes starting this program fail.
    pub fn fail_launch(&self, exe: &str) {
        self.state.borrow_mut().fail_launch.push(key(exe));
    }

    /// Makes every placement fail.
    pub fn fail_place(&self) {
        self.state.borrow_mut().fail_place = true;
    }

    /// Every placement call: window, rectangle, show state.
    pub fn placed(&self) -> Vec<(WindowId, PxRect, ShowState)> {
        self.state.borrow().placed.clone()
    }

    /// Every start: file name, arguments, process id.
    pub fn launches(&self) -> Vec<(String, Vec<String>, u32)> {
        self.state.borrow().launches.clone()
    }

    /// Arguments of the first start of a program.
    pub fn launched_args(&self, exe: &str) -> Vec<String> {
        let k = key(exe);
        self.state
            .borrow()
            .launches
            .iter()
            .find(|l| l.0 == k)
            .map(|l| l.1.clone())
            .unwrap_or_default()
    }

    /// Current frame of the first window a program opened.
    pub fn rect_of_launch(&self, exe: &str) -> PxRect {
        let k = key(exe);
        self.state
            .borrow()
            .windows
            .iter()
            .find(|w| w.exe == k)
            .map(|w| w.frame)
            .expect("the program opened a window")
    }

    /// Simulated milliseconds since the start.
    pub fn elapsed_ms(&self) -> u64 {
        self.state.borrow().clock_ms
    }

    fn spawn_due(state: &mut State) {
        let now = state.clock_ms;
        let (due, later): (Vec<Spawn>, Vec<Spawn>) = std::mem::take(&mut state.spawns)
            .into_iter()
            .partition(|s| s.at_ms <= now);
        state.spawns = later;
        for spawn in due {
            for _ in 0..spawn.script.windows {
                let id = state.next_id;
                state.next_id += 1;
                state.windows.push(FakeWindow {
                    id,
                    pid: if spawn.script.other_process {
                        9_000 + id as u32
                    } else {
                        spawn.pid
                    },
                    exe: spawn.exe.clone(),
                    frame: PxRect::from_size(40, 40, 320, 240),
                    moves_once: spawn.script.moves_once,
                    move_at: None,
                });
            }
        }
    }
}

impl Host for FakeHost {
    fn displays(&self) -> Result<Vec<DisplayInfo>, String> {
        Ok(self.state.borrow().displays.clone())
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, String> {
        let mut state = self.state.borrow_mut();
        Self::spawn_due(&mut state);
        let now = state.clock_ms;
        for w in state.windows.iter_mut() {
            if let Some(at) = w.move_at {
                if now >= at {
                    w.frame = PxRect::from_size(w.frame.left + 77, w.frame.top + 77, 500, 300);
                    w.move_at = None;
                    w.moves_once = false;
                }
            }
        }
        Ok(state
            .windows
            .iter()
            .map(|w| WindowInfo {
                id: w.id,
                pid: w.pid,
                title: "fake window".to_owned(),
                exe_path: Some(PathBuf::from(format!("C:\\Apps\\{}", w.exe))),
                args: None,
                frame: w.frame,
                maximized: false,
            })
            .collect())
    }

    fn launch(&self, exe: &Path, args: &[String]) -> Result<u32, String> {
        let mut state = self.state.borrow_mut();
        let k = key(&exe.to_string_lossy());
        if state.fail_launch.contains(&k) {
            return Err("the program was not found".to_owned());
        }
        let pid = state.next_pid;
        state.next_pid += 1;
        state.launches.push((k.clone(), args.to_vec(), pid));
        if let Some(script) = state.scripts.get(&k).cloned() {
            let silent = script.silent_arg.as_ref().is_some_and(|a| args.contains(a));
            if let (Some(ms), false) = (script.appear_ms, silent) {
                let at_ms = state.clock_ms + ms;
                state.spawns.push(Spawn {
                    at_ms,
                    exe: k,
                    pid,
                    script,
                });
            }
        }
        Ok(pid)
    }

    fn place(&self, window: WindowId, rect: PxRect, state_wanted: ShowState) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        if state.fail_place {
            return Err("the window refused to move".to_owned());
        }
        state.placed.push((window, rect, state_wanted));
        let now = state.clock_ms;
        if let Some(w) = state.windows.iter_mut().find(|w| w.id == window) {
            w.frame = rect;
            if w.moves_once && w.move_at.is_none() {
                w.move_at = Some(now + 200);
            }
        }
        Ok(())
    }

    fn now(&self) -> Duration {
        Duration::from_millis(self.state.borrow().clock_ms)
    }

    fn sleep(&self, time: Duration) {
        self.state.borrow_mut().clock_ms += time.as_millis() as u64;
    }
}
