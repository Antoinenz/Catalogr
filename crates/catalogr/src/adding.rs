//! The form for a new drive. It takes the place of the details.
use catalogr_core::{
    CASE_LAYOUT, Change, Drive, Event, EventKind, Ident, Kind, Link, Match, Model, Place, SavedName, Slot, add_drive, add_place, add_saved_name, delete,
    find_drive, new_id, parse_size, printed_size, size_text, today,
};
use gpui_kit::base::Button;
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Focusable, ObjectFit, Pixels, SharedString, Subscription, Window, div, img, px};

use crate::app::{Cancel, Catalogr, Screen};
use crate::parts::{Choice, button, column, heading, line, link, menu, named, portrait, primary, row, said, select_button, texture_height};
use crate::pictures::picture;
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
    /// A model number, or words to find one by.
    pub model: Entity<InputState>,
    /// The model picked from the pictures.
    pub chosen: Option<Model>,
    /// Looking through the pictures although one is chosen.
    browsing: bool,
    /// The system's name of the plugged-in drive this is for.
    pub from: Option<String>,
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
        let fields = [field(""), field("64 GB"), field(""), field(""), field("Name or number")];
        let events = fields.each_ref().map(|input| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.finish_adding(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
        });
        let [name, size, description, serial, model] = fields;
        name.update(cx, |input, cx| input.focus(window, cx));
        (self.picking, self.sync.panel) = (None, None);
        self.adding = Some(Adding {
            kind,
            place,
            slot,
            name,
            size,
            description,
            serial,
            model,
            chosen: None,
            browsing: false,
            from: None,
            problem: None,
            _events: events.into(),
        });
        cx.notify();
    }

    /// The form for a drive that is plugged in and not in the library, filled in from what it says.
    pub fn start_new(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plugged) = self.plugged.iter().find(|p| p.key == key).cloned() else { return };
        // A card goes in the case if there is one with room, whichever screen is open.
        let case = self.contents.places.iter().find(|p| p.layout.is_some() && self.free_slot(&p.id, plugged.kind).is_some());
        if let Some(case) = case.filter(|_| plugged.kind.is_card()).map(|p| p.id.clone()) {
            self.screen = Screen::Place(case);
        }
        self.start_adding(plugged.kind, None, window, cx);
        let chosen = self.pack.sure(&plugged).cloned();
        let Some(adding) = &mut self.adding else { return };
        adding.from = Some(plugged.key.clone());
        let mut fill = |input: &Entity<InputState>, value: String| input.update(cx, |input, cx| input.set_value(value, window, cx));
        fill(&adding.size, size_text(printed_size(plugged.size)));
        let serial = plugged
            .idents()
            .into_iter()
            .find(|(kind, _)| matches!(kind, catalogr_core::IdKind::CardSerial | catalogr_core::IdKind::DiskSerial | catalogr_core::IdKind::UsbSerial));
        fill(&adding.serial, serial.map(|(_, value)| value).unwrap_or_default());
        fill(&adding.model, chosen.as_ref().map(|m| m.number.clone()).unwrap_or_default());
        adding.chosen = chosen;
        // Filling the fields in may have moved the focus.
        adding.name.clone().update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// The model the form is about: the one picked, or the one whose number is typed.
    fn chosen_model(&self, cx: &Context<Self>) -> Option<Model> {
        let adding = self.adding.as_ref()?;
        let typed = adding.model.read(cx).value().trim().to_string();
        adding.chosen.clone().filter(|m| m.number == typed).or_else(|| self.pack.find(&typed).cloned())
    }

    /// Makes a card case and keeps the new card in it.
    fn add_case_for_card(&mut self, cx: &mut Context<Self>) {
        let case = Place { id: new_id(), name: "Card case".into(), layout: Some(CASE_LAYOUT.into()) };
        if !self.commit(add_place(&case), cx) {
            return;
        }
        let slot = self.adding.as_ref().and_then(|a| self.free_slot(&case.id, a.kind));
        if let Some(adding) = &mut self.adding {
            (adding.place, adding.slot) = (Some(case.id.clone()), slot);
        }
        self.screen = Screen::Place(case.id);
    }

    /// Says that the plugged-in drive is one that is already in the library.
    fn is_this_one(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let plugged = self.adding.as_ref().and_then(|a| a.from.as_ref()).and_then(|key| self.plugged.iter().find(|p| p.key == *key)).cloned();
        let Some(plugged) = plugged else { return };
        self.adding = None;
        self.reveal(id, window, cx);
        self.remember(id, &plugged, cx);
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
        let (from, typed) = (adding.from.clone(), read(&adding.model));
        let plugged = from.as_ref().and_then(|key| self.plugged.iter().find(|p| p.key == *key));
        let day = today();
        let idents =
            plugged.map_or(vec![], |p| p.idents().into_iter().map(|(kind, value)| Ident { kind, value, first: day.clone(), last: day.clone() }).collect());
        let model = self.chosen_model(cx);
        let picture = model.as_ref().and_then(|model| self.library.use_model_picture(model).ok());
        let lacking = model.clone().filter(|_| picture.is_none());
        let Some(adding) = &self.adding else { return };
        let drive = Drive {
            id: new_id(),
            // Words used to find a model, without picking one, are not a model number.
            model: model.map_or(if typed.contains(' ') || !typed.chars().any(|c| c.is_ascii_digit()) { String::new() } else { typed }, |m| m.number),
            picture,
            idents,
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
            if let Some(model) = &lacking {
                self.picture_later(&drive.id, model, cx);
            }
            if !drive.idents.is_empty() {
                self.list_if_wanted(&drive.id, cx);
            }
        }
    }

    fn saved_name(&self, name: &str) -> Option<&SavedName> {
        self.contents.saved_names.iter().find(|saved| saved.name.to_lowercase() == name.trim().to_lowercase())
    }

    pub fn render_adding(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(adding) = &self.adding else { return div().into_any_element() };
        let (kind, slot, place) = (adding.kind, adding.slot, adding.place.clone());
        let (size_typed, model_input) = (adding.size.read(cx).value().to_string(), adding.model.clone());
        let plugged = adding.from.as_ref().and_then(|key| self.plugged.iter().find(|p| p.key == *key)).cloned();
        let chosen = self.chosen_model(cx);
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

        // Which drives in the library the plugged-in one could be.
        let maybe = plugged.as_ref().map_or(vec![], |p| match find_drive(p, &self.contents.drives) {
            Match::Maybe(ids) => ids,
            _ => vec![],
        });
        let maybe: Vec<Drive> = maybe.iter().filter_map(|id| self.drive(id)).take(6).cloned().collect();
        let maybe = maybe.into_iter().map(|drive| {
            let id = drive.id.clone();
            let title = drive.title();
            Button::new(named("this-one", &drive.id))
                .flex()
                .items_center()
                .justify_start()
                .gap(px(8.))
                .px(px(6.))
                .py(px(3.))
                .rounded(px(6.))
                .border_1()
                .border_color(t.button_line)
                .bg(t.button)
                .accessibility_label(format!("It is {title}"))
                .on_click(cx.listener(move |this, _, window, cx| this.is_this_one(&id, window, cx)))
                .child(div().w(px(34.)).flex().justify_center().child(portrait(&drive, 28., t, window, cx)))
                .child(div().flex_1().min_w(px(0.)).text_left().child(format!("{title}  {}", drive.description)))
        });
        let maybe: Vec<_> = maybe.collect();

        // The model, as one large picture once it is settled and as many small ones until then.
        let typed = model_input.read(cx).value().trim().to_string();
        let settled = chosen.clone().filter(|_| !self.adding.as_ref().is_some_and(|a| a.browsing));
        let product = chosen.as_ref().map(|m| format!("{} {}", m.name, m.size.map(size_text).unwrap_or_default()));
        self.want_pictures(settled.iter().map(|model| model.picture.clone()).collect(), cx);
        let large = settled.as_ref().and_then(|model| picture(&model.picture, texture_height(110., window), cx));
        let large = large.map(|(image, ratio)| {
            let width = (110. * ratio).min(200.);
            column().items_center().gap(px(4.)).py(px(4.)).child(img(image).w(px(width)).h(px((width / ratio).min(110.))).object_fit(ObjectFit::Contain)).child(
                link("another", "Not this one?", t).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(adding) = &mut this.adding {
                        adding.browsing = true;
                    }
                    cx.notify();
                })),
            )
        });
        let worth_showing = plugged.is_some() || !typed.is_empty() || parse_size(&size_typed).is_some();
        let grid = (!self.pack.is_empty() && settled.is_none() && worth_showing).then(|| {
            // A full model number would leave only itself to choose from.
            let query = if chosen.as_ref().is_some_and(|m| m.number == typed) { String::new() } else { typed.clone() };
            let guesses = plugged.as_ref().map_or(vec![], |p| self.pack.guess(p));
            let first = chosen.iter().chain(guesses).map(|m| m.number.clone()).collect();
            self.model_tiles(model_input.clone(), &query, kind, parse_size(&size_typed), first, t, window, cx, |this, model, window, cx| {
                if let Some(adding) = &mut this.adding {
                    adding.chosen = Some(model.clone());
                    adding.browsing = false;
                    adding.kind = model.kind;
                    adding.slot = adding.slot.filter(|slot| slot.takes(model.kind));
                    let (input, name, number) = (adding.model.clone(), adding.name.clone(), model.number.clone());
                    input.update(cx, |input, cx| input.set_value(number, window, cx));
                    // Enter still adds the drive.
                    name.update(cx, |name, cx| name.focus(window, cx));
                }
                let free = this.adding.as_ref().filter(|a| a.slot.is_none()).and_then(|a| this.free_slot(a.place.as_ref()?, a.kind));
                if let Some(adding) = &mut this.adding {
                    adding.slot = adding.slot.or(free);
                }
                cx.notify();
            })
        });
        let no_case = kind.fits_a_case() && !self.contents.places.iter().any(|p| p.layout.is_some());
        let Some(adding) = &self.adding else { return div().into_any_element() };
        let heading_text = plugged.as_ref().map_or("New drive".to_string(), crate::plugged::reported);
        // Offered as a name, since a volume is often named after what the drive is.
        let volume = plugged.as_ref().and_then(|p| p.volumes.iter().find(|v| !v.name.is_empty())).map(|v| v.name.clone());

        column()
            .id("adding")
            .key_context("Adding")
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.stop_adding(window, cx)))
            .gap(px(8.))
            .when(plugged.is_some(), |el| {
                let link_kind = plugged.as_ref().map(|p| p.connection);
                let what = match link_kind {
                    Some(Link::Reader | Link::CardSlot) => "Just plugged in. A card doesn't say what model it is, so pick it below.",
                    _ => "Just plugged in, and not in the library yet.",
                };
                el.child(div().text_color(t.dim).child(said("just", what)))
            })
            .child(heading(heading_text).text_size(px(15.)).mb(px(4.)))
            .when(!maybe.is_empty(), |el| {
                el.child(column().gap(px(4.)).child(div().text_color(t.dim).child(said("maybe", "Is it one of these?"))).children(maybe))
                    .child(line(t))
                    .child(div().text_color(t.dim).child(said("else", "Or add it as a new drive:")))
            })
            .child(field("Name", &adding.name, window, cx))
            .when_some(volume.filter(|v| adding.name.read(cx).value().trim().is_empty() && !v.is_empty()), |el, volume| {
                let name = volume.clone();
                el.child(row().pl(LABEL + px(10.)).child(link("volume-name", format!("Call it {volume}"), t).tab_index(1).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if let Some(adding) = &this.adding {
                            adding.name.clone().update(cx, |input, cx| input.set_value(name.clone(), window, cx));
                            cx.notify();
                        }
                    },
                ))))
            })
            .child(names)
            .child(labelled("Type", div().child(kinds), t))
            .child(field("Size", &adding.size, window, cx))
            .child(field("What's on it", &adding.description, window, cx))
            .child(field("Serial", &adding.serial, window, cx))
            .child(labelled("Kept in", div().child(places), t))
            .when(no_case, |el| {
                let make = link("make-case", "Make a card case for it", t).tab_index(1);
                el.child(row().pl(LABEL + px(10.)).child(make.on_click(cx.listener(|this, _, _, cx| this.add_case_for_card(cx)))))
            })
            .child(field("Model", &adding.model, window, cx))
            .children(product.map(|product| div().pl(LABEL + px(10.)).text_size(px(12.)).text_color(t.dim).child(said("product", product))))
            .children(large)
            .children(adding.problem.clone().map(|problem| div().pl(LABEL + px(10.)).text_color(t.warn).child(said("problem", problem))))
            .child(
                row()
                    .pl(LABEL + px(10.))
                    .pt(px(6.))
                    .gap(px(8.))
                    .child(primary("add-now", "Add", t).on_click(cx.listener(|this, _, window, cx| this.finish_adding(window, cx))))
                    .child(button("add-not", "Cancel", t).on_click(cx.listener(|this, _, window, cx| this.stop_adding(window, cx)))),
            )
            .children(grid)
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
