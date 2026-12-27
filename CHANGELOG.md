# Changelog

## 0.5.2

- Apacer drives and cards are listed under Apacer when choosing a model, not under SanDisk.

## 0.5.1

- Only the list of models is downloaded up front, not every picture. Each picture comes the first time it is shown or given to a drive, and is kept.

## 0.5.0

- Pictures of drives are there without doing anything: they download the first time the app opens. A picture pack you add yourself is used instead.
- `catalogr-server pictures` offers a set of pictures for the app to download, to host your own.

## 0.4.1

- A picture pack can now match plugged-in Samsung, Lexar, Kingston and other makers' drives, not only SanDisk and WD ones.
- Choosing a model, the makers in the picture pack are listed above the pictures, to narrow them down.

## 0.4.0

Find a file without finding the drive.

- A drive in the library is listed when it is plugged in: the names, sizes and dates of its files, never what is in them. It can be turned off for one drive (More) or for all (Library).
- Files, a new screen, browses the lists and searches all drives at once. Show in Finder opens a file while its drive is plugged in.
- The history says how many files were added, removed or changed since last time, and when a card has been emptied.
- Lists are synced and exported with the rest of the library.
- A library opened by this version can't be opened by an older one.

## 0.3.0

Your library on all your computers, through a server of your own.

- Sync (Library, then Sync): pair each computer with a code. Changes are sent a couple of seconds after you make them, and pictures go with them.
- The server, `catalogr-server`, is a new download for Linux. [Setting it up](https://github.com/Antoinenz/Catalogr/blob/main/docs/development/server.md).
- Undo leaves alone what another computer has changed since.
- Importing the same file on two computers that sync makes one of each place.

## 0.2.2

- A drive's details show its filesystem and volume name, as they were when it was last plugged in. Search finds them.
- The history says what a format changed, such as exFAT to APFS.
- An NTFS drive that moves between a Mac and a Windows or Linux computer is no longer taken for formatted.

## 0.2.1

- Updating on a Mac now asks for an administrator when another account on the Mac installed Catalogr. Before, the update stopped with "Permission denied".

## 0.2.0

Plug a drive in and Catalogr picks it up.

- A new drive opens a form with its size, type and serial number filled in.
- A drive you have added is recognised the next time, and its details show what is free on it.
- A card that was formatted, or a drive you typed in by hand, is offered as "Is it one of these?". A format is written in the history.
- Picture packs: add a folder of product pictures and a list of model numbers (Library, then Add a picture pack). Typing a model number brings its picture.
- A USB stick or SSD that reports its name gets its model and picture by itself. A card reports no model, so you pick it from the pictures.
- `catalogr --drives` says what the computer reports about the drives plugged in.

The library gains a table, so 0.1.0 can't open it afterwards.

## 0.1.0

The library is real now: your own drives, saved on this computer.

- Add, edit and delete drives, with their size, type, serial number, model, notes, picture and the place they are kept. Click a value to change it.
- Click an empty slot in the card case to add the card that goes there.
- Places of your own: card cases, drawers, shelves.
- A history for each drive. Add what happened today, or write a note with any date.
- Names saved for later, offered when you add a drive.
- Undo and redo for everything.
- Import and export the whole library with its pictures, or export a spreadsheet.
- Updates. A newer version shows up at the bottom of the sidebar, and one click installs it.

A library made with this version will open in later ones.

## 0.0.1

The first build, for trying out the screens. It shows made-up drives, and nothing you change is saved.

- The card case with both layers. Drag cards between slots, and hold the space bar to look underneath.
- Every drive in one table, grouped by type, with search.
- Click a name or a description to change it. Undo takes it back.
- Light and dark, following the system.

These don't do anything yet: Add drive, Add a picture, and the desk drawer. There is no updater yet either, so 0.1.0 has to be downloaded by hand.
