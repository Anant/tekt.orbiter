# Changes from Freefall `freefall-lines` at 67d3757

- `Cargo.toml` no longer inherits workspace fields. Version, edition, rust-version,
  licence and path dependencies are written in this crate so it can build as a
  path dependency of `src-tauri`.
- The 6.4 MB `tests/fixtures/lines_cases.json` parity fixture and the parity tests
  that need it are not vendored. Crate sources, including unit tests in `src/`, are
  the upstream files except as listed here. Orbiter's own tests cover the parser
  through `assist/`.
- `src/commands.rs`: `Bounds` has a `desktop` flag and `parse_desktop_line` sets it, so
  Drive can name a control on a screen left of or above the primary one. `parse_line`
  behaves as upstream: without a size it still rejects negative points.
