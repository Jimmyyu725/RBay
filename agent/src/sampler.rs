//! Background sampling thread for live values, history and traffic totals.

use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{Components, Networks, System};

use crate::counters::{CounterSet, rate, round1};
use crate::history::{History, Point};
use crate::platform;
use crate::storage::DiskSet;
use crate::traffic::Traffic;

const INTERVAL: Duration = Duration::from_secs(2);
/// CPU load and rates need two readings; the first interval is kept short so
/// the server never answers with made-up zeros.
const WARM_UP: Duration = Duration::from_millis(500);
/// Longest startup delay for the first disk list; a blocked mount may exceed it.
const DISK_LIST_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub t: f64,
    pub cpu: f64,
    pub cores: Vec<f64>,
    pub mem: u64,
    pub mem_total: u64,
    pub arc: u64,
    pub rx: f64,
    pub tx: f64,
    pub rd: f64,
    pub wr: f64,
    pub temp: Option<f64>,
    pub nvme_temp: Option<f64>,
}

#[derive(Clone)]
pub struct HostInfo {
    pub host: String,
    pub kernel: String,
    pub uptime: u64,
    pub load: [f64; 3],
}

pub struct Metrics {
    pub sample: Sample,
    pub info: HostInfo,
    pub history: History,
    pub traffic: Traffic,
}

struct Sampler {
    system: System,
    networks: Networks,
    components: Option<Components>,
    disks: DiskSet,
    disk_updates: Receiver<DiskSet>,
    network_counters: CounterSet,
    disk_counters: CounterSet,
    last: Instant,
}

/// Blocks for the warm-up, then keeps sampling on its own thread.
pub fn spawn(disk_updates: Receiver<DiskSet>) -> Result<Arc<Mutex<Metrics>>, String> {
    let traffic = Traffic::new(unix_now() as u64);
    let mut sampler = Sampler::new(disk_updates)?;
    std::thread::sleep(WARM_UP);
    let (sample, bytes) = sampler.sample();
    let mut metrics =
        Metrics { info: host_info(), history: History::default(), traffic, sample: sample.clone() };
    metrics.apply(sample, bytes);
    let shared = Arc::new(Mutex::new(metrics));

    let target = shared.clone();
    std::thread::Builder::new()
        .name("sampler".into())
        .spawn(move || {
            loop {
                // Never sample back to back, even if one round was slow.
                let pause = INTERVAL.saturating_sub(sampler.last.elapsed()).max(WARM_UP);
                std::thread::sleep(pause);
                let (sample, bytes) = sampler.sample();
                let info = host_info();
                let mut metrics = target.lock().unwrap();
                metrics.info = info;
                metrics.apply(sample, bytes);
            }
        })
        .map_err(|e| format!("cannot start sampler thread: {e}"))?;
    Ok(shared)
}

impl Metrics {
    fn apply(&mut self, sample: Sample, network_bytes: [u64; 2]) {
        self.traffic.record(sample.t as u64, network_bytes);
        self.history.push(Point {
            t: sample.t,
            cpu: sample.cpu,
            mem: sample.mem,
            rx: sample.rx,
            tx: sample.tx,
            rd: sample.rd,
            wr: sample.wr,
            temp: sample.temp,
        });
        self.sample = sample;
    }
}

impl Sampler {
    fn new(disk_updates: Receiver<DiskSet>) -> Result<Self, String> {
        let mut system = System::new().map_err(|e| format!("cannot read system metrics: {e}"))?;
        let disks = disk_updates.recv_timeout(DISK_LIST_WAIT).unwrap_or_default();
        system.refresh_cpu_usage();
        let mut sampler = Self {
            system,
            networks: Networks::new().map_err(|e| format!("cannot read network metrics: {e}"))?,
            // Sensors are optional: without them temperatures are null.
            components: Components::new().ok(),
            disks,
            disk_updates,
            network_counters: CounterSet::default(),
            disk_counters: CounterSet::default(),
            last: Instant::now(),
        };
        sampler.advance_counters();
        Ok(sampler)
    }

    /// Returns (rx, tx) and (read, written) bytes since the previous call.
    fn advance_counters(&mut self) -> ([u64; 2], [u64; 2]) {
        self.networks.refresh(true);
        let network: HashMap<String, [u64; 2]> = self
            .networks
            .iter()
            .filter_map(|(name, data)| {
                let name = name.to_str().filter(|n| platform::is_counted_interface(n))?;
                Some((name.to_owned(), [data.total_received(), data.total_transmitted()]))
            })
            .collect();
        if let Some(disks) = self.disk_updates.try_iter().last() {
            self.disks = disks;
        }
        let disk = platform::disk_counters(&mut self.disks);
        (self.network_counters.advance(network), self.disk_counters.advance(disk))
    }

    fn sample(&mut self) -> (Sample, [u64; 2]) {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        let temperatures = match &mut self.components {
            Some(components) => {
                components.refresh(true);
                platform::pick_temperatures(components.iter().map(|c| (c.label(), c.temperature())))
            }
            None => platform::Temperatures::default(),
        };

        // Divide by measured monotonic time, not the nominal interval.
        let (network, disk) = self.advance_counters();
        let now = Instant::now();
        let elapsed = now.duration_since(self.last).as_secs_f64();
        self.last = now;

        let sample = Sample {
            t: (unix_now() * 1000.0).round() / 1000.0,
            cpu: percent(self.system.global_cpu_usage()),
            cores: self.system.cpus().iter().map(|c| percent(c.usage())).collect(),
            mem: self.system.used_memory(),
            mem_total: self.system.total_memory(),
            arc: platform::arc_bytes(),
            rx: rate(network[0], elapsed),
            tx: rate(network[1], elapsed),
            rd: rate(disk[0], elapsed),
            wr: rate(disk[1], elapsed),
            temp: temperatures.cpu,
            nvme_temp: temperatures.nvme,
        };
        (sample, network)
    }
}

fn host_info() -> HostInfo {
    let load = System::load_average().map_or([0.0; 3], |l| [l.one, l.five, l.fifteen]);
    HostInfo {
        host: System::host_name().unwrap_or_else(|_| "unknown".into()),
        kernel: System::kernel_long_version().unwrap_or_else(|_| "unknown".into()),
        uptime: System::uptime().unwrap_or(0),
        load: load.map(|v| (v * 100.0).round() / 100.0),
    }
}

fn percent(value: f32) -> f64 {
    if value.is_finite() { round1(f64::from(value).clamp(0.0, 100.0)) } else { 0.0 }
}

pub fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_is_always_in_range() {
        assert_eq!(percent(f32::NAN), 0.0);
        assert_eq!(percent(-1.0), 0.0);
        assert_eq!(percent(120.0), 100.0);
        assert_eq!(percent(12.34), 12.3);
    }
}
