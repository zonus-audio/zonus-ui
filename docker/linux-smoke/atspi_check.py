"""Asks AT-SPI for the gallery's widgets and presses "Start meters" through it.

Passes when the application, the three buttons and the slider are found, and the press reaches the
app: the gallery's trace (the log file given as the argument) gains a "pressed" line.
"""

import sys
import time

import pyatspi

LOG = sys.argv[1]
WANT = {("push button", "Start meters"), ("push button", "Blink"),
        ("push button", "Open a second window"), ("slider", "Meter ceiling")}


def find_app():
    # AccessKit builds the tree lazily, on the first request: ask more than once.
    for _ in range(20):
        desktop = pyatspi.Registry.getDesktop(0)
        for app in desktop:
            if app is not None and "zonus-ui" in (app.name or ""):
                return app
        time.sleep(0.5)
    names = [a.name for a in pyatspi.Registry.getDesktop(0) if a is not None]
    raise SystemExit(f"no zonus-ui application on the AT-SPI bus; apps: {names}")


def walk(node, out):
    out.append(node)
    for child in node:
        if child is not None:
            walk(child, out)


def presses():
    with open(LOG) as f:
        return sum(1 for line in f if line.startswith("pressed"))


def main():
    app = find_app()
    for _ in range(20):
        nodes = []
        walk(app, nodes)
        found = {(n.getRoleName(), n.name) for n in nodes}
        if WANT <= found:
            break
        time.sleep(0.5)
    print(f"{len(nodes)} accessible nodes; roles and names: {sorted(found)}")
    missing = WANT - found
    if missing:
        raise SystemExit(f"missing: {sorted(missing)}")
    # Where "Blink" is on screen, for the X11 pointer step that follows.
    blink = next(n for n in nodes if n.name == "Blink")
    box = blink.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
    with open("/log/blink-centre", "w") as f:
        f.write(f"{box.x + box.width // 2} {box.y + box.height // 2}\n")
    print(f"'Blink' on screen at {box.x},{box.y} size {box.width}x{box.height}")
    # And where the "Note" text field is, for the text-input step.
    note = next(n for n in nodes if n.name == "Note")
    box = note.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
    with open("/log/note-centre", "w") as f:
        f.write(f"{box.x + box.width // 2} {box.y + box.height // 2}\n")
    print(f"'Note' ({note.getRoleName()}) on screen at {box.x},{box.y} size {box.width}x{box.height}")
    # And the lanes, for the scroll step: AccessKit's scroll view is a plain panel to AT-SPI, so
    # the lanes are found by their horizontal bar, the widest scroll bar; the point is above it.
    bars = [n for n in nodes if n.getRoleName() == "scroll bar"]
    boxes = [b.queryComponent().getExtents(pyatspi.DESKTOP_COORDS) for b in bars]
    boxes = [b for b in boxes if b.width > b.height]
    if not boxes:
        raise SystemExit("no horizontal scroll bar")
    box = max(boxes, key=lambda b: b.width)
    with open("/log/lanes-centre", "w") as f:
        f.write(f"{box.x + box.width // 2} {box.y - 40}\n")
    with open("/log/lanes-bar", "w") as f:
        f.write(f"{box.x} {box.y}\n")
    print(f"the lanes' bar at {box.x},{box.y} size {box.width}x{box.height}")
    button = next(n for n in nodes if n.name == "Start meters")
    action = button.queryAction()
    names = [action.getName(i) for i in range(action.nActions)]
    print(f"actions of 'Start meters': {names}")
    before = presses()
    action.doAction(0)
    for _ in range(20):
        time.sleep(0.25)
        if presses() > before:
            print(f"press reached the app: presses {before} -> {presses()}")
            return
    raise SystemExit(f"the press did not reach the app: presses stayed at {before}")


main()
