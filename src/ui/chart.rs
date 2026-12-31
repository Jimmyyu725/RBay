use super::{Dashboard, kit::*};
use crate::i18n::msg;
use crate::model::*;
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Metric {
    Cpu,
    Ram,
    Temperature,
    Disk,
    Read,
    Write,
    Rx,
    Tx,
}
impl Metric {
    pub const CARDS: [Self; 4] = [Self::Cpu, Self::Ram, Self::Temperature, Self::Disk];
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => msg::cpu(),
            Self::Ram => msg::memory(),
            Self::Temperature => msg::cpu_temp(),
            Self::Disk => msg::disk_io(),
            Self::Read => msg::read(),
            Self::Write => msg::write(),
            Self::Rx => msg::download(),
            Self::Tx => msg::upload(),
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Ram => "memory",
            Self::Temperature => "temp",
            Self::Disk => "activity",
            Self::Read | Self::Rx => "down",
            Self::Write | Self::Tx => "up",
        }
    }
    pub fn color(self) -> u32 {
        match self {
            Self::Cpu | Self::Rx => BLUE,
            Self::Ram | Self::Tx => TEAL,
            Self::Temperature | Self::Write => ORANGE,
            Self::Read | Self::Disk => PURPLE,
        }
    }
    pub fn value(self, f: &Frame) -> Option<f64> {
        Some(match self {
            Self::Cpu => f.cpu,
            Self::Ram => f.memory?,
            Self::Temperature => f.temp?,
            Self::Disk => f.rd + f.wr,
            Self::Read => f.rd,
            Self::Write => f.wr,
            Self::Rx => f.rx * 8.,
            Self::Tx => f.tx * 8.,
        })
    }
    pub fn label_value(self, v: f64) -> String {
        match self {
            Self::Cpu | Self::Ram => format!("{v:.1} %"),
            Self::Temperature => format!("{v:.1} °C"),
            Self::Rx | Self::Tx => units(v, 1000., &["b/s", "Kb/s", "Mb/s", "Gb/s", "Tb/s"]),
            _ => units(v, 1000., &["B/s", "KB/s", "MB/s", "GB/s", "TB/s"]),
        }
    }
    pub fn formatted(self, f: Option<&Frame>) -> String {
        f.and_then(|f| self.value(f))
            .map(|v| self.label_value(v))
            .unwrap_or_else(|| "—".into())
    }
}

fn scale(peak: f64) -> f64 {
    if !peak.is_finite() || peak <= 0. {
        return 1.;
    }
    let step = 10f64.powf(peak.log10().floor());
    ((peak * 1.05 / step) * 2.).ceil() * step / 2.
}
fn stroke_path(w: &mut Window, pts: &[Point<Pixels>], width: f32, color: Rgba) {
    if pts.len() < 2 {
        return;
    }
    let mut line = PathBuilder::stroke(px(width));
    line.move_to(pts[0]);
    for &p in &pts[1..] {
        line.line_to(p)
    }
    if let Ok(path) = line.build() {
        w.paint_path(path, color);
    }
}

fn paint_series(w: &mut Window, pts: &[Point<Pixels>], bottom: Pixels, color: u32, small: bool) {
    if pts.len() < 2 {
        return;
    }
    let mut area = PathBuilder::fill();
    area.move_to(point(pts[0].x, bottom));
    for &p in pts {
        area.line_to(p)
    }
    area.line_to(point(pts[pts.len() - 1].x, bottom));
    area.close();
    if let Ok(path) = area.build() {
        let gradient = linear_gradient(
            180.,
            linear_color_stop(rgb(color).alpha(if small { 0.24 } else { 0.16 }), 0.),
            linear_color_stop(rgb(color).alpha(0.012), 1.),
        );
        w.paint_path(path, gradient);
    }
    stroke_path(w, pts, if small { 1.65 } else { 1.85 }, rgb(color));
}

#[derive(Clone)]
pub struct Plot {
    frames: Rc<Vec<Frame>>,
    metrics: Vec<Metric>,
    start: f64,
    end: f64,
    low: f64,
    high: f64,
    small: bool,
}

impl Plot {
    pub fn new(data: Rc<Vec<Frame>>, metrics: Vec<Metric>, span: u32, small: bool) -> Self {
        let end = data.last().map_or_else(now, |f| f.t);
        let mut peak = 0_f64;
        let mut floor = f64::MAX;
        for value in data
            .iter()
            .flat_map(|p| metrics.iter().filter_map(move |m| m.value(p)))
        {
            peak = peak.max(value);
            floor = floor.min(value);
        }
        let (low, high) =
            if small && matches!(metrics[0], Metric::Ram | Metric::Temperature | Metric::Cpu) {
                let margin =
                    ((peak - floor) * 0.12).max(if metrics[0] == Metric::Ram { 0.15 } else { 1.5 });
                ((floor.min(peak) - margin).max(0.), peak + margin)
            } else if matches!(metrics[0], Metric::Cpu | Metric::Ram) {
                (0., 100.)
            } else {
                (0., scale(peak))
            };
        Self {
            frames: data,
            metrics,
            start: end - span as f64,
            end,
            low,
            high,
            small,
        }
    }
    fn nearest(&self, fraction: f64) -> Option<&Frame> {
        let t = self.start + (self.end - self.start) * fraction;
        self.frames
            .iter()
            .min_by(|a, b| (a.t - t).abs().total_cmp(&(b.t - t).abs()))
            .filter(|f| (f.t - t).abs() < 18.)
    }
    fn paint(&self, b: Bounds<Pixels>, hover: Option<f64>, w: &mut Window) {
        let (x0, y0) = (b.origin.x, b.origin.y);
        let (width, height) = (b.size.width, b.size.height);
        let x = |t: f64| x0 + width * ((t - self.start) / (self.end - self.start)) as f32;
        let y = |val: f64| {
            y0 + px(2.)
                + (height - px(4.))
                    * (1. - (val - self.low) / (self.high - self.low)).clamp(0., 1.) as f32
        };
        if !self.small {
            for i in 0..=4 {
                let y = y(self.low + (self.high - self.low) * i as f64 / 4.);
                stroke_path(w, &[point(x0, y), point(x0 + width, y)], 1., rgb(0xe9eef6));
            }
        }
        let selected = hover.and_then(|pos| self.nearest(pos));
        if let Some(p) = selected {
            stroke_path(
                w,
                &[point(x(p.t), y0), point(x(p.t), y0 + height)],
                1.,
                rgb(0x9cacc8),
            );
        }
        for m in &self.metrics {
            let mut path = Vec::with_capacity(self.frames.len());
            let mut last = self.start;
            for f in self.frames.iter() {
                let value = m.value(f);
                if f.t - last > 25. || value.is_none() {
                    paint_series(w, &path, y0 + height, m.color(), self.small);
                    path.clear();
                }
                if let Some(n) = value {
                    path.push(point(x(f.t), y(n)));
                }
                last = f.t;
            }
            paint_series(w, &path, y0 + height, m.color(), self.small);
            if let Some((p, v)) = selected.and_then(|p| m.value(p).map(|v| (p, v))) {
                let center = point(x(p.t), y(v));
                w.paint_quad(quad(
                    Bounds::new(center - point(px(4.), px(4.)), size(px(8.), px(8.))),
                    px(4.),
                    rgb(m.color()),
                    px(1.5),
                    rgb(WHITE),
                    BorderStyle::Solid,
                ));
            }
        }
    }
    pub fn spark(self) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| self.paint(bounds, None, w),
        )
        .size_full()
    }

    pub fn graph(self, height: f32, hover: Option<f64>, cx: &Context<Dashboard>) -> Div {
        let plot_bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
        let recorder = plot_bounds.clone();
        let mut axis = col().h(px(height + 12.)).w(px(82.)).justify_between();
        for i in (0..=4).rev() {
            let value = self.low + (self.high - self.low) * i as f64 / 4.;
            axis = axis.child(text(
                if value == 0. {
                    "0".into()
                } else {
                    self.metrics[0].label_value(value)
                },
                11.,
                MUTED,
            ));
        }
        let mut times = row().ml(px(82.)).mt(px(3.)).justify_between();
        for i in 0..=4 {
            let t = self.start + (self.end - self.start) * i as f64 / 4.;
            times = times.child(text(
                clock(
                    t,
                    if self.end - self.start < 600. {
                        "%H:%M:%S"
                    } else {
                        "%H:%M"
                    },
                ),
                11.,
                MUTED,
            ))
        }
        let plot = row()
            .id("curve")
            .flex_1()
            .min_w_0()
            .h(px(height))
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if let Some(bounds) = plot_bounds.get() {
                    let p =
                        ((event.position.x - bounds.origin.x) / bounds.size.width).clamp(0., 1.);
                    this.hover = Some(p as f64);
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, in_plot, _, cx| {
                if !in_plot {
                    this.hover = None;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |bounds, _, _| recorder.set(Some(bounds)),
                    move |bounds, _, w, _| self.paint(bounds, hover, w),
                )
                .size_full(),
            );
        col().child(row().child(axis).child(plot)).child(times)
    }
}

impl Dashboard {
    pub fn chart(&self, m: Metric, h: f32, cx: &Context<Self>) -> Div {
        let metrics = match m {
            Metric::Rx => vec![m, Metric::Tx],
            Metric::Disk => vec![Metric::Read, Metric::Write],
            _ => vec![m],
        };
        let data = Rc::new(self.store.timeline.window(self.span));
        let plot = Plot::new(data, metrics, self.span, false);
        let selected = self.hover.and_then(|x| plot.nearest(x));
        let readout = selected.or_else(|| plot.frames.last());
        let mut legend = row().gap(px(18.)).h(px(32.)).mt(px(11.)).mb(px(12.));
        for series in &plot.metrics {
            let color = series.color();
            legend = legend.child(
                row()
                    .gap(px(6.))
                    .child(dot(color, 7.))
                    .child(text(series.label(), 12., TEXT))
                    .child(bold(series.formatted(readout), 14., INK)),
            )
        }
        if let Some(s) = selected {
            legend = legend
                .child(gap())
                .child(text(clock(s.t, "%H:%M:%S"), 12., BLUE))
        }
        let mut ranges = tabs();
        for (n, title) in [
            (300, msg::five_minutes()),
            (900, msg::fifteen_minutes()),
            (3600, msg::one_hour()),
        ] {
            ranges = ranges.child(tab(format!("period-{n}"), title, self.span == n).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.span = n;
                    this.hover = None;
                    cx.notify();
                }),
            ));
        }
        let title = if m == Metric::Rx {
            msg::net_speed()
        } else {
            m.label()
        };
        let graph = if plot.frames.len() < 2 {
            row().h(px(h + 32.)).justify_center().child(text(
                self.store
                    .problem(crate::feed::Feed::History)
                    .unwrap_or(msg::waiting_sample())
                    .to_string(),
                13.,
                MUTED,
            ))
        } else {
            plot.graph(h, self.hover, cx)
        };
        panel()
            .flex_1()
            .min_w_0()
            .p(px(20.))
            .child(
                row()
                    .child(heading(title).min_w_0().truncate())
                    .child(gap())
                    .child(ranges),
            )
            .child(legend)
            .child(graph)
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Metric, Plot, Rc, scale};
    #[test]
    fn network_uses_bits_disk_uses_bytes() {
        let f = Frame {
            rx: 125000.,
            rd: 1000000.,
            ..Default::default()
        };
        assert_eq!(Metric::Rx.formatted(Some(&f)), "1.00 Mb/s");
        assert_eq!(Metric::Disk.formatted(Some(&f)), "1.00 MB/s");
        assert_eq!(Metric::Temperature.formatted(Some(&f)), "—");
    }
    #[test]
    fn safe_zero_scale_and_real_timestamps() {
        let p = Plot::new(
            Rc::new(vec![
                Frame {
                    t: 190.,
                    ..Default::default()
                },
                Frame {
                    t: 300.,
                    ..Default::default()
                },
            ]),
            vec![Metric::Cpu],
            300,
            false,
        );
        assert!(p.nearest(0.2).is_none());
        assert_eq!(p.nearest(1.).unwrap().t, 300.);
        assert!(scale(0.) > 0.);
    }
}
