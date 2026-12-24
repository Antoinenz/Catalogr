<div align="center">

<img src="assets/icon-256.png" width="112" height="112" alt="Catalogr icon" />

# Catalogr

**A library of your hard drives, USB sticks and memory cards, with what's on them and what happened to them.**

<br>

<img src="docs/screenshots/case.png" width="420" alt="The card case, drawn with a picture of each card" /> &nbsp; <img src="docs/screenshots/table.png" width="420" alt="All drives in a table" />

</div>

## What it does

- Keeps every drive with its name, picture, size, serial number and the place you keep it
- Notices a drive or card when it is plugged in, fills in what it reports, and knows it the next time
- Shows the picture of the model, from a set it fetches as needed or a [picture pack](docs/development/picture-packs.md) you add
- Lists the files on a drive when it is plugged in, so you can browse and search them when it is put away
- Draws your card case the way it is, both layers of it. Drag a card to move it
- Remembers what happened to each drive: checked, formatted, emptied, erased, and your own notes
- Keeps the library the same on all your computers, through [a small server of your own](docs/development/server.md)
- Undoes any edit, and exports everything as JSON or a spreadsheet
- Works offline on macOS, Windows and Linux, and updates itself

## Install

Download a build from [Releases](https://github.com/Antoinenz/Catalogr/releases).

| System | File |
|---|---|
| macOS 11 or later | `Catalogr-macos-universal.dmg` |
| Windows 10 or later | `catalogr-setup-windows-x86_64.exe` |
| Linux | `.deb` or `.tar.gz` |

The builds aren't signed by Apple or Microsoft, so the first start needs one more step. On a Mac, open System Settings, go to Privacy & Security and choose Open Anyway. On Windows, choose More info and then Run anyway.

## Documentation

- [The plan](docs/plan/plan.md)
- [All documents](docs/README.md)

## License

[MIT](LICENSE)
