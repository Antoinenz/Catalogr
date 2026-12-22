use tempfile::{TempDir, tempdir};

use super::*;

fn library() -> (TempDir, Library) {
    let folder = tempdir().unwrap();
    let library = Library::open(folder.path()).unwrap();
    (folder, library)
}

fn drive(name: &str) -> Drive {
    Drive { id: new_id(), name: name.into(), kind: Kind::Sd, size: parse_size("32 GB"), ..Default::default() }
}

fn names(library: &Library) -> Vec<String> {
    library.contents().unwrap().drives.into_iter().map(|d| d.name).collect()
}

#[test]
fn a_library_is_still_there_after_closing_it() {
    let (folder, mut library) = library();
    let event = |kind, date: &str| Event { id: new_id(), kind, date: date.into(), note: "In the camera".into() };
    let place = Place { id: new_id(), name: "Card case".into(), layout: Some(CASE_LAYOUT.into()) };
    let full = Drive {
        description: "Camera".into(),
        notes: "Bought in 2024".into(),
        serial: "4C53 0001".into(),
        model: "SDSDXWF".into(),
        place: Some(place.id.clone()),
        slot: Slot::parse("R1a"),
        now_in: "camera".into(),
        picture: Some(library.add_picture(b"a picture").unwrap()),
        state: State::DoesntMount,
        history: vec![event(EventKind::Checked, "2026-12-14"), event(EventKind::Formatted, "2026-12"), event(EventKind::Note, "2024")],
        ..drive("Extreme PLUS")
    };
    let mut changes = add_place(&place);
    changes.extend(add_drive(&full));
    library.commit(changes).unwrap();
    drop(library);

    let contents = Library::open(folder.path()).unwrap().contents().unwrap();
    assert_eq!(contents.places, [place]);
    let read = &contents.drives[0];
    assert_eq!((&read.name, &read.description, &read.notes, &read.now_in), (&full.name, &full.description, &full.notes, &full.now_in));
    assert_eq!((&read.serial, &read.model), (&full.serial, &full.model));
    assert_eq!((read.kind, read.size, read.slot, read.state, &read.picture), (full.kind, full.size, full.slot, full.state, &full.picture));
    let dates: Vec<_> = read.history.iter().map(|e| e.date.as_str()).collect();
    assert_eq!(dates, ["2026-12", "2026-12-14", "2024"]);
    assert_eq!(read.last_checked(), Some("2026-12-14"));
}

#[test]
fn an_edit_is_undone_and_redone_as_a_whole() {
    let (_folder, mut library) = library();
    let (a, b) = (drive("A"), drive("B"));
    library.commit([add_drive(&a), add_drive(&b)].concat()).unwrap();
    library.commit(vec![Change::drive(&a.id, "slot", "L1a"), Change::drive(&b.id, "slot", "L1b")]).unwrap();
    library.commit(vec![Change::drive(&a.id, "slot", "L1b"), Change::drive(&b.id, "slot", "L1a")]).unwrap();
    let slots = |library: &Library| library.contents().unwrap().drives.iter().map(|d| d.slot.map_or("".into(), Slot::code)).collect::<Vec<_>>();
    assert_eq!(slots(&library), ["L1b", "L1a"]);
    assert!(library.undo().unwrap());
    assert_eq!(slots(&library), ["L1a", "L1b"]);
    assert!(library.redo().unwrap());
    assert_eq!(slots(&library), ["L1b", "L1a"]);
    for _ in 0..3 {
        assert!(library.undo().unwrap());
    }
    assert!(names(&library).is_empty() && !library.undo().unwrap());
    library.redo().unwrap();
    assert_eq!(names(&library), ["A", "B"]);
    // A new edit is a new direction, so there is nothing left to redo.
    library.commit(vec![delete("drive", &a.id)]).unwrap();
    assert_eq!(names(&library), ["B"]);
    assert!(!library.redo().unwrap());
}

#[test]
fn an_edit_that_changes_nothing_leaves_no_trace() {
    let (_folder, mut library) = library();
    let a = drive("A");
    library.commit(add_drive(&a)).unwrap();
    let before = library.changes_since(0).unwrap();
    library.commit(vec![Change::drive(&a.id, "name", "A")]).unwrap();
    assert_eq!(library.changes_since(0).unwrap(), before);
    library.undo().unwrap();
    assert!(names(&library).is_empty());
}

#[test]
fn three_devices_end_up_the_same_whatever_the_order() {
    let mut state = 7u64;
    let mut random = move |below: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % below
    };
    let mut devices = [library(), library(), library()];
    let shared: Vec<Drive> = (0..4).map(|n| drive(&format!("Drive {n}"))).collect();
    devices[0].1.commit(shared.iter().flat_map(add_drive).collect()).unwrap();
    for round in 0..300 {
        let device = random(3);
        let id = &shared[random(4)].id;
        let change = match random(4) {
            0 => Change::drive(id, "name", format!("Name {round}")),
            1 => Change::drive(id, "deleted", random(2) == 0),
            2 => Change::drive(id, "from_a_newer_version", round),
            _ => Change::drive(id, "slot", Slot::new(random(2) == 0, random(3) as u8, random(2) as u8, 0).code()),
        };
        devices[device].1.commit(vec![change]).unwrap();
        if random(10) == 0 {
            devices[device].1.undo().unwrap();
        }
        if random(5) == 0 {
            let mut changes = devices[random(3)].1.changes_since(0).unwrap().0;
            for at in (1..changes.len()).rev() {
                changes.swap(at, random(at + 1));
            }
            devices[random(3)].1.merge(&changes).unwrap();
        }
    }
    let everything: Vec<Logged> = devices.iter().flat_map(|(_, library)| library.changes_since(0).unwrap().0).collect();
    for (_, library) in &mut devices {
        library.merge(&everything).unwrap();
    }
    let contents = devices.each_ref().map(|(_, library)| library.contents().unwrap());
    assert!(!contents[0].drives.is_empty());
    assert_eq!(contents[0], contents[1]);
    assert_eq!(contents[1], contents[2]);
}

#[test]
fn an_export_can_be_imported_elsewhere() {
    let (_a, mut library_a) = library();
    let case = Place { id: new_id(), name: "Card case".into(), layout: Some(CASE_LAYOUT.into()) };
    let odd = Drive {
        size: Some(63_864_569_856),
        notes: "Two\nlines, \"quoted\"".into(),
        serial: "4C53 0001".into(),
        model: "SDSDXWF".into(),
        ..drive("Ünïcode 💾")
    };
    let card = Drive {
        place: Some(case.id.clone()),
        slot: Slot::parse("L1a"),
        picture: Some(library_a.add_picture(b"a picture").unwrap()),
        history: vec![Event { id: new_id(), kind: EventKind::Formatted, date: "2026-08".into(), note: "To exFAT".into() }],
        ..drive("Transcend")
    };
    let saved = SavedName { id: new_id(), name: "Mabel".into() };
    library_a.commit([add_place(&case), add_drive(&odd), add_drive(&card), add_saved_name(&saved)].concat()).unwrap();
    let export = tempdir().unwrap();
    library_a.export(export.path()).unwrap();

    let (_b, mut library_b) = library();
    let file = export.path().join("library.json");
    assert_eq!(library_b.import(&file).unwrap(), Imported { drives: 2, already_here: 0 });
    // IDs of events, places and names are made anew, so compare what a person would see.
    let seen = |library: &Library| {
        let folder = tempdir().unwrap();
        library.export(folder.path()).unwrap();
        fs::read_to_string(folder.path().join("library.json")).unwrap()
    };
    assert_eq!(seen(&library_a), seen(&library_b));
    let picture = library_b.contents().unwrap().drives.iter().find_map(|d| d.picture.clone()).unwrap();
    assert_eq!(fs::read(library_b.picture_path(&picture).unwrap()).unwrap(), b"a picture");

    assert_eq!(library_b.import(&file).unwrap(), Imported { drives: 0, already_here: 2 });
    assert_eq!(library_b.contents().unwrap().saved_names.len(), 1);

    // The same file imported on another computer, and the two synced: still one of each place.
    let (_c, mut library_c) = self::library();
    library_c.import(&file).unwrap();
    library_c.merge(&library_b.changes_after(0, 1000).unwrap().0).unwrap();
    let merged = library_c.contents().unwrap();
    assert_eq!((merged.places.len(), merged.saved_names.len()), (1, 1));
    let events = |drives: &[Drive]| drives.iter().map(|d| d.history.len()).sum::<usize>();
    assert_eq!(events(&merged.drives), events(&library_b.contents().unwrap().drives));
    library_b.undo().unwrap();
    assert_eq!(library_b.contents().unwrap(), Contents::default());
}

#[test]
fn a_wrong_file_changes_nothing_and_says_why() {
    let (folder, mut library) = library();
    let file = folder.path().join("import.json");
    for (text, reason) in [
        ("hello", "isn't a Catalogr export"),
        (r#"{"catalogr": 9}"#, "newer version"),
        (r#"{"catalogr": 1, "drives": [{"name": "Good"}, {"name": "Bad", "size": "huge"}]}"#, "'huge' isn't a size"),
        (r#"{"catalogr": 1, "drives": [{"name": "Good"}, {"name": " "}]}"#, "no name"),
        (r#"{"catalogr": 1, "drives": [{"name": "Bad", "slot": "Z9"}]}"#, "no slot 'Z9'"),
        (r#"{"catalogr": 1, "drives": [{"name": "Bad", "picture": "none.png"}]}"#, "can't read the picture"),
    ] {
        fs::write(&file, text).unwrap();
        let error = format!("{:#}", library.import(&file).unwrap_err());
        assert!(error.contains(reason), "{error}");
        assert!(names(&library).is_empty());
    }
}

#[test]
fn a_library_from_a_newer_version_is_left_alone() {
    let (folder, library) = library();
    library.db.pragma_update(None, "user_version", TABLES_VERSION + 1).unwrap();
    drop(library);
    let error = Library::open(folder.path()).err().unwrap().to_string();
    assert!(error.contains("newer version"), "{error}");
}

#[test]
fn a_picture_name_from_another_device_stays_in_the_folder() {
    let (_folder, library) = library();
    assert_eq!(library.picture_path("../../secret"), None);
    assert_eq!(library.picture_path(""), None);
    assert_eq!(library.add_picture(b"x").unwrap(), library.add_picture(b"x").unwrap());
}

#[test]
fn a_spreadsheet_gets_plain_text() {
    let risky = Drive { description: "=1+1".into(), notes: "a, \"b\"".into(), ..drive("Ultra") };
    let text = csv(&Contents { drives: vec![risky], ..Default::default() });
    assert_eq!(text.lines().nth(1).unwrap(), "Ultra,SD card,32 GB,'=1+1,,,,,,,\"a, \"\"b\"\"\"");
}

#[test]
fn a_library_is_open_in_one_place_at_a_time() {
    let (folder, library) = library();
    let error = Library::open(folder.path()).err().unwrap();
    assert_eq!(error.to_string(), "this library is already open in another window");
    drop(library);
    assert!(Library::open(folder.path()).is_ok());
}

#[test]
fn every_slot_is_listed_once() {
    let codes: std::collections::HashSet<_> = Slot::all().map(Slot::code).collect();
    assert_eq!(codes.len(), 36);
    assert!(codes.iter().all(|code| Slot::parse(code).is_some()));
}

/// A drive after it has been plugged in with these volumes, each an ID, a filesystem and a name.
fn plug(library: &mut Library, id: &str, volumes: &[(&str, &str, &str)], day: &str) -> Drive {
    let volumes =
        volumes.iter().map(|&(id, filesystem, name)| Volume { ids: vec![id.into()], filesystem: filesystem.into(), name: name.into(), ..Default::default() });
    let plugged = Plugged { volumes: volumes.collect(), size: 1000, ..Default::default() };
    let drive = library.contents().unwrap().drives.into_iter().find(|d| d.id == id).unwrap();
    library.record_quietly(remember(&drive, &plugged, day)).unwrap();
    library.contents().unwrap().drives.into_iter().find(|d| d.id == id).unwrap()
}

fn read(drive: &Drive, kind: IdKind) -> Vec<&str> {
    drive.read(kind).collect()
}

fn happened(drive: &Drive) -> Vec<(EventKind, &str)> {
    drive.history.iter().map(|e| (e.kind, e.note.as_str())).collect()
}

#[test]
fn a_format_is_written_down_with_what_the_filesystem_was() {
    let (_folder, mut library) = library();
    let a = drive("A");
    library.commit(add_drive(&a)).unwrap();
    let seen = plug(&mut library, &a.id, &[("1111-1111", "exFAT", "PHOTOS")], "2026-01-01");
    assert_eq!((read(&seen, IdKind::Filesystem), read(&seen, IdKind::VolumeName)), (vec!["exFAT"], vec!["PHOTOS"]));
    assert!(seen.matches("photos exfat") && seen.history.is_empty());

    // Renamed, which is not worth a line in the history.
    let renamed = plug(&mut library, &a.id, &[("1111-1111", "exFAT", "HOLIDAY")], "2026-01-02");
    assert_eq!(read(&renamed, IdKind::VolumeName), ["HOLIDAY"]);
    assert!(renamed.history.is_empty());

    let formatted = plug(&mut library, &a.id, &[("2222-2222", "FAT32", "")], "2026-01-03");
    assert_eq!(happened(&formatted), [(EventKind::Formatted, "exFAT to FAT32, noticed when it was plugged in")]);
    assert_eq!((read(&formatted, IdKind::Volume), read(&formatted, IdKind::Filesystem)), (vec!["2222-2222"], vec!["FAT32"]));

    // Formatted again the same way.
    let again = plug(&mut library, &a.id, &[("3333-3333", "FAT32", "")], "2026-01-04");
    assert_eq!(happened(&again)[0], (EventKind::Formatted, "Noticed when it was plugged in"));

    // Converted where it is.
    let converted = plug(&mut library, &a.id, &[("3333-3333", "NTFS", "")], "2026-01-05");
    assert_eq!(happened(&converted)[0], (EventKind::Note, "FAT32 to NTFS, noticed when it was plugged in"));
}

#[test]
fn what_one_computer_cannot_read_is_not_taken_for_gone() {
    let (_folder, mut library) = library();
    let a = drive("A");
    library.commit(add_drive(&a)).unwrap();
    // A card from a Raspberry Pi, read on Linux, then on a Mac, which can't read the second part.
    let both = [("AAAA-AAAA", "FAT32", "bootfs"), ("b7b1e4c2-0000-0000-0000-000000000000", "ext4", "rootfs")];
    plug(&mut library, &a.id, &both, "2026-01-01");
    let on_mac = plug(&mut library, &a.id, &both[..1], "2026-01-02");
    assert_eq!(read(&on_mac, IdKind::Filesystem), ["FAT32", "ext4"]);
    let back = plug(&mut library, &a.id, &both, "2026-01-03");
    assert!(back.history.is_empty());
    assert_eq!(read(&back, IdKind::Volume).len(), 2);
    // An ID written another way by another system isn't a format either.
    let other = plug(&mut library, &a.id, &[("A2B4C6D8E0F21234", "FAT32", "bootfs")], "2026-01-04");
    assert!(other.history.is_empty());
}

fn file(path: &str, size: u64, modified: i64) -> Entry {
    Entry { path: path.into(), folder: false, size, modified }
}

fn walked(files: &[Entry]) -> Walked {
    let folder = Entry { path: "DCIM".into(), folder: true, size: 0, modified: 1_700_000_000 };
    Walked { entries: [&[folder], files].concat(), unread: 0 }
}

#[test]
fn a_list_of_files_comes_back_as_it_was() {
    let odd = [file("DCIM/a\tb\nc 💾.jpg", 5, -1), file("DCIM", 0, 0), file(&"x/".repeat(2000), u64::MAX, i64::MAX)];
    let mut sorted = odd.to_vec();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(decode(&encode(&odd).unwrap()).unwrap(), sorted);
    // The same files make the same list, whatever order they were found in.
    let turned: Vec<Entry> = odd.iter().rev().cloned().collect();
    assert_eq!(encode(&odd).unwrap(), encode(&turned).unwrap());
    assert!(decode(b"not a list").is_err());
}

#[test]
fn two_lists_are_compared_by_their_files() {
    let before = [file("a", 1, 1000), file("b", 2, 1000), file("c", 3, 1000), file("d", 4, 1000)];
    // `a` as before, `b` a summer time later, `c` another size, `d` gone, `e` new.
    let after = [file("a", 1, 1001), file("b", 2, 4600), file("c", 30, 1000), file("e", 5, 1000)];
    assert_eq!(compare(&before, &after), Difference { added: 1, removed: 1, changed: 1 });
    assert_eq!(compare(&before, &[file("a", 1, 1500)]), Difference { added: 0, removed: 3, changed: 1 });
    assert_eq!((count(1, "file"), count(1_204_000, "file")), ("1 file".into(), "1,204,000 files".into()));
}

#[test]
fn listing_a_drive_writes_down_what_changed() {
    let (_folder, mut library) = library();
    let mut card = drive("Camera");
    card.idents = vec![Ident { kind: IdKind::Volume, value: "1111-1111".into(), first: "2026-12-01".into(), last: "2026-12-01".into() }];
    let id = card.id.clone();
    library.commit(add_drive(&card)).unwrap();
    let ids = ["1111-1111".to_string()];
    let list = |library: &mut Library, files: &[Entry], at: &str| library.add_list(&id, &ids, "EOS", walked(files), at).unwrap();
    let notes = |library: &Library| {
        let history = library.contents().unwrap().drives.remove(0).history;
        history.into_iter().rev().map(|e| (e.kind, e.note)).collect::<Vec<_>>()
    };

    let two = [file("DCIM/1.jpg", 4_000_000, 100), file("DCIM/2.jpg", 6_000_000, 100)];
    let first = list(&mut library, &two, "2026-12-01T10:00:00");
    assert_eq!(first, Listed { files: 2, bytes: 10_000_000, difference: None, emptied: false });
    // Looked at again and nothing is new, so there is one list and one line of history.
    list(&mut library, &two, "2026-12-02T10:00:00");
    let lists = library.contents().unwrap().lists;
    assert_eq!((lists.len(), lists[0].taken.as_str(), lists[0].files, lists[0].folders), (1, "2026-12-02T10:00:00", 2, 1));
    assert_eq!(library.entries(&lists[0]).unwrap().unwrap().len(), 3);

    let one_more = [two[0].clone(), file("DCIM/3.jpg", 5, 100)];
    list(&mut library, &one_more, "2026-12-03T10:00:00");
    let emptied = list(&mut library, &[], "2026-12-04T10:00:00");
    assert!(emptied.emptied);
    let notes = notes(&library);
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert_eq!(notes[0], (EventKind::Checked, "First list of its files: 2 files, 10 MB".into()));
    assert!(notes[1].1.starts_with("1 file added, 1 removed since 2 Dec"), "{}", notes[1].1);
    assert_eq!(notes[2], (EventKind::Emptied, "All 2 files are gone".into()));
    // Nothing of this can be undone, and undo takes back adding the drive.
    library.undo().unwrap();
    assert!(library.contents().unwrap().drives.is_empty());
}

#[test]
fn old_lists_are_let_go() {
    let (_folder, mut library) = library();
    let card = drive("Camera");
    let id = card.id.clone();
    library.commit(add_drive(&card)).unwrap();
    let see = |library: &mut Library, volume: &str| {
        let ident = Ident { kind: IdKind::Volume, value: volume.into(), first: "2026-12-01".into(), last: "2026-12-01".into() };
        let forget: Vec<Change> = library.contents().unwrap().drives[0]
            .idents
            .iter()
            .filter(|i| i.value != volume)
            .map(|i| delete("ident", &format!("{id}/volume/{}", i.value)))
            .collect();
        library.record_quietly([add_ident(&id, &ident), forget].concat()).unwrap();
    };
    let list = |library: &mut Library, volume: &str, n: u64| {
        let taken = format!("2026-12-{n:02}T10:00:00");
        library.add_list(&id, &[volume.into()], "", walked(&[file("a", n, 0)]), &taken).unwrap();
    };
    see(&mut library, "1111-1111");
    for n in 1..=7 {
        list(&mut library, "1111-1111", n);
    }
    let taken = |library: &Library| library.contents().unwrap().lists.iter().map(|l| l.taken[8..10].to_string()).collect::<Vec<_>>().join(" ");
    assert_eq!(taken(&library), "07 06 05 04 03");
    assert_eq!(fs::read_dir(library.lists_folder()).unwrap().count(), 5);
    // Formatted: of the old volume, the list from just before is kept.
    see(&mut library, "2222-2222");
    for n in 10..=11 {
        list(&mut library, "2222-2222", n);
    }
    assert_eq!(taken(&library), "11 10 07");
    assert_eq!(fs::read_dir(library.lists_folder()).unwrap().count(), 3);
}

#[test]
fn what_a_newer_computer_sent_is_there_after_updating() {
    let (folder, mut library) = library();
    let card = drive("Camera");
    library.commit(add_drive(&card)).unwrap();
    let list = FileList { id: new_id(), drive: card.id.clone(), taken: "2026-12-01T10:00:00".into(), files: 3, hash: hash(b"x"), ..Default::default() };
    library.commit([add_list_changes(&list), vec![Change::drive(&card.id, "listing", "off")]].concat()).unwrap();
    // As version 2 left it, which only had these in its log.
    library.db.execute_batch("DROP TABLE file_list; ALTER TABLE drive DROP COLUMN listing; PRAGMA user_version = 2").unwrap();
    drop(library);
    let contents = Library::open(folder.path()).unwrap().contents().unwrap();
    assert_eq!(contents.lists, [list]);
    assert!(contents.drives[0].no_list);
}

#[test]
fn file_lists_are_exported_and_imported_with_their_drive() {
    let (_a, mut library_a) = library();
    let mut card = drive("Camera");
    card.no_list = true;
    let id = card.id.clone();
    library_a.commit(add_drive(&card)).unwrap();
    library_a.add_list(&id, &["1111-1111".into()], "EOS", walked(&[file("a", 1, 0)]), "2026-12-01T10:00:00").unwrap();
    let export = tempdir().unwrap();
    library_a.export(export.path()).unwrap();

    let (_b, mut library_b) = library();
    library_b.import(&export.path().join("library.json")).unwrap();
    let contents = library_b.contents().unwrap();
    assert!(contents.drives[0].no_list);
    assert_eq!((contents.lists.len(), contents.lists[0].drive.as_str(), contents.lists[0].files), (1, id.as_str(), 1));
    assert_eq!(library_b.entries(&contents.lists[0]).unwrap().unwrap().len(), 2);
    library_b.undo().unwrap();
    assert!(library_b.contents().unwrap().lists.is_empty());
}
