# eukhe-tern

Rust frontend for Eukhe in Tern: `eukhe --mode rpc` is the backend, Tern Surface Protocol via `tern-sdk` is the surface.

## README is locked

`README.md` and `docs/screenshots/` are hand-maintained. Never rewrite, reword, restructure, reformat, resize or regenerate them unless the user explicitly asks in the current turn. If a code change makes the README inaccurate, report the mismatch instead of editing it.

## Checks

- `RUSTC_WRAPPER= cargo test` — unit, paste and Tern contract tests.
- `RUSTC_WRAPPER= cargo build --release`
- `python3 proof/tern-tree.py <tern> ~/.local/bin/eukhe-tern ~/repos/github.com/gildrb/eukhe/target/debug/eukhe`
- `python3 proof/shots.py <out-dir>` — light scenes; set `EUKHE_SHOTS_APPEARANCE=dark` for dark.
