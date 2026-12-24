//! A library is one folder: a SQLite file and the pictures next to it.
//!
//! Every edit is a list of [`Change`]s, one for each field. They are kept in a log with the time and
//! the device, and the latest one for a field is its value. Undo writes the old value as a new change,
//! and sync will send the log to other devices.
mod clock;
mod dates;
mod detect;
mod files;
mod lists;
mod model;
mod pack;
mod sync;

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, Transaction, params, types::Value as Sql};
use serde::{Deserialize, Serialize};
pub use serde_json::Value;
use sha2::{Digest, Sha256};

use clock::Clock;
pub use dates::{date_text, now_stamp, parse_date, seconds_text, stamp_text, today};
pub use detect::{Connection as Link, Match, Plugged, Volume, find_drive, printed_size, size_fits};
pub use files::{Imported, csv};
pub use lists::{Difference, Entry, FileList, Listed, Walked, add_list_changes, compare, count, decode, difference_text, encode};
pub use model::*;
pub use pack::{Model, Pack, PackImport};

/// The version of the tables. Older files are brought up to date when they are opened.
const TABLES_VERSION: i32 = 3;

const TABLES_1: &str = "
    CREATE TABLE setting (name TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE change (
        number INTEGER PRIMARY KEY, tbl TEXT NOT NULL, row TEXT NOT NULL, field TEXT NOT NULL,
        value TEXT NOT NULL, time TEXT NOT NULL, device TEXT NOT NULL,
        UNIQUE (tbl, row, field, time, device)
    );
    CREATE TABLE drive (
        id TEXT PRIMARY KEY, name TEXT, kind TEXT, size INTEGER, description TEXT, notes TEXT,
        serial TEXT, model TEXT, place TEXT, slot TEXT, now_in TEXT, picture TEXT, state TEXT, deleted INTEGER
    );
    CREATE TABLE event (id TEXT PRIMARY KEY, drive TEXT, kind TEXT, date TEXT, note TEXT, deleted INTEGER);
    CREATE TABLE place (id TEXT PRIMARY KEY, name TEXT, layout TEXT, deleted INTEGER);
    CREATE TABLE saved_name (id TEXT PRIMARY KEY, name TEXT, deleted INTEGER);
    CREATE INDEX event_drive ON event (drive);
";

const TABLES_2: &str = "
    CREATE TABLE ident (id TEXT PRIMARY KEY, drive TEXT, kind TEXT, value TEXT, first TEXT, last TEXT, deleted INTEGER);
";

const TABLES_3: &str = "
    CREATE TABLE file_list (
        id TEXT PRIMARY KEY, drive TEXT, volume TEXT, name TEXT, taken TEXT, files INTEGER, folders INTEGER,
        bytes INTEGER, unread INTEGER, hash TEXT, deleted INTEGER
    );
    ALTER TABLE drive ADD COLUMN listing TEXT;
";

/// The fields that have a column. Changes to others come from newer versions, and stay in the log.
const COLUMNS: &[(&str, &[&str])] = &[
    ("drive", &["name", "kind", "size", "description", "notes", "serial", "model", "place", "slot", "now_in", "picture", "state", "listing", "deleted"]),
    ("event", &["drive", "kind", "date", "note", "deleted"]),
    ("place", &["name", "layout", "deleted"]),
    ("saved_name", &["name", "deleted"]),
    ("ident", &["drive", "kind", "value", "first", "last", "deleted"]),
    ("file_list", &["drive", "volume", "name", "taken", "files", "folders", "bytes", "unread", "hash", "deleted"]),
];

/// One field of one record with its new value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub table: String,
    pub row: String,
    pub field: String,
    pub value: Value,
}

impl Change {
    pub fn new(table: &str, row: &str, field: &str, value: impl Into<Value>) -> Self {
        Self { table: table.into(), row: row.into(), field: field.into(), value: value.into() }
    }

    pub fn drive(id: &str, field: &str, value: impl Into<Value>) -> Self {
        Self::new("drive", id, field, value)
    }
}

/// A change with when and where it was made, the way it is stored and sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Logged {
    #[serde(flatten)]
    pub change: Change,
    pub time: String,
    pub device: String,
}

/// Everything in a library, read at once. Libraries are small.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// By name, then size.
    pub drives: Vec<Drive>,
    pub places: Vec<Place>,
    pub saved_names: Vec<SavedName>,
    /// The lists of files, newest first.
    pub lists: Vec<FileList>,
}

pub struct Library {
    db: Connection,
    folder: PathBuf,
    device: String,
    clock: Clock,
    undo: Vec<Vec<Change>>,
    redo: Vec<Vec<Change>>,
    _lock: fs::File,
}

/// The name a picture or another file is kept under: its SHA-256.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

impl Library {
    /// Opens the library in a folder, and makes one if there is none.
    pub fn open(folder: &Path) -> Result<Self> {
        fs::create_dir_all(folder.join("pictures")).with_context(|| format!("can't create {}", folder.display()))?;
        // Two copies of the app would overwrite each other's edits.
        let lock = fs::File::create(folder.join("open.lock")).with_context(|| format!("can't write in {}", folder.display()))?;
        ensure!(!matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)), "this library is already open in another window");
        let file = folder.join("library.sqlite");
        let mut db = Connection::open(&file).with_context(|| format!("can't open {}", file.display()))?;
        // The sync token is in it, so other people on the computer have no business reading it.
        #[cfg(unix)]
        fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).with_context(|| format!("can't protect {}", file.display()))?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i32 = db.query_row("PRAGMA user_version", [], |r| r.get(0)).with_context(|| format!("{} isn't a library", file.display()))?;
        ensure!(version <= TABLES_VERSION, "this library was made by a newer version of Catalogr. Update Catalogr to open it");
        if version < 1 {
            let tx = db.transaction()?;
            tx.execute_batch(TABLES_1)?;
            tx.execute("INSERT INTO setting VALUES ('device', ?1)", [new_id()])?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        if version < 2 {
            let tx = db.transaction()?;
            tx.execute_batch(TABLES_2)?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }
        if version < 3 {
            let tx = db.transaction()?;
            tx.execute_batch(TABLES_3)?;
            // A newer version on another computer may have sent these before there was a place for them.
            replay(&tx, "file_list", &["drive", "volume", "name", "taken", "files", "folders", "bytes", "unread", "hash", "deleted"])?;
            replay(&tx, "drive", &["listing"])?;
            tx.pragma_update(None, "user_version", 3)?;
            tx.commit()?;
        }
        let device = db.query_row("SELECT value FROM setting WHERE name = 'device'", [], |r| r.get(0))?;
        let mut clock = Clock::default();
        if let Some(time) = db.query_row("SELECT max(time) FROM change", [], |r| r.get::<_, Option<String>>(0))? {
            clock.saw(&time);
        }
        Ok(Self { db, folder: folder.into(), device, clock, undo: vec![], redo: vec![], _lock: lock })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Makes an edit. All its changes are saved together, or none of them, and are undone together.
    pub fn commit(&mut self, changes: Vec<Change>) -> Result<()> {
        let back = self.write(changes)?;
        if !back.is_empty() {
            self.undo.push(back);
            self.redo.clear();
        }
        Ok(())
    }

    /// Saves what the app noticed by itself, such as the day a drive was last seen. Undo leaves it
    /// alone, or it would take back something nobody did.
    pub fn record_quietly(&mut self, changes: Vec<Change>) -> Result<()> {
        self.write(changes).map(|_| ())
    }

    /// Takes back the last edit. Says whether there was one.
    pub fn undo(&mut self) -> Result<bool> {
        let Some(changes) = self.undo.last().cloned() else { return Ok(false) };
        let back = self.write(changes)?;
        self.undo.pop();
        self.redo.push(back);
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool> {
        let Some(changes) = self.redo.last().cloned() else { return Ok(false) };
        let back = self.write(changes)?;
        self.redo.pop();
        self.undo.push(back);
        Ok(true)
    }

    /// Saves changes and returns the ones that would take them back.
    fn write(&mut self, changes: Vec<Change>) -> Result<Vec<Change>> {
        let tx = self.db.transaction()?;
        let mut back = vec![];
        for change in changes {
            let old = latest(&tx, &change)?.map_or(Value::Null, |(value, ..)| value);
            if old != change.value {
                let logged = Logged { change, time: self.clock.now(), device: self.device.clone() };
                record(&tx, &logged)?;
                back.push(Change { value: old, ..logged.change });
            }
        }
        tx.commit()?;
        back.reverse();
        Ok(back)
    }

    /// Takes in changes made on other devices, in any order. The latest one for each field wins.
    pub fn merge(&mut self, changes: &[Logged]) -> Result<()> {
        let tx = self.db.transaction()?;
        let mut elsewhere = std::collections::HashSet::new();
        for change in changes {
            self.clock.saw(&change.time);
            record(&tx, change)?;
            if change.device != self.device {
                elsewhere.insert((change.change.table.as_str(), change.change.row.as_str(), change.change.field.as_str()));
            }
        }
        tx.commit()?;
        // Taking back an edit would also take back what another computer did to the same field since.
        let touched = |edit: &Vec<Change>| edit.iter().any(|c| elsewhere.contains(&(c.table.as_str(), c.row.as_str(), c.field.as_str())));
        self.undo.retain(|edit| !touched(edit));
        self.redo.retain(|edit| !touched(edit));
        Ok(())
    }

    /// The log after a position, and the position it ends at.
    pub fn changes_since(&self, number: i64) -> Result<(Vec<Logged>, i64)> {
        let mut query = self.db.prepare_cached("SELECT number, tbl, row, field, value, time, device FROM change WHERE number > ?1 ORDER BY number")?;
        let (mut changes, mut last) = (vec![], number);
        let mut rows = query.query([number])?;
        while let Some(r) = rows.next()? {
            last = r.get(0)?;
            let change = Change { table: r.get(1)?, row: r.get(2)?, field: r.get(3)?, value: serde_json::from_str(&r.get::<_, String>(4)?)? };
            changes.push(Logged { change, time: r.get(5)?, device: r.get(6)? });
        }
        Ok((changes, last))
    }

    pub fn contents(&self) -> Result<Contents> {
        let text = |value: Option<String>| value.unwrap_or_default();
        let mut history: HashMap<String, Vec<Event>> = HashMap::new();
        // A date can be a whole year or month. Those sort after the days in them, as the last thing known.
        let mut query = self.db.prepare_cached(
            "SELECT drive, id, kind, date, note FROM event WHERE deleted = 0
             ORDER BY date || '~' DESC, (SELECT min(time) FROM change WHERE tbl = 'event' AND row = event.id) DESC, id",
        )?;
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            let kind = EventKind::from_word(&text(r.get(2)?)).unwrap_or_default();
            let event = Event { id: r.get(1)?, kind, date: text(r.get(3)?), note: text(r.get(4)?) };
            history.entry(text(r.get(0)?)).or_default().push(event);
        }
        let mut idents: HashMap<String, Vec<Ident>> = HashMap::new();
        let mut query = self.db.prepare_cached("SELECT drive, kind, value, first, last FROM ident WHERE deleted = 0 ORDER BY kind, value")?;
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            // A kind from a newer version means nothing here.
            let Some(kind) = IdKind::from_word(&text(r.get(1)?)) else { continue };
            let ident = Ident { kind, value: text(r.get(2)?), first: text(r.get(3)?), last: text(r.get(4)?) };
            idents.entry(text(r.get(0)?)).or_default().push(ident);
        }
        let mut query = self.db.prepare_cached(
            "SELECT id, name, kind, size, description, notes, serial, model, place, slot, now_in, picture, state, listing FROM drive
             WHERE deleted = 0 ORDER BY name COLLATE NOCASE, size, id",
        )?;
        let drives = query
            .query_map([], |r| {
                let id: String = r.get(0)?;
                Ok(Drive {
                    history: history.remove(&id).unwrap_or_default(),
                    idents: idents.remove(&id).unwrap_or_default(),
                    id,
                    name: text(r.get(1)?),
                    kind: Kind::from_word(&text(r.get(2)?)).unwrap_or(Kind::Other),
                    size: r.get::<_, Option<i64>>(3)?.and_then(|size| size.try_into().ok()),
                    description: text(r.get(4)?),
                    notes: text(r.get(5)?),
                    serial: text(r.get(6)?),
                    model: text(r.get(7)?),
                    place: r.get(8)?,
                    slot: r.get::<_, Option<String>>(9)?.and_then(|code| Slot::parse(&code)),
                    now_in: text(r.get(10)?),
                    picture: r.get(11)?,
                    state: State::from_word(&text(r.get(12)?)).unwrap_or_default(),
                    no_list: text(r.get(13)?) == "off",
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut query = self.db.prepare_cached("SELECT id, name, layout FROM place WHERE deleted = 0 ORDER BY layout IS NULL, name COLLATE NOCASE, id")?;
        let places = query.query_map([], |r| Ok(Place { id: r.get(0)?, name: text(r.get(1)?), layout: r.get(2)? }))?.collect::<Result<_, _>>()?;
        let mut query = self.db.prepare_cached("SELECT id, name FROM saved_name WHERE deleted = 0 ORDER BY name COLLATE NOCASE, id")?;
        let saved_names = query.query_map([], |r| Ok(SavedName { id: r.get(0)?, name: text(r.get(1)?) }))?.collect::<Result<_, _>>()?;
        let mut query = self.db.prepare_cached(
            "SELECT id, drive, volume, name, taken, files, folders, bytes, unread, hash FROM file_list
             WHERE deleted = 0 AND hash IS NOT NULL
             ORDER BY taken DESC, (SELECT max(time) FROM change WHERE tbl = 'file_list' AND row = file_list.id AND field = 'taken') DESC, id",
        )?;
        let number = |value: Option<i64>| value.and_then(|number| number.try_into().ok()).unwrap_or(0);
        let lists = query
            .query_map([], |r| {
                Ok(FileList {
                    id: r.get(0)?,
                    drive: text(r.get(1)?),
                    volume: text(r.get(2)?),
                    name: text(r.get(3)?),
                    taken: text(r.get(4)?),
                    files: number(r.get(5)?),
                    folders: number(r.get(6)?),
                    bytes: number(r.get(7)?),
                    unread: number(r.get(8)?),
                    hash: text(r.get(9)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(Contents { drives, places, saved_names, lists })
    }

    /// Stores a picture and returns its hash, which is what a drive refers to.
    pub fn add_picture(&self, bytes: &[u8]) -> Result<String> {
        let hash = hash(bytes);
        let path = self.picture_path(&hash).context("not a picture hash")?;
        if !path.exists() {
            let unfinished = path.with_extension("part");
            fs::write(&unfinished, bytes).and_then(|()| fs::rename(&unfinished, &path)).with_context(|| format!("can't save {}", path.display()))?;
        }
        Ok(hash)
    }

    /// Hashes come from other devices too, so anything that isn't one has no path.
    pub fn picture_path(&self, hash: &str) -> Option<PathBuf> {
        is_hash(hash).then(|| self.folder.join("pictures").join(hash))
    }
}

/// Whether a text is what [`hash`] would give, and so safe as a file name.
fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The changes that add a drive. History that comes with it is added too.
pub fn add_drive(drive: &Drive) -> Vec<Change> {
    let id = &drive.id;
    let mut changes = vec![
        Change::drive(id, "name", drive.name.trim()),
        Change::drive(id, "kind", drive.kind.word()),
        Change::drive(id, "size", drive.size),
        Change::drive(id, "description", drive.description.trim()),
        Change::drive(id, "notes", drive.notes.trim()),
        Change::drive(id, "serial", drive.serial.trim()),
        Change::drive(id, "model", drive.model.trim()),
        Change::drive(id, "place", drive.place.clone()),
        Change::drive(id, "slot", drive.slot.map(Slot::code)),
        Change::drive(id, "now_in", drive.now_in.trim()),
        Change::drive(id, "picture", drive.picture.clone()),
        Change::drive(id, "state", drive.state.word()),
        Change::drive(id, "listing", drive.no_list.then_some("off")),
        Change::drive(id, "deleted", false),
    ];
    // Oldest first, so events of the same day keep their order.
    changes.extend(drive.history.iter().rev().flat_map(|event| add_event(id, event)));
    changes.extend(drive.idents.iter().flat_map(|ident| add_ident(id, ident)));
    changes
}

/// The record's ID comes from what it says, so two devices that see the same thing make one record.
pub fn add_ident(drive: &str, ident: &Ident) -> Vec<Change> {
    let id = format!("{drive}/{}/{}", ident.kind.word(), ident.value);
    let change = |field, value: Value| Change::new("ident", &id, field, value);
    vec![
        change("drive", drive.into()),
        change("kind", ident.kind.word().into()),
        change("value", ident.value.clone().into()),
        change("first", ident.first.clone().into()),
        change("last", ident.last.clone().into()),
        change("deleted", false.into()),
    ]
}

/// The changes that remember what was just read from a drive, and what that says happened to it.
/// Seeing the same things again on the same day changes nothing.
pub fn remember(drive: &Drive, plugged: &Plugged, day: &str) -> Vec<Change> {
    let now = plugged.idents();
    let is_now = |ident: &Ident| now.iter().any(|(kind, value)| *kind == ident.kind && *value == ident.value);
    let had = |kind: IdKind| drive.idents.iter().filter(move |i| i.kind == kind);
    let values = |kind: IdKind| now.iter().filter(move |(k, _)| *k == kind).map(|(_, value)| value.as_str());
    let forget = |ident: &Ident| Change::new("ident", &format!("{}/{}/{}", drive.id, ident.kind.word(), ident.value), "deleted", true);

    // Written over: an ID is gone and there is a new one of the same sort. Systems write some IDs
    // differently and can't read every filesystem, so an ID that is only missing proves nothing.
    let new: Vec<&str> = values(IdKind::Volume).filter(|value| !had(IdKind::Volume).any(|i| i.value == *value)).collect();
    let formatted = had(IdKind::Volume).any(|old| !is_now(old) && new.iter().any(|new| new.len() == old.value.len()));
    // This computer saw everything that was there before, so what it doesn't see now is gone.
    let saw_all = had(IdKind::Volume).all(is_now);

    let mut changes: Vec<Change> = now
        .iter()
        .flat_map(|(kind, value)| {
            let known = drive.idents.iter().find(|i| i.kind == *kind && i.value == *value);
            let first = known.map_or(day, |i| &i.first).to_string();
            add_ident(&drive.id, &Ident { kind: *kind, value: value.clone(), first, last: day.into() })
        })
        .collect();
    if formatted {
        // The old IDs would still match a copy made before the format.
        changes.extend(had(IdKind::Volume).filter(|i| !is_now(i)).map(forget));
    }
    if formatted || saw_all {
        for kind in [IdKind::Filesystem, IdKind::VolumeName] {
            if values(kind).next().is_some() {
                changes.extend(had(kind).filter(|i| !is_now(i)).map(forget));
            }
        }
    }

    let mut was: Vec<&str> = had(IdKind::Filesystem).map(|i| i.value.as_str()).collect();
    let mut is: Vec<&str> = values(IdKind::Filesystem).collect();
    was.sort_unstable();
    is.sort_unstable();
    let changed = !was.is_empty() && !is.is_empty() && was != is;
    let change = format!("{} to {}", was.join(" and "), is.join(" and "));
    let event = if formatted {
        let note = if changed { format!("{change}, noticed when it was plugged in") } else { "Noticed when it was plugged in".into() };
        Some((EventKind::Formatted, note))
    } else {
        // Converted where it is, which keeps the ID.
        (changed && saw_all).then(|| (EventKind::Note, format!("{change}, noticed when it was plugged in")))
    };
    if let Some((kind, note)) = event {
        changes.extend(add_event(&drive.id, &Event { id: new_id(), kind, date: day.into(), note }));
    }
    changes
}

pub fn add_event(drive: &str, event: &Event) -> Vec<Change> {
    let change = |field, value: Value| Change::new("event", &event.id, field, value);
    vec![
        change("drive", drive.into()),
        change("kind", event.kind.word().into()),
        change("date", event.date.clone().into()),
        change("note", event.note.trim().into()),
        change("deleted", false.into()),
    ]
}

pub fn add_place(place: &Place) -> Vec<Change> {
    let change = |field, value: Value| Change::new("place", &place.id, field, value);
    vec![change("name", place.name.trim().into()), change("layout", place.layout.clone().into()), change("deleted", false.into())]
}

pub fn add_saved_name(saved: &SavedName) -> Vec<Change> {
    let change = |field, value: Value| Change::new("saved_name", &saved.id, field, value);
    vec![change("name", saved.name.trim().into()), change("deleted", false.into())]
}

/// Deleting only marks a record, so it can be brought back and other devices hear about it.
pub fn delete(table: &str, id: &str) -> Change {
    Change::new(table, id, "deleted", true)
}

fn latest(tx: &Transaction, change: &Change) -> Result<Option<(Value, String, String)>> {
    let mut query =
        tx.prepare_cached("SELECT value, time, device FROM change WHERE tbl = ?1 AND row = ?2 AND field = ?3 ORDER BY time DESC, device DESC LIMIT 1")?;
    let found = query.query_row([&change.table, &change.row, &change.field], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?))).optional()?;
    found.map(|(value, time, device)| Ok((serde_json::from_str(&value)?, time, device))).transpose()
}

/// Adds a change to the log, and puts its value in the table if nothing later is known.
fn record(tx: &Transaction, logged: &Logged) -> Result<()> {
    let Logged { change, time, device } = logged;
    let is_latest = latest(tx, change)?.is_none_or(|(_, t, d)| (time, device) > (&t, &d));
    tx.prepare_cached("INSERT OR IGNORE INTO change (tbl, row, field, value, time, device) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?.execute(params![
        change.table,
        change.row,
        change.field,
        change.value.to_string(),
        time,
        device
    ])?;
    if is_latest {
        apply(tx, change)?;
    }
    Ok(())
}

/// Puts the latest value of each of these fields in the table, from the log.
fn replay(tx: &Transaction, table: &str, fields: &[&str]) -> Result<()> {
    let mut query = tx.prepare("SELECT row, value FROM change WHERE tbl = ?1 AND field = ?2 ORDER BY time, device")?;
    for field in fields {
        let rows: Vec<(String, String)> = query.query_map([table, field], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (row, value) in rows {
            apply(tx, &Change::new(table, &row, field, serde_json::from_str::<Value>(&value)?))?;
        }
    }
    Ok(())
}

/// Writes a value in its column, if it has one.
fn apply(tx: &Transaction, change: &Change) -> Result<()> {
    // Only names from COLUMNS end up in the SQL below.
    let column =
        COLUMNS.iter().find(|(table, _)| *table == change.table).and_then(|(table, fields)| Some((table, fields.iter().find(|f| **f == change.field)?)));
    if let Some((table, field)) = column {
        let value = match &change.value {
            Value::Null => Sql::Null,
            Value::Bool(yes) => Sql::Integer(*yes as i64),
            Value::Number(number) => number.as_i64().map_or(Sql::Null, Sql::Integer),
            Value::String(text) => Sql::Text(text.clone()),
            other => Sql::Text(other.to_string()),
        };
        tx.prepare_cached(&format!("INSERT INTO {table} (id, {field}) VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE SET {field} = ?2"))?
            .execute(params![change.row, value])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
