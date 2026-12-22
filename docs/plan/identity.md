# Recognising drives and models

Two separate questions: which drive is this, and what does this model look like. Serial numbers answer the first one, sometimes. They never answer the second.

## What each system can read

Without administrator rights, for a drive plugged in by USB unless noted.

| | macOS | Linux | Windows |
|---|---|---|---|
| USB stick serial | Yes, if the stick has one | Yes, if the stick has one | Expected, test in M0 |
| Disk inside a USB enclosure | The enclosure's serial only | Probably the disk's own serial, through udev. Not tested | The enclosure's serial, test in M0 |
| SD card in a USB reader | No serial | No serial | No serial |
| SD card in a built-in slot | Expected, not tested | Yes: serial, model name, maker, date | Not tested |
| Volume ID (changes when formatted) | Yes | Yes | Yes |
| Exact size in bytes | Yes | Yes | Yes |
| USB vendor and product ID, product name | Yes | Yes | Yes |

### Tested on 21 December 2026

- A 2.5" hard drive in a USB enclosure on macOS: the serial belongs to the enclosure's JMicron chip. The disk's own serial is hidden. The enclosure serial is still a good ID while the disk stays in it.
- A Genesys card reader on macOS: no serial for the reader or the card.
- A Raspberry Pi 5 with a card in its own slot: the card's serial, model name and date are plain files under `/sys`, readable without root. That slot holds the card the Pi starts from, so it can't be used to go through a box of cards. A machine with a free built-in slot is needed for that.
- Volume IDs across systems, with four throwaway disk images on macOS. Windows and Linux show the 4-byte serial number written when a FAT32 or exFAT volume is formatted. macOS shows a longer UUID calculated from it. The calculation below gave the right answer all four times.

```
namespace = B3E20F39-F292-11D6-97A4-00306543ECAC
exFAT:  MD5(namespace + serial as 4 bytes)
FAT32:  MD5(namespace + serial as 4 bytes + total sectors as 4 bytes, little-endian)
then set the version bits to 3 and the variant bits, as for any name-based UUID
```

So a card checked on Windows is recognised on the Mac and the other way round. Catalogr stores the 4-byte serial where it can read it, with the UUID worked out from it, and only the UUID on macOS.

On 22 December the test was repeated with the sector count read from inside the volume. For a 64 MiB FAT32 image it was 131,070, two fewer than the image holds. Catalogr only knows the size of the partition, so for FAT32 the UUID it works out on Windows or Linux can miss. exFAT has no such part and always matches.

## Matching a drive

A drive collects IDs over time. Each is stored with the date it was first and last seen: USB serial, disk serial, card serial, volume ID, GPT disk ID, exact size.

When a drive is plugged in:

1. The same disk or card serial, or the same USB serial with the same exact size: it is that drive.
2. The same volume ID and the same exact size: it is that drive.
3. The same USB serial with a different size: probably an enclosure with another disk in it. Ask.
4. The same exact size, but a new volume ID: possibly a known drive that was formatted. Ask, and show the candidates with what was on them.
5. Nothing fits: offer to add it.

Known bad serials (all zeros, `0123456789ABCDEF`, or one already used by two drives in the library) are ignored in step 1. Copying a card sector by sector copies its volume ID, so if two drives with the same volume ID turn out to exist, that ID stops counting for both.

### Formatted, emptied, erased

- A known drive was formatted if a volume ID is gone and there is a new one of the same length. The length matters because systems write some IDs differently (an NTFS volume has a long UUID on macOS and 8 characters on Windows), and can't read every filesystem. The history says what changed, such as "exFAT to APFS". The question asked when the drive isn't certain is in [check.html](mockups/check.html).
- The filesystem and volume name are stored with the IDs. A computer that doesn't see all the volume IDs a drive had only adds to them, so a card from a Raspberry Pi keeps its `ext4` after a visit to a Mac.
- A filesystem converted without a new ID gets a note in the history.
- The same volume ID with nearly all files gone was emptied: "Emptied since 1 October. 1,204 files are gone."
- Erased is something the owner records, with a date and a note, because no trace of it can be read from the drive.

The file list from before a format is always kept.

## Pictures of the exact model

### What names a model

| Drive | What identifies the model | Automatic? |
|---|---|---|
| USB stick | Vendor and product ID with the product name, such as 0781:5581 "Ultra". The size picks the variant | Yes |
| Internal or Thunderbolt SSD | The model text the disk reports | Yes |
| Disk in an enclosure | The enclosure's IDs, which name the enclosure | Only for the enclosure |
| SD or microSD in a USB reader | Nothing | Pick once, then remembered for that card |
| SD card in a built-in slot | Maker ID, short model name and date | Partly: the short name covers several products |

A picture belongs to a model, and a drive can have its own picture that takes over. The second suits old cards with handwriting on them.

### Where a picture comes from

1. The library, if the model has one.
2. A PNG or photo dropped on the drive, or pasted.
3. A web image search for the model text, done when asked, through a SearXNG address in settings. The results appear as a grid, and picking one saves it. Only the model text is sent. Serial numbers never leave the library.
4. A plain shape for the type of drive, drawn by the app.

Web pictures come from makers and shops. They are saved to the private library and synced through the private server. They are never added to this repo or to the installers.

A picture is stored as a PNG with a clear background, at most 1024 pixels on the long side, named by the hash of its contents.

### Cutting pictures out of photos

The pictures in [mockups/cards](mockups/cards) were made from phone photos taken at night. For each card, the four corners were marked in one photo, the same card was found in up to four other photos, and the copies were lined up and blended so that glare in one was covered by another. White balance, black level and uneven light were corrected per card, then the standard outline of an SD card (24 x 32 mm) or microSD card (15 x 11 mm) was applied.

What that showed:

- Marking four corners is enough to straighten a card, and the standard outline cuts it out cleanly. The app can offer this for one photo. Blending several photos stays outside the app.
- Matching by looks fails between siblings. The first attempt blended a 16 GB Transcend with the 4 GB one, because only the number differs. The app must never pick a picture because it looks similar.
- Exposure has to be corrected per card. One setting for all turned black cards blue.
- Worn and handwritten cards are better from a photo. Plain new sticks are better from a shop picture.
