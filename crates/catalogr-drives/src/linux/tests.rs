use catalogr_core::{IdKind, Kind, Link};
use tempfile::tempdir;

use super::*;

/// What `lsblk` says about a system disk, a stick and a card, and the matching parts of `/sys`.
const LSBLK: &str = r#"{"blockdevices": [
  {"name":"sda","type":"disk","tran":"usb","rm":true,"size":61530000000,"model":"Ultra","vendor":"SanDisk ","rota":true,
   "children":[{"name":"sda1","type":"part","fstype":"exfat","label":"PHOTOS","uuid":"6B29-DCDE","size":61529000000,"mountpoint":"/media/a/PHOTOS","fsavail":"100"}]},
  {"name":"mmcblk0","type":"disk","tran":null,"rm":"0","size":"31914983424","children":[{"name":"mmcblk0p1","type":"part","fstype":"vfat","uuid":"3B32-16F7","size":"67107840"}]},
  {"name":"mmcblk1","type":"disk","tran":null,"rm":false,"size":31914983424},
  {"name":"sdb","type":"disk","tran":"usb","rm":true,"size":500,"children":[{"name":"sdb1","type":"part","mountpoint":"/"}]},
  {"name":"nvme0n1","type":"disk","tran":"nvme","size":500}
]}"#;

#[cfg(unix)]
#[test]
fn sticks_and_cards_are_read_and_the_system_disk_is_not() {
    let root = tempdir().unwrap();
    let write = |path: &str, value: &str| {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    };
    write("usb1/idVendor", "0781\n");
    write("usb1/product", "Ultra\n");
    write("usb1/serial", "4C530001\n");
    write("usb1/host/target/vendor", "SanDisk");
    fs::create_dir_all(root.path().join("block/sda")).unwrap();
    std::os::unix::fs::symlink(root.path().join("usb1/host/target"), root.path().join("block/sda/device")).unwrap();
    write("block/mmcblk0/device/type", "SD\n");
    write("block/mmcblk0/device/name", "SC32G\n");
    write("block/mmcblk0/device/serial", "0x1a2b3c4d\n");
    write("block/mmcblk1/device/type", "MMC\n");

    let found = parse(LSBLK.as_bytes(), &root.path().join("block")).unwrap();
    assert_eq!(found.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["sda", "mmcblk0"]);
    let stick = &found[0];
    assert_eq!((stick.kind, stick.connection, stick.vendor_id, stick.product.as_str()), (Kind::Stick, Link::Usb, Some(0x0781), "Ultra"));
    assert_eq!(stick.volumes[0].ids, ["6B29-DCDE", "75FB07E2-52B3-3E1F-A5BC-5EC205DAA267"]);
    assert_eq!((stick.volumes[0].name.as_str(), stick.volumes[0].free), ("PHOTOS", Some(100)));
    let card = &found[1];
    assert_eq!((card.connection, card.product.as_str()), (Link::CardSlot, "SC32G"));
    assert_eq!(card.idents()[0], (IdKind::CardSerial, "0x1a2b3c4d".into()));
}
