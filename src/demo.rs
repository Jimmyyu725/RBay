//! Standalone generated data for the first launch. No samples or network resources are bundled.
use crate::i18n::msg;
use crate::{
    feed::{Feed, Payload},
    model::*,
};
use chrono::{DateTime, Datelike, TimeDelta, Utc};
use std::collections::HashMap;

const GIB: u64 = 1 << 30;
const MEMORY: u64 = 32 * GIB;

fn series(t: f64) -> Frame {
    let wave = |period: f64| 0.5 + 0.5 * (t / period).sin();
    let burst = wave(13.).powi(8);
    Frame {
        t,
        cpu: 9. + 5. * wave(1.7) + 18. * wave(19.) + 32. * burst + 3. * wave(4.),
        memory: Some(43. + 2.5 * wave(36.) + 0.8 * wave(5.) + 0.7 * wave(2.2)),
        temp: Some(42. + 6. * wave(34.) + 5. * wave(6.5) + 2. * wave(2.3)),
        rx: 1e6
            * (1.3
                + 2.4 * wave(4.)
                + 4.3 * wave(35.)
                + 12. * wave(23.).powi(5)
                + 9. * wave(7.).powi(4)),
        tx: 1e6 * (0.3 + 1.4 * wave(6.3) + 3.2 * wave(31.).powi(3) + 3.3 * wave(10.).powi(6)),
        rd: 1e6 * (4. + 5. * wave(2.1) + 42. * burst),
        wr: 1e6 * (0.8 + 16. * wave(6.1).powi(4)),
    }
}

fn live(t: f64) -> Live {
    let f = series(t);
    let cores = (0..8)
        .map(|i| f.cpu * (1. + 0.42 * (t / 9. + i as f64 * std::f64::consts::FRAC_PI_4).sin()))
        .collect();
    let sample = Sample {
        t,
        cpu: f.cpu,
        cores,
        mem: (f.memory.unwrap() / 100. * MEMORY as f64) as u64,
        mem_total: MEMORY,
        arc: 0,
        rx: f.rx,
        tx: f.tx,
        rd: f.rd,
        wr: f.wr,
        temp: f.temp,
        nvme_temp: Some(37.4),
    };
    let containers = [
        "gallery", "library", "music", "notes", "cache", "database", "archive", "jobs",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| Container {
        id: None,
        name: name.to_string(),
        state: "running".into(),
        image: format!("demo/{name}:1.0"),
        status: if i == 7 {
            "Up 2 hours (unhealthy)".into()
        } else {
            "Up 5 days (healthy)".into()
        },
    })
    .collect();
    Live {
        sample,
        info: Host {
            manage: Vec::new(),
            web: false,
            site: false,
            host: "Atlas".into(),
            kernel: "Linux · 6.12".into(),
            cores: 8,
            uptime: 9. * 86400. + t.rem_euclid(86400.),
            load: [1.62, 1.47, 1.32],
            containers,
        },
    }
}

fn traffic(now: DateTime<Utc>) -> Traffic {
    let day = now.date_naive();
    let row = |label: String, index: usize, weight: u64| Bucket {
        label,
        rx: (30 + (index * 13 % 31) as u64) * weight,
        tx: (12 + (index * 7 % 13) as u64) * weight,
        lan_rx: 0,
        lan_tx: 0,
    };
    let hour = (0..24)
        .rev()
        .map(|n| {
            row(
                (now - TimeDelta::hours(n))
                    .format("%Y-%m-%d %H:00")
                    .to_string(),
                n as usize,
                GIB / 32,
            )
        })
        .collect();
    let days: Vec<Bucket> = (0..30)
        .rev()
        .map(|n| row((day - TimeDelta::days(n)).to_string(), n as usize, GIB))
        .collect();
    let month = (0..12)
        .rev()
        .map(|n| {
            let dt = day
                .with_day(1)
                .unwrap()
                .checked_sub_months(chrono::Months::new(n))
                .unwrap();
            row(dt.format("%Y-%m").to_string(), n as usize, 30 * GIB)
        })
        .collect();
    Traffic {
        since: Some((day - TimeDelta::days(365)).to_string()),
        hour,
        day: days,
        month,
        services: HashMap::new(),
    }
}

pub fn sample(feed: Feed) -> Payload {
    let t = (now() / 2.).floor() * 2.;
    match feed {
        Feed::Live => Payload::Live(Box::new(live(t))),
        Feed::History => {
            Payload::History((0..600).rev().map(|i| series(t - i as f64 * 6.)).collect())
        }
        Feed::Storage => Payload::Storage(Storage {
            checked: t,
            root: Some(Root {
                total: 500 * GIB,
                used: 128 * GIB,
                available: 367 * GIB,
            }),
            total: Some(8192 * GIB),
            used: Some(4700 * GIB),
            items: [
                (msg::demo_media(), 2480),
                (msg::demo_family(), 1320),
                (msg::demo_docs(), 520),
                (msg::demo_archive(), 380),
            ]
            .into_iter()
            .map(|(name, n)| Dataset {
                label: name.into(),
                bytes: n * GIB,
            })
            .collect(),
        }),
        Feed::Traffic => Payload::Traffic(traffic(Utc::now())),
        Feed::Services => Payload::Services(
            [
                msg::demo_photos(),
                msg::demo_movies(),
                msg::demo_music(),
                msg::demo_notes(),
                msg::demo_sync(),
                msg::demo_archive(),
            ]
            .iter()
            .map(|name| Service {
                name: (*name).to_owned(),
                href: String::new(),
                description: msg::demo_offline().into(),
            })
            .collect(),
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_history_fits_dashboard_windows() {
        let Payload::History(series) = sample(Feed::History) else {
            unreachable!()
        };
        assert_eq!(series.len(), 600);
        assert!(series.windows(2).all(|s| s[0].t < s[1].t));
        assert!(series.iter().all(|s| (0.0..100.).contains(&s.cpu)));
    }
    #[test]
    fn sample_services_have_no_links() {
        let Payload::Services(services) = sample(Feed::Services) else {
            unreachable!()
        };
        assert!(services.iter().all(|s| s.href.is_empty()));
    }
}
