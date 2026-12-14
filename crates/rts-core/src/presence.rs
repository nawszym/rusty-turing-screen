//! Streamer presence for the STREAMERS widgets (Twitch and Kick).
//!
//! A single background thread talks to both platforms so neither the renderer
//! nor the COM writer ever waits for the network. It keeps an in-memory
//! snapshot keyed by `(platform, login)` (live flag, display name, avatar) plus
//! an on-disk avatar cache, and reports only OFFLINE -> ONLINE transitions as
//! events. The runtime drains those and turns them into notification pages.
//!
//! Credentials are per-user application credentials configured in App Settings
//! (Client ID plus the Client Secret encrypted with DPAPI on the C# side). The
//! program ships none: every user registers their own Twitch and Kick apps.
//! Credentials are never stored in `project.json` and never returned by any
//! `rts_*` call.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::RgbaImage;
use serde_json::{json, Value};

use crate::project::{
    valid_streamer_login, Platform, StreamerRef, MAX_IS_LIVE_STREAMERS,
    MAX_NOTIFICATION_STREAMERS,
};

pub const DEFAULT_POLL_INTERVAL_MS: u64 = 30_000;
pub const MIN_POLL_INTERVAL_MS: u64 = 15_000;
pub const MAX_POLL_INTERVAL_MS: u64 = 300_000;
const AVATAR_SIZE: u32 = 128;
const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;
const MAX_EVENTS: usize = 64;
/// Nothing configured or nothing to watch: wake up now and then so a settings
/// change made elsewhere is still picked up without a busy loop.
const IDLE_WAIT_MS: u64 = 30_000;
/// Renew an access token a minute before the platform expires it.
const TOKEN_SLACK_MS: u64 = 60_000;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

/// Snapshot key: the same nickname on two platforms is two different streamers.
pub type StreamerKey = (Platform, String);

fn streamer_key(platform: Platform, login: &str) -> StreamerKey {
    (platform, login.trim().to_ascii_lowercase())
}

/// One streamer as the renderer sees it. The avatar is decoded once by the
/// poller and shared with the renderer through an `Arc`.
#[derive(Debug, Clone)]
pub struct StreamerStatus {
    pub platform: Platform,
    pub login: String,
    /// Platform display name (`ArQuel`, `xQc`); falls back to the login.
    pub display_name: String,
    pub live: bool,
    pub avatar: Option<Arc<RgbaImage>>,
    pub checked_ms: u64,
}

/// Immutable view passed into a single render call.
#[derive(Debug, Clone, Default)]
pub struct PresenceSnapshot {
    pub streamers: HashMap<StreamerKey, StreamerStatus>,
    pub updated_ms: u64,
    /// When a NOTIFICATIONS alert is active, identifies the exact streamer
    /// that triggered it so multi-streamer widgets show the right person.
    pub active_alert: Option<StreamerRef>,
}

impl PresenceSnapshot {
    pub fn status(&self, platform: Platform, login: &str) -> Option<&StreamerStatus> {
        self.streamers.get(&streamer_key(platform, login))
    }

    pub fn is_live(&self, platform: Platform, login: &str) -> bool {
        self.status(platform, login).is_some_and(|status| status.live)
    }
}

/// A streamer just switched from OFFLINE to ONLINE. The runtime maps the pair
/// to the notification page that watches it.
#[derive(Debug, Clone)]
pub struct LiveEvent {
    pub platform: Platform,
    pub login: String,
    pub at_ms: u64,
}

#[derive(Clone, Default)]
struct PlatformConfig {
    client_id: String,
    client_secret: String,
    token: Option<String>,
    token_expires_ms: u64,
    /// Lowercase logins watched on this platform.
    targets: Vec<String>,
}

impl PlatformConfig {
    fn configured(&self) -> bool {
        !self.client_id.is_empty() && !self.client_secret.is_empty()
    }
}

struct Config {
    interval_ms: u64,
    cache_dir: Option<PathBuf>,
    twitch: PlatformConfig,
    kick: PlatformConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval_ms: DEFAULT_POLL_INTERVAL_MS,
            cache_dir: None,
            twitch: PlatformConfig::default(),
            kick: PlatformConfig::default(),
        }
    }
}

impl Config {
    fn platform(&mut self, platform: Platform) -> &mut PlatformConfig {
        match platform {
            Platform::Twitch => &mut self.twitch,
            Platform::Kick => &mut self.kick,
        }
    }

    fn platform_ref(&self, platform: Platform) -> &PlatformConfig {
        match platform {
            Platform::Twitch => &self.twitch,
            Platform::Kick => &self.kick,
        }
    }
}

#[derive(Default)]
struct PlatformCache {
    statuses: HashMap<StreamerKey, StreamerStatus>,
    updated_ms: u64,
    last_error: Option<String>,
    /// Profile picture problems only. They never force the platform offline.
    avatar_error: Option<String>,
    last_check_ms: u64,
    checking: bool,
}

#[derive(Default)]
struct Caches {
    twitch: PlatformCache,
    kick: PlatformCache,
}

impl Caches {
    fn platform(&self, platform: Platform) -> &PlatformCache {
        match platform {
            Platform::Twitch => &self.twitch,
            Platform::Kick => &self.kick,
        }
    }

    fn platform_mut(&mut self, platform: Platform) -> &mut PlatformCache {
        match platform {
            Platform::Twitch => &mut self.twitch,
            Platform::Kick => &mut self.kick,
        }
    }
}

struct Inner {
    config: Mutex<Config>,
    cache: Mutex<Caches>,
    wake: Condvar,
    events: Mutex<VecDeque<LiveEvent>>,
    started: OnceLock<()>,
}

static INNER: OnceLock<Arc<Inner>> = OnceLock::new();

fn inner() -> &'static Arc<Inner> {
    INNER.get_or_init(|| {
        Arc::new(Inner {
            config: Mutex::new(Config::default()),
            cache: Mutex::new(Caches::default()),
            wake: Condvar::new(),
            events: Mutex::new(VecDeque::new()),
            started: OnceLock::new(),
        })
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Starts the poller once. The thread sleeps until credentials and a target
/// list exist, so an app that never uses the streamers widgets does no network
/// work at all.
fn ensure_started() -> &'static Arc<Inner> {
    let inner = inner();
    inner.started.get_or_init(|| {
        let shared = inner.clone();
        std::thread::Builder::new()
            .name("rts-presence".to_owned())
            .spawn(move || poll_loop(shared))
            .ok();
    });
    inner
}

/// Installs one platform's app credentials. Empty strings clear them and stop
/// that platform's network work; the other platform keeps running.
pub fn configure(platform: Platform, client_id: &str, client_secret: &str) {
    let inner = ensure_started();
    {
        let mut config = lock(&inner.config);
        let entry = config.platform(platform);
        let id = client_id.trim();
        let secret = client_secret.trim();
        if entry.client_id != id || entry.client_secret != secret {
            entry.token = None;
            entry.token_expires_ms = 0;
            let mut cache = lock(&inner.cache);
            let cached = cache.platform_mut(platform);
            cached.last_error = None;
            cached.avatar_error = None;
        }
        entry.client_id = id.to_owned();
        entry.client_secret = secret.to_owned();
        let configured = entry.configured();
        if !configured {
            let mut cache = lock(&inner.cache);
            let cached = cache.platform_mut(platform);
            cached.statuses.clear();
            cached.updated_ms = now_ms();
            cached.avatar_error = None;
        }
    }
    inner.wake.notify_all();
}

pub fn configured(platform: Platform) -> bool {
    lock(&inner().config).platform_ref(platform).configured()
}

pub fn set_interval_ms(interval: u64) {
    let inner = ensure_started();
    let mut config = lock(&inner.config);
    config.interval_ms = interval.clamp(MIN_POLL_INTERVAL_MS, MAX_POLL_INTERVAL_MS);
    drop(config);
    inner.wake.notify_all();
}

/// Sets the streamers the widgets currently watch and the folder used for the
/// avatar cache. Called by the runtime whenever the project or `dynamic.json`
/// changes. Entries are split per platform and validated again here so a
/// hand-edited file cannot fan out the poller.
pub fn set_targets(entries: &[StreamerRef], assets_dir: &str) {
    let inner = ensure_started();
    let mut twitch_targets: Vec<String> = Vec::new();
    let mut kick_targets: Vec<String> = Vec::new();
    let limit = MAX_NOTIFICATION_STREAMERS + MAX_IS_LIVE_STREAMERS;
    for entry in entries {
        let login = entry.login.trim().to_ascii_lowercase();
        if !valid_streamer_login(entry.platform, &login) {
            continue;
        }
        let bucket = match entry.platform {
            Platform::Twitch => &mut twitch_targets,
            Platform::Kick => &mut kick_targets,
        };
        if bucket.len() >= limit {
            continue;
        }
        if !bucket.contains(&login) {
            bucket.push(login);
        }
    }
    let cache_dir = if assets_dir.trim().is_empty() {
        None
    } else {
        Some(Path::new(assets_dir).join("Streamers"))
    };
    let mut keep: HashSet<StreamerKey> = HashSet::new();
    for login in &twitch_targets {
        keep.insert((Platform::Twitch, login.clone()));
    }
    for login in &kick_targets {
        keep.insert((Platform::Kick, login.clone()));
    }
    {
        let mut config = lock(&inner.config);
        config.twitch.targets = twitch_targets;
        config.kick.targets = kick_targets;
        config.cache_dir = cache_dir;
    }
    {
        let mut cache = lock(&inner.cache);
        cache.twitch.statuses.retain(|key, _| keep.contains(key));
        cache.kick.statuses.retain(|key, _| keep.contains(key));
    }
    inner.wake.notify_all();
}

/// Drained by the runtime loop; never blocks.
pub fn take_events() -> Vec<LiveEvent> {
    let inner = inner();
    let mut events = lock(&inner.events);
    events.drain(..).collect()
}

pub fn snapshot() -> PresenceSnapshot {
    let inner = ensure_started();
    let cache = lock(&inner.cache);
    let mut streamers = HashMap::new();
    for (key, status) in cache.twitch.statuses.iter().chain(cache.kick.statuses.iter()) {
        streamers.insert(key.clone(), status.clone());
    }
    PresenceSnapshot {
        streamers,
        updated_ms: cache.twitch.updated_ms.max(cache.kick.updated_ms),
        active_alert: None,
    }
}

pub fn refresh_now() {
    ensure_started().wake.notify_all();
}

/// Blocking credential check used by the settings button. Runs on a C# worker
/// thread, never on the UI thread. With no targets it only validates the app
/// token; with targets it also refreshes the statuses.
pub fn check_now(platform: Platform) -> Value {
    let inner = ensure_started();
    let (client_id, secret) = {
        let config = lock(&inner.config);
        let entry = config.platform_ref(platform);
        (entry.client_id.clone(), entry.client_secret.clone())
    };
    if client_id.is_empty() || secret.is_empty() {
        set_error(
            &inner,
            platform,
            format!(
                "{} Client ID and Client Secret are not configured",
                platform.label()
            ),
        );
        return status_json();
    }
    set_checking(&inner, platform, true);
    let result = poll_platform(&inner, platform);
    finish_check(&inner, platform, result);
    status_json()
}

fn platform_status(platform: Platform, config: &Config, cache: &Caches) -> Value {
    let entry = config.platform_ref(platform);
    let cached = cache.platform(platform);
    let streamers: Vec<Value> = entry
        .targets
        .iter()
        .map(|login| {
            let status = cached.statuses.get(&(platform, login.clone()));
            json!({
                "login": login,
                "display_name": status.map(|item| item.display_name.clone()).unwrap_or_default(),
                "live": status.is_some_and(|item| item.live),
                "avatar": status.is_some_and(|item| item.avatar.is_some()),
                "checked_ms": status.map(|item| item.checked_ms).unwrap_or(0),
            })
        })
        .collect();
    json!({
        "platform": platform.as_str(),
        "configured": entry.configured(),
        "targets": entry.targets,
        "streamers": streamers,
        "checking": cached.checking,
        "last_error": cached.last_error,
        "avatar_error": cached.avatar_error,
        "updated_ms": cached.updated_ms,
        "last_check_ms": cached.last_check_ms,
    })
}

/// Combined status for the two settings cards. Credentials are never included.
pub fn status_json() -> Value {
    let inner = ensure_started();
    let config = lock(&inner.config);
    let cache = lock(&inner.cache);
    json!({
        "interval_ms": config.interval_ms,
        "avatar_cache": config.cache_dir.as_ref().map(|path| path.to_string_lossy().into_owned()),
        "twitch": platform_status(Platform::Twitch, &config, &cache),
        "kick": platform_status(Platform::Kick, &config, &cache),
    })
}

fn set_error(inner: &Arc<Inner>, platform: Platform, message: impl Into<String>) {
    let mut cache = lock(&inner.cache);
    let entry = cache.platform_mut(platform);
    entry.last_error = Some(message.into());
    entry.last_check_ms = now_ms();
    entry.checking = false;
}

fn set_checking(inner: &Arc<Inner>, platform: Platform, checking: bool) {
    lock(&inner.cache).platform_mut(platform).checking = checking;
}

/// A network or credential failure must never leave a stale ONLINE ring on the
/// panel. Cached avatars stay so the fallback still shows a face.
fn mark_offline(inner: &Arc<Inner>, platform: Platform) {
    let mut cache = lock(&inner.cache);
    let checked = now_ms();
    let entry = cache.platform_mut(platform);
    for status in entry.statuses.values_mut() {
        status.live = false;
        status.checked_ms = checked;
    }
    entry.updated_ms = checked;
}

fn finish_check(inner: &Arc<Inner>, platform: Platform, result: Result<(), String>) {
    let error = result.err();
    {
        let mut cache = lock(&inner.cache);
        let entry = cache.platform_mut(platform);
        entry.checking = false;
        entry.last_check_ms = now_ms();
        entry.last_error = error.clone();
    }
    if error.is_some() {
        mark_offline(inner, platform);
    }
}

fn poll_loop(inner: Arc<Inner>) {
    loop {
        let interval = lock(&inner.config).interval_ms;
        let mut worked = false;
        for platform in Platform::ALL {
            let ready = {
                let config = lock(&inner.config);
                let entry = config.platform_ref(platform);
                entry.configured() && !entry.targets.is_empty()
            };
            if !ready {
                continue;
            }
            worked = true;
            set_checking(&inner, platform, true);
            let result = poll_platform(&inner, platform);
            finish_check(&inner, platform, result);
        }

        let wait = if worked { interval } else { IDLE_WAIT_MS };
        let config = lock(&inner.config);
        let _ = inner
            .wake
            .wait_timeout(config, Duration::from_millis(wait));
    }
}

fn poll_platform(inner: &Arc<Inner>, platform: Platform) -> Result<(), String> {
    let (client_id, secret, targets, cache_dir) = {
        let config = lock(&inner.config);
        let entry = config.platform_ref(platform);
        (
            entry.client_id.clone(),
            entry.client_secret.clone(),
            entry.targets.clone(),
            config.cache_dir.clone(),
        )
    };
    if client_id.is_empty() || secret.is_empty() {
        return Err(format!(
            "{} Client ID and Client Secret are not configured",
            platform.label()
        ));
    }
    let agent = http_agent();
    let mut token = token_for(inner, platform, agent, &client_id, &secret)?;
    if targets.is_empty() {
        return Ok(());
    }
    let provider = provider(platform);
    let data = match provider.fetch_presence(agent, &token, &client_id, &targets) {
        Ok(data) => data,
        Err(error) if is_auth_error(&error) => {
            // An expired or revoked token must not keep the widgets red until
            // the next interval; fetch a fresh one and retry once.
            clear_token(inner, platform);
            token = token_for(inner, platform, agent, &client_id, &secret)?;
            provider.fetch_presence(agent, &token, &client_id, &targets)?
        }
        Err(error) => return Err(error),
    };
    update_cache(inner, platform, &targets, &data, cache_dir.as_deref(), agent);
    Ok(())
}

fn token_for(
    inner: &Arc<Inner>,
    platform: Platform,
    agent: &ureq::Agent,
    client_id: &str,
    client_secret: &str,
) -> Result<String, String> {
    {
        let config = lock(&inner.config);
        let entry = config.platform_ref(platform);
        if let Some(token) = &entry.token {
            if now_ms() + TOKEN_SLACK_MS < entry.token_expires_ms {
                return Ok(token.clone());
            }
        }
    }
    let (token, expires_in) = provider(platform).fetch_token(agent, client_id, client_secret)?;
    {
        let mut config = lock(&inner.config);
        let entry = config.platform(platform);
        entry.token = Some(token.clone());
        entry.token_expires_ms = now_ms()
            + expires_in
                .max(60)
                .saturating_mul(1000);
    }
    Ok(token)
}

fn clear_token(inner: &Arc<Inner>, platform: Platform) {
    let mut config = lock(&inner.config);
    let entry = config.platform(platform);
    entry.token = None;
    entry.token_expires_ms = 0;
}

fn is_auth_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("invalid access token")
        || lower.contains("invalid token")
}

fn update_cache(
    inner: &Arc<Inner>,
    platform: Platform,
    targets: &[String],
    data: &PresenceData,
    cache_dir: Option<&Path>,
    agent: &ureq::Agent,
) {
    let checked = now_ms();
    let previous = lock(&inner.cache).platform(platform).statuses.clone();
    let mut statuses = HashMap::new();
    let mut events = Vec::new();
    let mut avatar_error = data.avatar_error.clone();

    for login in targets {
        let key = (platform, login.clone());
        let is_live = data.live.get(login).copied().unwrap_or(false);
        let info = data.users.get(login);
        let display_name = info
            .map(|user| user.display_name.trim())
            .filter(|name| !name.is_empty())
            .unwrap_or(login)
            .to_owned();
        let cached_avatar = previous.get(&key).and_then(|status| status.avatar.clone());
        let avatar = match cached_avatar {
            Some(avatar) => Some(avatar),
            None => match info {
                Some(user) => match load_or_download_avatar(
                    agent, cache_dir, platform, login, &user.avatar_url,
                ) {
                    Ok(avatar) => avatar,
                    Err(error) => {
                        if avatar_error.is_none() {
                            avatar_error = Some(error);
                        }
                        None
                    }
                },
                None => None,
            },
        };
        if previous.get(&key).map(|status| status.live) == Some(false) && is_live {
            events.push(LiveEvent {
                platform,
                login: login.clone(),
                at_ms: checked,
            });
        }
        statuses.insert(
            key,
            StreamerStatus {
                platform,
                login: login.clone(),
                display_name,
                live: is_live,
                avatar,
                checked_ms: checked,
            },
        );
    }

    {
        let mut cache = lock(&inner.cache);
        let entry = cache.platform_mut(platform);
        entry.statuses = statuses;
        entry.updated_ms = checked;
        entry.last_error = None;
        entry.avatar_error = avatar_error;
    }
    if !events.is_empty() {
        let mut queue = lock(&inner.events);
        for event in events {
            if queue.len() >= MAX_EVENTS {
                queue.pop_front();
            }
            queue.push_back(event);
        }
    }
}

#[derive(Debug, Clone, Default)]
struct UserInfo {
    display_name: String,
    avatar_url: String,
}

#[derive(Debug, Clone, Default)]
struct PresenceData {
    /// Lowercase login -> profile.
    users: HashMap<String, UserInfo>,
    /// Lowercase login -> live flag.
    live: HashMap<String, bool>,
    /// A non-fatal profile/avatar problem. Live status still applies; only the
    /// picture is missing.
    avatar_error: Option<String>,
}

trait Provider: Sync {
    fn fetch_token(
        &self,
        agent: &ureq::Agent,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(String, u64), String>;

    fn fetch_presence(
        &self,
        agent: &ureq::Agent,
        token: &str,
        client_id: &str,
        logins: &[String],
    ) -> Result<PresenceData, String>;
}

static TWITCH_PROVIDER: TwitchProvider = TwitchProvider;
static KICK_PROVIDER: KickProvider = KickProvider;

fn provider(platform: Platform) -> &'static dyn Provider {
    match platform {
        Platform::Twitch => &TWITCH_PROVIDER,
        Platform::Kick => &KICK_PROVIDER,
    }
}

struct TwitchProvider;

impl Provider for TwitchProvider {
    fn fetch_token(
        &self,
        agent: &ureq::Agent,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(String, u64), String> {
        let response = agent
            .post("https://id.twitch.tv/oauth2/token")
            .send_form(&[
                ("client_id", client_id),
                ("client_secret", client_secret),
                ("grant_type", "client_credentials"),
            ])
            .map_err(|error| format!("Twitch token request failed: {error}"))?;
        let value: Value = response
            .into_json()
            .map_err(|error| format!("Twitch token response is not JSON: {error}"))?;
        let token = value
            .get("access_token")
            .and_then(Value::as_str)
            .map(|token| token.to_owned())
            .ok_or_else(|| "Twitch token response has no access_token".to_owned())?;
        let expires_in = value.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);
        Ok((token, expires_in))
    }

    fn fetch_presence(
        &self,
        agent: &ureq::Agent,
        token: &str,
        client_id: &str,
        logins: &[String],
    ) -> Result<PresenceData, String> {
        if logins.is_empty() {
            return Ok(PresenceData::default());
        }
        let users_value = helix_get(agent, token, client_id, "users", logins)?;
        let streams_value = helix_get(agent, token, client_id, "streams", logins)?;
        Ok(PresenceData {
            users: parse_twitch_users(&users_value),
            live: parse_twitch_live(&streams_value),
            avatar_error: None,
        })
    }
}

struct KickProvider;

impl Provider for KickProvider {
    fn fetch_token(
        &self,
        agent: &ureq::Agent,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(String, u64), String> {
        let response = agent
            .post("https://id.kick.com/oauth/token")
            .send_form(&[
                ("client_id", client_id),
                ("client_secret", client_secret),
                ("grant_type", "client_credentials"),
            ])
            .map_err(|error| format!("Kick token request failed: {error}"))?;
        let value: Value = response
            .into_json()
            .map_err(|error| format!("Kick token response is not JSON: {error}"))?;
        let token = value
            .get("access_token")
            .and_then(Value::as_str)
            .map(|token| token.to_owned())
            .ok_or_else(|| "Kick token response has no access_token".to_owned())?;
        let expires_in = value.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);
        Ok((token, expires_in))
    }

    fn fetch_presence(
        &self,
        agent: &ureq::Agent,
        token: &str,
        _client_id: &str,
        logins: &[String],
    ) -> Result<PresenceData, String> {
        if logins.is_empty() {
            return Ok(PresenceData::default());
        }
        let slugs: Vec<(String, String)> = logins
            .iter()
            .map(|login| ("slug".to_owned(), login.clone()))
            .collect();
        let channels_value = kick_get(agent, token, "channels", &slugs)?;
        let (live, ids) = parse_kick_channels(&channels_value);

        // Kick returns the profile picture from `/users`, and that endpoint
        // only accepts numeric ids. One extra batched request keeps avatars
        // visible for offline channels too.
        let mut users = HashMap::new();
        let mut avatar_error = None;
        if !ids.is_empty() {
            let mut values: Vec<u64> = ids.values().copied().collect();
            values.sort_unstable();
            let params: Vec<(String, String)> = values
                .iter()
                .map(|id| ("id".to_owned(), id.to_string()))
                .collect();
            match kick_get(agent, token, "users", &params) {
                Ok(value) => {
                    let by_id = parse_kick_users(&value);
                    for (slug, id) in &ids {
                        if let Some(user) = by_id.get(id) {
                            users.insert(slug.clone(), user.clone());
                        }
                    }
                }
                Err(error) => {
                    // A missing avatar must never hide the live status; the
                    // renderer falls back to the built-in silhouette. Keep the
                    // reason so `status_json` can explain the missing picture.
                    avatar_error = Some(error);
                }
            }
        }
        Ok(PresenceData {
            users,
            live,
            avatar_error,
        })
    }
}

fn http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let mut builder = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .user_agent("RustyTuringScreen/1.3.0 (+https://github.com/nawszym/rusty-turing-screen)");
        // ureq never installs native-tls on its own; without an explicit connector
        // every HTTPS request fails with "no TLS backend is configured".
        if let Ok(tls) = native_tls::TlsConnector::new() {
            builder = builder.tls_connector(Arc::new(tls));
        }
        builder.build()
    })
}

fn helix_get(
    agent: &ureq::Agent,
    token: &str,
    client_id: &str,
    endpoint: &str,
    logins: &[String],
) -> Result<Value, String> {
    let key = if endpoint == "users" {
        "login"
    } else {
        "user_login"
    };
    let query: Vec<String> = logins
        .iter()
        .map(|login| format!("{key}={}", encode(login)))
        .collect();
    let url = format!(
        "https://api.twitch.tv/helix/{endpoint}?{}&first=100",
        query.join("&")
    );
    let response = agent
        .get(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Client-Id", client_id)
        .call()
        .map_err(|error| format!("Twitch {endpoint} request failed: {error}"))?;
    response
        .into_json()
        .map_err(|error| format!("Twitch {endpoint} response is not JSON: {error}"))
}

fn kick_get(
    agent: &ureq::Agent,
    token: &str,
    endpoint: &str,
    params: &[(String, String)],
) -> Result<Value, String> {
    let query: Vec<String> = params
        .iter()
        .map(|(key, value)| format!("{key}={}", encode(value)))
        .collect();
    let url = format!("https://api.kick.com/public/v1/{endpoint}?{}", query.join("&"));
    let response = agent
        .get(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|error| format!("Kick {endpoint} request failed: {error}"))?;
    response
        .into_json()
        .map_err(|error| format!("Kick {endpoint} response is not JSON: {error}"))
}

fn encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Extracts the Helix `/users` payload. Kept separate from the HTTP call so the
/// shape is unit tested without a Twitch account.
fn parse_twitch_users(value: &Value) -> HashMap<String, UserInfo> {
    let mut users = HashMap::new();
    let Some(items) = value.get("data").and_then(Value::as_array) else {
        return users;
    };
    for item in items {
        let Some(login) = item.get("login").and_then(Value::as_str) else {
            continue;
        };
        let display_name = item
            .get("display_name")
            .and_then(Value::as_str)
            .unwrap_or(login)
            .to_owned();
        let avatar_url = item
            .get("profile_image_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        users.insert(
            login.to_ascii_lowercase(),
            UserInfo {
                display_name,
                avatar_url,
            },
        );
    }
    users
}

/// Extracts the Helix `/streams` payload into a `login -> live` map.
fn parse_twitch_live(value: &Value) -> HashMap<String, bool> {
    let mut live = HashMap::new();
    let Some(items) = value.get("data").and_then(Value::as_array) else {
        return live;
    };
    for item in items {
        let Some(login) = item.get("user_login").and_then(Value::as_str) else {
            continue;
        };
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("live");
        live.insert(login.to_ascii_lowercase(), kind.eq_ignore_ascii_case("live"));
    }
    live
}

/// Kick has been seen serialising numeric ids both as JSON numbers and as
/// strings. Accept either so a schema tweak cannot drop every avatar.
fn json_id(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        value
            .as_str()
            .and_then(|text| text.trim().parse::<u64>().ok())
    })
}

/// Extracts `slug -> live` and `slug -> broadcaster_user_id` from the Kick
/// `/public/v1/channels` payload.
#[allow(clippy::type_complexity)]
fn parse_kick_channels(value: &Value) -> (HashMap<String, bool>, HashMap<String, u64>) {
    let mut live = HashMap::new();
    let mut ids = HashMap::new();
    let Some(items) = value.get("data").and_then(Value::as_array) else {
        return (live, ids);
    };
    for item in items {
        let Some(slug) = item.get("slug").and_then(Value::as_str) else {
            continue;
        };
        let slug = slug.trim().to_ascii_lowercase();
        if slug.is_empty() {
            continue;
        }
        let is_live = item
            .get("stream")
            .and_then(|stream| stream.get("is_live"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        live.insert(slug.clone(), is_live);
        if let Some(id) = item.get("broadcaster_user_id").and_then(json_id) {
            ids.insert(slug, id);
        }
    }
    (live, ids)
}

/// Extracts `user_id -> profile` from the Kick `/public/v1/users` payload.
fn parse_kick_users(value: &Value) -> HashMap<u64, UserInfo> {
    let mut users = HashMap::new();
    let Some(items) = value.get("data").and_then(Value::as_array) else {
        return users;
    };
    for item in items {
        let Some(id) = item.get("user_id").and_then(json_id) else {
            continue;
        };
        let display_name = item
            .get("name")
            .or_else(|| item.get("username"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let avatar_url = item
            .get("profile_picture")
            .or_else(|| item.get("profile_pic"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        users.insert(
            id,
            UserInfo {
                display_name,
                avatar_url,
            },
        );
    }
    users
}

fn cache_name(platform: Platform, login: &str) -> String {
    login
        .chars()
        .filter(|character| {
            character.is_ascii_alphanumeric()
                || *character == '_'
                || (platform == Platform::Kick && *character == '-')
        })
        .collect::<String>()
        .to_ascii_lowercase()
}

fn load_or_download_avatar(
    agent: &ureq::Agent,
    cache_dir: Option<&Path>,
    platform: Platform,
    login: &str,
    url: &str,
) -> Result<Option<Arc<RgbaImage>>, String> {
    let name = cache_name(platform, login);
    if name.is_empty() {
        return Ok(None);
    }
    let file = format!("{}_{name}.png", platform.as_str());
    let path = cache_dir.map(|directory| directory.join(&file));
    if let Some(path) = &path {
        if let Ok(image) = image::open(path) {
            return Ok(Some(Arc::new(image.to_rgba8())));
        }
    }
    if url.is_empty() {
        return Ok(None);
    }
    let response = agent
        .get(url)
        .call()
        .map_err(|error| format!("{} avatar request failed: {error}", platform.label()))?;
    let mut bytes = Vec::new();
    use std::io::Read;
    response
        .into_reader()
        .take(MAX_AVATAR_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{} avatar download failed: {error}", platform.label()))?;
    // Kick serves WebP (and the occasional GIF); Twitch serves PNG/JPEG. All
    // four decoders are enabled in the workspace `image` features, so a
    // platform-side format change cannot silently drop every avatar again.
    let image = image::load_from_memory(&bytes).map_err(|error| {
        format!(
            "{} avatar format is not supported: {error}",
            platform.label()
        )
    })?;
    let mut rgba = image.to_rgba8();
    if rgba.width() > AVATAR_SIZE || rgba.height() > AVATAR_SIZE {
        rgba = image::imageops::resize(
            &rgba,
            AVATAR_SIZE,
            AVATAR_SIZE,
            image::imageops::FilterType::Triangle,
        );
    }
    if let Some(path) = &path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = rgba.save(path);
    }
    Ok(Some(Arc::new(rgba)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twitch_payloads_are_parsed_case_insensitively() {
        let users = parse_twitch_users(&json!({
            "data": [{
                "login": "xQc",
                "display_name": "xQc",
                "profile_image_url": "https://example/avatar.png"
            }]
        }));
        assert_eq!(users["xqc"].avatar_url, "https://example/avatar.png");
        assert_eq!(users["xqc"].display_name, "xQc");

        let live = parse_twitch_live(&json!({
            "data": [{ "user_login": "xQc", "type": "live" }]
        }));
        assert_eq!(live["xqc"], true);
    }

    #[test]
    fn kick_payloads_resolve_slugs_and_profile_pictures() {
        let (live, ids) = parse_kick_channels(&json!({
            "data": [
                {
                    "slug": "xQc",
                    "broadcaster_user_id": 42,
                    "stream": { "is_live": true }
                },
                {
                    "slug": "offline-chan",
                    "broadcaster_user_id": 7,
                    "stream": null
                }
            ]
        }));
        assert_eq!(live["xqc"], true);
        assert_eq!(live["offline-chan"], false);
        assert_eq!(ids["xqc"], 42);
        assert_eq!(ids["offline-chan"], 7);

        let users = parse_kick_users(&json!({
            "data": [
                { "user_id": 42, "name": "xQc", "profile_picture": "https://example/kick.webp" },
                { "user_id": "7", "username": "Offline Chan", "profile_pic": "" },
                { "user_id": 9, "name": "Aliased", "profile_picture": "https://example/kick.webp" }
            ]
        }));
        assert_eq!(users[&42].display_name, "xQc");
        assert_eq!(users[&42].avatar_url, "https://example/kick.webp");
        assert_eq!(users[&7].display_name, "Offline Chan");
        assert_eq!(users[&9].avatar_url, "https://example/kick.webp");
    }

    #[test]
    fn kick_ids_accept_numbers_and_numeric_strings() {
        assert_eq!(json_id(&json!(42)), Some(42));
        assert_eq!(json_id(&json!("42")), Some(42));
        assert_eq!(json_id(&json!(" 42 ")), Some(42));
        assert_eq!(json_id(&json!("xQc")), None);
        assert_eq!(json_id(&json!(null)), None);
    }

    #[test]
    fn cache_names_are_safe_and_platform_scoped() {
        assert_eq!(cache_name(Platform::Twitch, "xQc_123"), "xqc_123");
        assert_eq!(cache_name(Platform::Kick, "miau-chan"), "miau-chan");
        assert_eq!(cache_name(Platform::Twitch, "miau-chan"), "miauchan");
        assert_eq!(cache_name(Platform::Kick, "../evil"), "evil");
        assert!(cache_name(Platform::Twitch, "!!!").is_empty());
    }

    #[test]
    fn kick_avatars_decode_from_webp() {
        // An 8x8 lossy WebP, the format Kick serves profile pictures in. The
        // decoder is compiled in through the workspace `image` features.
        const WEBP: [u8; 66] = [
            82, 73, 70, 70, 58, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 32, 46, 0, 0, 0, 144, 1,
            0, 157, 1, 42, 8, 0, 8, 0, 1, 64, 38, 37, 160, 2, 116, 186, 0, 3, 152, 0, 254, 240,
            155, 67, 254, 3, 117, 241, 109, 50, 255, 238, 112, 63, 238, 201, 255, 246, 201, 255,
            169, 0, 0, 0,
        ];
        let image = image::load_from_memory(&WEBP).expect("the WebP decoder is enabled");
        assert_eq!(image.width(), 8);
        assert_eq!(image.height(), 8);
    }

    #[test]
    fn snapshot_lookup_is_platform_aware_and_case_insensitive() {
        let mut snapshot = PresenceSnapshot::default();
        snapshot.streamers.insert(
            (Platform::Twitch, "arquel".to_owned()),
            StreamerStatus {
                platform: Platform::Twitch,
                login: "arquel".to_owned(),
                display_name: "ArQuel".to_owned(),
                live: true,
                avatar: None,
                checked_ms: 0,
            },
        );
        assert!(snapshot.is_live(Platform::Twitch, "ARQUEL"));
        assert!(!snapshot.is_live(Platform::Kick, "arquel"));
        assert!(!snapshot.is_live(Platform::Twitch, "bob"));
    }
}
