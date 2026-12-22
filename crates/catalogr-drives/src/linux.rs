//! Linux: `lsblk` for disks and volumes, and `/sys` for what the USB devices and cards say.
use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use catalogr_core::{Kind, Link, Plugged, Volume};
use serde_json::Value;

use crate::{filesystem_name, run, volume_ids};

pub fn scan() -> Result<Vec<Plugged>> {
    let columns = "NAME,TYPE,TRAN,RM,SIZE,MODEL,VENDOR,SERIAL,FSTYPE,LABEL,UUID,MOUNTPOINT,FSAVAIL,ROTA";
    parse(&run("lsblk", &["-J", "-b", "-o", columns])?, Path::new("/sys/block"))
}

pub fn fingerprint() -> String {
    let mut disks: Vec<_> =
        fs::read_dir("/sys/block").into_iter().flatten().flatten().map(|disk| format!("{:?} {}", disk.file_name(), read(&disk.path().join("size")))).collect();
    disks.sort();
    let mounts: Vec<_> = read(Path::new("/proc/mounts")).lines().filter(|l| l.starts_with("/dev/")).map(str::to_string).collect();
    format!("{disks:?} {mounts:?}")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().to_string()
}

fn text(of: &Value, key: &str) -> String {
    of[key].as_str().unwrap_or_default().trim().to_string()
}

/// Older versions of `lsblk` write numbers and switches as text.
fn number(of: &Value, key: &str) -> Option<u64> {
    of[key].as_u64().or_else(|| of[key].as_str()?.parse().ok())
}

fn yes(of: &Value, key: &str) -> bool {
    of[key].as_bool().unwrap_or_else(|| of[key].as_str() == Some("1"))
}

/// A disk and everything on it.
fn all(of: &Value) -> Vec<&Value> {
    let mut found = vec![of];
    for child in of["children"].as_array().into_iter().flatten() {
        found.extend(all(child));
    }
    found
}

fn parse(lsblk: &[u8], sys: &Path) -> Result<Vec<Plugged>> {
    let list: Value = serde_json::from_slice(lsblk).context("lsblk answered with something else")?;
    let mut found = vec![];
    for disk in list["blockdevices"].as_array().into_iter().flatten() {
        let name = text(disk, "name");
        let bus = text(disk, "tran");
        let device = sys.join(&name).join("device");
        // Soldered-on storage shows up as mmc too, and calls itself MMC.
        let card = name.starts_with("mmcblk") && read(&device.join("type")) == "SD";
        if text(disk, "type") != "disk" || (bus != "usb" && !card) {
            continue;
        }
        let parts = all(disk);
        // The disk the system runs from is not one to catalogue.
        if parts.iter().any(|p| matches!(text(p, "mountpoint").as_str(), "/" | "/boot" | "/boot/efi" | "/boot/firmware")) {
            continue;
        }
        let mut plugged = Plugged { key: name.clone(), size: number(disk, "size").unwrap_or(0), ..Default::default() };
        if card {
            plugged.connection = Link::CardSlot;
            plugged.kind = Kind::Sd;
            plugged.product = read(&device.join("name"));
            plugged.card_serial = read(&device.join("serial"));
        } else {
            let usb = usb_parent(&device);
            let attribute = |name: &str| usb.as_ref().map(|at| read(&at.join(name))).unwrap_or_default();
            plugged.vendor_id = u16::from_str_radix(&attribute("idVendor"), 16).ok();
            plugged.maker = attribute("manufacturer");
            plugged.product = Some(attribute("product")).filter(|p| !p.is_empty()).unwrap_or_else(|| text(disk, "model"));
            plugged.usb_serial = attribute("serial");
            let names = format!("{} {} {}", plugged.maker, plugged.product, text(disk, "model")).to_lowercase();
            let reader =
                matches!(plugged.vendor_id, Some(0x05e3 | 0x0bda)) || ["reader", "sd/mmc", "multi-card", "multicard"].iter().any(|w| names.contains(w));
            (plugged.connection, plugged.kind) = if reader {
                (Link::Reader, Kind::Sd)
            } else if names.contains("ssd") {
                (Link::Usb, Kind::Ssd)
            } else if yes(disk, "rm") {
                (Link::Usb, Kind::Stick)
            } else {
                (Link::Usb, if yes(disk, "rota") { Kind::HardDrive } else { Kind::Ssd })
            };
        }
        for part in parts {
            let (filesystem, id, mounted) = (text(part, "fstype"), text(part, "uuid"), text(part, "mountpoint"));
            if filesystem.is_empty() {
                continue;
            }
            plugged.volumes.push(Volume {
                name: text(part, "label"),
                ids: volume_ids(&filesystem, &id, number(part, "size").unwrap_or(0)),
                mounted: Some(mounted).filter(|m| !m.is_empty()).map(PathBuf::from),
                free: number(part, "fsavail"),
                filesystem: filesystem_name(&filesystem, number(part, "size").unwrap_or(0)),
            });
        }
        found.push(plugged);
    }
    Ok(found)
}

/// The USB device a disk hangs from, a few folders up from the disk itself.
fn usb_parent(device: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(device).ok()?;
    real.ancestors().find(|at| at.join("idVendor").is_file()).map(Path::to_path_buf)
}

// Its made-up `/sys` needs a symbolic link, which Windows only lets some users make.
#[cfg(all(test, unix))]
mod tests;
