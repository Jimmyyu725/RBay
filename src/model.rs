use crate::i18n::msg;
use chrono::{DateTime, Local};
use serde::Deserialize;
use std::collections::HashMap;

pub fn now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.
}

pub fn clock(t: f64, format: &str) -> String {
    DateTime::from_timestamp(t as i64, 0)
        .map(|t| t.with_timezone(&Local).format(format).to_string())
        .unwrap_or_else(|| "—".into())
}

pub fn units(mut n: f64, step: f64, list: &[&str]) -> String {
    let mut i = 0;
    while n >= step && i + 1 < list.len() {
        n /= step;
        i += 1;
    }
    let precision = if i == 0 || n >= 100. {
        0
    } else if n >= 10. {
        1
    } else {
        2
    };
    format!("{n:.precision$} {}", list[i])
}

pub fn bytes(n: u64) -> String {
    units(n as f64, 1024., &["B", "KiB", "MiB", "GiB", "TiB", "PiB"])
}

pub fn uptime(t: f64) -> String {
    let minutes = t as u64 / 60;
    let hours = minutes / 60;
    if hours >= 24 {
        msg::uptime_days(hours / 24, hours % 24)
    } else {
        msg::uptime_hours(hours, minutes % 60)
    }
}

#[derive(Debug, Deserialize)]
pub struct Live {
    pub sample: Sample,
    pub info: Host,
}

#[derive(Debug, Deserialize)]
pub struct Host {
    pub host: String,
    pub kernel: String,
    pub uptime: f64,
    pub load: [f64; 3],
    pub cores: usize,
    pub containers: Vec<Container>,
    #[serde(default)]
    pub manage: Vec<String>,
    #[serde(default)]
    pub web: bool,
    #[serde(default)]
    pub site: bool,
}

impl Host {
    pub fn manages_containers(&self) -> bool {
        self.manage.iter().any(|name| name == "containers")
    }
}

#[derive(Debug, Deserialize)]
pub struct Container {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub state: String,
    pub status: String,
    pub image: String,
}

pub fn valid_container_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn container_state(state: &str) -> &str {
    match state {
        "running" => msg::running(),
        "exited" | "stopped" => msg::docker_stopped(),
        "paused" => msg::docker_paused(),
        "created" => msg::docker_created(),
        "restarting" => msg::docker_restarting(),
        "removing" => msg::docker_removing(),
        "dead" => msg::docker_dead(),
        other => other,
    }
}

impl Container {
    pub fn running(&self) -> bool {
        self.state == "running"
    }
    pub fn unhealthy(&self) -> bool {
        self.status.contains("unhealthy") || self.status.contains("health: starting")
    }
}

#[derive(Debug, Deserialize)]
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

#[derive(Debug, Deserialize)]
pub struct History {
    t: Vec<f64>,
    cpu: Vec<f64>,
    mem: Vec<f64>,
    temp: Vec<Option<f64>>,
    rx: Vec<f64>,
    tx: Vec<f64>,
    rd: Vec<f64>,
    wr: Vec<f64>,
    #[serde(rename = "memTotal")]
    total: f64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Frame {
    pub t: f64,
    pub cpu: f64,
    pub memory: Option<f64>,
    pub temp: Option<f64>,
    pub rx: f64,
    pub tx: f64,
    pub rd: f64,
    pub wr: f64,
}

fn percent(used: f64, total: f64) -> Option<f64> {
    if total > 0. {
        Some(used * 100. / total)
    } else {
        None
    }
}

impl From<&Sample> for Frame {
    fn from(s: &Sample) -> Self {
        Self {
            t: s.t,
            cpu: s.cpu,
            memory: percent(s.mem as f64, s.mem_total as f64),
            temp: s.temp,
            rx: s.rx,
            tx: s.tx,
            rd: s.rd,
            wr: s.wr,
        }
    }
}

impl History {
    pub fn frames(self) -> Option<Vec<Frame>> {
        let n = self.t.len();
        if [
            self.cpu.len(),
            self.mem.len(),
            self.temp.len(),
            self.rx.len(),
            self.tx.len(),
            self.rd.len(),
            self.wr.len(),
        ]
        .into_iter()
        .any(|len| len != n)
            || !self.t.windows(2).all(|w| w[0] < w[1])
        {
            return None;
        }
        Some(
            (0..n)
                .map(|i| Frame {
                    t: self.t[i],
                    cpu: self.cpu[i],
                    memory: percent(self.mem[i], self.total),
                    temp: self.temp[i],
                    rx: self.rx[i],
                    tx: self.tx[i],
                    rd: self.rd[i],
                    wr: self.wr[i],
                })
                .collect(),
        )
    }
}

#[derive(Debug, Default)]
pub struct Timeline {
    archive: Vec<Frame>,
    recent: std::collections::VecDeque<Frame>,
}

impl Timeline {
    pub fn archive(&mut self, frames: Vec<Frame>) {
        self.archive = frames;
    }

    pub fn push(&mut self, f: Frame) {
        if self.recent.back().is_some_and(|x| x.t >= f.t) {
            return;
        }
        if self.recent.back().is_some_and(|x| x.t < f.t - 30.) {
            // After a long interruption, use the server's backfill up to this sample.
            self.recent.clear();
        }
        self.recent.push_back(f);
        while self.recent.front().is_some_and(|x| x.t < f.t - 3600.) || self.recent.len() > 1900 {
            self.recent.pop_front();
        }
    }

    pub fn window(&self, seconds: u32) -> Vec<Frame> {
        let cut = self.recent.front().map_or(f64::INFINITY, |v| v.t);
        let end = self
            .recent
            .back()
            .or(self.archive.last())
            .map_or(0., |v| v.t);
        let start = end - seconds as f64;
        self.archive
            .iter()
            .filter(|p| p.t < cut)
            .chain(self.recent.iter())
            .filter(|p| p.t >= start)
            .copied()
            .collect()
    }
}

#[derive(Debug, Deserialize)]
pub struct Storage {
    pub checked: f64,
    pub root: Option<Root>,
    pub total: Option<u64>,
    pub used: Option<u64>,
    pub items: Vec<Dataset>,
}
#[derive(Debug, Deserialize)]
pub struct Root {
    pub total: u64,
    pub used: u64,
    pub available: u64,
}
#[derive(Debug, Deserialize)]
pub struct Dataset {
    pub label: String,
    pub bytes: u64,
}

pub struct Disk {
    pub total: u64,
    pub used: u64,
    pub free: u64,
    pub pct: f64,
}

impl Storage {
    pub fn disk(&self, pool: bool) -> Option<Disk> {
        let (total, used, free) = if pool {
            let (total, used) = (self.total?, self.used?);
            (total, used, total.checked_sub(used)?)
        } else {
            let root = self.root.as_ref()?;
            (root.total, root.used, root.available)
        };
        if total == 0 || used > total || free > total {
            return None;
        }
        // df excludes blocks reserved for root. ZFS reports unallocated space instead.
        Some(Disk {
            total,
            used,
            free,
            pct: percent(used as f64, used as f64 + free as f64)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Hour,
    Day,
    Month,
}
impl Period {
    pub fn key(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Month => "month",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Hour => msg::hourly(),
            Self::Day => msg::daily(),
            Self::Month => msg::monthly(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Traffic {
    pub since: Option<String>,
    pub hour: Vec<Bucket>,
    pub day: Vec<Bucket>,
    pub month: Vec<Bucket>,
    pub services: HashMap<String, Vec<Usage>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bucket {
    pub label: String,
    pub rx: u64,
    pub tx: u64,
    pub lan_rx: u64,
    pub lan_tx: u64,
}
#[derive(Debug, Deserialize)]
pub struct Usage {
    pub name: String,
    pub rx: u64,
    pub tx: u64,
}

impl Traffic {
    pub fn rows(&self, period: Period) -> &[Bucket] {
        match period {
            Period::Hour => &self.hour,
            Period::Day => &self.day,
            Period::Month => &self.month,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ServiceGroup {
    pub services: Vec<Service>,
}
#[derive(Debug, Deserialize)]
pub struct Service {
    pub name: String,
    pub href: String,
    #[serde(default)]
    pub description: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_space_only_affects_root() {
        let s:Storage=serde_json::from_str(r#"{"checked":1,"root":{"total":100,"used":40,"available":40},"total":100,"used":40,"items":[]}"#).unwrap();
        assert_eq!(s.disk(false).unwrap().pct, 50.);
        assert_eq!(s.disk(true).unwrap().pct, 40.);
        assert_eq!(s.disk(true).unwrap().free, 60);
    }
    #[test]
    fn missing_disks_are_not_zero() {
        let s: Storage = serde_json::from_str(
            r#"{"checked":1,"root":null,"total":null,"used":null,"items":[]}"#,
        )
        .unwrap();
        assert!(s.disk(false).is_none() && s.disk(true).is_none());
    }

    #[test]
    fn history_never_overwrites_newer_samples() {
        let mut timeline = Timeline::default();
        let at = |t| Frame {
            t,
            ..Default::default()
        };
        timeline.push(at(105.));
        timeline.push(at(105.));
        timeline.push(at(102.));
        timeline.archive(vec![at(60.), at(80.), at(105.), at(107.)]);
        timeline.push(at(107.));
        assert_eq!(
            timeline.window(30).iter().map(|f| f.t).collect::<Vec<_>>(),
            [80., 105., 107.]
        );
    }
    #[test]
    fn bounds_live_buffer() {
        let mut t = Timeline::default();
        for i in 0..2400 {
            t.push(Frame {
                t: i as f64 * 2.,
                ..Default::default()
            })
        }
        assert_eq!(t.window(3600).len(), 1801);
    }
    #[test]
    fn byte_and_rate_precision() {
        assert_eq!(bytes(1024 * 1024), "1.00 MiB");
        assert_eq!(bytes(1024_u64.pow(4)), "1.00 TiB");
        assert_eq!(bytes(0), "0 B");
        assert_eq!(uptime(3660.), msg::uptime_hours(1, 1));
    }
}
