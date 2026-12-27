#!/bin/zsh
# The Linux smoke test of the P5 brief, in Docker: builds and tests the workspace under Linux,
# compares the gallery's headless snapshots (one per built-in theme) with the macOS ones, opens the gallery on X11 (Xvfb),
# queries and presses it through AT-SPI, and clicks it through X11.
#
# The working tree (with uncommitted changes) is staged under $HOME: Docker on the Mac does not
# see the session scratchpads. Logs land in $STAGE/log, one per step, and $STAGE/log/status lists
# every step's exit code. The cargo registry and target dir persist in Docker volumes.
set -eu
cd "$(dirname "$0")/.."
STAGE=$HOME/.zonus-ui-linux-smoke
IMAGE=zonus-ui-linux-smoke:1
rm -rf "$STAGE/src" "$STAGE/log" "$STAGE/ref"
mkdir -p "$STAGE/src" "$STAGE/log" "$STAGE/ref"
# `-m`: stamped now, not with the files' own times. The target dir persists in a volume, and a
# file older than the last build (another checkout's, say) would leave cargo's artefacts stale.
git ls-files -co --exclude-standard | tar cf - -T - | tar xmf - -C "$STAGE/src"
cargo run -q -p zonus-ui-gallery -- --snapshot "$STAGE/ref/macos.ppm"
# The other built-in themes, compared the same way.
ZONUS_UI_THEME=Light cargo run -q -p zonus-ui-gallery -- --snapshot "$STAGE/ref/macos-light.ppm"
ZONUS_UI_THEME="High Contrast" cargo run -q -p zonus-ui-gallery -- \
    --snapshot "$STAGE/ref/macos-high-contrast.ppm"
docker build -q -t "$IMAGE" docker/linux-smoke > /dev/null
# The mount check: an empty /src would fail late and confusingly.
docker run --rm -v "$STAGE/src":/src:ro "$IMAGE" test -f /src/Cargo.toml
docker run --rm \
    -v "$STAGE/src":/src:ro -v "$STAGE/ref":/ref:ro -v "$STAGE/log":/log \
    -v zonus-ui-smoke-cargo:/root/.cargo/registry -v zonus-ui-smoke-target:/target \
    "$IMAGE" bash /src/docker/linux-smoke/run.sh
echo "--- $STAGE/log/status"
cat "$STAGE/log/status"
! grep -qE '=[1-9]' "$STAGE/log/status"
