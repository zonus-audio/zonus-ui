#!/bin/sh
# The gallery's checks on macOS through the Accessibility API and synthetic input
# (scripts/macos/checks.py). The screen must be unlocked; leave the pointer and the keyboard alone
# while it runs. The terminal needs the Accessibility and Screen Recording permissions.
set -eu
cd "$(dirname "$0")/.."
cargo build -q --release -p zonus-ui-gallery
mkdir -p target/macos
if [ ! -x target/macos/galleryctl ] || [ scripts/macos/galleryctl.swift -nt target/macos/galleryctl ]; then
    swiftc -O -o target/macos/galleryctl scripts/macos/galleryctl.swift
fi
python3 scripts/macos/checks.py
