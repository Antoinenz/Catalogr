# Plan

Written 21 December 2026. Nothing is built yet.

Catalogr is a library of the drives one person owns: hard drives, SSDs, USB sticks, SD and microSD cards. Each drive has a name, a picture, a description, its IDs, the place it is kept, a list of the files that were on it, and a history. The library is stored on every computer it is used from and synced through a small server.

It replaces a spreadsheet. The file indexer planned in August 2026 is shelved, and its documents are in [archive](../archive).

| Document | What's in it |
|---|---|
| [identity.md](identity.md) | How a drive is recognised on each system, what was tested, and how pictures are matched to models |
| [data-and-sync.md](data-and-sync.md) | Tables, merging, the server, file lists, backups |
| [ux.md](ux.md) | Screens, states, visual style, and the research behind them |

## What the first full version does

- Lists every drive, including ones with nothing but a name.
- Keeps a list of names saved for future drives, and offers them when one is added.
- Draws the card case the way it is laid out: 12 SD slots with two microSD recesses under each. Other cases can be described with a small template.
- Shows a real picture of each drive.
- Recognises a drive when it is plugged in, asks when it isn't sure, and offers to add it when it is new.
- Lists the files on a drive and searches them while the drive is unplugged.
- Keeps a history: added, checked, formatted, emptied, erased, moved, and notes typed by hand.
- Works offline on macOS, Windows and Linux, and syncs when the server can be reached.
- Updates itself.

## What it leaves out

- Erasing or formatting drives. Catalogr only ever reads from a drive and records what happened to it.
- Watching for drives while the app is closed. The background service can come later.
- Looking inside files, finding duplicates, photo metadata, thumbnails.
- Drive health (SMART) and speed tests.
- More than one owner per library, sharing links, a web page.

## Stack

| Part | Choice | Why |
|---|---|---|
| Language | Rust for everything | Asked for |
| Interface | GPUI through [gpui-kit](https://github.com/longbridge/gpui-kit), if it passes the test in M0. Otherwise egui 0.38 | See below |
| Database | SQLite (rusqlite) on each device and on the server | One file, no database server to run, easy to back up |
| Server | axum, one binary | Same as the other home services |
| Updates | The signed updater from Tagedit | Already works on all three systems |

### Interface toolkit

egui is what the earlier apps use. Its README says looking native is not a goal, and its text and layout are most of what makes Chit look the way it does. A better-looking egui app is possible, but every improvement is drawn by hand.

GPUI is the toolkit under the Zed editor. gpui-kit 1.1.0 (21 December 2026) adds tables and lists that only draw visible rows, screen reader support, and unstyled building blocks in `gpui-base`. Its ready-made look is the common web-dashboard one, so Catalogr would use the unstyled parts and its own style from the mockups. It is a week past 1.0, which is the risk.

iced 0.14 was ruled out because its changelog has no screen reader support.

M0 builds the case screen and the drive table in GPUI and keeps it only if all of these hold:

- Memory stays under 150 MB with the case and 50 pictures open, measured on an 8 GB MacBook Air.
- It builds in CI for macOS, Windows and Linux.
- The screens match the mockups in light and dark, and text is as sharp as in a system app.
- VoiceOver reads a table row and a card slot properly.
- The release binary is under 40 MB.

If one fails and has no simple fix, the app is built in egui. The other crates don't depend on either.

### Crates

| Crate | Contents |
|---|---|
| `catalogr-core` | Records, merging, file lists, import and export. No interface code and no system calls |
| `catalogr-drives` | Finding plugged-in drives and reading their IDs, one module per system |
| `catalogr` | The app |
| `catalogr-server` | The sync server |

## Milestones

Each one ends with something usable.

### M0: tests before building

- The GPUI test above.
- Read IDs from real cards and sticks on macOS, Windows and Linux, and confirm they match across systems. So far this is proven with disk images only.
- Find out whether Windows gives a USB serial number without administrator rights.
- Check that macOS asks once for access to removable drives and remembers it after an update.

### M1: the library, version 0.1.0

- Drives, places, the case screen, the table, details, editing with undo, search by name and description, saved names.
- Import of the existing list (already transcribed from the spreadsheet) and of the card pictures already cut out.
- Import and export as JSON, export as CSV.
- Installers and the updater. These come first because every later version arrives through them.

### M2: sync

- The server, pairing a device, merging, pictures synced as files.
- Deploy to the home server on the tailnet, with nightly backups.

### M3: plugged-in drives

- Recognising, adding and matching drives.
- File lists, search across all drives, comparing two checks.
- Noticing formatted and emptied drives.

### M4: pictures by model

- Remembering a picture for a model and using it for the next drive of that model.
- Finding a picture online, and cutting a drive out of a photo inside the app.

### Later, if wanted

- A background service that notices drives while the app is closed.
- Printed labels with a QR code.
- A phone view, probably a page on the server.
- Reading serial numbers from SD cards on a Linux machine with a built-in slot.

## Decisions

| Decision | Reason |
|---|---|
| Drives are recognised by several IDs together | No single ID works everywhere. SD cards in USB readers show no serial at all |
| The app asks when a match isn't certain | A wrong automatic match would put one card's history on another |
| Each device holds the whole library | It has to work with no network, and every device is then a backup |
| The latest edit wins, field by field | One person uses it. Full merge libraries solve a harder problem than this one |
| Pictures from makers and shops stay in the private library | They are copyrighted, so they can't ship in the repo or the installers |
| The app never erases or formats | The system tools already do it, and a mistake here would destroy data |
| Settings for file lists, not for looks | The theme follows the system. There are no colour or density options |

## Answered on 21 December 2026

| Question | Answer |
|---|---|
| GPUI or egui | GPUI if it passes the test in M0 |
| Public repo | Yes, public since the same day, so updates come from GitHub Releases |
| A phone view | Not now, but possible later. The server therefore keeps the library in ordinary tables that a web page could read, and doesn't treat it as a sealed file |

## Risks

| Risk | What limits it |
|---|---|
| GPUI is young and may break between versions | Pinned version, test in M0, interface kept apart from the rest |
| Two cards of the same model and size look identical to the app after a format | It asks, and shows what it knows about each |
| A bad merge loses an edit | Every change is kept in a log for a year, and the history of a drive is only ever added to |
| macOS forgets the permission after an update | Signing with the same certificate each time, as Fidget does |
