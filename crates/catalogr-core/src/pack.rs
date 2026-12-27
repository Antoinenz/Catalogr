//! A picture pack: a folder of product pictures with a catalogue that says which model number each
//! belongs to. The pictures are their maker's, so they are never part of the app. They are added to
//! the person's own library, from a folder or from a web server, and a drive gets its own copy of
//! the one it uses.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::{Clock, Kind, Library, Plugged, detect, is_hash, parse_size, size_fits};

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Model {
    /// The maker's model number.
    pub number: String,
    /// The product's name, without the maker's marks.
    pub name: String,
    pub kind: Kind,
    pub size: Option<u64>,
    /// The hash of its picture.
    pub picture: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pack {
    /// When it was added from a folder, as text that sorts by time. Packs added before 0.5 have none.
    #[serde(default)]
    pub added: String,
    /// It came from a web server, so a newer one from there may take its place.
    #[serde(default)]
    pub downloaded: bool,
    pub models: Vec<Model>,
}

#[derive(Debug, PartialEq, Default)]
pub struct PackImport {
    pub models: usize,
    pub pictures: usize,
}

/// The views of a product, the best for a small picture first.
const VIEWS: [&str; 10] = ["front", "closed", "product", "hero", "top", "angled", "open", "perspective", "left", "right"];

fn rank(view: &str) -> usize {
    VIEWS.iter().position(|v| *v == view).unwrap_or(VIEWS.len())
}

/// The makers whose drives can be told apart: the words that name one, and its USB vendor IDs.
/// The first is also who a product belongs to when its name says nobody.
const MAKERS: [(&str, &[&str], &[u16]); 10] = [
    ("SanDisk", &["sandisk", "wd", "western"], &[0x0781, 0x1058]),
    ("Samsung", &["samsung"], &[0x04e8]),
    ("Lexar", &["lexar"], &[0x21c4, 0x05dc]),
    ("Kingston", &["kingston"], &[0x0951]),
    ("Transcend", &["transcend"], &[0x8564]),
    ("Crucial", &["crucial"], &[0x0634]), // writing-ok: the maker
    ("Seagate", &["seagate"], &[0x0bc2]),
    ("LaCie", &["lacie"], &[0x059f]),
    ("Toshiba", &["toshiba"], &[0x0480]),
    ("Apacer", &["apacer"], &[]),
];

impl Model {
    fn maker_index(&self) -> usize {
        named_maker(&self.name).unwrap_or(0)
    }

    /// Who makes it, going by its name.
    pub fn maker(&self) -> &'static str {
        MAKERS[self.maker_index()].0
    }
}

/// The first maker a piece of text names.
fn named_maker(text: &str) -> Option<usize> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).find_map(|word| MAKERS.iter().position(|(_, names, _)| names.contains(&word)))
}

fn maker_of(plugged: &Plugged) -> Option<usize> {
    let by_id = plugged.vendor_id.and_then(|id| MAKERS.iter().position(|(.., ids)| ids.contains(&id)));
    by_id.or_else(|| named_maker(&format!("{} {}", plugged.maker, plugged.product)))
}

/// Lower case words without the things that every product's name has.
fn words(name: &str) -> Vec<String> {
    const FILLER: [&str; 15] = ["usb", "flash", "drive", "memory", "card", "portable", "ssd", "pssd", "gen1", "gen2", "type", "type-c", "usb-c", "with", "for"];
    name.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '.'))
        .filter(|word| !word.is_empty() && !FILLER.contains(word) && !MAKERS.iter().any(|(_, names, _)| names.contains(word)))
        // Versions such as "3.2", sizes such as "128gb" and codes such as "55ae" are not part of a name.
        .filter(|word| !word.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(str::to_string)
        .collect()
}

fn plain_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !matches!(c, '\u{ae}' | '\u{2122}' | '\u{a9}')).collect();
    // The size is shown on its own, so " - 128GB V2" at the end goes.
    let name = name.split(" - ").next().unwrap_or_default();
    let is_size = |word: &str| word.ends_with("GB") && parse_size(word).is_some() || word.ends_with("TB") && parse_size(word).is_some();
    name.split_whitespace().filter(|word| !is_size(word.trim_end_matches(','))).collect::<Vec<_>>().join(" ")
}

impl Pack {
    /// The pack that was added to a library, or an empty one.
    pub fn open(library: &Path) -> Pack {
        fs::read(library.join("models").join("models.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Where a library keeps one of the pack's pictures. Hashes come from other computers too, so
    /// anything that isn't one has no path.
    pub fn picture_path(library: &Path, hash: &str) -> Option<PathBuf> {
        is_hash(hash).then(|| library.join("models").join(hash))
    }

    /// Makes this the library's pack. Its pictures go in first.
    pub fn save(&self, library: &Path) -> Result<()> {
        let into = library.join("models");
        fs::create_dir_all(&into).with_context(|| format!("can't create {}", into.display()))?;
        let index = into.join("models.json");
        let unfinished = into.join("models.part");
        fs::write(&unfinished, serde_json::to_vec(self)?)
            .and_then(|()| fs::rename(&unfinished, &index))
            .with_context(|| format!("can't save {}", index.display()))
    }

    /// Whether this pack, offered by a web server, should take the place of the library's. A pack
    /// somebody added themselves stays.
    pub fn replaces(&self, here: &Pack) -> bool {
        !self.is_empty() && (here.is_empty() || here.downloaded && self.added > here.added)
    }

    /// The hashes of its pictures.
    pub fn pictures(&self) -> Vec<String> {
        let all: BTreeSet<&String> = self.models.iter().map(|m| &m.picture).collect();
        all.into_iter().cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    /// The model with a number, however it is typed. A number without its last part, which is the
    /// region or colour, is enough if only one model starts that way.
    pub fn find(&self, number: &str) -> Option<&Model> {
        let number = number.trim().to_uppercase();
        if number.len() < 6 {
            return None;
        }
        if let Some(model) = self.models.iter().find(|m| m.number.to_uppercase() == number) {
            return Some(model);
        }
        let mut starting = self.models.iter().filter(|m| m.number.to_uppercase().starts_with(&format!("{number}-")));
        let first = starting.next()?;
        starting.all(|m| m.picture == first.picture).then_some(first)
    }

    /// The models a plugged-in drive could be, going by the name and size it reports. Card readers
    /// report nothing about the card, so there is nothing to go on for those.
    pub fn guess(&self, plugged: &Plugged) -> Vec<&Model> {
        let wanted = words(&plugged.product);
        let Some(maker) = maker_of(plugged).filter(|_| plugged.connection == detect::Connection::Usb && !wanted.is_empty()) else {
            return vec![];
        };
        let fits = |m: &&Model| !m.kind.is_card() && m.maker_index() == maker && m.size.is_none_or(|size| size_fits(size, plugged.size));
        let scored = self.models.iter().filter(fits).filter_map(|model| {
            let has = words(&model.name);
            wanted.iter().all(|w| has.contains(w)).then(|| (has.len() - wanted.len(), model))
        });
        let scored: Vec<_> = scored.collect();
        let best = scored.iter().map(|(extra, _)| *extra).min();
        scored.into_iter().filter(|(extra, _)| Some(*extra) == best).map(|(_, model)| model).collect()
    }

    /// The one model a drive is, when everything it could be looks the same.
    pub fn sure(&self, plugged: &Plugged) -> Option<&Model> {
        let found = self.guess(plugged);
        let first = *found.first()?;
        found.iter().all(|m| m.picture == first.picture).then_some(first)
    }

    /// Who makes the products of a type and size, and of the other sort of card for a card, since
    /// a reader can't tell the two apart. In the order they are listed.
    pub fn makers(&self, kind: Kind, size: Option<u64>) -> Vec<&'static str> {
        let other = if kind == Kind::Sd { Kind::MicroSd } else { Kind::Sd };
        let mut found = self.search("", kind, size);
        if kind.is_card() {
            found.extend(self.search("", other, size));
        }
        MAKERS.iter().map(|(name, ..)| *name).filter(|name| found.iter().any(|m| m.maker() == *name)).collect()
    }

    /// Whether a query is only a maker's name, which narrows the choice without replacing it.
    pub fn is_maker(query: &str) -> bool {
        MAKERS.iter().any(|(name, ..)| name.eq_ignore_ascii_case(query.trim()))
    }

    /// For choosing by hand: models whose name or number has every word of the query. Without a
    /// query, or with only a maker's name, the ones of the drive's type and size.
    pub fn search(&self, query: &str, kind: Kind, size: Option<u64>) -> Vec<&Model> {
        let query = query.trim().to_lowercase();
        let sort = |m: &&Model| m.kind == kind;
        let maker = MAKERS.iter().position(|(name, ..)| name.eq_ignore_ascii_case(&query));
        let mut found: Vec<&Model> = self
            .models
            .iter()
            .filter(|m| {
                if query.is_empty() || maker.is_some() {
                    maker.is_none_or(|maker| m.maker_index() == maker)
                        && sort(m)
                        && size.is_none_or(|size| m.size.is_none_or(|own| size_fits(own, size) || own == size))
                } else {
                    let text = format!("{} {} {}", m.name, m.number, m.size.map(crate::size_text).unwrap_or_default()).to_lowercase();
                    query.split_whitespace().all(|word| text.contains(word))
                }
            })
            .collect();
        // The drive's own type first, and the cards made for factories and shops after the rest. Then
        // by maker, in the order above.
        let trade = |m: &Model| m.name.contains("Industrial") || m.name.contains("Commercial");
        found.sort_by(|a, b| {
            (!sort(a), trade(a), a.maker_index(), &a.name, a.size, &a.number).cmp(&(!sort(b), trade(b), b.maker_index(), &b.name, b.size, &b.number))
        });
        found
    }
}

impl Library {
    /// Reads a pack's `catalog.sqlite` and copies the best picture of each model into the library.
    /// `prepare` makes a picture ready to be kept, which is a matter for the app.
    pub fn add_pack(folder: &Path, library: &Path, prepare: impl Fn(&[u8]) -> Result<Vec<u8>>) -> Result<PackImport> {
        let catalog = folder.join("catalog.sqlite");
        ensure!(catalog.is_file(), "{} has no catalog.sqlite", folder.display());
        let db = Connection::open_with_flags(&catalog, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut query = db
            .prepare("SELECT model_number, product_name, section, capacity, view, local_path FROM images ORDER BY model_number, local_path")
            .context("the catalogue isn't laid out as expected")?;
        let mut best: BTreeMap<String, (usize, String, Kind, Option<u64>, String)> = BTreeMap::new();
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            let text = |ix| r.get::<_, Option<String>>(ix).map(Option::unwrap_or_default);
            let (number, section, path) = (text(0)?, text(2)?, text(5)?);
            let kind = match section.as_str() {
                "usb-flash-drives" => Kind::Stick,
                "external-ssd" => Kind::Ssd,
                "memory-cards/microsd-cards" => Kind::MicroSd,
                "memory-cards/sd-cards" => Kind::Sd,
                _ => continue,
            };
            let rank = rank(&text(4)?);
            // A path in a catalogue from somewhere else must stay inside its folder.
            let inside = Path::new(&path).components().all(|c| matches!(c, Component::Normal(_)));
            if !number.is_empty() && inside && best.get(&number).is_none_or(|(old, ..)| rank < *old) {
                best.insert(number, (rank, plain_name(&text(1)?), kind, parse_size(&text(3)?), path));
            }
        }
        ensure!(!best.is_empty(), "the catalogue lists no pictures");

        let into = library.join("models");
        fs::create_dir_all(&into).with_context(|| format!("can't create {}", into.display()))?;
        let mut made: HashMap<String, String> = HashMap::new();
        let mut pack = Pack { added: Clock::default().now(), ..Default::default() };
        for (number, (_, name, kind, size, path)) in best {
            let picture = match made.get(&path) {
                Some(hash) => hash.clone(),
                None => {
                    let bytes = fs::read(folder.join(&path)).with_context(|| format!("can't read {path}"))?;
                    let bytes = prepare(&bytes).with_context(|| format!("{path} can't be used"))?;
                    let hash = crate::hash(&bytes);
                    let file = into.join(&hash);
                    if !file.exists() {
                        fs::write(&file, &bytes).with_context(|| format!("can't save {}", file.display()))?;
                    }
                    made.insert(path, hash.clone());
                    hash
                }
            };
            pack.models.push(Model { number, name, kind, size, picture });
        }
        let done = PackImport { models: pack.models.len(), pictures: made.len() };
        pack.save(library)?;
        Ok(done)
    }

    /// Copies a model's picture to the library's own, so that it goes wherever the drive goes.
    pub fn use_model_picture(&self, model: &Model) -> Result<String> {
        let path = self.folder().join("models").join(&model.picture);
        ensure!(self.picture_path(&model.picture).is_some(), "not a picture hash");
        self.add_picture(&fs::read(&path).with_context(|| format!("can't read {}", path.display()))?)
    }
}

#[cfg(test)]
mod tests;
