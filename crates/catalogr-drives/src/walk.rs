//! Lists what is on a mounted volume. Only names, sizes and dates are read, never what is in a file.
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::UNIX_EPOCH,
};

use anyhow::{Context, Result, bail};
use catalogr_core::{Entry, Walked};

/// Folders and files that the systems make for themselves. They would hide whether a card is empty.
const SKIPPED: &[&str] = &[
    ".spotlight-v100",
    ".fseventsd",
    ".trashes",
    ".temporaryitems",
    ".documentrevisions-v100",
    ".ds_store",
    "system volume information",
    "$recycle.bin",
    "lost+found",
];

fn skipped(name: &str) -> bool {
    let name = name.to_lowercase();
    // `._x` holds the Mac's notes about `x`, and `.Trash-1000` is a Linux trash.
    SKIPPED.contains(&name.as_str()) || name.starts_with("._") || name.starts_with(".trash-")
}

/// Everything under a folder. Links aren't followed. `found` counts up as it goes, and setting `stop`
/// ends it with an error.
pub fn walk(root: &Path, stop: &AtomicBool, found: &AtomicU64) -> Result<Walked> {
    let mut walked = Walked::default();
    // Folders still to be read, as paths from the top.
    let mut waiting = vec![String::new()];
    while let Some(folder) = waiting.pop() {
        let reading = fs::read_dir(root.join(&folder));
        let children = match reading {
            Ok(children) => children,
            Err(error) if folder.is_empty() => return Err(error).with_context(|| format!("can't read {}", root.display())),
            Err(_) => {
                walked.unread += 1;
                continue;
            }
        };
        for child in children {
            if stop.load(Ordering::Relaxed) {
                bail!("stopped");
            }
            let Ok((child, meta)) = child.and_then(|child| child.metadata().map(|meta| (child, meta))) else {
                walked.unread += 1;
                continue;
            };
            let name = child.file_name().to_string_lossy().into_owned();
            if skipped(&name) || !(meta.is_dir() || meta.is_file()) {
                continue;
            }
            let path = if folder.is_empty() { name } else { format!("{folder}/{name}") };
            let modified = meta.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs() as i64);
            // A Time Machine backup is millions of entries, the same files over and over.
            if meta.is_dir() && !path.eq_ignore_ascii_case("Backups.backupdb") {
                waiting.push(path.clone());
            }
            let size = if meta.is_dir() { 0 } else { meta.len() };
            walked.entries.push(Entry { path, folder: meta.is_dir(), size, modified });
            found.fetch_add(1, Ordering::Relaxed);
        }
    }
    // A drive pulled out half way looks like one with less on it.
    if !root.is_dir() {
        bail!("the drive was taken out");
    }
    Ok(walked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_listed_without_what_the_system_put_there() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        for made in ["DCIM/100", ".Spotlight-V100", "System Volume Information", ".Trash-1000", "Empty 💾", "Backups.backupdb/Mac"] {
            fs::create_dir_all(root.join(made)).unwrap();
        }
        for (file, bytes) in [("DCIM/100/a.jpg", 3), ("DCIM/100/._a.jpg", 1), (".DS_Store", 1), (".Spotlight-V100/x", 1), ("notes.txt", 0)] {
            fs::write(root.join(file), vec![0; bytes]).unwrap();
        }
        // A link back up would go round for ever.
        #[cfg(unix)]
        std::os::unix::fs::symlink(root, root.join("DCIM/up")).unwrap();

        let (stop, found) = (AtomicBool::new(false), AtomicU64::new(0));
        let walked = walk(root, &stop, &found).unwrap();
        let mut paths: Vec<(String, u64)> = walked.entries.iter().map(|e| (e.path.clone(), e.size)).collect();
        paths.sort();
        // A Time Machine backup is named and not gone into.
        let expected = [("Backups.backupdb", 0), ("DCIM", 0), ("DCIM/100", 0), ("DCIM/100/a.jpg", 3), ("Empty 💾", 0), ("notes.txt", 0)];
        assert_eq!(paths, expected.map(|(path, size)| (path.to_string(), size)));
        assert_eq!((found.into_inner(), walked.unread), (6, 0));

        stop.store(true, Ordering::Relaxed);
        assert!(walk(root, &stop, &AtomicU64::new(0)).is_err());
        assert!(walk(&root.join("gone"), &AtomicBool::new(false), &AtomicU64::new(0)).is_err());
    }
}
