#!/bin/bash
# The order of windows on Linux (the test `stacking_x11`) in Docker, under GNOME's window manager
# (X11 and XWayland) and Openbox (`docker/linux-smoke/stacking.sh`). Needs the smoke test's image, which
# `linux-smoke.sh` builds. Logs and pictures land in $STAGE/log.
set -eu
cd "$(dirname "$0")/.."
STAGE=$HOME/.zonus-ui-linux-smoke
IMAGE=zonus-ui-linux-wm:1
mkdir -p "$STAGE/log"
docker build -q -t "$IMAGE" -f docker/linux-smoke/Dockerfile.wm docker/linux-smoke > /dev/null
# The tree goes in over stdin: a file just changed can show its old length through a mount.
# Its files are new in there (`-m`): cargo would take a build kept from a newer version of a file
# for this one's.
git ls-files -co --exclude-standard | COPYFILE_DISABLE=1 tar cf - -T - \
    | docker run --rm --init -i -v "$STAGE/log":/log \
        -v zonus-ui-smoke-cargo:/root/.cargo/registry -v zonus-ui-smoke-target:/target \
        "$IMAGE" bash -c 'mkdir -p /src && tar xmf - -C /src && bash /src/docker/linux-smoke/stacking.sh'
