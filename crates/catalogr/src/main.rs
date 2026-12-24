#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

/// A shortcut with Cmd on a Mac and Ctrl elsewhere.
macro_rules! command {
    ($key:literal) => {
        if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
    };
}

mod adding;
mod app;
mod case;
mod details;
mod edits;
mod files;
mod listing;
mod models;
mod parts;
mod pictures;
mod plugged;
mod syncing;
mod table;
#[cfg(test)]
mod tests;
mod theme;
mod updates;

use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use app::{
    About, AddDrive, AddPictures, Cancel, Catalogr, Delete, Down, Export, ExportSpreadsheet, Find, Import, Left, LookForUpdates, Next, OpenCase, OpenDrives,
    OpenFiles, OpenSync, Previous, Quit, Redo, Rename, Right, Undo, Up,
};
use catalogr_core::Library;
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Context, KeyBinding, Menu, MenuItem, TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, px, size};

const HELP: &str = "A library of your hard drives, USB sticks and memory cards.

Usage: catalogr [options]

  --library <folder>  Open the library in this folder
  --pictures <folder> Add a folder of product pictures with a catalog.sqlite, then quit
  --drives            Say what is plugged in, then quit
  --pair <server> <code>  Pair this library with a sync server, sync, then quit
  --sync              Sync with the server now, then quit
  --import <file>     Import a library.json that Catalogr exported, then quit
  --update            Install the latest version, then quit
  --version           Print the version
  --help              Print this help";

#[derive(Default)]
struct Options {
    library: Option<PathBuf>,
    import: Option<PathBuf>,
    pictures: Option<PathBuf>,
    /// The server's address and a code from it.
    pair: Option<(String, String)>,
    sync: bool,
}

impl Options {
    fn library(&self) -> Result<Library> {
        let folder = match &self.library {
            Some(folder) => folder.clone(),
            None => dirs::data_dir().context("this system has no folder for app data")?.join("Catalogr"),
        };
        // The copy that made way for this one after an update may still be closing.
        let tries = if std::env::var_os(catalogr_update::AFTER_UPDATE).is_some() { 50 } else { 1 };
        for _ in 1..tries {
            if let Ok(library) = Library::open(&folder) {
                return Ok(library);
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        Library::open(&folder)
    }
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let target = match &*arg {
            "--library" => &mut options.library,
            "--import" => &mut options.import,
            "--pictures" => &mut options.pictures,
            "--pair" => {
                let needs = "--pair needs the server's address and a code after it";
                options.pair = Some((args.next().context(needs)?, args.next().context(needs)?));
                continue;
            }
            "--sync" => {
                options.sync = true;
                continue;
            }
            _ if arg.starts_with("-psn_") => continue, // Older versions of macOS add this when an app is opened.
            _ => bail!("there is no option '{arg}'\n\n{HELP}"),
        };
        *target = Some(args.next().with_context(|| format!("{arg} needs a path after it"))?.into());
    }
    Ok(options)
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => return println!("catalogr {}", env!("CARGO_PKG_VERSION")),
        Some("--help") => return println!("{HELP}"),
        Some("--drives") => return println!("{:#?}", catalogr_drives::scan()),
        _ => {}
    }
    let run = || -> Result<Options> {
        if std::env::args().nth(1).as_deref() == Some("--update") {
            updates::update_now()?;
            std::process::exit(0);
        }
        let options = options(std::env::args().skip(1))?;
        if let Some(file) = &options.import {
            let imported = options.library()?.import(file)?;
            println!("Imported {}, {} already here.", edits::count(imported.drives), imported.already_here);
        }
        if let Some(folder) = &options.pictures {
            let library = options.library()?;
            let done = Library::add_pack(folder, library.folder(), pictures::prepare_product)?;
            println!("Added {} models with {} pictures.", done.models, done.pictures);
        }
        if options.pair.is_some() || options.sync {
            let mut library = options.library()?;
            if let Some((server, code)) = &options.pair {
                catalogr_sync::Server::pair(server, code, &catalogr_sync::computer_name())?.keep(&library)?;
                println!("Paired.");
            }
            catalogr_sync::sync_all(&mut library)?;
            println!("Synced. The library has {}.", edits::count(library.contents()?.drives.len()));
        }
        Ok(options)
    };
    match run() {
        Ok(options) if options.import.is_some() || options.pictures.is_some() || options.pair.is_some() || options.sync => {}
        Ok(options) => open(options.library().and_then(|library| Ok((library.contents()?, library)))),
        Err(error) => {
            eprintln!("Catalogr: {error:#}");
            std::process::exit(1);
        }
    }
}

/// Shown when the library can't be opened, since there is nothing else to show.
struct Stuck(String);

impl Render for Stuck {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = theme::Theme::of(window.appearance());
        parts::column()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .bg(t.bg)
            .text_color(t.text)
            .text_size(px(13.))
            .child(parts::heading("The library can't be opened").text_size(px(15.)))
            .child(div().max_w(px(480.)).text_center().child(parts::said("why", self.0.clone())))
    }
}

fn open(library: Result<(catalogr_core::Contents, Library)>) {
    gpui_kit::application().run(move |cx| {
        gpui_kit::base::init(cx);
        let folder = library.as_ref().map(|(_, library)| library.folder().join("pictures"));
        cx.set_global(pictures::Pictures::new(folder.unwrap_or_default()));
        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.bind_keys([
            KeyBinding::new(command!("q"), Quit, None),
            KeyBinding::new(command!("f"), Find, Some("Catalogr")),
            KeyBinding::new(command!("1"), OpenDrives, Some("Catalogr")),
            KeyBinding::new(command!("2"), OpenCase, Some("Catalogr")),
            KeyBinding::new(command!("3"), OpenFiles, Some("Catalogr")),
            KeyBinding::new(command!("n"), AddDrive, Some("Catalogr")),
            KeyBinding::new(command!("z"), Undo, Some("Catalogr")),
            KeyBinding::new(command!("shift-z"), Redo, Some("Catalogr")),
            KeyBinding::new("tab", Next, Some("Catalogr")),
            KeyBinding::new("shift-tab", Previous, Some("Catalogr")),
            // An open menu. The name comes from gpui-base.
            KeyBinding::new("down", Next, Some("PopoverContent")),
            KeyBinding::new("up", Previous, Some("PopoverContent")),
            KeyBinding::new("escape", Cancel, Some("Adding")),
            KeyBinding::new(if cfg!(target_os = "macos") { "cmd-backspace" } else { "delete" }, Delete, Some("Browse")),
            KeyBinding::new("escape", Cancel, Some("Search")),
            KeyBinding::new("escape", Cancel, Some("Edit")),
            KeyBinding::new("up", Up, Some("Browse")),
            KeyBinding::new("down", Down, Some("Browse")),
            KeyBinding::new("left", Left, Some("Browse")),
            KeyBinding::new("right", Right, Some("Browse")),
            KeyBinding::new("enter", Rename, Some("Browse")),
        ]);
        cx.set_menus([
            Menu::new("Catalogr").items([
                MenuItem::action("About Catalogr", About),
                MenuItem::action("Look for updates", LookForUpdates),
                MenuItem::separator(),
                MenuItem::action("Quit Catalogr", Quit),
            ]),
            Menu::new("File").items([
                MenuItem::action("Add a drive", AddDrive),
                MenuItem::action("Add a picture pack\u{2026}", AddPictures),
                MenuItem::action("Sync\u{2026}", OpenSync),
                MenuItem::separator(),
                MenuItem::action("Import\u{2026}", Import),
                MenuItem::action("Export everything\u{2026}", Export),
                MenuItem::action("Export a spreadsheet\u{2026}", ExportSpreadsheet),
            ]),
            Menu::new("Edit").items([
                MenuItem::action("Undo", Undo),
                MenuItem::action("Redo", Redo),
                MenuItem::separator(),
                MenuItem::action("Delete", Delete),
                MenuItem::separator(),
                MenuItem::action("Find", Find),
            ]),
            Menu::new("View").items([MenuItem::action("Drives", OpenDrives), MenuItem::action("Card case", OpenCase), MenuItem::action("Files", OpenFiles)]),
        ]);

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1080.), px(700.)), cx))),
            window_min_size: Some(size(px(1000.), px(600.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Catalogr".into()),
                // Windows would lose its minimise, maximise and close buttons with the bar.
                appears_transparent: cfg!(target_os = "macos"),
                traffic_light_position: Some(point(px(14.), px(14.))),
            }),
            app_id: Some("catalogr".into()), // Matches the .desktop file, so Linux finds the icon.
            ..Default::default()
        };
        match library {
            Ok((contents, library)) => show(options, cx, |window, cx| {
                let mut app = Catalogr::new(library, contents, window, cx);
                app.watch_for_updates(cx);
                app.watch_for_drives(window, cx);
                app.start_syncing(cx);
                app.start_getting_pictures(cx);
                app
            }),
            Err(error) => show(options, cx, move |_, _| Stuck(format!("{error:#}."))),
        }
        cx.activate(true);
    });
}

fn show<V: Render>(options: WindowOptions, cx: &mut App, view: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static) {
    let window = gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| view(window, cx)));
    cx.spawn(async move |_| {
        // Without this the app would keep running with nothing on the screen.
        if let Err(error) = window.await {
            eprintln!("Catalogr can't open its window: {error:#}");
            std::process::exit(1);
        }
    })
    .detach();
}
