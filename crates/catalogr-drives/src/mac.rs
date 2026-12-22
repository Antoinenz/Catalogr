//! macOS: `diskutil` for disks and volumes, `ioreg` for what the USB devices call themselves.
use std::{collections::HashMap, io::Cursor, path::PathBuf};

use anyhow::{Context, Result};
use catalogr_core::{Kind, Link, Plugged, Volume};
use plist::{Dictionary, Value};

use crate::{filesystem_name, run};

pub fn scan() -> Result<Vec<Plugged>> {
    let list = read(&run("diskutil", &["list", "-plist"])?)?;
    let usb = usb_devices(&run("ioreg", &["-a", "-l", "-w0", "-r", "-c", "IOUSBHostDevice"])?);
    let mut found = vec![];
    for disk in disks(&list) {
        let Some(name) = text(disk, "DeviceIdentifier") else { continue };
        // A drive can be pulled out between the two questions.
        let Ok(info) = run("diskutil", &["info", "-plist", name]).and_then(|out| read(&out)) else { continue };
        let Some(info) = info.as_dictionary() else { continue };
        if let Some(mut plugged) = plugged(name, info, usb.get(name)) {
            for (part, mut volume) in volumes(&list, name) {
                if let Some(info) = run("diskutil", &["info", "-plist", &part]).and_then(|out| read(&out)).ok().as_ref().and_then(Value::as_dictionary) {
                    let free = |key| number(info, key).filter(|n| *n > 0);
                    volume.free = volume.mounted.as_ref().and_then(|_| free("APFSContainerFree").or_else(|| free("FreeSpace")));
                    let size = number(info, "TotalSize").unwrap_or(0);
                    volume.filesystem = filesystem_name(text(info, "FilesystemType").unwrap_or_default(), size);
                }
                plugged.volumes.push(volume);
            }
            found.push(plugged);
        }
    }
    Ok(found)
}

pub fn fingerprint() -> String {
    let names = |folder: &str, start: &str| -> Vec<String> {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut names: Vec<_> = entries.filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with(start)).collect();
        names.sort();
        names
    };
    format!("{:?} {:?}", names("/dev", "disk"), names("/Volumes", ""))
}

fn read(bytes: &[u8]) -> Result<Value> {
    Value::from_reader(Cursor::new(bytes)).context("diskutil answered with something else")
}

fn text<'a>(of: &'a Dictionary, key: &str) -> Option<&'a str> {
    of.get(key).and_then(Value::as_string)
}

fn number(of: &Dictionary, key: &str) -> Option<u64> {
    of.get(key).and_then(Value::as_unsigned_integer)
}

fn yes(of: &Dictionary, key: &str) -> bool {
    of.get(key).and_then(Value::as_boolean).unwrap_or(false)
}

fn children<'a>(of: &'a Dictionary, key: &str) -> impl Iterator<Item = &'a Dictionary> {
    of.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_dictionary)
}

fn disks(list: &Value) -> impl Iterator<Item = &Dictionary> {
    list.as_dictionary().into_iter().flat_map(|list| children(list, "AllDisksAndPartitions"))
}

/// The disk itself, if it came from outside. Built-in disks and disk images are left out.
fn plugged(name: &str, info: &Dictionary, usb: Option<&Usb>) -> Option<Plugged> {
    let bus = text(info, "BusProtocol").unwrap_or_default();
    let card_slot = bus == "Secure Digital";
    let virtual_ = bus == "Disk Image" || text(info, "VirtualOrPhysical") == Some("Virtual") || info.contains_key("APFSPhysicalStores");
    if virtual_ || (yes(info, "Internal") && !card_slot) {
        return None;
    }
    let usb = usb.cloned().unwrap_or_default();
    let media = text(info, "MediaName").unwrap_or_default();
    let product = if usb.product.is_empty() { media.to_string() } else { usb.product.clone() };
    let mut plugged = Plugged {
        key: name.into(),
        connection: match bus {
            "Secure Digital" => Link::CardSlot,
            "USB" if usb.is_reader() => Link::Reader,
            "USB" => Link::Usb,
            _ => Link::Other,
        },
        maker: usb.maker,
        product,
        vendor_id: usb.vendor,
        usb_serial: usb.serial,
        size: number(info, "TotalSize").or_else(|| number(info, "Size")).unwrap_or(0),
        ..Default::default()
    };
    let says_ssd = plugged.product.to_uppercase().contains("SSD");
    plugged.kind = match plugged.connection {
        Link::Reader | Link::CardSlot => Kind::Sd,
        _ if says_ssd || yes(info, "SolidState") => Kind::Ssd,
        _ if yes(info, "RemovableMedia") || yes(info, "Removable") => Kind::Stick,
        _ => Kind::HardDrive,
    };
    Some(plugged)
}

/// The volumes on a disk, each with the system's name for it, also the ones inside an APFS container on one of its partitions.
fn volumes(list: &Value, disk: &str) -> Vec<(String, Volume)> {
    let volume = |of: &Dictionary| {
        // Every disk made on a Mac has this one, and its ID is the same on many of them.
        if text(of, "Content") == Some("EFI") {
            return None;
        }
        let id = text(of, "VolumeUUID").map(str::to_uppercase);
        let name = text(of, "VolumeName").unwrap_or_default().to_string();
        let mounted = text(of, "MountPoint").filter(|p| !p.is_empty()).map(PathBuf::from);
        let part = text(of, "DeviceIdentifier").unwrap_or_default().to_string();
        (id.is_some() || mounted.is_some()).then(|| (part, Volume { name, ids: id.into_iter().collect(), mounted, ..Default::default() }))
    };
    let mut found = vec![];
    for entry in disks(list) {
        if text(entry, "DeviceIdentifier") == Some(disk) {
            found.extend(volume(entry));
            found.extend(children(entry, "Partitions").filter_map(volume));
        }
        let on_this = |store: &Dictionary| {
            let store = text(store, "DeviceIdentifier").unwrap_or_default();
            store.strip_prefix(disk).is_some_and(|rest| rest.is_empty() || rest.starts_with('s'))
        };
        if children(entry, "APFSPhysicalStores").any(on_this) {
            found.extend(children(entry, "APFSVolumes").filter_map(volume));
        }
    }
    found
}

#[derive(Clone, Default)]
struct Usb {
    vendor: Option<u16>,
    maker: String,
    product: String,
    serial: String,
}

impl Usb {
    fn is_reader(&self) -> bool {
        let name = format!("{} {}", self.maker, self.product).to_lowercase();
        // Genesys Logic and Realtek make the chips in most card readers.
        matches!(self.vendor, Some(0x05e3 | 0x0bda)) || ["reader", "sd/mmc", "multi-card", "multicard"].iter().any(|w| name.contains(w))
    }
}

/// Which USB device each disk hangs from, going by the disk's system name.
fn usb_devices(ioreg: &[u8]) -> HashMap<String, Usb> {
    fn walk(node: &Dictionary, device: &Usb, found: &mut HashMap<String, Usb>) {
        // Interfaces repeat the vendor ID without the names. Only the device itself has a class.
        let device = match number(node, "idVendor") {
            Some(vendor) if node.contains_key("bDeviceClass") => &Usb {
                vendor: u16::try_from(vendor).ok(),
                maker: text(node, "USB Vendor Name").unwrap_or_default().trim().into(),
                product: text(node, "USB Product Name").unwrap_or_default().trim().into(),
                serial: text(node, "USB Serial Number").unwrap_or_default().trim().into(),
            },
            _ => device,
        };
        if let Some(name) = text(node, "BSD Name")
            && yes(node, "Whole")
            && device.vendor.is_some()
        {
            found.insert(name.into(), device.clone());
        }
        for child in children(node, "IORegistryEntryChildren") {
            walk(child, device, found);
        }
    }
    let mut found = HashMap::new();
    let tree = Value::from_reader(Cursor::new(ioreg)).ok();
    for root in tree.as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_dictionary) {
        walk(root, &Usb::default(), &mut found);
    }
    found
}

#[cfg(test)]
mod tests;
