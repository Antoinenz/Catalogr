//! The drives that are plugged in. Details about them are read, and the names of their files when
//! asked, never what is in a file. Nothing needs administrator rights. Each system has a module that reads what that system reports.
//!
//! The reading of those reports is built and tested everywhere. Only asking for them isn't.

// Each system's own module is unused on the other two.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod linux;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod mac;
mod walk;
#[cfg_attr(not(windows), allow(dead_code))]
mod windows;

use anyhow::{Context, Result, ensure};
use catalogr_core::Plugged;
use md5::{Digest, Md5};
use std::process::Command;
pub use walk::walk;

/// Everything that is plugged in from outside, and cards in a built-in slot. Takes up to a few
/// seconds, so not for the thread that draws.
pub fn scan() -> Result<Vec<Plugged>> {
    #[cfg(target_os = "macos")]
    let found = mac::scan();
    #[cfg(target_os = "linux")]
    let found = linux::scan();
    #[cfg(windows)]
    let found = windows::scan();
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    let found = Ok(vec![]);
    let mut found: Vec<Plugged> = found?;
    // A reader without a card in it has no size.
    found.retain(|p| p.size > 0);
    found.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(found)
}

/// Something cheap that changes when a drive is plugged in, pulled out or mounted, so that the slower
/// [`scan`] only runs then.
pub fn fingerprint() -> String {
    #[cfg(target_os = "macos")]
    return mac::fingerprint();
    #[cfg(target_os = "linux")]
    return linux::fingerprint();
    #[cfg(windows)]
    return windows::fingerprint();
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    String::new()
}

fn run(program: &str, args: &[&str]) -> Result<Vec<u8>> {
    let mut command = Command::new(program);
    command.args(args);
    // Or a console window would flash up.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let out = command.output().with_context(|| format!("can't run {program}"))?;
    ensure!(out.status.success(), "{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(out.stdout)
}

/// One way of writing each filesystem, whichever system said it.
fn filesystem_name(kind: &str, bytes: u64) -> String {
    match kind.to_lowercase().as_str() {
        "" => String::new(),
        "exfat" => "exFAT".into(),
        "fat32" => "FAT32".into(),
        // FAT up to 2 GB is the older FAT16.
        "vfat" | "msdos" if bytes > 2 << 30 => "FAT32".into(),
        "fat" | "fat16" | "vfat" | "msdos" => "FAT".into(),
        "ntfs" => "NTFS".into(),
        "apfs" => "APFS".into(),
        "hfs" | "hfsplus" => "HFS+".into(),
        "crypto_luks" => "Encrypted (LUKS)".into(),
        "bitlocker" => "Encrypted (BitLocker)".into(),
        _ => kind.to_string(),
    }
}

/// The ways of writing the ID of a volume whose system shows the 4-byte number written when it was
/// formatted, such as `6B29-DCDE`. The first is that number. For FAT32 and exFAT the second is the
/// longer ID that macOS shows, worked out from it, so a card checked on one system is known on another.
///
/// FAT32 also mixes in the volume's size in sectors. What the system reports for the partition can
/// be a few sectors more than what is written inside it, and then the second one finds nothing.
fn volume_ids(filesystem: &str, serial: &str, bytes: u64) -> Vec<String> {
    let plain: String = serial.chars().filter(char::is_ascii_hexdigit).collect::<String>().to_uppercase();
    let mut ids = vec![];
    if serial.trim().is_empty() {
        return ids;
    }
    // Anything that isn't the 4-byte kind is already as long as it gets.
    if plain.len() != 8 || serial.trim().len() > 9 {
        return vec![serial.trim().to_uppercase()];
    }
    ids.push(format!("{}-{}", &plain[..4], &plain[4..]));
    let Ok(number) = u32::from_str_radix(&plain, 16) else { return ids };
    let mut data = number.to_le_bytes().to_vec();
    match filesystem.to_lowercase().as_str() {
        "exfat" => {}
        "fat32" | "vfat" | "fat" => data.extend(((bytes / 512) as u32).to_le_bytes()),
        _ => return ids,
    }
    ids.push(mac_uuid(&data));
    ids
}

/// A name-based UUID in the namespace macOS uses for FAT volumes.
fn mac_uuid(data: &[u8]) -> String {
    const NAMESPACE: [u8; 16] = [0xb3, 0xe2, 0x0f, 0x39, 0xf2, 0x92, 0x11, 0xd6, 0x97, 0xa4, 0x00, 0x30, 0x65, 0x43, 0xec, 0xac];
    let mut hash: [u8; 16] = Md5::new().chain_update(NAMESPACE).chain_update(data).finalize().into();
    hash[6] = (hash[6] & 0x0f) | 0x30;
    hash[8] = (hash[8] & 0x3f) | 0x80;
    let hex: String = hash.iter().map(|byte| format!("{byte:02X}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measured on macOS with disk images, reading the number and size from the first sector.
    #[test]
    fn a_volume_id_is_the_same_as_the_one_macos_shows() {
        assert_eq!(volume_ids("exfat", "6B29-DCDE", 1)[1], "75FB07E2-52B3-3E1F-A5BC-5EC205DAA267");
        assert_eq!(volume_ids("vfat", "3B32-16F7", 131_070 * 512), ["3B32-16F7", "F2BE5B44-D70B-35A3-A8F3-5E402741A9E1"]);
        // NTFS and the rest keep what they have.
        assert_eq!(volume_ids("ntfs", "a2b4c6d8e0f21234", 0), ["A2B4C6D8E0F21234"]);
        assert_eq!(volume_ids("ntfs", "3B32-16F7", 0), ["3B32-16F7"]);
        assert!(volume_ids("exfat", "", 1).is_empty());
    }

    #[test]
    fn each_system_names_filesystems_the_same() {
        let big = 32_000_000_000;
        for (said, shown) in
            [("vfat", "FAT32"), ("msdos", "FAT32"), ("FAT32", "FAT32"), ("exfat", "exFAT"), ("exFAT", "exFAT"), ("hfs", "HFS+"), ("ext4", "ext4"), ("", "")]
        {
            assert_eq!(filesystem_name(said, big), shown);
        }
        assert_eq!(filesystem_name("msdos", 1_000_000_000), "FAT");
    }

    /// Only that asking works on the system the tests run on. What is plugged in varies.
    #[test]
    fn this_computer_can_be_asked() {
        scan().unwrap();
        fingerprint();
    }
}
