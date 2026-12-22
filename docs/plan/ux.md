# Interface

What it is for, from most to least often:

1. Find out which drive something is on.
2. Find out what is on this card, and whether it can be wiped.
3. Find an empty card, and where it is.
4. Record a new drive.
5. Fix or add details.

A library is 20 to 100 drives. The design is for that size, with a table that still works at a thousand.

## Screens

The mockups use a made-up library. The pictures of the cards are real.

### Card case

![Card case](mockups/case.png)

Opens to the case drawn as it is in real life, dark foam and all, with the real cards in their slots. The caption is what's on the card. Two small rectangles show how many microSD cards are underneath.

- The Cards and Underneath buttons switch between the two layers. Holding the space bar shows the other layer while it is held.
- Dragging a card to another slot moves it. If the slot is taken, the two swap. Undo brings both back.
- An empty slot offers "Put a card here" when clicked, with the cards that are out listed first.
- "Not in the case" lists cards whose home is this case, with where they are now.
- A search dims the cards that don't match and leaves them where they are.

![Underneath](mockups/case-underneath.png)

### Drives

![Drives](mockups/drives.png)

A table grouped by type. The first column is the picture and the name, because that is how a drive is recognised. Clicking a column header sorts, and sorting by date checked puts never-checked drives first. A filter shows as a removable word next to the search box, so a short list is never a surprise.

Details open on the right. They read as text. Clicking a value edits it in place, Return saves, Escape puts it back. There is no edit mode and no save button.

### New drive

![New drive](mockups/new-drive.png)

A drive the app hasn't seen before. The name is ready to be typed, the model is filled in from the drive, and the picture comes from the library if that model has one. Names saved for later are listed under the field, and clicking one uses it.

### Not sure

![A formatted card](mockups/check.png)

Shown when a drive looks like a known one that was formatted. The two sides are compared, and the text says what will be written in the history. The question stays in the sidebar until it is answered and never opens by itself.

### Files

Without a search it lists the drives that have been listed, and each one can be browsed, including its older lists. The search box looks through the names in the current list of every drive, and each result says which drive and folder it is in. Choosing one shows its folder. If the drive is plugged in, "Show in Finder" or "Show in its folder" opens it.

### History

Everything that happened to every drive, newest first, with a filter by type.

### Settings

Sync, Checking, Pictures, Updates. A normal window of rows with one line of explanation where a label isn't enough.

## Other states

| State | What is shown |
|---|---|
| First start | "Add your first drive. Plug one in, or type its name." with a button, and "Import a library" below it |
| Library still opening | The window with its sidebar and no rows. "Opening the library" appears after half a second |
| A place with nothing in it | "Nothing is kept here yet", with a button to choose drives |
| No search results | "No drives match 'gopro'. 3 files do.", with a link to them |
| Drive never checked | "Not checked yet. Plug it in to record its ID and list its files." |
| Listing | The files counted so far, under the drive in the sidebar and in its details, with a stop button there |
| Unplugged while listing | The half-made list is thrown away and the last complete one stays |
| No permission | What the system blocked, and a button to the right settings page |
| Drive that doesn't mount | "Doesn't mount" in the warning colour in the table and details |
| Server can't be reached | One line at the bottom of the sidebar with the date of the last sync |
| Edited on two devices | Nothing. The later edit is used, and the earlier value is in the history |
| Update ready | "Version 0.3 is ready" at the bottom of the sidebar, with "Restart to update" |

Deleting a drive asks nothing. It disappears with "Deleted Mabel. Undo" at the bottom of the window. The only question with a red button is deleting a case that still has cards in it.

## Keyboard

| Keys | Does |
|---|---|
| Cmd/Ctrl F | Search |
| Cmd/Ctrl N | Add a drive |
| Cmd/Ctrl 1, 2, 3 | Drives, Card case, Files |
| Arrows | Move between rows, or between slots by position |
| Space, held | The other layer of the case |
| Return | Edit the name |
| Cmd/Ctrl Z | Undo |
| Delete | Delete, with undo |

Every slot and row has a text name for screen readers: "Extreme PLUS 32 GB, Camera, right side, row 1".

## Visual style

The pictures are the colour. Everything around them is neutral, so the cards stand out and nothing competes with them.

- One accent colour, the system's own where the system gives it, used for selection, focus and the main button. Never for decoration.
- One warning colour, used for "Doesn't mount" and failures. Healthy drives get no green tick.
- The system font at 13 px, 15 px for a title and 20 px for a question. Weight 400 and 600. Figures line up in columns.
- Serial numbers and volume IDs are the only text in a fixed-width font, because people compare them character by character.
- Lines separate things. Boxes are kept for what can be typed in or pressed.
- One title bar, joined with the toolbar, with the system's own window buttons.
- Light and dark follow the system.
- Motion only where something moves: a card going to another slot, the layers switching. None when the system asks for reduced motion.

### Colours

| | Light | Dark | Contrast on the background |
|---|---|---|---|
| Background | `#fcfcfd` | `#1b1c1e` | |
| Sidebar | `#eff0f2` | `#242528` | |
| Text | `#1d1f22` | `#e7e8ea` | 16.1 and 13.9 |
| Second text | `#5a6067` | `#a5aab0` | 6.2 and 7.3, lowest 4.5 on a selected row |
| Accent | `#0a60d0` | `#3d8bf2` | 5.7 and 5.0 |
| Main button | `#0a60d0` | `#2a6fd0` | White text 5.8 and 4.9 |
| Warning | `#9a3b12` | `#f0a07c` | 6.8 and 8.1 |
| Selection | `#dce8f8` | `#26405f` | |

The case keeps its own colours in both themes, since the real one doesn't change either.

## Better than Chit

Chit works, and its screen shows what to change:

| Chit | Catalogr |
|---|---|
| Four dark columns of equal weight | One main area, a quiet sidebar, and details on the right |
| Every value in a box | Values read as text until clicked |
| Green for the logo, buttons, totals and states | Accent for selection only |
| Large text with few rows | 13 px text in 27 px rows, about 18 drives in view |
| Dim labels that are hard to read | Second text at 4.5 or better everywhere |
| Dark only | Follows the system |
| A separate title bar above the app | Joined with the toolbar |

## What gives away a generated interface

Collected from the sources below, with what Catalogr does about each. Banning a habit usually makes a model reach for the next one on the list, so each row has a positive choice as well.

| Common habit | Here |
|---|---|
| Everything in rounded cards, cards inside cards | Lines and spacing. The only card shapes are pictures of cards |
| A row of big numbers at the top | No dashboard. Counts sit next to the thing they count |
| Coloured pills and dots for every state | Plain words, and colour only for a problem |
| Purple to blue gradients, glass, glows | Flat neutral surfaces |
| Cream background with a serif heading, the newer default | The system font and plain grey |
| A coloured line down the left of a box | Not used |
| Small capitals above every heading | Not used |
| Fixed-width font for a technical feel | Serial numbers and IDs only |
| An icon beside every label | Words in the sidebar and buttons. Icons only where the system has a known one |
| A dialog for everything | Editing in place, undo in place of questions |
| Everything centred, with the same space everywhere | Left aligned, tight inside a group and open between groups |
| Hover effects that lift and scale | A background change |
| Perfect sample data: round numbers, equal lengths | Designed with half-empty records, names that are too long, and cards that don't mount |
| Only the full screen is designed | The table of states above |
| Vague text and leftover notes to the developer | [Writing style](../development/writing.md) and its check script |

### How each screen is reviewed

1. Build it from the mockup and the rules above.
2. Look at screenshots in light, dark, 1080 px and 1600 px wide, with an empty library, a normal one and one with a thousand drives.
3. In a separate session that hasn't seen the code, list only what could be removed or doesn't look like it belongs. Nothing is added in this step.
4. Go through it with the keyboard and with VoiceOver.

## Other apps

| App | Worth knowing |
|---|---|
| [DriveBuddy](https://www.drive-buddy.io/) | macOS only. Finds files on unplugged drives. See [the earlier notes](../archive/01-competitor-analysis.md) |
| [DriveShelf](https://alternativeto.net/software/driveshelf/about/) | Mac with a read-only iPhone app, paid once, with sync |
| [Drive Atlas](https://alternativeto.net/software/drive-atlas/about/) | Fully offline, keeps speed test history |
| NeoFinder, WinCatalog, DiskCatalogMaker, Katalog, VVV | Older catalogue apps built around the file list. The drive itself is one row in a tree |
| [MemoryTracker](https://morphilmapps.github.io/memorytracker.html) | iPhone and Mac. Memory cards with photos, kept in iCloud |

None of the ones found draws the case the cards are kept in, or keeps a history of formats.

## Sources

- Signs of generated design: [60 signs of AI slop in UI design](https://supercharge.design/blog/60-signs-of-ai-slop-in-ui-design), [UI smells and the two-step audit](https://yage.ai/share/llm-ui-smells-two-step-audit-en-20261212.md), [pixelslop's pattern list](https://cdn.jsdelivr.net/npm/pixelslop@0.3.8/dist/skill/resources/ai-slop-patterns.md) <!-- writing-ok -->
- Generated writing: [Wikipedia, Signs of AI writing](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing)
- Tables, empty screens and questions: Nielsen Norman Group on [data tables](https://www.nngroup.com/articles/data-tables/), [empty states](https://www.nngroup.com/articles/empty-state-interface-design/) and [confirmation dialogs](https://www.nngroup.com/articles/confirmation-dialog/)
- Type sizes: [Windows typography](https://learn.microsoft.com/en-us/windows/apps/design/signature-experiences/typography)
- Toolkits: [gpui-kit](https://github.com/longbridge/gpui-kit), [egui README](https://github.com/emilk/egui), [iced changelog](https://github.com/iced-rs/iced/blob/master/CHANGELOG.md)
- Drive IDs: [Linux SD card attributes](https://docs.kernel.org/driver-api/mmc/mmc-dev-attrs.html), [Windows storage queries](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-ioctl_storage_query_property), [usb.ids](https://github.com/usbids/usbids)
