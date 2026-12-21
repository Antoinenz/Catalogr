//! The panel on the right. Values are text until they are clicked.
use gpui_kit::base::Button;
use gpui_kit::base::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, SharedString, Window, div, px};

use crate::app::{Catalogr, Field};
use crate::library::{CASE, DRAWER, Kind};
use crate::parts::{column, heading, line, link, portrait, row, said};
use crate::theme::Theme;

impl Catalogr {
    pub fn render_details(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let panel = column().id("details").w(px(292.)).h_full().flex_none().border_l_1().border_color(t.line).px(px(16.)).py(px(14.)).overflow_y_scroll();
        let Some(ix) = self.selected else {
            return panel.text_color(t.dim).child("Choose a drive to see its details.").into_any_element();
        };
        let d = self.drives[ix].clone();
        let mut facts: Vec<(&str, SharedString)> = vec![];
        if !d.size.is_empty() {
            facts.push(("Size", d.size.into()));
        }
        facts.push(("Type", if d.name == "Otis" { "2.5\" hard drive in a USB enclosure" } else { d.kind.name() }.into()));
        facts.extend(d.facts.iter().map(|(k, v)| (*k, (*v).into())));
        facts.push(("Kept in", d.slot.map_or(DRAWER.into(), |s| format!("{CASE}, {}", s.describe())).into()));
        if let Some(place) = d.now_in {
            facts.push(("Now in", place.into()));
        }

        let name = self.value(ix, Field::Name, d.title(), t, window, cx);
        let what_text = if d.what.is_empty() { "Add a description".into() } else { d.what.clone() };
        let what = self.value(ix, Field::What, what_text, t, window, cx);
        panel
            .child(
                row().items_start().gap(px(12.)).mb(px(14.)).child(portrait(&d, 76., t, window, cx)).child(
                    column()
                        .min_w(px(0.))
                        .flex_1()
                        .child(div().text_size(px(15.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(div().when(d.broken, |el| el.text_color(t.warn)).when(d.what.is_empty(), |el| el.text_color(t.dim)).child(what))
                        .when(d.picture.is_none() && d.kind != Kind::Adapter, |el| el.child(row().child(link("add-picture", "Add a picture", t)))),
                ),
            )
            .child(column().gap(px(5.)).mb(px(16.)).children(facts.into_iter().enumerate().map(|(ix, (label, value))| {
                let code = matches!(label, "Volume ID" | "Serial" | "Enclosure");
                row()
                    .items_start()
                    .gap(px(10.))
                    .child(div().w(px(76.)).flex_none().text_color(t.dim).child(said(("label", ix), label)))
                    .child(div().flex_1().min_w(px(0.)).when(code, |el| el.font_family(mono()).text_size(px(12.))).child(said(("value", ix), value)))
            })))
            .when(!d.folders.is_empty(), |el| {
                el.child(line(t)).child(column().py(px(11.)).gap(px(3.)).child(heading(d.files).mb(px(3.))).children(d.folders.iter().enumerate().map(
                    |(ix, (name, size))| {
                        row().justify_between().child(said(("folder", ix), *name)).child(div().text_color(t.dim).child(said(("folder size", ix), *size)))
                    },
                )))
            })
            .when(d.kind != Kind::Adapter, |el| {
                let nothing = match (d.broken, d.checked) {
                    (true, _) => "Can't be checked: it doesn't mount.".into(),
                    (_, "") => "Not checked yet. Plug it in to record its ID and list its files.".into(),
                    (_, checked) => format!("Last checked: {checked}."),
                };
                el.child(line(t)).child(
                    column()
                        .py(px(11.))
                        .gap(px(9.))
                        .child(heading("History").mb(px(-3.)))
                        .when(d.events.is_empty(), |el| el.child(div().text_color(t.dim).child(said("nothing", nothing))))
                        .children(d.events.iter().enumerate().map(|(ix, (date, text))| {
                            row()
                                .items_start()
                                .gap(px(8.))
                                .child(div().w(px(54.)).flex_none().text_color(t.dim).child(said(("date", ix), *date)))
                                .child(div().flex_1().min_w(px(0.)).child(said(("event", ix), *text)))
                        })),
                )
            })
            .into_any_element()
    }

    /// A value that turns into a text field when clicked.
    fn value(&mut self, drive: usize, field: Field, shown: SharedString, t: &Theme, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(editing) = self.editing.as_ref().filter(|e| e.drive == drive && e.field == field) {
            return div()
                .key_context("Edit")
                .on_action(cx.listener(|this, _: &crate::app::Cancel, window, cx| this.stop_editing(false, window, cx)))
                .mx(px(-6.))
                .px(px(5.))
                .rounded(px(4.))
                .border_1()
                .border_color(t.accent)
                .bg(t.field)
                .text_color(t.text)
                .child(Input::new(&editing.input))
                .into_any_element();
        }
        let hover = t.hover;
        let line = if field == Field::Name { 20. } else { 18. };
        Button::new(match field {
            Field::Name => "edit-name",
            Field::What => "edit-what",
        })
        .flex()
        .justify_start()
        .text_left()
        .line_height(px(line))
        .mx(px(-6.))
        .px(px(6.))
        .rounded(px(4.))
        .hover(move |s| s.bg(hover))
        .accessibility_label(format!("Edit: {shown}"))
        .on_click(cx.listener(move |this, _, window, cx| this.edit(drive, field, window, cx)))
        .child(shown)
        .into_any_element()
    }
}

fn mono() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(windows) {
        "Consolas"
    } else {
        "DejaVu Sans Mono"
    }
}
