# Changes from Freefall `freefall-gate` at 67d3757

- `Cargo.toml` no longer inherits workspace fields. Version, edition, rust-version,
  licence and path dependencies are written in this crate so it can build as a
  path dependency of `src-tauri`.
- The 11 MB `tests/fixtures/gate_cases.json` parity fixture and `tests/parity.rs`
  are not vendored. `tests/backtracking.rs`, `fixtures/backtracking.json` and
  `fixtures/decoys.json` are kept. Crate sources, including unit tests in `src/`,
  are the upstream files.
