# Changes from Freefall `freefall-pycompat` at 67d3757

- `Cargo.toml` no longer inherits workspace fields. Version, edition, rust-version,
  licence and the `fancy-regex` pin are written in this crate so it can build as a
  path dependency of `src-tauri`.
- Source files are otherwise the upstream crate. No deny or character-table change.
