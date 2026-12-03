//! Background runtime: one tick loop that keeps the physical panel in sync
//! with the in-memory project. The editor only sets state; this module owns
//! the COM connection, sensor snapshot and push cadence.

use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::detect;
use crate::dynamic::{DynamicConfig, ROTATION_MS};
use crate::protocol::{Command, Screen};
use crate::sensors::SensorHub;
use crate::{render, DISPLAY_HEIGHT, DISPLAY_WIDTH};

pub fn sensor_hub() -> &'static SensorHub {
    static HUB: OnceLock<SensorHub> = OnceLock::new();
    HUB.get_or_init(SensorHub::start)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeMode {
    Running,
    Paused,
    Stopped,
}

impl RuntimeMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "running" => Some(Self::Running),
            "paused" => Some(Self::Paused),
            "stopped" => Some(Self::Stopped),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeStatus {
    pub mode: RuntimeMode,
    pub connected: bool,
    pub port: Option<String>,
    pub interval_ms: u64,
    pub last_push_ms: u64,
    pub frames_pushed: u64,
    pub last_error: Option<String>,
    pub sensor_ready: bool,
    pub project_loaded: bool,
    pub editing: bool,
    /// -1 means Off, otherwise 0..100 percent.
    pub brightness_choice: i32,
    pub brightness_error: Option<String>,
}

impl Default for RuntimeStatus {
    fn default() -> Self {
        Self {
            mode: RuntimeMode::Stopped,
            connected: false,
            port: None,
            interval_ms: 2000,
            last_push_ms: 0,
            frames_pushed: 0,
            last_error: None,
            sensor_ready: false,
            project_loaded: false,
            editing: false,
            brightness_choice: 80,
            brightness_error: None,
        }
    }
}

struct State {
    project: Option<(String, String)>,
    /// Deployed project files are the source of truth for the panel.
    project_file: Option<(String, String)>,
    mode: RuntimeMode,
    editing: bool,
    force: bool,
    stop: bool,
    shutdown: bool,
    shutdown_complete: bool,
    brightness: i32,
    applied_brightness: i32,
    brightness_dirty: bool,
    /// Optional DYNAMIC widget configuration and its 30 s page rotation state.
    dynamic: Option<DynamicConfig>,
    dynamic_page: usize,
    dynamic_next_change_ms: u64,
    dynamic_editing: bool,
    status: RuntimeStatus,
}

struct Inner {
    state: Mutex<State>,
    wake: Condvar,
    screen: Mutex<Option<Screen>>,
    last_frame: Mutex<Option<Vec<u16>>>,
    interval: AtomicU64,
    off_backlight: AtomicBool,
    fast_shutdown: AtomicBool,
    pause_requested: AtomicBool,
    port_release_ack: AtomicBool,
    /// One-time boot sequence: clear the panel before the first project frame.
    startup_clear_done: AtomicBool,
}

pub struct RtsRuntime {
    inner: Arc<Inner>,
    _worker: JoinHandle<()>,
}

impl RtsRuntime {
    pub fn start() -> Self {
        let inner = Arc::new(Inner {
            state: Mutex::new(State {
                project: None,
                project_file: None,
                mode: RuntimeMode::Running,
                editing: false,
                force: false,
                stop: false,
                shutdown: false,
                shutdown_complete: false,
                brightness: 80,
                // A previous session may have left the panel in ScreenOff.
                applied_brightness: -1,
                // Apply the default on the first iteration so the panel is
                // awake before the startup Clear. C# may still override it.
                brightness_dirty: true,
                dynamic: None,
                dynamic_page: 0,
                dynamic_next_change_ms: 0,
                dynamic_editing: false,
                status: RuntimeStatus::default(),
            }),
            wake: Condvar::new(),
            screen: Mutex::new(None),
            last_frame: Mutex::new(None),
            interval: AtomicU64::new(2000),
            off_backlight: AtomicBool::new(false),
            fast_shutdown: AtomicBool::new(false),
            pause_requested: AtomicBool::new(false),
            port_release_ack: AtomicBool::new(true),
            startup_clear_done: AtomicBool::new(false),
        });
        let worker = {
            let inner = Arc::clone(&inner);
            thread::spawn(move || worker_loop(inner))
        };
        Self { inner, _worker: worker }
    }

    pub fn set_project(&self, json: String, assets_dir: String) {
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.project = Some((json, assets_dir));
        state.status.project_loaded = true;
        state.force = true;
        drop(state);
        *self.inner.last_frame.lock().expect("runtime frame poisoned") = None;
        self.inner.wake.notify_all();
    }

    /// Renders from a saved file on every tick. Editing the app in memory does
    /// not change what the panel shows until those files are deployed again.
    pub fn set_project_file(&self, path: String, assets_dir: String) {
        let dynamic_json = Path::new(&path)
            .parent()
            .map(|parent| parent.join("dynamic.json"))
            .and_then(|file| fs::read_to_string(file).ok())
            .unwrap_or_default();
        let landscape = fs::read_to_string(&path).ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| value.get("orientation").and_then(Value::as_str)
                .map(|orientation| orientation == "landscape"))
            .unwrap_or(true);
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.project = None;
        state.project_file = Some((path, assets_dir));
        state.status.project_loaded = true;
        state.force = true;
        if dynamic_json.trim().is_empty() {
            state.dynamic = None;
            state.dynamic_page = 0;
        } else if let Ok(mut config) = serde_json::from_str::<DynamicConfig>(&dynamic_json) {
            config.normalize();
            config.apply_orientation(landscape);
            state.dynamic_page = config.first_non_empty();
            state.dynamic = Some(config);
            state.dynamic_next_change_ms = now_ms() + ROTATION_MS;
        }
        drop(state);
        *self.inner.last_frame.lock().expect("runtime frame poisoned") = None;
        self.inner.wake.notify_all();
    }

    pub fn clear_project(&self) {
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.project = None;
        state.project_file = None;
        state.status.project_loaded = false;
        drop(state);
        *self.inner.last_frame.lock().expect("runtime frame poisoned") = None;
        self.inner.wake.notify_all();
    }

    pub fn set_mode(&self, mode: RuntimeMode) {
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            state.mode = mode;
            state.status.mode = mode;
            if mode == RuntimeMode::Running {
                state.force = true;
                self.inner.port_release_ack.store(true, Ordering::SeqCst);
                self.inner.pause_requested.store(false, Ordering::SeqCst);
            } else {
                // The worker closes the port; never lock screen while holding
                // state, because the worker always takes screen before state.
                self.inner.port_release_ack.store(false, Ordering::SeqCst);
                self.inner.pause_requested.store(true, Ordering::SeqCst);
            }
        }
        self.inner.wake.notify_all();
    }

    /// Requests a pause and waits until the worker has actually released the
    /// serial port. Used before a fresh Deploy opens COM again.
    pub fn release_port_blocking(&self) {
        self.set_mode(RuntimeMode::Paused);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        while !self.inner.port_release_ack.load(Ordering::SeqCst)
            && std::time::Instant::now() < deadline
        {
            let (next, _) = self.inner.wake
                .wait_timeout(state, Duration::from_millis(100))
                .expect("runtime state poisoned");
            state = next;
        }
    }

    pub fn set_interval_ms(&self, interval: u64) {
        let interval = interval.clamp(500, 60_000);
        self.inner.interval.store(interval, Ordering::Relaxed);
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.status.interval_ms = interval;
        drop(state);
        self.inner.wake.notify_all();
    }

    /// `-1` turns the panel off, `0..100` sets brightness percent.
    pub fn set_brightness(&self, choice: i32) {
        let choice = if choice < 0 { -1 } else { choice.min(100) };
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            state.brightness = choice;
            state.brightness_dirty = true;
            // The status is only updated after the command is applied, so the
            // worker can still see the previous (possibly Off) value.
        }
        self.inner.wake.notify_all();
    }

    /// Loads DYNAMIC configuration for the panel. `json` is `dynamic.json`
    /// content; an empty string removes it.
    pub fn set_dynamic(&self, json: &str) {
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            if json.trim().is_empty() {
                state.dynamic = None;
                state.dynamic_page = 0;
            } else {
                match serde_json::from_str::<DynamicConfig>(json) {
                    Ok(mut config) => {
                        config.normalize();
                        state.dynamic_page = config.first_non_empty();
                        state.dynamic = Some(config);
                    }
                    Err(_) => state.dynamic = None,
                }
            }
            state.dynamic_next_change_ms = now_ms() + ROTATION_MS;
            state.dynamic_editing = false;
            state.force = true;
        }
        self.inner.wake.notify_all();
    }

    /// Forces a specific page and restarts the full 30 s countdown.
    pub fn set_dynamic_page(&self, page: usize) {
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            if state.dynamic.is_none() { return; }
            state.dynamic_page = page.min(crate::dynamic::PAGE_COUNT - 1);
            state.dynamic_next_change_ms = now_ms() + ROTATION_MS;
            state.force = true;
        }
        self.inner.wake.notify_all();
    }

    /// Pauses automatic page rotation while the DYNAMIC tab is edited.
    pub fn set_dynamic_editing(&self, editing: bool) {
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            state.dynamic_editing = editing;
            state.dynamic_next_change_ms = now_ms() + ROTATION_MS;
        }
        self.inner.wake.notify_all();
    }

    pub fn dynamic_state(&self) -> Value {
        let state = self.inner.state.lock().expect("runtime state poisoned");
        let pages = state.dynamic.as_ref().map(|config| {
            config.pages.iter().map(|page| serde_json::json!({
                "name": page.name,
                "empty": page.elements.is_empty(),
            })).collect::<Vec<_>>()
        }).unwrap_or_default();
        serde_json::json!({
            "activePage": state.dynamic_page,
            "nextChangeMs": state.dynamic_next_change_ms,
            "rotationMs": ROTATION_MS,
            "editing": state.dynamic_editing,
            "loaded": state.dynamic.is_some(),
            "pages": pages,
        })
    }

    pub fn set_editing(&self, editing: bool) {
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            state.editing = editing;
            state.status.editing = editing;
        }
        // Editing never touches the port or the runner. The panel keeps
        // rendering from currently_deployed until the next Deploy.
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.force = true;
        drop(state);
        self.inner.wake.notify_all();
    }

    pub fn refresh_now(&self) {
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.force = true;
        drop(state);
        self.inner.wake.notify_all();
    }

    pub fn stop(&self) {
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.stop = true;
        state.mode = RuntimeMode::Stopped;
        state.status.mode = RuntimeMode::Stopped;
        drop(state);
        self.inner.wake.notify_all();
    }

    /// Clears the panel to black, optionally powers it down, then releases the
    /// connection. Waits for the worker so callers can exit safely.
    pub fn shutdown(&self, off_backlight: bool, fast: bool) {
        self.inner.off_backlight.store(off_backlight, Ordering::Relaxed);
        self.inner.fast_shutdown.store(fast, Ordering::Relaxed);
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            state.shutdown = true;
            state.shutdown_complete = false;
            state.mode = RuntimeMode::Stopped;
            state.status.mode = RuntimeMode::Stopped;
        }
        self.inner.wake.notify_all();

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        while !state.shutdown_complete && std::time::Instant::now() < deadline {
            let (next, _) = self.inner.wake
                .wait_timeout(state, Duration::from_millis(200))
                .expect("runtime state poisoned");
            state = next;
        }
    }

    pub fn status(&self) -> RuntimeStatus {
        self.inner.state.lock().expect("runtime state poisoned").status.clone()
    }
}

fn worker_loop(inner: Arc<Inner>) {
    loop {
        // Release the COM port at a safe point, never while holding state.
        // Lock order is always screen -> state; reversing it would deadlock.
        let release = {
            let state = inner.state.lock().expect("runtime state poisoned");
            inner.pause_requested.swap(false, Ordering::SeqCst)
                || state.mode != RuntimeMode::Running
        };
        if release {
            let mut guard = inner.screen.lock().expect("runtime screen poisoned");
            if guard.is_some() {
                *guard = None;
                let mut state = inner.state.lock().expect("runtime state poisoned");
                state.status.connected = false;
                state.status.port = None;
                drop(state);
            }
            drop(guard);
            inner.port_release_ack.store(true, Ordering::SeqCst);
            inner.wake.notify_all();
        }

        let (project, project_file, force, mode, editing, brightness) = {
            let mut state = inner.state.lock().expect("runtime state poisoned");
            if state.stop {
                break;
            }
            if state.shutdown {
                drop(state);
                shutdown_clear(
                    &inner,
                    inner.off_backlight.load(Ordering::Relaxed),
                    inner.fast_shutdown.load(Ordering::Relaxed),
                );
                let mut state = inner.state.lock().expect("runtime state poisoned");
                state.shutdown_complete = true;
                drop(state);
                inner.wake.notify_all();
                break;
            }
            let brightness = if state.brightness_dirty {
                state.brightness_dirty = false;
                Some((state.applied_brightness, state.brightness))
            } else {
                None
            };
            (
                state.project.clone(),
                state.project_file.clone(),
                state.force,
                state.mode,
                state.editing,
                brightness,
            )
        };

        if let Some((previous, choice)) = brightness {
            apply_brightness(&inner, previous, choice);
        }

        // One-time boot sequence: wipe whatever the previous session left on
        // the panel, hold the black briefly, then let the normal tick push the
        // deployed frame. Runs even when paused so a fresh start never shows a
        // stale image, and never repeats on Deploy or manual refresh.
        if !inner.startup_clear_done.load(Ordering::SeqCst) {
            startup_clear(&inner);
            inner.startup_clear_done.store(true, Ordering::SeqCst);
            *inner.last_frame.lock().expect("runtime frame poisoned") = None;
        }

        let mut dynamic_rotated = false;
        let now = now_ms();
        {
            let mut state = inner.state.lock().expect("runtime state poisoned");
            if let Some(config) = state.dynamic.as_ref() {
                if !state.dynamic_editing && now >= state.dynamic_next_change_ms {
                    if let Some(next) = config.next_non_empty(state.dynamic_page) {
                        state.dynamic_page = next;
                    }
                    state.dynamic_next_change_ms = now + ROTATION_MS;
                    state.force = true;
                    dynamic_rotated = true;
                }
            }
        }

        let has_project = project.is_some() || project_file.is_some();
        // A forced refresh must still respect Paused: Deploy owns the only
        // explicit send while the editor is open.
        let should_push = mode == RuntimeMode::Running && !editing
            && (force || dynamic_rotated || has_project);
        if should_push {
            let pushed = if let Some((json, assets)) = project {
                tick(&inner, &json, &assets)
            } else if let Some((path, assets)) = project_file {
                match std::fs::read_to_string(&path) {
                    Ok(json) => tick(&inner, &json, &assets),
                    Err(error) => {
                        let mut state = inner.state.lock().expect("runtime state poisoned");
                        state.status.last_error = Some(format!(
                            "cannot read deployed project {path}: {error}"
                        ));
                        false
                    }
                }
            } else {
                true
            };
            let mut state = inner.state.lock().expect("runtime state poisoned");
            state.force = false;
            if pushed {
                state.status.last_push_ms = now_ms();
                state.status.frames_pushed += 1;
            }
            drop(state);
        }

        let interval = Duration::from_millis(inner.interval.load(Ordering::Relaxed));
        let (state, _) = inner.wake
            .wait_timeout(inner.state.lock().expect("runtime state poisoned"), interval)
            .expect("runtime state poisoned");
        drop(state);
    }

    // Releasing the last Screen handle drops its writer thread and the port.
    *inner.screen.lock().expect("runtime screen poisoned") = None;
}

fn tick(inner: &Inner, json: &str, assets: &str) -> bool {
    let result = (|| -> Result<bool, String> {
        let mut screen_guard = inner.screen.lock().expect("runtime screen poisoned");
        if screen_guard.is_none() {
            let device = detect()?.ok_or("screen not found on any COM port")?;
            let screen = Screen::open(&device.port)?;
            *screen_guard = Some(screen);
            let mut state = inner.state.lock().expect("runtime state poisoned");
            state.status.connected = true;
            state.status.port = Some(device.port.clone());
            state.status.last_error = None;
        }
        let screen = screen_guard.as_ref().ok_or("screen disconnected")?;

        let snapshot = sensor_hub().snapshot();
        {
            let mut state = inner.state.lock().expect("runtime state poisoned");
            state.status.sensor_ready = snapshot.values.values().any(|value| value.available);
        }

        let (dynamic, dynamic_page) = {
            let state = inner.state.lock().expect("runtime state poisoned");
            (state.dynamic.clone(), state.dynamic_page)
        };
        let frame = render::render_project_with_sensors_dynamic(
            json, assets, Some(&snapshot),
            dynamic.as_ref().map(|config| (config, dynamic_page)),
        )?;
        let native = render::rotate_to_native(&frame)?;
        let mut previous = inner.last_frame.lock().expect("runtime frame poisoned");
        if previous.as_ref() == Some(&native) {
            return Ok(false);
        }
        push_changed(screen, previous.as_ref(), &native)?;
        *previous = Some(native);
        Ok(true)
    })();

    match result {
        Ok(pushed) => {
            let mut state = inner.state.lock().expect("runtime state poisoned");
            state.status.last_error = None;
            pushed
        }
        Err(error) => {
            let mut state = inner.state.lock().expect("runtime state poisoned");
            state.status.connected = false;
            state.status.last_error = Some(error);
            // Drop the handle so the next tick retries detection and reopening.
            drop(state);
            *inner.screen.lock().expect("runtime screen poisoned") = None;
            false
        }
    }
}

/// Applies a brightness choice through the runtime's own connection so it
/// never races with bitmap transfers. `Off` falls back to 0% if the controller
/// rejects ScreenOff.
/// Leaving the `Off` state requires a ScreenOn command: SetBrightness only
/// changes the register and does not wake the panel.
fn needs_wake(previous: i32, next: i32) -> bool {
    previous < 0 && next >= 0
}

fn apply_brightness(inner: &Inner, previous: i32, choice: i32) {
    let mut effective_choice = choice;
    let mut fallback_error: Option<String> = None;
    let result = (|| -> Result<(), String> {
        let mut guard = inner.screen.lock().expect("runtime screen poisoned");
        if guard.is_none() {
            let device = detect()?.ok_or("screen not found on any COM port")?;
            *guard = Some(Screen::open(&device.port)?);
            let mut state = inner.state.lock().expect("runtime state poisoned");
            state.status.connected = true;
            state.status.port = Some(device.port.clone());
        }

        if choice < 0 {
            let screen = guard.as_ref().ok_or("screen disconnected")?;
            if let Err(error) = screen.command(Command::ScreenOff, 0, 0, 0, 0) {
                fallback_error = Some(format!(
                    "ScreenOff failed ({error}), using 0% brightness"
                ));
                screen.set_brightness(0)?;
                effective_choice = 0;
            }
        } else {
            if needs_wake(previous, choice) {
                // SetBrightness alone does not wake the panel. Try the command
                // first; if the controller ignores it, reopen the port, which
                // re-initialises the display and sends ScreenOn.
                let woke = match guard.as_ref() {
                    Some(screen) => screen.screen_on().is_ok(),
                    None => false,
                };
                if !woke {
                    fallback_error = Some(
                        "ScreenOn did not wake the panel, reopening the port".to_owned()
                    );
                    *guard = None;
                    let device = detect()?.ok_or("screen not found on any COM port")?;
                    *guard = Some(Screen::open(&device.port)?);
                    let mut state = inner.state.lock().expect("runtime state poisoned");
                    state.status.connected = true;
                    state.status.port = Some(device.port.clone());
                }
                thread::sleep(Duration::from_millis(50));
            }
            let screen = guard.as_ref().ok_or("screen disconnected")?;
            screen.set_brightness(choice as u8)?;
        }
        Ok(())
    })();

    let mut state = inner.state.lock().expect("runtime state poisoned");
    match result {
        Ok(()) => {
            state.applied_brightness = effective_choice;
            state.status.brightness_choice = effective_choice;
            state.status.brightness_error = fallback_error;
        }
        Err(error) => {
            // Keep the old applied value so the next attempt still knows that
            // the panel is Off and needs waking.
            state.status.brightness_error = Some(error);
        }
    }
}

/// One-time boot clear. `Clear` is a 6-byte command, so it is instant; sending
/// a full black bitmap would take roughly 20 s at 115200 baud. Errors are
/// best-effort: the normal tick still runs and reports its own status.
fn startup_clear(inner: &Inner) {
    const BLACK_HOLD: Duration = Duration::from_millis(150);

    let mut guard = inner.screen.lock().expect("runtime screen poisoned");
    if guard.is_none() {
        match detect() {
            Ok(Some(device)) => match Screen::open(&device.port) {
                Ok(screen) => {
                    *guard = Some(screen);
                    let mut state = inner.state.lock().expect("runtime state poisoned");
                    state.status.connected = true;
                    state.status.port = Some(device.port);
                    state.status.last_error = None;
                }
                Err(error) => {
                    let mut state = inner.state.lock().expect("runtime state poisoned");
                    state.status.last_error = Some(error);
                }
            },
            Ok(None) => {
                let mut state = inner.state.lock().expect("runtime state poisoned");
                state.status.last_error = Some("screen not found on any COM port".to_owned());
            }
            Err(error) => {
                let mut state = inner.state.lock().expect("runtime state poisoned");
                state.status.last_error = Some(error);
            }
        }
    }

    if let Some(screen) = guard.as_ref() {
        match screen.clear() {
            Ok(()) => thread::sleep(BLACK_HOLD),
            Err(error) => {
                let mut state = inner.state.lock().expect("runtime state poisoned");
                state.status.last_error = Some(format!("startup clear failed: {error}"));
            }
        }
    }
}

/// Clears the panel and powers it down. In fast mode (Windows shutdown) only
/// the 6-byte commands are sent; a full RGB565 frame takes too long at 115200 baud.
/// Every command is best-effort and must never block process exit.
fn shutdown_clear(inner: &Inner, off_backlight: bool, fast: bool) {
    let mut guard = inner.screen.lock().expect("runtime screen poisoned");
    // The editor pause releases the port, so there may be no live handle when
    // Quit happens. Open a short-lived one just for the shutdown commands.
    if guard.is_none() {
        if let Ok(Some(device)) = detect() {
            if let Ok(screen) = Screen::open(&device.port) {
                *guard = Some(screen);
            }
        }
    }
    if let Some(screen) = guard.as_ref() {
        if !fast {
            let black = vec![0u16; DISPLAY_WIDTH as usize * DISPLAY_HEIGHT as usize];
            let _ = screen.send_region(
                0, 0, DISPLAY_WIDTH as u16, DISPLAY_HEIGHT as u16, &black,
            );
        }
        let _ = screen.command(Command::ToBlack, 0, 0, 0, 0);
        if off_backlight {
            let _ = screen.command(Command::ScreenOff, 0, 0, 0, 0);
        }
    }
    *guard = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_off_requires_screen_on() {
        assert!(needs_wake(-1, 100));
        assert!(needs_wake(-1, 25));
        assert!(!needs_wake(50, 75));
        assert!(!needs_wake(0, 0));
        assert!(!needs_wake(25, -1));
    }

    #[test]
    fn runtime_modes_parse_case_insensitively() {
        assert_eq!(RuntimeMode::parse("Running"), Some(RuntimeMode::Running));
        assert_eq!(RuntimeMode::parse("paused"), Some(RuntimeMode::Paused));
        assert_eq!(RuntimeMode::parse("stopped"), Some(RuntimeMode::Stopped));
        assert_eq!(RuntimeMode::parse("unknown"), None);
    }
}

fn push_changed(screen: &Screen, previous: Option<&Vec<u16>>, native: &[u16]) -> Result<(), String> {
    let width = DISPLAY_WIDTH as usize;
    let height = DISPLAY_HEIGHT as usize;
    if previous.is_none() {
        return screen.send_region(0, 0, DISPLAY_WIDTH as u16, DISPLAY_HEIGHT as u16, native);
    }
    let old = previous.unwrap();
    let mut x0 = width;
    let mut y0 = height;
    let mut x1 = 0usize;
    let mut y1 = 0usize;
    for y in 0..height {
        for x in 0..width {
            if old[y * width + x] != native[y * width + x] {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x1 < x0 || y1 < y0 {
        return Ok(());
    }

    let region_w = (x1 - x0 + 1) as u16;
    let region_h = (y1 - y0 + 1) as u16;
    if (region_w as usize) * (region_h as usize) > (width * height) * 3 / 4 {
        return screen.send_region(0, 0, DISPLAY_WIDTH as u16, DISPLAY_HEIGHT as u16, native);
    }

    let mut packed = Vec::with_capacity(region_w as usize * region_h as usize);
    for y in y0..=y1 {
        let start = y * width + x0;
        let end = y * width + x1 + 1;
        packed.extend_from_slice(&native[start..end]);
    }
    screen.send_region(x0 as u16, y0 as u16, region_w, region_h, &packed)
}
