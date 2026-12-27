#!/bin/sh
# Everything a commit must pass (P5 brief): formatting, licences and advisories, tests, and clippy
# on all three platforms (which type-checks them). The Windows and Linux runs need the rustup
# targets installed.
#
# The tests and clippy cover the packages changed since origin/main and the packages that depend
# on them (`changed-packages.py`); `--full` covers the whole workspace, as it should now and then.
# Clippy runs beside the tests in its own target directory, so neither waits for the other's
# build lock. (The Zonus lanes' rule "Fast merges on macOS", docs/architecture.md "Tests".)
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" = "--full" ]; then
    scope=--workspace
else
    scope=$(python3 -I scripts/changed-packages.py)
fi
cargo fmt --all --check
cargo deny check licenses bans sources advisories
if [ -z "$scope" ]; then
    echo "== only documentation changed: no tests, no clippy"
    exit 0
fi
echo "== tests and clippy over: $scope"

clippy_log=target/clippy.log
mkdir -p target
(
    # Per target: code behind a platform's cfg is linted only when built for that platform.
    for target in aarch64-apple-darwin x86_64-pc-windows-msvc x86_64-unknown-linux-gnu; do
        echo "== cargo clippy --target $target"
        # shellcheck disable=SC2086 # $scope is a list of arguments
        CARGO_TARGET_DIR=target/clippy cargo clippy $scope --all-targets --target "$target" \
            -- -D warnings || exit 1
    done
) >"$clippy_log" 2>&1 &
clippy=$!
trap 'kill $clippy 2>/dev/null || true' EXIT

# shellcheck disable=SC2086
cargo test $scope

if ! wait $clippy; then
    cat "$clippy_log"
    echo "== clippy failed"
    exit 1
fi
trap - EXIT
grep '^== ' "$clippy_log"
echo "== all passed"
