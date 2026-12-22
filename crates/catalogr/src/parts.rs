//! Small pieces shared by the screens.
use catalogr_core::{Drive, Kind};
use gpui_kit::base::{Button, Popover};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, BoxShadow, Context, Div, ElementId, FontWeight, Hsla, IntoElement, ObjectFit, PathBuilder, Pixels, SharedString, Text, Window, black, canvas,
    div, img, point, px,
};

use crate::app::Catalogr;
use crate::pictures::picture;
use crate::theme::Theme;

/// An ID made of a kind of element and the ID of a record.
pub fn named(kind: &str, id: &str) -> ElementId {
    ElementId::Name(format!("{kind} {id}").into())
}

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

pub fn primary(id: impl Into<ElementId>, label: &'static str, t: &Theme) -> Button {
    let accent = t.accent;
    button(id, label, t).bg(accent).border_color(accent).text_color(t.on_accent).hover(move |s| s.bg(accent.opacity(0.88)))
}

pub fn link(id: impl Into<ElementId>, label: impl Into<SharedString>, t: &Theme) -> Button {
    let label = label.into();
    Button::new(id)
        .line_height(px(18.))
        .text_color(t.accent)
        .hover(|s| s.underline())
        .focus_visible(|s| s.underline())
        .accessibility_label(label.clone())
        .child(label)
}

/// A value that can be clicked to change it. It looks like text until the pointer is over it.
pub fn value_button(id: impl Into<ElementId>, label: &str, shown: impl Into<SharedString>, t: &Theme) -> Button {
    let (hover, ring, shown) = (t.hover, t.accent, shown.into());
    Button::new(id)
        .flex()
        .justify_start()
        .text_left()
        .line_height(px(18.))
        .mx(px(-6.))
        .px(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .hover(move |s| s.bg(hover))
        .focus_visible(move |s| s.border_color(ring))
        .accessibility_label(format!("{label}: {shown}"))
        .child(div().min_w(px(0.)).child(shown))
}

/// The same as a field in a form, with an arrow that says it opens a menu.
pub fn select_button(id: impl Into<ElementId>, label: &str, shown: impl Into<SharedString>, t: &Theme) -> Button {
    const DOWN: &[(f32, f32)] = &[(0., 0.), (1., 0.), (0.5, 1.)];
    value_button(id, label, shown, t)
        .justify_between()
        .items_center()
        .gap(px(8.))
        .mx(px(0.))
        .px(px(7.))
        .py(px(3.))
        .rounded(px(5.))
        .border_color(t.button_line)
        .bg(t.button)
        .child(div().w(px(8.)).h(px(5.)).flex_none().child(polygon(DOWN, t.dim, None)))
}

type Run = Box<dyn Fn(&mut Catalogr, &mut Window, &mut Context<Catalogr>)>;

/// One line of a menu.
pub struct Choice {
    label: SharedString,
    ticked: Option<bool>,
    /// Starts a new group, with a line above it.
    apart: bool,
    run: Run,
}

impl Choice {
    pub fn new(label: impl Into<SharedString>, run: impl Fn(&mut Catalogr, &mut Window, &mut Context<Catalogr>) + 'static) -> Self {
        Self { label: label.into(), ticked: None, apart: false, run: Box::new(run) }
    }

    pub fn ticked(mut self, on: bool) -> Self {
        self.ticked = Some(on);
        self
    }

    pub fn apart(mut self) -> Self {
        self.apart = true;
        self
    }
}

/// A menu that opens from a button. Tab and the arrow keys go through it.
pub fn menu(id: impl Into<ElementId>, trigger: Button, choices: Vec<Choice>, t: &Theme, cx: &mut Context<Catalogr>) -> Popover {
    let (t, app) = (*t, cx.entity().downgrade());
    Popover::new(id).anchor(Anchor::TopLeft).offset(px(4.)).trigger(trigger).content(move |_, _, cx| {
        let popover = cx.entity();
        let has_ticks = choices.iter().any(|choice| choice.ticked.is_some());
        let lines = choices.into_iter().enumerate().map(|(ix, Choice { label, ticked, apart, run })| {
            let (popover, app, hover) = (popover.clone(), app.clone(), t.selection);
            let line = Button::new(("choice", ix))
                .flex()
                .justify_start()
                .gap(px(6.))
                .px(px(8.))
                .py(px(3.))
                .line_height(px(18.))
                .rounded(px(4.))
                .hover(move |s| s.bg(hover))
                .focus(move |s| s.bg(hover))
                .when_some(ticked, |el, on| el.selected(on).aria_selected(on))
                .accessibility_label(label.clone())
                .on_click(move |_, window, cx| {
                    popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                    _ = app.update(cx, |app, cx| run(app, window, cx));
                })
                .when(has_ticks, |el| el.child(div().w(px(12.)).flex_none().child(if ticked == Some(true) { "\u{2713}" } else { "" })))
                .child(label);
            column().when(apart, |el| el.child(div().h(px(1.)).mx(px(8.)).my(px(4.)).bg(t.line))).child(line)
        });
        column()
            .min_w(px(170.))
            .max_w(px(280.))
            .p(px(4.))
            .rounded(px(8.))
            .border_1()
            .border_color(t.button_line)
            .bg(t.menu)
            .text_color(t.text)
            .shadow(vec![BoxShadow { color: black().opacity(0.18), offset: point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(0.), inset: false }])
            .children(lines)
    })
}

/// The picture of a drive, or a plain shape of its type. `height` is for an SD card, other types follow from it.
pub fn portrait(drive: &Drive, height: f32, t: &Theme, window: &Window, cx: &mut App) -> gpui_kit::AnyElement {
    let height = if drive.kind == Kind::MicroSd { height * 0.82 } else { height };
    match drive.picture.as_ref().and_then(|hash| picture(hash, texture_height(height, window), cx)) {
        // Something wide, such as a stick on its side, is made smaller rather than cut.
        Some((image, ratio)) => {
            img(image).h(px(height)).w(px(height * ratio.min(1.45))).object_fit(ObjectFit::Contain).rounded(px(height * 0.04)).flex_none().into_any_element()
        }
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
        Kind::HardDrive | Kind::Ssd | Kind::Other => div()
            .h(px(height))
            .w(px(height * 0.72))
            .rounded(px(height * 0.07))
            .bg(fill)
            .border_1()
            .border_color(line)
            .pt(px(height * 0.14))
            .when(kind == Kind::HardDrive, |el| el.child(div().mx_auto().w(px(height * 0.46)).h(px(height * 0.36)).border_1().border_color(line))),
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
