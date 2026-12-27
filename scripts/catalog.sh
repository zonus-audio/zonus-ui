#!/bin/sh
# Regenerates the widget catalog (docs/widgets/: README.md and img/): every public widget of the
# toolkit in each state, in each built-in theme, rendered headless at scale 2 by the gallery
# (crates/zonus-ui-gallery/src/catalog/). Run it in the same commit as every change to how a
# widget looks; rendering is deterministic, so unchanged widgets give byte-identical pictures.
set -eu
cd "$(dirname "$0")/.."
cargo run -q --release -p zonus-ui-gallery -- --catalog docs/widgets
