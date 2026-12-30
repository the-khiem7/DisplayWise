//! A platform for tests of the quick panel. The actions that change the
//! desktop (show desktop, display mode, screen recorder) are always faked and
//! only counted; the display mode query is faked too. The microphone and the screenshot are faked unless a real
//! platform is given and the matching `real_*` switch is turned on. Everything
//! else is passed to the real platform, or answers "unsupported".

use displaywise_platform::geometry::PxRect;
use displaywise_platform::switcher_panel::DisplayArea;
use displaywise_platform::toast::ToastSpec;
use displaywise_platform::{
    DisplayInfo, DragEvent, DragWatch, Platform, PlatformError, ProjectionMode, Result, WindowId,
    WindowInfo,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Mutex;

pub struct FakePlatform {
    inner: Option<Box<dyn Platform>>,
    calls: Mutex<Vec<String>>,
    mic: Mutex<Option<bool>>,
    fail_mic_write: AtomicBool,
    fail_actions: AtomicBool,
    real_mic: AtomicBool,
    real_screenshot: AtomicBool,
    displays: Mutex<Option<Vec<DisplayInfo>>>,
    shots: Mutex<Vec<PathBuf>>,
    mode: Mutex<Option<ProjectionMode>>,
    toasts: Mutex<Vec<ToastSpec>>,
    avoid: Mutex<Option<PxRect>>,
    identified: Mutex<Vec<Vec<u32>>>,
}

impl FakePlatform {
    /// A fully fake platform with a microphone that is on.
    pub fn new() -> FakePlatform {
        FakePlatform {
            inner: None,
            calls: Mutex::default(),
            mic: Mutex::new(Some(false)),
            fail_mic_write: AtomicBool::new(false),
            fail_actions: AtomicBool::new(false),
            real_mic: AtomicBool::new(false),
            real_screenshot: AtomicBool::new(false),
            displays: Mutex::default(),
            shots: Mutex::default(),
            mode: Mutex::new(Some(ProjectionMode::Extend)),
            toasts: Mutex::default(),
            avoid: Mutex::default(),
            identified: Mutex::default(),
        }
    }

    /// Passes unfaked calls to `inner`.
    #[allow(dead_code)]
    pub fn over(inner: Box<dyn Platform>) -> FakePlatform {
        FakePlatform {
            inner: Some(inner),
            ..FakePlatform::new()
        }
    }

    /// Uses the real microphone (needs an inner platform).
    #[allow(dead_code)]
    pub fn use_real_mic(&self) {
        self.real_mic.store(true, Ordering::SeqCst);
    }

    /// Takes real screenshots (needs an inner platform).
    #[allow(dead_code)]
    pub fn use_real_screenshot(&self) {
        self.real_screenshot.store(true, Ordering::SeqCst);
    }

    pub fn set_mic(&self, state: Option<bool>) {
        *self.mic.lock().unwrap() = state;
    }

    /// The display mode the read-only query reports; `None` makes it fail.
    pub fn set_mode(&self, mode: Option<ProjectionMode>) {
        *self.mode.lock().unwrap() = mode;
    }

    pub fn mic(&self) -> Option<bool> {
        *self.mic.lock().unwrap()
    }

    pub fn fail_mic_write(&self, on: bool) {
        self.fail_mic_write.store(on, Ordering::SeqCst);
    }

    pub fn fail_actions(&self, on: bool) {
        self.fail_actions.store(on, Ordering::SeqCst);
    }

    #[allow(dead_code)]
    pub fn set_displays(&self, list: Vec<DisplayInfo>) {
        *self.displays.lock().unwrap() = Some(list);
    }

    /// The faked calls so far, in order.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// The toasts asked for, in order; none is shown.
    pub fn toasts(&self) -> Vec<ToastSpec> {
        self.toasts.lock().unwrap().clone()
    }

    /// The rectangle the toasts keep clear of.
    #[allow(dead_code)]
    pub fn toast_avoid(&self) -> Option<PxRect> {
        *self.avoid.lock().unwrap()
    }

    /// The numbers of each identify request; no badge is shown.
    pub fn identified(&self) -> Vec<Vec<u32>> {
        self.identified.lock().unwrap().clone()
    }

    /// Paths returned by faked screenshots.
    #[allow(dead_code)]
    pub fn shots(&self) -> Vec<PathBuf> {
        self.shots.lock().unwrap().clone()
    }

    fn record(&self, call: String) -> Result<()> {
        self.calls.lock().unwrap().push(call);
        if self.fail_actions.load(Ordering::SeqCst) {
            Err(PlatformError::Os("refused".into()))
        } else {
            Ok(())
        }
    }

    fn inner(&self) -> Result<&dyn Platform> {
        self.inner.as_deref().ok_or(PlatformError::Unsupported)
    }

    fn real(&self, flag: &AtomicBool) -> Option<&dyn Platform> {
        if flag.load(Ordering::SeqCst) {
            self.inner.as_deref()
        } else {
            None
        }
    }
}

impl Platform for FakePlatform {
    fn init_process(&self) -> Result<()> {
        Ok(())
    }

    fn displays(&self) -> Result<Vec<DisplayInfo>> {
        if let Some(list) = self.displays.lock().unwrap().clone() {
            return Ok(list);
        }
        match &self.inner {
            Some(p) => p.displays(),
            None => Ok(Vec::new()),
        }
    }

    fn autostart_enabled(&self) -> Result<bool> {
        Ok(false)
    }

    fn set_autostart(&self, _enabled: bool) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    fn watch_window_drags(&self) -> Result<(DragWatch, Receiver<DragEvent>)> {
        Err(PlatformError::Unsupported)
    }

    fn cursor_position(&self) -> Result<(i32, i32)> {
        self.inner()?.cursor_position()
    }

    fn window_rect(&self, window: WindowId) -> Result<PxRect> {
        self.inner()?.window_rect(window)
    }

    fn is_maximized(&self, window: WindowId) -> Result<bool> {
        self.inner()?.is_maximized(window)
    }

    fn place_window(&self, window: WindowId, target: PxRect) -> Result<()> {
        self.inner()?.place_window(window, target)
    }

    fn maximize_window(&self, window: WindowId) -> Result<()> {
        self.inner()?.maximize_window(window)
    }

    fn top_level_windows(&self, with_args: bool) -> Result<Vec<WindowInfo>> {
        self.inner()?.top_level_windows(with_args)
    }

    fn launch(&self, exe: &Path, args: &[String]) -> Result<u32> {
        self.inner()?.launch(exe, args)
    }

    fn toggle_show_desktop(&self) -> Result<()> {
        self.record("show_desktop".into())
    }

    fn mic_muted(&self) -> Result<bool> {
        if let Some(p) = self.real(&self.real_mic) {
            return p.mic_muted();
        }
        self.mic().ok_or(PlatformError::NoDevice)
    }

    fn set_mic_muted(&self, muted: bool) -> Result<()> {
        if let Some(p) = self.real(&self.real_mic) {
            return p.set_mic_muted(muted);
        }
        if self.fail_mic_write.load(Ordering::SeqCst) {
            return Err(PlatformError::Os("refused".into()));
        }
        let mut mic = self.mic.lock().unwrap();
        if mic.is_none() {
            return Err(PlatformError::NoDevice);
        }
        *mic = Some(muted);
        Ok(())
    }

    fn set_projection(&self, mode: ProjectionMode) -> Result<()> {
        self.record(format!("projection:{}", mode.label()))
    }

    fn projection_mode(&self) -> Result<ProjectionMode> {
        // a read, never recorded as a call
        self.mode.lock().unwrap().ok_or(PlatformError::Unsupported)
    }

    fn screenshot(&self, area: PxRect, dir: &Path) -> Result<PathBuf> {
        if let Some(p) = self.real(&self.real_screenshot) {
            return p.screenshot(area, dir);
        }
        self.record(format!("screenshot:{}x{}", area.width(), area.height()))?;
        let path = dir.join("DisplayWise-fake.png");
        self.shots.lock().unwrap().push(path.clone());
        Ok(path)
    }

    fn open_screen_recorder(&self) -> Result<()> {
        self.record("recorder".into())
    }

    fn show_toast(&self, toast: ToastSpec) -> Result<()> {
        self.toasts.lock().unwrap().push(toast);
        Ok(())
    }

    fn set_toast_avoid(&self, rect: Option<PxRect>) {
        *self.avoid.lock().unwrap() = rect;
    }

    fn identify_displays(&self, areas: &[DisplayArea]) -> Result<()> {
        let numbers = areas.iter().map(|a| a.number).collect();
        self.identified.lock().unwrap().push(numbers);
        Ok(())
    }
}
