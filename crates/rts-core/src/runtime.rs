//! Background runtime: one tick loop that keeps the physical panel in sync
//! with the in-memory project. The editor only sets state; this module owns
//! the COM connection, sensor snapshot and push cadence.

use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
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
use crate::presence;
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

/// A notification page that currently owns the panel. `until_ms` is the wall
/// clock deadline taken from the page's own `duration_s`.
#[derive(Debug, Clone)]
struct Notification {
    page: usize,
    streamer: crate::project::StreamerRef,
    until_ms: u64,
}

/// Upper bound for the FIFO so a burst of events cannot grow without limit.
const MAX_NOTIFICATION_QUEUE: usize = 16;

struct State {
    project: Option<(String, String)>,
    /// Deployed project files are the source of truth for the panel.
    project_file: Option<(String, String)>,
    /// Pre-parsed project cached in memory so ticks avoid disk reads and JSON parsing.
    parsed_project: Option<Arc<crate::project::Project>>,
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
    /// Alert page currently shown, plus streamers waiting for their turn.
    notification_active: Option<Notification>,
    notification_queue: VecDeque<crate::project::StreamerRef>,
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
                parsed_project: None,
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
                notification_active: None,
                notification_queue: VecDeque::new(),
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
        let parsed = serde_json::from_str::<crate::project::Project>(&json)
            .ok()
            .map(Arc::new);
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.project = Some((json, assets_dir));
        state.parsed_project = parsed;
        state.status.project_loaded = true;
        state.force = true;
        drop(state);
        *self.inner.last_frame.lock().expect("runtime frame poisoned") = None;
        self.sync_streamer_targets();
        self.inner.wake.notify_all();
    }

    /// Renders from a saved file on every tick. Editing the app in memory does
    /// not change what the panel shows until those files are deployed again.
    pub fn set_project_file(&self, path: String, assets_dir: String) {
        let project_text = fs::read_to_string(&path).unwrap_or_default();
        let parsed = serde_json::from_str::<crate::project::Project>(&project_text)
            .ok()
            .map(Arc::new);
        let dynamic_json = Path::new(&path)
            .parent()
            .map(|parent| parent.join("dynamic.json"))
            .and_then(|file| fs::read_to_string(file).ok())
            .unwrap_or_default();
        let landscape = parsed
            .as_ref()
            .map(|project| project.orientation == "landscape")
            .unwrap_or(true);
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.project = None;
        state.project_file = Some((path, assets_dir));
        state.parsed_project = parsed;
        state.status.project_loaded = true;
        state.force = true;
        // A deploy starts from a clean alert state: the new files define a new
        // set of notification pages.
        state.notification_active = None;
        state.notification_queue.clear();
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
        self.sync_streamer_targets();
        self.inner.wake.notify_all();
    }

    /// Seeds `last_frame` after an explicit Deploy already pushed `native` to
    /// the panel, preventing the runtime from sending a duplicate full frame.
    pub fn seed_last_frame(&self, native: Vec<u16>) {
        *self.inner.last_frame.lock().expect("runtime frame poisoned") = Some(native);
    }

    pub fn clear_project(&self) {
        let mut state = self.inner.state.lock().expect("runtime state poisoned");
        state.project = None;
        state.project_file = None;
        state.parsed_project = None;
        state.status.project_loaded = false;
        state.notification_active = None;
        state.notification_queue.clear();
        drop(state);
        *self.inner.last_frame.lock().expect("runtime frame poisoned") = None;
        self.sync_streamer_targets();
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
            state.notification_active = None;
            state.notification_queue.clear();
            state.force = true;
        }
        self.sync_streamer_targets();
        self.inner.wake.notify_all();
    }

    /// Forces a specific page and restarts the full 30 s countdown. A manual
    /// page change also ends an active notification, as the page the user asked
    /// for must win over the alert.
    pub fn set_dynamic_page(&self, page: usize) {
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            if state.dynamic.is_none() { return; }
            state.dynamic_page = page.min(crate::dynamic::PAGE_COUNT - 1);
            state.dynamic_next_change_ms = now_ms() + ROTATION_MS;
            state.notification_active = None;
            state.notification_queue.clear();
            state.force = true;
        }
        self.inner.wake.notify_all();
    }

    /// Feeds the presence poller the streamers the loaded widgets watch. Called
    /// whenever the project or the DYNAMIC configuration changes, never from
    /// the render tick.
    fn sync_streamer_targets(&self) {
        let (streamers, assets) = {
            let state = self.inner.state.lock().expect("runtime state poisoned");
            let assets = state
                .project
                .as_ref()
                .map(|(_, assets)| assets.clone())
                .or_else(|| {
                    state
                        .project_file
                        .as_ref()
                        .map(|(_, assets)| assets.clone())
                })
                .unwrap_or_default();
            let project_json = if let Some((json, _)) = &state.project {
                json.clone()
            } else if let Some((path, _)) = &state.project_file {
                fs::read_to_string(path).unwrap_or_default()
            } else {
                String::new()
            };
            let streamers = collect_targets(&project_json, state.dynamic.as_ref());
            (streamers, assets)
        };
        presence::set_targets(&streamers, &assets);
    }

    /// Pauses automatic page rotation while the DYNAMIC tab is edited.
    pub fn set_dynamic_editing(&self, editing: bool) {
        {
            let mut state = self.inner.state.lock().expect("runtime state poisoned");
            state.dynamic_editing = editing;
            state.dynamic_next_change_ms = now_ms() + ROTATION_MS;
            if editing {
                // A live alert must not pull the preview away while the user is
                // working on the pages.
                state.notification_active = None;
                state.notification_queue.clear();
            }
        }
        self.inner.wake.notify_all();
    }

    pub fn dynamic_state(&self) -> Value {
        let state = self.inner.state.lock().expect("runtime state poisoned");
        let pages = state.dynamic.as_ref().map(|config| {
            config.pages.iter().enumerate().map(|(index, page)| serde_json::json!({
                "name": page.name,
                "empty": page.elements.is_empty(),
                "alert": config.is_notification_page(index),
            })).collect::<Vec<_>>()
        }).unwrap_or_default();
        let active = state.notification_active.as_ref().map(|active| {
            serde_json::json!({
                "page": active.page,
                "platform": active.streamer.platform.as_str(),
                "login": active.streamer.login,
                "untilMs": active.until_ms,
            })
        });
        let queue: Vec<Value> = state
            .notification_queue
            .iter()
            .map(|streamer| {
                serde_json::json!({
                    "platform": streamer.platform.as_str(),
                    "login": streamer.login,
                })
            })
            .collect();
        serde_json::json!({
            "activePage": state.dynamic_page,
            "nextChangeMs": state.dynamic_next_change_ms,
            "rotationMs": ROTATION_MS,
            "editing": state.dynamic_editing,
            "loaded": state.dynamic.is_some(),
            "pages": pages,
            "notificationActive": active,
            "notificationQueue": queue,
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
    let mut disconnected_ticks: u32 = 0;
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

        let (project, project_file, parsed_project, force, mode, editing, brightness) = {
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
                state.parsed_project.clone(),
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

        // Alert pages live outside the normal rotation: a live event forces the
        // matching page for its configured duration, and further events wait in
        // a bounded FIFO. Everything here is plain in-memory state, the network
        // lives in the poller thread.
        let mut dynamic_changed = false;
        let now = now_ms();
        {
            let events = presence::take_events();
            let mut state = inner.state.lock().expect("runtime state poisoned");
            if let Some(config) = state.dynamic.clone() {
                for event in events {
                    if state.dynamic_editing {
                        break;
                    }
                    let streamer = crate::project::StreamerRef::new(event.platform, &event.login);
                    if config.notification_page_for(streamer.platform, &streamer.login).is_some() {
                        enqueue_notification(&mut state, &streamer);
                    }
                }

                let expired = state
                    .notification_active
                    .as_ref()
                    .is_some_and(|active| now >= active.until_ms);
                if expired {
                    state.notification_active = None;
                    dynamic_changed = true;
                }

                if !state.dynamic_editing {
                    // Start the next queued alert, skipping logins that no
                    // longer have a page after a configuration change.
                    while state.notification_active.is_none() {
                        let Some(streamer) = state.notification_queue.pop_front() else {
                            break;
                        };
                        let Some(page) =
                            config.notification_page_for(streamer.platform, &streamer.login)
                        else {
                            continue;
                        };
                        let seconds = config.notification_seconds(page);
                        state.notification_active = Some(Notification {
                            page,
                            streamer,
                            until_ms: now + seconds as u64 * 1000,
                        });
                        state.dynamic_page = page;
                        state.dynamic_next_change_ms = now + ROTATION_MS;
                        dynamic_changed = true;
                    }

                    if expired
                        && state.notification_active.is_none()
                        && config.is_notification_page(state.dynamic_page)
                    {
                        if let Some(next) = config.next_non_empty(state.dynamic_page) {
                            state.dynamic_page = next;
                        }
                        state.dynamic_next_change_ms = now + ROTATION_MS;
                        dynamic_changed = true;
                    }

                    // Normal 30 s rotation, suspended while an alert is shown.
                    if state.notification_active.is_none() && now >= state.dynamic_next_change_ms {
                        if let Some(next) = config.next_non_empty(state.dynamic_page) {
                            state.dynamic_page = next;
                        }
                        state.dynamic_next_change_ms = now + ROTATION_MS;
                        dynamic_changed = true;
                    }
                } else if expired {
                    state.dynamic_next_change_ms = now + ROTATION_MS;
                }
            } else {
                state.notification_active = None;
                state.notification_queue.clear();
            }
            if dynamic_changed {
                state.force = true;
            }
        }

        let has_project = parsed_project.is_some() || project.is_some() || project_file.is_some();
        // A forced refresh must still respect Paused: Deploy owns the only
        // explicit send while the editor is open.
        let should_push = mode == RuntimeMode::Running && !editing
            && (force || dynamic_changed || has_project);
        let mut connected_now = true;
        if should_push {
            let assets = project
                .as_ref()
                .map(|(_, a)| a.as_str())
                .or_else(|| project_file.as_ref().map(|(_, a)| a.as_str()))
                .unwrap_or("");
            let pushed = if let Some(parsed) = parsed_project.as_deref() {
                tick_parsed(&inner, parsed, assets)
            } else if let Some((json, assets)) = project {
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
            connected_now = state.status.connected;
            if pushed {
                state.status.last_push_ms = now_ms();
                state.status.frames_pushed += 1;
            }
            drop(state);
        }

        if connected_now {
            disconnected_ticks = 0;
        } else {
            disconnected_ticks = disconnected_ticks.saturating_add(1);
        }
        let base_ms = inner.interval.load(Ordering::Relaxed);
        let wait_ms = if disconnected_ticks > 1 {
            // Back off port enumeration when the screen is unplugged.
            (base_ms.saturating_mul(disconnected_ticks.min(4) as u64)).min(5_000)
        } else {
            base_ms
        };
        let interval = Duration::from_millis(wait_ms);
        let (state, _) = inner.wake
            .wait_timeout(inner.state.lock().expect("runtime state poisoned"), interval)
            .expect("runtime state poisoned");
        drop(state);
    }

    // Releasing the last Screen handle drops its writer thread and the port.
    *inner.screen.lock().expect("runtime screen poisoned") = None;
}

fn tick(inner: &Inner, json: &str, assets: &str) -> bool {
    let parsed: crate::project::Project = match serde_json::from_str(json) {
        Ok(project) => project,
        Err(error) => {
            let mut state = inner.state.lock().expect("runtime state poisoned");
            state.status.last_error = Some(format!("invalid project JSON: {error}"));
            return false;
        }
    };
    tick_parsed(inner, &parsed, assets)
}

fn tick_parsed(inner: &Inner, project: &crate::project::Project, assets: &str) -> bool {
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

        let (dynamic, dynamic_page, active_alert) = {
            let state = inner.state.lock().expect("runtime state poisoned");
            (
                state.dynamic.clone(),
                state.dynamic_page,
                state.notification_active.as_ref().map(|n| n.streamer.clone()),
            )
        };
        // Snapshot only on the runtime path; the editor preview keeps using the
        // overload without presence, so it never depends on the network.
        let mut presence_snapshot = presence::snapshot();
        presence_snapshot.active_alert = active_alert;
        let (rgb565, width, height) = render::render_project_rgb565_parsed(
            project,
            assets,
            Some(&snapshot),
            dynamic.as_ref().map(|config| (config, dynamic_page)),
            Some(&presence_snapshot),
        );
        let native = render::rotate_rgb565_to_native(&rgb565, width, height)?;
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

    #[test]
    fn targets_cover_main_canvas_and_dynamic_pages() {
        use crate::project::{Platform, StreamerRef};
        // The deployed project.json writes the widget type as "type"; the old
        // "kind" spelling must keep working as well.
        let project = serde_json::json!({
            "elements": [
                { "type": "is-live", "props": { "streamers": [
                    { "login": "Alice", "platform": "twitch" },
                    { "login": "bob", "platform": "kick" }
                ] } },
                { "type": "text", "props": { "streamers": [
                    { "login": "ignored", "platform": "twitch" }
                ] } },
                { "type": "notifications", "props": { "streamers": [
                    { "login": "carol", "platform": "twitch" }
                ] } },
                { "kind": "is-live", "props": { "streamers": [
                    { "login": "erin", "platform": "kick" }
                ] } }
            ]
        })
        .to_string();
        let mut dynamic = DynamicConfig::default();
        dynamic.pages[0]
            .elements
            .push(crate::dynamic::DynamicElement {
                id: "dyn:notifications".to_owned(),
                kind: "notifications".to_owned(),
                x: 0,
                y: 0,
                w: 240,
                h: 96,
                props: serde_json::json!({ "streamers": [
                    { "login": "alice", "platform": "twitch" },
                    { "login": "dave", "platform": "kick" }
                ] }),
            });
        let targets = collect_targets(&project, Some(&dynamic));
        assert_eq!(
            targets,
            vec![
                StreamerRef::new(Platform::Twitch, "Alice"),
                StreamerRef::new(Platform::Kick, "bob"),
                StreamerRef::new(Platform::Twitch, "carol"),
                StreamerRef::new(Platform::Kick, "erin"),
                StreamerRef::new(Platform::Kick, "dave")
            ]
        );
    }

    #[test]
    fn dirty_rects_splits_far_apart_widgets_instead_of_full_frame() {
        let w = 320usize;
        let h = 480usize;
        let old = vec![0u16; w * h];
        let mut next = old.clone();

        // Identical frames produce no dirty regions.
        assert!(compute_dirty_rects(&old, &next, w, h).is_empty());

        // Change a 10x10 patch in the top-left and a 10x10 patch in the bottom-right.
        for y in 4..14 {
            for x in 4..14 {
                next[y * w + x] = 0xFFFF;
            }
        }
        for y in 460..470 {
            for x in 300..310 {
                next[y * w + x] = 0xF800;
            }
        }

        let rects = compute_dirty_rects(&old, &next, w, h);
        assert_eq!(rects.len(), 2);
        let total_area: usize = rects.iter().map(|r| r.area()).sum();
        assert_eq!(total_area, 200);
        assert!(rects.contains(&DirtyRect { x0: 4, y0: 4, x1: 13, y1: 13 }));
        assert!(rects.contains(&DirtyRect { x0: 300, y0: 460, x1: 309, y1: 469 }));
    }

    #[test]
    fn dirty_rects_falls_back_to_full_frame_when_mostly_changed() {
        let w = 320usize;
        let h = 480usize;
        let old = vec![0u16; w * h];
        let next = vec![0xFFFFu16; w * h];
        let rects = compute_dirty_rects(&old, &next, w, h);
        assert_eq!(rects, vec![DirtyRect { x0: 0, y0: 0, x1: w - 1, y1: h - 1 }]);
    }
}

/// Adds a streamer to the poller target list, ignoring platform-independent
/// duplicates, case and blanks.
fn add_target(streamers: &mut Vec<crate::project::StreamerRef>, entry: crate::project::StreamerRef) {
    if entry.login.trim().is_empty() {
        return;
    }
    let key = entry.key();
    if streamers.iter().any(|known| known.key() == key) {
        return;
    }
    streamers.push(entry);
}

/// Every streamer the loaded project and DYNAMIC configuration can draw. The
/// poller needs the main-canvas `IS LIVE?` widgets too, not only the alert
/// pages.
fn collect_targets(
    project_json: &str,
    dynamic: Option<&DynamicConfig>,
) -> Vec<crate::project::StreamerRef> {
    let mut streamers = Vec::new();
    if let Ok(value) = serde_json::from_str::<Value>(project_json) {
        if let Some(elements) = value.get("elements").and_then(Value::as_array) {
            for element in elements {
                // project.json stores the widget type under "type"
                // (`Element::kind` is renamed by serde); accept "kind" too so an
                // older or hand-edited file still feeds the poller.
                let kind = element
                    .get("type")
                    .or_else(|| element.get("kind"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !crate::project::is_streamer_widget(kind) {
                    continue;
                }
                if let Some(props) = element.get("props") {
                    for entry in crate::project::streamer_entries(props) {
                        add_target(&mut streamers, entry);
                    }
                }
            }
        }
    }
    if let Some(config) = dynamic {
        for page in &config.pages {
            for element in &page.elements {
                if !crate::project::is_streamer_widget(&element.kind) {
                    continue;
                }
                for entry in crate::project::streamer_entries(&element.props) {
                    add_target(&mut streamers, entry);
                }
            }
        }
    }
    streamers
}

/// Queues a live event, deduplicating against the active alert and the FIFO by
/// platform and login.
fn enqueue_notification(state: &mut State, streamer: &crate::project::StreamerRef) {
    let key = streamer.key();
    if key.1.is_empty() {
        return;
    }
    if state
        .notification_active
        .as_ref()
        .is_some_and(|active| active.streamer.key() == key)
    {
        return;
    }
    if state
        .notification_queue
        .iter()
        .any(|queued| queued.key() == key)
    {
        return;
    }
    if state.notification_queue.len() >= MAX_NOTIFICATION_QUEUE {
        state.notification_queue.pop_front();
    }
    state.notification_queue.push_back(streamer.clone());
}

/// Splits changed pixels into tight dirty rectangles using a 16x16 tile grid.
/// Far-apart widgets (e.g. a clock at the top and a chart at the bottom) are
/// sent as separate small regions instead of one huge bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DirtyRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl DirtyRect {
    fn area(self) -> usize {
        (self.x1 - self.x0 + 1) * (self.y1 - self.y0 + 1)
    }

    fn union(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

fn compute_dirty_rects(old: &[u16], native: &[u16], width: usize, height: usize) -> Vec<DirtyRect> {
    const TILE: usize = 16;
    // Merging two rects is cheaper than paying an extra 20 ms COOLDOWN when
    // the union wastes fewer than ~600 pixels (~1200 bytes at 115200 baud).
    const MERGE_WASTE_LIMIT: usize = 600;

    let tiles_x = width.div_ceil(TILE);
    let tiles_y = height.div_ceil(TILE);
    let mut dirty_tiles = vec![false; tiles_x * tiles_y];
    let mut any_dirty = false;

    for ty in 0..tiles_y {
        let py0 = ty * TILE;
        let py1 = (py0 + TILE).min(height);
        for tx in 0..tiles_x {
            let px0 = tx * TILE;
            let px1 = (px0 + TILE).min(width);
            'tile: for y in py0..py1 {
                let row = y * width;
                if old[row + px0..row + px1] != native[row + px0..row + px1] {
                    dirty_tiles[ty * tiles_x + tx] = true;
                    any_dirty = true;
                    break 'tile;
                }
            }
        }
    }
    if !any_dirty {
        return Vec::new();
    }

    // Build horizontal runs of dirty tiles and merge vertically matching spans.
    let mut rects: Vec<DirtyRect> = Vec::new();
    for ty in 0..tiles_y {
        let mut tx = 0;
        while tx < tiles_x {
            if !dirty_tiles[ty * tiles_x + tx] {
                tx += 1;
                continue;
            }
            let start = tx;
            while tx < tiles_x && dirty_tiles[ty * tiles_x + tx] {
                tx += 1;
            }
            let x0 = start * TILE;
            let x1 = (tx * TILE).min(width) - 1;
            let y0 = ty * TILE;
            let y1 = ((ty + 1) * TILE).min(height) - 1;
            if let Some(prev) = rects
                .iter_mut()
                .find(|r| r.x0 == x0 && r.x1 == x1 && r.y1 + 1 == y0)
            {
                prev.y1 = y1;
            } else {
                rects.push(DirtyRect { x0, y0, x1, y1 });
            }
        }
    }

    // Tighten each tile-aligned rect to exact changed pixel bounds.
    let mut tight: Vec<DirtyRect> = Vec::with_capacity(rects.len());
    for rect in rects {
        let mut x0 = rect.x1 + 1;
        let mut y0 = rect.y1 + 1;
        let mut x1 = rect.x0;
        let mut y1 = rect.y0;
        for y in rect.y0..=rect.y1 {
            let row = y * width;
            for x in rect.x0..=rect.x1 {
                if old[row + x] != native[row + x] {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        if x0 <= x1 && y0 <= y1 {
            tight.push(DirtyRect { x0, y0, x1, y1 });
        }
    }

    // Greedily merge pairs of rects when merging saves a 20 ms command cooldown
    // without wasting many unchanged pixels.
    let mut merged = true;
    while merged && tight.len() > 1 {
        merged = false;
        'outer: for i in 0..tight.len() {
            for j in (i + 1)..tight.len() {
                let u = tight[i].union(tight[j]);
                let combined = tight[i].area() + tight[j].area();
                if u.area() <= combined + MERGE_WASTE_LIMIT {
                    tight[i] = u;
                    tight.remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
    }

    let total_area: usize = tight.iter().map(|r| r.area()).sum();
    if total_area > (width * height) * 3 / 4 {
        return vec![DirtyRect {
            x0: 0,
            y0: 0,
            x1: width - 1,
            y1: height - 1,
        }];
    }
    tight
}

fn push_changed(screen: &Screen, previous: Option<&Vec<u16>>, native: &[u16]) -> Result<(), String> {
    let width = DISPLAY_WIDTH as usize;
    let height = DISPLAY_HEIGHT as usize;
    let Some(old) = previous else {
        return screen.send_region(0, 0, DISPLAY_WIDTH as u16, DISPLAY_HEIGHT as u16, native);
    };
    let rects = compute_dirty_rects(old, native, width, height);
    if rects.is_empty() {
        return Ok(());
    }
    if rects.len() == 1
        && rects[0].x0 == 0
        && rects[0].y0 == 0
        && rects[0].x1 + 1 == width
        && rects[0].y1 + 1 == height
    {
        return screen.send_region(0, 0, DISPLAY_WIDTH as u16, DISPLAY_HEIGHT as u16, native);
    }

    let mut packed = Vec::new();
    for rect in rects {
        let region_w = (rect.x1 - rect.x0 + 1) as u16;
        let region_h = (rect.y1 - rect.y0 + 1) as u16;
        packed.clear();
        packed.reserve(region_w as usize * region_h as usize);
        for y in rect.y0..=rect.y1 {
            let start = y * width + rect.x0;
            let end = y * width + rect.x1 + 1;
            packed.extend_from_slice(&native[start..end]);
        }
        screen.send_region(rect.x0 as u16, rect.y0 as u16, region_w, region_h, &packed)?;
    }
    Ok(())
}
