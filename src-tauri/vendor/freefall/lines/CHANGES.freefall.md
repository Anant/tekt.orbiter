# Changes from Freefall `freefall-lines` at 67d3757

- `Cargo.toml` no longer inherits workspace fields. Version, edition, rust-version,
  licence and path dependencies are written in this crate so it can build as a
  path dependency of `src-tauri`.
- The 6.4 MB `tests/fixtures/lines_cases.json` parity fixture and the parity tests
  that need it are not vendored. Crate sources, including unit tests in `src/`, are
  the upstream files. Orbiter's own tests cover the parser through `assist/`.
