# Third-party licences

Orbiter stays source-available under BSL 1.1. Third-party code, native libraries, and
any later model weights keep their own licences. `NOTICE` is the index.
`THIRD_PARTY_LICENSES/` holds the texts. Settings → About shows the short form.

## Build-fresh rule

Audio capture, hotkeys, and speech-to-text are built fresh in `src-tauri`. No code is
copied from `sourabhsinha396/opendive`. No opendive attribution is included unless
code is actually copied later. `opendive`, DeskDive, `freefall-windows` and `opensky`
are ideas only.

## Expected reuse

Phase 1B may copy MIT Freefall primitives from `walidboulanouar/freefall` at
`67d3757`, including `freefall-gate` and `freefall-lines` if issue 235 reuses them.
The MIT texts are already in `THIRD_PARTY_LICENSES/` so that copy can land with
attribution.

## Model weights

No STT or local model weights are bundled yet. When they are, `NOTICE`,
`THIRD_PARTY_LICENSES/model-weights.md`, and About must name the weights and their
licences.

## Branding

The product names are Tekt Orbiter, Orbit, and Orbit Link. Do not brand the product
with names taken from the Wave W7 research set.
