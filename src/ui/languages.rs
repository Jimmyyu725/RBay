use super::*;
use crate::i18n;

impl Dashboard {
    pub(super) fn set_language(&mut self, language: Option<usize>, cx: &mut Context<Self>) {
        if language.is_some_and(|i| i >= i18n::LANGUAGES.len()) {
            return;
        }
        self.locale_error = i18n::select(language).is_err();
        crate::refresh_menus(cx);
        // Demo content belongs to the app; real host names and service data must not be translated.
        if self.active.is_none() {
            for feed in [Feed::Storage, Feed::Services] {
                self.store
                    .finish(feed, Ok(crate::demo::sample(feed)), Duration::ZERO);
            }
        }
        self.hosts.relocalize();
        if let Some(editor) = &self.editor {
            editor.relocalize();
        }
        cx.notify();
    }

    pub(super) fn language_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        row()
            .id("language")
            .control(format!("{} · {}", msg::language(), i18n::native_name()))
            .h(px(36.))
            .mt(px(7.))
            .px(px(10.))
            .rounded(px(9.))
            .gap(px(9.))
            .cursor_pointer()
            .when(self.page == Page::Languages, |s| s.bg(rgb(SKY)))
            .hover(|s| s.bg(rgb(0xe4ebf5)))
            .child(icon("globe", 16., TEXT))
            .child(text(i18n::native_name(), 13., TEXT).truncate().flex_1())
            .child(icon("chevron", 14., MUTED))
            .on_click(cx.listener(|s, _, window, cx| s.go(Page::Languages, window, cx)))
    }

    pub(super) fn language_picker(&self, cx: &Context<Self>) -> Div {
        let item = |id: Option<usize>, name: &'static str, code: &'static str| {
            let selected = i18n::choice() == id;
            let color = if selected { BLUE } else { TEXT };
            row()
                .id(format!("language-{code}"))
                .control(name)
                .aria_selected(selected)
                .flex_1()
                .min_w_0()
                .gap(px(12.))
                .h(px(53.))
                .rounded(px(10.))
                .px(px(14.))
                .bg(rgb(if selected { SKY } else { WHITE }))
                .border_1()
                .border_color(rgb(if selected { BLUE } else { EDGE }))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(BLUE)))
                .child(bold(name, 14., color).min_w_0().truncate())
                .child(gap())
                .child(text(
                    if id.is_none() {
                        i18n::system_name()
                    } else {
                        code
                    },
                    12.,
                    MUTED,
                ))
                .when(selected, |d| d.child(icon("check", 17., BLUE)))
                .on_click(cx.listener(move |s, _, _, cx| s.set_language(id, cx)))
        };
        let mut page = panel().p(px(22.)).gap(px(11.)).child(
            row()
                .gap(px(10.))
                .mb(px(7.))
                .child(tile("globe", BLUE, 34.))
                .child(
                    text(msg::language_hint(), 14., TEXT)
                        .flex_1()
                        .whitespace_normal(),
                ),
        );
        let options = std::iter::once((None, msg::system_language(), "system"))
            .chain(
                i18n::LANGUAGES
                    .iter()
                    .enumerate()
                    .map(|(i, &(code, name))| (Some(i), name, code)),
            )
            .collect::<Vec<_>>();
        for pair in options.chunks(2) {
            page = page.child(
                row()
                    .gap(px(12.))
                    .children(pair.iter().map(|&(id, name, code)| item(id, name, code)))
                    .when(pair.len() == 1, |r| r.child(gap())),
            );
        }
        page.when(self.locale_error, |d| {
            d.child(text(msg::language_save_failed(), 13., RED).whitespace_normal())
        })
    }
}
