//! One hour of samples kept in memory.

use std::collections::VecDeque;

use serde::Serialize;

pub const WINDOW_SECS: u64 = 3600;
/// Safety cap; the window holds about 1800 samples at the normal interval.
const MAX_POINTS: usize = 4000;

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub t: f64,
    pub cpu: f64,
    pub mem: u64,
    pub rx: f64,
    pub tx: f64,
    pub rd: f64,
    pub wr: f64,
    pub temp: Option<f64>,
}

#[derive(Default)]
pub struct History {
    points: VecDeque<Point>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Columns {
    t: Vec<f64>,
    cpu: Vec<f64>,
    mem: Vec<u64>,
    rx: Vec<f64>,
    tx: Vec<f64>,
    rd: Vec<f64>,
    wr: Vec<f64>,
    temp: Vec<Option<f64>>,
    mem_total: u64,
}

impl History {
    pub fn push(&mut self, point: Point) {
        // If the wall clock was set back, drop points from the "future" so
        // timestamps stay strictly increasing.
        while self.points.back().is_some_and(|last| last.t >= point.t) {
            self.points.pop_back();
        }
        let oldest = point.t - WINDOW_SECS as f64;
        self.points.push_back(point);
        while self.points.len() > MAX_POINTS
            || self.points.front().is_some_and(|first| first.t < oldest)
        {
            self.points.pop_front();
        }
    }

    pub fn columns(&self, now: f64, range_secs: u64, mem_total: u64) -> Columns {
        let from = now - range_secs.min(WINDOW_SECS) as f64;
        let mut out = Columns { mem_total, ..Columns::default() };
        for p in self.points.iter().filter(|p| p.t >= from) {
            out.t.push(p.t);
            out.cpu.push(p.cpu);
            out.mem.push(p.mem);
            out.rx.push(p.rx);
            out.tx.push(p.tx);
            out.rd.push(p.rd);
            out.wr.push(p.wr);
            out.temp.push(p.temp);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(t: f64) -> Point {
        Point { t, cpu: 1.0, mem: 2, rx: 0.0, tx: 0.0, rd: 0.0, wr: 0.0, temp: None }
    }

    #[test]
    fn keeps_one_hour_and_honours_range() {
        let mut history = History::default();
        for i in 0..=3000 {
            history.push(point(i as f64 * 2.0));
        }
        let all = history.columns(6000.0, 999_999, 7);
        assert_eq!(all.t.first(), Some(&2400.0));
        assert_eq!(all.t.last(), Some(&6000.0));
        assert_eq!(all.mem_total, 7);
        for len in [all.cpu.len(), all.mem.len(), all.rx.len(), all.wr.len(), all.temp.len()] {
            assert_eq!(len, all.t.len());
        }
        assert_eq!(history.columns(6000.0, 60, 7).t.len(), 31);
    }

    #[test]
    fn long_gap_drops_stale_points() {
        let mut history = History::default();
        history.push(point(100.0));
        history.push(point(10_000.0));
        assert_eq!(history.columns(10_000.0, 3600, 0).t, [10_000.0]);
    }

    #[test]
    fn clock_set_back_keeps_order() {
        let mut history = History::default();
        for t in [100.0, 102.0, 104.0, 101.0] {
            history.push(point(t));
        }
        assert_eq!(history.columns(104.0, 3600, 0).t, [100.0, 101.0]);
    }

    #[test]
    fn point_count_is_bounded() {
        let mut history = History::default();
        for i in 0..MAX_POINTS * 2 {
            history.push(point(i as f64 * 0.01));
        }
        assert_eq!(history.points.len(), MAX_POINTS);
    }
}
