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
whose letters per second fall outside the range. Nothing is made of a book whose files pass 64 MB of markup or that takes more than 20 s. Of a
chapter's name the first 20 words are compared. A map that was begun is finished and kept, also when whoever asked is gone; two books are read at a time.

**Somewhere else** means more than 2 % of the paired audio or the length of the chapter the reader is in, whichever is less, and in any case
more than 120 s (about a page). Finished is 99 % in either format. "Declined" is kept on the device it was said on (the browser; the app's
Room cache), and holds until the other place is 60 s away from where it was.

**Android.** The maps are rows of the existing `journal_cache` table (no new Room version), written when a download of either format
completes and whenever one is asked for. The question in the reader is a dialog, as "another device is further" is there; in the player a
line. The menu entry of the book page opens the format as always and the reader
or player then goes there without asking. Nothing is asked in the car or from a headset.

## The trial (2027-01-02)

**Passed: level 2 is built on this aligner.** Pure Rust (`tract`), in the one binary; no ONNX Runtime, no Node, no fallback.

| Goal | Asked | Measured |
|---|---|---|
| Sentences within one second | 90% | 97 to 100% on each of eight recordings (97 to 100% within 0.25 s) |
| Time for an hour of audio, four cores | 10 min | about 1 min (2 h 43 min in 134 to 170 s) |
| Peak memory | 1.5 GB | 0.38 GB |

**What there is:** the crate `crates/align` (decode, model, align; no network) and the hidden command `moreader align --model <dir> --epub
<file> --audio <file>... --out <json> [--language en|pt] [--threads n] [--memory-mb n]`. A model folder is `model.onnx`, `vocab.txt` and
`voice.json` (`{"language":"en"}`). Nothing is wired into the server, the API or the clients, and level 1's anchors are not used yet.

**How it works.** 30 s windows (2 s of context each side), several at once. The letters the model hears are matched with the text by stretches that
occur once in the whole book (which finds the chapter, and passes over credits and foreign audio), and between two such places a CTC forced
alignment lays the text over the frames, with a "star" for audio that is not in the text and a "gap" that leaves text unread at an open end or a skipped
stretch. A sentence is matched when its letters are heard (confidence 0.4 or more). Because of the gap, a book whose audio covers one chapter
gives that chapter and nothing else.

### Models
Both are NeMo QuartzNet 15x5, character CTC, exported to ONNX by OpenVoiceOS; no conversion of ours was needed.

| | English | Portuguese (Brazilian) |
|---|---|---|
| Hugging Face (`OpenVoiceOS-Model-Exports/`) | `stt_en_quartznet15x5_onnx` at `7a983936e91e` | `dominguesm-stt_pt_quartznet15x5_ctc_small_onnx` at `f05e27624aa9` |
| Licence (model card) | CC-BY-4.0 (weights: NVIDIA) | CC-BY-4.0 (weights: dominguesm, 26 h of Common Voice) |
| `model.onnx` | 75,611,329 bytes | 75,607,229 bytes |
| SHA-256 | `a8e0a53087cb5deacc90653f186e774906bdee7c54d58f6e0656816f3e571d12` | `fdfa875c79770d7b552cb60a30942848f6ffbcef6ea4586cf9c49ab160e68639` |
| `vocab.txt` SHA-256 (141 and 136 bytes) | `030853bf8c7ccc1e0673cd8359ccc7c91ea507d2adab6be7c7789e24013a86aa` | `8c5904087fc3543269405843f0c7a16084b7e1148f177f0374e14a4bd08f631d` |
| Letters | space, a to z, `'`, blank (29) | space, a to z without accents, blank (28) |

Input: **mel features**, not samples: 16 kHz, pre-emphasis 0.97, 20 ms Hann window every 10 ms, 512 point FFT, 64 Slaney mel bands, natural log
(+2⁻²⁴), each band to mean 0 and deviation 1 over the window. Output: log probabilities every 20 ms. Rust's features differ from torch's by at most
0.0001, `tract`'s answers from ONNX Runtime's by at most 0.0001, and the decoder and resampler match ffmpeg (no delay; 53 dB for the English MP3,
30 dB for the Portuguese one, where the two resamplers differ more).

Both cards say CC-BY-4.0, which asks for attribution where the licence is shown. NVIDIA's own page for the English model was not read. The Portuguese
model is weak as a transcriber (49% of words wrong) and still aligns as well as the English one, since the text is known. Other languages:
Storyteller's Hugging Face mirror (`storyteller-platform/quartznet15x5-*`) has QuartzNet for about 17 more, mostly CC-BY-4.0 (Maltese is
non-commercial). No small multilingual model with a usable licence was found; Meta's MMS is CC-BY-NC.

### Exactness
Reference: torchaudio's `MMS_FA` (another network, on raw samples, and its own aligner), used only to measure. It shares our cut into sentences and
our spelling, so it says nothing about those. It agrees with where a pause ends to 0.06 s (median), a check that uses no model. Start of each
sentence; an unmatched sentence counts as wrong.

| Recording (LibriVox), reader | Sentences | within 0.25 s | within 1 s |
|---|---|---|---|
| Alice 1, Yearsley (with the whole 2 h 43 min) | 72 | 100% | 100% |
| Alice 2, the same | 104 | 98.1% | 98.1% |
| Alice 3, the same | 96 | 97.9% | 97.9% |
| Alice 2, Bush | 104 | 100% | 100% |
| The Raven (M4B, AAC) | 109 | 100% | 100% |
| Dom Casmurro I–V, Leni | 181 | 99.4% | 99.4% |
| Dom Casmurro VI–X, Moraes | 148 | 97.3% | 97.3% |
| Dom Casmurro XI–XV, Mayah | 196 | 96.9% | 99.0% |
| I–V with 3 min of another book put in and 1 min cut out | 169 | 97.6% | 98.2% |

- The misses are mostly chapter headings: LibriVox says "chapter two of ..." before it reads the heading.
- The starts were 0.22 s late, alike on all recordings, and that is taken off in the code. The amount was measured on the same recordings, so the
  last percent at 0.25 s is a little flattering; the 1 s figures do not depend on it (they were 94 to 100% before).
- Matches outside what was read: only title and author, which the introductions do say. None of the nine sentences cut out was matched.
- Each file was aligned against the whole book (the Dom Casmurro ones against all 4,733 sentences), with no help from chapters.
- A FLAC copy gave the same times as the MP3.
- Ends were 0.08 to 0.2 s late; 0.12 s is taken off since, and was not measured again.

### Time, memory, size
GitHub runner, 4 vCPUs (2 physical cores).

| | time | peak memory |
|---|---|---|
| 13 min chapter, 1 thread | 19.9 s | 255 MB |
| the same, 4 threads | 11.3 s | 373 MB |
| the same, `--memory-mb 700` (2 threads) | 11.7 s | 301 MB |
| 16 to 24 min files, 4 threads | 14 to 22 s | 368 to 375 MB |
| 2 h 43 min, 12 files, 4 threads | 134 s (170 s in an earlier run) | 375 MB |

An **11 hour book**, worked out from these: 9 to 12 minutes and about 0.45 GB. `tract` on one thread is about as fast as ONNX Runtime (0.8 s for
34 s of audio), so `ort` would gain nothing.

The **release binary grows from 38.1 to 64.0 MB** (+25.8 MB, mostly `tract`, without its transformer operators). It still needs only glibc and
libgcc, as before. Symphonia is **MPL-2.0** (copyleft per file; moreader stays MIT): an exception in `deny.toml`.

### Not tested, and left for level 2
- On the NAS, inside the image or under the container's memory limit; an 11 hour book actually run.
- HE-AAC: symphonia decodes AAC-LC only, and what it makes of the HE-AAC of some M4B files is not known. Nor Opus or Ogg (not enabled).
- Music under the voice, several readers in one file, abridged or dramatised readings, European Portuguese, EPUBs other than Gutenberg's
  (footnote marks are left out by rules that no real book has tried).
- Low priority, stopping and going on after a restart; the memory limit is kept by choosing the number of threads and the size of the tables and
  by checking the process between windows, not by the system.
- A changed `tract` or model must be measured again: the trial's workflow and scripts are in commit `8f37aa81` (removed after).
- The tests of the crate use a made-up model and download nothing.

## Level 2 as built (2027-01-02)

**Models.** The catalogue is `api::voice_catalogue` (addresses at the full commits, sizes, SHA-256; the
`vocab.txt` sums above were corrected then). Installed as dictionaries are, into `<config>/voice-models/<language>/`;
a download follows redirects only to Hugging Face's own hosts, and a restart deletes a half one (no resume:
76 MB).

**The job.** One at a time, in the table `alignments` (migration 0034), not in `in_step_maps`: a change of the
audiobook's chapter list remakes level 1 and must not drop level 2, which depends on the files alone. The
server runs its own binary, `moreader align --progress`, with `nice 10` (the disk priority follows it) and the
highest `oom_score_adj`, half the cores but at most 4 threads, and `--memory-mb 600`, which leaves the server
about 400 MB of the container's gigabyte. The environment is not passed on. It gets as long as the audiobook
plays (at least 30 minutes, at most 12 hours). **After a restart it starts from the beginning** (the aligner
works on the whole book at once, and an hour takes about a minute); a job that was started three times without
ending is given up.

**What it may do.** It runs as the server's user, so it could read the config folder and reach the network; only its environment is empty. The
decoders and `tract` are Rust, and a file that breaks them costs the job, not the server. More than 64 MB of markup is refused.

**Its answer** is read with bounds and not trusted. A recording whose decoded length is more than 5 % (and a
minute) off the library's is refused, so that no codec gives wrong times in silence. Times are moved from the
decoded files to the library's length of each, since padding would add up over many files. Every sentence is
found again in the EPUB as `domain::xpointer::Chapter` counts; one that is not found counts as not matched.
Sentences whose times go backwards are left out (the longest rising run is kept).

**Kept:** chapter, start, end, offset and length of each matched sentence, and the titles of the places. The
text is read from the EPUB when it is asked for. The anchors of `in-step` are made from these: each
sentence's start, and its end where the next one does not follow (another file, a sentence not matched, a
pause of over 5 s). Level 2 does not use level 1's anchors.

**HE-AAC.** With SBR announced in the file (object type 5 or 29) symphonia refuses it, and the job says that
the recording cannot be read. With SBR not announced, its AAC-LC core is decoded at the core's own rate, so
the times are right (`align`, test `he_aac_is_refused_or_read_at_the_rate_of_its_core`). Opus and Ogg are
not enabled and are said to be unreadable too.

**A whole book on a NAS** (2027-01-02): *Dom Casmurro*, 8 h 29 min in one M4B, against Gutenberg's EPUB. 4,539 sentences, 95.9 % of them, from the first
minute to the last; 18 minutes on 4 threads beside builds and tests (load 17), 311 MB at most, the server at 16 MB throughout. The silences of over 20 s between
sentences (15) are LibriVox's introductions. Until then the aligner counted 200 MB for a thread where 40 are used, and took one thread of the four it may have.

**The model does not wait for the audio** (2027-01-02, efficiency audit). Until then the recording was decoded between two rounds of windows, with every model
thread idle, and 30 s of it took 0.35 s to bring to 16 kHz. Its weights are now worked out once (0.012 s), and the windows go through a queue. What is
found in 20 minutes of it is the same, byte for byte. Of the time of a window the model takes nearly all: 81 to 84 % matrix products and the rest depthwise
convolutions, in `tract`'s own code.

**Not tried:** under the limit of a container.

## Level 2 on the website

"Listen" in the ebook reader (`web/src/lib/follow/`, the marking and page turning are the engine's, as for read aloud).

- **Places.** The browser counts a chapter's text as the server does (`follow/text.ts`). A sentence is marked where its offset says its words
  are; else where they are nearest within 4000 characters (200 for very short ones); else not at all.
- **Turning.** The voice is taken to move evenly through a sentence. The page turns when that point is no longer on it, so a sentence across
  two pages turns when the part on the first page has been read. A silence over 2 s marks nothing.
- **When.** A sentence is marked at the second the map says it starts, on the website and in the app: both set an alarm for it, as the
  position alone is heard of four times a second. Nothing is marked ahead of the voice: how long a narrator pauses, and how exact the
  times are, differs from book to book.
- **Taps.** The outer quarters still turn pages, and links, highlights, pictures and selections do what they did. A tap in the middle on
  another sentence goes there; on the spoken one, or on no sentence, it shows and hides the bars as before.
- **Letting go.** Any move by hand (turn, swipe, contents, slider, search, link) lets go; "Back to the voice" returns. Switching "Listen" off
  pauses. Leaving the reader leaves the audiobook playing, and opening it while it plays follows again.
- **Saving.** While the pages follow, the ebook's place is the spoken sentence (not the top of the page), saved as it changes and on a pause.
- **Time.** While the reader is in "Listen" and the audiobook plays, also after letting go, the time counts as listening only: no reading time,
  words or pace. Paused, it is reading again. (Read aloud stays reading time: it has no listening time of its own.)

## Level 2 in the app (2027-01-02)

- **Listen** sits in the reader's bar beside "Read aloud" (EPUB, level 2 map). It plays from the first sentence on the page with the
  audiobook's own player. The sentence is marked and the page turned as read aloud does both (Readium's decorations and `go`).
- The page moves only when the spoken words are not on it. A sentence across a break turns when the voice, going evenly
  through it, passes the share of its characters that is on screen (a script over the page's words; the turn is Readium's `go`).
- **A tap on a sentence does not seek**: every tap already turns a page or opens the bar. A long press selects words, and the panel
  has **Listen from here**.
- A turn or jump by hand lets go; **Back to the voice** returns. Stopping pauses the audiobook; leaving the reader leaves it playing.
- While following, the place in the text is the sentence's start, saved through the reader's saver (the `409` rule and the outbox
  as always), also with the screen off, when no page is touched. While the audiobook plays this way no reading time is counted.
- A sentence is looked for by its words, with its neighbours when they are neighbours in the file. A short one without them is not
  marked, so that no other like it is.
- For a book with both formats downloaded the whole list is kept in `follow.json` in the ebook download's folder, replaced when the
  map's `made_at` is another, and removed with either download.
- **Where the voice is** (`VoiceClock`). Media3 sleeps between two fillings of its buffer and says where it was when it last woke, up to a
  quarter of a second ago; with our own looks four times a second a mark came up to half a second late. While it plays its answers are
  never ahead, so the voice is on the highest line through those of the last 5 s (not the first after "play": it comes before the sound). Waking the player more often would cost the battery for hours of listening.
- **No chapter titles for the player** (`NoChapterTitles`). Media3 1.11 reads the title of every chapter out of an M4B before it plays,
  one request each, all over the file: 30 chapters were 30 s from the tap to the sound on a phone over a slow line. It has no setting for
  it. The app hides that track from the player; its chapters come from the server.
