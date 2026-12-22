use std::path::Path;

use catalogr_core::{EventKind, Kind, Library, Link, Plugged, Slot, Volume};
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, App, ElementId, Entity, KeyBinding, TestAppContext, Window, point, px};
use tempfile::TempDir;

use crate::app::{Cancel, Catalogr, Delete, Down, Layer, Next, Rename, Right, Screen, Undo};
use crate::edits::{Field, Target};
use crate::parts::named;
use crate::pictures::Pictures;

struct Open {
    window: AnyWindowHandle,
    app: Entity<Catalogr>,
    folder: TempDir,
}

/// A window with the sample library, or with an empty one.
fn open_with(cx: &mut TestAppContext, sample: bool) -> Open {
    let folder = tempfile::tempdir().unwrap();
    let mut library = Library::open(folder.path()).unwrap();
    if sample {
        library.import(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sample/library.json")).unwrap();
    }
    cx.update(|cx| {
        gpui_kit::base::init(cx);
        cx.set_global(Pictures::new(folder.path().join("pictures")));
        cx.bind_keys([
            KeyBinding::new(command!("z"), Undo, Some("Catalogr")),
            KeyBinding::new("tab", Next, Some("Catalogr")),
            KeyBinding::new("down", Down, Some("Browse")),
            KeyBinding::new("right", Right, Some("Browse")),
            KeyBinding::new("delete", Delete, Some("Browse")),
            KeyBinding::new("escape", Cancel, Some("Edit")),
            KeyBinding::new("enter", Rename, Some("Browse")),
        ]);
    });
    let contents = library.contents().unwrap();
    let handle = cx.add_window(|window, cx| Catalogr::new(library, contents, window, cx));
    let app = handle.root(cx).unwrap();
    Open { window: handle.into(), app, folder }
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Catalogr>, TempDir) {
    let Open { window, app, folder } = open_with(cx, true);
    (window, app, folder)
}

fn card(id: &str) -> ElementId {
    named("card", id)
}

fn with<R>(cx: &mut TestAppContext, handle: AnyWindowHandle, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        f(window, cx)
    })
    .unwrap()
}

fn slot_of(app: &Entity<Catalogr>, id: &str, cx: &TestAppContext) -> String {
    app.read_with(cx, |app, _| app.drive(id).unwrap().slot.map(Slot::code).unwrap_or_default())
}

/// Types into the field that is open and presses Enter.
fn enter(cx: &mut TestAppContext, window: AnyWindowHandle, text: &str) {
    with(cx, window, |window, cx| window.input(text, cx));
    with(cx, window, |window, cx| window.press("enter", cx));
}

#[gpui_kit::test]
fn cards_swap_places_and_undo_puts_them_back(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    app.update(cx, |app, cx| app.move_card("transcend-16", Slot::parse("L1b").unwrap(), cx));
    assert_eq!((slot_of(&app, "transcend-16", cx), slot_of(&app, "transcend-4", cx)), ("L1b".into(), "L1a".into()));
    with(cx, window, |window, cx| window.press(command!("z"), cx));
    assert_eq!((slot_of(&app, "transcend-16", cx), slot_of(&app, "transcend-4", cx)), ("L1a".into(), "L1b".into()));
}

#[gpui_kit::test]
fn shortcuts_still_work_after_dragging_a_card(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    with(cx, window, |window, cx| {
        window.click(card("ultra-32"), cx);
        let bounds = window.find(card("ultra-32")).bounds();
        let one_row_down = bounds.center() + point(px(0.), bounds.size.height * 1.2);
        window.drag(bounds.center(), one_row_down, cx);
    });
    assert_eq!(slot_of(&app, "ultra-32", cx), "R2b");
    with(cx, window, |window, cx| window.press(command!("z"), cx));
    assert_eq!(slot_of(&app, "ultra-32", cx), "R1b");
}

#[gpui_kit::test]
fn a_microsd_card_does_not_go_in_an_sd_slot(cx: &mut TestAppContext) {
    let (_, app, _folder) = open(cx);
    app.update(cx, |app, cx| app.move_card("no-brand-8", Slot::parse("R3a").unwrap(), cx));
    assert_eq!(slot_of(&app, "no-brand-8", cx), "L2a.1");
}

#[gpui_kit::test]
fn a_card_that_is_out_keeps_its_slot(cx: &mut TestAppContext) {
    let (_, app, _folder) = open(cx);
    app.update(cx, |app, cx| {
        assert!(app.present_in(Slot::parse("R2a.1").unwrap()).is_none());
        app.move_card("ultra-micro-32", Slot::parse("R2a.1").unwrap(), cx);
    });
    assert_eq!((slot_of(&app, "ultra-micro-32", cx), slot_of(&app, "evo-128", cx)), ("R2a.1".into(), "L3a.1".into()));
}

#[gpui_kit::test]
fn arrows_follow_the_case(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.select("transcend-16", window, cx)));
    with(cx, window, |window, cx| window.press("right", cx));
    with(cx, window, |window, cx| window.press("down", cx));
    app.read_with(cx, |app, _| assert_eq!(app.selected.as_deref(), Some("sandisk-256")));
}

#[gpui_kit::test]
fn values_are_edited_in_place(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.select("otis", window, cx)));
    let edit = |cx: &mut TestAppContext, field| {
        with(cx, window, |window, cx| app.update(cx, |app, cx| app.edit(Target::Drive("otis".into(), field), window, cx)));
    };
    edit(cx, Field::Size);
    enter(cx, window, "2tb");
    edit(cx, Field::Size);
    enter(cx, window, "64 cats");
    app.read_with(cx, |app, _| {
        assert_eq!(app.drive("otis").unwrap().size, Some(2_000_000_000_000));
        assert_eq!(app.notice.as_ref().unwrap().text, "'64 cats' isn't a size. Try 64 GB or 1.5 TB.");
    });
    edit(cx, Field::Name);
    enter(cx, window, "  ");
    app.read_with(cx, |app, _| assert_eq!(app.drive("otis").unwrap().name, "Otis"));
    edit(cx, Field::Name);
    with(cx, window, |window, cx| window.input("Wrong", cx));
    with(cx, window, |window, cx| window.press("escape", cx));
    app.read_with(cx, |app, _| {
        assert_eq!(app.drive("otis").unwrap().name, "Otis");
        assert!(app.editing.is_none());
    });
    // Another field takes over from the first, which is saved.
    edit(cx, Field::Description);
    with(cx, window, |window, cx| window.input("Films", cx));
    edit(cx, Field::Notes);
    enter(cx, window, "Blue case");
    with(cx, window, |window, cx| window.press(command!("z"), cx));
    app.read_with(cx, |app, _| {
        let otis = app.drive("otis").unwrap();
        assert_eq!((&*otis.description, &*otis.notes), ("Films", "The cable is in the same drawer."));
    });
}

#[gpui_kit::test]
fn clicking_a_value_opens_it(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.select("extreme-plus-32", window, cx)));
    with(cx, window, |window, cx| window.click("What's on it", cx));
    enter(cx, window, "Holiday photos");
    app.read_with(cx, |app, _| assert_eq!(app.drive("extreme-plus-32").unwrap().description, "Holiday photos"));
    let place = app.read_with(cx, |app, _| app.open_case().unwrap().id.clone());
    app.read_with(cx, |app, _| assert_eq!(app.free_slot(&place, Kind::Sd).map(Slot::code), Some("R2a".into())));
}

#[gpui_kit::test]
fn an_empty_slot_starts_a_card_that_goes_there(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    with(cx, window, |window, cx| window.click(named("empty", "R3a"), cx));
    enter(cx, window, "hugo");
    app.read_with(cx, |app, _| {
        assert!(app.adding.is_none());
        let drive = app.selected_drive().unwrap();
        assert_eq!((&*drive.name, drive.kind, drive.slot.map(Slot::code)), ("hugo", Kind::Sd, Some("R3a".into())));
        assert_eq!(drive.history[0].kind, EventKind::Added);
        assert!(!app.contents.saved_names.iter().any(|saved| saved.name == "Hugo"), "a saved name is used once");
    });
    with(cx, window, |window, cx| window.press(command!("z"), cx));
    app.read_with(cx, |app, _| {
        assert_eq!((app.contents.drives.len(), app.contents.saved_names.len()), (21, 3));
    });
}

#[gpui_kit::test]
fn an_empty_slot_can_be_used_from_the_keyboard(cx: &mut TestAppContext) {
    for key in ["enter", "space"] {
        let (window, app, _folder) = open(cx);
        with(cx, window, |window, cx| app.update(cx, |app, cx| app.select("ultra-32", window, cx)));
        with(cx, window, |window, cx| window.press("tab", cx));
        with(cx, window, |window, cx| window.press(key, cx));
        app.read_with(cx, |app, _| {
            assert_eq!(app.adding.as_ref().and_then(|a| a.slot).map(Slot::code), Some("R2a".into()), "{key}");
            assert!(app.editing.is_none());
            assert_eq!(app.visible_layer(), Layer::Cards, "{key}");
        });
    }
}

#[gpui_kit::test]
fn a_new_drive_needs_a_name(cx: &mut TestAppContext) {
    let Open { window, app, folder: _folder } = open_with(cx, false);
    assert!(spoken(cx, window).contains("\"No drives yet\""));
    with(cx, window, |window, cx| window.click("first", cx));
    with(cx, window, |window, cx| window.press("enter", cx));
    app.read_with(cx, |app, _| assert!(app.adding.is_some() && app.contents.drives.is_empty()));
    enter(cx, window, "Otis");
    app.read_with(cx, |app, _| assert_eq!(app.contents.drives[0].kind, Kind::HardDrive));
}

#[gpui_kit::test]
fn deleting_can_be_undone(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.select("ultra-32", window, cx)));
    with(cx, window, |window, cx| window.press("delete", cx));
    app.read_with(cx, |app, _| {
        assert!(app.drive("ultra-32").is_none() && app.selected_drive().is_none());
        assert_eq!(app.notice.as_ref().unwrap().text, "Deleted Ultra 32 GB.");
    });
    with(cx, window, |window, cx| window.click("undo", cx));
    app.read_with(cx, |app, _| assert_eq!(app.selected_drive().unwrap().slot.map(Slot::code), Some("R1b".into())));
}

#[gpui_kit::test]
fn drives_outlive_their_place(cx: &mut TestAppContext) {
    let (_, app, _folder) = open(cx);
    app.update(cx, |app, cx| {
        let case = app.open_case().unwrap().id.clone();
        app.delete_place(&case, cx);
        assert_eq!(app.screen, Screen::Drives);
        assert_eq!(app.contents.drives.len(), 21);
        assert!(app.drive("ultra-32").unwrap().place.is_none());
        app.step_back(true, cx);
    });
    assert_eq!(slot_of(&app, "ultra-32", cx), "R1b");
}

#[gpui_kit::test]
fn changing_place_or_type_finds_a_free_slot(cx: &mut TestAppContext) {
    let (_, app, _folder) = open(cx);
    app.update(cx, |app, cx| {
        let place = |app: &Catalogr, name| app.contents.places.iter().find(|p| p.name == name).unwrap().clone();
        let (case, drawer) = (place(app, "Card case"), place(app, "Desk drawer"));
        app.keep_in("ultra-32", Some(&drawer), cx);
        assert_eq!(app.drive("ultra-32").unwrap().slot, None);
        assert_eq!(app.drive("ultra-32").unwrap().history[0].note, "From Card case to Desk drawer");
        app.keep_in("ultra-32", Some(&case), cx);
        assert_eq!(app.drive("ultra-32").unwrap().slot.map(Slot::code), Some("R1b".into()));
        app.set_kind("ultra-32", Kind::MicroSd, cx);
        assert_eq!(app.drive("ultra-32").unwrap().slot.map(Slot::code), Some("L1a.1".into()));
        app.set_kind("ultra-32", Kind::Stick, cx);
        assert_eq!(app.drive("ultra-32").unwrap().slot, None);
    });
}

#[gpui_kit::test]
fn search_keeps_only_matching_rows(cx: &mut TestAppContext) {
    let (_, app, _folder) = open(cx);
    app.update(cx, |app, _| {
        app.screen = Screen::Drives;
        app.query = "backup 64".into();
        assert_eq!(app.lines().len(), 2);
        assert_eq!(app.visible_layer(), Layer::Cards);
    });
}

/// Everything a screen reader is told about the window.
fn spoken(cx: &mut TestAppContext, window: AnyWindowHandle) -> String {
    gpui_kit::VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    cx.run_until_parked();
    with(cx, window, |window, _| window.debug_a11y_tree_json().unwrap())
}

#[gpui_kit::test]
fn a_screen_reader_can_read_the_case_and_the_table(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.select("extreme-plus-32", window, cx)));
    with(cx, window, |window, cx| app.read(cx).browse.clone().focus(window, cx));
    let case = spoken(cx, window);
    for text in [
        "Extreme PLUS 32 GB, Camera, right side, row 1, slot 1",
        "Empty, right side, row 2, slot 1. Add a card",
        "Not in the case: EVO 128 GB (camera), Extreme 64 GB (the Pi)",
        "Note: In the camera.",
    ] {
        assert!(case.contains(&format!("\"{text}\"")), "missing: {text}");
    }
    assert!(!case.contains("\"active_descendant_focus\": null"), "the selected card is not announced");

    app.update(cx, |app, cx| {
        app.screen = Screen::Drives;
        cx.notify();
    });
    let table = spoken(cx, window);
    for text in ["Otis, Video projects, 1 TB", "SD cards", "Pi boot card", "128 GB"] {
        assert!(table.contains(&format!("\"{text}\"")), "missing: {text}");
    }
    assert!(!table.contains("\"active_descendant_focus\": null"), "the selected row is not announced");
}

fn card_in_reader(volume: &str) -> Plugged {
    let (name, filesystem) = ("EOS_DIGITAL".into(), "exFAT".into());
    let volume = Volume { name, ids: vec![volume.into()], filesystem, ..Default::default() };
    Plugged { key: "disk9".into(), connection: Link::Reader, kind: Kind::Sd, size: 31_914_983_424, volumes: vec![volume], ..Default::default() }
}

fn plug(cx: &mut TestAppContext, window: AnyWindowHandle, app: &Entity<Catalogr>, plugged: Vec<Plugged>) {
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.plugged_now(plugged, true, window, cx)));
}

#[gpui_kit::test]
fn a_new_card_is_added_from_what_it_reports_and_known_the_next_time(cx: &mut TestAppContext) {
    let Open { window, app, folder: _folder } = open_with(cx, false);
    plug(cx, window, &app, vec![card_in_reader("1111-1111")]);
    app.read_with(cx, |app, _| assert!(app.adding.is_some()));
    enter(cx, window, "Alex");
    let id = app.read_with(cx, |app, _| {
        let card = &app.contents.drives[0];
        assert_eq!((card.name.as_str(), card.kind, card.size), ("Alex", Kind::Sd, Some(32_000_000_000)));
        assert!(card.serial.is_empty(), "the reader's serial number is not the card's");
        // The volume ID, size, filesystem and name.
        assert_eq!(card.idents.len(), 4);
        card.id.clone()
    });
    // Out and in again.
    plug(cx, window, &app, vec![]);
    app.update(cx, |app, _| app.selected = None);
    plug(cx, window, &app, vec![card_in_reader("1111-1111")]);
    app.read_with(cx, |app, _| {
        assert!(app.adding.is_none());
        assert_eq!(app.selected.as_deref(), Some(id.as_str()));
        assert!(app.plugged_as(&id).is_some());
    });
}

#[gpui_kit::test]
fn a_formatted_card_is_asked_about_and_the_format_is_written_down(cx: &mut TestAppContext) {
    let Open { window, app, folder: _folder } = open_with(cx, false);
    plug(cx, window, &app, vec![card_in_reader("1111-1111")]);
    enter(cx, window, "Alex");
    plug(cx, window, &app, vec![]);
    plug(cx, window, &app, vec![card_in_reader("2222-2222")]);
    let id = app.read_with(cx, |app, _| app.contents.drives[0].id.clone());
    with(cx, window, |window, cx| window.click(named("this-one", &id), cx));
    app.read_with(cx, |app, _| {
        let card = &app.contents.drives[0];
        assert_eq!(app.contents.drives.len(), 1);
        assert_eq!(card.history[0].kind, EventKind::Formatted);
        assert!(app.plugged_as(&id).is_some());
    });
    // What was noticed is not something to undo.
    app.update(cx, |app, cx| app.step_back(true, cx));
    app.read_with(cx, |app, _| assert!(app.contents.drives.is_empty()));
}

#[gpui_kit::test]
fn a_drive_that_was_typed_in_is_offered_when_it_is_plugged_in(cx: &mut TestAppContext) {
    let (window, app, _folder) = open(cx);
    plug(cx, window, &app, vec![card_in_reader("1111-1111")]);
    with(cx, window, |window, cx| window.click(named("this-one", "ultra-32"), cx));
    app.read_with(cx, |app, _| assert!(app.plugged_as("ultra-32").is_some() && app.adding.is_none()));
}

#[gpui_kit::test]
fn a_form_for_a_drive_that_is_pulled_out_closes(cx: &mut TestAppContext) {
    let Open { window, app, folder: _folder } = open_with(cx, false);
    plug(cx, window, &app, vec![card_in_reader("1111-1111")]);
    plug(cx, window, &app, vec![]);
    app.read_with(cx, |app, _| assert!(app.adding.is_none() && app.contents.drives.is_empty()));
}

/// A server on this computer, as long as the runtime is kept.
fn server() -> (String, TempDir, tokio::runtime::Runtime) {
    let (data, runtime) = (tempfile::tempdir().unwrap(), tokio::runtime::Runtime::new().unwrap());
    let server = catalogr_server::Server::open(data.path()).unwrap();
    let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    runtime.spawn(async move { axum::serve(listener, catalogr_server::router(server)).await.unwrap() });
    (url, data, runtime)
}

#[gpui_kit::test]
fn pairing_sends_the_library_and_edits_follow(cx: &mut TestAppContext) {
    let (url, data, _runtime) = server();
    let code = || catalogr_server::Accounts::open(data.path()).unwrap().new_code().unwrap();
    let Open { window, app, folder: _folder } = open_with(cx, true);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.open_sync(window, cx)));
    // The address field has the focus.
    with(cx, window, |window, cx| window.input(&url, cx));
    with(cx, window, |window, cx| window.press("tab", cx));
    let first = code();
    enter(cx, window, &first);
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert!(app.sync.server.is_some(), "not paired");
        assert_eq!(app.sync.problem, None);
    });

    // A second computer gets everything, and then what changes here.
    let other = tempfile::tempdir().unwrap();
    let mut library = Library::open(other.path()).unwrap();
    catalogr_sync::Server::pair(&url, &code(), "Other").unwrap().keep(&library).unwrap();
    catalogr_sync::sync_all(&mut library).unwrap();
    assert_eq!(library.contents().unwrap().drives.len(), 21);
    assert!(library.contents().unwrap().drives.iter().any(|d| d.picture.as_ref().is_some_and(|hash| library.picture_path(hash).unwrap().exists())));

    app.update(cx, |app, cx| app.set("otis", "description", "Sent along", cx));
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    cx.run_until_parked();
    catalogr_sync::sync_all(&mut library).unwrap();
    let described = |library: &Library| library.contents().unwrap().drives.into_iter().find(|d| d.id == "otis").unwrap().description;
    assert_eq!(described(&library), "Sent along");

    // And the other way round.
    library.commit(vec![catalogr_core::Change::drive("otis", "description", "And back")]).unwrap();
    catalogr_sync::sync_all(&mut library).unwrap();
    app.update(cx, |app, cx| app.sync_now(cx));
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert_eq!(app.drive("otis").unwrap().description, "And back"));
}

#[gpui_kit::test]
fn a_plugged_in_card_is_listed_and_its_files_can_be_found_later(cx: &mut TestAppContext) {
    let on_card = tempfile::tempdir().unwrap();
    let write = |name: &str, bytes: usize| std::fs::write(on_card.path().join(name), vec![0; bytes]).unwrap();
    std::fs::create_dir_all(on_card.path().join("DCIM/100CANON")).unwrap();
    write("DCIM/100CANON/IMG_0001.JPG", 3000);
    write("DCIM/100CANON/IMG_0002.JPG", 4000);
    write("notes.txt", 5);
    let card = |volume: &str| {
        let mut card = card_in_reader(volume);
        card.volumes[0].mounted = Some(on_card.path().into());
        card
    };

    let Open { window, app, folder: _folder } = open_with(cx, false);
    plug(cx, window, &app, vec![card("1111-1111")]);
    enter(cx, window, "Alex");
    cx.run_until_parked();
    let history = |app: &Catalogr| app.contents.drives[0].history.iter().map(|e| (e.kind, e.note.clone())).collect::<Vec<_>>();
    app.read_with(cx, |app, _| {
        assert_eq!((app.contents.lists.len(), app.contents.lists[0].files), (1, 3));
        assert!(history(app).contains(&(EventKind::Checked, "First list of its files: 3 files, 7 KB".into())), "{:?}", history(app));
    });

    // Out of the computer, it can still be looked through.
    plug(cx, window, &app, vec![]);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.show_files(None, window, cx)));
    let shown = |cx: &mut TestAppContext| {
        // Once to start reading a list, and once to show it.
        with(cx, window, |_, _| {});
        cx.run_until_parked();
        with(cx, window, |_, _| {});
        app.read_with(cx, |app, _| app.files.rows.as_ref().unwrap().iter().map(|r| (r.name.clone(), r.middle.clone(), r.size.clone())).collect::<Vec<_>>())
    };
    let row = |name: &str, middle: &str, size: &str| (name.to_string(), middle.to_string(), size.to_string());
    assert_eq!(shown(cx), [row("Alex 32 GB", "3 files", "7 KB")]);
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.open_row(0, window, cx)));
    assert_eq!(shown(cx), [row("DCIM", "", "7 KB"), row("notes.txt", "", "5 bytes")]);
    // Down and into the folder, then back out, with the keyboard.
    with(cx, window, |window, cx| window.press("down", cx));
    with(cx, window, |window, cx| window.press("right", cx));
    assert_eq!(shown(cx), [row("100CANON", "", "7 KB")]);
    with(cx, window, |_, cx| app.update(cx, |app, cx| app.files_up(cx)));
    assert_eq!(shown(cx)[0].0, "DCIM");

    with(cx, window, |window, cx| app.update(cx, |app, cx| app.search_for("0002", window, cx)));
    cx.run_until_parked();
    assert_eq!(shown(cx), [row("IMG_0002.JPG", "Alex 32 GB/DCIM/100CANON", "4 KB")]);
    // A result opens the folder it is in.
    with(cx, window, |window, cx| app.update(cx, |app, cx| app.open_row(0, window, cx)));
    let rows = shown(cx);
    app.read_with(cx, |app, _| {
        assert_eq!(app.query.as_ref(), "");
        assert_eq!(rows[app.files.marked.unwrap()].0, "IMG_0002.JPG");
    });

    // Back in with a picture less, then with nothing.
    std::fs::remove_file(on_card.path().join("DCIM/100CANON/IMG_0001.JPG")).unwrap();
    plug(cx, window, &app, vec![card("1111-1111")]);
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert!(history(app).iter().any(|(_, note)| note == "1 file removed earlier today"), "{:?}", history(app)));
    plug(cx, window, &app, vec![]);
    std::fs::remove_dir_all(on_card.path().join("DCIM")).unwrap();
    std::fs::remove_file(on_card.path().join("notes.txt")).unwrap();
    plug(cx, window, &app, vec![card("1111-1111")]);
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert_eq!(history(app)[0], (EventKind::Emptied, "All 2 files are gone".into())));
}

#[gpui_kit::test]
fn a_drive_can_be_left_unlisted(cx: &mut TestAppContext) {
    let on_card = tempfile::tempdir().unwrap();
    std::fs::write(on_card.path().join("a"), b"a").unwrap();
    let mut card = card_in_reader("1111-1111");
    card.volumes[0].mounted = Some(on_card.path().into());
    let Open { window, app, folder: _folder } = open_with(cx, false);
    app.update(cx, |app, cx| app.toggle_listing(cx));
    plug(cx, window, &app, vec![card.clone()]);
    enter(cx, window, "Alex");
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert!(app.contents.lists.is_empty()));
    // By hand it still can be.
    let id = app.read_with(cx, |app, _| app.contents.drives[0].id.clone());
    app.update(cx, |app, cx| app.list_files(&id, cx));
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert_eq!(app.contents.lists.len(), 1));
}
