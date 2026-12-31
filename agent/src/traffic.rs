//! Network byte totals since process start, bucketed by UTC hour, day and month.

use std::collections::BTreeMap;

use serde::Serialize;

const MAX_HOURS: usize = 72;
const MAX_DAYS: usize = 62;
const MAX_MONTHS: usize = 24;

/// Labels sort chronologically, so a `BTreeMap` keeps buckets in time order
/// even if the clock is adjusted.
type Buckets = BTreeMap<String, [u64; 2]>;

pub struct Traffic {
    since: String,
    hour: Buckets,
    day: Buckets,
    month: Buckets,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    label: String,
    rx: u64,
    tx: u64,
    /// LAN traffic is not measured separately; always zero.
    lan_rx: u64,
    lan_tx: u64,
}

#[derive(Serialize)]
pub struct Report {
    since: String,
    hour: Vec<Entry>,
    day: Vec<Entry>,
    month: Vec<Entry>,
    services: BTreeMap<String, ()>,
}

impl Traffic {
    pub fn new(unix_secs: u64) -> Self {
        let mut traffic = Self {
            since: labels(unix_secs).1,
            hour: Buckets::new(),
            day: Buckets::new(),
            month: Buckets::new(),
        };
        traffic.record(unix_secs, [0, 0]);
        traffic
    }

    pub fn record(&mut self, unix_secs: u64, bytes: [u64; 2]) {
        let (hour, day, month) = labels(unix_secs);
        add(&mut self.hour, hour, bytes, MAX_HOURS);
        add(&mut self.day, day, bytes, MAX_DAYS);
        add(&mut self.month, month, bytes, MAX_MONTHS);
    }

    pub fn report(&self) -> Report {
        Report {
            since: self.since.clone(),
            hour: entries(&self.hour),
            day: entries(&self.day),
            month: entries(&self.month),
            services: BTreeMap::new(),
        }
    }
}

fn add(buckets: &mut Buckets, label: String, bytes: [u64; 2], max: usize) {
    let total = buckets.entry(label).or_default();
    for i in 0..2 {
        total[i] = total[i].saturating_add(bytes[i]);
    }
    while buckets.len() > max {
        buckets.pop_first();
    }
}

fn entries(buckets: &Buckets) -> Vec<Entry> {
    buckets
        .iter()
        .map(|(label, [rx, tx])| Entry {
            label: label.clone(),
            rx: *rx,
            tx: *tx,
            lan_rx: 0,
            lan_tx: 0,
        })
        .collect()
}

/// UTC labels: `2024-02-29 13:00`, `2024-02-29`, `2024-02`.
fn labels(unix_secs: u64) -> (String, String, String) {
    let (year, month, day) = civil_date(unix_secs / 86_400);
    let hour = unix_secs % 86_400 / 3600;
    let day_label = format!("{year:04}-{month:02}-{day:02}");
    (format!("{day_label} {hour:02}:00"), day_label, format!("{year:04}-{month:02}"))
}

/// Gregorian date for a day count since 1970-01-01 (Hinnant's `civil_from_days`).
fn civil_date(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_labels() {
        assert_eq!(labels(0).0, "1970-01-01 00:00");
        assert_eq!(labels(951_782_400).1, "2000-02-29");
        assert_eq!(labels(1_709_211_599).0, "2024-02-29 12:00");
        assert_eq!(labels(1_735_689_599).0, "2024-12-31 23:00");
        assert_eq!(
            labels(1_735_689_600),
            ("2025-01-01 00:00".into(), "2025-01-01".into(), "2025-01".into(),)
        );
    }

    #[test]
    fn splits_at_boundaries_without_losing_bytes() {
        let mut traffic = Traffic::new(1_735_689_598);
        traffic.record(1_735_689_599, [10, 1]);
        traffic.record(1_735_689_600, [20, 2]);
        let report = traffic.report();
        assert_eq!(report.since, "2024-12-31");
        for buckets in [&report.hour, &report.day, &report.month] {
            assert_eq!(
                buckets.iter().map(|e| (e.rx, e.tx)).collect::<Vec<_>>(),
                [(10, 1), (20, 2)]
            );
        }
    }

    #[test]
    fn old_hours_are_dropped() {
        let mut traffic = Traffic::new(0);
        for hour in 0..200 {
            traffic.record(hour * 3600, [1, 1]);
        }
        let report = traffic.report();
        assert_eq!(report.hour.len(), MAX_HOURS);
        assert_eq!(report.hour.last().unwrap().label, "1970-01-09 07:00");
        assert_eq!(report.month[0].rx, 200);
    }

    #[test]
    fn wire_format() {
        let json = serde_json::to_value(Traffic::new(0).report()).unwrap();
        assert_eq!(json["services"], serde_json::json!({}));
        assert_eq!(
            json["day"][0],
            serde_json::json!({"label": "1970-01-01", "rx": 0, "tx": 0, "lanRx": 0, "lanTx": 0})
        );
    }
}
