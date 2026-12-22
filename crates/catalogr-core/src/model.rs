//! What a library holds.
use serde::{Deserialize, Serialize};

macro_rules! words {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $word:literal),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default, Serialize, Deserialize)]
        pub enum $name { #[default] $(#[serde(rename = $word)] $variant),* }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$variant),*];

            pub fn word(self) -> &'static str {
                match self { $($name::$variant => $word),* }
            }

            pub fn from_word(word: &str) -> Option<Self> {
                match word { $($word => Some($name::$variant),)* _ => None }
            }
        }
    };
}

words!(Kind {
    HardDrive = "hard-drive",
    Ssd = "ssd",
    Stick = "usb-stick",
    Sd = "sd",
    MicroSd = "microsd",
    Adapter = "adapter",
    Other = "other",
});

words!(State {
    InUse = "in-use",
    DoesntMount = "doesnt-mount",
    Lost = "lost",
    GivenAway = "given-away",
});

words!(EventKind {
    Note = "note",
    Added = "added",
    Checked = "checked",
    Formatted = "formatted",
    Emptied = "emptied",
    Erased = "erased",
    Moved = "moved",
    Failed = "failed",
});

words!(
    /// Something read from a drive. Most help to know it again: a disk serial is the disk's own, not
    /// its case's, a volume ID changes when the drive is formatted, and a size is the exact number of
    /// bytes. The filesystem and the volume's name only say what was on it.
    IdKind {
        UsbSerial = "usb-serial",
        DiskSerial = "disk-serial",
        CardSerial = "card-serial",
        Volume = "volume",
        Size = "size",
        Filesystem = "filesystem",
        VolumeName = "volume-name",
    }
);

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::InUse => "In use",
            State::DoesntMount => "Doesn't mount",
            State::Lost => "Lost",
            State::GivenAway => "Given away",
        }
    }
}

impl EventKind {
    pub fn name(self) -> &'static str {
        match self {
            EventKind::Note => "Note",
            EventKind::Added => "Added",
            EventKind::Checked => "Checked",
            EventKind::Formatted => "Formatted",
            EventKind::Emptied => "Emptied",
            EventKind::Erased => "Erased",
            EventKind::Moved => "Moved",
            EventKind::Failed => "Failed a check",
        }
    }
}

impl Kind {
    pub fn is_card(self) -> bool {
        matches!(self, Kind::Sd | Kind::MicroSd)
    }

    /// Whether it can go in the card case.
    pub fn fits_a_case(self) -> bool {
        self.is_card() || self == Kind::Adapter
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::HardDrive => "Hard drive",
            Kind::Ssd => "SSD",
            Kind::Stick => "USB stick",
            Kind::Sd => "SD card",
            Kind::MicroSd => "microSD card",
            Kind::Adapter => "Adapter",
            Kind::Other => "Other",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Kind::HardDrive => "Hard drives",
            Kind::Ssd => "SSDs",
            Kind::Stick => "USB sticks",
            Kind::Sd => "SD cards",
            Kind::MicroSd => "microSD cards",
            Kind::Adapter => "Adapters",
            Kind::Other => "Other",
        }
    }
}

/// A position in the case, written `L2a` or, for the recesses below it, `L2a.1` and `L2a.2`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Slot {
    pub right: bool,
    pub row: u8,
    pub col: u8,
    /// 0 for the SD slot, 1 or 2 for the recesses below it.
    pub under: u8,
}

impl Slot {
    pub const fn new(right: bool, row: u8, col: u8, under: u8) -> Self {
        Self { right, row, col, under }
    }

    pub fn parse(code: &str) -> Option<Self> {
        let (position, under) = code.split_once('.').unwrap_or((code, "0"));
        let [side, row, col] = position.as_bytes() else { return None };
        let right = matches!(side, b'R').then_some(true).or_else(|| matches!(side, b'L').then_some(false))?;
        let slot = Self::new(right, row.checked_sub(b'1')?, col.checked_sub(b'a')?, under.parse().ok()?);
        (slot.row < 3 && slot.col < 2 && slot.under < 3 && slot.code() == code).then_some(slot)
    }

    pub fn code(self) -> String {
        let side = if self.right { 'R' } else { 'L' };
        let position = format!("{side}{}{}", self.row + 1, (b'a' + self.col) as char);
        if self.under == 0 { position } else { format!("{position}.{}", self.under) }
    }

    /// Every slot in the case, the ones on top before the recesses.
    pub fn all() -> impl Iterator<Item = Slot> {
        let columns = move |under| (0..12).map(move |n| Slot::new(n >= 6, n % 6 / 2, n % 2, under));
        columns(0).chain((0..12).flat_map(move |n| [1, 2].map(|under| Slot::new(n >= 6, n % 6 / 2, n % 2, under))))
    }

    pub fn takes(self, kind: Kind) -> bool {
        if self.under > 0 { kind == Kind::MicroSd } else { matches!(kind, Kind::Sd | Kind::Adapter) }
    }

    pub fn describe(self) -> String {
        let side = if self.right { "right" } else { "left" };
        let under = if self.under > 0 { ", underneath" } else { "" };
        format!("{side} side, row {}{under}", self.row + 1)
    }

    /// The same for a screen reader, which can't see which of the two in a row it is.
    pub fn spoken(self) -> String {
        let side = if self.right { "right" } else { "left" };
        let under = if self.under > 0 { format!(", underneath {}", self.under) } else { String::new() };
        format!("{side} side, row {}, slot {}{under}", self.row + 1, self.col + 1)
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Drive {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// In bytes, as printed on the drive.
    pub size: Option<u64>,
    pub description: String,
    pub notes: String,
    pub serial: String,
    pub model: String,
    /// The ID of the place it is kept in.
    pub place: Option<String>,
    pub slot: Option<Slot>,
    /// Where it is now, if that isn't its place.
    pub now_in: String,
    /// The hash of its picture.
    pub picture: Option<String>,
    pub state: State,
    /// Its files aren't listed when it is plugged in.
    pub no_list: bool,
    /// Newest first.
    pub history: Vec<Event>,
    /// What has been read from it while it was plugged in.
    pub idents: Vec<Ident>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Ident {
    pub kind: IdKind,
    pub value: String,
    /// The first and the last day it was seen.
    pub first: String,
    pub last: String,
}

impl Drive {
    /// Cards are often named after their model, so the size is part of what people call them.
    pub fn title(&self) -> String {
        match self.size {
            Some(size) if self.kind.is_card() => format!("{} {}", self.name, size_text(size)),
            _ => self.name.clone(),
        }
    }

    pub fn is_out(&self) -> bool {
        !self.now_in.is_empty()
    }

    pub fn last_checked(&self) -> Option<&str> {
        self.history.iter().find(|e| e.kind == EventKind::Checked).map(|e| e.date.as_str())
    }

    /// What has been read from it of one kind, such as its filesystems.
    pub fn read(&self, kind: IdKind) -> impl Iterator<Item = &str> {
        self.idents.iter().filter(move |i| i.kind == kind).map(|i| i.value.as_str())
    }

    /// Whether every word of the query is somewhere in the drive's own details.
    pub fn matches(&self, query: &str) -> bool {
        let size = self.size.map(size_text).unwrap_or_default();
        let mut text: Vec<&str> = vec![&self.name, &self.description, &self.notes, &self.serial, &self.model, &self.now_in, &size, self.kind.name()];
        text.extend(self.read(IdKind::VolumeName).chain(self.read(IdKind::Filesystem)));
        let text = text.join("\n").to_lowercase();
        query.to_lowercase().split_whitespace().all(|word| text.contains(word))
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Event {
    pub id: String,
    pub kind: EventKind,
    /// `2026-12-21`, or only `2026-08` or `2024` when that is all that is known.
    pub date: String,
    pub note: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Place {
    pub id: String,
    pub name: String,
    /// The template of a card case. A drawer or a shelf has none.
    pub layout: Option<String>,
}

/// The case with two halves, three rows, two columns and two recesses under every slot.
pub const CASE_LAYOUT: &str = "sd-12-microsd-24";

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SavedName {
    pub id: String,
    pub name: String,
}

/// A size as makers print it, in powers of ten.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [(&str, u64); 4] = [("TB", 1_000_000_000_000), ("GB", 1_000_000_000), ("MB", 1_000_000), ("KB", 1000)];
    let Some((unit, one)) = UNITS.into_iter().find(|(_, one)| bytes >= *one) else {
        return if bytes == 1 { "1 byte".into() } else { format!("{bytes} bytes") };
    };
    let number = format!("{:.1}", bytes as f64 / one as f64);
    format!("{} {unit}", number.strip_suffix(".0").unwrap_or(&number))
}

/// Reads "64 GB", "64gb", "1.5 TB" or "64", which means gigabytes.
pub fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase().replace(',', ".");
    let split = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let one = match unit.trim() {
        "tb" | "t" => 1e12,
        "" | "gb" | "g" => 1e9,
        "mb" | "m" => 1e6,
        "kb" | "k" => 1e3,
        _ => return None,
    };
    let bytes = number.parse::<f64>().ok()? * one;
    (1. ..1e18).contains(&bytes).then_some(bytes.round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_have_a_code() {
        for code in ["L1a", "R3b", "L2a.1", "R1b.2"] {
            assert_eq!(Slot::parse(code).unwrap().code(), code);
        }
        for wrong in ["", "L", "X1a", "L4a", "L0a", "L1c", "L1a.3", "L1a.0", "L1a.", "L1a.1.1", "é1a"] {
            assert_eq!(Slot::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn sizes_read_the_way_people_write_them() {
        for (text, shown) in
            [("64 GB", "64 GB"), ("64gb", "64 GB"), ("64", "64 GB"), ("1.5 TB", "1.5 TB"), ("1,5tb", "1.5 TB"), ("512 MB", "512 MB"), ("1000 GB", "1 TB")]
        {
            assert_eq!(size_text(parse_size(text).unwrap()), shown);
        }
        for wrong in ["", "GB", "big", "64 cats", "0", "-1 GB", "1.2.3 GB", "99999999999 TB"] {
            assert_eq!(parse_size(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn search_looks_at_every_word() {
        let drive =
            Drive { name: "Samsung EVO+".into(), kind: Kind::MicroSd, size: Some(64_000_000_000), description: "Pi backup".into(), ..Default::default() };
        assert!(drive.matches("backup 64") && drive.matches("MICROSD evo") && drive.matches(" "));
        assert!(!drive.matches("backup 128"));
    }
}
