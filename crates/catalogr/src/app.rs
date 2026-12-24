//! The window: sidebar, toolbar, and what is selected.
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use catalogr_core::{Contents, Drive, Kind, Library, Pack, Place, Plugged, Slot};
use gpui_kit::base::VirtualListScrollHandle;
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, Focusable, FontFeatures, KeyDownEvent, KeyUpEvent, MouseButton, Role, ScrollStrategy, SharedString, Subscription,
    Task, Toggled, Window, WindowAppearance, WindowControlArea, div, px,
};

use crate::adding::Adding;
use crate::edits::{Editing, Field, Target};
use crate::files::Files;
use crate::listing::Listing;
use crate::models::Picking;
use crate::parts::{Choice, TOOLBAR, button, column, ellipsis, heading, link, menu, named, primary, row, said, value_button};
use crate::syncing::Syncing;
use crate::table::Line;
use crate::theme::Theme;
use crate::updates::Update;

gpui_kit::actions!(
    catalogr,
    [
        Quit,
        About,
        LookForUpdates,
        OpenSync,
        Find,
        OpenDrives,
        OpenCase,
        OpenFiles,
        AddDrive,
        AddPictures,
        Import,
        Export,
        ExportSpreadsheet,
        Undo,
        Redo,
        Delete,
        Cancel,
        Up,
        Down,
        Left,
        Right,
        Rename,
        Next,
        Previous
    ]
);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Screen {
    Drives,
    /// The ID of the place.
    Place(String),
    Files,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Cards,
    Underneath,
}

/// A line at the bottom that says what just happened.
pub struct Notice {
    pub text: SharedString,
    undo: bool,
    _timer: Task<()>,
}

pub struct Catalogr {
    pub library: Library,
    pub contents: Contents,
    pub screen: Screen,
    layer: Layer,
    /// The space bar is down, which shows the other layer.
    peeking: bool,
    /// The ID of a drive. It stays after the drive is deleted, so undo brings the selection back too.
    pub selected: Option<String>,
    pub query: SharedString,
    search: Entity<InputState>,
    pub editing: Option<Editing>,
    pub adding: Option<Adding>,
    pub notice: Option<Notice>,
    pub update: Option<Update>,
    pub sync: Syncing,
    pub files: Files,
    pub listing: Listing,
    /// The models the added picture pack knows.
    pub pack: Pack,
    /// When each picture of a downloaded pack was last asked for.
    pub pictures_asked: HashMap<String, Instant>,
    /// The drives that are plugged in.
    pub plugged: Vec<Plugged>,
    /// Choosing a model for a drive.
    pub picking: Option<Picking>,
    pub browse: FocusHandle,
    pub table_scroll: VirtualListScrollHandle,
    moving_window: bool,
    _subscriptions: Vec<Subscription>,
}

impl Catalogr {
    pub fn new(library: Library, contents: Contents, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscriptions = vec![
            cx.subscribe(&search, |this, search, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = search.read(cx).value().to_string().into();
                    this.files_changed();
                    cx.notify();
                }
            }),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
            // A card that moves takes its focus with it. Without this the shortcuts would stop working.
            cx.on_focus_lost(window, |this, window, cx| this.browse.focus(window, cx)),
        ];
        let browse = cx.focus_handle();
        browse.focus(window, cx);
        let case = contents.places.iter().find(|p| p.layout.is_some());
        let pack = Pack::open(library.folder());
        let sync = Syncing::of(&library);
        Self {
            sync,
            files: Files::default(),
            listing: Listing::default(),
            pack,
            pictures_asked: Default::default(),
            plugged: vec![],
            picking: None,
            screen: case.map_or(Screen::Drives, |case| Screen::Place(case.id.clone())),
            library,
            contents,
            layer: Layer::Cards,
            peeking: false,
            selected: None,
            query: "".into(),
            search,
            editing: None,
            adding: None,
            notice: None,
            update: None,
            browse,
            table_scroll: VirtualListScrollHandle::new(),
            moving_window: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn drive(&self, id: &str) -> Option<&Drive> {
        self.contents.drives.iter().find(|d| d.id == id)
    }

    pub fn selected_drive(&self) -> Option<&Drive> {
        self.drive(self.selected.as_deref()?)
    }

    pub fn is_selected(&self, drive: &Drive) -> bool {
        self.selected.as_ref() == Some(&drive.id)
    }

    /// The place on the screen, if it is one.
    pub fn open_place(&self) -> Option<&Place> {
        let Screen::Place(id) = &self.screen else { return None };
        self.contents.places.iter().find(|p| p.id == *id)
    }

    /// The card case on the screen.
    pub fn open_case(&self) -> Option<&Place> {
        self.open_place().filter(|p| p.layout.is_some())
    }

    /// Shows a line at the bottom for a while, with a way to take the last edit back.
    pub fn tell(&mut self, text: impl Into<SharedString>, undo: bool, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(10)).await;
            _ = this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            });
        });
        self.notice = Some(Notice { text: text.into(), undo, _timer: timer });
        cx.notify();
    }

    pub fn visible_layer(&self) -> Layer {
        match (self.layer, self.peeking) {
            (Layer::Cards, false) | (Layer::Underneath, true) => Layer::Cards,
            _ => Layer::Underneath,
        }
    }

    pub fn select(&mut self, drive: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(true, window, cx);
        (self.adding, self.picking, self.sync.panel) = (None, None, None);
        self.selected = Some(drive.into());
        self.browse.focus(window, cx);
        cx.notify();
    }

    pub fn show(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(true, window, cx);
        (self.adding, self.picking, self.sync.panel) = (None, None, None);
        self.screen = screen;
        self.files_changed();
        self.browse.focus(window, cx);
        cx.notify();
    }

    /// Selects a drive and makes sure it is on the screen.
    pub fn reveal(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.select(id, window, cx);
        self.clear_search(window, cx);
        let Some(drive) = self.drive(id) else { return };
        let (slot, here) = (drive.slot, self.open_place().is_some_and(|p| Some(&p.id) == drive.place.as_ref()));
        if !here {
            self.screen = Screen::Drives;
        }
        if let Some(slot) = slot {
            self.layer = if slot.under > 0 { Layer::Underneath } else { Layer::Cards };
        }
        self.scroll_to(id);
    }

    pub fn scroll_to(&self, id: &str) {
        if let Some(at) = self.lines().iter().position(|line| matches!(line, Line::Drive(ix) if self.contents.drives[*ix].id == id)) {
            self.table_scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    fn show_layer(&mut self, layer: Layer, cx: &mut Context<Self>) {
        self.layer = layer;
        let on_layer = |slot: Slot| (slot.under > 0) == (layer == Layer::Underneath);
        if self.selected_drive().and_then(|d| d.slot).is_none_or(|slot| !on_layer(slot)) {
            let case = self.open_case().map(|p| p.id.clone());
            self.selected = self.contents.drives.iter().find(|d| d.place == case && !d.is_out() && d.slot.is_some_and(on_layer)).map(|d| d.id.clone());
        }
        cx.notify();
    }

    /// The card that is physically in a slot right now.
    pub fn present_in(&self, slot: Slot) -> Option<&Drive> {
        let case = &self.open_case()?.id;
        self.contents.drives.iter().find(|d| d.slot == Some(slot) && !d.is_out() && d.place.as_ref() == Some(case))
    }

    fn cancel_search(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_search(window, cx);
    }

    /// Puts words in the search field, as typing them does.
    #[cfg(test)]
    pub fn search_for(&mut self, words: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value(words.to_string(), window, cx));
        self.query = words.to_string().into();
        self.files_changed();
        cx.notify();
    }

    pub fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        self.query = "".into();
        self.files_changed();
        self.browse.focus(window, cx);
        cx.notify();
    }

    /// Moves the selection to the next row, or to the nearest card in that direction.
    fn step(&mut self, dx: i32, dy: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen == Screen::Files {
            match (dx, self.files.marked) {
                (0, _) => self.files_step(dy, cx),
                (1, Some(at)) => self.open_row(at, window, cx),
                (-1, _) => self.files_up(cx),
                _ => {}
            }
            return;
        }
        let mut next_drive = None;
        match self.open_case().map(|case| case.id.clone()) {
            None if dy != 0 => {
                let lines = self.lines();
                let drives: Vec<(usize, usize)> =
                    lines.iter().enumerate().filter_map(|(at, l)| if let Line::Drive(d) = l { Some((at, *d)) } else { None }).collect();
                let now = drives.iter().position(|(_, d)| self.is_selected(&self.contents.drives[*d]));
                let next = match now {
                    Some(now) => (now as i32 + dy).clamp(0, drives.len() as i32 - 1) as usize,
                    None => 0,
                };
                if let Some((at, drive)) = drives.get(next) {
                    self.table_scroll.scroll_to_item(*at, ScrollStrategy::Nearest);
                    next_drive = Some(self.contents.drives[*drive].id.clone());
                }
            }
            None => {}
            Some(case) => {
                let at = |s: Slot| (s.right as i32 * 2 + s.col as i32, s.row as i32 * 2 + (s.under == 2) as i32);
                let under = self.visible_layer() == Layer::Underneath;
                let cards = self.contents.drives.iter().filter(|d| !d.is_out() && d.place.as_ref() == Some(&case)).filter_map(|d| Some((&d.id, d.slot?)));
                let mut cards: Vec<_> = cards.filter(|(_, s)| (s.under > 0) == under).map(|(id, s)| (id, at(s))).collect();
                cards.sort_by_key(|(_, (x, y))| (*y, *x));
                next_drive = match cards.iter().find(|(id, _)| Some(*id) == self.selected.as_ref()) {
                    None => cards.first(),
                    Some(&(_, (x, y))) => {
                        let ahead = |(_, (cx, cy)): &&(&String, (i32, i32))| if dx != 0 { (cx - x) * dx > 0 } else { (cy - y) * dy > 0 };
                        cards.iter().filter(ahead).min_by_key(|(_, (cx, cy))| {
                            let (along, across) = if dx != 0 { ((cx - x).abs(), (cy - y).abs()) } else { ((cy - y).abs(), (cx - x).abs()) };
                            across * 3 + along
                        })
                    }
                }
                .map(|(id, _)| (*id).clone());
            }
        }
        if let Some(id) = next_drive {
            self.select(&id, window, cx);
        }
    }

    fn sidebar(&mut self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let places: Vec<_> = self.contents.places.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
        let places: Vec<_> = places
            .into_iter()
            .map(|(id, name)| {
                let drives = self.contents.drives.iter().filter(|d| d.place.as_ref() == Some(&id)).count();
                self.nav(name.into(), Some(drives), Screen::Place(id), t, cx).into_any_element()
            })
            .collect();
        let add = menu(
            "add-place",
            link("add-place-now", "Add a place", t).px(px(8.)).py(px(3.)),
            vec![
                Choice::new("Card case for 12 SD and 24 microSD", |this, window, cx| this.add_place(true, window, cx)),
                Choice::new("Drawer, shelf or box", |this, window, cx| this.add_place(false, window, cx)),
            ],
            t,
            cx,
        );
        let library = menu(
            "library",
            value_button("library-now", "Menu", "Library", t).mx(px(0.)).px(px(8.)).py(px(3.)),
            vec![
                Choice::new("Sync\u{2026}", |this, window, cx| this.open_sync(window, cx)),
                Choice::new("List files when a drive is plugged in", |this, _, cx| this.toggle_listing(cx)).ticked(self.lists_by_itself()),
                Choice::new("Add a picture pack\u{2026}", |this, window, cx| this.choose_pack(window, cx)).apart(),
                Choice::new("Import\u{2026}", |this, window, cx| this.choose_import(window, cx)),
                Choice::new("Export everything\u{2026}", |this, window, cx| this.export(false, window, cx)),
                Choice::new("Export a spreadsheet\u{2026}", |this, window, cx| this.export(true, window, cx)),
                Choice::new("Look for updates", |this, _, cx| this.look_for_update(true, cx)).apart(),
                Choice::new("About Catalogr", |this, window, cx| this.about(window, cx)),
            ],
            t,
            cx,
        );
        column()
            .w(px(192.))
            .h_full()
            .flex_none()
            .bg(t.side)
            .border_r_1()
            .border_color(t.line)
            .px(px(10.))
            .pb(px(10.))
            .child(self.window_handle(cx).h(px(46.)).flex_none())
            .child(self.nav("Drives".into(), Some(self.contents.drives.len()), Screen::Drives, t, cx))
            .child(self.nav("Files".into(), None, Screen::Files, t, cx))
            .child(div().px(px(8.)).pt(px(16.)).pb(px(4.)).text_size(px(12.)).text_color(t.dim).child("Kept in"))
            .child(column().id("places").min_h(px(0.)).overflow_y_scroll().children(places))
            .child(row().child(add))
            .children(self.render_plugged(t, cx))
            .child(div().flex_1())
            .children(self.render_sync_trouble(t, cx))
            .children(self.render_update(t, cx).map(|update| row().child(update)))
            .child(row().child(library))
    }

    fn nav(&self, name: SharedString, count: Option<usize>, screen: Screen, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = screen == self.screen;
        let ring = t.accent;
        let id = match &screen {
            Screen::Place(id) => named("place", id),
            Screen::Drives => "drives".into(),
            Screen::Files => "files".into(),
        };
        gpui_kit::base::Button::new(id)
            .flex()
            .justify_between()
            .items_center()
            .px(px(8.))
            .py(px(3.))
            .line_height(px(18.))
            .rounded(px(6.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(move |s| s.border_color(ring))
            .when(on, |el| el.bg(t.selection))
            .selected(on)
            .aria_selected(on)
            .accessibility_label(count.map_or(name.to_string(), |count| format!("{name}, {count}")))
            .on_click(cx.listener(move |this, _, window, cx| {
                // Chosen again, it goes back to the drives.
                if screen == Screen::Files && this.screen == Screen::Files {
                    this.files.open = None;
                }
                this.show(screen.clone(), window, cx);
            }))
            .child(ellipsis(name))
            .children(count.map(|count| div().text_size(px(12.)).text_color(t.dim).child(count.to_string())))
    }

    /// An empty area that moves the window, as a title bar does.
    fn window_handle(&self, cx: &mut Context<Self>) -> gpui_kit::Stateful<gpui_kit::Div> {
        div()
            .id("window-handle")
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.moving_window = true))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.moving_window = false))
            .on_mouse_move(cx.listener(|this, _, window, _| {
                if std::mem::take(&mut this.moving_window) {
                    window.start_window_move();
                }
            }))
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
    }

    fn toolbar(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let files = self.screen == Screen::Files;
        let title: AnyElement = match self.open_place().map(|p| (p.id.clone(), p.name.clone())) {
            Some((id, name)) => self.place_title(id, name, t, cx),
            None if files => self.files_title(t, cx),
            None => heading("Drives").text_size(px(15.)).into_any_element(),
        };
        let adding = if self.open_case().is_none() {
            self.selected_drive().map_or(Kind::HardDrive, |d| d.kind)
        } else if self.visible_layer() == Layer::Underneath {
            Kind::MicroSd
        } else {
            Kind::Sd
        };
        let searching = self.search.read(cx).focus_handle(cx).is_focused(window);
        row()
            .h(TOOLBAR)
            .flex_none()
            .gap(px(10.))
            .px(px(16.))
            .child(row().min_w(px(0.)).child(title))
            .child(self.window_handle(cx).flex_1().h_full())
            .when(self.open_case().is_some(), |el| {
                let now = self.visible_layer();
                let part = |label: &'static str, layer: Layer| {
                    gpui_kit::base::Button::new(label)
                        .px(px(11.))
                        .py(px(3.))
                        .line_height(px(18.))
                        .when(now == layer, |el| el.bg(t.selection))
                        .selected(now == layer)
                        .aria_toggled(if now == layer { Toggled::True } else { Toggled::False })
                        .accessibility_label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.show_layer(layer, cx);
                            this.browse.focus(window, cx);
                        }))
                        .child(label)
                };
                el.child(
                    row()
                        .flex_none()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(t.button_line)
                        .bg(t.button)
                        .overflow_hidden()
                        .child(part("Cards", Layer::Cards))
                        .child(part("Underneath", Layer::Underneath)),
                )
            })
            .child(
                div()
                    .key_context("Search")
                    .on_action(cx.listener(Self::cancel_search))
                    .w(px(176.))
                    .min_w(px(96.))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if searching { t.accent } else { t.button_line })
                    .bg(t.field)
                    .child(Input::new(&self.search)),
            )
            .when(!files, |el| el.child(button("add", "Add", t).on_click(cx.listener(move |this, _, window, cx| this.start_adding(adding, None, window, cx)))))
    }

    /// The name of a place, with what can be done to it.
    fn place_title(&mut self, id: String, name: String, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let target = Target::Place(id.clone());
        if let Some(editing) = self.editing.as_ref().filter(|e| e.target == target) {
            return div().w(px(160.)).child(self.field_box(&editing.input, t, cx)).into_any_element();
        }
        menu(
            "place-title",
            value_button("place-title-now", "Place", name, t).text_size(px(15.)).font_weight(gpui_kit::FontWeight::SEMIBOLD),
            vec![
                Choice::new("Rename", move |this, window, cx| this.edit(target.clone(), window, cx)),
                Choice::new("Delete this place", move |this, _, cx| this.delete_place(&id, cx)),
            ],
            t,
            cx,
        )
        .into_any_element()
    }

    /// The text field that takes the place of a value while it is edited.
    pub fn field_box(&self, input: &Entity<InputState>, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .key_context("Edit")
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.stop_editing(false, window, cx)))
            .mx(px(-6.))
            .px(px(5.))
            .rounded(px(4.))
            .border_1()
            .border_color(t.accent)
            .bg(t.field)
            .text_color(t.text)
            .child(Input::new(input))
    }

    /// What is shown instead of an empty library.
    fn welcome(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        column()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .pb(px(60.))
            .child(heading("No drives yet").text_size(px(15.)))
            .child(
                div()
                    .max_w(px(300.))
                    .text_center()
                    .text_color(t.dim)
                    .child(said("welcome", "Plug in a drive or a card and it is picked up from there. You can also add drives by hand, or import a library.")),
            )
            .when(self.pack.is_empty(), |el| {
                let add = link("welcome-pictures", "Add a picture pack\u{2026}", t);
                el.child(add.on_click(cx.listener(|this, _, window, cx| this.choose_pack(window, cx))))
            })
            .child(
                row()
                    .gap(px(8.))
                    .child(primary("first", "Add a drive", t).on_click(cx.listener(|this, _, window, cx| this.start_adding(Kind::HardDrive, None, window, cx))))
                    .child(button("import", "Import\u{2026}", t).on_click(cx.listener(|this, _, window, cx| this.choose_import(window, cx)))),
            )
            .into_any_element()
    }

    fn notice(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let notice = self.notice.as_ref()?;
        let line = row()
            .id("notice")
            .role(Role::Status)
            .aria_label(notice.text.clone())
            .flex_none()
            .items_start()
            .gap(px(12.))
            .px(px(16.))
            .py(px(8.))
            .border_t_1()
            .border_color(t.line)
            .child(div().min_w(px(0.)).child(notice.text.clone()))
            .when(notice.undo, |el| el.child(link("undo", "Undo", t).on_click(cx.listener(|this, _, _, cx| this.step_back(true, cx)))));
        Some(line.into_any_element())
    }
}

impl Render for Catalogr {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::of(appearance(window));
        let content = match &self.screen {
            Screen::Files => self.render_files(&t, cx),
            Screen::Drives if self.contents.drives.is_empty() => self.welcome(&t, cx),
            _ if self.open_case().is_some() => self.render_case(&t, window, cx),
            _ => self.render_table(&t, cx),
        };
        let elsewhere = if self.screen == Screen::Files { "Files" } else { "Drives" };
        let label: SharedString = self.open_place().map_or(elsewhere.into(), |p| p.name.clone().into());
        let notice = self.notice(&t, cx);
        row()
            .items_stretch()
            .size_full()
            .bg(t.bg)
            .text_color(t.text)
            .text_size(px(13.))
            .line_height(px(18.))
            .font(gpui_kit::Font { features: FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])), ..gpui_kit::font(system_font()) })
            .key_context("Catalogr")
            .on_action(cx.listener(|this, _: &Find, window, cx| this.search.update(cx, |search, cx| search.focus(window, cx))))
            .on_action(cx.listener(|this, _: &OpenDrives, window, cx| this.show(Screen::Drives, window, cx)))
            .on_action(cx.listener(|this, _: &OpenCase, window, cx| {
                if let Some(place) = this.contents.places.iter().find(|p| p.layout.is_some()).or(this.contents.places.first()) {
                    this.show(Screen::Place(place.id.clone()), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenFiles, window, cx| this.show(Screen::Files, window, cx)))
            .on_action(cx.listener(|this, _: &AddDrive, window, cx| {
                let kind = this.selected_drive().map_or(Kind::HardDrive, |d| d.kind);
                this.start_adding(kind, None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddPictures, window, cx| this.choose_pack(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSync, window, cx| this.open_sync(window, cx)))
            .on_action(cx.listener(|this, _: &Import, window, cx| this.choose_import(window, cx)))
            .on_action(cx.listener(|this, _: &Export, window, cx| this.export(false, window, cx)))
            .on_action(cx.listener(|this, _: &ExportSpreadsheet, window, cx| this.export(true, window, cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.step_back(true, cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.step_back(false, cx)))
            .on_action(|_: &Next, window, cx| window.focus_next(cx))
            .on_action(|_: &Previous, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|this, _: &About, window, cx| this.about(window, cx)))
            .on_action(cx.listener(|this, _: &LookForUpdates, _, cx| this.look_for_update(true, cx)))
            .child(self.sidebar(&t, cx))
            .child(
                column()
                    .flex_1()
                    .min_w(px(0.))
                    .child(self.toolbar(&t, window, cx))
                    .child(
                        column()
                            .id("content")
                            .role(Role::Group)
                            .aria_label(label)
                            .flex_1()
                            .min_h(px(0.))
                            .track_focus(&self.browse)
                            .key_context("Browse")
                            .on_action(cx.listener(|this, _: &Up, window, cx| this.step(0, -1, window, cx)))
                            .on_action(cx.listener(|this, _: &Down, window, cx| this.step(0, 1, window, cx)))
                            .on_action(cx.listener(|this, _: &Left, window, cx| this.step(-1, 0, window, cx)))
                            .on_action(cx.listener(|this, _: &Right, window, cx| this.step(1, 0, window, cx)))
                            .on_action(cx.listener(|this, _: &Rename, window, cx| {
                                // An empty slot has its own use for the key.
                                if !this.browse.is_focused(window) {
                                    cx.propagate();
                                } else if this.screen == Screen::Files {
                                    if let Some(at) = this.files.marked {
                                        this.open_row(at, window, cx);
                                    }
                                } else if let Some(drive) = this.selected.clone() {
                                    this.edit(Target::Drive(drive, Field::Name), window, cx);
                                }
                            }))
                            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                                // A drive isn't deleted from among its files.
                                if this.screen == Screen::Files {
                                    this.files_up(cx);
                                } else if let Some(drive) = this.selected.clone() {
                                    this.delete_drive(&drive, cx);
                                }
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "space" && this.browse.is_focused(window) && !this.peeking && this.open_case().is_some() {
                                    this.peeking = true;
                                    cx.notify();
                                }
                            }))
                            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                                if event.keystroke.key == "space" && this.peeking {
                                    this.peeking = false;
                                    cx.notify();
                                }
                            }))
                            .child(content),
                    )
                    .children(notice),
            )
            .child(self.render_details(&t, window, cx))
    }
}

/// The system's appearance. CATALOGR_THEME overrides it in debug builds, for screenshots.
fn appearance(window: &Window) -> WindowAppearance {
    match std::env::var("CATALOGR_THEME").as_deref() {
        Ok("light") if cfg!(debug_assertions) => WindowAppearance::Light,
        Ok("dark") if cfg!(debug_assertions) => WindowAppearance::Dark,
        _ => window.appearance(),
    }
}

fn system_font() -> &'static str {
    if cfg!(windows) { "Segoe UI" } else { ".SystemUIFont" }
}
