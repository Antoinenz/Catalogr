//! The window: sidebar, toolbar, and what is selected.
use gpui_kit::base::VirtualListScrollHandle;
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, Focusable, FontFeatures, KeyDownEvent, KeyUpEvent, MouseButton, PromptLevel, Role, ScrollStrategy, SharedString,
    Subscription, Toggled, Window, WindowAppearance, WindowControlArea, div, px,
};

use crate::library::{CASE, DRAWER, Drive, Kind, Slot};
use crate::parts::{TOOLBAR, button, column, heading, row};
use crate::table::Line;
use crate::theme::Theme;

gpui_kit::actions!(catalogr, [Quit, About, Find, OpenDrives, OpenCase, Undo, Cancel, Up, Down, Left, Right, Rename]);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Drives,
    Case,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Cards,
    Underneath,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Name,
    What,
}

pub struct Editing {
    pub drive: usize,
    pub field: Field,
    pub input: Entity<InputState>,
    _events: Subscription,
}

pub struct Catalogr {
    pub drives: Vec<Drive>,
    pub screen: Screen,
    layer: Layer,
    /// The space bar is down, which shows the other layer.
    peeking: bool,
    pub selected: Option<usize>,
    pub query: SharedString,
    search: Entity<InputState>,
    pub editing: Option<Editing>,
    pub browse: FocusHandle,
    pub table_scroll: VirtualListScrollHandle,
    undo: Vec<Vec<Drive>>,
    moving_window: bool,
    _subscriptions: Vec<Subscription>,
}

impl Catalogr {
    pub fn new(drives: Vec<Drive>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscriptions = vec![
            cx.subscribe(&search, |this, search, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = search.read(cx).value().to_string().into();
                    cx.notify();
                }
            }),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
            // A card that moves takes its focus with it. Without this the shortcuts would stop working.
            cx.on_focus_lost(window, |this, window, cx| this.browse.focus(window, cx)),
        ];
        let browse = cx.focus_handle();
        browse.focus(window, cx);
        Self {
            selected: drives.iter().position(|d| d.name == "Extreme PLUS" && d.kind == Kind::Sd),
            drives,
            screen: Screen::Case,
            layer: Layer::Cards,
            peeking: false,
            query: "".into(),
            search,
            editing: None,
            browse,
            table_scroll: VirtualListScrollHandle::new(),
            undo: vec![],
            moving_window: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn visible_layer(&self) -> Layer {
        match (self.layer, self.peeking) {
            (Layer::Cards, false) | (Layer::Underneath, true) => Layer::Cards,
            _ => Layer::Underneath,
        }
    }

    pub fn select(&mut self, drive: Option<usize>, cx: &mut Context<Self>) {
        self.selected = drive;
        self.editing = None;
        cx.notify();
    }

    fn show(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = screen;
        self.editing = None;
        self.browse.focus(window, cx);
        cx.notify();
    }

    fn show_layer(&mut self, layer: Layer, cx: &mut Context<Self>) {
        self.layer = layer;
        let on_layer = |slot: Slot| (slot.under > 0) == (layer == Layer::Underneath);
        if self.selected.and_then(|ix| self.drives[ix].slot).is_none_or(|slot| !on_layer(slot)) {
            self.selected = self.drives.iter().position(|d| d.now_in.is_none() && d.slot.is_some_and(on_layer));
        }
        cx.notify();
    }

    /// The card that is physically in a slot right now.
    pub fn present_in(&self, slot: Slot) -> Option<usize> {
        self.drives.iter().position(|d| d.slot == Some(slot) && d.now_in.is_none())
    }

    fn remember(&mut self) {
        self.undo.push(self.drives.clone());
    }

    /// Moves a card to a slot. A card that is already there takes the old place.
    pub fn move_card(&mut self, drive: usize, to: Slot, cx: &mut Context<Self>) {
        let fits = (self.drives[drive].kind == Kind::MicroSd) == (to.under > 0);
        let from = self.drives[drive].slot;
        if !fits || from == Some(to) {
            return;
        }
        self.remember();
        if let Some(there) = self.present_in(to) {
            self.drives[there].slot = from;
        }
        self.drives[drive].slot = Some(to);
        self.selected = Some(drive);
        cx.notify();
    }

    pub fn edit(&mut self, drive: usize, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let value = match field {
            Field::Name => self.drives[drive].name.clone(),
            Field::What => self.drives[drive].what.clone(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.stop_editing(true, window, cx),
            InputEvent::Blur => this.stop_editing(true, window, cx),
            _ => {}
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.editing = Some(Editing { drive, field, input, _events: events });
        cx.notify();
    }

    pub fn stop_editing(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else { return };
        let value: SharedString = editing.input.read(cx).value().trim().to_string().into();
        let drive = &self.drives[editing.drive];
        let old = if editing.field == Field::Name { &drive.name } else { &drive.what };
        // A drive needs a name. Clearing it puts the old one back.
        if save && *old != value && !(editing.field == Field::Name && value.is_empty()) {
            self.remember();
            let drive = &mut self.drives[editing.drive];
            match editing.field {
                Field::Name => drive.name = value,
                Field::What => drive.what = value,
            }
        }
        self.browse.focus(window, cx);
        cx.notify();
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(drives) = self.undo.pop() {
            self.drives = drives;
            cx.notify();
        }
    }

    fn cancel_search(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        self.query = "".into();
        self.browse.focus(window, cx);
        cx.notify();
    }

    /// Moves the selection to the next row, or to the nearest card in that direction.
    fn step(&mut self, dx: i32, dy: i32, cx: &mut Context<Self>) {
        match self.screen {
            Screen::Drives if dy != 0 => {
                let lines = self.lines();
                let drives: Vec<(usize, usize)> =
                    lines.iter().enumerate().filter_map(|(at, l)| if let Line::Drive(d) = l { Some((at, *d)) } else { None }).collect();
                let now = self.selected.and_then(|s| drives.iter().position(|(_, d)| *d == s));
                let next = match now {
                    Some(now) => (now as i32 + dy).clamp(0, drives.len() as i32 - 1) as usize,
                    None => 0,
                };
                if let Some((at, drive)) = drives.get(next) {
                    self.table_scroll.scroll_to_item(*at, ScrollStrategy::Nearest);
                    self.select(Some(*drive), cx);
                }
            }
            Screen::Drives => {}
            Screen::Case => {
                let place = |s: Slot| (s.right as i32 * 2 + s.col as i32, s.row as i32 * 2 + (s.under == 2) as i32);
                let under = self.visible_layer() == Layer::Underneath;
                let cards = self.drives.iter().enumerate().filter(|(_, d)| d.now_in.is_none()).filter_map(|(ix, d)| Some((ix, d.slot?)));
                let cards: Vec<_> = cards.filter(|(_, s)| (s.under > 0) == under).map(|(ix, s)| (ix, place(s))).collect();
                let Some(&(_, (x, y))) = cards.iter().find(|(ix, _)| Some(*ix) == self.selected) else {
                    return self.select(cards.first().map(|c| c.0), cx);
                };
                let ahead = |&&(_, (cx, cy)): &&(usize, (i32, i32))| if dx != 0 { (cx - x) * dx > 0 } else { (cy - y) * dy > 0 };
                let distance = |&(_, (cx, cy)): &(usize, (i32, i32))| {
                    let (along, across) = if dx != 0 { ((cx - x).abs(), (cy - y).abs()) } else { ((cy - y).abs(), (cx - x).abs()) };
                    across * 3 + along
                };
                if let Some(&(ix, _)) = cards.iter().filter(ahead).min_by_key(|c| distance(c)) {
                    self.select(Some(ix), cx);
                }
            }
        }
    }

    fn sidebar(&mut self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = |f: &dyn Fn(&Drive) -> bool| self.drives.iter().filter(|d| d.kind != Kind::Adapter && f(d)).count();
        let (all, case, drawer) = (count(&|_| true), count(&|d| d.slot.is_some()), count(&|d| d.slot.is_none()));
        let group = |name: &'static str| div().px(px(8.)).pt(px(16.)).pb(px(4.)).text_size(px(12.)).text_color(t.dim).child(name);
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
            .child(self.nav("Drives", all, Some(Screen::Drives), t, cx))
            .child(group("Kept in"))
            .child(self.nav(CASE, case, Some(Screen::Case), t, cx))
            .child(self.nav(DRAWER, drawer, None, t, cx))
    }

    fn nav(&self, name: &'static str, count: usize, screen: Option<Screen>, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = screen == Some(self.screen);
        let ring = t.accent;
        gpui_kit::base::Button::new(name)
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
            .accessibility_label(format!("{name}, {count}"))
            .when_some(screen, |el, screen| el.on_click(cx.listener(move |this, _, window, cx| this.show(screen, window, cx))))
            .child(name)
            .child(div().text_size(px(12.)).text_color(t.dim).child(count.to_string()))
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
        let title = if self.screen == Screen::Case { CASE } else { "Drives" };
        let searching = self.search.read(cx).focus_handle(cx).is_focused(window);
        row()
            .h(TOOLBAR)
            .flex_none()
            .gap(px(10.))
            .px(px(16.))
            .child(self.window_handle(cx).flex_1().h_full().flex().items_center().child(heading(title).text_size(px(15.))))
            .when(self.screen == Screen::Case, |el| {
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
                    .px(px(9.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if searching { t.accent } else { t.button_line })
                    .bg(t.field)
                    .child(Input::new(&self.search)),
            )
            .when(self.screen == Screen::Drives, |el| el.child(button("add", "Add drive", t)))
    }
}

impl Render for Catalogr {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::of(appearance(window));
        let content: AnyElement = match self.screen {
            Screen::Case => self.render_case(&t, window, cx),
            Screen::Drives => self.render_table(&t, cx),
        };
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
            .on_action(cx.listener(|this, _: &OpenCase, window, cx| this.show(Screen::Case, window, cx)))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(|_, _: &About, window, cx| {
                let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
                drop(window.prompt(PromptLevel::Info, "Catalogr", Some(version), &["OK"], cx));
            }))
            .child(self.sidebar(&t, cx))
            .child(
                column().flex_1().min_w(px(0.)).child(self.toolbar(&t, window, cx)).child(
                    column()
                        .id("content")
                        .role(Role::Group)
                        .aria_label(if self.screen == Screen::Case { CASE } else { "Drives" })
                        .flex_1()
                        .min_h(px(0.))
                        .track_focus(&self.browse)
                        .key_context("Browse")
                        .on_action(cx.listener(|this, _: &Up, _, cx| this.step(0, -1, cx)))
                        .on_action(cx.listener(|this, _: &Down, _, cx| this.step(0, 1, cx)))
                        .on_action(cx.listener(|this, _: &Left, _, cx| this.step(-1, 0, cx)))
                        .on_action(cx.listener(|this, _: &Right, _, cx| this.step(1, 0, cx)))
                        .on_action(cx.listener(|this, _: &Rename, window, cx| {
                            if let Some(drive) = this.selected {
                                this.edit(drive, Field::Name, window, cx);
                            }
                        }))
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                            if event.keystroke.key == "space" && !this.peeking && this.screen == Screen::Case {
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
                ),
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
