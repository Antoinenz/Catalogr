use rusqlite::Connection;
use tempfile::tempdir;

use super::*;
use crate::detect::Connection as Link;

/// A pack with made-up pictures, laid out as a real one is.
fn pack() -> (tempfile::TempDir, Pack) {
    let folder = tempdir().unwrap();
    let db = Connection::open(folder.path().join("catalog.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE images (model_number TEXT, product_name TEXT, section TEXT, capacity TEXT, view TEXT, local_path TEXT)").unwrap();
    let rows = [
        ("SDCZ48-064G-U46", "SanDisk Ultra\u{ae} USB 3.0 Flash Drive - 64GB", "usb-flash-drives", "64GB", "left", "images/ultra-left.png"),
        ("SDCZ48-064G-U46", "SanDisk Ultra\u{ae} USB 3.0 Flash Drive - 64GB", "usb-flash-drives", "64GB", "front", "images/ultra.png"),
        ("SDCZ48-128G-U46", "SanDisk Ultra\u{ae} USB 3.0 Flash Drive - 128GB", "usb-flash-drives", "128GB", "front", "images/ultra.png"),
        ("SDCZ430-064G-G46", "SanDisk Ultra Fit USB 3.2 Flash Drive - 64GB", "usb-flash-drives", "64GB", "front", "images/fit.png"),
        ("SDSSDE61-500G-G25", "SanDisk Extreme Portable SSD - 500GB", "external-ssd", "500GB", "front", "images/ssd.png"),
        ("SDSSDE61-500G-G25B", "SanDisk Extreme Portable SSD - 500GB", "external-ssd", "500GB", "front", "images/ssd-blue.png"),
        ("SDSDXXD-064G-GN4IN", "SanDisk Extreme PRO SDXC UHS-I Card 64GB", "memory-cards/sd-cards", "64GB", "front", "images/pro.png"),
        ("MU-PC1T0T", "Samsung Portable SSD T7", "external-ssd", "1TB", "front", "images/t7.png"),
        ("MU-PE1T0S", "Samsung Portable SSD T7 Shield", "external-ssd", "1TB", "front", "images/shield.png"),
        ("LEXAR-ULTRA", "Lexar JumpDrive Ultra Flash Drive", "usb-flash-drives", "64GB", "front", "images/lexar.png"),
        ("BAD-000001", "Outside", "usb-flash-drives", "64GB", "front", "../outside.png"),
    ];
    for row in rows {
        db.execute("INSERT INTO images VALUES (?1, ?2, ?3, ?4, ?5, ?6)", rusqlite::params![row.0, row.1, row.2, row.3, row.4, row.5]).unwrap();
        let path = folder.path().join(row.5);
        if !row.5.starts_with("..") {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, row.5).unwrap();
        }
    }
    let library = tempdir().unwrap();
    let done = Library::add_pack(folder.path(), library.path(), |bytes| Ok(bytes.to_vec())).unwrap();
    assert_eq!(done, PackImport { models: 9, pictures: 8 });
    let pack = Pack::open(library.path());
    (library, pack)
}

fn stick(product: &str, size: u64) -> Plugged {
    Plugged { product: product.into(), vendor_id: Some(0x0781), size, ..Default::default() }
}

fn numbers(models: Vec<&Model>) -> Vec<&str> {
    models.into_iter().map(|m| m.number.as_str()).collect()
}

#[test]
fn the_front_of_each_model_is_kept() {
    let (library, pack) = pack();
    let ultra = pack.find("SDCZ48-064G-U46").unwrap();
    assert_eq!((ultra.name.as_str(), ultra.kind, ultra.size), ("SanDisk Ultra USB 3.0 Flash Drive", Kind::Stick, parse_size("64 GB")));
    assert_eq!(fs::read(library.path().join("models").join(&ultra.picture)).unwrap(), b"images/ultra.png");
    assert_eq!(pack.find("SDSDXXD-064G-GN4IN").unwrap().kind, Kind::Sd);
}

#[test]
fn a_model_number_is_found_however_it_is_typed() {
    let (_library, pack) = pack();
    assert_eq!(pack.find(" sdcz48-064g-u46 ").unwrap().number, "SDCZ48-064G-U46");
    assert_eq!(pack.find("SDCZ48-064G").unwrap().number, "SDCZ48-064G-U46");
    // Two colours look different, so the last part is needed.
    assert_eq!(pack.find("SDSSDE61-500G"), None);
    assert!(pack.find("SDCZ").is_none() && pack.find("").is_none());
}

#[test]
fn a_usb_drive_is_guessed_by_its_name_and_size() {
    let (_library, pack) = pack();
    assert_eq!(numbers(pack.guess(&stick("Ultra", 61_500_000_000))), ["SDCZ48-064G-U46"]);
    assert_eq!(numbers(pack.guess(&stick("Ultra Fit", 61_500_000_000))), ["SDCZ430-064G-G46"]);
    assert_eq!(numbers(pack.guess(&stick("Ultra USB 3.0", 123_000_000_000))), ["SDCZ48-128G-U46"]);
    let ssd = stick("Extreme 55AE", 500_100_000_000);
    assert_eq!(numbers(pack.guess(&ssd)), ["SDSSDE61-500G-G25", "SDSSDE61-500G-G25B"]);
    assert_eq!(pack.sure(&ssd), None);
    // Names that say nothing, another maker's drive and a card reader give no guess.
    assert!(pack.guess(&stick("SanDisk 3.2Gen1", 61_500_000_000)).is_empty());
    assert!(pack.guess(&Plugged { vendor_id: Some(0x0951), ..stick("Ultra", 61_500_000_000) }).is_empty());
    assert!(pack.guess(&Plugged { connection: Link::Reader, ..stick("Ultra", 61_500_000_000) }).is_empty());
}

#[test]
fn a_drive_is_only_matched_with_its_own_makers_products() {
    let (_library, pack) = pack();
    let samsung = |product: &str| Plugged { vendor_id: Some(0x04e8), maker: "Samsung".into(), ..stick(product, 1_000_204_886_016) };
    assert_eq!(numbers(pack.guess(&samsung("PSSD T7"))), ["MU-PC1T0T"]);
    assert_eq!(numbers(pack.guess(&samsung("PSSD T7 Shield"))), ["MU-PE1T0S"]);
    // "Ultra" is a SanDisk name and a Lexar one. An unknown vendor ID goes by what the drive says.
    let lexar = Plugged { vendor_id: None, maker: "Lexar".into(), ..stick("Ultra", 61_500_000_000) };
    assert_eq!(numbers(pack.guess(&lexar)), ["LEXAR-ULTRA"]);
    assert_eq!(numbers(pack.guess(&stick("Ultra", 61_500_000_000))), ["SDCZ48-064G-U46"]);
}

#[test]
fn choosing_by_hand_starts_with_the_drives_type_and_size() {
    let (_library, pack) = pack();
    assert_eq!(numbers(pack.search("", Kind::Sd, parse_size("64 GB"))), ["SDSDXXD-064G-GN4IN"]);
    assert_eq!(numbers(pack.search("ultra 128", Kind::Sd, None)), ["SDCZ48-128G-U46"]);
    // A maker's name alone still goes by type and size.
    assert_eq!(numbers(pack.search("samsung", Kind::Ssd, parse_size("1 TB"))), ["MU-PC1T0T", "MU-PE1T0S"]);
    assert!(pack.search("Samsung", Kind::Ssd, parse_size("500 GB")).is_empty());
    assert_eq!(pack.makers(Kind::Ssd, parse_size("1 TB")), ["Samsung"]);
    assert_eq!(pack.makers(Kind::Stick, None), ["SanDisk", "Lexar"]);
}

#[test]
fn a_maker_known_only_by_name_is_its_own() {
    let card = Model { name: "Apacer microSDHC UHS-I Card".into(), ..Default::default() };
    assert_eq!(card.maker(), "Apacer");
}
