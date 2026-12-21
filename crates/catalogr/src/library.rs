//! A made-up library, the same one as in the mockups. The real records come with catalogr-core in M1.
use gpui_kit::SharedString;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    HardDrive,
    Stick,
    Sd,
    MicroSd,
    Adapter,
}

impl Kind {
    pub const TABLE: [Kind; 4] = [Kind::HardDrive, Kind::Stick, Kind::Sd, Kind::MicroSd];

    pub fn plural(self) -> &'static str {
        match self {
            Kind::HardDrive => "Hard drives",
            Kind::Stick => "USB sticks",
            Kind::Sd => "SD cards",
            Kind::MicroSd => "microSD cards",
            Kind::Adapter => "Adapters",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::HardDrive => "Hard drive",
            Kind::Stick => "USB stick",
            Kind::Sd => "SD card",
            Kind::MicroSd => "microSD card",
            Kind::Adapter => "Adapter",
        }
    }
}

/// A position in the case. `under` is 0 for the SD slot and 1 or 2 for the recesses below it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Slot {
    pub right: bool,
    pub row: u8,
    pub col: u8,
    pub under: u8,
}

impl Slot {
    pub const fn new(right: bool, row: u8, col: u8, under: u8) -> Self {
        Self { right, row, col, under }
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

#[derive(Clone, Debug)]
pub struct Drive {
    pub kind: Kind,
    pub name: SharedString,
    pub size: &'static str,
    pub what: SharedString,
    pub picture: Option<&'static str>,
    pub slot: Option<Slot>,
    /// Where it is now, if that isn't its place.
    pub now_in: Option<&'static str>,
    pub checked: &'static str,
    pub broken: bool,
    pub facts: &'static [(&'static str, &'static str)],
    pub files: &'static str,
    pub folders: &'static [(&'static str, &'static str)],
    pub events: &'static [(&'static str, &'static str)],
}

impl Drive {
    fn new(kind: Kind, name: &'static str, size: &'static str, what: &'static str) -> Self {
        Self {
            kind,
            name: name.into(),
            size,
            what: what.into(),
            picture: None,
            slot: None,
            now_in: None,
            checked: "",
            broken: false,
            facts: &[],
            files: "",
            folders: &[],
            events: &[],
        }
    }

    pub fn is_card(&self) -> bool {
        matches!(self.kind, Kind::Sd | Kind::MicroSd)
    }

    /// Cards are often named after their model, so the size is part of what people call them.
    pub fn title(&self) -> SharedString {
        if self.is_card() && !self.size.is_empty() { format!("{} {}", self.name, self.size).into() } else { self.name.clone() }
    }

    pub fn spoken(&self) -> SharedString {
        let mut parts = vec![self.title().to_string()];
        if !self.what.is_empty() {
            parts.push(self.what.to_string());
        }
        if let Some(slot) = self.slot {
            parts.push(slot.spoken());
        }
        if let Some(place) = self.now_in {
            parts.push(format!("now in {place}"));
        }
        parts.join(", ").into()
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.split_whitespace().all(|word| [&*self.name, &*self.what, self.size, self.kind.name()].iter().any(|field| field.to_lowercase().contains(word)))
    }
}

pub const CASE: &str = "Card case";
pub const DRAWER: &str = "Desk drawer";

pub fn sample() -> Vec<Drive> {
    let at = |right, row, col, under| Some(Slot::new(right, row, col, under));
    let new = Drive::new;
    vec![
        Drive { slot: at(false, 0, 0, 0), picture: Some("transcend-16"), checked: "2 Dec", ..new(Kind::Sd, "Transcend", "16 GB", "Empty") },
        Drive { slot: at(false, 0, 1, 0), picture: Some("transcend-4"), checked: "2 Dec", ..new(Kind::Sd, "Transcend", "4 GB", "Empty") },
        Drive { slot: at(false, 1, 0, 0), picture: Some("toshiba-512"), checked: "2024", ..new(Kind::Sd, "Toshiba", "512 MB", "Old music") },
        Drive { slot: at(false, 1, 1, 0), picture: Some("sandisk-256"), checked: "2024", ..new(Kind::Sd, "SanDisk", "256 MB", "Old photos") },
        Drive { slot: at(false, 2, 0, 0), picture: Some("raspberry-adapter"), ..new(Kind::Adapter, "Raspberry Pi adapter", "", "Adapter") },
        Drive { slot: at(false, 2, 1, 0), picture: Some("samsung-adapter"), ..new(Kind::Adapter, "Samsung adapter", "", "Adapter") },
        Drive {
            slot: at(true, 0, 0, 0),
            picture: Some("extreme-plus-32"),
            checked: "14 Dec",
            facts: &[("Format", "FAT32"), ("Volume ID", "3A41-0F72")],
            files: "On the card",
            folders: &[("DCIM", "18.1 GB"), ("MISC", "2 MB")],
            events: &[
                ("14 Dec", "Checked on MacBook. 212 files added, none removed."),
                ("3 Oct", "Formatted in the camera."),
                ("1 Oct", "Checked on Studio PC. 1,204 files, 18.2 GB."),
            ],
            ..new(Kind::Sd, "Extreme PLUS", "32 GB", "Camera")
        },
        Drive { slot: at(true, 0, 1, 0), picture: Some("ultra-32"), checked: "14 Dec", ..new(Kind::Sd, "Ultra", "32 GB", "Camera spare") },
        Drive { slot: at(false, 1, 0, 1), picture: Some("micro-no-brand-8"), broken: true, ..new(Kind::MicroSd, "No brand", "8 GB", "Doesn't mount") },
        Drive { slot: at(false, 1, 0, 2), picture: Some("micro-apacer-16"), broken: true, ..new(Kind::MicroSd, "Apacer", "16 GB", "Doesn't mount") },
        Drive { slot: at(false, 1, 1, 1), picture: Some("micro-extreme-pro-64"), checked: "Mar", ..new(Kind::MicroSd, "Extreme PRO", "64 GB", "Dashcam") },
        Drive { slot: at(false, 2, 0, 1), picture: Some("micro-ultra-32"), checked: "Aug", ..new(Kind::MicroSd, "Ultra", "32 GB", "Pi backup") },
        Drive {
            slot: at(false, 2, 0, 2),
            picture: Some("micro-extreme-plus-128"),
            checked: "Aug",
            facts: &[("Format", "exFAT"), ("Volume ID", "68B0-41DD")],
            files: "On the card",
            folders: &[("Video", "88.1 GB"), ("Scans", "8.3 GB")],
            events: &[("27 Aug", "Checked on MacBook. 9,310 files, 96.4 GB."), ("26 Aug", "Formatted: FAT32 to exFAT."), ("26 Aug", "Added.")],
            ..new(Kind::MicroSd, "Extreme PLUS", "128 GB", "Archive")
        },
        Drive { slot: at(false, 2, 1, 1), picture: Some("micro-samsung-64"), checked: "Aug", ..new(Kind::MicroSd, "EVO+", "64 GB", "Pi backup") },
        Drive { slot: at(true, 1, 0, 1), now_in: Some("camera"), checked: "Nov", ..new(Kind::MicroSd, "EVO", "128 GB", "Empty") },
        Drive { slot: at(true, 1, 0, 2), now_in: Some("the Pi"), checked: "3 Oct", ..new(Kind::MicroSd, "Extreme", "64 GB", "Pi boot card") },
        Drive {
            checked: "Today",
            facts: &[("Used", "612 GB, 388 GB free"), ("Format", "Mac OS Extended"), ("Serial", "WX41A60K1234"), ("Enclosure", "DD20230401A1")],
            files: "48,210 files, checked today",
            folders: &[("Projects", "402 GB"), ("Footage", "188 GB"), ("Exports", "21.6 GB"), ("4 more", "0.4 GB")],
            events: &[
                ("21 Dec", "Checked on MacBook. 310 files added, 12 removed."),
                ("2 Nov", "Checked on Studio PC. No changes."),
                ("9 Jun", "Formatted: exFAT to Mac OS Extended."),
                ("8 Jun", "Added."),
            ],
            ..new(Kind::HardDrive, "Otis", "1 TB", "Video projects")
        },
        Drive { checked: "Nov", ..new(Kind::Stick, "Mabel", "64 GB", "Installers") },
        Drive { checked: "Jun", ..new(Kind::Stick, "Ines", "32 GB", "School") },
        new(Kind::Stick, "Bruno", "", ""),
        new(Kind::Stick, "Pearl", "", ""),
    ]
}
