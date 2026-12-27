#!/bin/bash
# Runs inside the smoke-test container. /src is the workspace (read-only), /ref holds the macOS
# snapshots, /log collects one log per step and `status` with each step's exit code.
set -u
export CARGO_TARGET_DIR=/target
# No incremental builds: they only grow the persistent target volume (it reached 37 GB and filled
# the Docker disk), and every run builds once.
export CARGO_INCREMENTAL=0
# UTF-8, or xdotool cannot type Czech.
export LANG=C.UTF-8 LC_ALL=C.UTF-8
cd /src
: > /log/status

step() {
    local name=$1
    shift
    "$@" > "/log/$name.log" 2>&1
    local code=$?
    echo "$name=$code" >> /log/status
    echo "step $name: exit $code"
    return $code
}

step build cargo build --locked --workspace --all-targets || exit 1
# The renderer tests draw through lavapipe.
step test cargo test --locked --workspace
GALLERY=$CARGO_TARGET_DIR/debug/zonus-ui-gallery
step snapshot "$GALLERY" --snapshot /log/linux.ppm
step compare python3 /src/docker/linux-smoke/compare_ppm.py /ref/macos.ppm /log/linux.ppm
ZONUS_UI_THEME=Light step snapshot-light "$GALLERY" --snapshot /log/linux-light.ppm
step compare-light python3 /src/docker/linux-smoke/compare_ppm.py \
    /ref/macos-light.ppm /log/linux-light.ppm
ZONUS_UI_THEME="High Contrast" step snapshot-high-contrast "$GALLERY" \
    --snapshot /log/linux-high-contrast.ppm
step compare-high-contrast python3 /src/docker/linux-smoke/compare_ppm.py \
    /ref/macos-high-contrast.ppm /log/linux-high-contrast.ppm

# A display, a session bus and the accessibility bus, with accessibility switched on.
Xvfb :99 -screen 0 1280x1024x24 > /log/xvfb.log 2>&1 &
export DISPLAY=:99
eval "$(dbus-launch --sh-syntax)"
/usr/libexec/at-spi-bus-launcher --launch-immediately > /log/atspi-bus.log 2>&1 &
sleep 1
dbus-send --session --print-reply --dest=org.a11y.Bus /org/a11y/bus \
    org.freedesktop.DBus.Properties.Set string:org.a11y.Status string:IsEnabled variant:boolean:true \
    > /log/a11y-enable.log 2>&1
echo "a11y-enable=$?" >> /log/status

# A settings portal that says "dark", before the gallery asks it.
python3 /src/docker/linux-smoke/fake_portal.py 1 > /log/portal.log 2>&1 &
PORTAL_PID=$!
sleep 1

ZONUS_UI_TRACE=1 "$GALLERY" > /log/gallery.log 2>&1 &
GALLERY_PID=$!
step window timeout 30 xdotool search --sync --name "zonus-ui gallery"
sleep 2
step first-frame grep -q "zonus-ui frame" /log/gallery.log

# Accessibility: AT-SPI sees the widgets and can press a button.
step atspi timeout 60 python3 /src/docker/linux-smoke/atspi_check.py /log/gallery.log

# Pointer input through X11: click the middle of the "Blink" button, where AT-SPI said it is,
# and expect a press.
pointer_click() {
    local x y
    read -r x y < /log/blink-centre
    local before
    before=$(grep -c "^pressed" /log/gallery.log)
    xdotool mousemove "$x" "$y" click 1
    sleep 1
    local after
    after=$(grep -c "^pressed" /log/gallery.log)
    echo "presses before $before, after $after"
    [ "$after" -gt "$before" ]
}
step pointer pointer_click

# Text input through X11: click into the "Note" field (where AT-SPI said it is), type Czech
# through key events, press Return, and expect the gallery to report exactly that text once.
type_text() {
    local x y
    read -r x y < /log/note-centre
    # Xvfb has no window manager, so nothing gives the window the keyboard focus but this.
    xdotool windowfocus --sync "$(xdotool search --name "zonus-ui gallery" | head -1)"
    # xdotool types a character the keymap lacks by remapping a spare keycode, and the first
    # remap can race the key it is for: "Čaj" twice arrived as "aj". Typed once before the field
    # has the focus (no widget takes it then), the keycode is mapped when it counts.
    xdotool type --delay 40 "Č"
    sleep 0.5
    xdotool mousemove "$x" "$y" click 1
    sleep 0.5
    xdotool type --delay 40 "Čaj s medom"
    xdotool key Return
    sleep 1
    grep "field committed" /log/gallery.log
    grep -q 'field committed "Čaj s medom" by Enter' /log/gallery.log
}
step text type_text

# Keyboard navigation and shortcuts through X11: Tab brings the focus to the first button and
# Space presses it; Ctrl+M is the gallery's shortcut (Cmd is Ctrl off macOS), which no widget takes.
keyboard() {
    xdotool windowfocus --sync "$(xdotool search --name "zonus-ui gallery" | head -1)"
    local before
    before=$(grep -c "^pressed" /log/gallery.log)
    xdotool key Tab space
    sleep 0.5
    local after
    after=$(grep -c "^pressed" /log/gallery.log)
    echo "presses before $before, after $after"
    [ "$after" -gt "$before" ] || return 1
    xdotool key ctrl+m
    sleep 0.5
    grep "^shortcut" /log/gallery.log
    grep -q "^shortcut Ctrl+M -> ToggleMeters" /log/gallery.log
}
step keyboard keyboard

# Scrolling through X11: three wheel notches down over the lanes (X11 buttons 5) must scroll
# them, through winit's line deltas.
wheel() {
    local x y
    read -r x y < /log/lanes-centre
    xdotool mousemove "$x" "$y" click --repeat 3 --delay 50 5
    sleep 0.5
    grep "^scrolled" /log/gallery.log | tail -3
    grep -Eq '^scrolled to \(0, [1-9][0-9]*\)' /log/gallery.log
}
step scroll wheel

# A menu through X11: a right click on the lanes opens their context menu (drawn by the toolkit);
# a click on "Insert clip", found through AT-SPI, must reach the gallery as the menu's choice.
menu() {
    local x y
    read -r x y < /log/lanes-centre
    xdotool mousemove "$x" "$y" click 3
    sleep 0.5
    read -r x y < <(timeout 20 python3 /src/docker/linux-smoke/atspi_find.py "menu item" "Insert clip") || return 1
    echo "Insert clip at $x,$y"
    xdotool mousemove "$x" "$y" click 1
    sleep 0.5
    grep "^menu chose" /log/gallery.log
    grep -q "^menu chose Insert clip" /log/gallery.log
}
step menu menu

# Drag and drop through X11: grab a clip on the first lane in view (100 px in, where every lane
# has one: the lanes are 120 px high above their bar) and drop it two lanes down; the gallery
# reports the move.
drag() {
    local x y
    read -r x y < /log/lanes-bar
    x=$((x + 100))
    y=$((y - 120 + 12))
    xdotool mousemove "$x" "$y" mousedown 1
    sleep 0.2
    xdotool mousemove "$((x + 10))" "$((y + 24))"
    sleep 0.2
    xdotool mousemove "$((x + 30))" "$((y + 48))"
    sleep 0.2
    xdotool mouseup 1
    sleep 0.5
    grep "^clip of lane" /log/gallery.log
    grep -q "^clip of lane [0-9]* moved to lane" /log/gallery.log
}
step drag drag

# Docking through X11: open the second window (its dock), then drag its "Notes" tab into the
# middle of the "Bin" group, both found through AT-SPI; the gallery reports the drop.
dock() {
    local x y bx by
    read -r x y < <(timeout 20 python3 /src/docker/linux-smoke/atspi_find.py "push button" "Open a second window") || return 1
    xdotool mousemove "$x" "$y" click 1
    sleep 1
    read -r x y < <(timeout 20 python3 /src/docker/linux-smoke/atspi_find.py "page tab" "Notes") || return 1
    read -r bx by < <(timeout 20 python3 /src/docker/linux-smoke/atspi_find.py "page tab" "Bin") || return 1
    echo "Notes at $x,$y; Bin at $bx,$by"
    xdotool mousemove "$x" "$y" mousedown 1
    sleep 0.2
    xdotool mousemove "$((x + 10))" "$((y + 10))"
    sleep 0.2
    xdotool mousemove "$((bx + 60))" "$((by + 100))"
    sleep 0.3
    xdotool mouseup 1
    sleep 0.5
    grep "^dock Drop" /log/gallery.log
    grep -q '^dock Drop { panel: "notes"' /log/gallery.log
}
step dock dock

# The OS appearance through the settings portal: the gallery read "dark" at start, and follows the
# portal to light and back.
appearance() {
    grep -q "zonus-ui appearance Dark" /log/gallery.log || return 1
    kill -USR1 $PORTAL_PID
    sleep 1
    grep -q 'theme "Light", following the system' /log/gallery.log || return 1
    kill -USR1 $PORTAL_PID
    sleep 1
    grep -q 'theme "Dark", following the system' /log/gallery.log
}
step appearance appearance

# The gallery must still be running: a panic in any step above would have ended it.
step alive kill -0 $GALLERY_PID
kill $GALLERY_PID $PORTAL_PID 2> /dev/null
wait $GALLERY_PID 2> /dev/null
exit 0
