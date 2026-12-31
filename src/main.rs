mod config;
mod demo;
mod feed;
mod model;
mod ui;

use gpui::{prelude::*, *};
use std::process::ExitCode;
use ui::Dashboard;

actions!(
    rbay,
    [
        Quit,
        Hide,
        Close,
        Minimize,
        Refresh,
        Pause,
        Overview,
        Storage,
        Network,
        Containers,
        Files,
        Services,
        Connection,
        FullScreen,
        Copy,
        Cut,
        Paste,
        SelectAll,
        FocusNext,
        FocusPrevious
    ]
);

fn menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.bind_keys([
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("cmd-x", Cut, None),
        KeyBinding::new("cmd-a", SelectAll, None),
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", Close, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-r", Refresh, None),
        KeyBinding::new("cmd-shift-p", Pause, None),
        KeyBinding::new("cmd-1", Overview, None),
        KeyBinding::new("cmd-2", Storage, None),
        KeyBinding::new("cmd-3", Network, None),
        KeyBinding::new("cmd-4", Containers, None),
        KeyBinding::new("cmd-5", Files, None),
        KeyBinding::new("cmd-6", Services, None),
        KeyBinding::new("cmd-7", Connection, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
    ]);
    cx.set_menus([
        Menu::new("RBay").items([
            MenuItem::action("隐藏 RBay", Hide),
            MenuItem::separator(),
            MenuItem::action("退出 RBay", Quit),
        ]),
        Menu::new("编辑").items([
            MenuItem::os_action("剪切", Cut, OsAction::Cut),
            MenuItem::os_action("拷贝", Copy, OsAction::Copy),
            MenuItem::os_action("粘贴", Paste, OsAction::Paste),
            MenuItem::os_action("全选", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("显示").items([
            MenuItem::action("刷新全部", Refresh),
            MenuItem::action("暂停或继续自动刷新", Pause),
            MenuItem::separator(),
            MenuItem::action("系统概览", Overview),
            MenuItem::action("存储空间", Storage),
            MenuItem::action("网络流量", Network),
            MenuItem::action("Docker 容器", Containers),
            MenuItem::action("共享文件", Files),
            MenuItem::action("服务中心", Services),
            MenuItem::action("设备与连接", Connection),
        ]),
        Menu::new("窗口").items([
            MenuItem::action("最小化", Minimize),
            MenuItem::action("切换全屏", FullScreen),
            MenuItem::action("关闭窗口", Close),
        ]),
    ]);
}

fn options(args: impl Iterator<Item = String>) -> Result<(bool, Option<config::Remote>), String> {
    let (mut probe, mut portal, mut address) = (false, false, None);
    let mut iter = args;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--probe" => probe = true,
            "--portal" => portal = true,
            "--url" if address.is_none() => {
                address = Some(iter.next().ok_or("--url 需指定设备地址。")?)
            }
            arg if arg.starts_with("-psn_") => {}
            _ => return Err("用法：rbay [--probe] [--url URL [--portal]]".into()),
        }
    }
    let Some(address) = address else {
        if portal {
            return Err("--portal 需与 --url 同时使用。".into());
        }
        return Ok((probe, None));
    };
    let profile = config::Profile::new("", &address, "", "", portal)?;
    let secret = if portal {
        String::new()
    } else {
        std::env::var("RBAY_TOKEN").map_err(|_| "请设置 RBAY_TOKEN 后再连接采集端。")?
    };
    Ok((probe, Some(config::Remote::new(profile, &secret)?)))
}

fn main() -> ExitCode {
    let (probe, remote) = match options(std::env::args().skip(1)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if probe {
        return feed::probe(remote.as_ref());
    }
    gpui_platform::application().run(move |cx| {
        menus(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1150.), px(748.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.), px(610.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("RBay".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(19.), px(18.))),
                }),
                app_owns_titlebar_drag: true,
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Dashboard::new(window, cx, remote)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    ExitCode::SUCCESS
}

#[cfg(test)]
mod cli_tests {
    use super::options;
    #[test]
    fn no_arguments_never_select_a_live_server() {
        let (probe, source) = options(std::iter::empty()).unwrap();
        assert!(!probe && source.is_none());
        let (probe, source) = options(["--probe".into()].into_iter()).unwrap();
        assert!(probe && source.is_none());
    }
    #[test]
    fn reject_ambiguous_cli_and_explicit_unsafe_portal() {
        for args in [
            vec!["--portal"],
            vec!["--token", "omitted"],
            vec!["--url"],
            vec!["--url", "http://box.example.org", "--portal"],
        ] {
            assert!(options(args.into_iter().map(str::to_owned)).is_err());
        }
    }
}
