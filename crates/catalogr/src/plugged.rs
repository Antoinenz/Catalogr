//! The drives that are plugged in: noticing them, knowing them again, and starting a new one.
use std::time::Duration;

use catalogr_core::{Change, Drive, Kind, Link, Match, Plugged, Volume, find_drive, printed_size, size_text, today};
use gpui_kit::base::Button;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window, div, px};

use crate::app::Catalogr;
use crate::parts::{column, ellipsis, named};
use crate::theme::Theme;

/// How often to look for a change. Looking costs next to nothing. Reading the drives is only done
/// when something is different.
const EVERY: Duration = Duration::from_millis(1500);

/// The same drive, as long as it stays in.
fn same(a: &Plugged, b: &Plugged) -> bool {
    a.key == b.key && a.size == b.size && a.idents() == b.idents()
}

/// "stems, 271 GB free", or just the size of a drive without a volume.
pub fn space(plugged: &Plugged) -> String {
    let volumes = plugged.volumes.iter().filter(|v| v.mounted.is_some()).map(|v| match v.free {
        Some(free) if v.name.is_empty() => format!("{} free", size_text(free)),
        Some(free) => format!("{}, {} free", v.name, size_text(free)),
        None => v.name.clone(),
    });
    let volumes: Vec<_> = volumes.filter(|v| !v.is_empty()).collect();
    if volumes.is_empty() { "Not mounted".into() } else { volumes.join("; ") }
}

/// What to call a drive that isn't in the library.
pub fn reported(plugged: &Plugged) -> String {
    let size = size_text(printed_size(plugged.size));
    match plugged.connection {
        // The names are the reader's, so they would only mislead.
        Link::Reader | Link::CardSlot => format!("{size} card"),
        _ => format!("{}, {size}", plugged.product),
    }
}

const MADE_UP: &str = "made-up";

/// `CATALOGR_PLUG=stick:Ultra:61530000000` or `card:31914983424`, for trying the screens without the
/// hardware.
fn made_up() -> Option<Plugged> {
    let wanted = std::env::var("CATALOGR_PLUG").ok().filter(|_| cfg!(debug_assertions))?;
    let parts: Vec<&str> = wanted.split(':').collect();
    let volume = |name: &str| {
        // A folder to stand in for what is on it, for trying the file lists.
        let folder = std::env::var_os("CATALOGR_PLUG_FOLDER").map_or_else(|| name.into(), Into::into);
        let (ids, mounted, filesystem) = (vec!["MADE-UP".into()], Some(folder), "exFAT".into());
        vec![Volume { name: name.into(), ids, mounted, free: Some(12_000_000_000), filesystem }]
    };
    let plugged = Plugged { key: MADE_UP.into(), usb_serial: "MADEUP0001".into(), ..Default::default() };
    Some(match parts[..] {
        ["stick", product, size] => {
            Plugged { kind: Kind::Stick, product: product.into(), vendor_id: Some(0x0781), size: size.parse().ok()?, volumes: volume("PHOTOS"), ..plugged }
        }
        ["card", size] => Plugged { kind: Kind::Sd, connection: Link::Reader, size: size.parse().ok()?, volumes: volume("EOS_DIGITAL"), ..plugged },
        _ => return None,
    })
}

impl Catalogr {
    pub fn watch_for_drives(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut seen = None;
            let (mut first, mut failed) = (true, false);
            loop {
                let print = cx.background_spawn(async { catalogr_drives::fingerprint() }).await;
                if seen.as_ref() != Some(&print) {
                    // A drive takes a moment to mount after it shows up, which changes the print again.
                    let found = cx.background_spawn(async { catalogr_drives::scan() }).await;
                    seen = Some(print);
                    let open = this.update_in(cx, |this, window, cx| match found {
                        Ok(found) => {
                            // In a debug build a made-up drive can be plugged in just after the start.
                            let made_up = made_up().filter(|_| first);
                            this.plugged_now(found.clone(), !first, window, cx);
                            if let Some(made_up) = made_up {
                                this.plugged_now([found, vec![made_up]].concat(), true, window, cx);
                            }
                            first = false;
                        }
                        // Said once. It is tried again when something changes.
                        Err(error) if !failed => {
                            failed = true;
                            this.tell(format!("Can't see what is plugged in: {error:#}."), false, cx);
                        }
                        Err(_) => {}
                    });
                    if open.is_err() {
                        break;
                    }
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// Takes in what is plugged in now. With `announce`, a drive that has just appeared is brought
    /// up: its details if it is known, and the form for a new one if it isn't.
    pub fn plugged_now(&mut self, mut found: Vec<Plugged>, announce: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !found.iter().any(|p| p.key == MADE_UP) {
            found.extend(self.plugged.iter().filter(|p| p.key == MADE_UP).cloned());
        }
        let new: Vec<Plugged> = found.iter().filter(|p| !self.plugged.iter().any(|old| same(old, p))).cloned().collect();
        // One that was in already and has only now mounted.
        let mounted = |p: &Plugged| p.volumes.iter().filter_map(|v| v.mounted.clone()).collect::<Vec<_>>();
        let since = found.iter().filter(|p| self.plugged.iter().any(|old| same(old, p) && mounted(old) != mounted(p))).cloned().collect::<Vec<_>>();
        self.plugged = found;
        self.stop_listing_gone();
        for plugged in since {
            if let Match::Known(id) = find_drive(&plugged, &self.contents.drives) {
                self.list_if_wanted(&id, cx);
            }
        }
        // A form for a drive that has been pulled out again has nothing to say.
        if self.adding.as_ref().is_some_and(|a| a.from.as_ref().is_some_and(|key| !self.plugged.iter().any(|p| p.key == *key))) {
            self.adding = None;
        }
        for plugged in new {
            // Nothing is taken away from someone who is in the middle of typing.
            let busy = self.editing.is_some() || self.adding.is_some() || self.picking.is_some();
            match find_drive(&plugged, &self.contents.drives) {
                Match::Known(id) => {
                    self.remember(&id, &plugged, cx);
                    if announce && !busy {
                        self.reveal(&id, window, cx);
                        // Unless there is already something to say about it.
                        if let Some(drive) = self.drive(&id).filter(|_| self.notice.is_none()) {
                            self.tell(format!("{} is plugged in.", drive.title()), false, cx);
                        }
                    }
                }
                _ if announce && !busy => self.start_new(&plugged.key, window, cx),
                _ => {}
            }
        }
        cx.notify();
    }

    /// Writes down what a plugged-in drive reports, and what that says about it.
    pub fn remember(&mut self, id: &str, plugged: &Plugged, cx: &mut Context<Self>) {
        let Some(drive) = self.drive(id) else { return };
        let changes = catalogr_core::remember(drive, plugged, &today());
        let result = self.library.record_quietly(changes);
        self.sync_soon(cx);
        self.reload(result, cx);
        self.name_model(id, plugged, cx);
        self.list_if_wanted(id, cx);
    }

    /// Gives a drive without a model the one its own report points to, when there is no doubt.
    fn name_model(&mut self, id: &str, plugged: &Plugged, cx: &mut Context<Self>) {
        let Some(drive) = self.drive(id) else { return };
        if !drive.model.is_empty() {
            return;
        }
        let (title, bare) = (drive.title(), drive.picture.is_none());
        let Some(model) = self.pack.sure(plugged).cloned() else { return };
        let mut changes = vec![Change::drive(id, "model", model.number.clone())];
        let picture = bare.then(|| self.library.use_model_picture(&model).ok()).flatten();
        let lacking = bare && picture.is_none();
        changes.extend(picture.map(|hash| Change::drive(id, "picture", hash)));
        if self.commit(changes, cx) {
            self.tell(format!("{title} looks like a {}.", model.name), true, cx);
            if lacking {
                self.picture_later(id, &model, cx);
            }
        }
    }

    /// The drive in the library that a plugged-in one is, if that is certain.
    fn known(&self, plugged: &Plugged) -> Option<&Drive> {
        match find_drive(plugged, &self.contents.drives) {
            Match::Known(id) => self.drive(&id),
            _ => None,
        }
    }

    /// The plugged-in drive that is the one with this ID.
    pub fn plugged_as(&self, id: &str) -> Option<&Plugged> {
        self.plugged.iter().find(|p| self.known(p).is_some_and(|d| d.id == id))
    }

    pub fn render_plugged(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.plugged.is_empty() {
            return None;
        }
        let lines = self.plugged.iter().map(|plugged| {
            let known = self.known(plugged).map(|d| (d.id.clone(), d.title()));
            let (name, under) = match &known {
                Some((id, title)) => {
                    let found = self.listing.running.as_ref().filter(|r| r.drive == *id).map(|r| r.found.load(std::sync::atomic::Ordering::Relaxed));
                    let under = found.map_or_else(|| space(plugged), |found| format!("Listing files, {}\u{2026}", catalogr_core::count(found, "file")));
                    (title.clone(), under)
                }
                None => (reported(plugged), "Not in the library".into()),
            };
            let (key, ring, hover) = (plugged.key.clone(), t.accent, t.hover);
            let on = match &known {
                Some((id, _)) => self.selected.as_ref() == Some(id) && self.adding.is_none(),
                None => self.adding.as_ref().is_some_and(|a| a.from.as_ref() == Some(&plugged.key)),
            };
            Button::new(named("plugged", &plugged.key))
                .flex()
                .flex_col()
                .items_start()
                .px(px(8.))
                .py(px(3.))
                .rounded(px(6.))
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .focus_visible(move |s| s.border_color(ring))
                .hover(move |s| s.bg(hover))
                .when(on, |el| el.bg(t.selection))
                .accessibility_label(format!("Plugged in: {name}, {under}"))
                .on_click(cx.listener(move |this, _, window, cx| match &known {
                    Some((id, _)) => this.reveal(&id.clone(), window, cx),
                    None => this.start_new(&key, window, cx),
                }))
                .child(ellipsis(name).w_full())
                .child(ellipsis(under).w_full().text_size(px(11.)).line_height(px(14.)).text_color(t.dim))
        });
        let lines: Vec<_> = lines.collect();
        Some(
            column().child(div().px(px(8.)).pt(px(16.)).pb(px(4.)).text_size(px(12.)).text_color(t.dim).child("Plugged in")).children(lines).into_any_element(),
        )
    }
}
