//! AMD-only sensor providers.
//!
//! GPU metrics come from ADLX (the official AMD driver library, loaded at
//! runtime from `amdadlx64.dll`). CPU/GAM/RAM/disk/network come from sysinfo.
//! A missing sensor is reported as unavailable — it never breaks a frame.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sysinfo::{Disks, Networks, System};

/// One sensor reading. `numeric` drives bars/graphs; `display` is ready to be
/// substituted into a text binding such as `{cpu.usage}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SensorValue {
    pub id: String,
    pub numeric: Option<f64>,
    pub display: String,
    pub available: bool,
}

impl SensorValue {
    pub(crate) fn new(id: &str, numeric: Option<f64>, display: String) -> Self {
        Self { id: id.to_owned(), numeric, display, available: true }
    }

    pub(crate) fn unavailable(id: &str) -> Self {
        Self { id: id.to_owned(), numeric: None, display: "N/A".to_owned(), available: false }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SensorSnapshot {
    pub values: HashMap<String, SensorValue>,
    pub updated_ms: u64,

    #[serde(skip)]
    history: HashMap<String, VecDeque<f64>>,
}

impl SensorSnapshot {
    #[cfg(test)]
    pub(crate) fn set_history_for_test(&mut self, id: &str, values: Vec<f64>) {
        self.history.insert(id.to_owned(), values.into_iter().collect());
    }

    pub fn get(&self, id: &str) -> Option<&SensorValue> {
        self.values.get(id)
    }

    pub fn numeric(&self, id: &str) -> Option<f64> {
        self.values.get(id)?.numeric
    }

    pub fn history(&self, id: &str) -> Vec<f64> {
        self.history.get(id).map(|items| items.iter().copied().collect()).unwrap_or_default()
    }
}

pub const HISTORY_SIZE: usize = 32;

/// Background poller. The renderer only takes a read lock on the snapshot.
pub struct SensorHub {
    snapshot: Arc<RwLock<SensorSnapshot>>,
    /// Values supplied by the WinUI shell from an elevated LibreHardwareMonitor
    /// reader. They win over sysinfo/WMI for the same sensor id. An empty list
    /// simply disables the override.
    overrides: Arc<RwLock<Vec<SensorValue>>>,
    _worker: JoinHandle<()>,
}

impl SensorHub {
    /// Starts polling immediately and waits for the first snapshot so callers
    /// never render raw `{sensor.id}` placeholders.
    pub fn start() -> Self {
        let snapshot = Arc::new(RwLock::new(SensorSnapshot::default()));
        let shared = Arc::clone(&snapshot);
        let overrides = Arc::new(RwLock::new(Vec::new()));
        let shared_overrides = Arc::clone(&overrides);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            let mut collector = Collector::new();
            let mut first = true;
            loop {
                let mut values = collector.poll();
                apply_overrides(&mut values, &shared_overrides.read()
                    .expect("sensor overrides poisoned"));
                let now = chrono::Local::now();
                values.insert("time".to_owned(),
                    SensorValue::new("time", None, now.format("%H:%M:%S").to_string()));
                values.insert("date".to_owned(),
                    SensorValue::new("date", None, now.format("%Y-%m-%d").to_string()));

                let mut current = shared.write().expect("sensor snapshot poisoned");
                for (id, value) in &values {
                    if let Some(number) = value.numeric {
                        let history = current.history.entry(id.clone()).or_default();
                        history.push_back(number);
                        if history.len() > HISTORY_SIZE {
                            history.pop_front();
                        }
                    }
                }
                current.values = values;
                current.updated_ms = now.timestamp_millis() as u64;
                drop(current);
                if first {
                    first = false;
                    let _ = ready_tx.send(());
                }

                thread::sleep(Duration::from_secs(1));
            }
        });

        let _ = ready_rx.recv_timeout(Duration::from_secs(5));
        Self { snapshot, overrides, _worker: worker }
    }

    pub fn snapshot(&self) -> SensorSnapshot {
        self.snapshot.read().expect("sensor snapshot poisoned").clone()
    }

    /// Replaces the externally supplied sensor values. Called by the FFI bridge
    /// after each LibreHardwareMonitor poll; an empty list clears the override.
    pub fn set_overrides(&self, values: Vec<SensorValue>) {
        *self.overrides.write().expect("sensor overrides poisoned") = values;
    }
}

fn apply_overrides(values: &mut HashMap<String, SensorValue>, overrides: &[SensorValue]) {
    for value in overrides {
        values.insert(value.id.clone(), value.clone());
    }
}

struct Collector {
    system: System,
    disks: Disks,
    networks: Networks,
    tick_count: u64,
    previous_net: Option<(u64, u64, Instant)>,
    adlx: Option<adlx_lite::helper::AdlxHelper>,
    wmi: Option<wmi::WMIConnection>,
}

impl Collector {
    fn new() -> Self {
        // Only refresh CPU & memory (never enumerate all OS processes, which
        // wastes megabytes of RAM and significant CPU every second).
        let mut system = System::new();
        system.refresh_cpu_usage();
        system.refresh_memory();
        thread::sleep(Duration::from_millis(200));
        system.refresh_cpu_usage();

        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();

        Self {
            system,
            disks,
            networks,
            tick_count: 0,
            previous_net: None,
            adlx: None,
            wmi: None,
        }
    }

    fn poll(&mut self) -> HashMap<String, SensorValue> {
        let mut values = HashMap::with_capacity(24);
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        // Refresh disk capacity every 15 ticks (15 s) and re-enumerate network
        // interfaces every 30 ticks (30 s); counters refresh every tick.
        if self.tick_count > 0 && self.tick_count % 15 == 0 {
            self.disks.refresh(true);
        }
        self.networks.refresh(self.tick_count > 0 && self.tick_count % 30 == 0);
        self.tick_count = self.tick_count.wrapping_add(1);

        collect_system(
            &self.system,
            &self.disks,
            &self.networks,
            &mut self.previous_net,
            &mut values,
        );
        mark_cpu_temp_unavailable(&mut values);
        self.ensure_adlx();
        let wddm_usage = self.wddm_gpu_usage();
        if let Some(helper) = &self.adlx {
            collect_amd_gpu(helper, wddm_usage, &mut values);
        }
        values
    }

    fn ensure_adlx(&mut self) {
        if self.adlx.is_none() {
            self.adlx = adlx_lite::helper::AdlxHelper::new().ok();
        }
    }

    fn wddm_gpu_usage(&mut self) -> Option<f64> {
        use serde::Deserialize;
        use wmi::{COMLibrary, WMIConnection};

        #[derive(Deserialize)]
        #[serde(rename = "Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine")]
        struct Engine {
            #[serde(rename = "UtilizationPercentage")]
            utilization: u64,
        }

        if self.wmi.is_none() {
            let com = COMLibrary::new().ok()?;
            self.wmi = WMIConnection::new(com.into()).ok();
        }
        let connection = self.wmi.as_ref()?;
        match connection.raw_query::<Engine>(
            "SELECT UtilizationPercentage FROM \
             Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine",
        ) {
            Ok(engines) => engines.iter().map(|engine| engine.utilization).max().map(|v| v as f64),
            Err(_) => {
                // Drop stale connection so the next tick reconnects cleanly.
                self.wmi = None;
                None
            }
        }
    }
}

fn percent(part: u64, total: u64) -> f64 {
    if total == 0 { 0.0 } else { (part as f64 / total as f64) * 100.0 }
}

/// Bytes per second from two cumulative counters. `saturating_sub` keeps a
/// counter reset or an interface replacement from producing a negative rate.
fn network_rate(current: u64, previous: u64, seconds: f64) -> f64 {
    current.saturating_sub(previous) as f64 / seconds.max(0.001)
}

/// Network throughput is always displayed in MB/s, even for small values, so
/// the unit never jumps between B/s, KB/s and MB/s while a widget is live.
/// The numeric value stays in bytes per second for bars and graphs.
fn format_throughput(bytes_per_second: f64) -> String {
    format!("{:.2} MB/s", bytes_per_second / (1024.0 * 1024.0))
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{} {}", bytes, UNITS[unit]) }
    else { format!("{:.1} {}", value, UNITS[unit]) }
}

fn add_percent(values: &mut HashMap<String, SensorValue>, id: &str, value: f64) {
    values.insert(id.to_owned(), SensorValue::new(id, Some(value), format!("{:.0}%", value)));
}

fn add_bytes(values: &mut HashMap<String, SensorValue>, id: &str, bytes: u64) {
    values.insert(id.to_owned(), SensorValue::new(id, Some(bytes as f64), format_bytes(bytes)));
}

fn collect_system(
    system: &System,
    disks: &Disks,
    networks: &Networks,
    previous_net: &mut Option<(u64, u64, Instant)>,
    values: &mut HashMap<String, SensorValue>,
) {
    add_percent(values, "cpu.usage", system.global_cpu_usage() as f64);

    let used = system.used_memory();
    let total = system.total_memory();
    add_percent(values, "ram.used_pct", percent(used, total));
    add_bytes(values, "ram.used_bytes", used);
    add_bytes(values, "ram.total_bytes", total);

    let swap_used = system.used_swap();
    let swap_total = system.total_swap();
    add_percent(values, "swap.used_pct", percent(swap_used, swap_total));

    if let Some(disk) = disks.iter().next() {
        let total = disk.total_space();
        let used = total.saturating_sub(disk.available_space());
        add_percent(values, "disk.used_pct", percent(used, total));
        add_bytes(values, "disk.used_bytes", used);
        add_bytes(values, "disk.total_bytes", total);
    } else {
        values.insert("disk.used_pct".to_owned(), SensorValue::unavailable("disk.used_pct"));
    }

    // `received()`/`transmitted()` are deltas since the last refresh of this
    // Networks object. A fresh object is created every tick, so those would
    // always be 0. Use the totals since boot; the rate is derived from the
    // difference between ticks further below.
    let (mut received, mut transmitted) = (0u64, 0u64);
    for interface in networks.values() {
        received = received.saturating_add(interface.total_received());
        transmitted = transmitted.saturating_add(interface.total_transmitted());
    }
    add_bytes(values, "net.down_bytes", received);
    add_bytes(values, "net.up_bytes", transmitted);

    let now = Instant::now();
    if let Some((old_rx, old_tx, old_time)) = *previous_net {
        let seconds = now.duration_since(old_time).as_secs_f64();
        let down = network_rate(received, old_rx, seconds);
        let up = network_rate(transmitted, old_tx, seconds);
        for (id, rate) in [("net.down_bps", down), ("net.up_bps", up)] {
            values.insert(id.to_owned(), SensorValue::new(
                id, Some(rate), format_throughput(rate),
            ));
        }
    }
    *previous_net = Some((received, transmitted, now));

    let uptime = System::uptime();
    let days = uptime / 86_400;
    let hours = (uptime % 86_400) / 3_600;
    let minutes = (uptime % 3_600) / 60;
    let seconds = uptime % 60;
    values.insert("uptime".to_owned(), SensorValue::new(
        "uptime", Some(uptime as f64),
        format!("{days}d {hours:02}:{minutes:02}:{seconds:02}"),
    ));
}

/// LibreHardwareMonitor (through `rts_sensors_override`) is the single source
/// of truth for CPU temperature. Without an override - typically because the
/// app is not elevated - the value stays `N/A`; no sysinfo/WMI fallback is
/// attempted, so a frozen or ambient ACPI zone can never be shown as CPU temp.
fn mark_cpu_temp_unavailable(values: &mut HashMap<String, SensorValue>) {
    values.insert("cpu.temp".to_owned(), SensorValue::unavailable("cpu.temp"));
}

/// WDDM busiest-engine utilization - exactly the value Task Manager shows.
/// ADLX reports a different AMD-specific metric, so it is only a fallback.
#[cfg(test)]
fn busiest_engine_utilization(utilizations: &[u64]) -> Option<f64> {
    utilizations.iter().copied().max().map(|value| value as f64)
}

fn collect_amd_gpu(
    helper: &adlx_lite::helper::AdlxHelper,
    wddm_usage: Option<f64>,
    values: &mut HashMap<String, SensorValue>,
) {
    let Ok(system) = helper.system().gpus() else { return; };
    let Ok(gpu) = system.at(0) else {
        values.insert("gpu0.usage".to_owned(), SensorValue::unavailable("gpu0.usage"));
        return;
    };

    // ADLX reports VRAM in megabytes.
    if let Ok(megabytes) = gpu.total_vram() {
        add_bytes(values, "gpu0.vram_total", megabytes as u64 * 1024 * 1024);
    }

    let Ok(pms) = helper.system().performance_monitoring_services() else { return; };
    let Ok(support) = pms.supported_gpu_metrics(&gpu) else { return; };
    let Ok(metrics) = pms.current_gpu_metrics(&gpu) else { return; };

    macro_rules! metric {
        ($id:literal, $supported:ident, $read:ident, $format:expr) => {
            if support.$supported().unwrap_or(false) {
                if let Ok(value) = metrics.$read() {
                    let number = value as f64;
                    let display = $format(number);
                    values.insert($id.to_owned(), SensorValue::new($id, Some(number), display));
                }
            } else {
                values.insert($id.to_owned(), SensorValue::unavailable($id));
            }
        };
    }

    if let Some(usage) = wddm_usage {
        values.insert(
            "gpu0.usage".to_owned(),
            SensorValue::new("gpu0.usage", Some(usage), format!("{usage:.0}%")),
        );
    } else {
        metric!("gpu0.usage", is_supported_gpu_usage, usage, |v: f64| format!("{v:.0}%"));
    }
    metric!("gpu0.temp", is_supported_gpu_temperature, temperature,
        |v: f64| format!("{v:.0}°C"));
    metric!("gpu0.hotspot", is_supported_gpu_hotspot_temperature, hotspot_temperature,
        |v: f64| format!("{v:.0}°C"));
    metric!("gpu0.power", is_supported_gpu_power, power, |v: f64| format!("{v:.0} W"));
    metric!("gpu0.clock", is_supported_gpu_clock_speed, clock_speed,
        |v: f64| format!("{v:.0} MHz"));
    metric!("gpu0.fan_rpm", is_supported_gpu_fan_speed, fan_speed,
        |v: f64| format!("{v:.0} RPM"));
    // VRAM is reported in MB by ADLX; convert to bytes for consistent formatting.
    if support.is_supported_gpu_vram().unwrap_or(false) {
        if let Ok(megabytes) = metrics.vram() {
            add_bytes(values, "gpu0.vram_used", (megabytes as f64 * 1024.0 * 1024.0).round() as u64);
        }
    } else {
        values.insert("gpu0.vram_used".to_owned(), SensorValue::unavailable("gpu0.vram_used"));
    }

    if let (Some(used), Some(total)) = (values.get("gpu0.vram_used"), values.get("gpu0.vram_total")) {
        add_percent(values, "gpu0.vram_pct", percent(used.numeric.unwrap_or(0.0) as u64,
            total.numeric.unwrap_or(0.0) as u64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_uses_units() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn percent_handles_empty_total() {
        assert_eq!(percent(5, 0), 0.0);
        assert_eq!(percent(25, 100), 25.0);
    }

    #[test]
    fn unavailable_sensor_is_not_numeric() {
        let value = SensorValue::unavailable("cpu.temp");
        assert!(!value.available);
        assert_eq!(value.display, "N/A");
        assert_eq!(value.numeric, None);
    }

    #[test]
    fn overrides_win_over_collected_values() {
        let mut values = HashMap::new();
        values.insert("cpu.temp".to_owned(), SensorValue::new("cpu.temp", None, "N/A".to_owned()));
        values.insert("cpu.usage".to_owned(), SensorValue::new("cpu.usage", Some(5.0), "5%".to_owned()));
        apply_overrides(&mut values, &[
            SensorValue::new("cpu.temp", Some(48.5), "49 C".to_owned())
        ]);
        assert_eq!(values["cpu.temp"].numeric, Some(48.5));
        assert_eq!(values["cpu.usage"].numeric, Some(5.0));
    }

    #[test]
    fn gpu_usage_is_the_busiest_wddm_engine() {
        assert_eq!(busiest_engine_utilization(&[0, 53, 4, 1]), Some(53.0));
        assert_eq!(busiest_engine_utilization(&[]), None);
    }

    #[test]
    fn network_rate_uses_counter_difference() {
        assert_eq!(network_rate(1_000, 400, 2.0), 300.0);
        assert_eq!(network_rate(400, 400, 2.0), 0.0);
        assert_eq!(network_rate(100, 400, 2.0), 0.0);
        assert_eq!(network_rate(1_000, 0, 0.0), 1_000_000.0);
    }

    #[test]
    fn throughput_is_always_megabytes_per_second() {
        assert_eq!(format_throughput(0.0), "0.00 MB/s");
        assert_eq!(format_throughput(1024.0), "0.00 MB/s");
        assert_eq!(format_throughput(1024.0 * 1024.0), "1.00 MB/s");
        assert_eq!(format_throughput(1.5 * 1024.0 * 1024.0), "1.50 MB/s");
    }

    #[test]
    fn cpu_temp_without_override_is_unavailable() {
        let mut values = HashMap::new();
        mark_cpu_temp_unavailable(&mut values);
        assert_eq!(values["cpu.temp"].display, "N/A");
        assert!(!values["cpu.temp"].available);
        assert_eq!(values["cpu.temp"].numeric, None);
    }
}
