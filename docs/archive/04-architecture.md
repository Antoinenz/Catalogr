# Architecture & Tech Stack

## Stack

- **Tauri** (Rust backend + web frontend) — smaller binaries than Electron, genuinely fast file-tree walking in Rust, good fit for an indexing-heavy app
- **SQLite** for the index (not raw JSON) — fast search, easy schema versioning, trivial for other tools to query
- **Rust `jwalk`** for fast concurrent directory scanning — comfortably outperforms a naive recursive walk on drives with hundreds of thousands of files
- **CLI as a separate thin binary** sharing the same Rust core as the GUI, so both come essentially for free

## High-level shape

```
┌─────────────────────────────┐
│   GUI (Tauri webview)        │  <- search box, drive list, tree view
└──────────────┬────────────────┘
               │ Tauri IPC
┌──────────────┴────────────────┐
│   Rust core (lib crate)        │  <- shared by GUI + CLI
│   - scanner (jwalk)            │
│   - indexer (writes to SQLite) │
│   - search (SQLite FTS5)       │
│   - EXIF extractor             │
└──────────────┬────────────────┘
               │
┌──────────────┴────────────────┐
│   catalogr-cli (thin binary)   │  <- reuses the same core crate
└─────────────────────────────────┘
               │
        ~/.catalogr/index.db (SQLite)
```

## Data model (SQLite)

```sql
drives (
  id, label, volume_uuid, total_bytes, free_bytes,
  last_scanned_at, notes, tags
)

entries (
  id, drive_id, path, name, ext, size_bytes,
  modified_at, is_dir, content_hash NULL
)
-- FTS5 virtual table over entries.name/path for instant fuzzy search

exif_data (
  entry_id, camera_make, camera_model, lens,
  taken_at, gps_lat, gps_lon
)
```

Using `volume_uuid` (not just a display label) to identify a drive means a re-plugged, renamed-but-same drive still matches correctly — an upgrade over pure name-based matching.

## Why this stack fits

Tauri's Rust core is a single crate that can be unit-tested independently of any UI. The CLI and GUI share it with zero duplication. `jwalk`'s parallel directory walking matters given DriveBuddy's own users report running 700TB+ across dozens of drives — a naive single-threaded walk would be noticeably slower at that scale.

## Suggested build order

1. Rust core: scan a path → write SQLite rows (no UI, just a script)
2. CLI: `catalogr scan /Volumes/X` and `catalogr find "term"` working end-to-end
3. Tauri shell wrapping the same core, basic search UI
4. Drive list with capacity + reveal-in-Finder/Explorer
5. EXIF + folder tree + storage breakdown
6. Package for macOS/Windows/Linux, set up GitHub Actions CI
