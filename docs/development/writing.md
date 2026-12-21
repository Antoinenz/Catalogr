# Writing style

This covers every string in the app and every document in this repo. `scripts/check-writing.sh` catches the mechanical slips.

Most rules here come from Wikipedia's [Signs of AI writing](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing), read in December 2026. That page is a list of symptoms. One listed word proves nothing, and swapping it for a synonym fixes nothing. If a line sounds generated, the usual cause is that it has nothing specific to say, so add the fact or delete the line.

## Say what happens

- Use the plain verb. "Is" and "has" are fine.
- Name the thing and give the number: "212 files added since 1 October", "500 GB", "never checked".
- Say how the app knows something when that matters: "The card reader doesn't pass on a serial number".
- One idea per sentence, and let the lengths vary.
- Leave out why something is important. The sentence should show it.
- If the app isn't sure, say what it is unsure about and ask.

## Patterns to avoid

- Contrast set-ups: "not just X, but Y", "it's not X, it's Y", "Y rather than X" when nobody mentioned X.
- Three items by reflex. Two things make a list of two.
- A trailing "-ing" clause that adds a judgement: "..., making it easy to find any file".
- Loose links between things: "in connection with", "associated with", "related to". Say what the link is.
- Vague sources ("experts say") and talk about sources ("limited information is available").
- A general compliment where a detail should be: "a wide range of drives" for "USB sticks, SD cards and hard drives".
- Wrap-ups, "challenges and future" sections, and chat lines such as "Let me know".
- Text meant for the developer showing up in the app: placeholder copy, internal ids, "TODO".

## Words to leave out

| Avoid | Write instead |
|---|---|
| delve, deep dive | look at, read |
| crucial, pivotal, vital, key (as an adjective) | say what depends on it, or drop it |
| robust, seamless, comprehensive, holistic | say what it handles |
| enhance, elevate, streamline, empower, supercharge | say what changes |
| leverage, utilize | use |
| showcase, highlight, underscore, emphasize (as verbs) | show |
| landscape, tapestry, realm, ecosystem | drop it |
| intricate, multifaceted, nuanced, meticulous | say what is complicated about it |
| vibrant, rich, testament, enduring | drop it |
| ensure | make sure, or say what it does |
| effortless, powerful, smart | drop it |

A listed word is fine when it is the literal name of something. Put `writing-ok` in a comment on that line.

## Formatting

- Sentence case for headings, buttons and menus.
- No emoji, exclamation marks, em dashes or curly quotes in source files.
- No bold inside sentences, and no lists made of bold labels followed by text.
- Headings only where a reader would want to jump.

## Text in the app

- A button names its result: "Add drive", "It's another drive…". Never "OK", "Submit" or "Confirm".
- Labels are everyday words: "What's on it", "Kept in", "Checked". The database terms (volume, mount point, tombstone) stay out of the way, except "Volume ID", which is what the value is called elsewhere.
- Empty screens say what goes there and give the button that starts it. While something loads, say that it is loading, never that there is nothing.
- Errors say what went wrong and what to do: "Can't read this card. macOS hasn't allowed Catalogr to open removable drives. Open Privacy settings." No "Oops" and no "Something went wrong".
- Dates are as short as they can be: "14 Dec" this year, "Aug 2025" before that, the full date and time on hover.
- An ellipsis only where a click opens something that asks for more.
- History lines start with the event: "Formatted: exFAT to FAT32." "Checked on MacBook. No changes."

## Release notes

Short lines on what changed for the person using it, under Added, Changed and Fixed.
