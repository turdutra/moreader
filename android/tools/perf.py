#!/usr/bin/env python3
"""Times the test app `app.moreader.perf` on a phone over adb and prints a table (android/README.md, "Measuring on a phone").

    tools/perf.py --serial 192.0.2.7:40123 --items
    tools/perf.py --serial 192.0.2.7:40123 --comic 12 --epub 34 --pdf 56 --runs 5 --out /tmp/before

It acts on the test app only, changes no setting of the phone, and stops the test app when it is done. The times come from
the marks the app writes to the log (`:marks`), so the way a command takes to the phone is not in them. The phone must be
unlocked and its screen on; opening and turning pages moves the place of the signed-in user, so sign in as a user for tests.

Needs Python 3 and adb, nothing else.
"""

import argparse
import json
import pathlib
import re
import statistics
import subprocess
import sys
import threading
import time

PACKAGE = "app.moreader.perf"
LAUNCHER = f"{PACKAGE}/app.moreader.TestLauncher"
RECEIVER = f"{PACKAGE}/app.moreader.marks.SteeringReceiver"
PROFILE_RECEIVER = f"{PACKAGE}/androidx.profileinstaller.ProfileInstallReceiver"
TAG = "moreader.marks"
THUMBNAIL = "200"
TESTS = ("start", "comic", "comic-away", "comic-ahead", "epub", "epub-away", "pdf", "pdf-away", "turns", "scroll", "tabs")


class Trouble(Exception):
    pass


class Mark:
    """One line of the log: `<uptime ms> <name> <words and key=value>`."""

    def __init__(self, line):
        at, self.name, *words = line.split()
        self.at = float(at)
        # The path of a request may have a query: it is a word all the same.
        self.words = [w for w in words if "=" not in w or w.startswith("/")]
        self.fields = dict(w.split("=", 1) for w in words if "=" in w and not w.startswith("/"))
        self.line = line

    def number(self, key):
        return float(self.fields.get(key, 0))


class Phone:
    def __init__(self, adb, serial):
        self.base = [adb, "-s", serial]
        self.marks = []
        self.news = threading.Condition()
        self.log = None

    def run(self, *args, timeout=30):
        try:
            done = subprocess.run([*self.base, *args], capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            raise Trouble(f"no answer to: adb {' '.join(args)}") from None
        if done.returncode != 0:
            raise Trouble(f"adb {' '.join(args)}: {(done.stderr or done.stdout).strip()}")
        return done.stdout

    def shell(self, *args, timeout=30):
        return self.run("shell", *args, timeout=timeout)

    # ---- the log ----

    def listen(self):
        # From the newest line on: what the phone logged before stays as it is.
        self.log = subprocess.Popen(
            [*self.base, "logcat", "-T", "1", "-v", "raw", "-s", f"{TAG}:I"], stdout=subprocess.PIPE, text=True, errors="replace"
        )
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.log.stdout:
            if not re.match(r"\d+(\.\d+)? \S", line):
                continue
            with self.news:
                self.marks.append(Mark(line.strip()))
                self.news.notify_all()

    def seen(self):
        with self.news:
            return len(self.marks)

    def since(self, start):
        with self.news:
            return self.marks[start:]

    def wait(self, wanted, start, seconds, what):
        """The first mark from number [start] on that [wanted] says yes to."""
        until = time.monotonic() + seconds
        with self.news:
            at = start
            while True:
                while at < len(self.marks):
                    if wanted(self.marks[at]):
                        return self.marks[at]
                    at += 1
                left = until - time.monotonic()
                if left <= 0:
                    raise Trouble(f"waited {seconds} s for {what}")
                if self.log.poll() is not None:
                    raise Trouble("the log has ended: is the phone still connected?")
                self.news.wait(min(left, 1))

    # ---- the test app ----

    def stop(self):
        self.shell("am", "force-stop", PACKAGE)

    def start(self):
        """Starts the stopped app; what Android says it took until the first frame."""
        before = self.seen()
        answer = self.shell("am", "start", "-W", "-n", LAUNCHER, timeout=60)
        total = re.search(r"TotalTime: (\d+)", answer)
        self.wait(lambda m: m.name == "screen.settled", before, 30, "the Library (is the test app signed in?)")
        return before, float(total.group(1)) if total else None

    def steer(self, **extras):
        words = []
        for key, value in extras.items():
            words += ["--el" if key == "item" else "--es", "do" if key == "what" else key, str(value)]
        self.shell("am", "broadcast", "-n", RECEIVER, *words)

    def size(self):
        # An override comes after the physical size, and is what taps are counted in.
        found = re.findall(r"size: (\d+)x(\d+)", self.shell("wm", "size"))
        if not found:
            raise Trouble("the phone does not say how large its screen is")
        return tuple(map(int, found[-1]))

    def tap(self, x, y):
        self.shell("input", "tap", str(int(x)), str(int(y)))

    def frames(self):
        text = self.shell("dumpsys", "gfxinfo", PACKAGE)
        found = {}
        for key, pattern in {
            "frames": r"Total frames rendered: (\d+)",
            "janky %": r"Janky frames: \d+ \(([\d.]+)%\)",
            "p50 ms": r"50th percentile: (\d+)ms",
            "p90 ms": r"90th percentile: (\d+)ms",
            "p99 ms": r"99th percentile: (\d+)ms",
        }.items():
            match = re.search(pattern, text)
            if match:
                found[key] = float(match.group(1))
        return found

    def forget_frames(self):
        self.shell("dumpsys", "gfxinfo", PACKAGE, "reset")


class Results:
    def __init__(self):
        self.rows = {}
        self.notes = []

    def add(self, test, measure, value):
        if value is not None:
            self.rows.setdefault((test, measure), []).append(value)

    def table(self):
        lines = [f"{'test':<12} {'measure':<34} {'runs':>4} {'median':>8} {'worst':>8} {'best':>8}"]
        last = None
        for (test, measure), values in self.rows.items():
            name = test if test != last else ""
            last = test
            lines.append(
                f"{name:<12} {measure:<34} {len(values):>4} {statistics.median(values):>8.0f} {max(values):>8.0f} {min(values):>8.0f}"
            )
        return "\n".join(lines)


def first(marks, name, **fields):
    for m in marks:
        if m.name == name and all(m.fields.get(k) == v for k, v in fields.items()):
            return m
    return None


def requests(marks):
    return [m for m in marks if m.name == "net.end"]


def told(m):
    """One request, shortly, with where its time went."""
    parts = " ".join(f"{k} {m.fields[k]}" for k in ("queue", "tcp", "tls", "wait", "body") if m.fields.get(k, "0") != "0")
    return f"{m.words[1]} {m.words[2]} {m.words[3]} {m.fields.get('total')} ms ({parts}; {int(m.number('bytes')) // 1024} KB, {m.fields.get('over')})"


class Session:
    def __init__(self, phone, options):
        self.phone = phone
        self.options = options
        self.results = Results()
        self.width, self.height = phone.size()

    def pause(self):
        time.sleep(self.options.pause)

    # ---- the tests ----

    def start(self, _):
        for _ in range(self.options.runs):
            self.phone.stop()
            begin, total = self.phone.start()
            time.sleep(max(self.options.pause, 3))
            marks = self.phone.since(begin)
            self.phone.stop()
            began = first(marks, "process")
            self.results.add("start", "Android's TotalTime", total)
            for name, label in (
                ("app.created", "process to app made"),
                ("activity.create", "process to window made"),
                ("screen.drawn", "process to first screen drawn"),
            ):
                m = first(marks, name)
                if began and m:
                    self.results.add("start", label, m.at - began.at)
            asked = [m for m in marks if m.name == "net.start"]
            self.results.add("start", "requests in the first seconds", len(asked))
            done = [m for m in requests(marks) if m.words[2].startswith("/works?")]
            if began and done:
                self.results.add("start", "process to first list answered", done[0].at - began.at)

    def open(self, test, item, kind, forget=None, ahead=False):
        """A cold opening: the app was killed, as it often is in the background; then Read is tapped."""
        slowest = []
        for run in range(self.options.runs):
            if forget:
                self.phone.stop()
                begin, _ = self.phone.start()
                self.phone.steer(what="forget", name=forget)
                self.phone.wait(lambda m: m.name == "steer.forgot", begin, 15, "the copies to be dropped")
            self.phone.stop()
            begin, _ = self.phone.start()
            if ahead:
                # Nothing is left of the pages: what is there at the tap was made ready while the Library was on screen.
                self.phone.wait(lambda m: m.name == "ahead.done", begin, 40, "the Continue row to be made ready (is the item in it?)")
            else:
                self.pause()
            if forget and not ahead:
                # And nothing of what was made ready since.
                begin = self.phone.seen()
                self.phone.steer(what="forget", name=forget)
                self.phone.wait(lambda m: m.name == "steer.forgot", begin, 15, "the copies to be dropped")
            marks, drawn = self.tapped(item, kind)
            tap = first(marks, "open.tap")
            self.results.add(test, "tap to page drawn", drawn.at - tap.at)
            settled = [m for m in marks if m.name == "screen.settled"]
            if settled:
                self.results.add(test, "tap to end of the fade", settled[0].at - tap.at)
            for name, label in (
                ("comic.ready", "tap to comic known"),
                ("comic.list", "tap to page list there"),
                ("comic.image", "tap to first image decoded"),
                ("book.ready", "tap to file and place there"),
                ("book.parse", "tap to book parsed"),
                ("book.view", "tap to page view made"),
            ):
                m = first([m for m in marks if m.fields.get("width") != THUMBNAIL], name)
                if m and m.at <= drawn.at:
                    self.results.add(test, label, m.at - tap.at)
            asked = [m for m in requests(marks) if m.at <= drawn.at]
            self.results.add(test, "requests answered by then", len(asked))
            for m in sorted(asked, key=lambda m: -m.number("total"))[:3]:
                slowest.append(f"  {test} run {run + 1} ({drawn.at - tap.at:.0f} ms): {told(m)}")
            if len([m for m in marks if m.name == "book.parse"]) > 1:
                slowest.append(f"  {test} run {run + 1}: the book was parsed more than once")
            self.phone.stop()
        self.results.notes += slowest

    def tapped(self, item, kind):
        """Opens [item] in the running app; the marks from the tap on and the one of the first page."""
        begin = self.phone.seen()
        self.phone.steer(what="open", item=item, kind=kind)
        self.phone.wait(lambda m: m.name in ("open.tap", "steer.refused"), begin, 10, "the tap")

        def page(m):
            if m.name == "steer.refused":
                raise Trouble(f"the app does not open item {item} as {kind}")
            return m.name == ("comic.drawn" if kind == "comic" else "book.drawn") and m.fields.get("width") != THUMBNAIL

        drawn = self.phone.wait(page, begin, self.options.patience, "the first page")
        self.pause()
        return self.phone.since(begin), drawn

    def turns(self, _):
        if self.options.comic:
            self.turn("comic", self.options.comic[0], "comic.turn", "comic.at", "comic.drawn")
        if self.options.epub:
            self.turn("epub", self.options.epub[0], "book.turn", "book.at", None)

    def turn(self, kind, item, tap, arrive, image):
        test = f"turn {kind}"
        self.phone.stop()
        self.phone.start()
        self.pause()
        self.tapped(item, kind)
        time.sleep(2)
        forward, backward = 0.92, 0.08
        self.phone.forget_frames()
        turned = 0
        for _ in range(self.options.turns):
            begin = self.phone.seen()
            self.phone.tap(self.width * forward, self.height * 0.5)
            try:
                asked = self.phone.wait(lambda m: m.name == tap, begin, 3, "a page turn")
            except Trouble:
                if turned:
                    raise
                # Right to left: the next page is on the other side. What the first tap did is undone with the rest.
                forward, backward = backward, forward
                self.phone.tap(self.width * forward, self.height * 0.5)
                asked = self.phone.wait(lambda m: m.name == tap, begin, 3, "a page turn")
            there = self.phone.wait(lambda m: m.name == arrive and m.at > asked.at, begin, 10, "the next page")
            turned += 1
            time.sleep(self.options.between)
            late = there.at
            if image:
                page = there.fields.get("page")
                shown = [m for m in self.phone.marks if m.name == image and m.fields.get("page") == page and m.fields.get("width") != THUMBNAIL]
                if not shown:
                    shown = [self.phone.wait(lambda m: m.name == image and m.fields.get("page") == page and m.fields.get("width") != THUMBNAIL, begin, 20, f"page {page}")]
                late = max(there.at, shown[0].at)
                self.results.add(test, "of these, waited for the image", 1 if shown[0].at > there.at else 0)
            self.results.add(test, "tap to page there", late - asked.at)
        for key, value in self.phone.frames().items():
            self.results.add(test, key, value)
        for _ in range(turned):
            self.phone.tap(self.width * backward, self.height * 0.5)
            time.sleep(0.6)
        time.sleep(3)
        self.phone.stop()

    def scroll(self, _):
        x = self.width // 2
        low, high = int(self.height * 0.72), int(self.height * 0.32)
        for _ in range(self.options.runs):
            self.phone.stop()
            self.phone.start()
            time.sleep(3)
            self.phone.forget_frames()
            for begin, end in [(low, high)] * 8 + [(high, low)] * 8:
                self.phone.shell("input", "swipe", str(x), str(begin), str(x), str(end), "160")
                time.sleep(0.25)
            for key, value in self.phone.frames().items():
                self.results.add("scroll", key, value)
            self.phone.stop()

    def tabs(self, _):
        self.phone.stop()
        self.phone.start()
        time.sleep(3)
        for _ in range(self.options.runs):
            for name in ("journal", "menu", "library"):
                begin = self.phone.seen()
                self.phone.steer(what="tab", name=name)
                tap = self.phone.wait(lambda m: m.name == "tab.tap", begin, 10, "the tab")
                drawn = self.phone.wait(lambda m: m.name == "screen.drawn", begin, 10, name)
                settled = self.phone.wait(lambda m: m.name == "screen.settled", begin, 10, name)
                self.results.add(f"tab {name}", "tap to first frame", drawn.at - tap.at)
                self.results.add(f"tab {name}", "tap to end of the fade", settled.at - tap.at)
                self.pause()
        self.phone.stop()

    def all(self):
        o = self.options
        plan = {
            "start": [(self.start, ())],
            "comic": [(self.open, ("comic", i, "comic")) for i in o.comic],
            "comic-away": [(self.open, ("comic away", i, "comic", "pages")) for i in o.comic],
            "comic-ahead": [(self.open, ("comic ahead", i, "comic", "pages", True)) for i in o.comic],
            "epub": [(self.open, ("epub", i, "epub")) for i in o.epub],
            "epub-away": [(self.open, ("epub away", i, "epub", "books")) for i in o.epub],
            "pdf": [(self.open, ("pdf", i, "pdf")) for i in o.pdf],
            "pdf-away": [(self.open, ("pdf away", i, "pdf", "books")) for i in o.pdf],
            "turns": [(self.turns, (None,))],
            "scroll": [(self.scroll, (None,))],
            "tabs": [(self.tabs, (None,))],
        }
        plan["start"] = [(self.start, (None,))]
        # Only when asked: a comic that is not in the Continue row is never made ready.
        for name in o.only or [t for t in TESTS if t != "comic-ahead"]:
            for test, args in plan[name]:
                print(f"… {name} {args[1] if len(args) > 1 else ''}", file=sys.stderr, flush=True)
                try:
                    test(*args)
                except Trouble as e:
                    self.results.notes.append(f"  {name}: {e}")
                    print(f"  {e}", file=sys.stderr, flush=True)


def compiled(phone, mode):
    """Has Android compile the test app, and only that: as after an install (`verify`) or a night on the charger."""
    if mode == "speed-profile":
        # The profile that is in the APK, which the app would hand over by itself some time after its first start.
        phone.shell("am", "broadcast", "-a", "androidx.profileinstaller.action.INSTALL_PROFILE", PROFILE_RECEIVER)
        time.sleep(3)
    phone.stop()
    answer = phone.shell("cmd", "package", "compile", "-m", mode, "-f", PACKAGE, timeout=300)
    if "Success" not in answer:
        raise Trouble(f"Android did not compile the test app: {answer.strip()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--serial", required=True, help="the phone as `adb devices` lists it")
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--items", action="store_true", help="only list the ids of the books whose page was opened in the test app")
    parser.add_argument("--comic", type=int, nargs="*", default=[], metavar="ITEM", help="comics on the server, not downloaded")
    parser.add_argument("--epub", type=int, nargs="*", default=[], metavar="ITEM")
    parser.add_argument("--pdf", type=int, nargs="*", default=[], metavar="ITEM")
    parser.add_argument("--only", nargs="*", choices=TESTS, metavar="TEST", help=f"of: {' '.join(TESTS)}")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--turns", type=int, default=12, help="pages turned in each book")
    parser.add_argument("--between", type=float, default=1.0, help="seconds on each page")
    parser.add_argument("--pause", type=float, default=1.5, help="seconds between the app being there and the tap")
    parser.add_argument("--patience", type=float, default=60, help="seconds to wait for a first page")
    parser.add_argument("--compile", choices=("verify", "speed-profile"), help="have Android compile the test app this way first")
    parser.add_argument("--out", type=pathlib.Path, help="a directory for the table, the numbers and all marks")
    options = parser.parse_args()

    phone = Phone(options.adb, options.serial)
    try:
        if f"package:{PACKAGE}" not in phone.shell("pm", "list", "packages", PACKAGE).split():
            raise Trouble(f"{PACKAGE} is not on the phone")
        if "mWakefulness=Awake" not in phone.shell("dumpsys", "power"):
            raise Trouble("the screen is off: wake and unlock the phone")
        phone.listen()
        try:
            if options.items:
                begin, _ = phone.start()
                phone.steer(what="items")
                phone.wait(lambda m: m.name == "steer.listed", begin, 15, "the list")
                print("\n".join(" ".join(m.line.split()[2:]) for m in phone.since(begin) if m.name == "item"))
                return 0
            if options.compile:
                compiled(phone, options.compile)
            session = Session(phone, options)
            try:
                session.all()
            finally:
                text = session.results.table()
                if session.results.notes:
                    text += "\n\nslowest requests, and trouble:\n" + "\n".join(session.results.notes)
                print(text)
                if options.out:
                    options.out.mkdir(parents=True, exist_ok=True)
                    (options.out / "table.txt").write_text(text + "\n")
                    rows = [{"test": t, "measure": m, "values": v} for (t, m), v in session.results.rows.items()]
                    (options.out / "numbers.json").write_text(json.dumps(rows, indent=1) + "\n")
                    (options.out / "marks.log").write_text("\n".join(m.line for m in phone.since(0)) + "\n")
        finally:
            phone.stop()
            if phone.log:
                phone.log.kill()
    except Trouble as e:
        print(e, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
