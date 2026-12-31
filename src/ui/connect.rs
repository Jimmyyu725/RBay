use super::*;
use crate::config::{self, Profile, Remote};
use crate::i18n::msg;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSColor, NSFont, NSSecureTextField, NSTextField};
use objc2_foundation::{NSRect, NSString};
use std::{collections::HashMap, ptr::NonNull, sync::Arc};

/// The only AppKit bridge. Native text controls provide IME, selection, and secure token entry.
struct Field {
    view: NativeView,
    field: Retained<NSTextField>,
}
impl Field {
    fn new(
        placeholder: &str,
        initial: &str,
        secret: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or(msg::main_thread())?;
        let field: Retained<NSTextField> = if secret {
            NSSecureTextField::initWithFrame(NSSecureTextField::alloc(mtm), NSRect::default())
                .into_super()
        } else {
            NSTextField::initWithFrame(NSTextField::alloc(mtm), NSRect::default())
        };
        field.setEditable(true);
        field.setSelectable(true);
        field.setBezeled(false);
        field.setBordered(false);
        field.setUsesSingleLineMode(true);
        field.setDrawsBackground(false);
        field.setTextColor(Some(&NSColor::colorWithRed_green_blue_alpha(
            0.10, 0.15, 0.23, 1.,
        )));
        field.setFont(Some(&NSFont::systemFontOfSize(14.)));
        field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
        field.setStringValue(&NSString::from_str(initial));
        // SAFETY: a freshly allocated NSTextField is an unattached NSView on this main thread.
        // GPUI retains it for the lifetime of the native view and manages its frame.
        let view = unsafe { NativeView::new(NonNull::from(&*field).cast(), window, cx) }
            .map_err(|_| msg::native_field())?;
        view.set_background(rgb(WHITE), cx);
        Ok(Self { view, field })
    }
    fn get(&self) -> String {
        self.field.stringValue().to_string()
    }
    fn input(&self, label: &'static str, hint: &'static str) -> Div {
        col()
            .gap(px(6.))
            .child(
                row().gap(px(10.)).child(bold(label, 13., INK)).child(
                    text(hint, 12., MUTED)
                        .min_w_0()
                        .flex_1()
                        .whitespace_normal(),
                ),
            )
            .child(
                div()
                    .w_full()
                    .flex_none()
                    .h(px(37.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(0xd2dbe9))
                    .bg(rgb(WHITE))
                    .px(px(10.))
                    .pt(px(8.))
                    .pb(px(6.))
                    .child(self.view.clone()),
            )
    }
}

pub(super) struct Editor {
    index: Option<usize>,
    name: Field,
    address: Field,
    token: Field,
    shares: Field,
    links: Field,
    portal: bool,
}
impl Editor {
    fn new(
        index: Option<usize>,
        p: Option<&Profile>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self, String> {
        Ok(Self {
            index,
            portal: p.is_some_and(|v| v.portal),
            name: Field::new(
                msg::name_placeholder(),
                p.map_or("", |p| &p.name),
                false,
                window,
                cx,
            )?,
            address: Field::new(
                "https://nas.example.org",
                p.map_or(config::LOCAL, |p| &p.url),
                false,
                window,
                cx,
            )?,
            token: Field::new(msg::token_placeholder(), "", true, window, cx)?,
            shares: Field::new(
                "smb://nas.local/Shared",
                &p.map(|p| p.shares.join(", ")).unwrap_or_default(),
                false,
                window,
                cx,
            )?,
            links: Field::new(
                "https://photos.example.org",
                &p.map(|p| p.links.join(", ")).unwrap_or_default(),
                false,
                window,
                cx,
            )?,
        })
    }
}

pub(super) struct Household {
    pub profiles: Vec<Profile>,
    load_error: Option<String>,
    tokens: HashMap<String, Arc<str>>,
    message: Option<String>,
    attempt: u64,
    testing: bool,
    confirm: Option<usize>,
}
impl Household {
    pub fn new() -> Self {
        let result = config::path().and_then(|p| config::load(&p));
        let (profiles, message) = match result {
            Ok(p) => (p, None),
            Err(e) => (vec![], Some(e)),
        };
        Self {
            profiles,
            load_error: message.clone(),
            message,
            tokens: HashMap::new(),
            attempt: 0,
            testing: false,
            confirm: None,
        }
    }
    pub fn cancel_pending(&mut self) {
        self.attempt += 1;
        self.testing = false;
        self.message = None;
        self.confirm = None;
    }
    fn commit(&mut self, after: Vec<Profile>) -> Result<(), String> {
        config::write(&config::path()?, &self.profiles, &after)?;
        self.profiles = after;
        Ok(())
    }
    fn save(&mut self, p: &Profile, editing: Option<usize>) -> Result<(), String> {
        let mut next = self.profiles.clone();
        if next
            .iter()
            .enumerate()
            .any(|(i, other)| Some(i) != editing && other.url == p.url)
        {
            return Err(msg::duplicate_url().into());
        }
        let old = if let Some(i) = editing {
            Some(std::mem::replace(&mut next[i], p.clone()))
        } else {
            next.push(p.clone());
            None
        };
        self.commit(next)?;
        if let Some(old) = old {
            self.tokens.remove(&old.url);
        }
        Ok(())
    }
}

fn primary(id: &'static str, title: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .control(title)
        .focus_visible(|s| s.bg(rgb(0x873118)))
        .px(px(16.))
        .h(px(35.))
        .cursor_pointer()
        .rounded(px(9.))
        .bg(rgb(BLUE))
        .hover(|s| s.bg(rgb(0xa83616)))
        .child(bold(title, 13., WHITE))
}

impl Dashboard {
    pub(super) fn start_editor(
        &mut self,
        index: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go(Page::Connection, w, cx);
        let profile = index.and_then(|n| self.hosts.profiles.get(n));
        match Editor::new(index, profile, w, cx) {
            Ok(editor) => self.editor = Some(editor),
            Err(error) => self.hosts.message = Some(error),
        }
        cx.notify();
    }
    pub(super) fn activate_device(&mut self, target: Option<Remote>, cx: &mut Context<Self>) {
        self.epoch += 1;
        self.confirmation = None;
        self.operation = None;
        self.store = Store::default();
        self.active = target;
        self.editor = None;
        self.hosts.cancel_pending();
        self.hover = None;
        self.paused = false;
        self.manual = false;
        self.expanded = None;
        self.copied = None;
        self.traffic_services = false;
        self.filter = 0;
        self.page = Page::Overview;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.poll(false, cx);
        cx.notify();
    }

    pub(super) fn choose(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        let p = self.hosts.profiles[id].clone();
        if self.active.as_ref().is_some_and(|r| r.profile == p) {
            self.go(Page::Overview, w, cx);
        } else if p.portal || self.hosts.tokens.contains_key(&p.url) {
            let token = if p.portal {
                None
            } else {
                self.hosts.tokens.get(&p.url).cloned()
            };
            self.go(Page::Connection, w, cx);
            self.try_server(Remote { profile: p, token }, false, cx);
        } else {
            self.start_editor(Some(id), w, cx);
        }
    }

    fn forget(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.hosts.confirm != Some(id) {
            self.hosts.confirm = Some(id);
            cx.notify();
            return;
        }
        let mut after = self.hosts.profiles.clone();
        let old = after.remove(id);
        if let Err(err) = self.hosts.commit(after) {
            self.hosts.message = Some(err);
            cx.notify();
            return;
        }
        self.hosts.tokens.remove(&old.url);
        if self
            .active
            .as_ref()
            .is_some_and(|r| r.profile.url == old.url)
        {
            self.activate_device(None, cx);
        }
        self.go(Page::Connection, w, cx);
    }

    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.hosts.testing {
            return;
        }
        self.focus.focus(w, cx);
        let Some(f) = &self.editor else { return };
        let candidate = Profile::new(
            &f.name.get(),
            &f.address.get(),
            &f.shares.get(),
            &f.links.get(),
            f.portal,
        )
        .and_then(|p| {
            let mut key = f.token.get();
            if !p.portal
                && key.is_empty()
                && f.index
                    .is_some_and(|id| self.hosts.profiles[id].url == p.url)
                && let Some(t) = self.hosts.tokens.get(&p.url)
            {
                key = t.to_string();
            }
            Remote::new(p, &key)
        });
        match candidate {
            Ok(r) => self.try_server(r, true, cx),
            Err(msg) => {
                self.hosts.message = Some(msg);
                cx.notify();
            }
        }
    }

    fn try_server(&mut self, target: Remote, save: bool, cx: &mut Context<Self>) {
        self.hosts.cancel_pending();
        let attempt = self.hosts.attempt;
        self.hosts.testing = true;
        let client = self.agent.clone();
        cx.notify();
        let job = cx.background_spawn(async move {
            let result = feed::read(&client, Feed::Live, &target);
            (target, result)
        });
        cx.spawn(async move |this, cx| {
            let (remote, res) = job.await;
            let _ = this.update(cx, |d, cx| {
                if d.hosts.attempt != attempt {
                    return;
                }
                d.hosts.testing = false;
                if let Err(e) = res {
                    d.hosts.message = Some(e);
                    cx.notify();
                    return;
                }
                if save {
                    let index = d.editor.as_ref().and_then(|f| f.index);
                    if let Err(e) = d.hosts.save(&remote.profile, index) {
                        d.hosts.message = Some(e);
                        cx.notify();
                        return;
                    }
                    if let Some(token) = &remote.token {
                        d.hosts
                            .tokens
                            .insert(remote.profile.url.clone(), token.clone());
                    }
                }
                d.activate_device(Some(remote), cx);
            });
        })
        .detach();
    }

    fn form(&self, f: &Editor, cx: &Context<Self>) -> Div {
        let mut modes = tabs();
        for (portal, name) in [(false, "RBay Agent"), (true, msg::portal_mode())] {
            modes = modes.child(tab(name, name, f.portal == portal).on_click(cx.listener(
                move |s, _, w, cx| {
                    if !s.hosts.testing
                        && let Some(edit) = s.editor.as_mut()
                    {
                        s.focus.focus(w, cx);
                        edit.portal = portal;
                        if portal {
                            edit.token.field.setStringValue(&NSString::from_str(""));
                        }
                        s.hosts.message = None;
                        cx.notify();
                    }
                },
            )));
        }
        let mut form = panel()
            .p(px(22.))
            .gap(px(15.))
            .child(
                row()
                    .child(heading(if f.index.is_some() {
                        msg::saved_device()
                    } else {
                        msg::add_device()
                    }))
                    .child(gap())
                    .child(modes),
            )
            .child(f.name.input(msg::device_name(), msg::name_hint()))
            .child(f.address.input(
                msg::endpoint(),
                if f.portal {
                    msg::portal_hint()
                } else {
                    msg::agent_hint()
                },
            ));
        if !f.portal {
            let reuse = f
                .index
                .is_some_and(|i| self.hosts.tokens.contains_key(&self.hosts.profiles[i].url));
            form = form.child(f.token.input(
                msg::token(),
                if reuse {
                    msg::reuse_token()
                } else {
                    msg::token_hint()
                },
            ));
        }
        form = form
            .child(f.shares.input(msg::smb_shares(), msg::shares_hint()))
            .child(f.links.input(msg::shortcuts(), msg::links_hint()))
            .child(line());
        let msg = self
            .hosts
            .message
            .as_deref()
            .unwrap_or(if self.hosts.testing {
                msg::checking_live()
            } else {
                msg::saved_hint()
            });
        form.child(
            row()
                .gap(px(10.))
                .child(
                    text(
                        msg.to_string(),
                        12.5,
                        if self.hosts.message.is_some() {
                            RED
                        } else {
                            TEXT
                        },
                    )
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal(),
                )
                .child(
                    button("cancel")
                        .control(msg::cancel())
                        .child(text(msg::cancel(), 13., TEXT))
                        .on_click(cx.listener(|s, _, w, cx| s.go(Page::Connection, w, cx))),
                )
                .child(
                    primary(
                        "save",
                        if self.hosts.testing {
                            msg::checking()
                        } else {
                            msg::verify_connect()
                        },
                    )
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
                ),
        )
    }

    pub(super) fn connection(&self, cx: &Context<Self>) -> Div {
        if let Some(editor) = &self.editor {
            return self.form(editor, cx);
        }
        let mut page = col().gap(px(16.)).w_full().flex_none();
        let demo = self.active.is_none();
        let mut top = panel().p(px(20.)).gap(px(14.)).child(
            row()
                .gap(px(13.))
                .child(tile("server", BLUE, 44.))
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(3.))
                        .child(heading(if demo {
                            msg::connect_nas()
                        } else {
                            msg::switch_device()
                        }))
                        .child(
                            text(
                                if demo {
                                    msg::simulated()
                                } else {
                                    msg::session_token()
                                },
                                13.,
                                TEXT,
                            )
                            .whitespace_normal(),
                        ),
                )
                .when(!demo, |s| {
                    s.child(
                        button("demo")
                            .control(msg::back_demo())
                            .child(text(msg::back_demo(), 13., TEXT))
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.focus.focus(w, cx);
                                s.activate_device(None, cx)
                            })),
                    )
                })
                .child(
                    primary("add", msg::add_device())
                        .on_click(cx.listener(|s, _, w, cx| s.start_editor(None, w, cx))),
                ),
        );
        if let Some(msg) = self
            .hosts
            .message
            .as_ref()
            .or(self.hosts.load_error.as_ref())
        {
            top = top.child(text(msg.clone(), 13., RED));
        }
        if self.hosts.testing {
            top = top.child(text(msg::checking_live(), 13., BLUE));
        }
        for (i, p) in self.hosts.profiles.iter().enumerate() {
            let active = self.active.as_ref().is_some_and(|r| r.profile.url == p.url);
            let remove = if self.hosts.confirm == Some(i) {
                msg::confirm_remove()
            } else {
                msg::remove()
            };
            top = top.child(line()).child(
                row()
                    .gap(px(10.))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(bold(p.name.clone(), 14., INK).truncate())
                            .child(text(p.url.clone(), 12., MUTED).truncate()),
                    )
                    .when(active, |s| s.child(pill(msg::current_device(), GREEN)))
                    .when(!active, |s| {
                        s.child(
                            button(("connect", i))
                                .control(msg::connect())
                                .child(bold(msg::connect(), 13., BLUE))
                                .on_click(cx.listener(move |s, _, w, cx| s.choose(i, w, cx))),
                        )
                    })
                    .child(
                        button(("edit", i))
                            .control(msg::edit_device())
                            .child(text(msg::edit_device(), 13., TEXT))
                            .on_click(
                                cx.listener(move |s, _, w, cx| s.start_editor(Some(i), w, cx)),
                            ),
                    )
                    .child(
                        button(("forget", i))
                            .control(remove)
                            .child(text(remove, 13., RED))
                            .on_click(cx.listener(move |s, _, w, cx| s.forget(i, w, cx))),
                    ),
            );
        }
        page = page.child(top);
        if demo {
            let mut steps = panel()
                .p(px(22.))
                .gap(px(17.))
                .child(heading(msg::initial_setup()));
            for (i, (title, hint)) in [
                (msg::start_agent(), msg::start_agent_hint()),
                (msg::secure_link(), msg::secure_link_hint()),
                (msg::add_device(), msg::connect_hint()),
            ]
            .iter()
            .enumerate()
            {
                steps = steps.child(
                    row()
                        .gap(px(12.))
                        .child(
                            row()
                                .justify_center()
                                .size(px(32.))
                                .rounded_full()
                                .bg(rgb(SKY))
                                .child(bold((i + 1).to_string(), 14., BLUE)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.))
                                .child(bold(*title, 14., INK))
                                .child(text(*hint, 13., TEXT).whitespace_normal()),
                        ),
                );
            }
            page.child(steps)
        } else {
            page.child(self.health(cx))
        }
    }
}

impl Household {
    pub(super) fn relocalize(&mut self) {
        if self.load_error.is_some() {
            self.load_error = Some(msg::invalid_profiles().into());
        }
        self.message = None;
    }
}
impl Editor {
    pub(super) fn relocalize(&self) {
        self.name
            .field
            .setPlaceholderString(Some(&NSString::from_str(msg::name_placeholder())));
        self.token
            .field
            .setPlaceholderString(Some(&NSString::from_str(msg::token_placeholder())));
    }
}
