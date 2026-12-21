#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

/// A shortcut with Cmd on a Mac and Ctrl elsewhere.
macro_rules! command {
    ($key:literal) => {
        if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
    };
}

mod app;
mod case;
mod details;
mod library;
mod parts;
mod pictures;
mod table;
#[cfg(test)]
mod tests;
mod theme;

use app::{Cancel, Catalogr, Down, Find, Left, OpenCase, OpenDrives, Quit, Rename, Right, Undo, Up};
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds, WindowOptions, point, px, size};

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::base::init(cx);
        cx.set_global(pictures::Pictures::default());
        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.bind_keys([
            KeyBinding::new(command!("q"), Quit, None),
            KeyBinding::new(command!("f"), Find, Some("Catalogr")),
            KeyBinding::new(command!("1"), OpenDrives, Some("Catalogr")),
            KeyBinding::new(command!("2"), OpenCase, Some("Catalogr")),
            KeyBinding::new(command!("z"), Undo, Some("Catalogr")),
            KeyBinding::new("escape", Cancel, Some("Search")),
            KeyBinding::new("escape", Cancel, Some("Edit")),
            KeyBinding::new("up", Up, Some("Browse")),
            KeyBinding::new("down", Down, Some("Browse")),
            KeyBinding::new("left", Left, Some("Browse")),
            KeyBinding::new("right", Right, Some("Browse")),
            KeyBinding::new("enter", Rename, Some("Browse")),
        ]);
        cx.set_menus([
            Menu::new("Catalogr").items([MenuItem::action("Quit Catalogr", Quit)]),
            Menu::new("Edit").items([MenuItem::action("Undo", Undo), MenuItem::separator(), MenuItem::action("Find", Find)]),
            Menu::new("View").items([MenuItem::action("Drives", OpenDrives), MenuItem::action("Card case", OpenCase)]),
        ]);

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1080.), px(700.)), cx))),
            window_min_size: Some(size(px(960.), px(600.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Catalogr".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.), px(14.))),
            }),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Catalogr::new(drives(), window, cx))).detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// The sample library, repeated when CATALOGR_TEST_ROWS asks for a bigger one.
fn drives() -> Vec<library::Drive> {
    let sample = library::sample();
    let wanted = std::env::var("CATALOGR_TEST_ROWS").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let extra = sample.iter().cycle().take(usize::saturating_sub(wanted, sample.len())).map(|d| library::Drive { slot: None, ..d.clone() });
    let extra: Vec<_> = extra.collect();
    sample.into_iter().chain(extra).collect()
}
