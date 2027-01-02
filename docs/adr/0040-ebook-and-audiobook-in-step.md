# 0040: An ebook and its audiobook in step

Status: accepted (2027-01-01, the owner asked for it; details settled 2027-01-02).

## Context
Since ADR 0006 an ebook and its audiobook are one book with one rating, but two places: who listens on the way home has to look for the page in
the evening. It is the feature most asked for at Audiobookshelf that fits moreader (98 and 70 votes). Storyteller and BookOrbit solve it with an
aligner: a speech model gives the probable letters for every moment of the audio, and the text of the book is laid over them. It needs no
transcription, but a model, a lot of memory and minutes to hours of a processor: nothing for the server itself (ADR 0018: 31 MB idle).

**What the owner decided (2027-01-02):** one container, as today; moreader's licence may change if it has to.

## Decision
**One map, two levels.** What joins the two formats is a list of **anchors** in order: a moment of the audio (seconds on the whole book) and a place
in the text (`href`, `progression`). Between two anchors everything is estimated in proportion. Level 1 has an anchor for each chapter, level 2 one
for each sentence. The clients know one format and one rule.

### Level 1: chapters, by the server, for every pair
- For a book with an ebook (EPUB) and an audiobook that has chapters, the server pairs the chapters of both: by titles and numbers ("Chapter Twelve",
  "12", "XII", "Capítulo 12"), and by length, the share of the text against the share of the time. Both are in order; front matter, credits and an
  introduction on one side only are left out. It is pure code over the contents, the lengths of the text and the chapters, in `domain`.
- **Only when it is sound:** at least 5 chapters paired, at least 70% of the text and of the time covered, and a steady number of letters per
  second from chapter to chapter. Otherwise there is no map, and nothing is offered. Rather none than a wrong one.
- It is made when a book with both formats is opened, and kept (migration 0031) with the fingerprints of both files; a changed file or chapter
  list makes it anew.

### Level 2: sentences, in the same container, when an admin asks for it
- **The aligner is ours, in Rust, in the same binary** (`moreader align`, as `moreader dict build`): the audio is decoded with what the scanner uses, a small speech
  model (a CTC model such as QuartzNet, some tens of MB per language) runs with `tract` (pure Rust, MIT/Apache-2.0), and the known text is laid over its answer
  chapter by chapter, between the anchors of level 1. No Node, no ffmpeg, no second image; moreader stays MIT and its image small.
- **It runs as a process of its own** that the server starts for one job and that ends with it, so the server is as small as before afterwards. At low priority, one job at a time, with a
  limit of memory it keeps to; the audio is read and answered piece by piece, never as a whole. It can be stopped and goes on where it was after a restart.
- **The model is not in the image.** An admin installs the voice model of a language as they install a dictionary (ADR 0020): downloaded once, checked, kept in the config folder, removable. Only
  models whose licence allows it; the licence is shown.
- It keeps **only times**: some tens of KB per book, in the database. No book is written, no audio copied.
- An admin starts it in the book's gear ("Follow the voice…"), sees the progress, and can stop or remove it. A result that matches less than 80% of the sentences is shown as
  doubtful and not used before the admin says so.
- **First a trial** on public domain books (LibriVox, in English and Portuguese): exactness (at least 90% of the sentences within one second), time (an hour of audio in at most
  10 minutes on four cores) and memory (at most 1.5 GB). If it fails these, the fallback is `@storyteller/align` in the same container. That brings Node and `@storyteller/ghost-story`, which
  is GPL-3.0: moreader would then become GPL-3.0, which the owner allows, and its image several hundred MB larger.

### Places
- The two formats keep a place each. Moving one never moves the other silently.
- Opening one format when the other was used later and is somewhere else offers "You listened on, to about here" / "You read on, to about here", with
  the words of the place, in the same bar that speaks of another device. With sentences the word "about" goes.
- The answer is remembered: declined once, it is not offered again until the other place moves.
- The map travels with a download: the offer works offline.
- "Another device is further" (ADR 0015) comes first; only one question at a time.

### Following the voice (level 2)
In the ebook reader, "Listen" plays the audiobook of the book from the page on screen. The sentence being spoken is marked and the page turns with it. Turning a page by
hand lets go of the voice until "Back to the voice". The player is the audiobook's own (speed, sleep timer, headset, notification).

## API (additions)
- `GET /api/v1/works/{id}/in-step` -> `{level, ebook_item_id, audio_item_id, anchors: [[seconds, chapter, progression]], chapters: [href], made_at}`, `204` when there is no map (one format, or no match). `ETag`.
- Admin: `POST`, `GET`, `DELETE /api/v1/works/{id}/alignment`; the voice models beside the dictionaries (`/api/v1/voice-models…`).
- `info.features.in_step`.

## Order
First level 1 in server, web and app. At the same time the trial of the aligner. Then level 2 and "Listen" in the reader.

## Rejected
- Whisper on the server or on the phone: slower and less exact than aligning a text that is known.
- EPUBs with audio inside (media overlays) as a result: a second copy of the audio, and a file in the library.
- A second container for the aligner (the plan of 2027-01-01): the owner wants one.
- Estimating over the whole book without chapters: an introduction or credits move everything by minutes.

## Level 1 as built (2027-01-02)
What the decision left open, settled while building:

**The map.** `anchors` holds the start and end of every paired chapter, and every file boundary inside one (as the end of one file and the
start of the next, at the moment the share of letters gives). So two anchors next to each other are in one file, or nothing is read between
them, and a client needs no lengths. `titles: [{seconds, title}]` gives the words of a place, so that an offer needs nothing else, offline too.
`?item=` asks for the pair with that item: the one being opened counts as used.

**The pairing.** Numbers in digits, Roman numerals and words (English, Portuguese), "Part", "Letter", prologue, epilogue, and the words of the
name, weighed against the letters per second of each pair, in order (dynamic programming). One audio chapter may hold several of the text when
its title names them ("Chapters 1-3", "Capítulos I a V", "01 … - 02 …"); "Chapter 24, Part 1" and "Part 2" are one. A multi-file audiobook
without a chapter list is read a chapter a file. The contents are taken with and without their
sections, and the map that covers most wins. Project Gutenberg's licence (`id="pg-footer"`) is not counted as the book.

**Steady** means: the middle pace of the pairs is 8 to 24 letters a second (people read aloud at 10 to 19; an abridged recording against the
whole text is far above), a pair reading more than 1.4 times faster or slower than that is dropped (2 times under three minutes, where a
heading weighs), and at most one pair in seven may be dropped. Audio cut into equal pieces (four in five within 1 %) has no chapters.

**Names against numbers** (2027-01-02, the owner reads in Portuguese). When nine in ten entries of one side are names alone and of the
other numbers alone, as Machado de Assis' contents ("Olhos de ressaca") against LibriVox ("Capítulos XXXI a XXXV"), the titles say nothing
against each other: the n-th chapter of the named side is chapter n, and the lengths alone show where the counting starts (after up to 29
entries of front matter). It needs at least 12 chapters and 6 pieces to compare; a correlation of letters with seconds, piece by piece, of
at least 0.90; a mean distance of a piece's pace from the book's (a logarithm) of at most 0.10; and both neighbouring countings, one chapter
off, at least 1.4 times more uneven. *Dom Casmurro* gives 0.95 and 0.076 (neighbours 0.18 and 0.13), *Brás Cubas* 0.99 and 0.039 (0.12 and
0.14). Chapters of nearly one length prove nothing and give no map.

A chapter missing from the contents puts all that follows one off. A run at either end that reads better one off (by 0.22, summed: twelve
readers' paces give runs of 0.16, a real gap 0.29) is cut away, and no map is made when that is more than a tenth. Project Gutenberg's
*Brás Cubas* lacks chapter CLVI in its contents: 155 of 160 chapters are mapped, the last five are not. This is not a proof. Removing each
entry of the two books in turn, most removals give no map or a right one; in 9 of 153 (*Dom Casmurro*) and 20 of 167 (*Brás Cubas*) some
places are one chapter off, at most 9 % and 14 % of them.

LibriVox names its MP3 files by number only and says the chapters in their title tags, so when the files are the chapters, the tags are read
as the map is made (and the file names when the tags give no map).

**No map** therefore also for: a recording whose chapter timings are wrong, an audiobook in a few large parts, and languages written without spaces,
whose letters per second fall outside the range. Nothing is made of a book whose files pass 64 MB of markup or that takes more than 20 s.

**Somewhere else** means more than 2 % of the paired audio or the length of the chapter the reader is in, whichever is less, and in any case
more than 120 s (about a page). Finished is 99 % in either format. "Declined" is kept on the device it was said on (the browser; the app's
Room cache), and holds until the other place is 60 s away from where it was.

**Android.** The maps are rows of the existing `journal_cache` table (no new Room version), written when a download of either format
completes and whenever one is asked for. The question in the reader is a dialog, as "another device is further" is there; in the player a
line. The menu entry of the book page opens the format as always and the reader
or player then goes there without asking. Nothing is asked in the car or from a headset.
