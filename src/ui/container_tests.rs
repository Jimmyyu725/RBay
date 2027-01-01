//! GPUI event tests: real local HTTP agent, strict Docker double, no engine access.
use super::*;
use crate::config::{Profile, Remote};
use core::prelude::v1::test;

use gpui::{TestAppContext, VisualTestContext};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const TOKEN: &str = "isolated-test-credential-000000";
static N: AtomicUsize = AtomicUsize::new(0);

struct Agent {
    child: Child,
    dir: PathBuf,
    url: String,
}
impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
impl Agent {
    fn start(manage: bool) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dir = root.join(format!(
            "target/ui-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let fixture = root.join("agent/tests/fixtures/docker");
        assert!(
            fixture.is_file()
                && std::os::unix::fs::PermissionsExt::mode(
                    &fixture.metadata().unwrap().permissions()
                ) & 0o111
                    != 0,
            "Docker test double missing"
        );
        let mut cmd = Command::new(root.join("agent/target/debug/rbay-agent"));
        cmd.env_clear()
            .env(
                "PATH",
                format!("{}/agent/tests/fixtures:/usr/bin:/bin", root.display()),
            )
            .env("RBAY_TOKEN", TOKEN)
            .env("RBAY_PORT", port.to_string())
            .env("RBAY_WEB", "1")
            .env("RBAY_FIXTURE", &dir)
            .env("RBAY_DOCKER", "1");
        if manage {
            cmd.env("RBAY_MANAGE", "containers");
        }
        let child = cmd
            .stderr(std::fs::File::create(dir.join("log")).unwrap())
            .spawn()
            .unwrap();
        let agent = Self {
            child,
            dir,
            url: format!("http://127.0.0.1:{port}"),
        };
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            if let Ok(crate::feed::Payload::Live(l)) =
                crate::feed::read(&crate::feed::client(), Feed::Live, &agent.remote())
                && !l.info.containers.is_empty()
            {
                break;
            }
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(50));
        }
        agent
    }
    fn remote(&self) -> Remote {
        Remote::new(
            Profile::new("Test", &self.url, "", "", false).unwrap(),
            TOKEN,
        )
        .unwrap()
    }
    fn count(&self, action: &str) -> usize {
        let line = format!("{action} {ID}");
        std::fs::read_to_string(self.dir.join("calls"))
            .unwrap()
            .lines()
            .filter(|l| *l == line)
            .count()
    }
}
fn find(cx: &mut VisualTestContext, label: &'static str) -> Option<Bounds<Pixels>> {
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
    cx.debug_bounds(label)
}
fn click(cx: &mut VisualTestContext, label: &'static str, count: usize) {
    let at = find(cx, label)
        .unwrap_or_else(|| panic!("no control {label}"))
        .center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(MouseDownEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: count,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: count,
    });
}
const ROW_UP: &str = "rbay-test · Running · busybox:test";
const ROW_DOWN: &str = "rbay-test · Stopped · busybox:test";

macro_rules! open {
    ($cx:ident, $agent:ident) => {{
        crate::i18n::override_language("en").unwrap();
        let remote = $agent.remote();
        let (view, cx) = $cx.add_window_view(|w, cx| Dashboard::new(w, cx, Some(remote)));
        cx.simulate_resize(size(px(960.), px(610.)));
        click(cx, msg::containers(), 1);
        (view, cx)
    }};
}

#[gpui::test]
fn clicks_confirm_cancel_and_double_click(cx: &mut TestAppContext) {
    let agent = Agent::start(true);
    let (view, cx) = open!(cx, agent);
    assert!(find(cx, "Stop").is_none());
    click(cx, ROW_UP, 1);
    assert!(
        find(cx, "Restart").is_some()
            && find(cx, "Stop").is_some()
            && find(cx, "Start").is_none()
            && find(cx, "Cancel").is_none()
    );
    let original = find(cx, "Stop").unwrap();
    click(cx, "Stop", 1);
    assert!(find(cx, "Cancel").is_some());
    let confirm = find(cx, "Stop").unwrap();
    assert!(!original.intersects(&confirm));
    for n in [2, 3, 4] {
        click(cx, "Stop", n);
    }
    assert_eq!(agent.count("stop"), 0, "double click must not run");
    assert!(find(cx, "Cancel").is_some());
    click(cx, "Cancel", 1);
    assert!(find(cx, "Cancel").is_none() && view.read_with(cx, |d, _| d.operation.is_none()));
    assert_eq!(agent.count("stop"), 0, "cancel must not run");
    // Collapse and page changes drop the pending confirmation.
    for label in [ROW_UP, msg::shares()] {
        if find(cx, "Stop").is_none() {
            click(cx, ROW_UP, 1);
        }
        click(cx, "Restart", 1);
        assert!(view.read_with(cx, |d, _| d.confirmation.is_some()));
        click(cx, label, 1);
        assert!(
            view.read_with(cx, |d, _| d.confirmation.is_none()),
            "{label}"
        );
    }
    click(cx, msg::containers(), 1);
    click(cx, ROW_UP, 1);
    click(cx, "Restart", 1);
    click(cx, "filter-1", 1);
    assert!(view.read_with(cx, |d, _| d.confirmation.is_none()));
    click(cx, ROW_UP, 1);
    click(cx, "Stop", 1);
    view.update(cx, |d, cx| {
        d.store.live.as_mut().unwrap().sample.t -= 16.;
        d.update_freshness(cx);
    });
    assert!(view.read_with(cx, |d, _| d.confirmation.is_none()));
    click(cx, msg::refresh_all(), 1);
    click(cx, "filter-0", 1);
    click(cx, ROW_UP, 1);
    click(cx, "Stop", 1);
    click(cx, "Stop", 1);
    assert_eq!(agent.count("stop"), 1);
    view.read_with(cx, |d, _| {
        assert!(
            matches!(
                d.operation.as_ref().unwrap().result,
                Some(ActionResult::Complete)
            ) && !d.operation.as_ref().unwrap().awaiting_live
        )
    });
    assert!(
        find(cx, ROW_DOWN).is_some() && find(cx, "Start").is_some() && find(cx, "Stop").is_none()
    );
    click(cx, "Start", 2);
    assert_eq!(agent.count("start"), 0);
    click(cx, "Start", 1);
    assert_eq!(agent.count("start"), 1);
    assert!(find(cx, ROW_UP).is_some());
}

#[gpui::test]
fn paused_then_stale(cx: &mut TestAppContext) {
    let agent = Agent::start(true);
    let (view, cx) = open!(cx, agent);
    click(cx, ROW_UP, 1);
    click(cx, msg::pause_auto(), 1);
    click(cx, "Stop", 1);
    click(cx, "Stop", 1);
    assert!(
        view.read_with(cx, |d, _| d.paused) && find(cx, ROW_DOWN).is_some(),
        "paused action must reread"
    );
    assert!(find(cx, "Start").is_some());
    // Simulate passage of time without doing a 16s sleep.
    let before = find(cx, "Start").unwrap().center();
    view.update(cx, |d, cx| {
        d.store.live.as_mut().unwrap().sample.t -= 16.;
        d.update_freshness(cx);
    });
    assert!(find(cx, "container-stale").is_some());
    assert!(find(cx, "Start").is_none());
    cx.simulate_click(before, Modifiers::none());
    assert_eq!(
        view.read_with(cx, |d, _| d.expanded.clone()).as_deref(),
        Some("rbay-test")
    );
    assert_eq!(agent.count("start"), 0);
    click(cx, msg::refresh_all(), 1);
    assert!(find(cx, "container-stale").is_none() && find(cx, "Start").is_some());
    assert!(view.read_with(cx, |d, _| d.paused));
}

#[gpui::test]
fn console_button_requires_advertised_origin(cx: &mut TestAppContext) {
    let agent = Agent::start(false);
    let (view, cx) = open!(cx, agent);
    click(cx, msg::shares(), 1);
    assert!(find(cx, msg::web_console()).is_some());
    view.update(cx, |d, cx| {
        d.store.live.as_mut().unwrap().info.web = false;
        cx.notify();
    });
    assert!(find(cx, msg::web_console()).is_none());
    view.update(cx, |d, cx| d.activate_device(None, cx));
    assert!(find(cx, msg::web_console()).is_none());
}

#[gpui::test]
fn site_links_require_both_flags_and_open_distinct_public_urls(cx: &mut TestAppContext) {
    let agent = Agent::start(false);
    let (view, cx) = open!(cx, agent);
    click(cx, msg::shares(), 1);
    // A web-enabled 0.5 agent has no site flag.
    assert!(find(cx, msg::web_console()).is_some());
    assert!(find(cx, msg::web_members()).is_none());
    assert!(find(cx, msg::web_sharing()).is_none());
    view.update(cx, |d, cx| {
        d.store.live.as_mut().unwrap().info.site = true;
        cx.notify();
    });
    for (label, page) in [
        (msg::web_console(), "files"),
        (msg::web_members(), "members"),
        (msg::web_sharing(), "sharing"),
    ] {
        let bounds = find(cx, label).unwrap();
        assert!(bounds.right() <= px(960.) && bounds.bottom() <= px(610.));
        click(cx, label, 1);
        assert_eq!(
            cx.opened_url(),
            Some(format!("{}/console/?lang=en#{page}", agent.url))
        );
    }
    view.update(cx, |d, cx| {
        d.store.live.as_mut().unwrap().info.web = false;
        cx.notify();
    });
    assert!(find(cx, msg::web_members()).is_none());
    assert!(find(cx, msg::web_sharing()).is_none());
    view.update(cx, |d, cx| {
        d.store.live.as_mut().unwrap().info.web = true;
        d.active.as_mut().unwrap().profile.portal = true;
        cx.notify();
    });
    assert!(find(cx, msg::web_console()).is_none());
    assert!(find(cx, msg::web_members()).is_none());
    assert!(find(cx, msg::web_sharing()).is_none());
}

#[gpui::test]
fn readonly_hint_without_buttons(cx: &mut TestAppContext) {
    let agent = Agent::start(false);
    let (view, cx) = open!(cx, agent);
    click(cx, ROW_UP, 1);
    for label in ["Start", "Stop", "Restart"] {
        assert!(find(cx, label).is_none());
    }
    view.update(cx, |d, cx| {
        let l = d.store.live.as_ref().unwrap();
        assert!(
            d.action_controls(&l.info, &l.info.containers[0], cx)
                .is_some()
        );
    });
}

#[gpui::test]
fn in_flight_gate_and_device_switch(cx: &mut TestAppContext) {
    let agent = Agent::start(true);
    let (view, cx) = open!(cx, agent);
    click(cx, ROW_UP, 1);
    click(cx, "Restart", 1);
    view.update(cx, |d, cx| d.activate_device(None, cx));
    assert!(view.read_with(cx, |d, _| d.confirmation.is_none() && d.operation.is_none()));
    view.update(cx, |d, cx| d.activate_device(Some(agent.remote()), cx));
    cx.run_until_parked();
    click(cx, msg::containers(), 1);
    click(cx, ROW_UP, 1);
    let req = |action| ContainerRequest {
        id: ID.into(),
        name: "rbay-test".into(),
        action,
    };
    view.update(cx, |d, cx| {
        d.request_action(req(ContainerAction::Stop), true, cx);
        assert!(d.operation.is_none(), "confirmed flag alone must not run");
        d.request_action(req(ContainerAction::Stop), false, cx);
        d.request_action(req(ContainerAction::Restart), true, cx);
        assert!(d.operation.is_none(), "confirmation is bound to the action");
        d.request_action(req(ContainerAction::Stop), true, cx);
        assert!(d.operation.as_ref().unwrap().result.is_none());
        for row in &d.store.live.as_ref().unwrap().info.containers {
            assert!(d.container_actions(row).is_empty());
        }
        d.request_action(req(ContainerAction::Restart), false, cx);
        assert!(d.confirmation.is_none());
        d.activate_device(None, cx);
        assert!(d.operation.is_none() && d.confirmation.is_none());
    });
    cx.run_until_parked();
    view.read_with(cx, |d, _| {
        assert!(
            d.operation.is_none()
                && d.active.is_none()
                && d.store.live.as_ref().unwrap().info.host == "Atlas"
        )
    });
}

#[gpui::test]
fn lost_agent_and_filters(cx: &mut TestAppContext) {
    let mut agent = Agent::start(true);
    let (view, cx) = open!(cx, agent);
    click(cx, "filter-1", 1);
    click(cx, ROW_UP, 1);
    click(cx, "Stop", 1);
    click(cx, "Stop", 1);
    assert!(find(cx, ROW_DOWN).is_none() && find(cx, ROW_UP).is_none());
    assert!(
        view.update(cx, |d, _| d.operation_notice().is_some()),
        "result stays visible"
    );
    click(cx, "filter-0", 1);
    click(cx, ROW_DOWN, 1);
    let start = ContainerRequest {
        id: ID.into(),
        name: "rbay-test".into(),
        action: ContainerAction::Start,
    };
    agent.child.kill().unwrap();
    agent.child.wait().unwrap();
    view.update(cx, |d, cx| d.request_action(start, false, cx));
    cx.run_until_parked();
    view.read_with(cx, |d, _| {
        assert_eq!(
            d.operation.as_ref().unwrap().result,
            Some(ActionResult::Unknown)
        );
    });
    assert!(find(cx, "Start").is_none());
}
