//! The card case, drawn as it is.
use catalogr_core::{Drive, Kind, Slot, size_text};
use gpui_kit::base::Button;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ObjectFit, Render, SharedString, Window, div, img, px};

use crate::adding::empty_slot;
use crate::app::{Catalogr, Layer};
use crate::parts::{column, link, named, row, said, sd_slot, texture_height};
use crate::pictures::picture;
use crate::theme::{Foam, Theme, c};

/// What is being dragged. GPUI keeps it where it was grabbed.
#[derive(Clone)]
pub struct DraggedCard {
    pub drive: String,
    picture: Option<String>,
    height: f32,
}

impl Render for DraggedCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let image = self.picture.as_ref().and_then(|hash| picture(hash, texture_height(self.height, window), cx));
        div().when_some(image, |el, (image, ratio)| el.child(img(image).h(px(self.height)).w(px(self.height * ratio)).opacity(0.9)))
    }
}

/// The width of an SD slot that makes the whole case fit.
pub fn slot_width(width: f32, height: f32) -> f32 {
    let by_width = (width - 32. - 12. - 2. * (18. + 32. + 16.)) / 4.;
    let by_height = (height - 48. - 18. - 24. - 2. * 8. - 3. * 33. - 52.) / 4.;
    by_width.min(by_height).clamp(60., 190.).floor()
}

impl Catalogr {
    pub fn render_case(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let main = window.viewport_size().width - px(192. + 292.);
        let sd = slot_width(main.into(), window.viewport_size().height.into());
        let case = self.open_case().map(|p| p.id.clone());
        let here = || self.contents.drives.iter().filter(|d| d.place == case);
        let out: Vec<String> = here().filter(|d| d.is_out()).map(|d| format!("{} ({})", d.title(), d.now_in)).collect();
        // Two devices can give one slot to two cards before they sync. The second one is listed here.
        let loose = here().filter(|d| !d.is_out() && d.slot.and_then(|slot| self.present_in(slot)).is_none_or(|there| there.id != d.id));
        let loose: Vec<_> = loose.map(|d| (d.id.clone(), d.title(), d.picture.clone())).collect();
        let loose: Vec<_> = loose
            .into_iter()
            .map(|(id, title, picture)| {
                let dragged = DraggedCard { drive: id.clone(), picture, height: 90. };
                link(named("loose", &id), title, t)
                    .on_drag(dragged, |card, _, _, cx| cx.new(|_| card.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| this.select(&id, window, cx)))
            })
            .collect();
        column()
            .flex_1()
            .items_center()
            .child(row().gap(px(12.)).child(self.half(false, sd, t, window, cx)).child(self.half(true, sd, t, window, cx)))
            .when(!loose.is_empty(), |el| {
                el.child(row().flex_wrap().pt(px(14.)).px(px(24.)).gap_x(px(8.)).child(said("loose", "Without a slot:")).children(loose))
            })
            .when(!out.is_empty(), |el| {
                el.child(div().pt(px(14.)).px(px(24.)).text_color(t.dim).child(said("out", format!("Not in the case: {}", out.join(", ")))))
            })
            .into_any_element()
    }

    fn half(&mut self, right: bool, sd: f32, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut foam = column().gap(px(8.)).bg(t.foam).rounded(px(7.)).pt(px(16.)).px(px(16.)).pb(px(8.));
        if right {
            foam = foam.border(px(3.)).border_color(c(Foam::GASKET)).pt(px(13.)).px(px(13.)).pb(px(5.));
        }
        for r in 0..3 {
            let mut line = row().gap(px(16.));
            for col in 0..2 {
                line = line.child(self.position(Slot::new(right, r, col, 0), sd, t, window, cx));
            }
            foam = foam.child(line);
        }
        div().bg(t.shell).rounded(px(13.)).p(px(9.)).child(foam)
    }

    /// One SD slot with what is under it and the caption.
    fn position(&mut self, slot: Slot, sd: f32, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let under = [1, 2].map(|n| Slot { under: n, ..slot });
        let below = under.map(|s| self.present_in(s).cloned());
        let card = self.present_in(slot).cloned();
        let cards = self.visible_layer() == Layer::Cards;
        let height = sd * 4. / 3.;

        let mut spot = div().relative().w(px(sd)).h(px(height)).child(div().absolute().size_full().child(sd_slot(t.slot)));
        let mut caption: Vec<SharedString> = vec![];
        if cards && let Some(card) = &card {
            spot = spot.child(div().absolute().size_full().child(self.card(card, height, t, window, cx)));
            caption.push(caption_of(card));
        } else {
            let width = if cards { sd * 0.72 } else { sd * 0.82 };
            for (n, slot) in under.into_iter().enumerate() {
                let content = below[n].as_ref().filter(|_| !cards).map(|drive| self.card(drive, width * 11. / 15., t, window, cx));
                let recess = div()
                    .id(("recess", slot_number(slot)))
                    .absolute()
                    .left(px((sd - width) * 0.44))
                    .top(px(height * if cards { [0.09, 0.53] } else { [0.04, 0.52] }[n]))
                    .w(px(width))
                    .h(px(width * 11. / 15.))
                    .when(!cards, |el| el.on_drop(cx.listener(move |this, dragged: &DraggedCard, _, cx| this.move_card(&dragged.drive, slot, cx))));
                spot = spot.child(match content {
                    Some(card) => recess.child(card),
                    None => recess
                        .rounded(px(3.))
                        .border_1()
                        .border_color(c(Foam::RECESS_LINE))
                        .bg(c(Foam::RECESS))
                        .when(!cards, |el| el.child(empty_slot(slot, t, cx))),
                });
                if !cards && let Some(drive) = &below[n] {
                    caption.push(caption_of(drive));
                }
            }
            if cards {
                spot = spot.child(empty_slot(slot, t, cx));
            }
        }

        let pips = cards && card.is_some() && below.iter().any(Option::is_some);
        column()
            .id(("position", slot_number(slot)))
            .child(spot)
            .when(cards, |el| el.on_drop(cx.listener(move |this, dragged: &DraggedCard, _, cx| this.move_card(&dragged.drive, slot, cx))))
            .child(
                row()
                    .items_start()
                    .justify_between()
                    .w(px(sd))
                    .h(px(33.))
                    .pt(px(5.))
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .text_color(c(Foam::TEXT))
                    .child(
                        column()
                            .min_w(px(0.))
                            .children(caption.into_iter().map(|text| div().line_clamp(if cards { 2 } else { 1 }).text_ellipsis().child(text))),
                    )
                    .when(pips, |el| {
                        el.child(row().flex_none().gap(px(2.)).pt(px(4.)).pl(px(4.)).children(below.iter().map(|b| {
                            div().w(px(8.)).h(px(6.)).rounded(px(1.)).border_1().border_color(c(Foam::DIM)).when(b.is_some(), |el| el.bg(c(Foam::DIM)))
                        })))
                    }),
            )
    }

    fn card(&mut self, d: &Drive, height: f32, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.is_selected(d);
        let dimmed = !self.query.is_empty() && !d.matches(&self.query);
        let image = d.picture.as_ref().and_then(|hash| picture(hash, texture_height(height, window), cx));
        let dragged = DraggedCard { drive: d.id.clone(), picture: d.picture.clone(), height };
        let (id, slot_ratio) = (d.id.clone(), if d.kind == Kind::MicroSd { 15. / 11. } else { 3. / 4. });
        Button::new(named("card", &d.id))
            .relative()
            .size_full()
            .accessibility_label(spoken(d))
            .selected(selected)
            .aria_selected(selected)
            .when(selected, |el| el.aria_active_descendant())
            .focusable(false)
            .on_click(cx.listener(move |this, _, window, cx| this.select(&id, window, cx)))
            .on_drag(dragged, |card, _, _, cx| cx.new(|_| card.clone()))
            .map(|el| match image {
                Some((image, ratio)) => {
                    // A cut-out fills the slot. A photo with some background loses its edges.
                    let is_cut_out = (ratio / slot_ratio - 1.).abs() < 0.12;
                    let fit = if is_cut_out { ObjectFit::Fill } else { ObjectFit::Cover };
                    el.child(img(image).size_full().object_fit(fit).when(!is_cut_out, |el| el.rounded(px(3.))).when(dimmed, |el| el.opacity(0.2)))
                }
                None => el.child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_center()
                        .p(px(4.))
                        .rounded(px(4.))
                        .bg(t.shape)
                        .text_color(t.text)
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .when(dimmed, |el| el.opacity(0.2))
                        .child(div().line_clamp(3).child(if d.kind == Kind::Adapter { d.name.clone() } else { d.title() })),
                ),
            })
            .when(selected, |el| {
                el.child(div().absolute().top(px(-4.)).left(px(-4.)).right(px(-4.)).bottom(px(-4.)).rounded(px(7.)).border_2().border_color(c(Foam::RING)))
            })
            .into_any_element()
    }
}

fn slot_number(slot: Slot) -> usize {
    (((slot.right as usize) * 3 + slot.row as usize) * 2 + slot.col as usize) * 3 + slot.under as usize
}

/// What is on a card, or what is wrong with it if nothing is written down.
pub fn caption_of(d: &Drive) -> SharedString {
    if d.description.is_empty() && d.state != Default::default() { d.state.name().into() } else { d.description.clone().into() }
}

/// A drive in one line for a screen reader.
pub fn spoken(d: &Drive) -> SharedString {
    let mut parts = vec![d.title(), caption_of(d).to_string()];
    parts.extend(d.size.filter(|_| !d.kind.is_card()).map(size_text));
    parts.extend(d.slot.map(Slot::spoken));
    parts.extend(d.is_out().then(|| format!("now in {}", d.now_in)));
    parts.retain(|part| !part.is_empty());
    parts.join(", ").into()
}
