//! The form for a new drive. It takes the place of the details.
use catalogr_core::{Change, Drive, Event, EventKind, Kind, SavedName, Slot, add_drive, add_saved_name, delete, new_id, parse_size, today};
use gpui_kit::base::Button;
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Focusable, Pixels, SharedString, Subscription, Window, div, px};

use crate::app::{Cancel, Catalogr, Screen};
use crate::parts::{Choice, button, column, heading, link, menu, named, primary, row, said, select_button};
use crate::theme::{Foam, Theme, c};

/// Wide enough for "What's on it" in the fonts Linux uses.
const LABEL: Pixels = px(84.);

pub struct Adding {
    pub kind: Kind,
    pub place: Option<String>,
    pub slot: Option<Slot>,
    pub name: Entity<InputState>,
    pub size: Entity<InputState>,
    pub description: Entity<InputState>,
    pub serial: Entity<InputState>,
    /// What is missing or can't be read.
    problem: Option<SharedString>,
    _events: Vec<Subscription>,
}

impl Catalogr {
    pub fn start_adding(&mut self, kind: Kind, slot: Option<Slot>, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(true, window, cx);
        let place = if let Screen::Place(id) = &self.screen { Some(id.clone()) } else { None };
        let slot = slot.or_else(|| self.free_slot(place.as_ref()?, kind));
        let mut field = |placeholder: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let fields = [field(""), field("64 GB"), field(""), field("")];
        let events = fields.each_ref().map(|input| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.finish_adding(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
        });
        let [name, size, description, serial] = fields;
        name.update(cx, |input, cx| input.focus(window, cx));
        self.adding = Some(Adding { kind, place, slot, name, size, description, serial, problem: None, _events: events.into() });
        cx.notify();
    }

    pub fn stop_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adding = None;
        self.browse.focus(window, cx);
        cx.notify();
    }

    pub fn finish_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adding) = &mut self.adding else { return };
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let (name, size) = (read(&adding.name), read(&adding.size));
        let problem = if name.is_empty() {
            Some(("Give it a name first.".into(), adding.name.clone()))
        } else if !size.is_empty() && parse_size(&size).is_none() {
            Some((format!("'{size}' isn't a size. Try 64 GB or 1.5 TB.").into(), adding.size.clone()))
        } else {
            None
        };
        if let Some((problem, input)) = problem {
            adding.problem = Some(problem);
            input.update(cx, |input, cx| input.focus(window, cx));
            return cx.notify();
        }
        let drive = Drive {
            id: new_id(),
            size: parse_size(&size),
            description: read(&adding.description),
            serial: read(&adding.serial),
            kind: adding.kind,
            place: adding.place.clone(),
            slot: adding.slot,
            history: vec![Event { id: new_id(), kind: EventKind::Added, date: today(), note: String::new() }],
            name,
            ..Default::default()
        };
        let mut changes = add_drive(&drive);
        changes.extend(self.saved_name(&drive.name).map(|saved| delete("saved_name", &saved.id)));
        if self.commit(changes, cx) {
            self.adding = None;
            self.reveal(&drive.id, window, cx);
        }
    }

    fn saved_name(&self, name: &str) -> Option<&SavedName> {
        self.contents.saved_names.iter().find(|saved| saved.name.to_lowercase() == name.trim().to_lowercase())
    }

    pub fn render_adding(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(adding) = &self.adding else { return div().into_any_element() };
        let (kind, slot, place) = (adding.kind, adding.slot, adding.place.clone());
        let typed = adding.name.read(cx).value().trim().to_string();
        let place_name = place.as_ref().and_then(|id| self.contents.places.iter().find(|p| p.id == *id)).map(|p| p.name.clone());
        let kept = match (&place_name, slot) {
            (Some(place), Some(slot)) => format!("{place}, {}", slot.describe()),
            (Some(place), None) => place.clone(),
            (None, _) => "Choose a place".into(),
        };

        let field = |label: &'static str, input: &Entity<InputState>, window: &Window, cx: &Context<Self>| {
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            labelled(
                label,
                div()
                    .px(px(7.))
                    .py(px(3.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if focused { t.accent } else { t.button_line })
                    .bg(t.field)
                    .child(Input::new(input)),
                t,
            )
        };
        let kinds = Kind::ALL.iter().map(|&choice| {
            Choice::new(choice.name(), move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                let slot = this.adding.as_ref().and_then(|a| a.place.clone()).and_then(|place| this.free_slot(&place, choice));
                if let Some(adding) = &mut this.adding {
                    adding.slot = adding.slot.filter(|slot| slot.takes(choice)).or(slot);
                    adding.kind = choice;
                }
                cx.notify();
            })
            .ticked(choice == kind)
        });
        let kinds = menu("new-kind", select_button("new-kind-now", "Type", kind.name(), t), kinds.collect(), t, cx);
        let nowhere = [(None, "No place".to_string())];
        let places = nowhere.into_iter().chain(self.contents.places.iter().map(|p| (Some(p.id.clone()), p.name.clone())));
        let places = places.map(|(id, name)| {
            let on = id == place;
            Choice::new(name, move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                let slot = id.as_ref().and_then(|id| this.free_slot(id, kind));
                if let Some(adding) = &mut this.adding {
                    (adding.place, adding.slot) = (id.clone(), slot);
                }
                cx.notify();
            })
            .ticked(on)
        });
        let places = menu("new-place", select_button("new-place-now", "Kept in", kept, t), places.collect(), t, cx);

        // Tab goes to the other fields first and to the saved names last.
        let is_saved = self.saved_name(&typed).is_some();
        let saved = self.contents.saved_names.iter().map(|saved| {
            let name = saved.name.clone();
            link(named("saved", &saved.id), name.clone(), t).tab_index(1).on_click(cx.listener(move |this, _, window, cx| {
                if let Some(adding) = &this.adding {
                    adding.name.clone().update(cx, |input, cx| {
                        input.set_value(name.clone(), window, cx);
                        input.focus(window, cx);
                    });
                    cx.notify();
                }
            }))
        });
        let saved: Vec<_> = saved.collect();
        let keep = if is_saved { "Remove this saved name" } else { "Save this name for later" };
        let names = column()
            .pl(LABEL + px(10.))
            .gap(px(3.))
            .when(!saved.is_empty(), |el| {
                el.child(row().flex_wrap().gap_x(px(8.)).child(div().text_color(t.dim).child(said("saved names", "Saved names"))).children(saved))
            })
            .when(!typed.is_empty(), |el| {
                el.child(row().child(link("keep-name", keep, t).tab_index(1).on_click(cx.listener(move |this, _, _, cx| {
                    let changes = match this.saved_name(&typed) {
                        Some(saved) => vec![delete("saved_name", &saved.id)],
                        None => add_saved_name(&SavedName { id: new_id(), name: typed.clone() }),
                    };
                    this.commit(changes as Vec<Change>, cx);
                }))))
            });

        column()
            .id("adding")
            .key_context("Adding")
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.stop_adding(window, cx)))
            .gap(px(8.))
            .child(heading("New drive").text_size(px(15.)).mb(px(4.)))
            .child(field("Name", &adding.name, window, cx))
            .child(names)
            .child(labelled("Type", div().child(kinds), t))
            .child(field("Size", &adding.size, window, cx))
            .child(field("What's on it", &adding.description, window, cx))
            .child(field("Serial", &adding.serial, window, cx))
            .child(labelled("Kept in", div().child(places), t))
            .children(adding.problem.clone().map(|problem| div().pl(LABEL + px(10.)).text_color(t.warn).child(said("problem", problem))))
            .child(
                row()
                    .pl(LABEL + px(10.))
                    .pt(px(6.))
                    .gap(px(8.))
                    .child(primary("add-now", "Add", t).on_click(cx.listener(|this, _, window, cx| this.finish_adding(window, cx))))
                    .child(button("add-not", "Cancel", t).on_click(cx.listener(|this, _, window, cx| this.stop_adding(window, cx)))),
            )
            .into_any_element()
    }
}

fn labelled(label: &'static str, control: gpui_kit::Div, t: &Theme) -> impl IntoElement + use<> {
    row().gap(px(10.)).child(div().w(LABEL).flex_none().text_color(t.dim).child(label)).child(control.flex_1().min_w(px(0.)))
}

/// An empty slot, which starts a new card when it is clicked.
pub fn empty_slot(slot: Slot, t: &Theme, cx: &mut Context<Catalogr>) -> Button {
    let kind = if slot.under > 0 { Kind::MicroSd } else { Kind::Sd };
    let ring = t.accent;
    Button::new(named("empty", &slot.code()))
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .focus_visible(move |s| s.border_color(ring))
        .group("empty slot")
        .accessibility_label(format!("Empty, {}. Add a card", slot.spoken()))
        .on_click(cx.listener(move |this, _, window, cx| this.start_adding(kind, Some(slot), window, cx)))
        .child(
            div()
                .invisible()
                .group_hover("empty slot", |s| s.visible())
                .px(px(7.))
                .py(px(2.))
                .rounded(px(4.))
                .bg(c(Foam::CHIP))
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(c(Foam::TEXT))
                .child("Add a card"),
        )
}
