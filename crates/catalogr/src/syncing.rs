//! Keeping this library the same as the ones on other computers: a round now and then, and the
//! panel that pairs with a server.
use std::time::Duration;

use anyhow::{Context as _, Result};
use catalogr_core::{Library, now_stamp, stamp_text};
use catalogr_sync::{Device, Server, apply, computer_name, forget, prepare};
use gpui_kit::base::Button;
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, AsyncApp, ClipboardItem, Context, Entity, Focusable, SharedString, Subscription, Task, WeakEntity, Window, div, px};

use crate::app::{Cancel, Catalogr};
use crate::parts::{button, column, heading, line, link, named, primary, row, said};
use crate::pictures::Pictures;
use crate::theme::Theme;

/// How soon after an edit it is sent, so that a few in a row go together.
const SOON: Duration = Duration::from_secs(2);
const EVERY: Duration = Duration::from_secs(5 * 60);
/// The day and time of the last round that worked.
const LAST: &str = "sync.last";

#[derive(Default)]
pub struct Syncing {
    pub server: Option<Server>,
    pub panel: Option<Panel>,
    running: bool,
    /// Something changed while a round was under way.
    again: bool,
    /// Why the last round didn't work.
    pub problem: Option<SharedString>,
    soon: Option<Task<()>>,
}

impl Syncing {
    pub fn of(library: &Library) -> Self {
        Self { server: Server::of(library).ok().flatten(), ..Default::default() }
    }
}

pub struct Panel {
    address: Entity<InputState>,
    code: Entity<InputState>,
    /// Pairing is under way.
    pairing: bool,
    problem: Option<SharedString>,
    /// The paired computers, once the server has said.
    devices: Option<Vec<Device>>,
    /// A code for pairing another computer.
    given: Option<String>,
    _events: [Subscription; 2],
}

impl Catalogr {
    /// Syncs now, and then every few minutes for as long as the window is open.
    pub fn start_syncing(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while this.update(cx, |this, cx| this.sync_now(cx)).is_ok() {
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// Called after every change. Does nothing without a server.
    pub fn sync_soon(&mut self, cx: &mut Context<Self>) {
        if self.sync.server.is_none() {
            return;
        }
        // A newer task replaces the one that was waiting.
        self.sync.soon = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SOON).await;
            _ = this.update(cx, |this, cx| this.sync_now(cx));
        }));
    }

    pub fn sync_now(&mut self, cx: &mut Context<Self>) {
        let Some(server) = self.sync.server.clone() else { return };
        if self.sync.running {
            self.sync.again = true;
            return;
        }
        (self.sync.running, self.sync.again) = (true, false);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = round_trips(&this, &server, cx).await;
            _ = this.update(cx, |this, cx| {
                this.sync.running = false;
                // Somebody may have stopped syncing in the meantime.
                if this.sync.server.as_ref() != Some(&server) {
                    return;
                }
                let done = done.and_then(|()| this.library.set_setting(LAST, Some(&now_stamp())));
                this.sync.problem = done.err().map(|error| format!("{error:#}").into());
                if this.sync.again {
                    this.sync_soon(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn last_synced(&self) -> Option<String> {
        self.library.setting(LAST).ok().flatten().map(|stamp| stamp_text(&stamp))
    }

    pub fn open_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(true, window, cx);
        (self.adding, self.picking) = (None, None);
        let mut field = |placeholder: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let (address, code) = (field("name.ts.net:8446"), field("ABCD-EFGH"));
        let events = [&address, &code].map(|input| {
            cx.subscribe_in(input, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.pair(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
        });
        if self.sync.server.is_none() {
            address.update(cx, |input, cx| input.focus(window, cx));
        }
        self.sync.panel = Some(Panel { address, code, pairing: false, problem: None, devices: None, given: None, _events: events });
        self.ask_devices(cx);
        cx.notify();
    }

    pub fn close_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync.panel = None;
        self.browse.focus(window, cx);
        cx.notify();
    }

    fn pair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.sync.panel else { return };
        if panel.pairing || self.sync.server.is_some() {
            return;
        }
        let (address, code) = (panel.address.read(cx).value().to_string(), panel.code.read(cx).value().to_string());
        if address.trim().is_empty() || code.trim().is_empty() {
            panel.problem = Some("Type the server's address and a code.".into());
            cx.notify();
            return;
        }
        (panel.pairing, panel.problem) = (true, None);
        cx.notify();
        let paired = cx.background_spawn(async move { Server::pair(&address, &code, &computer_name()) });
        cx.spawn_in(window, async move |this, cx| {
            let paired = paired.await;
            _ = this.update_in(cx, |this, _, cx| {
                let kept = paired.and_then(|server| server.keep(&this.library).map(|()| server));
                match kept {
                    Ok(server) => {
                        this.sync.server = Some(server);
                        this.sync.problem = None;
                        this.sync_now(cx);
                        this.ask_devices(cx);
                    }
                    Err(error) => {
                        if let Some(panel) = &mut this.sync.panel {
                            panel.problem = Some(format!("Can't pair: {error:#}.").into());
                        }
                    }
                }
                if let Some(panel) = &mut this.sync.panel {
                    panel.pairing = false;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks the server for something and puts the answer in the panel.
    fn ask<T: Send + 'static>(
        &mut self,
        question: impl FnOnce(Server) -> Result<T> + Send + 'static,
        answer: impl FnOnce(&mut Panel, T) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(server) = self.sync.server.clone() else { return };
        let asked = cx.background_spawn(async move { question(server) });
        cx.spawn(async move |this, cx| {
            let answered = asked.await;
            _ = this.update(cx, |this, cx| {
                let Some(panel) = &mut this.sync.panel else { return };
                match answered {
                    Ok(value) => answer(panel, value),
                    Err(error) => panel.problem = Some(format!("{error:#}.").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ask_devices(&mut self, cx: &mut Context<Self>) {
        self.ask(|server| server.devices(), |panel, devices| panel.devices = Some(devices), cx);
    }

    fn remove_computer(&mut self, id: String, cx: &mut Context<Self>) {
        self.ask(
            move |server| {
                server.remove(&id)?;
                server.devices()
            },
            |panel, devices| panel.devices = Some(devices),
            cx,
        );
    }

    fn stop_syncing(&mut self, cx: &mut Context<Self>) {
        let Some(server) = self.sync.server.take() else { return };
        // The server is told if it can be, so this computer doesn't stay on its list.
        cx.background_spawn(async move { server.remove("this") }).detach();
        let forgotten = forget(&self.library).and_then(|()| self.library.set_setting(LAST, None));
        if let Err(error) = forgotten {
            self.tell(format!("Not saved: {error:#}."), false, cx);
        }
        (self.sync.problem, self.sync.soon) = (None, None);
        if let Some(panel) = &mut self.sync.panel {
            (panel.devices, panel.given, panel.problem) = (None, None, None);
        }
        self.tell("This computer no longer syncs. Its library stays as it is.", false, cx);
    }

    /// Said at the bottom of the sidebar, and only when something is wrong.
    pub fn render_sync_trouble(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.sync.server.as_ref()?;
        self.sync.problem.as_ref()?;
        let text = match self.last_synced() {
            Some(last) => format!("Not synced since {last}"),
            None => "Not synced yet".into(),
        };
        let (ring, hover) = (t.accent, t.hover);
        let button = Button::new("sync-trouble")
            .px(px(8.))
            .py(px(3.))
            .rounded(px(6.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(move |s| s.border_color(ring))
            .hover(move |s| s.bg(hover))
            .text_color(t.warn)
            .text_size(px(12.))
            .accessibility_label(text.clone())
            .on_click(cx.listener(|this, _, window, cx| this.open_sync(window, cx)))
            .child(text);
        Some(row().child(button).into_any_element())
    }

    pub fn render_sync(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(panel) = &self.sync.panel else { return div().into_any_element() };
        let title = heading("Sync").text_size(px(15.));
        let problem = |text: &SharedString| div().text_color(t.warn).child(said("sync problem", text.clone()));
        let body = column().key_context("Adding").on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_sync(window, cx))).gap(px(10.)).child(title);

        let Some(server) = &self.sync.server else {
            let field = |label: &'static str, input: &Entity<InputState>| {
                let focused = input.read(cx).focus_handle(cx).is_focused(window);
                let around = div().px(px(7.)).py(px(3.)).rounded(px(5.)).border_1().border_color(if focused { t.accent } else { t.button_line }).bg(t.field);
                column().gap(px(3.)).child(div().text_color(t.dim).child(said(label, label))).child(around.child(Input::new(input)))
            };
            let about = "Keeps this library the same on all your computers, through a server of your own.";
            let how = "For a code, run catalogr-server pair on the server, or choose Pair another computer on one that is paired.";
            let pairing = panel.pairing;
            return body
                .child(div().text_color(t.dim).child(said("about sync", about)))
                .child(field("Server", &panel.address))
                .child(field("Code", &panel.code))
                .children(panel.problem.as_ref().map(problem))
                .child(
                    row()
                        .gap(px(8.))
                        .child(primary("pair", "Pair", t).on_click(cx.listener(|this, _, window, cx| this.pair(window, cx))))
                        .child(button("close-sync", "Cancel", t).on_click(cx.listener(|this, _, window, cx| this.close_sync(window, cx))))
                        .when(pairing, |el| el.child(div().text_color(t.dim).child(said("pairing", "Pairing\u{2026}")))),
                )
                .child(div().text_color(t.dim).text_size(px(12.)).child(said("how", how)))
                .into_any_element();
        };

        let fact = |label: &'static str, value: String| {
            row()
                .items_start()
                .gap(px(10.))
                .child(div().w(px(76.)).flex_none().text_color(t.dim).child(said(label, label)))
                .child(div().flex_1().min_w(px(0.)).child(said(named("fact", label), value)))
        };
        let shown = server.url.strip_prefix("https://").unwrap_or(&server.url).to_string();
        let last = if self.sync.running { "Syncing\u{2026}".into() } else { self.last_synced().unwrap_or_else(|| "Not yet".into()) };
        let computers = panel.devices.iter().flatten().map(|device| {
            let day = catalogr_core::date_text(&device.seen);
            let day = if day == "Today" { "today".into() } else { day };
            let seen = if device.this { "This computer".into() } else { format!("Last synced {day}") };
            let id = device.id.clone();
            row()
                .items_start()
                .gap(px(8.))
                .child(
                    column()
                        .flex_1()
                        .min_w(px(0.))
                        .child(said(named("computer", &device.id), device.name.clone()))
                        .child(div().text_color(t.dim).text_size(px(12.)).child(said(named("seen", &device.id), seen))),
                )
                .when(!device.this, |el| {
                    let label = format!("Stop {} syncing", device.name);
                    el.child(
                        link(named("remove-computer", &device.id), "Remove", t)
                            .accessibility_label(label)
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_computer(id.clone(), cx))),
                    )
                })
        });
        let computers: Vec<_> = computers.collect();
        let another = match &panel.given {
            None => row()
                .child(link("pair-another", "Pair another computer", t).on_click(cx.listener(|this, _, _, cx| {
                    this.ask(|server| server.code(), |panel, code| panel.given = Some(code.code), cx);
                })))
                .into_any_element(),
            Some(code) => {
                let copy = code.clone();
                column()
                    .gap(px(2.))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(div().text_size(px(20.)).line_height(px(26.)).child(said("code", code.clone())))
                            .child(link("copy-code", "Copy", t).on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone())))),
                    )
                    .child(div().text_color(t.dim).child(said("code help", "Type this on the other computer within 10 minutes.")))
                    .into_any_element()
            }
        };
        body.child(fact("Server", shown))
            .child(fact("Last synced", last))
            .children(self.sync.problem.as_ref().map(|p| problem(&format!("{p}.").into())))
            .children(panel.problem.as_ref().map(problem))
            .child(
                row()
                    .gap(px(8.))
                    .child(button("sync-now", "Sync now", t).on_click(cx.listener(|this, _, _, cx| this.sync_now(cx))))
                    .child(button("close-sync", "Done", t).on_click(cx.listener(|this, _, window, cx| this.close_sync(window, cx)))),
            )
            .child(line(t))
            .child(heading("Computers"))
            .children(computers)
            .child(another)
            .child(line(t))
            .child(row().child(link("stop-syncing", "Stop syncing this computer", t).on_click(cx.listener(|this, _, _, cx| this.stop_syncing(cx)))))
            .into_any_element()
    }
}

/// Rounds until both sides have everything, and then the pictures and file lists.
async fn round_trips(this: &WeakEntity<Catalogr>, server: &Server, cx: &mut AsyncApp) -> Result<()> {
    let closed = "the window closed";
    // Far more than a library of drives needs, and no chance of going round for ever.
    for _ in 0..1000 {
        let round = this.update(cx, |this, _| prepare(&this.library)).ok().context(closed)??;
        let asking = server.clone();
        let (round, answer) = cx
            .background_spawn(async move {
                let answer = asking.sync(&round.request);
                (round, answer)
            })
            .await;
        let answer = answer?;
        let applied = this.update(cx, |this, cx| -> Result<_> {
            // Nothing from a server this library has since left.
            if this.sync.server.as_ref() != Some(server) {
                return Ok(Default::default());
            }
            let applied = apply(&mut this.library, round, answer)?;
            if applied.changed {
                this.reload(Ok(()), cx);
            }
            Ok(applied)
        });
        if !applied.ok().context(closed)??.more {
            break;
        }
    }
    let files = this.update(cx, |this, _| {
        let library = &this.library;
        anyhow::Ok([(library.folder().join("pictures"), library.picture_hashes()?), (library.lists_folder(), library.list_hashes()?)])
    });
    let [(pictures, picture_hashes), (lists, list_hashes)] = files.ok().context(closed)??;
    let asking = server.clone();
    let (came_pictures, came_lists) = cx
        .background_spawn(async move { anyhow::Ok((asking.exchange_files(&pictures, &picture_hashes)?, asking.exchange_files(&lists, &list_hashes)?)) })
        .await?;
    if came_pictures + came_lists > 0 {
        _ = this.update(cx, |this, cx| {
            cx.global_mut::<Pictures>().look_again();
            this.files.rows = None;
            cx.notify();
        });
    }
    Ok(())
}
