//! Every edit, and the text field it is typed into.
use std::path::PathBuf;

use anyhow::Result;
use catalogr_core::{
    CASE_LAYOUT, Change, Drive, Event, EventKind, Kind, Place, Slot, State, add_event, add_place, csv, date_text, delete, new_id, parse_date, parse_size,
    size_text, today,
};
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Focusable, PathPromptOptions, PromptLevel, SharedString, Subscription, Window};

use crate::app::{Catalogr, Screen};
use crate::pictures;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Name,
    Size,
    Description,
    Serial,
    Model,
    NowIn,
    Notes,
}

impl Field {
    fn column(self) -> &'static str {
        match self {
            Field::Name => "name",
            Field::Size => "size",
            Field::Description => "description",
            Field::Serial => "serial",
            Field::Model => "model",
            Field::NowIn => "now_in",
            Field::Notes => "notes",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Field::Name => "Name",
            Field::Size => "Size",
            Field::Description => "What's on it",
            Field::Serial => "Serial",
            Field::Model => "Model",
            Field::NowIn => "Now in",
            Field::Notes => "Notes",
        }
    }

    pub fn of(self, drive: &Drive) -> String {
        match self {
            Field::Name => drive.name.clone(),
            Field::Size => drive.size.map(size_text).unwrap_or_default(),
            Field::Description => drive.description.clone(),
            Field::Serial => drive.serial.clone(),
            Field::Model => drive.model.clone(),
            Field::NowIn => drive.now_in.clone(),
            Field::Notes => drive.notes.clone(),
        }
    }
}

/// What a text field changes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Target {
    Drive(String, Field),
    /// The date or the note of an event.
    Date(String),
    Note(String),
    /// A note for this drive that isn't saved until something is typed.
    NewNote(String),
    Place(String),
}

pub struct Editing {
    pub target: Target,
    pub input: Entity<InputState>,
    _events: Subscription,
}

impl Catalogr {
    pub fn commit(&mut self, changes: Vec<Change>, cx: &mut Context<Self>) -> bool {
        self.notice = None;
        let result = self.library.commit(changes);
        self.sync_soon(cx);
        self.reload(result, cx)
    }

    /// Reads the library again after an edit, or says why it failed.
    pub fn reload(&mut self, result: Result<()>, cx: &mut Context<Self>) -> bool {
        let read = result.and_then(|()| self.library.contents());
        cx.notify();
        match read {
            Ok(contents) => {
                self.contents = contents;
                self.files.rows = None;
                if let Screen::Place(id) = &self.screen
                    && !self.contents.places.iter().any(|p| p.id == *id)
                {
                    self.screen = Screen::Drives;
                }
                true
            }
            Err(error) => {
                self.tell(format!("Not saved: {error:#}."), false, cx);
                false
            }
        }
    }

    pub fn step_back(&mut self, back: bool, cx: &mut Context<Self>) {
        self.notice = None;
        self.editing = None;
        let done = if back { self.library.undo() } else { self.library.redo() };
        self.sync_soon(cx);
        self.reload(done.map(|_| ()), cx);
    }

    pub fn set(&mut self, drive: &str, field: &str, value: impl Into<catalogr_core::Value>, cx: &mut Context<Self>) {
        self.commit(vec![Change::drive(drive, field, value)], cx);
    }

    /// The drive a slot belongs to, also when it is out of the case.
    fn owner(&self, place: &str, slot: Slot) -> Option<&Drive> {
        self.contents.drives.iter().find(|d| d.place.as_deref() == Some(place) && d.slot == Some(slot))
    }

    pub fn free_slot(&self, place: &str, kind: Kind) -> Option<Slot> {
        let has_layout = self.contents.places.iter().any(|p| p.id == place && p.layout.is_some());
        Slot::all().filter(|_| has_layout).find(|slot| slot.takes(kind) && self.owner(place, *slot).is_none())
    }

    /// Moves a card to a slot of the case it is in. The card that slot belongs to takes the old one.
    pub fn move_card(&mut self, id: &str, to: Slot, cx: &mut Context<Self>) {
        let Some(card) = self.drive(id) else { return };
        let (from, Some(place)) = (card.slot, card.place.clone()) else { return };
        if !to.takes(card.kind) || from == Some(to) {
            return;
        }
        let mut changes = vec![Change::drive(id, "slot", to.code())];
        if let Some(there) = self.owner(&place, to) {
            changes.push(Change::drive(&there.id, "slot", from.map(Slot::code)));
        }
        self.selected = Some(id.into());
        self.commit(changes, cx);
    }

    pub fn keep_in(&mut self, id: &str, place: Option<&Place>, cx: &mut Context<Self>) {
        let Some(drive) = self.drive(id) else { return };
        if drive.place.as_deref() == place.map(|p| p.id.as_str()) {
            return;
        }
        let slot = place.and_then(|p| self.free_slot(&p.id, drive.kind));
        let mut changes = vec![Change::drive(id, "place", place.map(|p| p.id.clone())), Change::drive(id, "slot", slot.map(Slot::code))];
        if let Some(old) = self.contents.places.iter().find(|p| Some(&p.id) == drive.place.as_ref()) {
            let note = place.map_or(format!("Out of {}", old.name), |new| format!("From {} to {}", old.name, new.name));
            changes.extend(add_event(id, &Event { id: new_id(), kind: EventKind::Moved, date: today(), note }));
        }
        self.commit(changes, cx);
    }

    pub fn set_kind(&mut self, id: &str, kind: Kind, cx: &mut Context<Self>) {
        let Some(drive) = self.drive(id) else { return };
        let mut changes = vec![Change::drive(id, "kind", kind.word())];
        if drive.slot.is_none_or(|slot| !slot.takes(kind)) {
            let slot = drive.place.as_ref().and_then(|place| self.free_slot(place, kind));
            changes.push(Change::drive(id, "slot", slot.map(Slot::code)));
        }
        self.commit(changes, cx);
    }

    pub fn set_state(&mut self, id: &str, state: State, cx: &mut Context<Self>) {
        self.set(id, "state", state.word(), cx);
    }

    pub fn delete_drive(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(name) = self.drive(id).map(Drive::title) else { return };
        self.editing = None;
        if self.commit(vec![delete("drive", id)], cx) {
            self.tell(format!("Deleted {name}."), true, cx);
        }
    }

    pub fn delete_event(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.commit(vec![delete("event", id)], cx) {
            self.tell("Removed from the history.", true, cx);
        }
    }

    pub fn happened_today(&mut self, drive: &str, kind: EventKind, cx: &mut Context<Self>) {
        self.commit(add_event(drive, &Event { id: new_id(), kind, date: today(), note: String::new() }), cx);
    }

    /// Adds a place and lets its name be typed.
    pub fn add_place(&mut self, case: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = if case { "Card case" } else { "New place" };
        let place = Place { id: new_id(), name: name.into(), layout: case.then(|| CASE_LAYOUT.into()) };
        if self.commit(add_place(&place), cx) {
            self.show(Screen::Place(place.id.clone()), window, cx);
            self.edit(Target::Place(place.id), window, cx);
        }
    }

    pub fn delete_place(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(place) = self.contents.places.iter().find(|p| p.id == id) else { return };
        let name = place.name.clone();
        let mut changes = vec![delete("place", id)];
        for drive in self.contents.drives.iter().filter(|d| d.place.as_deref() == Some(id)) {
            changes.extend([Change::drive(&drive.id, "place", ()), Change::drive(&drive.id, "slot", ())]);
        }
        if self.commit(changes, cx) {
            self.tell(format!("Deleted {name}. Its drives are still in the library."), true, cx);
        }
    }

    fn event(&self, id: &str) -> Option<&Event> {
        self.contents.drives.iter().flat_map(|d| &d.history).find(|e| e.id == id)
    }

    fn current(&self, target: &Target) -> Option<String> {
        match target {
            Target::Drive(id, field) => self.drive(id).map(|d| field.of(d)),
            Target::Date(id) => self.event(id).map(|e| date_text(&e.date)),
            Target::Note(id) => self.event(id).map(|e| e.note.clone()),
            Target::NewNote(_) => Some(String::new()),
            Target::Place(id) => self.contents.places.iter().find(|p| p.id == *id).map(|p| p.name.clone()),
        }
    }

    pub fn is_editing(&self, target: &Target) -> bool {
        self.editing.as_ref().is_some_and(|e| e.target == *target)
    }

    pub fn edit(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(true, window, cx);
        let Some(value) = self.current(&target) else { return };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.stop_editing(true, window, cx);
            }
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.editing = Some(Editing { target, input, _events: events });
        cx.notify();
    }

    pub fn stop_editing(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editing { target, input, .. }) = self.editing.take() else { return };
        let typed = input.read(cx).value().trim().to_string();
        if save && self.current(&target).is_some_and(|old| old != typed) {
            match changes_for(&target, &typed) {
                Ok(changes) => {
                    self.commit(changes, cx);
                    // A model number the pack knows brings its picture with it.
                    if let Target::Drive(id, Field::Model) = &target {
                        self.picture_from_model(&id.clone(), cx);
                    }
                    // A new name can move the row out of view.
                    if let Target::Drive(id, Field::Name) = &target {
                        self.scroll_to(id);
                    }
                }
                Err(reason) => self.tell(reason, false, cx),
            }
        }
        // Not when a click has already moved the focus to another field.
        if input.read(cx).focus_handle(cx).is_focused(window) {
            self.browse.focus(window, cx);
        }
        cx.notify();
    }

    pub fn choose_picture(&mut self, drive: String, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use picture".into()) };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await
                && let Some(path) = paths.into_iter().next()
            {
                _ = this.update(cx, |this, cx| this.use_picture(drive, path, cx));
            }
        })
        .detach();
    }

    pub fn use_picture(&mut self, drive: String, path: PathBuf, cx: &mut Context<Self>) {
        let ready = cx.background_spawn(async move { pictures::prepare(&std::fs::read(path)?) });
        cx.spawn(async move |this, cx| {
            let ready = ready.await;
            _ = this.update(cx, |this, cx| match ready.and_then(|bytes| this.library.add_picture(&bytes)) {
                Ok(hash) => this.set(&drive, "picture", hash, cx),
                Err(error) => this.tell(format!("That picture can't be used: {error:#}."), false, cx),
            });
        })
        .detach();
    }

    pub fn choose_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Import".into()) };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await {
                _ = this.update(cx, |this, cx| this.import(&paths[0], cx));
            }
        })
        .detach();
    }

    pub fn import(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let imported = self.library.import(path);
        let said = match &imported {
            Ok(done) if done.drives == 0 && done.already_here > 0 => "Everything in that file is already here.".to_string(),
            Ok(done) => format!("Imported {}.", count(done.drives)),
            Err(error) => format!("Nothing was imported: {error:#}."),
        };
        let undo = imported.as_ref().is_ok_and(|done| done.drives > 0);
        if self.reload(Ok(()), cx) {
            self.tell(said, undo, cx);
        }
    }

    /// Asks for a name, then writes the whole library to a folder, or its table to a file.
    pub fn export(&mut self, spreadsheet: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = format!("Catalogr {}{}", today(), if spreadsheet { ".csv" } else { "" });
        let folder = dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            _ = this.update(cx, |this, cx| {
                // The mark at the start tells Excel that the file is UTF-8.
                let done = if spreadsheet {
                    std::fs::write(&path, format!("\u{feff}{}", csv(&this.contents))).map_err(Into::into)
                } else {
                    this.library.export(&path)
                };
                match done {
                    Ok(()) => cx.reveal_path(&path),
                    Err(error) => this.tell(format!("Not exported: {error:#}."), false, cx),
                }
            });
        })
        .detach();
    }

    pub fn about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let details = format!("Version {}\n\nThe library is in {}", env!("CARGO_PKG_VERSION"), self.library.folder().display());
        drop(window.prompt(PromptLevel::Info, "Catalogr", Some(&details), &["OK"], cx));
    }
}

fn changes_for(target: &Target, typed: &str) -> Result<Vec<Change>, SharedString> {
    let one = |change| Ok(vec![change]);
    match target {
        Target::Drive(_, Field::Name) | Target::Place(_) if typed.is_empty() => Err("It needs a name, so the old one stays.".into()),
        Target::Drive(id, Field::Size) if typed.is_empty() => one(Change::drive(id, "size", ())),
        Target::Drive(id, Field::Size) => match parse_size(typed) {
            Some(size) => one(Change::drive(id, "size", size)),
            None => Err(format!("'{typed}' isn't a size. Try 64 GB or 1.5 TB.").into()),
        },
        Target::Drive(id, field) => one(Change::drive(id, field.column(), typed)),
        Target::Date(id) => match parse_date(typed) {
            Some(date) => one(Change::new("event", id, "date", date)),
            None => Err(format!("'{typed}' isn't a past date. Try 14 Dec, Aug 2025 or 2024.").into()),
        },
        Target::Note(id) => one(Change::new("event", id, "note", typed)),
        Target::NewNote(drive) => Ok(add_event(drive, &Event { id: new_id(), kind: EventKind::Note, date: today(), note: typed.into() })),
        Target::Place(id) => one(Change::new("place", id, "name", typed)),
    }
}

pub fn count(drives: usize) -> String {
    if drives == 1 { "1 drive".into() } else { format!("{drives} drives") }
}
