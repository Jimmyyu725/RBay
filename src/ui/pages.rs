use super::*;
use crate::model::{Frame, bytes, uptime};
use std::rc::Rc;

fn fact(title: &str, value: impl Into<SharedString>) -> Div {
    col()
        .gap(px(6.))
        .child(text(title.to_owned(), 12.5, MUTED))
        .child(bold(value, 17., INK))
}
fn stat(title: &str, value: String) -> Div {
    panel()
        .flex_1()
        .min_w_0()
        .p(px(18.))
        .child(fact(title, value))
}
fn body() -> Div {
    col().w_full().gap(px(16.)).flex_none()
}
fn empty(s: impl Into<SharedString>) -> Div {
    row()
        .h(px(96.))
        .w_full()
        .justify_center()
        .child(text(s, 14., MUTED))
}

impl Dashboard {
    fn device(&self, width: f32, cx: &Context<Self>) -> Div {
        let info = self.store.live.as_ref().map(|l| &l.info);
        let pair = |v: Option<String>| v.unwrap_or_else(|| "—".into());
        let count = info.and_then(|i| {
            (!i.containers.is_empty()).then(|| {
                format!(
                    "{} / {}",
                    i.containers.iter().filter(|x| x.running()).count(),
                    i.containers.len()
                )
            })
        });
        let (status, color) = self.state();
        let compact = width < 1050.;
        let mut out = row()
            .flex_none()
            .w_full()
            .h(px(128.))
            .pr(px(if compact { 18. } else { 30. }))
            .gap(px(if compact { 10. } else { 17. }))
            .overflow_hidden()
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(0xf0ded3))
            .bg(linear_gradient(
                105.,
                linear_color_stop(rgb(0xffe7d6), 0.),
                linear_color_stop(rgb(0xfff7ef), 1.),
            ))
            .child(art(
                include_bytes!("../../assets/device.svg"),
                if compact { 120. } else { 158. },
                if compact { 87. } else { 115. },
            ))
            .child(
                col()
                    .gap(px(7.))
                    .child(
                        row()
                            .gap(px(10.))
                            .child(
                                bold(
                                    self.active
                                        .as_ref()
                                        .map(|r| r.profile.name.clone())
                                        .unwrap_or_else(|| "Atlas".into()),
                                    23.,
                                    INK,
                                )
                                .max_w(px(if compact { 120. } else { 190. }))
                                .truncate(),
                            )
                            .child(pill(status, color)),
                    )
                    .child(
                        text(
                            pair(info.map(|i| {
                                format!(
                                    "{}   ·   {} 逻辑核",
                                    if self.active.is_none() {
                                        "虚拟主机"
                                    } else {
                                        &i.host
                                    },
                                    i.cores
                                )
                            })),
                            13.,
                            TEXT,
                        )
                        .max_w(px(if compact { 200. } else { 244. }))
                        .truncate(),
                    ),
            )
            .child(gap());
        let sep = || div().w(px(1.)).h(px(38.)).bg(rgb(0xd5e1f5));
        out = out
            .child(fact("运行时间", pair(info.map(|i| uptime(i.uptime)))))
            .child(sep())
            .child(fact(
                "1 分钟负载",
                pair(info.map(|i| format!("{:.2}", i.load[0]))),
            ))
            .child(sep())
            .child(
                row()
                    .id("docker-summary")
                    .control("查看 Docker 容器")
                    .cursor_pointer()
                    .gap(px(6.))
                    .rounded(px(8.))
                    .hover(|s| s.bg(rgb(0xffe8d0)))
                    .child(fact("运行容器", pair(count)))
                    .child(icon("chevron", 15., MUTED))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.go(Page::Containers, window, cx)),
                    ),
            );
        out
    }

    fn metrics(&self, cx: &Context<Self>) -> Div {
        let frame = self.store.live.as_ref().map(|l| Frame::from(&l.sample));
        let data = Rc::new(self.store.timeline.window(300));
        let mut cards = row().gap(px(14.)).flex_none().w_full();
        for metric in Metric::CARDS {
            let color = metric.color();
            let value = metric.formatted(frame.as_ref());
            let (n, suffix) = value.split_once(' ').unwrap_or((&value, ""));
            let active = self.page == Page::Performance && self.metric == metric;
            let chart = Plot::new(data.clone(), vec![metric], 300, true);
            let card = panel()
                .id(metric.label())
                .control(format!("{} {}，性能详情", metric.label(), value))
                .h(px(151.))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .pt(px(15.))
                .gap(px(6.))
                .cursor_pointer()
                .hover(move |s| s.border_color(rgb(color).alpha(0.56)))
                .when(active, |s| s.border_color(rgb(color)))
                .child(
                    row()
                        .px(px(15.))
                        .gap(px(8.))
                        .child(tile(metric.icon(), color, 28.))
                        .child(bold(metric.label(), 13., TEXT)),
                )
                .child(
                    row()
                        .items_baseline()
                        .gap(px(5.))
                        .px(px(17.))
                        .child(bold(n.to_owned(), 27., INK))
                        .child(bold(suffix.to_owned(), 13., MUTED)),
                )
                .child(div().flex_1().min_h_0().w_full().child(chart.spark()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.metric = metric;
                    this.go(Page::Performance, window, cx)
                }));
            cards = cards.child(card);
        }
        cards
    }

    fn disk(&self, pool: bool, full: bool) -> Div {
        let disk = self
            .store
            .storage
            .as_ref()
            .filter(|s| (model::now() - s.checked).abs() <= 120.)
            .and_then(|s| s.disk(pool));
        let (name, base) = if pool {
            ("存储池", BLUE)
        } else {
            ("系统卷", PURPLE)
        };
        let mut title = row()
            .gap(px(8.))
            .child(icon("drive", 17., base))
            .child(bold(name, 14., INK))
            .child(gap());
        let mut content = col().gap(px(11.)).flex_none();
        if let Some(disk) = disk {
            let color = if disk.pct >= 90. {
                RED
            } else if disk.pct >= 80. {
                ORANGE
            } else {
                base
            };
            title = title.child(bold(format!("{:.1}%", disk.pct), 14., color));
            content = content.child(title).child(bar(disk.pct, color)).child(
                row()
                    .child(text(format!("已用 {}", bytes(disk.used)), 12., TEXT))
                    .child(gap())
                    .child(text(format!("共 {}", bytes(disk.total)), 12., MUTED)),
            );
            if full {
                let label = if pool { "未分配" } else { "可用" };
                content = content.child(line()).child(fact(label, bytes(disk.free)));
            }
        } else {
            let reason =
                if self.store.storage.is_none() && self.store.problem(Feed::Storage).is_none() {
                    "正在读取…"
                } else {
                    "暂无有效容量数据"
                };
            content = content.child(title).child(text(reason, 13., MUTED));
        }
        content
    }

    pub(super) fn overview(&self, height: f32, width: f32, cx: &Context<Self>) -> Div {
        let lower = (height - 404.).max(290.);
        let capacity = panel()
            .id("capacity")
            .control("存储容量详情")
            .h_full()
            .w(px((width * 0.285).clamp(282., 390.)))
            .p(px(20.))
            .justify_between()
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(0xb6cef7)))
            .child(
                row()
                    .h(px(31.))
                    .child(heading("存储空间"))
                    .child(gap())
                    .child(icon("chevron", 16., MUTED)),
            )
            .when(self.has_pool(), |s| s.child(self.disk(true, false)))
            .when(!self.has_pool(), |s| {
                s.child(
                    col()
                        .gap(px(8.))
                        .child(fact(
                            "系统卷可用空间",
                            self.store
                                .storage
                                .as_ref()
                                .filter(|s| (model::now() - s.checked).abs() <= 120.)
                                .and_then(|s| s.root.as_ref())
                                .map(|r| bytes(r.available))
                                .unwrap_or_else(|| "—".into()),
                        ))
                        .child(text("各卷容量单独统计", 12., MUTED)),
                )
            })
            .child(line())
            .child(self.disk(false, false))
            .child(
                row()
                    .gap(px(5.))
                    .child(icon("temp", 15., MUTED))
                    .child(text("固态硬盘温度", 12.5, MUTED))
                    .child(gap())
                    .child(bold(
                        self.store
                            .live
                            .as_ref()
                            .and_then(|l| l.sample.nvme_temp)
                            .map(|v| format!("{v:.1} °C"))
                            .unwrap_or_else(|| "—".into()),
                        13.,
                        TEXT,
                    )),
            )
            .on_click(cx.listener(|this, _, window, cx| this.go(Page::Storage, window, cx)));
        body()
            .child(self.device(width, cx))
            .child(self.metrics(cx))
            .child(
                row()
                    .items_stretch()
                    .gap(px(16.))
                    .flex_none()
                    .h(px(lower))
                    .child(self.chart(Metric::Rx, lower - 167., cx))
                    .child(capacity),
            )
    }

    pub(super) fn performance(&self, cx: &Context<Self>) -> Div {
        let mut page =
            body()
                .child(self.metrics(cx))
                .child(
                    row()
                        .items_stretch()
                        .child(self.chart(self.metric, 175., cx)),
                );
        if let Some(l) = &self.store.live {
            let s = &l.sample;
            page = page.child(
                row()
                    .gap(px(14.))
                    .child(stat(
                        "内存已用 / 总量",
                        format!("{} / {}", bytes(s.mem), bytes(s.mem_total)),
                    ))
                    .child(if s.arc > 0 {
                        stat("ZFS ARC", bytes(s.arc))
                    } else {
                        stat("逻辑核心数", l.info.cores.to_string())
                    })
                    .child(stat(
                        "1 / 5 / 15 分钟负载",
                        format!(
                            "{:.2}  ·  {:.2}  ·  {:.2}",
                            l.info.load[0], l.info.load[1], l.info.load[2]
                        ),
                    )),
            );
            let mut cores = panel().p(px(20.)).gap(px(15.)).child(
                row().child(heading("各核心负载")).child(gap()).child(text(
                    l.info.kernel.clone(),
                    13.,
                    MUTED,
                )),
            );
            for (i, group) in s.cores.chunks(6).enumerate() {
                let mut line = row().gap(px(18.));
                for (j, load) in group.iter().enumerate() {
                    line = line.child(
                        col()
                            .flex_1()
                            .gap(px(5.))
                            .child(
                                row()
                                    .child(text(format!("CPU {}", i * 6 + j), 12., TEXT))
                                    .child(gap())
                                    .child(bold(format!("{load:.0}%"), 12., INK)),
                            )
                            .child(bar(*load, if *load > 85. { ORANGE } else { BLUE })),
                    );
                }
                cores = cores.child(line);
            }
            page = page.child(cores);
        }
        page
    }

    fn has_pool(&self) -> bool {
        self.store
            .storage
            .as_ref()
            .and_then(|s| s.disk(true))
            .is_some()
    }
    pub(super) fn storage(&self, cx: &Context<Self>) -> Div {
        let mut page = body().child(
            row()
                .gap(px(16.))
                .items_stretch()
                .when(self.has_pool(), |s| {
                    s.child(panel().flex_1().p(px(20.)).child(self.disk(true, true)))
                })
                .child(panel().flex_1().p(px(20.)).child(self.disk(false, true))),
        );
        if let Some(storage) = self
            .store
            .storage
            .as_ref()
            .filter(|s| (model::now() - s.checked).abs() <= 120.)
        {
            let mut list = panel().px(px(20.)).pb(px(12.)).child(
                row()
                    .h(px(60.))
                    .child(heading(if self.has_pool() {
                        "数据集 · 已用空间"
                    } else {
                        "挂载卷 · 已用空间"
                    }))
                    .child(gap())
                    .child(text(
                        format!("{} 采样", clock(storage.checked, "%H:%M:%S")),
                        12.,
                        MUTED,
                    )),
            );
            let largest = storage.items.first().map_or(1, |v| v.bytes.max(1));
            if storage.items.is_empty() {
                list = list.child(empty("主机未返回其他存储条目。"));
            }
            for (index, item) in storage.items.iter().enumerate() {
                let color = [BLUE, TEAL, PURPLE, 0x4989bd, 0xb36391, ORANGE][index % 6];
                list = list.child(line()).child(
                    row()
                        .h(px(52.))
                        .gap(px(12.))
                        .child(tile("drive", color, 28.))
                        .child(bold(item.label.clone(), 13., INK).w(px(178.)).truncate())
                        .child(
                            div()
                                .flex_1()
                                .child(bar(item.bytes as f64 * 100. / largest as f64, color)),
                        )
                        .child(bold(bytes(item.bytes), 13., TEXT).w(px(100.)).text_right()),
                );
            }
            page = page.child(list);
        }
        page.child(
            row()
                .gap(px(8.))
                .child(text(
                    "各条按已用量对比，不代表占用率。共享存储的卷请勿相加。",
                    12.,
                    MUTED,
                ))
                .child(gap())
                .child(
                    button("shares")
                        .control("共享文件")
                        .child(bold("共享文件", 13., BLUE))
                        .child(icon("chevron", 12., BLUE))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.go(Page::Files, window, cx)),
                        ),
                ),
        )
    }
    pub(super) fn network(&self, cx: &Context<Self>) -> Div {
        let mut page = body().child(
            row()
                .items_stretch()
                .child(self.chart(Metric::Rx, 156., cx)),
        );
        let Some(t) = &self.store.traffic else {
            return page.child(panel().child(empty("暂无流量记录")));
        };
        let mut ranges = tabs();
        for p in [Period::Hour, Period::Day, Period::Month] {
            ranges = ranges.child(
                tab(p.key(), p.label(), p == self.period).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.period = p;
                        cx.notify();
                    },
                )),
            );
        }
        let split = self.active.as_ref().is_some_and(|r| r.profile.portal);
        let rows = t.rows(self.period);
        let range = match (rows.first(), rows.last()) {
            (Some(a), Some(b)) => format!(
                "{} — {}  ·  {}",
                a.label,
                b.label,
                if split { "主机时间" } else { "UTC" }
            ),
            _ => "暂无记录".to_string(),
        };
        let mut history = panel().px(px(20.)).py(px(16.)).gap(px(12.)).child(
            row()
                .gap(px(14.))
                .child(heading("流量统计"))
                .child(text(range, 12., MUTED))
                .child(gap())
                .child(ranges),
        );
        if !rows.is_empty() {
            let sum = |field: fn(&model::Bucket) -> u64| {
                bytes(rows.iter().map(field).fold(0, u64::saturating_add))
            };
            history = history.child(
                row()
                    .rounded(px(10.))
                    .p(px(16.))
                    .bg(rgb(0xf5f8fe))
                    .justify_between()
                    .child(fact(
                        if split {
                            "互联网下载"
                        } else {
                            "累计接收"
                        },
                        sum(|r| r.rx),
                    ))
                    .child(fact(
                        if split {
                            "互联网上传"
                        } else {
                            "累计发送"
                        },
                        sum(|r| r.tx),
                    ))
                    .when(split, |d| {
                        d.child(fact("局域网接收", sum(|r| r.lan_rx)))
                            .child(fact("局域网发送", sum(|r| r.lan_tx)))
                    })
                    .when(!split, |d| {
                        d.child(fact("统计时段数", rows.len().to_string()))
                    }),
            );
        }
        let mut view = tabs();
        for (usage, name) in [(false, "时段明细"), (true, "服务用量")] {
            if usage && t.services.values().all(Vec::is_empty) {
                continue;
            }
            view = view.child(tab(name, name, self.traffic_services == usage).on_click(
                cx.listener(move |s, _, _, cx| {
                    s.traffic_services = usage;
                    cx.notify()
                }),
            ));
        }
        history = history.child(row().child(view).child(gap()).child(text(
            format!("自 {} 起记录", t.since.as_deref().unwrap_or("—")),
            12.,
            MUTED,
        )));
        let cell = |v: String| bold(v, 13., TEXT).flex_1().text_right();
        if self.traffic_services && !t.services.values().all(Vec::is_empty) {
            history = history.child(text(
                "服务统计范围可能重叠，不能相加作为互联网总量。",
                12.,
                MUTED,
            ));
            let services = t
                .services
                .get(self.period.key())
                .map_or(&[][..], Vec::as_slice);
            if services.is_empty() {
                history = history.child(empty("暂无服务统计"));
            }
            for s in services {
                history = history.child(line()).child(
                    row()
                        .child(bold(s.name.clone(), 13., INK).flex_1().truncate())
                        .child(cell(format!("接收  {}", bytes(s.rx))))
                        .child(cell(format!("发送  {}", bytes(s.tx)))),
                );
            }
        } else {
            history = history.child(
                row().child(text("时间", 12., MUTED).w(px(145.))).children(
                    ["接收", "发送", "局域网接收", "局域网发送"]
                        .into_iter()
                        .take(if split { 4 } else { 2 })
                        .map(|s| text(s, 12., MUTED).flex_1().text_right()),
                ),
            );
            for r in rows.iter().rev() {
                history = history.child(line()).child(
                    row()
                        .child(text(r.label.clone(), 13., TEXT).w(px(145.)))
                        .children(
                            [r.rx, r.tx, r.lan_rx, r.lan_tx]
                                .into_iter()
                                .take(if split { 4 } else { 2 })
                                .map(|v| cell(bytes(v))),
                        ),
                );
            }
        }
        page = page.child(history);
        page
    }

    pub(super) fn containers(&self, cx: &Context<Self>) -> Div {
        let Some(l) = &self.store.live else {
            return panel().child(empty("等待 Docker 数据…"));
        };
        let list = &l.info.containers;
        let total = list.len();
        let running = list.iter().filter(|c| c.running()).count();
        let issues = list
            .iter()
            .filter(|c| !c.running() || c.unhealthy())
            .count();
        let mut filter = tabs();
        for (i, name) in [
            format!("全部  {total}"),
            format!("运行中  {running}"),
            format!("需关注  {issues}"),
        ]
        .into_iter()
        .enumerate()
        {
            filter = filter.child(tab(("filter", i), name, self.filter == i).on_click(
                cx.listener(move |s, _, _, cx| {
                    s.filter = i;
                    s.expanded = None;
                    cx.notify()
                }),
            ));
        }
        let mut section = panel()
            .p(px(18.))
            .child(
                row()
                    .child(filter)
                    .child(gap())
                    .child(text("点击容器以查看详情", 12., MUTED)),
            );
        section = section.child(
            row()
                .h(px(43.))
                .px(px(10.))
                .mt(px(8.))
                .child(text("容器名称", 12., MUTED).w(px(235.)))
                .child(text("镜像", 12., MUTED).flex_1())
                .child(text("状态", 12., MUTED).w(px(110.))),
        );
        let mut shown = 0;
        for c in list {
            if (self.filter == 1 && !c.running())
                || (self.filter == 2 && c.running() && !c.unhealthy())
            {
                continue;
            }
            let name = c.name.clone();
            let expanded = self.expanded.as_ref() == Some(&name);
            let (status, color) = if !c.running() {
                (c.state.clone(), RED)
            } else if c.unhealthy() {
                ("需关注".into(), ORANGE)
            } else {
                ("运行中".into(), GREEN)
            };
            section = section.child(line()).child(
                row()
                    .id(format!("docker-{name}"))
                    .control(format!("{name}，{status}，{}", c.image))
                    .h(px(49.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .hover(|s| s.bg(rgb(SOFT)))
                    .cursor_pointer()
                    .when(expanded, |s| s.bg(rgb(SKY)))
                    .child(
                        row()
                            .w(px(235.))
                            .flex_none()
                            .gap(px(8.))
                            .pr(px(8.))
                            .child(icon("cube", 16., BLUE))
                            .child(bold(c.name.clone(), 13., INK).truncate().min_w_0()),
                    )
                    .child(
                        text(c.image.clone(), 13., TEXT)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .mr(px(10.)),
                    )
                    .child(
                        row()
                            .w(px(110.))
                            .flex_none()
                            .justify_between()
                            .child(pill(status, color))
                            .child(icon(if expanded { "down" } else { "chevron" }, 14., MUTED)),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.expanded = (!expanded).then(|| name.clone());
                        s.copied = None;
                        cx.notify();
                    })),
            );
            if expanded {
                let image = c.image.clone();
                let copied = self.copied.as_ref() == Some(&image);
                section = section.child(
                    col()
                        .gap(px(7.))
                        .p(px(14.))
                        .child(text(c.image.clone(), 13., INK).whitespace_normal())
                        .child(
                            row()
                                .child(text(c.status.clone(), 13., TEXT))
                                .child(gap())
                                .child(
                                    button("copy-image")
                                        .control("复制镜像名")
                                        .child(icon(
                                            if copied { "check" } else { "copy" },
                                            14.,
                                            BLUE,
                                        ))
                                        .child(text(
                                            if copied {
                                                "已复制"
                                            } else {
                                                "复制镜像名"
                                            },
                                            13.,
                                            BLUE,
                                        ))
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                image.clone(),
                                            ));
                                            s.copied = Some(image.clone());
                                            cx.notify();
                                        })),
                                ),
                        ),
                );
            }
            shown += 1;
        }
        if shown == 0 {
            section = section.child(empty(if total == 0 {
                "暂无容器数据。采集端默认不读取 Docker。"
            } else {
                "没有符合此条件的容器"
            }));
        }
        section
    }

    pub(super) fn health(&self, cx: &Context<Self>) -> Div {
        let (status, color) = self.state();
        let mut panel = panel().p(px(20.)).gap(px(10.)).child(
            row()
                .gap(px(12.))
                .mb(px(10.))
                .child(tile("wifi", color, 38.))
                .child(
                    col().child(heading("接口状态")).child(
                        text(
                            self.active
                                .as_ref()
                                .map(|r| r.profile.url.clone())
                                .unwrap_or_default(),
                            13.,
                            MUTED,
                        )
                        .max_w(px(380.))
                        .truncate(),
                    ),
                )
                .child(pill(status, color))
                .child(gap())
                .child(
                    button("retry")
                        .control("重新连接")
                        .child(bold("重新连接", 13., BLUE))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.paused = false;
                            s.poll(true, cx)
                        })),
                ),
        );
        for feed in Feed::ALL {
            let state = self.store.state(feed);
            let warn = self.store.problem(feed);
            let interval = feed.interval();
            let label = if interval < 60 {
                format!("{interval} 秒")
            } else {
                format!("{} 分钟", interval / 60)
            };
            panel = panel.child(line()).child(
                row()
                    .h(px(57.))
                    .gap(px(8.))
                    .child(
                        col()
                            .flex_1()
                            .child(bold(feed.label(), 14., INK))
                            .child(text(feed.path(), 12., MUTED)),
                    )
                    .child(text(format!("每 {label}"), 12., MUTED).w(px(90.)))
                    .child(
                        text(
                            state
                                .updated
                                .map(|t| format!("{} 成功", clock(t, "%H:%M:%S")))
                                .unwrap_or_else(|| "尚未同步".into()),
                            12.5,
                            TEXT,
                        )
                        .w(px(110.)),
                    )
                    .child(
                        text(
                            if state.updated.is_some() && warn.is_none() {
                                format!("{} ms", state.latency)
                            } else {
                                "—".into()
                            },
                            12.,
                            MUTED,
                        )
                        .w(px(72.)),
                    )
                    .child(pill(
                        if warn.is_some() {
                            "异常"
                        } else if state.updated.is_some() {
                            "正常"
                        } else {
                            "等待"
                        },
                        if warn.is_some() { RED } else { GREEN },
                    )),
            );
            if let Some(s) = warn {
                panel = panel.child(text(s.to_owned(), 13., RED));
            }
        }
        body().child(panel).child(text(
            "采集端仅在主机本地监听。远程使用时请检查 SSH 隧道或 HTTPS 代理。",
            13.,
            TEXT,
        ))
    }
}

impl Dashboard {
    fn jump_to_devices(&self, cx: &Context<Self>) -> Stateful<Div> {
        button("manage-devices")
            .control("管理设备")
            .child(bold("管理设备", 13., BLUE))
            .child(icon("chevron", 14., BLUE))
            .on_click(cx.listener(|s, _, w, cx| s.go(Page::Connection, w, cx)))
    }

    pub(super) fn files(&self, cx: &Context<Self>) -> Div {
        let shares = self
            .active
            .as_ref()
            .map(|r| r.profile.shares.as_slice())
            .unwrap_or_default();
        let mut view = panel().px(px(20.)).pb(px(14.)).child(
            row()
                .h(px(65.))
                .child(heading("SMB 共享目录"))
                .child(gap())
                .child(self.jump_to_devices(cx)),
        );
        if shares.is_empty() {
            view = view.child(line()).child(
                col()
                    .items_center()
                    .gap(px(12.))
                    .py(px(54.))
                    .child(tile("folder", BLUE, 54.))
                    .child(heading(if self.active.is_none() {
                        "在访达中访问文件"
                    } else {
                        "尚未添加共享目录"
                    }))
                    .child(text(
                        "在设备设置中填入 SMB 共享路径。点击已添加的目录后，由访达负责连接与登录。",
                        13.,
                        TEXT,
                    )),
            );
        }
        for (i, url) in shares.iter().enumerate() {
            let name = url
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("SMB");
            view = view.child(line()).child(
                link(("share", i), url.to_string())
                    .control(format!("在访达中打开 {name}"))
                    .h(px(68.))
                    .px(px(12.))
                    .gap(px(12.))
                    .child(tile("folder", BLUE, 36.))
                    .child(
                        col()
                            .gap(px(3.))
                            .flex_1()
                            .min_w_0()
                            .child(bold(name.to_string(), 14., INK).truncate())
                            .child(text(url.clone(), 12., MUTED).truncate()),
                    )
                    .child(bold("在访达中打开", 13., BLUE))
                    .child(icon("external", 15., BLUE)),
            )
        }
        view
    }

    pub(super) fn services(&self, cx: &Context<Self>) -> Div {
        let mut items: Vec<_> = self
            .store
            .services
            .iter()
            .map(|s| (s.name.clone(), s.description.clone(), s.href.clone()))
            .collect();
        if let Some(r) = &self.active {
            for href in &r.profile.links {
                if items.iter().any(|(_, _, address)| address == href) {
                    continue;
                }
                let host = url::Url::parse(href)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_default();
                items.push((host, "自定义链接".into(), href.clone()));
            }
        }
        let mut page = body().child(
            row()
                .child(text(
                    if self.active.is_none() {
                        "演示目录不含外部链接。连接设备后可添加自己的服务。"
                    } else {
                        "仅展示设备同源的 HTTPS 服务与你自己添加的链接。"
                    },
                    13.,
                    TEXT,
                ))
                .child(gap())
                .child(self.jump_to_devices(cx)),
        );
        if items.is_empty() {
            return page.child(panel().child(empty("暂无服务。在设备设置中添加 HTTPS 快捷链接。")));
        }
        let kinds = [
            ("photo", PURPLE),
            ("media", BLUE),
            ("activity", TEAL),
            ("book", 0x418fc9),
            ("network", GREEN),
            ("folder", ORANGE),
        ];
        for (i, group) in items.chunks(2).enumerate() {
            let mut pair = row().gap(px(14.));
            for (j, (name, desc, url)) in group.iter().enumerate() {
                let n = i * 2 + j;
                let (k, color) = if self.active.is_none() {
                    kinds[n % kinds.len()]
                } else {
                    ("globe", kinds[n % kinds.len()].1)
                };
                let tile = panel()
                    .flex_1()
                    .min_w_0()
                    .h(px(98.))
                    .justify_center()
                    .px(px(17.))
                    .child(
                        row()
                            .gap(px(13.))
                            .child(tile(k, color, 40.))
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(3.))
                                    .child(bold(name.clone(), 15., INK).truncate())
                                    .child(
                                        text(
                                            if url.is_empty() {
                                                desc.clone()
                                            } else {
                                                url.clone()
                                            },
                                            12.5,
                                            MUTED,
                                        )
                                        .truncate(),
                                    ),
                            )
                            .when(!url.is_empty(), |s| s.child(icon("external", 16., MUTED))),
                    );
                if url.is_empty() {
                    pair = pair.child(tile);
                } else {
                    let href = url.clone();
                    pair = pair.child(
                        tile.id(("service", n))
                            .control(name.clone())
                            .cursor_pointer()
                            .hover(|s| s.border_color(rgb(BLUE)))
                            .on_click(move |_, _, cx| cx.open_url(&href)),
                    );
                }
            }
            if group.len() == 1 {
                pair = pair.child(gap());
            }
            page = page.child(pair);
        }
        page
    }
}
