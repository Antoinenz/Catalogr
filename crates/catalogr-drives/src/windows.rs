//! Windows: PowerShell's storage commands, which give JSON.
use std::path::PathBuf;

use anyhow::{Context, Result};
use catalogr_core::{Kind, Link, Plugged, Volume};
use serde_json::Value;

use crate::{filesystem_name, run, volume_ids};

const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$disks = @(Get-Disk | Where-Object { "$($_.BusType)" -in 'USB', 'SD', 'MMC' -and -not $_.IsSystem -and -not $_.IsBoot } | ForEach-Object {
    $disk = $_
    $drive = Get-CimInstance Win32_DiskDrive -Filter "Index=$($disk.Number)"
    $parent = (Get-PnpDeviceProperty -InstanceId $drive.PNPDeviceID -KeyName DEVPKEY_Device_Parent).Data
    $volumes = @(Get-Partition -DiskNumber $disk.Number | ForEach-Object {
        $volume = $_ | Get-Volume
        if ($volume) {
            $letter = "$($volume.DriveLetter)".Trim([char]0)
            $logical = if ($letter) { Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$($letter):'" }
            @{ name = "$($volume.FileSystemLabel)"; fs = "$($volume.FileSystem)"; serial = "$($logical.VolumeSerialNumber)"; size = $_.Size; free = $volume.SizeRemaining; letter = $letter }
        }
    })
    @{ number = $disk.Number; bus = "$($disk.BusType)"; name = "$($disk.FriendlyName)"; serial = "$($disk.SerialNumber)"; size = $disk.Size; parent = "$parent"; media = "$($drive.MediaType)"; volumes = $volumes }
})
ConvertTo-Json -InputObject $disks -Depth 4 -Compress
"#;

pub fn scan() -> Result<Vec<Plugged>> {
    parse(&run("powershell", &["-NoProfile", "-NonInteractive", "-Command", SCRIPT])?)
}

#[cfg(windows)]
pub fn fingerprint() -> String {
    use windows_sys::Win32::Storage::FileSystem::{GetLogicalDrives, GetVolumeInformationW};
    // SAFETY: takes nothing and returns a number.
    let letters = unsafe { GetLogicalDrives() };
    let mut print = format!("{letters}");
    for n in (0..26).filter(|n| letters & (1 << n) != 0) {
        let root: Vec<u16> = format!("{}:\\\0", (b'A' + n) as char).encode_utf16().collect();
        let mut serial = 0;
        // SAFETY: the root ends with a zero, and every other pointer is null or points to one number.
        let there = unsafe {
            GetVolumeInformationW(root.as_ptr(), std::ptr::null_mut(), 0, &mut serial, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0)
        };
        print += &format!(" {}", if there == 0 { 0 } else { serial });
    }
    print
}

#[cfg(not(windows))]
pub fn fingerprint() -> String {
    String::new()
}

fn parse(json: &[u8]) -> Result<Vec<Plugged>> {
    let text_of = String::from_utf8_lossy(json);
    let text_of = text_of.trim_start_matches('\u{feff}').trim();
    if text_of.is_empty() {
        return Ok(vec![]);
    }
    let list: Value = serde_json::from_str(text_of).context("PowerShell answered with something else")?;
    let text = |of: &Value, key: &str| of[key].as_str().unwrap_or_default().trim().to_string();
    let found = list.as_array().into_iter().flatten().map(|disk| {
        // Such as USB\VID_0781&PID_5581\4C530001. Windows makes one up, with an & in it, for a
        // device without a serial number.
        let parent = text(disk, "parent").to_uppercase();
        let vendor_id = parent.split_once("VID_").and_then(|(_, rest)| u16::from_str_radix(rest.get(..4)?, 16).ok());
        let serial = parent.rsplit_once('\\').map(|(_, s)| s).filter(|s| parent.starts_with("USB") && !s.contains('&'));
        let product = text(disk, "name");
        let names = product.to_lowercase();
        let reader = matches!(vendor_id, Some(0x05e3 | 0x0bda)) || ["reader", "sd/mmc", "multi-card", "multicard"].iter().any(|w| names.contains(w));
        let (connection, kind) = if text(disk, "bus") != "USB" {
            (Link::CardSlot, Kind::Sd)
        } else if reader {
            (Link::Reader, Kind::Sd)
        } else if names.contains("ssd") {
            (Link::Usb, Kind::Ssd)
        } else if text(disk, "media").to_lowercase().contains("removable") {
            (Link::Usb, Kind::Stick)
        } else {
            (Link::Usb, Kind::HardDrive)
        };
        let volumes = disk["volumes"].as_array().into_iter().flatten().map(|v| {
            let letter = text(v, "letter");
            Volume {
                name: text(v, "name"),
                ids: volume_ids(&text(v, "fs"), &dashed(&text(v, "serial")), v["size"].as_u64().unwrap_or(0)),
                mounted: (!letter.is_empty()).then(|| PathBuf::from(format!("{letter}:\\"))),
                free: v["free"].as_u64(),
                filesystem: filesystem_name(&text(v, "fs"), v["size"].as_u64().unwrap_or(0)),
            }
        });
        Plugged {
            key: format!("disk{}", disk["number"].as_u64().unwrap_or(0)),
            connection,
            kind,
            product,
            vendor_id,
            usb_serial: serial.unwrap_or_default().to_string(),
            size: disk["size"].as_u64().unwrap_or(0),
            volumes: volumes.collect(),
            ..Default::default()
        }
    });
    Ok(found.collect())
}

/// Windows writes the number without the dash the others put in.
fn dashed(serial: &str) -> String {
    match serial.len() {
        8 => format!("{}-{}", &serial[..4], &serial[4..]),
        _ => serial.to_string(),
    }
}

#[cfg(test)]
mod tests;
