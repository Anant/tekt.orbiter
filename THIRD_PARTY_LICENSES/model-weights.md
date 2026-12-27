# Model weights

This file records the licence rule for speech-to-text and any local model
weights Orbiter may later download or bundle.

## Earlier record

No STT engine is chosen yet (see GitHub issue 210). That sentence was the
record before the 2026-12-21 lock. It is kept here so the earlier decision
stays readable.

## Current tree

The local engine is sherpa-onnx 2.0.4, Apache-2.0, linked behind the cargo
feature `stt-local`. The prebuilt static libraries include ONNX Runtime,
which is MIT (`onnxruntime-MIT.txt`). libbz2-rs-sys, pulled in with that
engine, is `bzip2-1.0.6` (`bzip2-1.0.6.txt`).

No speech model weights are bundled in this repository or in the installers.
A model is downloaded only when the user asks for that model.

| Model | Archive | Licence | Text |
| --- | --- | --- | --- |
| Moonshine tiny English, quantized 2026-02-27 | `sherpa-onnx-moonshine-tiny-en-quantized-2026-02-27.tar.bz2` from the sherpa-onnx `asr-models` release | MIT. The English models are MIT; the archive LICENSE says other languages use the Moonshine Community License, and Orbiter does not download those. Copyright (c) 2025 Useful Sensors, Inc. (dba Moonshine AI). | `moonshine-tiny-en-LICENSE.txt` |
| Parakeet TDT 0.6b v3 int8 | `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2` from the same release. NVIDIA trained the weights; sherpa-onnx exported them. | CC-BY-4.0. Copyright NVIDIA Corporation. The archive README and the Hugging Face model card both name CC-BY-4.0. | `CC-BY-4.0.txt` |

Pinned URL, byte size and SHA-256 live in `src-tauri/stt-models.json`.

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
