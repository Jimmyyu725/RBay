use crate::i18n::msg;
mod config;
mod demo;
mod feed;
mod i18n;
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
        Languages,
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

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(namespace = rbay, no_json)]
pub struct SelectLanguage(pub Option<usize>);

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
        KeyBinding::new("cmd-,", Languages, None),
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
    refresh_menus(cx);
}

fn refresh_menus(cx: &mut App) {
    let current = i18n::choice();
    let mut choices = vec![
        MenuItem::action(msg::system_language(), SelectLanguage(None)).checked(current.is_none()),
        MenuItem::separator(),
    ];
    choices.extend(
        i18n::LANGUAGES
            .iter()
            .enumerate()
            .map(|(index, &(_, name))| {
                MenuItem::action(name, SelectLanguage(Some(index))).checked(current == Some(index))
            }),
    );
    cx.set_menus([
        Menu::new("RBay").items([
            MenuItem::action(format!("{}…", msg::language()), Languages),
            MenuItem::separator(),
            MenuItem::action(msg::hide(), Hide),
            MenuItem::separator(),
            MenuItem::action(msg::quit(), Quit),
        ]),
        Menu::new(msg::edit()).items([
            MenuItem::os_action(msg::cut(), Cut, OsAction::Cut),
            MenuItem::os_action(msg::copy(), Copy, OsAction::Copy),
            MenuItem::os_action(msg::paste(), Paste, OsAction::Paste),
            MenuItem::os_action(msg::select_all(), SelectAll, OsAction::SelectAll),
        ]),
        Menu::new(msg::view()).items([
            MenuItem::action(msg::refresh_all(), Refresh),
            MenuItem::action(msg::toggle_refresh(), Pause),
            MenuItem::separator(),
            MenuItem::action(msg::overview(), Overview),
            MenuItem::action(msg::storage(), Storage),
            MenuItem::action(msg::network(), Network),
            MenuItem::action(msg::containers(), Containers),
            MenuItem::action(msg::shares(), Files),
            MenuItem::action(msg::services(), Services),
            MenuItem::action(msg::devices(), Connection),
        ]),
        Menu::new(msg::language()).items(choices),
        Menu::new(msg::window()).items([
            MenuItem::action(msg::minimize(), Minimize),
            MenuItem::action(msg::fullscreen(), FullScreen),
            MenuItem::action(msg::close(), Close),
        ]),
    ]);
}

fn options(args: impl Iterator<Item = String>) -> Result<(bool, Option<config::Remote>), String> {
    let (mut probe, mut portal, mut address) = (false, false, None);
    let mut iter = args;
    let mut explicit_language = false;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--lang" if !explicit_language => {
                i18n::override_language(&iter.next().ok_or_else(msg::cli_usage)?)?;
                explicit_language = true;
            }
            "--probe" => probe = true,
            "--portal" => portal = true,
            "--url" if address.is_none() => {
                address = Some(iter.next().ok_or(msg::cli_missing_url())?)
            }
            arg if arg.starts_with("-psn_") => {}
            _ => return Err(msg::cli_usage().into()),
        }
    }
    let Some(address) = address else {
        if portal {
            return Err(msg::cli_portal_url().into());
        }
        return Ok((probe, None));
    };
    let profile = config::Profile::new("", &address, "", "", portal)?;
    let secret = if portal {
        String::new()
    } else {
        std::env::var("RBAY_TOKEN").map_err(|_| msg::cli_token())?
    };
    Ok((probe, Some(config::Remote::new(profile, &secret)?)))
}

fn main() -> ExitCode {
    i18n::init();
    let (probe, remote) = match options(std::env::args().skip(1)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if probe {
        println!("locale={} · {}", i18n::code(), msg::overview());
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
