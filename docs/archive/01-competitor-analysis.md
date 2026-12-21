# DriveBuddy — Competitor Analysis

Source: [drive-buddy.io](https://www.drive-buddy.io/) (canonical: drivebuddy.app, currently unrelated/for sale — the live product is at drive-buddy.io), plus reviews (Newsshooter, WaveInformer) and a third-party Raycast extension.

Note: there is a *different, unrelated* app also called "Drive Buddy" (by Squiblo) that's a Google Drive desktop client. Not the same product — not analyzed here.

## What it is

An offline drive-indexing and search app for macOS, aimed at people who own many external hard drives — videographers, photographers, audio engineers — and lose track of which drive has which file.

## Core feature set

**Indexing & search**
- Plug in a drive once → builds a local, on-device index (filenames, paths, metadata — not file contents)
- Search across *all* indexed drives by name, even when the drive is unplugged/on a shelf
- "Reveal in Finder" once the right drive is reconnected
- Optional auto re-index on connect

**Storage insight**
- Visual breakdown of storage by file type
- Full folder tree browsing
- Total / used / free space per drive at a glance
- Sort/filter drives by free space (useful for picking which drive to grab for a shoot)

**Data portability**
- Export/import indexed drive data to move between computers
- CSV export of drive info

**Ecosystem**
- Third-party Raycast extension reads DriveBuddy's local JSON index files for quick search from Raycast (fuzzy matching via Levenshtein distance)

## Constraints / gaps (as of writing)

- **macOS only** (13.5+) — Windows described as "in the works," no ship date
- **No NAS/network drive support** — listed as a "high-priority" planned feature, not shipped
- **No file-content search** — filenames/paths only
- **No duplicate detection**
- **Closed/proprietary** — though the index format is JSON and reverse-engineerable (per the Raycast extension), it's not officially documented

## Pricing & positioning

- $19.99 one-time (DriveBuddy Pro), no subscription
- Marketed as "100% private — no cloud, no tracking"
- Strong word-of-mouth from video/audio professionals with large drive collections (one review cites a user indexing 149 drives / 748TB)

## Takeaway

The product is small, focused, and well-executed within a narrow scope. The opportunity is less about doing the same thing better and more about:
1. Shipping cross-platform for real (not "in the works")
2. Going deeper on the *photo/video* use case specifically (EXIF, near-duplicate detection)
3. Being open — documented index format, CLI, scriptability
