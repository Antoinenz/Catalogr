use catalogr_core::{Kind, Link};

use super::*;

const ANSWER: &str = r#"[
 {"number":1,"bus":"USB","name":"SanDisk Ultra USB Device","serial":"x","size":61530000000,"media":"Removable Media",
  "parent":"USB\\VID_0781&PID_5581\\4C530001","volumes":[{"name":"PHOTOS","fs":"exFAT","serial":"6B29DCDE","size":61529000000,"free":100,"letter":"E"}]},
 {"number":2,"bus":"USB","name":"Generic STORAGE DEVICE USB Device","size":31914983424,"media":"Removable Media","parent":"USB\\VID_05E3&PID_0752\\5&2A1B&0&1","volumes":[]}
]"#;

#[test]
fn a_stick_and_a_card_in_a_reader() {
    let found = parse(format!("\u{feff}{ANSWER}").as_bytes()).unwrap();
    let stick = &found[0];
    assert_eq!((stick.kind, stick.connection, stick.vendor_id, stick.usb_serial.as_str()), (Kind::Stick, Link::Usb, Some(0x0781), "4C530001"));
    assert_eq!(stick.volumes[0].ids, ["6B29-DCDE", "75FB07E2-52B3-3E1F-A5BC-5EC205DAA267"]);
    assert_eq!(stick.volumes[0].mounted, Some(PathBuf::from("E:\\")));
    let card = &found[1];
    assert_eq!((card.kind, card.connection, card.usb_serial.as_str()), (Kind::Sd, Link::Reader, ""));
    assert!(parse(b"").unwrap().is_empty() && parse(b"[]").unwrap().is_empty());
}
