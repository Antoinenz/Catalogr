# Versions and releases

## Version numbers

The middle number goes up when a milestone from [the plan](../plan/plan.md) is finished. The last number goes up for fixes and small additions in between.

| Version | What it brings |
|---|---|
| 0.0.x | Builds for trying out the screens, with made-up drives. Marked as pre-releases |
| 0.1.0 | The library: your own drives, saved, with import, installers and the updater |
| 0.2.0 | Recognising plugged-in drives, and pictures by model |
| 0.3.0 | Sync between computers |
| 0.4.0 | Lists of the files on each drive |
| 1.0.0 | Everything the plan lists for the first full version, working on all three systems |

The version is written once, in the workspace `Cargo.toml`. About Catalogr shows it, and `catalogr --version` prints it.

## Making a release

1. Change `version` in `Cargo.toml` and run `cargo check`, which updates `Cargo.lock`.
2. Add an entry to `CHANGELOG.md` under a heading with the same number. It becomes the text of the release.
3. Commit, push, and look at the pictures CI took on each system (the `screens` artifacts).
4. Tag it: `git tag v0.1.0 && git push origin v0.1.0`.

The release workflow stops if the tag, `Cargo.toml` and the changelog don't agree. It starts the app on each system before packing it. To test a build without publishing it, run the workflow by hand from the Actions tab.

## What gets built

| System | Files |
|---|---|
| macOS 11 or later, Apple silicon and Intel | `.dmg` and `.zip` |
| Windows 10 or later, 64-bit | Installer for the current user, and a `.zip` |
| Linux, x86_64 and aarch64 | `.deb` and `.tar.gz`, built on Ubuntu 22.04 |
| The [sync server](server.md), Linux x86_64 and aarch64 | `catalogr-server-linux-*.tar.gz` |

`SHA256SUMS` lists the files, and `SHA256SUMS.sig` signs that list. The updater checks both.

## The updater

The app asks GitHub for the latest release when it opens and every six hours after that. Pre-releases don't count. When somebody chooses to update, it downloads the file for this system, checks it against the signed list, and then:

| Installed as | What happens |
|---|---|
| Mac app | The app is replaced and opened again. If the person can't change the app or its folder, as when another account on the Mac installed it, macOS asks for an administrator first |
| Windows installer | The new installer runs without its questions |
| Windows `.zip`, Linux `.tar.gz` | The program is replaced and started again |
| Linux `.deb`, or a folder that can't be written to | The releases page opens |

`catalogr --update` does the same from a terminal. Development builds never update themselves.

## Signing

| Key | Used for | Kept in |
|---|---|---|
| Ed25519 key | Signing `SHA256SUMS` | Repo secret `CATALOGR_SIGNING_KEY` |
| "Catalogr Self-Signed" certificate | The Mac app, so macOS sees every version as the same app | Repo secrets `CATALOGR_MACOS_CERT` and `CATALOGR_MACOS_CERT_PASSWORD` |

Copies of both are in `~/.config/catalogr-release/` on the Mac. Losing the Ed25519 key means installed apps can't check updates any more, so back that folder up.

There is no paid Apple or Microsoft certificate, so both systems warn when the app is opened for the first time.
