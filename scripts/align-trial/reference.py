"""Trial only: the true starts of the sentences, found without moreader's model or aligner, and how
far moreader is from them.

The reference is torchaudio's MMS_FA (Meta, CC-BY-NC 4.0: used here to measure, never shipped): another
network (wav2vec2, on the raw samples), its own CTC aligner. Shared with moreader: how the text was cut
into sentences and spelled. Which sentences a recording reads is chosen by chapter, not by moreader's
times. A second check needs no model: a sentence begins where a pause ends.
"""

import json
import pathlib
import re
import subprocess
import sys

import numpy as np
import torch
import torchaudio

data = pathlib.Path(sys.argv[1])
results = data / "results"
torch.set_num_threads(4)


def load(path):
    raw = subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-i", str(path), "-f", "f32le", "-ac", "1", "-ar", "16000", "-"],
        check=True,
        capture_output=True,
    ).stdout
    return torch.from_numpy(np.frombuffer(raw, np.float32).copy())


bundle = torchaudio.pipelines.MMS_FA
model = bundle.get_model(with_star=True).eval()
tokenizer = bundle.get_tokenizer()
aligner = bundle.get_aligner()


def emissions(wave):
    core, context = 480_000, 32_000
    out = []
    for at in range(0, len(wave), core):
        a = max(0, at - context)
        piece = wave[a : at + core + context]
        if len(piece) < 1600:
            break
        with torch.inference_mode():
            e, _ = model(piece[None])
        skip = (at - a) // 320
        keep = min(core, len(wave) - at) // 320
        out.append(e[0, skip : skip + keep])
    return torch.cat(out)


def reference(wave, sentences):
    e = emissions(wave)
    words, owner = ["*"], [None]
    for i, s in enumerate(sentences):
        for w in s["spoken"].split():
            w = w.strip("'")
            if w:
                words.append(w)
                owner.append(i)
    words.append("*")
    owner.append(None)
    spans = aligner(e, tokenizer(words))
    times = [None] * len(sentences)
    for i, span in zip(owner, spans):
        if i is None:
            continue
        a, b = span[0].start * 0.02, span[-1].end * 0.02
        score = float(np.mean([t.score for t in span]))
        if times[i] is None:
            times[i] = [a, b, [score]]
        else:
            times[i][1] = b
            times[i][2].append(score)
    return [None if t is None else (t[0], t[1], float(np.mean(t[2]))) for t in times]


def pause_ends(wave):
    """Where sound begins again after at least 200 ms of quiet."""
    x = wave.numpy()
    n = len(x) // 160
    level = 10 * np.log10((x[: n * 160].reshape(n, 160) ** 2).mean(1) + 1e-10)
    floor, loud = np.percentile(level, 5), np.percentile(level, 75)
    quiet = level < floor + 0.3 * (loud - floor)
    ends, run = [], 0
    for i, q in enumerate(quiet):
        if q:
            run += 1
        else:
            if run >= 20:
                ends.append(i * 0.01)
            run = 0
    return np.array(ends)


def pick(sentences, sel):
    """The sentences of a recording, by chapter."""
    if "href" in sel:
        return [i for i, s in enumerate(sentences) if re.search(sel["href"], s["href"])]
    texts = [s["text"] for s in sentences]
    first = [i for i, t in enumerate(texts) if re.search(sel["from"], t)][sel.get("nth", 0)]
    last = next((i for i in range(first + 1, len(texts)) if re.search(sel["to"], texts[i])), len(texts))
    return list(range(first, last + (1 if sel.get("inclusive") else 0)))


def stats(errors, total):
    e = np.array(errors) if errors else np.array([np.inf])
    row = {f"within_{k}": round(100 * float((np.abs(e) <= k).sum()) / max(total, 1), 1) for k in (0.25, 0.5, 1.0, 2.0)}
    row["median_signed"] = round(float(np.median(e)), 3)
    row["median_abs"] = round(float(np.median(np.abs(e))), 3)
    row["p90_abs"] = round(float(np.percentile(np.abs(e), 90)), 3)
    return row


def compare(name, sentences, chosen, ref, ends, offset_index=0):
    errors, quiet, quiet_ref, refs_at_pause = [], [], [], 0
    ends_off, worst = [], []
    matched = 0
    for k, i in enumerate(chosen):
        s, r = sentences[i], ref[k]
        if s["matched"]:
            matched += 1
            errors.append(s["start"] - r[0])
            if r[1]:
                ends_off.append(s["end"] - r[1])
        if not s["matched"] or abs(s["start"] - r[0]) > 1:
            worst.append([i, round(r[0], 2), s["start"], round(s["confidence"], 2), s["text"][:70]])
        # Sentences whose reference start is right after a pause: the pause is the truth.
        near = ends[(ends > r[0] - 0.35) & (ends < r[0] + 0.25)] if len(ends) else []
        if len(near):
            refs_at_pause += 1
            true = float(near[np.argmin(np.abs(near - r[0]))])
            quiet_ref.append(r[0] - true)
            if s["matched"]:
                quiet.append(s["start"] - true)
    row = {"recording": name, "sentences": len(chosen), "matched": matched}
    row.update(stats(errors, len(chosen)))
    row["end_median_signed"] = round(float(np.median(ends_off)), 3) if ends_off else None
    row["misses"] = worst[:12]
    row["at_pause"] = refs_at_pause
    row["pause"] = stats(quiet, refs_at_pause)
    row["ref_vs_pause"] = stats(quiet_ref, refs_at_pause)
    return row


def read(name):
    return json.loads((results / f"{name}.json").read_text())


# The edition quotes the poem in its list of illustrations first: the second time is the poem.
RAVEN = {"from": "Once upon a midnight dreary", "to": "Shall be lifted", "nth": 1, "inclusive": True}
plan = [
    ("alice_ch1", "alice_book", "alice_01.mp3", {"href": r"h-1\."}, []),
    ("alice_ch2", "alice_book", "alice_02.mp3", {"href": r"h-2\."}, ["alice_01.mp3"]),
    ("alice_ch3", "alice_book", "alice_03.mp3", {"href": r"h-3\."}, ["alice_01.mp3", "alice_02.mp3"]),
    ("brad_ch2", "brad_02", "brad_02.mp3", {"href": r"h-2\."}, []),
    ("raven_m4b", "raven", "raven.m4b", RAVEN, []),
    ("dom_I-V", "dom_01", "dom_01.mp3", {"from": r"^I$", "to": r"^VI$"}, []),
    ("dom_VI-X", "dom_02", "dom_02.mp3", {"from": r"^VI$", "to": r"^XI$"}, []),
    ("dom_XI-XV", "dom_03", "dom_03.mp3", {"from": r"^XI$", "to": r"^XVI$"}, []),
]
rows, saved = [], {}
for name, result, audio, sel, before in plan:
    try:
        out = read(result)
        sentences = out["sentences"]
        chosen = pick(sentences, sel)
        wave = load(data / "audio" / audio)
        offset = sum(len(load(data / "audio" / f)) for f in before) / 16000
        ref = reference(wave, [sentences[i] for i in chosen])
        ends = pause_ends(wave) + offset
        ref = [(r[0] + offset, r[1] + offset, r[2]) for r in ref]
        saved[name] = (chosen, ref, ends)
        rows.append(compare(name, sentences, chosen, ref, ends))
    except Exception as error:  # one recording must not lose the others
        rows.append({"recording": name, "error": repr(error)})
    print(json.dumps(rows[-1]), flush=True)

# The mangled file: the reference of the clean one, moved as the audio was.
if "dom_I-V" in saved:
    chosen, ref, ends = saved["dom_I-V"]
    sentences = read("dom_mangled")["sentences"]

    def moved(t):
        return t if t < 400 else t + 180 if t < 800 else t + 180 - 60

    keep = [k for k, r in enumerate(ref) if not (798 < r[0] < 862 or 398 < r[0] < 401)]
    row = compare(
        "dom_mangled",
        sentences,
        [chosen[k] for k in keep],
        [(moved(ref[k][0]), 0, 0) for k in keep],
        np.array([moved(t) for t in ends if not 800 <= t < 860]),
    )
    gone = [k for k, r in enumerate(ref) if 801 < r[0] and r[1] < 859]
    row["removed"] = len(gone)
    row["removed_but_matched"] = sum(sentences[chosen[k]]["matched"] for k in gone)
    rows.append(row)
    print(json.dumps(row), flush=True)

# Every result: how much of its span is matched, and nothing matched out of order.
for path in sorted(results.glob("*.json")):
    if path.name == "reference.json":
        continue
    s = json.loads(path.read_text())["sentences"]
    m = [i for i, x in enumerate(s) if x["matched"]]
    starts = [s[i]["start"] for i in m]
    span = m[-1] - m[0] + 1 if m else 0
    print(
        f"{path.stem}: {len(m)} matched of {len(s)} in the book, {100 * len(m) / max(span, 1):.1f}% of the span, "
        f"{sum(b < a for a, b in zip(starts, starts[1:]))} out of order"
    )

# FLAC and MP3 of the same recording.
a, b = read("brad_02")["sentences"], read("brad_flac")["sentences"]
d = [abs(x["start"] - y["start"]) for x, y in zip(a, b) if x["matched"] and y["matched"]]
print(f"flac vs mp3: {len(d)} sentences, largest difference {max(d, default=0):.3f} s")
(results / "reference.json").write_text(json.dumps(rows, indent=1))
