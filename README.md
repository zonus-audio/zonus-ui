# zonus-ui

The Zonus GUI toolkit: a retained widget tree, layout, text, accessibility, native child views and docking, on winit and wgpu. Generic: it knows nothing about Zonus projects, audio or plugins.

**Licence:** MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE). The bundled fonts, Inter and Noto Sans Symbols 2 (`crates/zonus-ui/fonts/`), are under the SIL Open Font License 1.1, each with its licence beside it. Proprietary device editors may use it, so no copyleft dependency may enter; `cargo deny` enforces it.

**Part of:** [Zonus](https://github.com/zonus-audio/zonus), a digital audio workstation.

**Before you start:** [`docs/foundations.md`](docs/foundations.md) records what is already decided:
what the toolkit builds on, why masonry is a reference and not a dependency, and which
libraries it uses.

**How it is built, and how far it is:** [`docs/architecture.md`](docs/architecture.md).

## Working here

```bash
scripts/check.sh [--full]                    # what a commit must pass, over the changed packages (--full: all)
cargo test                                   # the renderer tests need a GPU
cargo run -p zonus-ui-gallery                # the gallery window
scripts/linux-smoke.sh                       # the Linux smoke test in Docker (X11, Mesa, AT-SPI)
scripts/linux-stacking.sh                    # the windows' order on Linux under real window managers, in Docker
scripts/macos-checks.sh                      # the gallery through the macOS AX API (docs/hand-checks.md)
cargo deny check licenses bans sources advisories   # deny.toml says why four advisories are ignored
```

- Everything in the repository is English: code, comments, commit messages, documentation.
- Code is formatted with `cargo fmt` (rustfmt defaults); `scripts/check.sh` fails on anything else.
- Commit subjects follow `type(scope): sentence` with types `feat|fix|refactor|docs|chore`.
- Source files stay under 1000 lines (600 is the target); split a type across modules along a
  named seam rather than letting a file grow.
- Code contributions are not accepted yet; see [CONTRIBUTING.md](CONTRIBUTING.md).
