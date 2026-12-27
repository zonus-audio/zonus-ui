"""The macOS checks of the gallery, driven through the Accessibility API and synthetic input.

Run with scripts/macos-checks.sh: it builds the gallery and galleryctl first. The screen must be
unlocked and the pointer and keyboard left alone while it runs (about a minute); it moves them.
Needs the Accessibility and Screen Recording permissions for the terminal it runs in.

Each check prints PASS or FAIL with what it saw. FINDINGS lists what an assistive technology
would read badly (an element without a name) without failing a check.
"""

import os
import re
import struct
import subprocess
import sys
import tempfile
import time
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CTL = os.path.join(ROOT, "target", "macos", "galleryctl")
GALLERY = os.path.join(ROOT, "target", "release", "zonus-ui-gallery")
OUT = tempfile.mkdtemp(prefix="zonus-ui-macos-checks-")
LOG = os.path.join(OUT, "gallery.log")
results = []


def ctl(*args, check=True):
    r = subprocess.run([CTL, *map(str, args)], capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"galleryctl {' '.join(map(str, args))}: {r.stderr.strip()}")
    return r.stdout


def until(test, timeout=3.0):
    """test's value once it is truthy, asked every 50 ms; its last value after timeout seconds.
    The checks wait for what they expect to see, never for a fixed time."""
    end = time.monotonic() + timeout
    while True:
        v = test()
        if v or time.monotonic() >= end:
            return v
        time.sleep(0.05)


def log():
    with open(LOG, encoding="utf-8", errors="replace") as f:
        return f.read()


def log_after(mark):
    return log()[mark:]


LAST = [time.monotonic()]


def report(name, ok, detail):
    """One check's result, with how long it took since the one before it."""
    now = time.monotonic()
    took, LAST[0] = now - LAST[0], now
    results.append((name, ok))
    print(f"{'PASS' if ok else 'FAIL'}  [{took:4.1f} s] {name}: {detail}", flush=True)


def frame_of(text):
    """"x,y wxh" as (x, y, w, h)."""
    m = re.match(r"(-?\d+),(-?\d+) (\d+)x(\d+)", text.strip())
    return tuple(map(int, m.groups())) if m else None


def centre(f):
    return f[0] + f[2] / 2, f[1] + f[3] / 2


def find(role, name):
    return frame_of(ctl("find", PID, role, name))


def try_find(role, name):
    """find, or None while there is no such element yet."""
    try:
        return find(role, name)
    except RuntimeError:
        return None


def tree():
    return ctl("tree", PID)


def tree_with(text, timeout=3.0):
    """The AX tree once it holds text: the tree of a window is built when first asked for."""
    return until(lambda: (lambda t: t if text in t else "")(tree()), timeout) or tree()


def settled_tree(text, timeout=20.0):
    """The AX tree once it holds text and two reads in a row agree: a new window's tree grows.
    While the gallery animates (the dock's progress bar) a read takes seconds, hence the time."""
    prev = [""]

    def test():
        t = tree()
        same = text in t and t == prev[0]
        prev[0] = t
        return t if same else ""
    return until(test, timeout) or prev[0]


def windows():
    return ctl("windows", PID)


def png_pixels(path):
    """Width, height and RGB rows of an 8-bit RGB or RGBA PNG (what screencapture writes)."""
    data = open(path, "rb").read()
    pos, chunks = 8, []
    width = height = colour = 0
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            width, height, _, colour = struct.unpack(">IIBB", body[:10])
        elif kind == b"IDAT":
            chunks.append(body)
        pos += 12 + n
    raw = zlib.decompress(b"".join(chunks))
    bpp = 4 if colour == 6 else 3
    stride = width * bpp
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(height):
        f, line = raw[i], bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b, c = prev[x], prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 0xFF
            elif f == 2:
                line[x] = (line[x] + b) & 0xFF
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 0xFF
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 0xFF
        rows.append([tuple(line[x * bpp:x * bpp + 3]) for x in range(width)])
        prev = line
    return width, height, rows


def orange_box(f):
    """The bounding box, in screen points, of the editor stand-in's orange inside frame f."""
    path = os.path.join(OUT, f"shot-{len(os.listdir(OUT))}.png")
    subprocess.run(["screencapture", "-x", "-R", f"{f[0]},{f[1]},{f[2]},{f[3]}", path], check=True)
    w, h, rows = png_pixels(path)
    sx, sy = w / f[2], h / f[3]
    xs, ys = [], []
    for y in range(0, h, 2):
        for x in range(0, w, 2):
            r, g, b = rows[y][x]
            # The stand-in's orange is about #D9591A; nothing else in any theme is near it.
            if r > 180 and 40 < g < 130 and b < 60:
                xs.append(x)
                ys.append(y)
    if len(xs) < 20:
        return None
    return (f[0] + min(xs) / sx, f[1] + min(ys) / sy, (max(xs) - min(xs)) / sx, (max(ys) - min(ys)) / sy)


def first_pixel(f, test, step=3):
    """The first screen point inside frame f whose colour passes test, scanning rows."""
    path = os.path.join(OUT, f"shot-{len(os.listdir(OUT))}.png")
    subprocess.run(["screencapture", "-x", "-R", f"{f[0]},{f[1]},{f[2]},{f[3]}", path], check=True)
    w, h, rows = png_pixels(path)
    sx, sy = w / f[2], h / f[3]
    for y in range(0, h, step):
        for x in range(0, w, step):
            if test(*rows[y][x]):
                return f[0] + x / sx, f[1] + y / sy
    return None


def near(a, b, tol=6):
    return all(abs(p - q) <= tol for p, q in zip(a, b))


def main():
    global PID
    env = dict(os.environ, ZONUS_UI_TRACE="1")
    proc = subprocess.Popen([GALLERY], stdout=open(LOG, "w"), stderr=subprocess.STDOUT, env=env)
    PID = proc.pid
    until(lambda: "zonus-ui frame" in log(), 10)
    print(f"gallery up in {time.monotonic() - LAST[0]:.1f} s", flush=True)
    LAST[0] = time.monotonic()
    try:
        run_checks()
    finally:
        proc.terminate()
        proc.wait()
    alive_problems = "panicked" in log()
    report("no panic", not alive_problems, "the gallery's log" + (" has a panic" if alive_problems else " is clean"))
    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)} of {len(results)} checks passed; the log is {LOG}")
    sys.exit(1 if failed else 0)


def findings(text):
    """Elements an assistive technology reads without a name."""
    named_roles = ("AXButton", "AXPopUpButton", "AXSlider", "AXIncrementor", "AXLevelIndicator",
                   "AXCheckBox", "AXRadioButton", "AXImage", "AXTextField", "AXColorWell",
                   "AXProgressIndicator", "AXTabGroup", "AXList", "AXOutline", "AXTable")
    out = []
    for line in text.splitlines():
        m = re.match(r"\s*(AX\w+)(/\w+)? \"(.*?)\"( value=(.*?))? \[", line)
        if not m:
            continue
        role, sub, name = m.group(1), m.group(2) or "", m.group(3)
        if "Button" in sub and sub in ("/AXCloseButton", "/AXMinimizeButton", "/AXFullScreenButton"):
            continue
        if role in named_roles and not name:
            out.append(f"{role}{sub} value={m.group(5)!r}")
        if role == "AXUnknown":
            out.append(f"AXUnknown (a role VoiceOver does not know) {line.strip()[:60]}")
    return out


def run_checks():
    t = tree_with("Start meters")
    report("tree", "Start meters" in t, f"{len(t.splitlines())} AX elements in the main window")
    missing = findings(t)
    counts = {}
    for f in missing:
        key = f.split(" value=")[0]
        counts[key] = counts.get(key, 0) + 1
    print("FINDINGS main window:", ", ".join(f"{k} x{v}" for k, v in counts.items()) or "none")

    # A press through the AX API, as VoiceOver's VO-Space does.
    mark = len(log())
    ctl("press", PID, "AXButton", "Blink")
    report("AXPress", until(lambda: "pressed" in log_after(mark)), "Blink pressed through AXPress")

    # The keyboard: shortcuts, then Tab to a button and Space.
    mark = len(log())
    ctl("keys", "46:cmd", "11:cmd")
    got = until(lambda: (lambda g: g if len(g) >= 2 else [])(re.findall(r"shortcut \S+ -> (\w+)", log_after(mark))))
    report("shortcuts", got == ["ToggleMeters", "ToggleBlink"], f"⌘M ⌘B -> {got}")
    ctl("keys", "46:cmd", "11:cmd")  # both off again

    mark = len(log())
    ctl("keys", "48", "49")  # Tab, Space
    report("Tab + Space", until(lambda: "pressed" in log_after(mark)), "Tab moved the focus to a button and Space pressed it")
    # The button Tab reaches first is Start meters: Space again stops them. Left running, the
    # gallery draws every frame, and every AX request after this waits for one (40 s a tree).
    ctl("keys", "49")

    # Typing: the note field, Czech, Return.
    f = find("AXTextField", "Note")
    mark = len(log())
    ctl("click", *centre(f))
    until(lambda: "zonus-ui text input Some" in log_after(mark))  # focused: the IME is told where
    ctl("keys", "0:cmd")  # select all
    ctl("type", "Čaj s medom")
    ctl("keys", "36")
    m = until(lambda: re.search(r'field committed "(.*?)" by Enter', log_after(mark)))
    report("typing", bool(m) and m.group(1) == "Čaj s medom", f"committed {m.group(1) if m else None!r}")

    # The wheel over the lanes scrolls them.
    lanes = [frame_of(l.split("[")[1].rstrip("]")) for l in t.splitlines() if "AXList" in l]
    if lanes:
        lane = lanes[-1]
        mark = len(log())
        ctl("scroll", lane[0] + 100, lane[1] + 40, -3)
        report("wheel", until(lambda: "scrolled to" in log_after(mark)), "three notches over the lanes")

    # The UI scale: ⌘= then ⌘0, by key position (24 and 29 on an ANSI keyboard). On another layout
    # (Slovak QWERTY gives a dead key and é there) the gallery's bindings are not on those keys.
    layout = subprocess.run(["defaults", "read", os.path.expanduser("~/Library/Preferences/com.apple.HIToolbox.plist"),
                             "AppleSelectedInputSources"], capture_output=True, text=True).stdout
    name = re.search(r'"KeyboardLayout Name" = "?([^";]+)', layout)
    name = name.group(1) if name else "?"
    if name not in ("U.S.", "ABC", "US"):
        print(f"SKIP  UI scale: the keyboard layout is {name}; ⌘= and ⌘0 are bound by character, not by key")
    else:
        mark = len(log())
        scales = lambda: re.findall(r"ui scale ([\d.]+)", log_after(mark))
        ctl("keys", "24:cmd")
        until(scales)
        ctl("keys", "29:cmd")
        got = until(lambda: (lambda g: g if len(g) >= 2 else [])(scales())) or scales()
        report("UI scale", got == ["1.25", "1"], f"⌘= ⌘0 -> {got}")

    # The theme combo, chosen through its drawn menu.
    combo = [frame_of(l.split("[")[1].rstrip("]")) for l in t.splitlines() if "AXPopUpButton" in l]
    if combo:
        mark = len(log())
        ctl("click", *centre(combo[0]))
        item = until(lambda: try_find("AXMenuItem", "High Contrast"))
        if item:
            ctl("click", *centre(item))
        report("theme combo", until(lambda: 'theme "High Contrast"' in log_after(mark)),
               "the combo's menu found through AX and High Contrast chosen" if item else "no menu item in the AX tree")

    # A send cable pulled out of the window, over the desktop.
    overlay_checks()

    # The second window: the dock, the editor stand-in in its panel.
    ctl("press", PID, "AXButton", "Open a second window")
    dt = settled_tree('"Presets"')  # the editor's panel in it, the last thing it gets
    dock_missing = findings(dt.split("second window", 1)[1].split('AXWindow/AXStandardWindow "zonus-ui gallery"')[0]) if "second window" in dt else []
    counts = {}
    for f2 in dock_missing:
        key = f2.split(" value=")[0]
        counts[key] = counts.get(key, 0) + 1
    print("FINDINGS dock window:", ", ".join(f"{k} x{v}" for k, v in counts.items()) or "none")
    has_tab = lambda n: re.search(r'AXRadioButton(/\w+)? "' + n + '"', dt) is not None
    editor_tab = find("AXRadioButton", "Editor") if has_tab("Editor") else None
    m = until(lambda: re.search(r'second window" \[(.*?)\]', windows()))
    dock_win = frame_of(m.group(1)) if m else None
    if dock_win is None:
        report("second window", False, f"not among the app's AX windows: {ctl('windows', PID)!r}")
        return

    panel = None
    for line in dt.splitlines():
        if "Editor" in line and "AXGroup" in line:
            panel = frame_of(line.split("[")[1].rstrip("]"))
    # The window's content: below its title bar, whose height the main window's content shows.
    main_win = frame_of(re.search(r'"zonus-ui gallery" \[(.*?)\]', ctl("windows", PID)).group(1))
    main_content = frame_of(re.search(r'"zonus-ui gallery" \[.*?\]\n\s*AXGroup "" \[(.*?)\]', t).group(1))
    bar = main_content[1] - main_win[1]
    dock_content = (dock_win[0], dock_win[1] + bar, dock_win[2], dock_win[3] - bar)
    seen = [None, None]

    def placed():
        native = re.findall(r"native WidgetId.*?place Rect \{ x: ([\d.]+), y: ([\d.]+), w: ([\d.]+), h: ([\d.]+) \}", log())
        if native:
            x, y, w, h = map(float, native[-1])
            seen[1] = (dock_content[0] + x, dock_content[1] + y, w, h)
        seen[0] = orange_box(dock_content)
        return seen[0] is not None and seen[1] is not None and near(seen[0], seen[1], 8)
    until(placed)
    box, want = seen
    report("editor in its panel", box is not None and want is not None and near(box, want, 8),
           f"orange at {tuple(round(v) for v in box) if box else None}, the panel's place {tuple(round(v) for v in want) if want else None}")

    # Behind another tab it hides.
    if has_tab("Bin"):
        ctl("press", PID, "AXRadioButton", "Bin")
        hidden = until(lambda: orange_box(dock_content) is None) or orange_box(dock_content)
        report("editor hides behind a tab", hidden is True, f"orange {'gone' if hidden is True else 'still at ' + str(hidden)}")
        ctl("press", PID, "AXRadioButton", "Editor")
    if editor_tab is None:
        print("note: the dock's tabs are not AXRadioButtons; the tab checks were skipped")

    # A divider dragged: the editor follows.
    before = until(lambda: orange_box(dock_content))
    if before:
        x = before[0] - 5
        ctl("drag", x, before[1] + 40, x - 60, before[1] + 40, 15)
        after = until(lambda: (lambda a: a if a and a[0] < before[0] - 30 else None)(orange_box(dock_content))) \
            or orange_box(dock_content)
        moved = after is not None and after[0] < before[0] - 30
        report("editor follows a divider", moved,
               f"left edge {round(before[0])} -> {round(after[0]) if after else None}")

    # A menu opened down into the editor: on a window of its own above it, so it is seen and
    # chosen from (lane G, the user's decision of 2026-10-23); gone once chosen.
    presets = try_find("AXButton", "Presets")
    if presets:
        mark = len(log())
        ctl("click", *map(int, centre(presets)))
        popup = until(lambda: re.search(r'^"" \[(.*?)\]', windows(), re.M))
        levels = dict(re.findall(r'"([^"]*)" (-?\d+)', ctl("levels", PID)))
        above = int(levels.get("", -1)) > int(levels.get("zonus-ui gallery: second window", 99))
        item = until(lambda: try_find("AXMenuItem", "Wide"))
        orange = None
        if item:
            # The item drawn: its place on the screen is the menu's, not the editor's orange.
            orange = orange_box(tuple(int(v) for v in item))
            ctl("click", *map(int, centre(item)))
        gone = until(lambda: re.search(r'^"" \[', windows(), re.M) is None)
        chosen = until(lambda: "preset chosen 3" in log_after(mark))
        report("menu over the editor", bool(popup) and above and item is not None
               and orange is None and chosen and gone,
               f"its window {popup.group(1) if popup else None} at level {levels.get('')} over "
               f"its window's {levels.get('zonus-ui gallery: second window')}, the item's place "
               f"{'orange' if orange else 'not orange'}, chosen {chosen}, window gone {gone}")
    else:
        report("menu over the editor", False, "no Presets button")


    # A clip dragged from the main window's lanes into the dock's bin, across the two windows. A
    # press raises the window it is in, so the two must not overlap: the dock goes to the right.
    main_win = frame_of(re.search(r'"zonus-ui gallery" \[(.*?)\]', ctl("windows", PID)).group(1))
    to = (main_win[0] + main_win[2] + 20, main_win[1])
    ctl("move", PID, "zonus-ui gallery: second window", *to)
    dock_win = until(lambda: (lambda f: f if f[:2] == to else None)(frame_of(re.search(r'second window" \[(.*?)\]', windows()).group(1)))) \
        or frame_of(re.search(r'second window" \[(.*?)\]', windows()).group(1))
    dock_content = (dock_win[0], dock_win[1] + bar, dock_win[2], dock_win[3] - bar)
    ctl("press", PID, "AXRadioButton", "Bin")
    until(lambda: orange_box(dock_content) is None)  # the bin shown, the editor hidden
    lanes = [frame_of(l.split("[")[1].rstrip("]")) for l in t.splitlines() if "AXUnknown" in l]
    bin_tab = find("AXRadioButton", "Bin")
    if lanes and bin_tab:
        lane = lanes[-1]
        # Only the part of the lanes the dock window does not cover.
        visible = (lane[0], lane[1], lane[2] - 16, lane[3] - 16)
        clip = first_pixel(visible, lambda r, g, b: abs(r - 0x3A) < 24 and abs(g - 0x6E) < 24 and abs(b - 0xA5) < 24) if visible[3] > 8 else None
        if clip:
            mark = len(log())
            target = (bin_tab[0] + 60, bin_tab[1] + 150)
            ctl("drag", clip[0] + 4, clip[1] + 4, *target, 30)
            report("drag between windows", until(lambda: "bin deleted a clip" in log_after(mark)),
                   f"a clip at {tuple(round(v) for v in clip)} dropped on the bin at {target}")
        else:
            print("SKIP  drag between windows: no clip of the main window is uncovered")
    ctl("press", PID, "AXRadioButton", "Editor")
    until(lambda: try_find("AXButton", "Float Editor"))

    # The editor's panel floated into a window of its own: the editor goes with it.
    before = set(re.findall(r'"([^"]+)" \[', ctl("windows", PID)))
    try:
        ctl("press", PID, "AXButton", "Float Editor")
    except RuntimeError:
        buttons = re.findall(r'AXButton "(.+?)"', tree())
        report("editor floats with its panel", False, f"no Float Editor button; the buttons are {buttons}")
        return
    fresh = lambda: [w for w in re.findall(r'"([^"]+)" \[(.*?)\]', windows()) if w[0] not in before]
    new = until(fresh)
    listing = windows()
    if new:
        f = frame_of(new[0][1])
        # Frameless (`WindowSpec::decorations(false)`): the frame is the content.
        content = f
        box = until(lambda: orange_box(content))
        report("editor floats with its panel", box is not None,
               f"window {new[0][0]!r} at {new[0][1]}, orange {tuple(round(v) for v in box) if box else None}")
        # It opened where the gallery asked (`WindowSpec::at`: beside the second window, kept on the
        # monitor's work area, `Shell::work_area_at`) and above the other windows
        # (`always_on_top`), as the Zonus app's FX panel opens. The gallery takes the second
        # window's content top for the float's frame top, hence its title bar lower.
        second = frame_of(re.search(r'"zonus-ui gallery: second window" \[(.*?)\]', listing).group(1))
        levels = dict(re.findall(r'"([^"]*)" (-?\d+)', ctl("levels", PID)))
        area = work_area_at(second[0] + second[2] + 16, second[1] + bar)
        want_x = min(second[0] + second[2] + 16, area[0] + area[2] - f[2])
        beside = abs(f[0] - want_x) < 4 and abs(f[1] - (second[1] + bar)) < 4
        inside = f[0] >= area[0] and f[0] + f[2] <= area[0] + area[2]
        report("float opens beside, on top", beside and inside and int(levels.get(new[0][0], -1)) > int(levels.get("zonus-ui gallery: second window", 0)),
               f"float at {tuple(round(v) for v in f[:2])}, the second window's right edge at {round(second[0] + second[2])}, the work area {area}; layers {levels}")
        float_checks(new[0][0], f)
    else:
        report("editor floats with its panel", False, f"no new window: {listing!r}")

    # The platform's file dialog: it opens, modal, and Escape cancels it.
    ctl("press", PID, "AXRadioButton", "Controls")
    until(lambda: try_find("AXButton", "Open files\u2026"))
    mark = len(log())
    ctl("press", PID, "AXButton", "Open files\u2026")
    # The dialog is modal: until Escape the gallery has picked nothing, after it it has picked none.
    # It is the window server's window "Open" of the gallery's, not among its AX windows.
    opened = until(lambda: '"Open" ' in ctl("levels", PID), 5)
    before_escape = re.findall(r"picked .*", log_after(mark))
    # Escape until the panel takes it: it is listed before it takes keys.
    def escaped():
        ctl("keys", "53")
        return until(lambda: re.findall(r"picked .*", log_after(mark)), 0.5)
    after_escape = until(escaped, 5)
    report("file dialog", opened and not before_escape and after_escape == ["picked []"],
           f"opened {opened}, before Escape {before_escape}, after it {after_escape}")


def overlay_checks():
    """The screen overlay: a cable pulled from the gallery's socket out of its window is drawn on
    the desktop beside it, on a layer per screen above the windows (NSStatusWindowLevel, 25) that
    leaves the pointer to the gallery; let go, the layers leave the screen."""
    sock = find("AXButton", "Send cable")
    main_win = [frame_of(l.split("[")[1].rstrip("]")) for l in ctl("windows", PID).splitlines()
                if l.startswith('"zonus-ui gallery"')]
    if not sock or not main_win:
        report("screen overlay", False, "no socket or no main window")
        return
    w = main_win[0]
    a = centre(sock)
    # Out of the window, onto the desktop: to its left if a screen is there, else to its right.
    b = (w[0] - 120, a[1]) if work_area_at(w[0] - 120, a[1]) else (w[0] + w[2] + 120, a[1])
    probe = (int(b[0]) - 12, int(b[1]) - 12, 24, 24)

    def shot():
        path = os.path.join(OUT, f"shot-{len(os.listdir(OUT))}.png")
        subprocess.run(["screencapture", "-x", "-R", ",".join(map(str, probe)), path], check=True)
        return png_pixels(path)[2]

    # Three pulls in a row: lane J's user saw the cable on every other one only (v0.15.0), the
    # layers kept hidden between drags not shown again.
    results_ = []
    for pull in range(3):
        before = shot()
        mark = len(log())
        ctl("hold", *map(int, a), *map(int, b), 20)
        changed = lambda: sum(1 for r0, r1 in zip(before, shot()) for p0, p1 in zip(r0, r1)
                              if not near(p0, p1, 30))
        top = lambda: [int(l) for _, l in re.findall(r'"([^"]*)" (-?\d+)', ctl("levels", PID))].count(25)
        c = until(lambda: (lambda n: n if n > 20 else 0)(changed()))
        layers = top()
        ctl("release", *map(int, b))
        let_go = until(lambda: "cable let go at" in log_after(mark))
        after = 0 if until(lambda: top() == 0) else top()
        results_.append((layers, c, after, let_go))
    screens = len(ctl("screens").splitlines())
    ok = all(l == screens and n > 20 and z == 0 and g for l, n, z, g in results_)
    report("screen overlay", ok,
           f"{screens} screens; per pull (layers at level 25, the cable's pixels on the desktop at "
           f"{tuple(map(int, b))}, layers after the release, let go reported): {results_}")


def work_area_at(x, y):
    """The work area (AppKit's `visibleFrame`, top-left origin) of the screen holding (x, y)."""
    for line in ctl("screens").splitlines():
        fr, wa = (frame_of(p) for p in line.split(" | "))
        if fr[0] <= x < fr[0] + fr[2] and fr[1] <= y < fr[1] + fr[3]:
            return wa
    return None


def float_frame(name):
    m = re.search(r'"' + re.escape(name) + r'" \[(.*?)\]', ctl("windows", PID))
    return frame_of(m.group(1)) if m else None


def float_layer(name):
    return int(dict(re.findall(r'"([^"]*)" (-?\d+)', ctl("levels", PID))).get(name, -1))


def float_checks(name, f):
    """The frameless float window: its dock header is its chrome."""
    # Beside the second window it may lie off the screen (the second window was moved right for
    # the drag between windows): first somewhere it can be seen whole.
    ctl("move", PID, name, 300, 300)
    f = until(lambda: (lambda g: g if g and g[:2] == (300, 300) else None)(float_frame(name))) or float_frame(name) or f
    # The header's own background, between the tab and the buttons, moves the window.
    x, y = f[0] + f[2] // 2, f[1] + 12
    ctl("drag", x, y, x + 40, y + 30, 15)
    moved = until(lambda: (lambda g: g if g and g[:2] != f[:2] else None)(float_frame(name))) or float_frame(name)
    report("float moved by its header", moved is not None and abs(moved[0] - f[0] - 40) < 6 and abs(moved[1] - f[1] - 30) < 6,
           f"frame {f[:2]} -> {moved[:2] if moved else None}, dragged by (40, 30)")
    f = moved or f
    # Its right edge resizes it (AppKit's own, a borderless window that is resizable).
    ctl("drag", f[0] + f[2] - 2, f[1] + f[3] // 2, f[0] + f[2] + 58, f[1] + f[3] // 2, 15)
    resized = until(lambda: (lambda g: g if g and g[2] != f[2] else None)(float_frame(name))) or float_frame(name)
    report("float resized by its edge", resized is not None and resized[2] > f[2] + 30,
           f"width {f[2]} -> {resized[2] if resized else None}")
    # The pin: off puts the window back among the others, on lifts it again.
    on = float_layer(name)
    # A toggled button: AccessKit for macOS makes it a check box. The float window's tree is
    # built when first asked for.
    tree_with('"Pin Editor"')
    ctl("press", PID, "AXCheckBox", "Pin Editor")
    until(lambda: float_layer(name) == 0)
    off = float_layer(name)
    ctl("press", PID, "AXCheckBox", "Pin Editor")
    until(lambda: float_layer(name) == on)
    again = float_layer(name)
    report("float pin", on > 0 and off == 0 and again == on, f"layers: pinned {on}, unpinned {off}, pinned {again}")


if __name__ == "__main__":
    main()
