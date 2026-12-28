#!/bin/bash
# Runs inside the window-manager container (`Dockerfile.wm`): the test `stacking_x11` under GNOME's
# window manager (on X11 and through XWayland), and under Openbox with and without a compositor,
# each on a display of its own, at the same time. /src is the workspace, /log collects the logs and the pictures.
set -u
export CARGO_TARGET_DIR=/target CARGO_INCREMENTAL=0 LANG=C.UTF-8 LC_ALL=C.UTF-8
cd /src
cargo test --locked -p zonus-ui-winit --no-run --test stacking_x11 2>&1 | tee /log/stacking-build.log
[ "${PIPESTATUS[0]}" = 0 ] || exit 1
TEST=$(grep -o '/target/debug/deps/stacking_x11-[0-9a-f]*' /log/stacking-build.log | tail -1)

# A display, its window manager and what else it needs, then the test.
run() {
    local name=$1 display=$2 manager=$3 compositor=$4
    export DISPLAY=:$display XDG_RUNTIME_DIR=/tmp/run-$name XDG_SESSION_TYPE=x11
    export LIBGL_ALWAYS_SOFTWARE=1
    unset WAYLAND_DISPLAY
    mkdir -p -m 700 "$XDG_RUNTIME_DIR"
    Xvfb ":$display" -screen 0 1280x1024x24 +extension GLX > "/log/$name-xvfb.log" 2>&1 &
    sleep 1
    dbus-run-session -- bash -c "
        $manager > /log/$name-wm.log 2>&1 &
        sleep 3
        [ -z '$compositor' ] || { $compositor > /log/$name-compositor.log 2>&1 & sleep 1; }
        ZONUS_UI_TEST_WM=1 ZONUS_UI_TRACE=1 ZONUS_UI_TEST_PICTURES=/log/$name $5 $TEST > /log/$name.log 2> /log/$name-trace.log
        exit \$?"
    local code=$?
    echo "== $name: exit $code"
    cat "/log/$name.log"
    grep -A3 -E 'panicked|FAIL' "/log/$name-trace.log"
    return $code
}
# The same through XWayland, as on a Wayland desktop: Mutter as a Wayland compositor in a window of
# the outer display, where the test looks and clicks.
wayland() {
    export DISPLAY=:95 XDG_RUNTIME_DIR=/tmp/run-wayland LIBGL_ALWAYS_SOFTWARE=1
    export MUTTER_DEBUG_DUMMY_MODE_SPECS=1280x960
    mkdir -p -m 700 "$XDG_RUNTIME_DIR"
    Xvfb :95 -screen 0 1280x960x24 +extension GLX > /log/wayland-xvfb.log 2>&1 &
    sleep 1
    cat > /tmp/in-wayland <<END
#!/bin/bash
sleep 2
export ZONUS_UI_TEST_WM=1 ZONUS_UI_TEST_SCREEN=:95 ZONUS_UI_TEST_PICTURES=/log/wayland
ZONUS_UI_TRACE=1 $TEST > /log/wayland.log 2> /log/wayland-trace.log
echo \$? > /tmp/wayland-code
END
    chmod +x /tmp/in-wayland
    timeout 60 dbus-run-session -- mutter --wayland --nested --sm-disable -- /tmp/in-wayland \
        > /log/wayland-wm.log 2>&1
    local code
    code=$(cat /tmp/wayland-code)
    echo "== wayland: exit $code"
    cat /log/wayland.log
    grep -A3 -E 'panicked|FAIL' /log/wayland-trace.log
    return "$code"
}
pids=()
wayland & pids+=($!)
run mutter 91 "mutter --x11 --sm-disable" "" "" & pids+=($!)
run mutter-beside 92 "mutter --x11 --sm-disable" "" "ZONUS_UI_TEST_CLEAR=1" & pids+=($!)
run openbox-picom 93 openbox "picom --backend xrender" "" & pids+=($!)
run openbox 94 openbox "" "" & pids+=($!)
failed=0
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
exit $failed
