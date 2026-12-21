//! The card case, drawn as it is.
use gpui_kit::base::Button;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Render, Role, SharedString, Window, div, img, px};

use crate::app::{Catalogr, Layer};
use crate::library::{Kind, Slot};
use crate::parts::{column, row, said, sd_slot, texture_height};
use crate::pictures::picture;
use crate::theme::{Foam, Theme, c};

/// What is being dragged. GPUI keeps it where it was grabbed.
#[derive(Clone)]
pub struct DraggedCard {
    pub drive: usize,
    picture: Option<&'static str>,
    height: f32,
}

impl Render for DraggedCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let image = self.picture.and_then(|name| picture(name, texture_height(self.height, window), cx));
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
        let out: Vec<String> =
            self.drives.iter().filter(|d| d.slot.is_some()).filter_map(|d| d.now_in.map(|place| format!("{} ({place})", d.title()))).collect();
        column()
            .flex_1()
            .items_center()
            .child(row().gap(px(12.)).child(self.half(false, sd, t, window, cx)).child(self.half(true, sd, t, window, cx)))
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
        let below = under.map(|s| self.present_in(s));
        let card = self.present_in(slot);
        let cards = self.visible_layer() == Layer::Cards;
        let height = sd * 4. / 3.;

        let mut spot = div().relative().w(px(sd)).h(px(height)).child(div().absolute().size_full().child(sd_slot(t.slot)));
        let mut caption: Vec<SharedString> = vec![];
        if cards && let Some(card) = card {
            spot = spot.child(div().absolute().size_full().child(self.card(card, height, t, window, cx)));
            caption.push(self.drives[card].what.clone());
        } else {
            let width = if cards { sd * 0.72 } else { sd * 0.82 };
            for (n, slot) in under.into_iter().enumerate() {
                let content = below[n].filter(|_| !cards).map(|drive| self.card(drive, width * 11. / 15., t, window, cx));
                let recess = div()
                    .id(("recess", slot_number(slot)))
                    .absolute()
                    .left(px((sd - width) * 0.44))
                    .top(px(height * if cards { [0.09, 0.53] } else { [0.04, 0.52] }[n]))
                    .w(px(width))
                    .h(px(width * 11. / 15.))
                    .when(!cards, |el| el.on_drop(cx.listener(move |this, dragged: &DraggedCard, _, cx| this.move_card(dragged.drive, slot, cx))));
                spot = spot.child(match content {
                    Some(card) => recess.child(card),
                    None => recess
                        .when(!cards, |el| el.role(Role::Group).aria_label(format!("Empty, {}", slot.spoken())))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(c(Foam::RECESS_LINE))
                        .bg(c(Foam::RECESS)),
                });
                if !cards && let Some(drive) = below[n] {
                    caption.push(self.drives[drive].what.clone());
                }
            }
        }

        let pips = cards && card.is_some() && below.iter().any(Option::is_some);
        column()
            .id(("position", slot_number(slot)))
            .child(spot)
            .when(cards && card.is_none(), |el| el.role(Role::Group).aria_label(format!("Empty, {}", slot.spoken())))
            .when(cards, |el| el.on_drop(cx.listener(move |this, dragged: &DraggedCard, _, cx| this.move_card(dragged.drive, slot, cx))))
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

    fn card(&mut self, drive: usize, height: f32, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let d = &self.drives[drive];
        let selected = self.selected == Some(drive);
        let dimmed = !self.query.is_empty() && !d.matches(&self.query);
        let image = d.picture.and_then(|name| picture(name, texture_height(height, window), cx));
        let dragged = DraggedCard { drive, picture: d.picture, height };
        Button::new(("card", drive))
            .relative()
            .size_full()
            .accessibility_label(d.spoken())
            .selected(selected)
            .aria_selected(selected)
            .when(selected, |el| el.aria_active_descendant())
            .focusable(false)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select(Some(drive), cx);
                this.browse.focus(window, cx);
            }))
            .on_drag(dragged, |card, _, _, cx| cx.new(|_| card.clone()))
            .map(|el| match image {
                Some((image, _)) => el.child(img(image).size_full().when(dimmed, |el| el.opacity(0.2))),
                None => el.child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .bg(t.shape)
                        .text_color(t.text)
                        .when(dimmed, |el| el.opacity(0.2))
                        .child(if d.kind == Kind::Sd { d.title() } else { d.size.into() }),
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
