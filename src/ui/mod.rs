use crate::i18n::msg;
mod chart;
mod connect;
use crate::config::Remote;
use connect::{Editor, Household};
mod kit;
mod languages;
mod pages;
use crate::{
    feed::{self, ActionResult, ContainerAction, Feed, Store},
    model::{self, Period, clock},
};
use chart::*;
use gpui::{prelude::*, *};
use kit::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Overview,
    Storage,
    Network,
    Containers,
    Files,
    Services,
    Connection,
    Performance,
    Languages,
}
impl Page {
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Self::Overview => (msg::overview(), "overview"),
            Self::Storage => (msg::storage(), "drive"),
            Self::Network => (msg::network(), "network"),
            Self::Containers => (msg::containers(), "cube"),
            Self::Files => (msg::shares(), "folder"),
            Self::Services => (msg::services(), "apps"),
            Self::Connection => (msg::devices(), "wifi"),
            Self::Languages => (msg::language(), "globe"),
            Self::Performance => (msg::performance(), "activity"),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ContainerRequest {
    id: String,
    name: String,
    action: ContainerAction,
}

struct ContainerOperation {
    request: ContainerRequest,
    result: Option<ActionResult>,
    // Don't offer another action based on the pre-action snapshot.
    awaiting_live: bool,
}

pub struct Dashboard {
    store: Store,
    active: Option<Remote>,
    epoch: u64,
    hosts: Household,
    editor: Option<Editor>,

    agent: ureq::Agent,
    focus: FocusHandle,
    page: Page,
    span: u32,
    period: Period,
    metric: Metric,
    hover: Option<f64>,
    paused: bool,
    live_expired: bool,
    manual: bool,
    filter: usize,
    expanded: Option<String>,
    confirmation: Option<ContainerRequest>,
    operation: Option<ContainerOperation>,
    copied: Option<String>,
    scroll: ScrollHandle,
    traffic_services: bool,
    locale_error: bool,
}

impl Dashboard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, active: Option<Remote>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut view = Self {
            store: Store::default(),
            active,
            epoch: 0,
            hosts: Household::new(),
            editor: None,
            agent: feed::client(),
            focus,
            page: Page::Overview,
            span: 900,
            period: Period::Day,
            metric: Metric::Cpu,
            hover: None,
            paused: false,
            live_expired: false,
            manual: false,
            filter: 0,
            expanded: None,
            confirmation: None,
            operation: None,
            copied: None,
            scroll: ScrollHandle::new(),
            traffic_services: false,
            locale_error: false,
        };
        view.poll(false, cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                if this
                    .update(cx, |view, cx| {
                        view.update_freshness(cx);
                        if !view.paused {
                            view.poll(false, cx)
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        view
    }

    // A paused dashboard still has to revoke a stale confirmation and repaint
    // the controls, even if no mouse event or network response arrives.
    fn update_freshness(&mut self, cx: &mut Context<Self>) {
        let expired = self.store.live_stale();
        if self.live_expired != expired {
            self.live_expired = expired;
            if expired {
                self.confirmation = None;
            }
            cx.notify();
        }
    }

    fn poll(&mut self, manual: bool, cx: &mut Context<Self>) {
        if manual && self.active.is_some() {
            self.manual = true;
            cx.notify();
        }
        for feed in Feed::ALL {
            let status = &mut self.store.status[feed as usize];
            if status.busy || (!manual && !status.due()) {
                continue;
            }
            self.request_feed(feed, cx);
        }
    }

    fn request_feed(&mut self, feed: Feed, cx: &mut Context<Self>) {
        let status = &mut self.store.status[feed as usize];
        status.start(feed);
        let sequence = status.sequence;
        let Some(remote) = self.active.clone() else {
            self.store
                .finish(feed, Ok(crate::demo::sample(feed)), Duration::ZERO);
            cx.notify();
            return;
        };
        let epoch = self.epoch;
        let client = self.agent.clone();
        let started = Instant::now();
        let job = cx.background_spawn(async move { feed::read(&client, feed, &remote) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |view, cx| {
                // A forced post-action read supersedes even an in-flight Live request.
                if view.epoch != epoch || view.store.state(feed).sequence != sequence {
                    return;
                }
                view.store.finish(feed, result, started.elapsed());
                if feed == Feed::Live {
                    view.update_freshness(cx);
                    if let Some(op) = &mut view.operation {
                        op.awaiting_live = false;
                    }
                    if view
                        .confirmation
                        .as_ref()
                        .is_some_and(|r| !view.can_request(r))
                    {
                        view.confirmation = None;
                    }
                }
                if !view.store.status.iter().any(|s| s.busy) {
                    view.manual = false;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn container_actions(&self, row: &model::Container) -> &'static [ContainerAction] {
        let busy = self
            .operation
            .as_ref()
            .is_some_and(|op| op.result.is_none() || op.awaiting_live);
        self.store.actions(self.active.as_ref(), row, busy)
    }

    fn can_request(&self, request: &ContainerRequest) -> bool {
        self.page == Page::Containers
            && self.expanded.as_ref() == Some(&request.name)
            && self.store.live.as_ref().is_some_and(|live| {
                live.info.containers.iter().any(|row| {
                    row.id.as_ref() == Some(&request.id)
                        && row.name == request.name
                        && self.container_actions(row).contains(&request.action)
                })
            })
    }

    fn request_action(
        &mut self,
        request: ContainerRequest,
        confirmed: bool,
        cx: &mut Context<Self>,
    ) {
        self.update_freshness(cx);
        if !self.can_request(&request) {
            return;
        }
        if request.action != ContainerAction::Start {
            if !confirmed {
                self.confirmation = Some(request);
                cx.notify();
                return;
            }
            if self.confirmation.as_ref() != Some(&request) {
                return;
            }
        }
        let Some(remote) = self.active.clone() else {
            return;
        };
        let epoch = self.epoch;
        let id = request.id.clone();
        let action = request.action;
        self.confirmation = None;
        self.operation = Some(ContainerOperation {
            request,
            result: None,
            awaiting_live: false,
        });
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
        let job = cx.background_spawn(async move { feed::manage(&remote, &id, action) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |view, cx| {
                if view.epoch != epoch {
                    return;
                }
                if let Some(op) = &mut view.operation {
                    op.result = Some(result);
                    op.awaiting_live = true;
                    view.request_feed(Feed::Live, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        if !self.paused {
            self.poll(true, cx);
        }
        cx.notify();
    }
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        // A page-local button can disappear before the next key is dispatched.
        self.focus.focus(window, cx);
        self.editor = None;
        self.hosts.cancel_pending();
        self.page = page;
        self.hover = None;
        self.expanded = None;
        self.confirmation = None;
        self.copied = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }
    fn state(&self) -> (&'static str, u32) {
        if self.paused {
            (msg::paused(), MUTED)
        } else if self.active.is_none() {
            (msg::offline_demo(), BLUE)
        } else if self.store.problem(Feed::Live).is_some() {
            (msg::connection_issue(), RED)
        } else if self.store.live.is_none() {
            (msg::connecting(), ORANGE)
        } else {
            (msg::online(), GREEN)
        }
    }
    fn nav(&self, page: Page, cx: &Context<Self>) -> Stateful<Div> {
        let (name, key) = page.info();
        let selected =
            self.page == page || (page == Page::Overview && self.page == Page::Performance);
        let color = if selected { BLUE } else { TEXT };
        row()
            .id(name)
            .control(name)
            .aria_selected(selected)
            .gap(px(11.))
            .rounded(px(9.))
            .h(px(39.))
            .px(px(12.))
            .cursor_pointer()
            .when(selected, |d| d.bg(rgb(0xfbe2d4)))
            .when(!selected, |d| d.hover(|s| s.bg(rgb(0xe7ecf5))))
            .child(icon(key, 17., color))
            .child(
                text(
                    if page == Page::Containers {
                        msg::nav_containers()
                    } else {
                        name
                    },
                    13.5,
                    color,
                )
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                }),
            )
            .when(page == Page::Containers, |d| {
                d.when_some(self.store.live.as_ref(), |d, live| {
                    let count = live.info.containers.len();
                    d.child(
                        bold(count.to_string(), 11., color)
                            .flex_none()
                            .px(px(5.))
                            .rounded(px(5.))
                            .bg(rgb(color).alpha(0.09)),
                    )
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
    }
    fn sidebar(&self, cx: &Context<Self>, compact: bool) -> Div {
        let mut sidebar = col()
            .flex_none()
            .w(px(if compact { 198. } else { 218. }))
            .h_full()
            .bg(rgb(0xf2f3f6))
            .border_r_1()
            .border_color(rgb(0xdfe6f0))
            .px(px(12.))
            .pb(px(14.))
            .child(
                col()
                    .h(px(108.))
                    .flex_none()
                    .justify_end()
                    .pb(px(16.))
                    .pl(px(8.))
                    .on_mouse_down(MouseButton::Left, move |event, w, _| drag(event, w))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(art(include_bytes!("../../assets/mark.svg"), 34., 34.))
                            .child(bold("RBay", 20., INK)),
                    ),
            );
        for (section, pages) in [
            (
                msg::monitoring(),
                &[
                    Page::Overview,
                    Page::Storage,
                    Page::Network,
                    Page::Containers,
                ][..],
            ),
            (msg::resources(), &[Page::Files, Page::Services][..]),
        ] {
            sidebar = sidebar.child(
                bold(section, 11.5, MUTED)
                    .pl(px(12.))
                    .mt(px(10.))
                    .mb(px(7.)),
            );
            for &page in pages {
                sidebar = sidebar.child(self.nav(page, cx).mb(px(3.)))
            }
        }
        if !compact && !self.hosts.profiles.is_empty() {
            sidebar = sidebar.child(
                bold(msg::my_devices(), 11.5, MUTED)
                    .pl(px(12.))
                    .mt(px(12.))
                    .mb(px(6.)),
            );
            for (id, p) in self.hosts.profiles.iter().take(3).enumerate() {
                let current = self.active.as_ref().is_some_and(|r| r.profile.url == p.url);
                sidebar = sidebar.child(
                    row()
                        .id(("profile", id))
                        .control(p.name.clone())
                        .h(px(36.))
                        .px(px(12.))
                        .rounded(px(8.))
                        .gap(px(9.))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(SKY)))
                        .child(icon("server", 16., if current { BLUE } else { MUTED }))
                        .child(text(p.name.clone(), 13., TEXT).flex_1().truncate())
                        .when(current, |s| s.child(dot(GREEN, 6.)))
                        .on_click(cx.listener(move |s, _, w, cx| s.choose(id, w, cx))),
                );
            }
        }
        let (status, color) = self.state();
        let warn = Feed::ALL.iter().any(|&f| self.store.problem(f).is_some());
        sidebar
            .child(gap())
            .child(line())
            .child(self.language_button(cx))
            .child(
                row()
                    .id("connection")
                    .control(msg::devices())
                    .gap(px(10.))
                    .p(px(10.))
                    .mt(px(4.))
                    .rounded(px(10.))
                    .when(self.page == Page::Connection, |s| s.bg(rgb(SKY)))
                    .hover(|s| s.bg(rgb(0xe4ebf5)))
                    .cursor_pointer()
                    .child(tile("wifi", if warn { ORANGE } else { color }, 30.))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .gap(px(2.))
                            .child(bold(msg::nav_devices(), 13., INK).truncate())
                            .child(
                                text(
                                    if warn && color == GREEN {
                                        msg::partial_error()
                                    } else if color == GREEN {
                                        msg::refresh_interval()
                                    } else {
                                        status
                                    },
                                    11.5,
                                    if warn { ORANGE } else { MUTED },
                                )
                                .min_w_0()
                                .truncate(),
                            ),
                    )
                    .child(icon("chevron", 13., MUTED))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.go(Page::Connection, window, cx)),
                    ),
            )
    }
    fn titlebar(&self, cx: &Context<Self>, narrow: bool) -> Div {
        let label = if self.active.is_none() && !self.paused {
            msg::demo_data().into()
        } else if self.manual {
            msg::refreshing().into()
        } else if self.paused {
            msg::auto_paused().into()
        } else if let Some(live) = &self.store.live {
            msg::last_update(clock(live.sample.t, "%H:%M:%S"))
        } else if self.store.problem(Feed::Live).is_some() {
            msg::retrying().into()
        } else {
            msg::connecting_now().into()
        };
        row()
            .flex_none()
            .h(px(69.))
            .px(px(24.))
            .gap(px(8.))
            .child(
                row()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .when(narrow, |title| {
                        title.flex_col().items_start().justify_center()
                    })
                    .when(!narrow, |title| title.gap(px(10.)))
                    .on_mouse_down(MouseButton::Left, move |event, w, _| drag(event, w))
                    .child(bold(self.page.info().0, 22., INK))
                    .when(!narrow, |title| title.child(gap()))
                    .child(text(label, 12.5, MUTED).min_w_0().truncate().mr(px(6.))),
            )
            .when(
                !matches!(self.page, Page::Connection | Page::Languages),
                |d| {
                    d.child(
                        row()
                            .id("add-device")
                            .control(if self.active.is_none() {
                                msg::connect_device()
                            } else {
                                msg::switch_device()
                            })
                            .focus_visible(|s| s.bg(rgb(0x873118)))
                            .cursor_pointer()
                            .h(px(32.))
                            .gap(px(6.))
                            .px(px(12.))
                            .rounded(px(8.))
                            .bg(rgb(if self.active.is_none() { BLUE } else { INK }))
                            .hover(|s| s.bg(rgb(0x9c3818)))
                            .child(icon("server", 16., WHITE))
                            .child(bold(
                                if self.active.is_none() {
                                    msg::connect_device()
                                } else {
                                    msg::switch_device()
                                },
                                13.,
                                WHITE,
                            ))
                            .on_click(
                                cx.listener(|s, _, window, cx| s.go(Page::Connection, window, cx)),
                            ),
                    )
                },
            )
            .child(
                button("pause")
                    .control(if self.paused {
                        msg::resume_auto()
                    } else {
                        msg::pause_auto()
                    })
                    .child(icon(if self.paused { "play" } else { "pause" }, 15., TEXT))
                    .child(text(
                        if self.paused {
                            msg::resume()
                        } else {
                            msg::pause()
                        },
                        12.5,
                        TEXT,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.pause(cx))),
            )
            .child(
                button("refresh")
                    .control(msg::refresh_all())
                    .child(icon("refresh", 15., BLUE))
                    .child(bold(msg::refresh(), 12.5, BLUE))
                    .on_click(cx.listener(|this, _, _, cx| this.poll(true, cx))),
            )
    }

    fn notice(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let feed = match self.page {
            Page::Storage => Feed::Storage,
            Page::Services => Feed::Services,
            Page::Network if self.store.problem(Feed::Traffic).is_some() => Feed::Traffic,
            Page::Connection | Page::Files | Page::Languages => return None,
            _ => Feed::Live,
        };
        let message = self.store.problem(feed)?;
        if self.paused && self.store.state(feed).error.is_none() {
            return None;
        }
        let suffix = if feed != Feed::Storage && self.store.state(feed).updated.is_some() {
            msg::retained()
        } else {
            ""
        };
        Some(
            row()
                .id("details")
                .control(msg::connection_help())
                .cursor_pointer()
                .bg(rgb(0xfff3df))
                .px(px(14.))
                .rounded(px(9.))
                .min_h(px(38.))
                .py(px(7.))
                .gap(px(6.))
                .flex_none()
                .child(
                    text(
                        msg::status_note(feed.label(), message, suffix),
                        13.,
                        0x93591c,
                    )
                    .flex_1()
                    .whitespace_normal(),
                )
                .child(text(msg::view_details(), 13., 0x93591c))
                .child(icon("chevron", 14., 0x93591c))
                .on_click(cx.listener(|this, _, window, cx| this.go(Page::Connection, window, cx))),
        )
    }
}

fn drag(event: &MouseDownEvent, w: &mut Window) {
    if event.click_count == 2 {
        w.zoom_window()
    } else {
        w.start_window_move()
    }
}

impl Render for Dashboard {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = f32::from(w.viewport_size().height);
        let width = f32::from(w.viewport_size().width);
        let compact = height < 722. || width < 1050.;
        let content = match self.page {
            Page::Overview => self.overview(height, width, cx),
            Page::Performance => self.performance(cx),
            Page::Storage => self.storage(cx),
            Page::Network => self.network(cx),
            Page::Containers => self.containers(cx),
            Page::Files => self.files(cx),
            Page::Services => self.services(cx),
            Page::Connection => self.connection(cx),
            Page::Languages => self.language_picker(cx),
        };
        let body = col()
            .id("scroller")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                col()
                    .flex_none()
                    .w_full()
                    .px(px(24.))
                    .pb(px(23.))
                    .gap(px(14.))
                    .children(self.notice(cx))
                    .child(content),
            );
        row()
            .id("rbay")
            .role(Role::Application)
            .aria_label(format!("RBay · {}", self.page.info().0))
            .size_full()
            .bg(rgb(0xf8f9fb))
            .text_color(rgb(INK))
            .track_focus(&self.focus)
            .on_action(cx.listener(|s, _: &crate::Languages, w, cx| s.go(Page::Languages, w, cx)))
            .on_action(cx.listener(|s, a: &crate::SelectLanguage, _, cx| s.set_language(a.0, cx)))
            .on_action(|_: &crate::FocusNext, w, cx| w.focus_next(cx))
            .on_action(|_: &crate::FocusPrevious, w, cx| w.focus_prev(cx))
            .on_action(|_: &crate::Close, w, _| w.remove_window())
            .on_action(|_: &crate::Minimize, w, _| w.minimize_window())
            .on_action(|_: &crate::FullScreen, w, _| w.toggle_fullscreen())
            .on_action(cx.listener(|s, _: &crate::Pause, _, cx| s.pause(cx)))
            .on_action(cx.listener(|s, _: &crate::Refresh, _, cx| s.poll(true, cx)))
            .on_action(
                cx.listener(|s, _: &crate::Overview, window, cx| s.go(Page::Overview, window, cx)),
            )
            .on_action(
                cx.listener(|s, _: &crate::Storage, window, cx| s.go(Page::Storage, window, cx)),
            )
            .on_action(
                cx.listener(|s, _: &crate::Network, window, cx| s.go(Page::Network, window, cx)),
            )
            .on_action(cx.listener(|s, _: &crate::Containers, window, cx| {
                s.go(Page::Containers, window, cx)
            }))
            .on_action(cx.listener(|s, _: &crate::Files, window, cx| s.go(Page::Files, window, cx)))
            .on_action(
                cx.listener(|s, _: &crate::Services, window, cx| s.go(Page::Services, window, cx)),
            )
            .on_action(cx.listener(|s, _: &crate::Connection, window, cx| {
                s.go(Page::Connection, window, cx)
            }))
            .child(self.sidebar(cx, compact))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.titlebar(cx, width < 1050.))
                    .child(body),
            )
    }
}
