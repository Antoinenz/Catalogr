//! All drives in a table grouped by type. Only the rows in view are drawn.
use std::rc::Rc;

use catalogr_core::{Kind, State, date_text, size_text};
use gpui_kit::base::{TableCell, TableRow, v_virtual_list};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window, div, px, size};

use crate::app::{Catalogr, Screen};
use crate::case::{caption_of, spoken};
use crate::parts::{ellipsis, heading, named, portrait, row, said};
use crate::theme::Theme;

#[derive(Clone, Copy, PartialEq)]
pub enum Line {
    Group(Kind),
    Drive(usize),
}

impl Line {
    fn height(self) -> f32 {
        match self {
            Line::Group(_) => 33.,
            Line::Drive(_) => 27.,
        }
    }
}

const COLUMNS: [f32; 4] = [30., 148., 58., 82.];

impl Catalogr {
    pub fn lines(&self) -> Vec<Line> {
        let place = if let Screen::Place(id) = &self.screen { Some(id) } else { None };
        let mut lines = vec![];
        for &kind in Kind::ALL {
            let before = lines.len();
            let here = self.contents.drives.iter().enumerate().filter(|(_, d)| place.is_none() || d.place.as_ref() == place);
            lines.extend(here.filter(|(_, d)| d.kind == kind && d.matches(&self.query)).map(|(ix, _)| Line::Drive(ix)));
            if lines.len() > before {
                lines.insert(before, Line::Group(kind));
            }
        }
        lines
    }

    pub fn render_table(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let lines = Rc::new(self.lines());
        if lines.is_empty() {
            let why = if self.query.is_empty() { "Nothing is kept here yet.".into() } else { format!("No drives match '{}'.", self.query) };
            return div().px(px(16.)).pt(px(8.)).text_color(t.dim).child(said("no match", why)).into_any_element();
        }
        let sizes = Rc::new(lines.iter().map(|l| size(px(0.), px(l.height()))).collect::<Vec<_>>());
        let theme = *t;
        let count = lines.len();
        let header = row()
            .mx(px(8.))
            .px(px(8.))
            .h(px(27.))
            .gap(px(10.))
            .border_b_1()
            .border_color(t.line)
            .text_size(px(12.))
            .text_color(t.dim)
            .child(div().w(px(COLUMNS[0])))
            .child(div().w(px(COLUMNS[1])).child("Name"))
            .child(div().flex_1().child("What's on it"))
            .child(div().w(px(COLUMNS[2])).text_right().child("Size"))
            .child(div().w(px(COLUMNS[3])).child("Checked"));
        gpui_kit::base::Table::new("drives")
            .accessibility_label("Drives")
            .row_count(count)
            .column_count(4)
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(header)
            .child(
                v_virtual_list(cx.entity(), "rows", sizes, move |this, range, window, cx| {
                    range.map(|ix| this.line(ix, lines[ix], &theme, window, cx)).collect()
                })
                .track_scroll(&self.table_scroll)
                .flex_1()
                .px(px(8.))
                .pt(px(2.)),
            )
            .into_any_element()
    }

    fn line(&mut self, ix: usize, line: Line, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let drive = match line {
            Line::Group(kind) => {
                return row().w_full().h(px(33.)).px(px(8.)).pt(px(8.)).child(heading(kind.plural())).into_any_element();
            }
            Line::Drive(drive) => drive,
        };
        let d = &self.contents.drives[drive];
        let selected = self.is_selected(d);
        let (id, what) = (d.id.clone(), caption_of(d));
        let checked = self.contents.last_checked(d).map(date_text).unwrap_or_default();
        let (hover, quiet) = (t.hover, d.description == "Empty");
        TableRow::new(named("row", &d.id), ix + 1)
            .aria_label(spoken(d))
            .aria_selected(selected)
            .when(selected, |el| el.aria_active_descendant())
            .flex()
            .items_center()
            .w_full()
            .h(px(27.))
            .px(px(8.))
            .gap(px(10.))
            .rounded(px(5.))
            .when(selected, |el| el.bg(t.selection))
            .when(!selected, |el| el.hover(move |s| s.bg(hover)))
            .on_click(cx.listener(move |this, _, window, cx| this.select(&id, window, cx)))
            .child(div().w(px(COLUMNS[0])).flex().justify_center().child(portrait(d, 24., t, window, cx)))
            .child(TableCell::new("name", 1).w(px(COLUMNS[1])).child(ellipsis(d.name.clone())))
            .child(
                TableCell::new("what", 2)
                    .flex_1()
                    .min_w(px(0.))
                    .when(quiet, |el| el.text_color(t.dim))
                    .when(d.state != State::InUse, |el| el.text_color(t.warn))
                    .child(ellipsis(what)),
            )
            .child(TableCell::new("size", 3).w(px(COLUMNS[2])).text_right().child(said("text", d.size.map(size_text).unwrap_or_default())))
            .child(TableCell::new("checked", 4).w(px(COLUMNS[3])).text_color(t.dim).child(said("text", checked)))
            .into_any_element()
    }
}
