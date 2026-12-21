# Feature Scope

Split into tiers so parity (Tier 0/1) ships before the harder differentiators (Tier 2).

## Tier 0 — must-have to be a usable clone

- Scan a mounted drive, walk the filesystem, record path / name / size / modified date / type into a local SQLite index
- Instant fuzzy search across all indexed drives, even when unmounted
- Show which drive a result lives on + free/used/total space per drive
- "Reveal in file manager" when the drive is currently mounted
- Re-scan / refresh an existing drive
- Remove a drive from the index

## Tier 1 — parity plus early differentiators

- Folder tree browser per indexed drive
- Storage breakdown by file type (simple treemap or bar chart)
- CSV export of drive contents
- EXIF extraction for photos/videos (camera, lens, date, GPS) — searchable/filterable
- Cross-platform packaging: macOS, Windows, Linux from the same codebase

**Recommendation: ship Tier 0 + Tier 1 as v1.0.** That alone beats DriveBuddy on true cross-platform support, EXIF search, and an open format — without touching the harder Tier 2 work.

## Tier 2 — the "even better" features

- Optional content indexing (PDF text, docx, plain text/code) for deep search
- Duplicate file detection via content hash, across drives
- NAS/network share scanning (SMB/NFS)
- Tags/collections on drives (e.g. "2024 shoots," "archive," "backup")
- CLI companion (`catalogr find "b-roll drone"`) sharing the same index as the GUI
- Plugin-friendly, documented index schema so third-party tools (e.g. a Raycast extension) are trivial to build
