//! Export and import. A library can be written to a folder as one JSON file with its pictures, and
//! read back from there, on this device or another one.
use std::{fs, path::Path};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{
    CASE_LAYOUT, Contents, Drive, Event, EventKind, FileList, Ident, Kind, Library, Place, SavedName, Slot, State, add_drive, add_list_changes, add_place,
    add_saved_name, hash, new_id, parse_size, size_text,
};

const FORMAT: u32 = 4;

/// The file is meant to be readable and easy to write by hand, so nearly everything can be left out.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    catalogr: u32,
    #[serde(default)]
    places: Vec<PlaceEntry>,
    #[serde(default)]
    drives: Vec<DriveEntry>,
    #[serde(default)]
    saved_names: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaceEntry {
    name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    card_case: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct DriveEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    name: String,
    kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<Size>,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    serial: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slot: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    now_in: String,
    /// A file next to the JSON file.
    #[serde(skip_serializing_if = "Option::is_none")]
    picture: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    state: State,
    /// Newest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    history: Vec<EventEntry>,
    /// What has been read from the drive while it was plugged in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    seen: Vec<Ident>,
    /// Its files aren't listed when it is plugged in.
    #[serde(skip_serializing_if = "is_false")]
    no_list: bool,
    /// What was on it, newest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    lists: Vec<ListEntry>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct ListEntry {
    volume: String,
    name: String,
    taken: String,
    files: u64,
    folders: u64,
    bytes: u64,
    unread: u64,
    /// A file next to the JSON file.
    file: String,
}

/// `"64 GB"` or a number of bytes.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Size {
    Bytes(u64),
    Text(String),
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct EventEntry {
    date: String,
    kind: EventKind,
    #[serde(skip_serializing_if = "String::is_empty")]
    note: String,
}

fn is_false(value: &bool) -> bool {
    !value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Debug, PartialEq, Default)]
pub struct Imported {
    pub drives: usize,
    /// Drives from the file that this library already has.
    pub already_here: usize,
}

impl Library {
    /// Writes `library.json` and the pictures into a folder.
    pub fn export(&self, folder: &Path) -> Result<()> {
        let contents = self.contents()?;
        fs::create_dir_all(folder.join("pictures")).with_context(|| format!("can't create {}", folder.display()))?;
        let mut drives = vec![];
        for drive in &contents.drives {
            let mut picture = None;
            if let Some(from) = drive.picture.as_ref().and_then(|hash| self.picture_path(hash)).filter(|path| path.exists()) {
                let name = format!("pictures/{}.png", drive.picture.as_ref().unwrap());
                fs::copy(&from, folder.join(&name)).with_context(|| format!("can't copy {}", from.display()))?;
                picture = Some(name);
            }
            // Sizes such as 63 864 569 856 bytes would lose digits as text.
            let size = drive.size.map(|bytes| if parse_size(&size_text(bytes)) == Some(bytes) { Size::Text(size_text(bytes)) } else { Size::Bytes(bytes) });
            drives.push(DriveEntry {
                id: Some(drive.id.clone()),
                name: drive.name.clone(),
                kind: drive.kind,
                size,
                description: drive.description.clone(),
                notes: drive.notes.clone(),
                serial: drive.serial.clone(),
                model: drive.model.clone(),
                place: contents.places.iter().find(|p| Some(&p.id) == drive.place.as_ref()).map(|p| p.name.clone()),
                slot: drive.slot.map(Slot::code),
                now_in: drive.now_in.clone(),
                picture,
                state: drive.state,
                history: drive.history.iter().map(|e| EventEntry { date: e.date.clone(), kind: e.kind, note: e.note.clone() }).collect(),
                seen: drive.idents.clone(),
                no_list: drive.no_list,
                lists: self.export_lists(folder, contents.lists.iter().filter(|l| l.drive == drive.id))?,
            });
        }
        let file = File {
            catalogr: FORMAT,
            places: contents.places.iter().map(|p| PlaceEntry { name: p.name.clone(), card_case: p.layout.is_some() }).collect(),
            drives,
            saved_names: contents.saved_names.into_iter().map(|s| s.name).collect(),
        };
        let path = folder.join("library.json");
        fs::write(&path, serde_json::to_string_pretty(&file)? + "\n").with_context(|| format!("can't write {}", path.display()))
    }

    fn export_lists<'a>(&self, folder: &Path, lists: impl Iterator<Item = &'a FileList>) -> Result<Vec<ListEntry>> {
        let mut entries = vec![];
        for list in lists {
            let from = self.lists_folder().join(&list.hash);
            // One that hasn't arrived from the server can't go along.
            if !from.exists() {
                continue;
            }
            let file = format!("lists/{}", list.hash);
            fs::create_dir_all(folder.join("lists")).with_context(|| format!("can't create {}", folder.display()))?;
            fs::copy(&from, folder.join(&file)).with_context(|| format!("can't copy {}", from.display()))?;
            entries.push(ListEntry {
                volume: list.volume.clone(),
                name: list.name.clone(),
                taken: list.taken.clone(),
                files: list.files,
                folders: list.folders,
                bytes: list.bytes,
                unread: list.unread,
                file,
            });
        }
        Ok(entries)
    }

    /// Adds everything from an exported file. It is one edit, so one undo takes it all back.
    /// Drives, places and names that are already here are left as they are.
    pub fn import(&mut self, path: &Path) -> Result<Imported> {
        let text = fs::read_to_string(path).with_context(|| format!("can't read {}", path.display()))?;
        let file: File = serde_json::from_str(&text).with_context(|| format!("{} isn't a Catalogr export", path.display()))?;
        ensure!(file.catalogr <= FORMAT, "this export was made by a newer version of Catalogr. Update Catalogr to import it");
        let here = self.contents()?;
        let folder = path.parent().unwrap_or(Path::new("."));
        let (mut changes, mut imported) = (vec![], Imported::default());

        let mut places = here.places.clone();
        let mut place_id = |name: &str, card_case: bool| {
            if let Some(place) = places.iter().find(|p| p.name == name) {
                return place.id.clone();
            }
            // Made from the name, so that the same file imported on two computers that sync
            // later makes one place and not two. Not if another place has taken that ID and
            // been renamed since.
            let mut id = hash(format!("place:{name}").as_bytes());
            if places.iter().any(|p| p.id == id) {
                id = new_id();
            }
            let place = Place { id, name: name.into(), layout: card_case.then(|| CASE_LAYOUT.into()) };
            changes.extend(add_place(&place));
            places.push(place);
            places.last().unwrap().id.clone()
        };
        for place in &file.places {
            place_id(&place.name, place.card_case);
        }

        let (mut drives, mut list_changes) = (vec![], vec![]);
        for entry in file.drives {
            let name = entry.name.trim();
            ensure!(!name.is_empty(), "a drive in the file has no name");
            if entry.id.as_ref().is_some_and(|id| here.drives.iter().any(|d| d.id == *id)) {
                imported.already_here += 1;
                continue;
            }
            let size = match entry.size {
                None => None,
                Some(Size::Bytes(bytes)) => Some(bytes),
                Some(Size::Text(text)) => Some(parse_size(&text).with_context(|| format!("{name}: '{text}' isn't a size"))?),
            };
            let slot = entry.slot.map(|code| Slot::parse(&code).with_context(|| format!("{name}: there is no slot '{code}'"))).transpose()?;
            let picture = match entry.picture {
                None => None,
                Some(file) => {
                    let bytes = fs::read(folder.join(&file)).with_context(|| format!("{name}: can't read the picture {file}"))?;
                    Some(self.add_picture(&bytes)?)
                }
            };
            let id = entry.id.unwrap_or_else(new_id);
            let count = entry.history.len();
            // The IDs of what comes with a drive are made from what it says, so that importing on two
            // computers that sync later doesn't write the history twice.
            let event = |(n, e): (usize, EventEntry)| {
                let from_end = count - n;
                let key = format!("event:{id}:{from_end}:{}:{}:{}", e.date, e.kind.word(), e.note);
                Event { id: hash(key.as_bytes()), kind: e.kind, date: e.date, note: e.note }
            };
            for list in entry.lists {
                let bytes = fs::read(folder.join(&list.file)).with_context(|| format!("{name}: can't read the list {}", list.file))?;
                crate::decode(&bytes).with_context(|| format!("{name}: {}", list.file))?;
                let kept = self.keep_list(&bytes)?;
                list_changes.extend(add_list_changes(&FileList {
                    id: hash(format!("list:{id}:{}:{}", list.volume, list.taken).as_bytes()),
                    drive: id.clone(),
                    volume: list.volume,
                    name: list.name,
                    taken: list.taken,
                    files: list.files,
                    folders: list.folders,
                    bytes: list.bytes,
                    unread: list.unread,
                    hash: kept,
                }));
            }
            drives.push(Drive {
                history: entry.history.into_iter().enumerate().map(event).collect(),
                id,
                name: name.into(),
                kind: entry.kind,
                size,
                description: entry.description,
                notes: entry.notes,
                serial: entry.serial,
                model: entry.model,
                place: entry.place.map(|name| place_id(&name, false)),
                slot,
                now_in: entry.now_in,
                picture,
                state: entry.state,
                no_list: entry.no_list,
                idents: entry.seen,
            });
        }
        imported.drives = drives.len();
        changes.extend(drives.iter().flat_map(add_drive));
        changes.extend(list_changes);
        for name in file.saved_names {
            if !here.saved_names.iter().any(|saved| saved.name == name) {
                changes.extend(add_saved_name(&SavedName { id: hash(format!("saved name:{name}").as_bytes()), name }));
            }
        }
        self.commit(changes)?;
        Ok(imported)
    }
}

/// One row per drive, for a spreadsheet.
pub fn csv(contents: &Contents) -> String {
    let mut text = String::from("Name,Type,Size,Description,Serial number,Model,Kept in,Position,Now in,Last checked,Notes\r\n");
    for drive in &contents.drives {
        let place = contents.places.iter().find(|p| Some(&p.id) == drive.place.as_ref()).map_or("", |p| &p.name);
        let cells = [
            &drive.name,
            drive.kind.name(),
            &drive.size.map(size_text).unwrap_or_default(),
            &drive.description,
            &drive.serial,
            &drive.model,
            place,
            &drive.slot.map(Slot::describe).unwrap_or_default(),
            &drive.now_in,
            drive.last_checked().unwrap_or_default(),
            &drive.notes,
        ];
        text += &cells.map(cell).join(",");
        text += "\r\n";
    }
    text
}

fn cell(text: &str) -> String {
    // A spreadsheet runs a cell that starts with one of these as a formula.
    let text = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{text}") } else { text.into() };
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}
