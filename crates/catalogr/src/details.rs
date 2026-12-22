//! The panel on the right. Values are text until they are clicked.
use catalogr_core::{Drive, EventKind, IdKind, Kind, State, date_text};
use gpui_kit::base::Button;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ExternalPaths, FontWeight, SharedString, Window, div, px};

use crate::app::Catalogr;
use crate::edits::{Field, Target};
use crate::parts::{Choice, column, heading, line, link, menu, named, portrait, row, said, value_button};
use crate::theme::Theme;

impl Catalogr {
    pub fn render_details(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let panel = column().id("details").w(px(292.)).h_full().flex_none().border_l_1().border_color(t.line).px(px(16.)).py(px(14.)).overflow_y_scroll();
        if self.sync.panel.is_some() {
            return panel.child(self.render_sync(t, window, cx)).into_any_element();
        }
        if self.adding.is_some() {
            return panel.child(self.render_adding(t, window, cx)).into_any_element();
        }
        if self.picking.is_some() {
            return panel.child(self.render_picking(t, window, cx)).into_any_element();
        }
        let Some(d) = self.selected_drive().cloned() else {
            let hint = if self.contents.drives.is_empty() { "" } else { "Choose a drive to see its details." };
            return panel.text_color(t.dim).child(hint).into_any_element();
        };
        let (id, hover) = (d.id.clone(), t.hover);
        panel
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(hover))
            .on_drop(cx.listener(move |this, dropped: &ExternalPaths, _, cx| {
                if let Some(path) = dropped.paths().first() {
                    this.use_picture(id.clone(), path.clone(), cx);
                }
            }))
            .child(self.top(&d, t, window, cx))
            .child(self.facts(&d, t, cx))
            .child(line(t))
            .child(self.history(&d, t, cx))
            .into_any_element()
    }

    fn top(&mut self, d: &Drive, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = self.value(d, Field::Name, d.title(), t, cx);
        let description = if d.description.is_empty() { "Add a description".into() } else { d.description.clone() };
        let description = self.value(d, Field::Description, description, t, cx);
        let id = d.id.clone();
        row().items_start().gap(px(12.)).mb(px(14.)).child(portrait(d, 76., t, window, cx)).child(
            column()
                .min_w(px(0.))
                .flex_1()
                .child(div().text_size(px(15.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(name))
                .child(div().when(d.description.is_empty(), |el| el.text_color(t.dim)).child(description))
                .when(d.state != State::InUse && d.description != d.state.name(), |el| el.child(div().text_color(t.warn).child(said("state", d.state.name()))))
                .when(d.picture.is_none(), |el| {
                    if self.pack.is_empty() {
                        let add = link("add-picture", "Add a picture", t);
                        el.child(row().child(add.on_click(cx.listener(move |this, _, window, cx| this.choose_picture(id.clone(), window, cx)))))
                    } else {
                        let choose = link("choose-model", "Choose its model", t);
                        el.child(row().child(choose.on_click(cx.listener(move |this, _, window, cx| this.pick_model(id.clone(), window, cx)))))
                    }
                }),
        )
    }

    fn facts(&mut self, d: &Drive, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let fact = |label: &'static str, value: AnyElement, t: &Theme| {
            row()
                .items_start()
                .gap(px(10.))
                .child(div().w(px(76.)).pt(px(1.)).flex_none().text_color(t.dim).child(said(label, label)))
                .child(div().flex_1().min_w(px(0.)).child(value))
        };
        let optional = [Field::Serial, Field::Model, Field::NowIn, Field::Notes];
        let is_shown = |this: &Self, field: Field| !field.of(d).is_empty() || this.is_editing(&Target::Drive(d.id.clone(), field));

        let mut facts = column().gap(px(3.)).mb(px(14.));
        if let Some(here) = self.plugged_as(&d.id) {
            facts = facts.child(fact("Plugged in", said("plugged in", crate::plugged::space(here)).into_any_element(), t));
        }
        // As it was the last time it was plugged in.
        let joined = |kind| d.read(kind).collect::<Vec<_>>().join(", ");
        let (filesystem, volume) = (joined(IdKind::Filesystem), joined(IdKind::VolumeName));
        if !filesystem.is_empty() || !volume.is_empty() {
            let name = (!volume.is_empty()).then(|| div().text_color(t.dim).text_size(px(12.)).child(said("volume", volume)));
            let value = column().child(said("filesystem", if filesystem.is_empty() { "Unknown".into() } else { filesystem })).children(name);
            facts = facts.child(fact("Format", value.into_any_element(), t));
        }
        if d.kind != Kind::Adapter || is_shown(self, Field::Size) {
            let size = Field::Size.of(d);
            let unknown = size.is_empty();
            let size = self.value(d, Field::Size, if unknown { "Add a size".into() } else { size }, t, cx);
            facts = facts.child(fact("Size", div().when(unknown, |el| el.text_color(t.dim)).child(size).into_any_element(), t));
        }

        let kinds = Kind::ALL.iter().map(|&kind| {
            let id = d.id.clone();
            Choice::new(kind.name(), move |this, _, cx| this.set_kind(&id, kind, cx)).ticked(kind == d.kind)
        });
        let kinds = menu("kind", value_button("kind-now", "Type", d.kind.name(), t), kinds.collect(), t, cx);
        facts = facts.child(fact("Type", kinds.into_any_element(), t));

        let place = self.contents.places.iter().find(|p| Some(&p.id) == d.place.as_ref());
        let kept = match (place, d.slot) {
            (Some(place), Some(slot)) => format!("{}, {}", place.name, slot.describe().replace("row ", "row\u{a0}")),
            (Some(place), None) => place.name.clone(),
            (None, _) => "Choose a place".into(),
        };
        let places = self.contents.places.iter().map(Some).chain([None]).map(|place| {
            let (id, place) = (d.id.clone(), place.cloned());
            let on = place.as_ref().map(|p| &p.id) == d.place.as_ref();
            Choice::new(place.as_ref().map_or("No place".into(), |p| p.name.clone()), move |this, _, cx| this.keep_in(&id, place.as_ref(), cx)).ticked(on)
        });
        let places = menu("kept", value_button("kept-now", "Kept in", kept, t), places.collect(), t, cx);
        facts = facts.child(fact("Kept in", places.into_any_element(), t));

        for field in optional {
            if is_shown(self, field) {
                let value = self.value(d, field, field.of(d), t, cx);
                let code = matches!(field, Field::Serial | Field::Model);
                let value = div().when(code, |el| el.font_family(mono()).text_size(px(12.))).child(value);
                // What the model number stands for.
                let product = (field == Field::Model).then(|| self.pack.find(&d.model)).flatten().map(|model| model.name.clone());
                let product = product.map(|name| div().text_color(t.dim).text_size(px(12.)).child(said("product", name)));
                facts = facts.child(fact(field.label(), column().child(value).children(product).into_any_element(), t));
            }
        }

        let mut more = vec![];
        for (field, label) in optional.into_iter().zip(["Add a serial number", "Add a model", "Say where it is now", "Add notes"]) {
            if !is_shown(self, field) {
                let target = Target::Drive(d.id.clone(), field);
                more.push(Choice::new(label, move |this, window, cx| this.edit(target.clone(), window, cx)));
            }
        }
        let id = d.id.clone();
        if d.is_out() {
            more.push(Choice::new("Put it back in its place", move |this, _, cx| this.set(&id, "now_in", "", cx)));
        }
        for (ix, &state) in State::ALL.iter().enumerate() {
            let id = d.id.clone();
            let choice = Choice::new(state.name(), move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| this.set_state(&id, state, cx));
            more.push(if ix == 0 { choice.ticked(state == d.state).apart() } else { choice.ticked(state == d.state) });
        }
        if !self.pack.is_empty() {
            let id = d.id.clone();
            more.push(Choice::new("Choose its model\u{2026}", move |this, window, cx| this.pick_model(id.clone(), window, cx)).apart());
        }
        let id = d.id.clone();
        let picture = if d.picture.is_some() { "Change the picture\u{2026}" } else { "Add a picture\u{2026}" };
        more.push(Choice::new(picture, move |this, window, cx| this.choose_picture(id.clone(), window, cx)).apart());
        if d.picture.is_some() {
            let id = d.id.clone();
            more.push(Choice::new("Remove the picture", move |this, _, cx| this.set(&id, "picture", (), cx)));
        }
        let id = d.id.clone();
        more.push(Choice::new("Delete this drive", move |this, _, cx| this.delete_drive(&id, cx)).apart());
        facts.child(row().pl(px(86.)).child(menu("more", link("more-now", "More", t), more, t, cx)))
    }

    fn history(&mut self, d: &Drive, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let today = [EventKind::Checked, EventKind::Formatted, EventKind::Emptied, EventKind::Erased].map(|kind| {
            let id = d.id.clone();
            Choice::new(format!("{} today", kind.name()), move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| this.happened_today(&id, kind, cx))
        });
        let new_note = Target::NewNote(d.id.clone());
        let mut choices: Vec<_> = today.into();
        let target = new_note.clone();
        choices.push(Choice::new("Write a note", move |this, window, cx| this.edit(target.clone(), window, cx)).apart());
        let add = menu("add-event", link("add-event-now", "Add", t), choices, t, cx);

        let entry = |date: AnyElement, what: AnyElement| {
            row().items_start().gap(px(10.)).child(div().w(px(76.)).flex_none().text_color(t.dim).child(date)).child(div().flex_1().min_w(px(0.)).child(what))
        };
        let mut list = column().py(px(11.)).gap(px(7.)).child(row().justify_between().child(heading("History")).child(add));
        if let Some(editing) = self.editing.as_ref().filter(|e| e.target == new_note) {
            list = list.child(entry("Today".into_any_element(), self.field_box(&editing.input, t, cx).into_any_element()));
        } else if d.history.is_empty() {
            list = list.child(div().text_color(t.dim).child(said("nothing", "Nothing written down yet.")));
        }
        for event in &d.history {
            let (date, note) = (Target::Date(event.id.clone()), Target::Note(event.id.clone()));
            let date = self.editable(date, named("date", &event.id), "Date", date_text(&event.date), t, cx);
            let is_note = event.kind == EventKind::Note;
            let editing_note = self.is_editing(&note);
            let what = column()
                .when(!is_note, |el| {
                    // Without a note yet, clicking the event itself starts one.
                    let add = note.clone();
                    let name = value_button(named("event", &event.id), "Event", event.kind.name(), t);
                    el.child(name.on_click(cx.listener(move |this, _, window, cx| this.edit(add.clone(), window, cx))))
                })
                .when(is_note || editing_note || !event.note.is_empty(), |el| {
                    let text = self.editable(note, named("note", &event.id), "Note", event.note.clone(), t, cx);
                    el.child(div().when(!is_note, |el| el.text_color(t.dim)).child(text))
                });
            let (id, group) = (event.id.clone(), SharedString::from(event.id.clone()));
            let remove = Button::new(named("remove", &event.id))
                .flex_none()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .text_color(gpui_kit::transparent_black())
                .group_hover(group.clone(), |s| s.text_color(t.dim))
                .focus_visible(|s| s.text_color(t.dim))
                .hover(|s| s.bg(t.hover))
                .accessibility_label("Remove from the history")
                .on_click(cx.listener(move |this, _, _, cx| this.delete_event(&id, cx)))
                .child("\u{00d7}");
            list = list.child(entry(date, row().items_start().child(div().flex_1().min_w(px(0.)).child(what)).child(remove).into_any_element()).group(group));
        }
        list
    }

    fn value(&mut self, d: &Drive, field: Field, shown: String, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        self.editable(Target::Drive(d.id.clone(), field), field.label().into(), field.label(), shown, t, cx)
    }

    /// A value that turns into a text field when clicked.
    fn editable(&mut self, target: Target, id: gpui_kit::ElementId, label: &str, shown: String, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if let Some(editing) = self.editing.as_ref().filter(|e| e.target == target) {
            return self.field_box(&editing.input, t, cx).into_any_element();
        }
        value_button(id, label, shown, t).on_click(cx.listener(move |this, _, window, cx| this.edit(target.clone(), window, cx))).into_any_element()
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
