# Model weights

This file records the licence rule for speech-to-text and any local model
weights Orbiter may later download or bundle.

## Current tree

No STT engine is chosen yet (see GitHub issue 210). No speech model, local
LLM, or other model weights are bundled in this repository or in the
current installers.

## Rule

When a speech-to-text engine or a local model is added:

1. Record the weight name, version, source URL, and licence in `NOTICE`.
2. Copy the weight licence text into this directory.
3. Show the attribution on the About screen.
4. Keep Orbiter itself under BSL 1.1. A weight licence does not relicense
   Orbiter.

Do not copy model-loading or inference code from `sourabhsinha396/opendive`.
The audio and STT layer is built fresh in `src-tauri`. Ideas from opendive,
DeskDive, freefall-windows and opensky do not require those projects'
licences unless code is actually copied.

Whisper weights published by OpenAI are MIT. Other engines (sherpa-onnx,
candle, or a later choice) keep whatever licence their weights carry. The
About screen and `NOTICE` must name the weights that a given build can
download or ship.
