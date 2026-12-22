//! A drive that is plugged in, and which one in the library it is.
//!
//! No single thing a drive reports is good enough. Card readers hide the card's serial number, two
//! cards can be given the same volume ID by copying one, and a format changes it. So a drive is only
//! recognised outright when the evidence can't mean anything else. Otherwise the app asks.
use std::path::PathBuf;

use crate::{Drive, IdKind, Kind};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Connection {
    #[default]
    Usb,
    /// A card in a USB reader. The serial number and names are the reader's, not the card's.
    Reader,
    /// A card in the computer's own slot.
    CardSlot,
    Other,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Volume {
    pub name: String,
    /// Changes when the drive is formatted. A card can have more than one way of writing it.
    pub ids: Vec<String>,
    pub mounted: Option<PathBuf>,
    pub free: Option<u64>,
    /// Such as `exFAT`. Empty if the system can't tell.
    pub filesystem: String,
}

/// What a computer reports about a drive.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Plugged {
    /// The system's name for it, such as `disk4` or `sdb`. Only good while it is plugged in.
    pub key: String,
    pub connection: Connection,
    pub kind: Kind,
    pub maker: String,
    pub product: String,
    pub vendor_id: Option<u16>,
    pub usb_serial: String,
    pub disk_serial: String,
    pub card_serial: String,
    pub size: u64,
    pub volumes: Vec<Volume>,
}

impl Plugged {
    /// What is worth remembering about it.
    pub fn idents(&self) -> Vec<(IdKind, String)> {
        let usb = if self.connection == Connection::Reader { "" } else { &self.usb_serial };
        let serials = [(IdKind::UsbSerial, usb), (IdKind::DiskSerial, &self.disk_serial), (IdKind::CardSerial, &self.card_serial)];
        let mut idents: Vec<_> = serials.into_iter().filter(|(_, v)| is_serial(v)).map(|(kind, v)| (kind, v.trim().to_string())).collect();
        idents.extend(self.volumes.iter().flat_map(|v| &v.ids).map(|id| (IdKind::Volume, id.clone())));
        let told = self.volumes.iter().flat_map(|v| [(IdKind::Filesystem, &v.filesystem), (IdKind::VolumeName, &v.name)]);
        for (kind, value) in told {
            let ident = (kind, value.trim().to_string());
            if !ident.1.is_empty() && !idents.contains(&ident) {
                idents.push(ident);
            }
        }
        if self.size > 0 {
            idents.push((IdKind::Size, self.size.to_string()));
        }
        idents
    }
}

/// Some makers give every unit the same number, or a placeholder.
fn is_serial(value: &str) -> bool {
    let value = value.trim();
    let first = value.chars().next();
    value.len() >= 4 && !value.chars().all(|c| Some(c) == first) && !value.starts_with("0123456789")
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Match {
    /// The ID of the drive it is.
    Known(String),
    /// It could be any of these, so the app has to ask.
    Maybe(Vec<String>),
    #[default]
    New,
}

/// Whether a drive sold as `printed` bytes can report `exact` bytes.
pub fn size_fits(printed: u64, exact: u64) -> bool {
    exact as f64 >= printed as f64 * 0.88 && exact as f64 <= printed as f64 * 1.08
}

/// The size a maker would print on a drive that reports this many bytes.
pub fn printed_size(exact: u64) -> u64 {
    const M: u64 = 1_000_000;
    const PRINTED: [u64; 27] = [
        128, 256, 512, 1000, 2000, 4000, 8000, 16_000, 32_000, 64_000, 120_000, 128_000, 240_000, 250_000, 256_000, 480_000, 500_000, 512_000, 1_000_000,
        2_000_000, 3_000_000, 4_000_000, 6_000_000, 8_000_000, 12_000_000, 16_000_000, 20_000_000,
    ];
    let away = |printed: u64| (printed * M).abs_diff(exact);
    let nearest = PRINTED.into_iter().filter(|p| size_fits(p * M, exact)).min_by_key(|p| away(*p));
    nearest.map_or(exact, |p| p * M)
}

fn same_sort(drive: Kind, plugged: &Plugged) -> bool {
    match plugged.connection {
        Connection::Reader | Connection::CardSlot => drive.is_card(),
        _ => match plugged.kind {
            Kind::Stick => matches!(drive, Kind::Stick | Kind::Ssd | Kind::Other),
            Kind::HardDrive | Kind::Ssd => matches!(drive, Kind::HardDrive | Kind::Ssd | Kind::Stick | Kind::Other),
            _ => true,
        },
    }
}

/// Which drive in the library is the one that is plugged in.
pub fn find_drive(plugged: &Plugged, drives: &[Drive]) -> Match {
    let idents = plugged.idents();
    let has = |drive: &Drive, kind: IdKind, value: &str| drive.idents.iter().any(|i| i.kind == kind && i.value == value);
    // An ID that two drives in the library share says nothing about either.
    let holders = |kind: IdKind, value: &str| -> Vec<&Drive> { drives.iter().filter(|d| has(d, kind, value)).collect() };
    let of = |wanted: IdKind| idents.iter().filter(move |(kind, _)| *kind == wanted).map(|(_, value)| value.as_str());
    let same_size = |drive: &Drive| of(IdKind::Size).any(|size| has(drive, IdKind::Size, size));

    for kind in [IdKind::CardSerial, IdKind::DiskSerial] {
        if let Some([drive]) = of(kind).map(|value| holders(kind, value)).find(|found| found.len() == 1).as_deref() {
            return Match::Known(drive.id.clone());
        }
    }
    let mut ask = vec![];
    for value in of(IdKind::UsbSerial) {
        if let [drive] = holders(IdKind::UsbSerial, value)[..] {
            // The same case with another disk in it reports the same serial and another size.
            if same_size(drive) {
                return Match::Known(drive.id.clone());
            }
            ask.push(drive.id.clone());
        }
    }
    for value in of(IdKind::Volume) {
        if let [drive] = holders(IdKind::Volume, value)[..]
            && same_size(drive)
        {
            return Match::Known(drive.id.clone());
        }
    }
    // Maybe a drive that was formatted, or one that was typed in and never plugged in.
    let never_seen = |d: &Drive| d.idents.is_empty() && d.size.is_some_and(|size| size_fits(size, plugged.size));
    let other_serial = |d: &Drive| {
        [IdKind::CardSerial, IdKind::DiskSerial, IdKind::UsbSerial].into_iter().any(|kind| of(kind).next().is_some() && d.idents.iter().any(|i| i.kind == kind))
    };
    ask.extend(drives.iter().filter(|d| same_sort(d.kind, plugged) && (same_size(d) && !other_serial(d) || never_seen(d))).map(|d| d.id.clone()));
    ask.dedup();
    if ask.is_empty() { Match::New } else { Match::Maybe(ask) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Ident;

    fn plugged() -> Plugged {
        Plugged {
            kind: Kind::Stick,
            usb_serial: "4C530001".into(),
            size: 61_530_000_000,
            volumes: vec![Volume { ids: vec!["A-VOLUME".into()], ..Default::default() }],
            ..Default::default()
        }
    }

    fn drive(id: &str, idents: &[(IdKind, &str)]) -> Drive {
        let idents = idents.iter().map(|&(kind, value)| Ident { kind, value: value.into(), ..Default::default() }).collect();
        Drive { id: id.into(), kind: Kind::Stick, size: Some(64_000_000_000), idents, ..Default::default() }
    }

    const SIZE: (IdKind, &str) = (IdKind::Size, "61530000000");
    const SERIAL: (IdKind, &str) = (IdKind::UsbSerial, "4C530001");
    const VOLUME: (IdKind, &str) = (IdKind::Volume, "A-VOLUME");

    #[test]
    fn a_serial_number_with_the_same_size_is_enough() {
        let drives = [drive("a", &[SERIAL, SIZE]), drive("b", &[SIZE])];
        assert_eq!(find_drive(&plugged(), &drives), Match::Known("a".into()));
        // Another disk in the same case.
        let drives = [drive("a", &[SERIAL, (IdKind::Size, "1000")])];
        assert_eq!(find_drive(&plugged(), &drives), Match::Maybe(vec!["a".into()]));
    }

    #[test]
    fn a_volume_id_counts_until_the_drive_is_formatted_or_copied() {
        assert_eq!(find_drive(&plugged(), &[drive("a", &[VOLUME, SIZE])]), Match::Known("a".into()));
        // Two drives with it, so it says nothing.
        let copies = [drive("a", &[VOLUME, SIZE]), drive("b", &[VOLUME, SIZE])];
        assert_eq!(find_drive(&plugged(), &copies), Match::Maybe(vec!["a".into(), "b".into()]));
        let formatted = [drive("a", &[(IdKind::Volume, "OLD"), SIZE])];
        assert_eq!(find_drive(&plugged(), &formatted), Match::Maybe(vec!["a".into()]));
    }

    #[test]
    fn a_drive_typed_in_by_hand_is_offered_when_the_size_fits() {
        let mut far = drive("far", &[]);
        far.size = Some(32_000_000_000);
        assert_eq!(find_drive(&plugged(), &[drive("a", &[]), far.clone()]), Match::Maybe(vec!["a".into()]));
        assert_eq!(find_drive(&plugged(), &[far]), Match::New);
        // One with another serial number is another drive, whatever its size.
        assert_eq!(find_drive(&plugged(), &[drive("a", &[(IdKind::UsbSerial, "ANOTHER1"), SIZE])]), Match::New);
    }

    #[test]
    fn a_card_reader_lends_no_serial_number_to_the_card() {
        let card = Plugged { connection: Connection::Reader, kind: Kind::Sd, ..plugged() };
        assert!(card.idents().iter().all(|(kind, _)| *kind != IdKind::UsbSerial));
        let mut sd = drive("card", &[]);
        sd.kind = Kind::MicroSd;
        assert_eq!(find_drive(&card, &[drive("stick", &[]), sd]), Match::Maybe(vec!["card".into()]));
    }

    #[test]
    fn placeholders_are_not_serial_numbers() {
        for value in ["", "1", "000000000000", "0123456789ABCDEF", "FFFFFFFF"] {
            assert!(!is_serial(value), "{value}");
        }
        assert!(is_serial("DD2025101303AB"));
    }

    #[test]
    fn sizes_are_named_as_on_the_label() {
        for (exact, printed) in [(61_530_000_000, 64_000_000_000), (500_107_862_016, 500_000_000_000), (15_931_539_456, 16_000_000_000), (7, 7)] {
            assert_eq!(printed_size(exact), printed);
        }
    }
}
