use catalogr_core::{IdKind, Kind, Link};

use super::*;

fn dict(pairs: &[(&str, Value)]) -> Value {
    Value::Dictionary(pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
}

fn xml(value: &Value) -> Vec<u8> {
    let mut bytes = vec![];
    value.to_writer_xml(&mut bytes).unwrap();
    bytes
}

fn s(text: &str) -> Value {
    Value::String(text.into())
}

#[test]
fn the_names_and_serial_number_come_from_the_usb_device_and_not_its_interfaces() {
    let media = dict(&[("BSD Name", s("disk4")), ("Whole", Value::Boolean(true))]);
    let interface = dict(&[("idVendor", 0x0781u64.into()), ("IORegistryEntryChildren", Value::Array(vec![media]))]);
    let device = dict(&[
        ("idVendor", 0x0781u64.into()),
        ("bDeviceClass", 0u64.into()),
        ("USB Vendor Name", s(" USB")),
        ("USB Product Name", s("Ultra")),
        ("USB Serial Number", s("4C530001")),
        ("IORegistryEntryChildren", Value::Array(vec![interface])),
    ]);
    let found = usb_devices(&xml(&Value::Array(vec![device])));
    let usb = &found["disk4"];
    assert_eq!((usb.vendor, usb.product.as_str(), usb.serial.as_str()), (Some(0x0781), "Ultra", "4C530001"));
    assert!(!usb.is_reader());

    let info = dict(&[("BusProtocol", s("USB")), ("TotalSize", 61_530_000_000u64.into()), ("RemovableMedia", Value::Boolean(true))]);
    let plugged = plugged("disk4", info.as_dictionary().unwrap(), Some(usb)).unwrap();
    assert_eq!((plugged.kind, plugged.connection, plugged.product.as_str()), (Kind::Stick, Link::Usb, "Ultra"));
    assert_eq!(plugged.idents()[0], (IdKind::UsbSerial, "4C530001".into()));
}

#[test]
fn built_in_disks_and_disk_images_are_left_out() {
    for info in [
        dict(&[("BusProtocol", s("Apple Fabric")), ("Internal", Value::Boolean(true))]),
        dict(&[("BusProtocol", s("Disk Image"))]),
        dict(&[("BusProtocol", s("USB")), ("VirtualOrPhysical", s("Virtual"))]),
    ] {
        assert!(plugged("disk0", info.as_dictionary().unwrap(), None).is_none());
    }
    let card = dict(&[("BusProtocol", s("Secure Digital")), ("Internal", Value::Boolean(true))]);
    assert_eq!(plugged("disk5", card.as_dictionary().unwrap(), None).unwrap().connection, Link::CardSlot);
}

#[test]
fn volumes_come_from_partitions_and_apfs_containers_but_not_the_efi_partition() {
    let part = |content: &str, name: &str, id: &str| dict(&[("Content", s(content)), ("VolumeName", s(name)), ("VolumeUUID", s(id))]);
    let parts = Value::Array(vec![part("EFI", "EFI", "aaaa"), part("Apple_HFS", "Old", "bbbb"), part("Apple_APFS", "", "")]);
    let disk = dict(&[("DeviceIdentifier", s("disk4")), ("Partitions", parts)]);
    let container = dict(&[
        ("DeviceIdentifier", s("disk6")),
        ("APFSPhysicalStores", Value::Array(vec![dict(&[("DeviceIdentifier", s("disk4s3"))])])),
        ("APFSVolumes", Value::Array(vec![dict(&[("VolumeName", s("New")), ("VolumeUUID", s("cccc")), ("MountPoint", s("/Volumes/New"))])])),
    ]);
    // Its store is on disk40, which is another disk.
    let other = dict(&[
        ("DeviceIdentifier", s("disk7")),
        ("APFSPhysicalStores", Value::Array(vec![dict(&[("DeviceIdentifier", s("disk40s2"))])])),
        ("APFSVolumes", Value::Array(vec![dict(&[("VolumeName", s("No")), ("VolumeUUID", s("dddd"))])])),
    ]);
    let list = dict(&[("AllDisksAndPartitions", Value::Array(vec![disk, container, other]))]);
    let names: Vec<_> = volumes(&list, "disk4").into_iter().map(|(_, v)| (v.name, v.ids.join(""))).filter(|(_, id)| !id.is_empty()).collect();
    assert_eq!(names, [("Old".into(), "BBBB".into()), ("New".into(), "CCCC".into())]);
}
