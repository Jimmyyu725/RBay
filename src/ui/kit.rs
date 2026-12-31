use gpui::{prelude::*, *};
use std::sync::Arc;

pub const INK: u32 = 0x17253c;
pub const TEXT: u32 = 0x465771;
pub const MUTED: u32 = 0x64758b;
pub const SOFT: u32 = 0xf1f4fa;
pub const EDGE: u32 = 0xe1e7f0;
pub const BLUE: u32 = 0xc24a1e;
pub const SKY: u32 = 0xffecdf;
pub const TEAL: u32 = 0x0aa89b;
pub const GREEN: u32 = 0x0b9368;
pub const ORANGE: u32 = 0xea852b;
pub const PURPLE: u32 = 0x8462de;
pub const RED: u32 = 0xd44552;
pub const WHITE: u32 = 0xffffff;

pub fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col()
}
pub fn gap() -> Div {
    div().flex_1()
}
pub fn text(s: impl Into<SharedString>, sz: f32, color: u32) -> Div {
    div()
        .text_size(px(sz))
        .line_height(px(sz * 1.4))
        .text_color(rgb(color))
        .whitespace_nowrap()
        .child(s.into())
}
pub fn bold(s: impl Into<SharedString>, sz: f32, color: u32) -> Div {
    text(s, sz, color).font_weight(FontWeight::SEMIBOLD)
}
pub fn heading(s: impl Into<SharedString>) -> Div {
    bold(s, 16., INK)
}
pub fn panel() -> Div {
    col()
        .flex_none()
        .rounded(px(15.))
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgb(WHITE))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), rgba(0x22396308).into()).blur_radius(px(6.)),
        ])
}
pub fn line() -> Div {
    div().flex_none().h(px(1.)).bg(rgb(EDGE)).w_full()
}
pub fn dot(color: u32, sz: f32) -> Div {
    div().flex_none().size(px(sz)).rounded_full().bg(rgb(color))
}
pub fn pill(s: impl Into<SharedString>, color: u32) -> Div {
    row()
        .flex_none()
        .gap(px(6.))
        .px(px(9.))
        .h(px(24.))
        .bg(rgb(color).alpha(0.09))
        .rounded_full()
        .child(dot(color, 6.))
        .child(bold(s, 12., color))
}
pub fn bar(progress: f64, color: u32) -> Div {
    div()
        .w_full()
        .rounded_full()
        .bg(rgb(0xeaf0f7))
        .overflow_hidden()
        .h(px(7.))
        .flex_none()
        .child(
            div()
                .h_full()
                .rounded_full()
                .w(relative((progress / 100.).clamp(0., 1.) as f32))
                .bg(rgb(color)),
        )
}
pub fn art(bytes: &'static [u8], w: f32, h: f32) -> impl IntoElement {
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        bytes.to_vec(),
    )))
    .flex_none()
    .w(px(w))
    .h(px(h))
}

pub fn icon(key: &str, sz: f32, color: u32) -> Svg {
    let d = match key {
        "overview" => {
            "M3 4Q3 3 4 3H9Q10 3 10 4V9Q10 10 9 10H4Q3 10 3 9Z M14 4Q14 3 15 3H20Q21 3 21 4V9Q21 10 20 10H15Q14 10 14 9Z M3 15Q3 14 4 14H9Q10 14 10 15V20Q10 21 9 21H4Q3 21 3 20Z M14 15Q14 14 15 14H20Q21 14 21 15V20Q21 21 20 21H15Q14 21 14 20Z"
        }
        "drive" => {
            "M2 13L5 4H19L22 13V18Q22 20 20 20H4Q2 20 2 18Z M2 13H22 M6 16.5H6.1 M10 16.5H10.1"
        }
        "network" => "M3 8H21L16 3 M21 16H3L8 21",
        "cube" => "M3 7L12 2L21 7V17L12 22L3 17Z M3 7L12 12L21 7M12 12V22M7.5 4.5L16.5 9.5",
        "apps" => {
            "M5 4H8Q10 4 10 6V9Q10 11 8 11H5Q3 11 3 9V6Q3 4 5 4Z M14 5L18 2L22 6L18 10L14 6Z M5 14H8Q10 14 10 16V19Q10 21 8 21H5Q3 21 3 19V16Q3 14 5 14Z M16 14H19Q21 14 21 16V19Q21 21 19 21H16Q14 21 14 19V16Q14 14 16 14Z"
        }
        "folder" => "M2 7V5Q2 4 4 4H9L12 7H20Q22 7 22 9V18Q22 20 20 20H4Q2 20 2 18Z M3 10H21",
        "cpu" => {
            "M5 5H19V19H5Z M9 9H15V15H9Z M9 2V5M15 2V5M2 9H5M2 15H5M9 19V22M15 19V22M19 9H22M19 15H22"
        }
        "memory" => {
            "M3 5H21Q22 5 22 6V17H2V6Q2 5 3 5Z M6 9V13 M10 9V13 M14 9V13 M18 9V13 M5 17V20 M10 17V20 M15 17V20 M20 17V20"
        }
        "temp" => "M9 14V5A3 3 0 0 1 15 5V14A5 5 0 1 1 9 14Z M12 9V18 M18 6H21 M18 10H20",
        "activity" => "M2 12H6L10 3L14 21L18 12H22",
        "refresh" => {
            "M4 9A8.5 8.5 0 0 1 19.5 7L21 10M21 4V10H15 M20 15A8.5 8.5 0 0 1 4.5 17L3 14M3 20V14H9"
        }
        "pause" => "M7 5V19M17 5V19",
        "play" => "M6 4L20 12L6 20Z",
        "external" => "M7 17L19 5 M7 5H19V17",
        "chevron" => "M9 5L16 12L9 19",
        "down" => "M12 3V21 M5 14L12 21L19 14",
        "up" => "M12 21V3 M5 10L12 3L19 10",
        "globe" => {
            "M2 12A10 10 0 1 0 22 12A10 10 0 1 0 2 12M2 12H22M12 2C6 7 6 17 12 22C18 17 18 7 12 2"
        }
        "wifi" => "M2 8Q12 -1 22 8 M5 12Q12 5.5 19 12 M8 16Q12 12 16 16 M12 20H12.1",
        "photo" => {
            "M5 3H19Q21 3 21 5V19Q21 21 19 21H5Q3 21 3 19V5Q3 3 5 3Z M3 17L9 11L13 15L16 12L21 17 M16 6.5A1.5 1.5 0 1 1 16 9.5A1.5 1.5 0 1 1 16 6.5"
        }
        "code" => "M8 6L2 12L8 18M16 6L22 12L16 18 M14 3L10 21",
        "book" => "M4 19V6Q4 3 7 3H20V21H6Q4 21 4 19Q4 17 6 17H20 M8 7H15",
        "terminal" => "M4 6L10 12L4 18M12 18H20",
        "lock" => {
            "M6 10H18Q20 10 20 12V19Q20 21 18 21H6Q4 21 4 19V12Q4 10 6 10Z M7 10V7A5 5 0 0 1 17 7V10M12 14V17"
        }
        "copy" => "M9 9H21V21H9Z M15 5V3H3V15H5",
        "check" => "M4 12L10 18L20 6",
        "clock" => "M2.5 12A9.5 9.5 0 1 0 21.5 12A9.5 9.5 0 1 0 2.5 12M12 6V12L16 14",
        "file" => "M5 2H14L20 8V22H5Z M14 2V8H20 M9 13H16M9 17H14",
        "media" => "M3 5H21V19H3Z M10 9L15 12L10 15Z",
        _ => "M3 4H21V10H3Z M3 14H21V20H3Z M6 7H7 M6 17H7",
    };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{d}" stroke="black" fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"/></svg>"#
    );
    svg()
        .data(data.as_bytes())
        .size(px(sz))
        .flex_none()
        .text_color(rgb(color))
}

pub fn tile(key: &str, color: u32, sz: f32) -> Div {
    row()
        .size(px(sz))
        .flex_none()
        .rounded(px(sz * 0.28))
        .justify_center()
        .bg(rgb(color).alpha(0.10))
        .child(icon(key, sz * 0.57, color))
}

pub trait AccessibleControl {
    fn control(self, label: impl Into<SharedString>) -> Self;
}
impl AccessibleControl for Stateful<Div> {
    fn control(self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        self.debug_selector(|| label.to_string())
            .focusable()
            .tab_stop(true)
            // Keep keyboard focus stable during pointer activation, including live redraws.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .role(Role::Button)
            .aria_label(label)
            .focus_visible(|style| style.bg(rgb(0xffe3d6)).border_color(rgb(BLUE)))
    }
}

pub fn button(id: impl Into<ElementId>) -> Stateful<Div> {
    row()
        .id(id)
        .flex_none()
        .h(px(32.))
        .gap(px(5.))
        .px(px(10.))
        .rounded(px(8.))
        .bg(rgb(WHITE))
        .border_1()
        .border_color(rgb(EDGE))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(SKY)).border_color(rgb(0xf1c09b)))
        .active(|s| s.bg(rgb(0xffdcc6)))
}

pub fn link(id: impl Into<ElementId>, url: String) -> Stateful<Div> {
    row()
        .id(id)
        .cursor_pointer()
        .rounded(px(8.))
        .gap(px(8.))
        .hover(|s| s.bg(rgb(SKY)))
        .on_click(move |_, _, cx| cx.open_url(&url))
}

pub fn tabs() -> Div {
    row()
        .bg(rgb(SOFT))
        .p(px(3.))
        .gap(px(2.))
        .rounded(px(8.))
        .flex_none()
}
pub fn tab(id: impl Into<ElementId>, s: impl Into<SharedString>, active: bool) -> Stateful<Div> {
    let s = s.into();
    row()
        .id(id)
        .control(s.clone())
        .aria_selected(active)
        .rounded(px(6.))
        .h(px(25.))
        .px(px(10.))
        .cursor_pointer()
        .when(active, |d| d.bg(rgb(WHITE)).shadow_xs())
        .when(!active, |d| d.hover(|s| s.bg(rgb(0xe6ebf5))))
        .child(bold(s, 12., if active { BLUE } else { TEXT }))
}
