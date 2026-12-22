# Data and sync

## Tables

The same tables exist on every device and on the server. Ids are random UUIDs made on the device, except in `ident`, where the ID is made from what the row says, so two devices that see the same thing make one row. Times are UTC.

| Table | Holds |
|---|---|
| `drive` | Name, type (hard drive, SSD, USB stick, SD, microSD, adapter, other), size, description, notes, where it is kept, where it is now if that is somewhere else, picture, serial number and model as typed in by hand, state (in use, doesn't mount, lost, given away) |
| `ident` | One row per thing read from a drive (its IDs, filesystems and volume names): drive, kind, value, first seen, last seen |
| `event` | Drive, type (added, checked, formatted, emptied, erased, moved, failed, note), when, the earliest it could have been, which device, details |
| `place` | Name, and a layout if it is a case: a template and its slots |
| `picture` | Hash, size, where it came from |
| `file_list` | Drive, volume ID and name, when, number of files and folders, total size, folders that couldn't be read, hash of the stored list |
| `change` | The log used for sync: table, row, field, value, time, device |
| `saved_name` | A name waiting for a drive |
| `device` | Name, last sync |

Only a name is needed for a drive. Everything else can stay empty.

"Kept in" is the home slot. "Now in" is where the card is at the moment if that is somewhere else, such as a camera, and it is free text. The case screen shows both: an empty slot, and a line naming what is missing and where it is.

A saved name isn't a drive, so it doesn't count in totals or show up in the table. It leaves the list when a drive takes it.

A deleted drive is marked deleted for a year, so a device that was offline doesn't bring it back, and it can be restored in that time.

### Case layouts

A layout is a list of slots with a position, a size and a type. The first template is the case in the photos: two halves, three rows, two columns, and two microSD recesses under every SD slot. Slots are named by position, such as `L2a` or `L2a.1` for the first recess under it. Those names are internal. The app says "left side, row 2, underneath".

## Merging

Every edit writes the new value and a log entry with the field, the time and the device. When two devices changed the same field, the later one wins. Different fields of the same drive both survive.

Clocks drift, so the time is a hybrid logical clock: the wall clock, plus a counter that keeps an edit made after seeing another one later than it, even on a device whose clock is behind.

Two rules go beyond that:

- History is only added to. Events from all devices are kept and sorted by date.
- If two cards end up in one slot after edits on two offline devices, both stay, and the slot shows that it holds two until one is moved.

Undo writes the old value as a new change, so it syncs like any other edit.

## Sync

The app sends its new changes and gets everyone else's: when the window opens, two seconds after an edit, and every five minutes while it is open. [Setting up the server](../development/server.md) is described separately.

| Request | Does |
|---|---|
| `POST /pair` | Swaps a one-time code for a device token. The code lasts ten minutes |
| `POST /sync` | Sends changes and the last position seen, returns newer changes and the new position |
| `POST /missing`, `PUT /blob/{hash}`, `GET /blob/{hash}` | Pictures and file lists, only when missing on one side |
| `GET /devices`, `DELETE /devices/{id}`, `POST /codes` | The paired computers, removing one, and making a code for the next |

- The server checks that a blob matches its hash and limits the size of blobs and changes.
- A token is kept in the library database on the computer, a file only its owner can read, and only a hash of it is kept on the server. Anyone who can read that file can read the library anyway, and the system keychains would add a lot for little. A computer can be removed from the sync settings of any other.
- A computer remembers the last change it saw on the server. If the server no longer has it, because it was restored or set up again, the computer starts over from the beginning in both directions.
- A newer app may add fields. Older apps and the server keep the ones they don't know and pass them on, so everything can be updated one at a time.
- With no server set up, nothing is sent anywhere and nothing in the app is missing except sync.

The sidebar shows sync only when something is wrong: "Not synced since Tuesday. The server can't be reached."

### Where it runs

On a home server, next to other small services, reachable over a private network only. One binary, one SQLite file and one folder of blobs, expected to use well under 100 MB of memory.

The folder is added to the nightly backup, with a copy of the database made by SQLite's own backup command first, so the copy is never half-written. Since every device holds the full library, losing the server means pairing the devices with a new one.

### Looked at and left out

| Option | Why not |
|---|---|
| Postgres | A server to run and update for a library of a few megabytes, and the devices would still need a local copy |
| The database file in OneDrive or on a network share | SQLite files get damaged when a sync tool copies them mid-write or two machines write at once |
| A CRDT library | Built for several people typing in the same text. Here a field is replaced whole |
| Turso or another hosted database | The library should stay on own hardware |

## File lists

Listing walks the volume and stores the path, size and modified date of each file and folder. It reads names only, never file contents. The list is compressed and kept under its hash in the `lists` folder, and synced like a picture.

Measured on a 500 GB hard drive with 46,630 entries, 202.5 GB used:

| | |
|---|---|
| Walking the drive | 14.2 s |
| Compressed list | 0.5 MB |
| The same list as a searchable table | 1.7 MB |
| Searching a million names with a plain scan | 66 ms |

A plain scan is fast enough, so there is no search index. Lists are unpacked in the background when the files screen needs them.

- A list that is the same as the one before only moves its date on. One that differs is kept next to it, and the history gets the counts of files added, removed and changed. A change of an exact number of quarter hours in a file's date isn't counted, since some filesystems keep local time.
- A volume that had files and now has none is written down as emptied.
- The last five lists of a volume are kept. Of a volume that has since been formatted, the last one.
- System folders such as `.Spotlight-V100`, `System Volume Information` and the trash are skipped, and so are the Mac's `._` files. A Time Machine backup folder is listed but not gone into. Links aren't followed. Folders that can't be read are counted.
- A drive the app is sure about is listed when it is plugged in, while the app is open. This can be turned off for one drive or for all.
- Stop ends a listing, and so does pulling the drive out. The half-made list is thrown away.

## Import and export

- JSON holds the whole library, pictures included as files next to it. It is the import format too.
- CSV has one row per drive, for a spreadsheet.
- The present list is about 15 drives and ten saved names. It has been transcribed by hand to JSON, so there is no spreadsheet importer to write.

## Tests

- Merging: random edits on three devices in random order must end up the same everywhere.
- Volume IDs: FAT32, exFAT and HFS+ disk images made during the test on macOS, loop devices on Linux.
- File lists: a folder with odd names (emoji, very long, invalid Unicode on Linux) survives storing and comparing.
- Old library files: one from each released version is opened by the current one.
