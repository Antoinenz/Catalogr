//! What was on a drive's volumes: the names, sizes and dates of the files, never what is in them.
//!
//! A list is kept compressed, under its hash, so a list that hasn't changed is the same file on every
//! computer. The record that points to it says which drive and volume it is from and when it was made.
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::PathBuf,
};

use anyhow::{Context, Result, ensure};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};

use crate::{Change, Contents, Drive, Event, EventKind, IdKind, Library, add_event, date_text, hash, new_id};

/// How many lists of one volume are kept. A volume that was written over keeps its last one.
const KEPT: usize = 5;
/// A list unpacks to no more than this, whatever a file from elsewhere says.
const LARGEST: u64 = 1 << 30;

/// One file or folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// From the top of the volume, with `/` between the parts.
    pub path: String,
    pub folder: bool,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: i64,
}

/// What a walk over one volume found.
#[derive(Clone, Debug, Default)]
pub struct Walked {
    pub entries: Vec<Entry>,
    /// Folders that couldn't be read.
    pub unread: u64,
}

/// The record of one list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileList {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub drive: String,
    /// The IDs of the volume, with spaces between them.
    pub volume: String,
    /// The volume's name.
    pub name: String,
    /// When it was made, such as `2026-12-22T21:05:00`.
    pub taken: String,
    pub files: u64,
    pub folders: u64,
    /// The size of all the files together.
    pub bytes: u64,
    pub unread: u64,
    pub hash: String,
}

impl FileList {
    fn is_of(&self, ids: &[String], name: &str) -> bool {
        let mut mine = self.volume.split(' ').filter(|id| !id.is_empty()).peekable();
        if mine.peek().is_none() {
            return ids.is_empty() && self.name == name;
        }
        mine.any(|mine| ids.iter().any(|id| id == mine))
    }
}

/// How two lists of a volume differ, counting files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Difference {
    pub added: u64,
    pub removed: u64,
    pub changed: u64,
}

/// What came of taking in a walk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub files: u64,
    pub bytes: u64,
    /// `None` for the first list of a volume.
    pub difference: Option<Difference>,
    pub emptied: bool,
}

pub fn encode(entries: &[Entry]) -> Result<Vec<u8>> {
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    for entry in sorted {
        // A path is last, since it may hold anything but a zero.
        let kind = if entry.folder { 'd' } else { 'f' };
        write!(out, "{kind}\t{}\t{}\t{}\0", entry.size, entry.modified, entry.path.replace('\0', ""))?;
    }
    Ok(out.finish()?)
}

pub fn decode(bytes: &[u8]) -> Result<Vec<Entry>> {
    let mut plain = vec![];
    GzDecoder::new(bytes).take(LARGEST).read_to_end(&mut plain).context("the list of files is damaged")?;
    ensure!((plain.len() as u64) < LARGEST, "the list of files is too large");
    let records = plain.split(|b| *b == 0).filter(|record| !record.is_empty());
    records
        .map(|record| {
            let record = String::from_utf8_lossy(record);
            let mut parts = record.splitn(4, '\t');
            let entry = (|| {
                let folder = match parts.next()? {
                    "d" => true,
                    "f" => false,
                    _ => return None,
                };
                let (size, modified) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
                Some(Entry { folder, size, modified, path: parts.next()?.to_string() })
            })();
            entry.context("the list of files is damaged")
        })
        .collect()
}

/// Some filesystems keep the local time, which reads differently after a change of time zone or of
/// system. Such a difference is a whole number of quarter hours, give or take FAT's two seconds.
fn same_time(a: i64, b: i64) -> bool {
    let apart = a.abs_diff(b);
    apart <= 26 * 3600 && (apart % 900 <= 2 || apart % 900 >= 898)
}

/// Both sorted by path, as [`decode`] gives them.
pub fn compare(before: &[Entry], after: &[Entry]) -> Difference {
    let mut before = before.iter().filter(|e| !e.folder).peekable();
    let mut after = after.iter().filter(|e| !e.folder).peekable();
    let mut difference = Difference::default();
    loop {
        match (before.peek(), after.peek()) {
            (Some(a), Some(b)) if a.path == b.path => {
                if a.size != b.size || !same_time(a.modified, b.modified) {
                    difference.changed += 1;
                }
                before.next();
                after.next();
            }
            (Some(a), Some(b)) if a.path < b.path => {
                difference.removed += 1;
                before.next();
            }
            (_, Some(_)) => {
                difference.added += 1;
                after.next();
            }
            (Some(_), None) => {
                difference.removed += 1;
                before.next();
            }
            (None, None) => return difference,
        }
    }
}

/// "1,204 files".
pub fn count(number: u64, what: &str) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped} {what}{}", if number == 1 { "" } else { "s" })
}

/// "30 files added, 2 removed", or nothing if nothing did.
pub fn difference_text(difference: Difference) -> String {
    let parts = [(difference.added, "added"), (difference.removed, "removed"), (difference.changed, "changed")];
    let mut said = vec![];
    for (number, what) in parts.into_iter().filter(|(number, _)| *number > 0) {
        // Only the first says what is being counted.
        let number = if said.is_empty() { count(number, "file") } else { count(number, "").trim().trim_end_matches('s').to_string() };
        said.push(format!("{number} {what}"));
    }
    said.join(", ")
}

impl Library {
    /// The folder the lists are in.
    pub fn lists_folder(&self) -> PathBuf {
        self.folder().join("lists")
    }

    fn list_path(&self, hash: &str) -> Option<PathBuf> {
        let is_hash = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        is_hash.then(|| self.lists_folder().join(hash))
    }

    /// The files in a list. `None` if it hasn't arrived from the server yet.
    pub fn entries(&self, list: &FileList) -> Result<Option<Vec<Entry>>> {
        match self.list_path(&list.hash).map(fs::read) {
            Some(Ok(bytes)) => decode(&bytes).map(Some),
            _ => Ok(None),
        }
    }

    pub(crate) fn keep_list(&self, bytes: &[u8]) -> Result<String> {
        let hash = hash(bytes);
        let path = self.list_path(&hash).context("not a hash")?;
        if !path.exists() {
            fs::create_dir_all(self.lists_folder())?;
            let unfinished = path.with_extension("part");
            fs::write(&unfinished, bytes).and_then(|()| fs::rename(&unfinished, &path)).with_context(|| format!("can't save {}", path.display()))?;
        }
        Ok(hash)
    }

    /// Takes in what a walk found on one volume of a drive, at a moment such as
    /// `2026-12-22T21:05:00`, and writes in the history what it says happened. Nothing here can be
    /// undone, since nobody did it in the app.
    pub fn add_list(&mut self, drive: &str, ids: &[String], name: &str, mut walked: Walked, taken: &str) -> Result<Listed> {
        walked.entries.sort_by(|a, b| a.path.cmp(&b.path));
        let entries = &walked.entries;
        let files = entries.iter().filter(|e| !e.folder).count() as u64;
        let bytes: u64 = entries.iter().filter(|e| !e.folder).map(|e| e.size).sum();
        let day = taken.split('T').next().unwrap_or(taken).to_string();

        let contents = self.contents()?;
        let lists: Vec<&FileList> = contents.lists.iter().filter(|l| l.drive == drive).collect();
        let previous = lists.iter().copied().find(|l| l.is_of(ids, name));
        let before = match previous {
            Some(list) => self.entries(list)?,
            None => None,
        };
        let difference = before.as_ref().map(|before| compare(before, entries));
        // A list from another computer may not be here yet. Then only the totals can be compared.
        let unchanged = match (difference, previous) {
            (Some(difference), _) => difference == Difference::default(),
            (None, Some(list)) => (list.files, list.bytes) == (files, bytes),
            (None, None) => false,
        };
        let emptied = files == 0 && previous.is_some_and(|l| l.files > 0);

        let hash = self.keep_list(&encode(entries)?)?;
        // Looked at again and found the same, or with only folders and times different, is the same list
        // seen on a later day.
        let id = match previous {
            Some(list) if unchanged => list.id.clone(),
            _ => new_id(),
        };
        let folders = entries.len() as u64 - files;
        let list = FileList {
            id: id.clone(),
            drive: drive.into(),
            volume: ids.join(" "),
            name: name.into(),
            taken: taken.into(),
            files,
            folders,
            bytes,
            unread: walked.unread,
            hash,
        };
        let mut changes = add_list_changes(&list);

        let note = match (previous, difference) {
            (None, _) => Some((EventKind::Checked, format!("First list of its files: {}, {}", count(files, "file"), crate::size_text(bytes)))),
            _ if unchanged => None,
            (Some(before), _) if emptied => Some((EventKind::Emptied, format!("All {} are gone", count(before.files, "file")))),
            (Some(before), difference) => {
                let since = date_text(before.taken.split('T').next().unwrap_or_default());
                let since = if since == "Today" { "earlier today".into() } else { format!("since {since}") };
                let what = match difference {
                    Some(difference) => difference_text(difference),
                    None => format!("{} now, {} before", count(files, "file"), count(before.files, "file")),
                };
                Some((EventKind::Checked, format!("{what} {since}")))
            }
        };
        if let Some((kind, note)) = note {
            changes.extend(add_event(drive, &Event { id: new_id(), kind, date: day, note }));
        }
        changes.extend(self.old_lists(drive, ids, &list, &lists)?);
        self.record_quietly(changes)?;
        self.drop_unused_lists()?;
        Ok(Listed { files, bytes, difference, emptied })
    }

    /// The changes that let go of lists that are no longer worth keeping.
    fn old_lists(&self, drive: &str, ids: &[String], new: &FileList, lists: &[&FileList]) -> Result<Vec<Change>> {
        // The volumes that are on the drive now.
        let contents = self.contents()?;
        let current: Vec<String> = contents
            .drives
            .iter()
            .filter(|d| d.id == drive)
            .flat_map(|d| d.idents.iter().filter(|i| i.kind == IdKind::Volume).map(|i| i.value.clone()))
            .chain(ids.iter().cloned())
            .collect();
        let mut drop = vec![];
        let mut kept: Vec<(&str, usize)> = vec![(&new.volume, 1)];
        // Newest first.
        for list in lists.iter().filter(|l| l.id != new.id) {
            let ids: Vec<String> = list.volume.split(' ').map(String::from).collect();
            let group = if list.is_of(&new.volume.split(' ').map(String::from).collect::<Vec<_>>(), &new.name) { &new.volume } else { &list.volume };
            let limit = if ids.iter().any(|id| current.contains(id)) { KEPT } else { 1 };
            let at = match kept.iter().position(|(volume, _)| *volume == group.as_str()) {
                Some(at) => at,
                None => {
                    kept.push((group.as_str(), 0));
                    kept.len() - 1
                }
            };
            kept[at].1 += 1;
            if kept[at].1 > limit {
                drop.push(crate::delete("file_list", &list.id));
            }
        }
        Ok(drop)
    }

    /// Removes the files of lists that no record points to any more.
    pub fn drop_unused_lists(&self) -> Result<()> {
        let used: HashSet<String> = self.list_hashes()?.into_iter().collect();
        let Ok(files) = fs::read_dir(self.lists_folder()) else { return Ok(()) };
        for file in files.flatten() {
            // Only whole lists. One with another name may be half way here from the server.
            if file.file_name().to_str().is_some_and(|name| !used.contains(name) && self.list_path(name).is_some()) {
                // Left for next time if it can't be.
                _ = fs::remove_file(file.path());
            }
        }
        Ok(())
    }

    /// The hashes of the lists that are being kept.
    pub fn list_hashes(&self) -> Result<Vec<String>> {
        let mut hashes: Vec<String> = self.contents()?.lists.into_iter().map(|l| l.hash).filter(|h| self.list_path(h).is_some()).collect();
        hashes.sort();
        hashes.dedup();
        Ok(hashes)
    }
}

impl Contents {
    /// The newest list of each volume that is on a drive now, the newest first.
    pub fn current_lists(&self, drive: &str) -> Vec<&FileList> {
        let volumes: Vec<&str> = self.drives.iter().filter(|d| d.id == drive).flat_map(|d| d.read(IdKind::Volume)).collect();
        let mut current: Vec<&FileList> = vec![];
        for list in self.lists.iter().filter(|l| l.drive == drive) {
            let ids: Vec<String> = list.volume.split(' ').filter(|id| !id.is_empty()).map(String::from).collect();
            // A volume that was written over is history.
            let there = volumes.is_empty() || ids.is_empty() || ids.iter().any(|id| volumes.contains(&id.as_str()));
            if there && !current.iter().any(|newer| newer.is_of(&ids, &list.name)) {
                current.push(list);
            }
        }
        current
    }

    /// The last day a drive was checked: by hand, or by listing its files.
    pub fn last_checked<'a>(&'a self, drive: &'a Drive) -> Option<&'a str> {
        let listed = self.lists.iter().filter(|l| l.drive == drive.id).filter_map(|l| l.taken.split('T').next()).max();
        drive.last_checked().max(listed)
    }
}

pub fn add_list_changes(list: &FileList) -> Vec<Change> {
    let change = |field, value: serde_json::Value| Change::new("file_list", &list.id, field, value);
    vec![
        change("drive", list.drive.clone().into()),
        change("volume", list.volume.clone().into()),
        change("name", list.name.clone().into()),
        change("taken", list.taken.clone().into()),
        change("files", list.files.into()),
        change("folders", list.folders.into()),
        change("bytes", list.bytes.into()),
        change("unread", list.unread.into()),
        change("hash", list.hash.clone().into()),
        change("deleted", false.into()),
    ]
}
