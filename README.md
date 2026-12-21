# Catalogr

**A library of your hard drives, USB sticks and memory cards, with what's on them and what happened to them.**

![The card case screen](docs/plan/mockups/case.png)

Early days: the screens run on made-up drives, and nothing is saved yet. The picture above is a mockup.

- Every drive with its name, picture, size, serial number and the place it is kept
- Your card case drawn the way it is, both layers of it
- A list of the files on each drive that can be searched while it is unplugged
- A history: checked, formatted, emptied, erased
- Works offline on macOS, Windows and Linux, and syncs through your own small server

Written in Rust with [GPUI](https://www.gpui.rs). The plan starts at [docs/plan/plan.md](docs/plan/plan.md), and `cargo run` starts what there is.

## License

[MIT](LICENSE)
