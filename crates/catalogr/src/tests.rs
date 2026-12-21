use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, App, Entity, KeyBinding, TestAppContext, Window, point, px};

use crate::app::{Catalogr, Down, Field, Layer, Right, Screen, Undo};
use crate::library::{Slot, sample};
use crate::pictures::Pictures;

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Catalogr>) {
    cx.update(|cx| {
        gpui_kit::base::init(cx);
        cx.set_global(Pictures::default());
        cx.bind_keys([
            KeyBinding::new(command!("z"), Undo, Some("Catalogr")),
            KeyBinding::new("down", Down, Some("Browse")),
            KeyBinding::new("right", Right, Some("Browse")),
        ]);
    });
    let handle = cx.add_window(|window, cx| Catalogr::new(sample(), window, cx));
    let view = handle.root(cx).unwrap();
    (handle.into(), view)
}

fn with<R>(cx: &mut TestAppContext, handle: AnyWindowHandle, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        f(window, cx)
    })
    .unwrap()
}

#[gpui_kit::test]
fn cards_swap_places_and_undo_puts_them_back(cx: &mut TestAppContext) {
    let (window, app) = open(cx);
    let (a, b) = (Slot::new(false, 0, 0, 0), Slot::new(false, 0, 1, 0));
    let (first, second) = app.read_with(cx, |app, _| (app.present_in(a).unwrap(), app.present_in(b).unwrap()));
    app.update(cx, |app, cx| app.move_card(first, b, cx));
    app.read_with(cx, |app, _| {
        assert_eq!(app.present_in(b), Some(first));
        assert_eq!(app.present_in(a), Some(second));
    });
    with(cx, window, |window, cx| window.press(command!("z"), cx));
    app.read_with(cx, |app, _| assert_eq!(app.present_in(a), Some(first)));
}

#[gpui_kit::test]
fn shortcuts_still_work_after_dragging_a_card(cx: &mut TestAppContext) {
    let (window, app) = open(cx);
    let (from, to) = (Slot::new(true, 0, 1, 0), Slot::new(true, 1, 1, 0));
    let card = app.read_with(cx, |app, _| app.present_in(from).unwrap());
    with(cx, window, |window, cx| {
        window.click(("card", card), cx);
        let bounds = window.find(("card", card)).bounds();
        let one_row_down = bounds.center() + point(px(0.), bounds.size.height * 1.2);
        window.drag(bounds.center(), one_row_down, cx);
    });
    app.read_with(cx, |app, _| assert_eq!(app.present_in(to), Some(card)));
    with(cx, window, |window, cx| window.press(command!("z"), cx));
    app.read_with(cx, |app, _| assert_eq!(app.present_in(from), Some(card)));
}

#[gpui_kit::test]
fn a_microsd_card_does_not_go_in_an_sd_slot(cx: &mut TestAppContext) {
    let (_, app) = open(cx);
    app.update(cx, |app, cx| {
        let micro = app.present_in(Slot::new(false, 1, 0, 1)).unwrap();
        app.move_card(micro, Slot::new(true, 2, 0, 0), cx);
        assert_eq!(app.drives[micro].slot, Some(Slot::new(false, 1, 0, 1)));
    });
}

#[gpui_kit::test]
fn arrows_follow_the_case(cx: &mut TestAppContext) {
    let (window, app) = open(cx);
    app.update(cx, |app, cx| {
        let first = app.present_in(Slot::new(false, 0, 0, 0));
        app.select(first, cx);
    });
    with(cx, window, |window, cx| window.press("right", cx));
    with(cx, window, |window, cx| window.press("down", cx));
    app.read_with(cx, |app, _| assert_eq!(app.drives[app.selected.unwrap()].slot, Some(Slot::new(false, 1, 1, 0))));
}

#[gpui_kit::test]
fn an_empty_name_is_not_saved(cx: &mut TestAppContext) {
    let (window, app) = open(cx);
    with(cx, window, |window, cx| {
        app.update(cx, |app, cx| {
            app.edit(0, Field::Name, window, cx);
            let input = app.editing.as_ref().unwrap().input.clone();
            input.update(cx, |input, cx| input.set_value("  ", window, cx));
            app.stop_editing(true, window, cx);
            assert_eq!(app.drives[0].name, "Transcend");
        });
    });
}

#[gpui_kit::test]
fn search_keeps_only_matching_rows(cx: &mut TestAppContext) {
    let (_, app) = open(cx);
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
    let (window, app) = open(cx);
    app.update(cx, |app, cx| app.select(app.present_in(Slot::new(true, 0, 0, 0)), cx));
    with(cx, window, |window, cx| app.read(cx).browse.clone().focus(window, cx));
    let case = spoken(cx, window);
    for text in [
        "Extreme PLUS 32 GB, Camera, right side, row 1, slot 1",
        "Empty, right side, row 2, slot 1",
        "Not in the case: EVO 128 GB (camera), Extreme 64 GB (the Pi)",
        "Formatted in the camera.",
    ] {
        assert!(case.contains(&format!("\"{text}\"")), "missing: {text}");
    }
    assert!(!case.contains("\"active_descendant_focus\": null"), "the selected card is not announced");

    app.update(cx, |app, cx| {
        app.screen = Screen::Drives;
        cx.notify();
    });
    let table = spoken(cx, window);
    for text in ["Otis, Video projects", "SD cards", "Pi boot card", "128 GB"] {
        assert!(table.contains(&format!("\"{text}\"")), "missing: {text}");
    }
    assert!(!table.contains("\"active_descendant_focus\": null"), "the selected row is not announced");
}
