//! Models: getting and adding picture packs, and choosing which model a drive is from its pictures.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use catalogr_core::{Change, Kind, Library, Model, Pack, size_text};
use gpui_kit::base::Button;
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Focusable, ObjectFit, PathPromptOptions, Subscription, Window, div, img, px};

use crate::app::{Cancel, Catalogr};
use crate::parts::{button, column, heading, link, named, row, said, texture_height};
use crate::pictures::{self, Pictures, picture};
use crate::theme::Theme;

/// Enough to look through. Typing narrows it down.
const SHOWN: usize = 40;

pub struct Picking {
    drive: String,
    pub search: Entity<InputState>,
    _events: Subscription,
}

/// How often to ask whether there is a newer list of models.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How long before a picture that didn't come is asked for again.
const AGAIN: Duration = Duration::from_secs(60);

/// The web server pictures come from. Releases are built with one. Other builds ask nowhere,
/// unless the variable says where when they start.
fn source() -> Option<String> {
    let set = std::env::var("CATALOGR_PICTURES_URL").ok().or(option_env!("CATALOGR_PICTURES_URL").map(Into::into));
    set.filter(|url| !url.trim().is_empty())
}

/// A name without what every product of its sort is called, which would not fit under a picture.
fn short_name(name: &str) -> String {
    // The maker is on the picture, and offered above them all.
    const COMMON: [&str; 17] = [
        "sandisk",
        "samsung",
        "lexar",
        "transcend",
        "sd",
        "sdhc",
        "sdxc",
        "microsd",
        "microsdhc",
        "microsdxc",
        "card",
        "memory",
        "flash",
        "drive",
        "usb",
        "uhs-i",
        "and",
    ];
    let words = name.split_whitespace().filter(|word| !COMMON.contains(&word.to_lowercase().as_str()));
    words.collect::<Vec<_>>().join(" ")
}

impl Catalogr {
    /// Gets the list of models, and newer ones as they come, for as long as the window is open.
    pub fn start_getting_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(url) = source() else { return };
        cx.spawn(async move |this, cx| {
            while this.update(cx, |this, cx| this.get_pictures(url.clone(), cx)).is_ok() {
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    fn get_pictures(&mut self, url: String, cx: &mut Context<Self>) {
        // Somebody's own pack is left alone, so there is nothing to ask for.
        if !self.pack.is_empty() && !self.pack.downloaded {
            return;
        }
        let library = self.library.folder().to_path_buf();
        let got = cx.background_spawn({
            let library = library.clone();
            async move { catalogr_sync::download_pack(&url, &library) }
        });
        cx.spawn(async move |this, cx| {
            let got = got.await;
            _ = this.update(cx, |this, cx| match got {
                Ok(true) => {
                    this.pack = Pack::open(&library);
                    cx.notify();
                }
                Ok(false) => {}
                // It tries again later. There is only something to say if there are none at all.
                Err(error) if this.pack.is_empty() => this.tell(format!("No pictures yet: {error:#}."), false, cx),
                Err(error) => eprintln!("Catalogr: no newer pictures: {error:#}"),
            });
        })
        .detach();
    }

    /// Fetches the pictures of a downloaded list that are about to be shown and aren't here. Each
    /// is kept, so it comes only once.
    pub fn want_pictures(&mut self, hashes: Vec<String>, cx: &mut Context<Self>) {
        let Some(url) = source().filter(|_| self.pack.downloaded) else { return };
        let (library, now) = (self.library.folder().to_path_buf(), Instant::now());
        let missing: Vec<String> = hashes
            .into_iter()
            .filter(|hash| self.pictures_asked.get(hash).is_none_or(|at| now - *at > AGAIN))
            .filter(|hash| Pack::picture_path(&library, hash).is_some_and(|path| !path.exists()))
            .collect();
        if missing.is_empty() {
            return;
        }
        self.pictures_asked.extend(missing.iter().map(|hash| (hash.clone(), now)));
        cx.spawn(async move |this, cx| {
            // A few at a time, so that the first show while the rest are on their way.
            for some in missing.chunks(6) {
                let (url, library, some) = (url.clone(), library.clone(), some.to_vec());
                let got = cx.background_spawn(async move { catalogr_sync::download_pictures(&url, &library, &some) }).await;
                let shown = this.update(cx, |_, cx| {
                    cx.global_mut::<Pictures>().look_again();
                    cx.notify();
                });
                if let Err(error) = &got {
                    eprintln!("Catalogr: a picture didn't come: {error:#}");
                }
                if got.is_err() || shown.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Gives a drive its model's picture once it has been fetched, unless the drive's model or
    /// picture has been changed by then.
    pub fn picture_later(&mut self, id: &str, model: &Model, cx: &mut Context<Self>) {
        let Some(url) = source().filter(|_| self.pack.downloaded) else {
            return self.tell("The model's picture can't be used.", false, cx);
        };
        let Some(was) = self.drive(id).map(|drive| drive.picture.clone()) else { return };
        let (id, model, library) = (id.to_string(), model.clone(), self.library.folder().to_path_buf());
        let got = cx.background_spawn({
            let hashes = vec![model.picture.clone()];
            async move { catalogr_sync::download_pictures(&url, &library, &hashes) }
        });
        cx.spawn(async move |this, cx| {
            let got = got.await;
            _ = this.update(cx, |this, cx| {
                if !this.drive(&id).is_some_and(|drive| drive.model == model.number && drive.picture == was) {
                    return;
                }
                match got.and_then(|()| this.library.use_model_picture(&model)) {
                    Ok(hash) => {
                        cx.global_mut::<Pictures>().look_again();
                        this.commit(vec![Change::drive(&id, "picture", hash)], cx);
                    }
                    Err(error) => this.tell(format!("The model's picture can't be fetched: {error:#}."), false, cx),
                }
            });
        })
        .detach();
    }

    pub fn choose_pack(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Add pictures".into()) };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await
                && let Some(folder) = paths.into_iter().next()
            {
                _ = this.update(cx, |this, cx| this.add_pack(folder, cx));
            }
        })
        .detach();
    }

    pub fn add_pack(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let library = self.library.folder().to_path_buf();
        self.tell("Adding pictures. This takes a minute or so.", false, cx);
        let done = cx.background_spawn({
            let library = library.clone();
            async move { Library::add_pack(&folder, &library, pictures::prepare_product) }
        });
        cx.spawn(async move |this, cx| {
            let done = done.await;
            _ = this.update(cx, |this, cx| match done {
                Ok(done) => {
                    this.pack = catalogr_core::Pack::open(&library);
                    this.tell(format!("Added pictures for {} models.", done.models), false, cx);
                }
                Err(error) => this.tell(format!("No pictures were added: {error:#}."), false, cx),
            });
        })
        .detach();
    }

    /// Sets a drive's model, with the model's picture in place of whatever it had.
    pub fn set_model(&mut self, id: &str, model: &Model, cx: &mut Context<Self>) {
        let mut changes = vec![Change::drive(id, "model", model.number.clone())];
        let picture = self.library.use_model_picture(model).ok();
        let lacking = picture.is_none();
        changes.extend(picture.map(|hash| Change::drive(id, "picture", hash)));
        if self.commit(changes, cx) && lacking {
            self.picture_later(id, model, cx);
        }
    }

    /// After a model number is typed in: its picture, if the drive has none.
    pub fn picture_from_model(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(drive) = self.drive(id) else { return };
        if drive.picture.is_none()
            && let Some(model) = self.pack.find(&drive.model).cloned()
        {
            self.set_model(id, &model, cx);
        }
    }

    pub fn pick_model(&mut self, drive: String, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(true, window, cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Name or model number"));
        let events = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        search.update(cx, |search, cx| search.focus(window, cx));
        self.picking = Some(Picking { drive, search, _events: events });
        cx.notify();
    }

    fn stop_picking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picking = None;
        self.browse.focus(window, cx);
        cx.notify();
    }

    pub fn render_picking(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(picking) = &self.picking else { return div().into_any_element() };
        let (id, input) = (picking.drive.clone(), picking.search.clone());
        let search = input.clone();
        let Some(drive) = self.drive(&id) else { return div().into_any_element() };
        let (title, kind, size) = (drive.title(), drive.kind, drive.size);
        let query = input.read(cx).value().to_string();
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        let guesses = self.plugged_as(&id).map(|p| self.pack.guess(p).iter().map(|m| m.number.clone()).collect()).unwrap_or_default();
        let tiles = self.model_tiles(search, &query, kind, size, guesses, t, window, cx, move |this, model, window, cx| {
            this.set_model(&id, model, cx);
            this.stop_picking(window, cx);
        });
        column()
            .id("picking")
            .key_context("Adding")
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.stop_picking(window, cx)))
            .gap(px(8.))
            .child(heading("Which model is it?").text_size(px(15.)))
            .child(div().text_color(t.dim).child(said("for", format!("For {title}"))))
            .child(
                div()
                    .px(px(7.))
                    .py(px(3.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if focused { t.accent } else { t.button_line })
                    .bg(t.field)
                    .child(Input::new(&input)),
            )
            .child(tiles)
            .child(row().child(button("pick-not", "Cancel", t).on_click(cx.listener(|this, _, window, cx| this.stop_picking(window, cx)))))
            .into_any_element()
    }

    /// Pictures of the models that match, one for each way they look.
    #[allow(clippy::too_many_arguments)]
    pub fn model_tiles(
        &mut self,
        // Where the query is typed, so that a maker's name can be put there.
        input: Entity<InputState>,
        query: &str,
        kind: Kind,
        size: Option<u64>,
        // Model numbers to put at the front.
        first: Vec<String>,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
        pick: impl Fn(&mut Catalogr, &Model, &mut Window, &mut Context<Catalogr>) + Clone + 'static,
    ) -> AnyElement {
        let mut found: Vec<Model> = self.pack.search(query, kind, size).into_iter().cloned().collect();
        // A card reader can't tell the two sizes of card apart, so both are offered, one after the other.
        if (query.trim().is_empty() || Pack::is_maker(query)) && kind.is_card() {
            let other = if kind == Kind::Sd { Kind::MicroSd } else { Kind::Sd };
            found.extend(self.pack.search(query, other, size).into_iter().cloned());
        }
        found.sort_by_key(|model| !first.contains(&model.number));
        let mut pictures = std::collections::HashSet::new();
        found.retain(|model| pictures.insert(model.picture.clone()));
        let more = found.len().saturating_sub(SHOWN);
        found.truncate(SHOWN);
        self.want_pictures(found.iter().map(|model| model.picture.clone()).collect(), cx);
        // With more than one maker to choose among, their names are offered above the pictures.
        let makers = self.pack.makers(kind, size);
        let makers = (makers.len() > 1 && (query.trim().is_empty() || Pack::is_maker(query))).then(|| {
            let buttons = makers.into_iter().map(|maker| {
                let on = query.trim().eq_ignore_ascii_case(maker);
                let input = input.clone();
                link(named("maker", maker), maker, t).selected(on).when(on, |el| el.underline()).on_click(cx.listener(move |_, _, window, cx| {
                    input.update(cx, |input, cx| input.set_value(if on { "" } else { maker }, window, cx));
                    cx.notify();
                }))
            });
            row().flex_wrap().gap(px(10.)).children(buttons.collect::<Vec<_>>())
        });
        if found.is_empty() {
            return column()
                .gap(px(4.))
                .children(makers)
                .child(div().text_color(t.dim).child(said("no models", "No model matches. Try part of the name.")))
                .into_any_element();
        }

        let tiles = found.into_iter().map(|model| {
            let image = picture(&model.picture, texture_height(64., window), cx);
            let size = model.size.map(size_text).unwrap_or_default();
            let label = format!("{}, {size}, {}", model.name, model.number);
            let on = first.contains(&model.number);
            let (ring, hover, pick) = (t.accent, t.hover, pick.clone());
            let short = short_name(&model.name);
            Button::new(named("model", &model.number))
                .w(px(82.))
                .flex()
                .flex_col()
                .items_center()
                .p(px(3.))
                .gap(px(3.))
                .rounded(px(6.))
                .border_1()
                .border_color(if on { t.accent } else { gpui_kit::transparent_black() })
                .when(on, |el| el.bg(t.selection))
                .when(!on, |el| el.hover(move |s| s.bg(hover)))
                .focus_visible(move |s| s.border_color(ring))
                .accessibility_label(label)
                .selected(on)
                .on_click(cx.listener(move |this, _, window, cx| pick(this, &model, window, cx)))
                .child(div().h(px(64.)).flex().items_center().justify_center().when_some(image, |el, (image, ratio)| {
                    let width = (64. * ratio).min(72.);
                    el.child(img(image).w(px(width)).h(px((width / ratio).min(64.))).object_fit(ObjectFit::Contain))
                }))
                .child(div().w_full().text_center().line_clamp(3).text_size(px(10.)).line_height(px(12.)).child(format!("{short} {size}")))
        });
        let tiles: Vec<_> = tiles.collect();
        column()
            .gap(px(4.))
            .children(makers)
            .child(row().flex_wrap().items_start().gap(px(4.)).children(tiles))
            .when(more > 0, |el| {
                el.child(div().text_color(t.dim).text_size(px(12.)).child(said("more models", format!("{more} more. Type to narrow them down."))))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn captions_leave_out_what_every_card_is_called() {
        assert_eq!(short_name("SANDISK Ultra SDHC UHS-I and SDXC UHS-I Card"), "Ultra");
        assert_eq!(short_name("SanDisk Extreme PRO microSDXC UHS-II Card"), "Extreme PRO UHS-II");
        assert_eq!(short_name("Samsung EVO Plus microSD Card"), "EVO Plus");
    }
}
