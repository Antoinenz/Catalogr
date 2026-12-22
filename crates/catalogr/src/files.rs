//! The files screen: what is on every drive, and a search through all of it, whether the drives are
//! plugged in or not.
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use catalogr_core::{Entry, FileList, count, date_text, decode, seconds_text, size_text};
use gpui_kit::base::{Button, VirtualListScrollHandle, v_virtual_list};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, ScrollStrategy, Window, div, px, size};

use crate::app::{Catalogr, Screen};
use crate::parts::{Choice, column, ellipsis, heading, link, menu, named, row, said, value_button};
use crate::theme::Theme;

/// The most results of a search that are put in rows.
const MOST: usize = 500;
const ROW: f32 = 27.;

pub struct Files {
    /// Lists that have been unpacked, by their hash.
    read: HashMap<String, Arc<Read>>,
    reading: HashSet<String>,
    /// The list being looked through, and the folder in it. `None` shows the drives.
    pub open: Option<Open>,
    /// What the screen shows. `None` when it has to be worked out again.
    pub rows: Option<Rc<Vec<Row>>>,
    /// The row that is picked out.
    pub marked: Option<usize>,
    /// The path to pick out once its row is there.
    wanted: Option<String>,
    pub scroll: VirtualListScrollHandle,
}

impl Default for Files {
    fn default() -> Self {
        Self { read: HashMap::new(), reading: HashSet::new(), open: None, rows: None, marked: None, wanted: None, scroll: VirtualListScrollHandle::new() }
    }
}

struct Read {
    entries: Vec<Entry>,
    /// Their paths in lowercase, for searching.
    lower: Vec<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Open {
    /// The ID of the list.
    pub list: String,
    /// Empty at the top.
    pub folder: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Drive,
    Folder,
    File,
    /// A line of text, not something to choose.
    Note,
}

pub struct Row {
    pub kind: Kind,
    pub list: String,
    pub path: String,
    pub name: String,
    /// The folder of a search result, or how many files a drive has.
    pub middle: String,
    pub size: String,
    pub date: String,
}

impl Row {
    fn note(text: String) -> Self {
        Self { kind: Kind::Note, list: String::new(), path: String::new(), name: text, middle: String::new(), size: String::new(), date: String::new() }
    }
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn day(stamp: &str) -> String {
    date_text(stamp.split('T').next().unwrap_or_default())
}

/// The files and folders straight in a folder, folders first. A folder's size is all that is under it.
fn children(list: &str, entries: &[Entry], folder: &str) -> Vec<Row> {
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    // Sorted by path, so everything under the folder is together.
    let start = entries.partition_point(|e| e.path < prefix);
    let under = entries[start..].iter().take_while(|e| e.path.starts_with(&prefix));
    let (mut here, mut sizes): (Vec<&Entry>, HashMap<&str, u64>) = (vec![], HashMap::new());
    for entry in under {
        let rest = &entry.path[prefix.len()..];
        match rest.split_once('/') {
            Some((first, _)) => *sizes.entry(first).or_default() += entry.size,
            None => here.push(entry),
        }
    }
    here.sort_by_cached_key(|e| (!e.folder, name_of(&e.path).to_lowercase()));
    here.into_iter()
        .map(|e| {
            let name = name_of(&e.path);
            let size = if e.folder { sizes.get(name).copied().unwrap_or(0) } else { e.size };
            Row {
                kind: if e.folder { Kind::Folder } else { Kind::File },
                list: list.into(),
                path: e.path.clone(),
                name: name.into(),
                middle: String::new(),
                size: size_text(size),
                date: seconds_text(e.modified),
            }
        })
        .collect()
}

impl Catalogr {
    pub fn show_files(&mut self, open: Option<Open>, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Screen::Files, window, cx);
        self.files.open = open;
        self.files_changed();
    }

    /// The rows have to be worked out again.
    pub fn files_changed(&mut self) {
        (self.files.rows, self.files.marked) = (None, None);
    }

    fn list(&self, id: &str) -> Option<&FileList> {
        self.contents.lists.iter().find(|l| l.id == id)
    }

    /// The unpacked list, if it has been. Otherwise it is read in the background.
    fn unpacked(&mut self, list: &str, cx: &mut Context<Self>) -> Option<Arc<Read>> {
        let hash = self.list(list)?.hash.clone();
        if let Some(read) = self.files.read.get(&hash) {
            return Some(read.clone());
        }
        let path: PathBuf = self.library.lists_folder().join(&hash);
        if path.exists() && self.files.reading.insert(hash.clone()) {
            cx.spawn(async move |this, cx| {
                let read = cx
                    .background_spawn(async move {
                        let entries = decode(&std::fs::read(path).ok()?).ok()?;
                        let lower = entries.iter().map(|e| e.path.to_lowercase()).collect();
                        Some(Arc::new(Read { entries, lower }))
                    })
                    .await;
                _ = this.update(cx, |this, cx| {
                    // A damaged one stays in `reading`, or it would be tried for ever.
                    if let Some(read) = read {
                        this.files.reading.remove(&hash);
                        this.files.read.insert(hash, read);
                        this.files.rows = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        None
    }

    fn file_rows(&mut self, cx: &mut Context<Self>) -> Rc<Vec<Row>> {
        if let Some(rows) = &self.files.rows {
            return rows.clone();
        }
        // The list on the screen may have been let go since.
        if self.files.open.as_ref().is_some_and(|open| self.list(&open.list).is_none()) {
            self.files.open = None;
        }
        let query = self.query.to_lowercase();
        let rows = if !query.trim().is_empty() {
            self.search_rows(query.split_whitespace().collect(), cx)
        } else {
            match self.files.open.clone() {
                Some(open) => match self.unpacked(&open.list, cx) {
                    Some(read) => {
                        let rows = children(&open.list, &read.entries, &open.folder);
                        if rows.is_empty() { vec![Row::note("Nothing in here.".into())] } else { rows }
                    }
                    None => vec![Row::note(self.waiting_text(&open.list))],
                },
                None => self.drive_rows(),
            }
        };
        let rows = Rc::new(rows);
        if let Some(wanted) = &self.files.wanted
            && let Some(at) = rows.iter().position(|r| r.path == *wanted)
        {
            self.files.marked = Some(at);
            self.files.wanted = None;
            self.files.scroll.scroll_to_item(at, ScrollStrategy::Center);
        }
        self.files.rows = Some(rows.clone());
        rows
    }

    fn waiting_text(&self, list: &str) -> String {
        let here = self.list(list).is_some_and(|l| self.library.lists_folder().join(&l.hash).exists());
        if here { "Reading the list\u{2026}".into() } else { "This list hasn't arrived from the server yet.".into() }
    }

    fn drive_rows(&self) -> Vec<Row> {
        let drives = self.contents.drives.iter().filter_map(|d| {
            let lists = self.contents.current_lists(&d.id);
            let newest = lists.first()?;
            Some(Row {
                kind: Kind::Drive,
                list: newest.id.clone(),
                path: String::new(),
                name: d.title(),
                middle: count(lists.iter().map(|l| l.files).sum(), "file"),
                size: size_text(lists.iter().map(|l| l.bytes).sum()),
                date: day(&newest.taken),
            })
        });
        drives.collect()
    }

    /// Every word has to be somewhere in the path, and one of them in the name itself.
    fn search_rows(&mut self, words: Vec<&str>, cx: &mut Context<Self>) -> Vec<Row> {
        let lists: Vec<(String, String)> =
            self.contents.drives.iter().flat_map(|d| self.contents.current_lists(&d.id).into_iter().map(|l| (l.id.clone(), d.title()))).collect();
        let (mut rows, mut matched, mut waiting) = (vec![], 0, false);
        for (list, title) in lists {
            let Some(read) = self.unpacked(&list, cx) else {
                waiting |= self.list(&list).is_some_and(|l| self.library.lists_folder().join(&l.hash).exists());
                continue;
            };
            let found = read.entries.iter().zip(&read.lower).filter(|(_, path)| {
                let name = name_of(path);
                words.iter().all(|word| path.contains(word)) && words.iter().any(|word| name.contains(word))
            });
            for (entry, _) in found {
                matched += 1;
                if rows.len() < MOST {
                    let folder = parent(&entry.path);
                    rows.push(Row {
                        kind: if entry.folder { Kind::Folder } else { Kind::File },
                        list: list.clone(),
                        path: entry.path.clone(),
                        name: name_of(&entry.path).into(),
                        middle: if folder.is_empty() { title.clone() } else { format!("{title}/{folder}") },
                        size: if entry.folder { String::new() } else { size_text(entry.size) },
                        date: seconds_text(entry.modified),
                    });
                }
            }
        }
        if waiting {
            rows.push(Row::note("Still reading the lists\u{2026}".into()));
        } else if matched > MOST {
            rows.push(Row::note(format!("{} not shown. Type more of the name.", count((matched - MOST) as u64, "more result"))));
        } else if matched == 0 {
            rows.push(Row::note(format!("No files match '{}'.", self.query)));
        }
        rows
    }

    /// Opens what a row stands for.
    pub fn open_row(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.files.rows.as_ref().and_then(|rows| rows.get(at)) else { return };
        let (kind, list, path) = (row.kind, row.list.clone(), row.path.clone());
        let Some(drive) = self.list(&list).map(|l| l.drive.clone()) else { return };
        let searching = !self.query.trim().is_empty();
        match kind {
            Kind::Note => return,
            Kind::Drive => self.files.open = Some(Open { list, folder: String::new() }),
            Kind::Folder => self.files.open = Some(Open { list, folder: path }),
            // A result is shown where it is.
            Kind::File if searching => {
                self.files.wanted = Some(path.clone());
                self.files.open = Some(Open { list, folder: parent(&path).into() });
            }
            Kind::File => {
                self.files.marked = Some(at);
                self.select(&drive, window, cx);
                return;
            }
        }
        if searching {
            self.clear_search(window, cx);
        }
        self.files_changed();
        self.select(&drive, window, cx);
    }

    /// Goes to the folder above, or back to the drives.
    pub fn files_up(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &mut self.files.open else { return };
        if open.folder.is_empty() {
            self.files.open = None;
        } else {
            self.files.wanted = Some(open.folder.clone());
            open.folder = parent(&open.folder).into();
        }
        self.files_changed();
        cx.notify();
    }

    /// Moves the picked out row up or down.
    pub fn files_step(&mut self, by: i32, cx: &mut Context<Self>) {
        let rows = self.file_rows(cx);
        let last = rows.iter().rposition(|r| r.kind != Kind::Note);
        let Some(last) = last else { return };
        let next = self.files.marked.map_or(0, |at| (at as i32 + by).clamp(0, last as i32) as usize);
        self.files.marked = Some(next);
        self.files.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Where the picked out row is on this computer, while its drive is plugged in.
    fn marked_on_disk(&self) -> Option<PathBuf> {
        let row = self.files.rows.as_ref()?.get(self.files.marked?)?;
        let list = self.list(&row.list)?;
        let volumes = &self.plugged_as(&list.drive)?.volumes;
        let same = |v: &&catalogr_core::Volume| v.ids.iter().any(|id| list.volume.split(' ').any(|mine| mine == id)) || v.name == list.name;
        // Part by part, so that Windows gets its own slashes.
        let path = row.path.split('/').fold(volumes.iter().find(same)?.mounted.clone()?, |path, part| path.join(part));
        path.exists().then_some(path)
    }

    /// The top of the screen: where in which drive, and which of its lists.
    pub fn files_title(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let open = self.files.open.clone().filter(|_| self.query.trim().is_empty());
        let shown = open.as_ref().and_then(|open| self.list(&open.list).map(|list| (open, list.clone())));
        let Some((open, list)) = shown else {
            return heading("Files").text_size(px(15.)).into_any_element();
        };
        let title = self.drive(&list.drive).map(|d| d.title()).unwrap_or_default();
        let crumb = |id: usize, label: String, folder: Option<String>, list: String| {
            link(named("crumb", &id.to_string()), label, t).on_click(cx.listener(move |this, _, window, cx| {
                let open = folder.clone().map(|folder| Open { list: list.clone(), folder });
                this.show_files(open, window, cx);
            }))
        };
        let separator = || div().flex_none().text_color(t.dim).child("/");
        let mut path = row().min_w(px(0.)).overflow_hidden().gap(px(4.)).child(crumb(0, "Files".into(), None, list.id.clone()));
        path = path.child(separator()).child(crumb(1, title, Some(String::new()), list.id.clone()));
        let parts: Vec<&str> = open.folder.split('/').filter(|p| !p.is_empty()).collect();
        for (n, part) in parts.iter().enumerate() {
            let folder = parts[..=n].join("/");
            path = path.child(separator()).child(crumb(n + 2, part.to_string(), Some(folder), list.id.clone()));
        }
        // The other lists of this drive: other volumes, and how it was before.
        let others: Vec<FileList> = self.contents.lists.iter().filter(|l| l.drive == list.drive).cloned().collect();
        let when = |list: &FileList| {
            let name = if list.name.is_empty() { String::new() } else { format!("{}, ", list.name) };
            format!("{name}{}, {}", day(&list.taken), count(list.files, "file"))
        };
        if others.len() < 2 {
            return path.into_any_element();
        }
        let choices = others.iter().map(|other| {
            let id = other.id.clone();
            Choice::new(when(other), move |this, window, cx| this.show_files(Some(Open { list: id.clone(), folder: String::new() }), window, cx))
                .ticked(other.id == list.id)
        });
        let choices = choices.collect();
        let which = value_button("list-now", "Listed", day(&list.taken), t).mx(px(0.)).text_color(t.dim);
        path.child(div().flex_none().pl(px(8.)).child(menu("list", which, choices, t, cx))).into_any_element()
    }

    pub fn render_files(&mut self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if self.contents.lists.is_empty() {
            let why = "No files are listed yet. Plug in a drive that is in the library, and what is on it is listed here.";
            return div().px(px(16.)).pt(px(8.)).text_color(t.dim).child(said("no lists", why)).into_any_element();
        }
        let rows = self.file_rows(cx);
        let searching = !self.query.trim().is_empty();
        let at_drives = !searching && self.files.open.is_none();
        let (wide, narrow, date) = (if searching { 260. } else { 120. }, 76., 82.);
        let header = row()
            .mx(px(8.))
            .px(px(8.))
            .h(px(27.))
            .flex_none()
            .gap(px(10.))
            .border_b_1()
            .border_color(t.line)
            .text_size(px(12.))
            .text_color(t.dim)
            .child(div().flex_1().child(if at_drives { "Drive" } else { "Name" }))
            .when(searching || at_drives, |el| el.child(div().w(px(wide)).child(if at_drives { "Files" } else { "Where" })))
            .child(div().w(px(narrow)).text_right().child("Size"))
            .child(div().w(px(date)).child(if at_drives { "Listed" } else { "Changed" }));
        let sizes = Rc::new(vec![size(px(0.), px(ROW)); rows.len()]);
        let theme = *t;
        let columns = (searching || at_drives).then_some(wide);
        let list = v_virtual_list(cx.entity(), "files", sizes, move |this, range, _, cx| {
            range.filter_map(|at| Some(this.file_row(at, rows.get(at)?, columns, &theme, cx))).collect()
        })
        .track_scroll(&self.files.scroll)
        .flex_1()
        .px(px(8.))
        .pt(px(2.));
        let reveal = self.marked_on_disk().map(|path| {
            let label = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in its folder" };
            let show = link("show-file", label, t).on_click(move |_, _, cx| cx.reveal_path(&path));
            row().flex_none().px(px(16.)).py(px(8.)).border_t_1().border_color(t.line).child(show)
        });
        column().flex_1().min_h(px(0.)).child(header).child(list).children(reveal).into_any_element()
    }

    fn file_row(&self, at: usize, line: &Row, middle: Option<f32>, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if line.kind == Kind::Note {
            return row().w_full().h(px(ROW)).px(px(8.)).text_color(t.dim).child(said("files note", line.name.clone())).into_any_element();
        }
        let marked = self.files.marked == Some(at);
        let folder = line.kind == Kind::Folder;
        let spoken: Vec<&str> = [&line.name, &line.middle, &line.size, &line.date].into_iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
        let spoken = if folder { format!("Folder {}", spoken.join(", ")) } else { spoken.join(", ") };
        let (hover, ring) = (t.hover, t.accent);
        Button::new(named("file", &at.to_string()))
            .flex()
            .items_center()
            .justify_start()
            .text_left()
            .w_full()
            .h(px(ROW))
            .px(px(8.))
            .gap(px(10.))
            .rounded(px(5.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(move |s| s.border_color(ring))
            .when(marked, |el| el.bg(t.selection))
            .when(!marked, |el| el.hover(move |s| s.bg(hover)))
            .accessibility_label(spoken)
            .on_click(cx.listener(move |this, _, window, cx| this.open_row(at, window, cx)))
            .child(div().flex_1().min_w(px(0.)).child(ellipsis(if folder { format!("{}/", line.name) } else { line.name.clone() })))
            .children(middle.map(|width| div().w(px(width)).flex_none().text_color(t.dim).child(ellipsis(line.middle.clone()))))
            .child(div().w(px(76.)).flex_none().text_right().child(ellipsis(line.size.clone())))
            .child(div().w(px(82.)).flex_none().text_color(t.dim).child(ellipsis(line.date.clone())))
            .into_any_element()
    }
}
