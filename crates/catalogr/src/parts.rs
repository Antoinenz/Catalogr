//! Small pieces shared by the screens.
use gpui_kit::base::Button;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ElementId, FontWeight, Hsla, IntoElement, PathBuilder, Pixels, SharedString, Text, Window, canvas, div, img, point, px};

use crate::library::{Drive, Kind};
use crate::pictures::picture;
use crate::theme::Theme;

pub fn row() -> Div {
    div().flex().flex_row().items_center()
}

pub fn column() -> Div {
    div().flex().flex_col()
}

/// Text that a screen reader can find. GPUI leaves out plain strings because they have no ID.
pub fn said(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Text {
    Text::new(id.into(), text.into())
}

pub fn heading(text: impl Into<SharedString>) -> Div {
    let text = text.into();
    div().font_weight(FontWeight::SEMIBOLD).child(said(text.clone(), text))
}

pub fn button(id: impl Into<ElementId>, label: &'static str, t: &Theme) -> Button {
    let (hover, ring) = (t.hover, t.accent);
    Button::new(id)
        .flex_none()
        .px(px(11.))
        .py(px(3.))
        .line_height(px(18.))
        .rounded(px(6.))
        .border_1()
        .border_color(t.button_line)
        .bg(t.button)
        .hover(move |s| s.bg(hover))
        .focus_visible(move |s| s.border_color(ring))
        .accessibility_label(label)
        .child(label)
}

pub fn link(id: impl Into<ElementId>, label: &'static str, t: &Theme) -> Button {
    Button::new(id).line_height(px(18.)).text_color(t.accent).hover(|s| s.underline()).accessibility_label(label).child(label)
}

/// The picture of a drive, or a plain shape of its type. `height` is for an SD card, other types follow from it.
pub fn portrait(drive: &Drive, height: f32, t: &Theme, window: &Window, cx: &mut App) -> gpui_kit::AnyElement {
    let height = if drive.kind == Kind::MicroSd { height * 0.82 } else { height };
    match drive.picture.and_then(|name| picture(name, texture_height(height, window), cx)) {
        Some((image, ratio)) => img(image).h(px(height)).w(px(height * ratio)).flex_none().into_any_element(),
        None => shape(drive.kind, height, t).into_any_element(),
    }
}

/// Device pixels, rounded up in steps so that resizing the window doesn't make a new copy for every size.
pub fn texture_height(height: f32, window: &Window) -> u32 {
    let device = height * window.scale_factor();
    ((device / 16.).ceil() * 16.).clamp(16., 320.) as u32
}

/// Fills and outlines a polygon given in fractions of the element's size.
pub fn polygon(points: &'static [(f32, f32)], fill: Hsla, line: Option<Hsla>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let at = |(x, y): (f32, f32)| point(bounds.origin.x + bounds.size.width * x, bounds.origin.y + bounds.size.height * y);
            let trace = |mut path: PathBuilder| {
                path.move_to(at(points[0]));
                points[1..].iter().for_each(|p| path.line_to(at(*p)));
                path.close();
                path.build()
            };
            if let Ok(path) = trace(PathBuilder::fill()) {
                window.paint_path(path, fill);
            }
            if let Some(line) = line
                && let Ok(path) = trace(PathBuilder::stroke(px(1.)))
            {
                window.paint_path(path, line);
            }
        },
    )
    .size_full()
}

const SD: &[(f32, f32)] = &[(0., 0.), (0.84, 0.), (1., 0.12), (1., 1.), (0., 1.)];
const MICRO: &[(f32, f32)] = &[(0., 0.), (1., 0.), (1., 0.88), (0.66, 0.88), (0.58, 1.), (0., 1.)];

pub fn sd_slot(fill: Hsla) -> impl IntoElement {
    polygon(SD, fill, None)
}

fn shape(kind: Kind, height: f32, t: &Theme) -> impl IntoElement {
    let (fill, line) = (t.shape, t.shape_line);
    match kind {
        Kind::Sd | Kind::Adapter => div().h(px(height)).w(px(height * 0.75)).child(polygon(SD, fill, Some(line))),
        Kind::MicroSd => div().h(px(height)).w(px(height * 15. / 11.)).child(polygon(MICRO, fill, Some(line))),
        Kind::Stick => column()
            .items_center()
            .child(div().w(px(height * 0.26)).h(px(height * 0.3)).border_1().border_color(line))
            .child(div().w(px(height * 0.42)).h(px(height * 0.7)).rounded(px(height * 0.08)).bg(fill).border_1().border_color(line)),
        Kind::HardDrive => div()
            .h(px(height))
            .w(px(height * 0.72))
            .rounded(px(height * 0.07))
            .bg(fill)
            .border_1()
            .border_color(line)
            .pt(px(height * 0.14))
            .child(div().mx_auto().w(px(height * 0.46)).h(px(height * 0.36)).border_1().border_color(line)),
    }
    .flex_none()
}

pub fn ellipsis(text: impl Into<SharedString>) -> Div {
    div().min_w(px(0.)).whitespace_nowrap().text_ellipsis().overflow_hidden().child(said("text", text))
}

pub fn line(t: &Theme) -> Div {
    div().h(px(1.)).w_full().bg(t.line).flex_none()
}

pub const TOOLBAR: Pixels = px(48.);
