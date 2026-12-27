"""Prints the screen centre of the gallery's accessible node with the given role and name.

Used by the menu step: the menu is drawn by the toolkit and opens where there is room, so its
items are found through AT-SPI rather than at fixed offsets.
"""

import sys
import time

import pyatspi
from gi.repository import GLib

ROLE, NAME = sys.argv[1], sys.argv[2]


def walk(node, out):
    # A node can go while it is walked (a tooltip hides): skip it, it is no longer there.
    try:
        out.append((node.getRoleName(), node.name, node))
        children = list(node)
    except GLib.GError:
        return
    for child in children:
        if child is not None:
            walk(child, out)


nodes = []
for _ in range(20):
    for app in pyatspi.Registry.getDesktop(0):
        if app is None or "zonus-ui" not in (app.name or ""):
            continue
        nodes = []
        walk(app, nodes)
        for role, name, n in nodes:
            if role == ROLE and name == NAME:
                box = n.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
                print(f"{box.x + box.width // 2} {box.y + box.height // 2}")
                sys.exit(0)
    time.sleep(0.25)
seen = sorted({(role, name) for role, name, _ in nodes})
sys.exit(f"no {ROLE} named {NAME!r}; {len(nodes)} nodes seen: {seen}")
