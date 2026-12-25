# W7-0.6 · Local speech recognition (#210)

**Locked 2026-12-21 (Rahul, reconciled spec on #210): sherpa-onnx behind cargo feature
`stt-local`, shipped in all builds.** This supersedes the earlier whisper-rs pick recorded
for [#272](https://github.com/Anant/tekt.orbiter/issues/272). Prebuilt static libraries avoid
a CMake/libclang C++ build on Linux, Windows and macOS. Moonshine and Parakeet process only
the audio they are given, rather than Whisper's fixed 30 s window. Local models are downloaded
only on explicit consent and never bundled: **Moonshine tiny (English)** is the default,
**Parakeet TDT 0.6b** is the larger/multilingual option. Hosted STT is OpenAI `gpt-transcribe`
with the user's own key only. `voice::Transcriber` (`&[i16]`) remains the STT seam.

The comparison below is the earlier spike record. Its whisper-rs recommendation is no longer
the shipping choice.

## Lane C2 measurements (2026-12-21)

Measured on this Linux x64 VM (rustc 1.100.1). Not a CI installer, and not Windows or macOS.

| Check | Result |
| --- | --- |
| Pinned Moonshine archive | `sherpa-onnx-moonshine-tiny-en-quantized-2026-02-27.tar.bz2`, 29,858,559 bytes, SHA-256 `9ec31b342d8fa3240c3b81b8f82e1cf7e3ac467c93ca5a999b741d5887164f8d` |
| Pinned Parakeet archive | `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2` (multilingual v3, 25 European languages), 488,251,891 bytes, SHA-256 `a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1` |
| Stripped debug `orbit` with `stt-local` | 68,307,664 bytes |
| Stripped debug `orbit` with `--no-default-features` | 36,204,096 bytes |
| Installed-size delta | 32,103,568 bytes (30.6 MiB). This is over the 25 MB gate. The bulk is the prebuilt static sherpa-onnx and ONNX Runtime objects. A release installer on CI was not built here. |
| Cold / warm | Debug build, Moonshine tiny, 80,000 samples (five seconds) of a constant non-zero PCM buffer, four threads, CPU. Cold 662 ms including model load, warm 261 ms on the reused recognizer. Not a spoken-command match, not a release p95, and not 30 warm runs. |
| `cargo deny check` | Exit 0 with `src-tauri/deny.toml` covering Linux x64, Windows x64, and macOS Apple Silicon. `bzip2-1.0.6` is on the allow list for `libbz2-rs-sys`. Duplicate-crate warnings stay at the existing warn level. |

`voice_host` still installs the unconfigured transcriber. Wiring `SherpaStt` into a live session is the integration lane, not this one. Stop during `sherpa-onnx` 2.0.4 offline decode cannot abort the native call; the token is checked before and after, and a late result is discarded.

## Streaming measurements (#334, 2026-12-24)

Four-core Linux x64 VM, sherpa-onnx 2.0.4, CPU. 24 synthesized commands (two Piper voices, light
noise, known onset). Latency runs from the first sample of speech to text on screen, in real time or
on a virtual clock that adds measured decode time. Not a microphone, not a laptop, not many speakers.

| Engine | First text, median | p95 | Word error rate | Licence |
| --- | --- | --- | --- | --- |
| NeMo FastConformer 80 ms transducer, int8, 98 MB | 701 ms | 914 ms | 0.26 | NGC terms on its own page; only the `multi` sibling says CC-BY-4.0 |
| NeMo FastConformer 80 ms CTC, int8, 95 MB | 664 ms | 904 ms | 0.26 | same |
| X-ASR 160 ms zipformer, int8, 128 MB | 792 ms | 1,226 ms | 0.17 | not checked |
| Kroko zipformer, 57 MB | 807 ms | 968 ms | 0.17 | CC-BY-SA |
| Nemotron 0.6b 80 ms, int8, 442 MB | 1,563 ms | over 2 s | 0.10 | not checked; cannot keep up on this CPU |
| **Moonshine tiny on the open utterance (shipped)** | **435 ms** | **504 ms** | **0.16** | MIT, already installed |

The shipped row is the Rust code in `voice/partial.rs`; 19 of 24 were under 500 ms. Three runs
gave medians of 435 to 442 ms and a p95 of 504 to 546 ms. The streaming
models' wait is mostly look-ahead and late emission, not compute, so a faster CPU does not close it.
Zipformer 20M (Apache-2.0) took 1.1 to 2.0 s on two LibriSpeech clips.

- Starting a streaming model at the detected onset, instead of feeding it everything, raised word
  errors from 0.26 to 0.35 or more and saved nothing.
- A first look after 300 ms of audio showed text at 299 ms, but about a third of it was wrong
  ("Together", "Sorry"). 400 ms, with 60 ms of new audio between readings, is the setting kept.
- Moonshine tiny on long audio in one piece: 26.5 s took 2.6 s, 53 s took 27 s, 134 s took 120 s and
  returned one phrase in a loop. Cut at pauses, 120 s took 4.0 s and read correctly.

Repeat with `ORBIT_STT_MODEL_DIR` and `ORBIT_STT_SPEECH_DIR` set, and
`cargo test --bin orbit real_model -- --nocapture --test-threads=1`.

**Earlier spike (superseded): choose whisper-rs with CPU-only whisper.cpp and tiny.en for the first English trial in
[#216](https://github.com/Anant/tekt.orbiter/issues/216).** Push-to-talk supplies a complete
utterance on release. A single model file, an existing greedy decoder and an abort callback
fit that job. Accept a native build to avoid maintaining a decoder in Orbiter. Revisit sherpa
if partial results become a requirement, or Candle if shipping native code proves untenable.
English accuracy on names and provider commands still needs validation.

## Comparable configurations

Use the same Whisper tiny.en family to separate runtime choices from model quality.
Build costs and installed size rankings are engineering estimates. The archive sizes below
are published inputs. No timed Orbiter builds or inference runs were made for this decision.
The spike adds **zero** runtime bytes and no Cargo dependencies.

| CPU path | Linux x64 | Windows x64 | macOS arm64 | macOS x64 | Expected installed delta, weights excluded |
| --- | --- | --- | --- | --- | --- |
| [whisper-rs](https://docs.rs/whisper-rs/latest/whisper_rs/) | High cold cost, CMake + C++ + Clang bindings | High, MSVC + CMake, provision libclang for bindgen | High, Xcode + CMake, NEON | High, separate Intel build, portable CPU baseline | Moderate, static ggml + Whisper kernels in executable |
| [sherpa-onnx static](https://github.com/k2-fsa/sherpa-onnx/blob/master/sherpa-onnx/rust/sherpa-onnx-sys/build.rs) | Fetch 25.4 MB + link | Fetch 130.4 MB + link, check MT CRT compatibility | Fetch 23.0 MB + link | Fetch 22.7 MB + link | Likely largest, recognizer plus ONNX Runtime even with unused objects stripped |
| [Candle Whisper](https://github.com/huggingface/candle/tree/main/candle-examples/examples/whisper) | High Rust compile, tensor kernels + tokenizer | High Rust compile + MSVC link | High Rust compile, no Metal | High Rust compile, no Accelerate | Moderate to high, specialized tensor code, tokenizer and decoder linked into app |

Sherpa figures are compressed [v2.0.4 static SDKs](https://github.com/k2-fsa/sherpa-onnx/releases/tag/v2.0.4)
in decimal MB. Cache verified archives per target and version. Building ONNX Runtime from
source would lose that cold-build advantage. Cache Cargo and native outputs by toolchain,
target, lockfile and features. Avoid host-specific CPU flags and optional GPU/OpenMP runtimes.

| Engine | First-use download | Five seconds of speech, warm CPU, after release |
| --- | --- | --- |
| whisper-rs | [GGML tiny.en](https://github.com/ggml-org/whisper.cpp/blob/master/models/README.md), 75 MiB including vocabulary | One encoder window plus greedy decoding. Published tiny encoder alone took 194 ms on M1 (4 threads) and 422 ms on Ryzen 3900X (8 threads). Budget additional time for features and output tokens. |
| sherpa-onnx | [tiny.en archive](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-tiny.en.tar.bz2), 118,071,777 bytes compressed. Extract encoder, decoder and matching tokens. | Offline Whisper still runs after release. INT8 kernels may reduce CPU time, with graph execution per token. No streaming head start in this comparison. |
| Candle | [tiny.en](https://huggingface.co/openai/whisper-tiny.en/tree/main), roughly 151 MB for 37.8M FP32 parameters plus tokenizer and config | Padded encoder plus an application-managed token loop. Highest tuning risk on generic CPU. Check cache reuse and avoid recomputing the full prefix. |

[Encoder timings](https://github.com/ggml-org/whisper.cpp/issues/89) are historical, commit
fcf515d, multilingual tiny. They exclude decode and are **not five-second measurements**.
Whisper can pad short speech to a 30-second window. Dividing a long-file runtime by six
would understate that fixed cost. No comparable end-to-end figures were verified for these
three paths. Use a provisional **1 s warm p95** target for each (real-time factor 0.2).
The pick depends on integration risk, not a claim of speed superiority.

## Phase 1A handoff

1. In [voice_host.rs](../../src-tauri/src/voice_host.rs), replace UnavailableAudio and
   MissingStt through VoiceHost::with_devices. Use WasapiAudioIn first, then LinuxAudioIn
   (PulseAudio/PipeWire) and MacAudioIn (AudioQueue). Keep capability errors, mic consent,
   hotkey mode and the armed kill switch. No screen permissions.
2. Offer a separate explicit model install showing language, source, license, bytes and
   progress. Pin URL, length and SHA-256 in the app. Download to a temporary sibling in
   per-user app data, verify, then atomically publish. Allow cancel, retry and removal.
   Keep the last valid version on failure. Missing, corrupt or offline without weights
   means SttError::Missing and typed Find remains available. Never fetch on press.
3. Implement [voice::Transcriber](../../src-tauri/src/voice/mod.rs) fresh in voice/.
   PushToTalk already closes AudioIn and schedules a bounded session worker. Convert
   mono 16 kHz i16 to f32 by dividing by 32768, without another resampler. Reuse one
   loaded context with per-utterance state. Reject concurrent work while busy. Check
   CancelToken before and after loading and decoding, and wire it to the
   [abort callback](https://docs.rs/whisper-rs/latest/whisper_rs/struct.FullParams.html).
   Stop must never join inference or wait for a context lock. Discard late output.
4. The host currently drops the wait result and wait ends the session on success.
   Move completion after dispatch so cancellation and focus checks still apply.
   Handle Pending at timeout by cancelling. Map silence to NoSpeech and use sanitized
   Engine errors because failures reach session status. Route fixed phrases to search,
   or use the existing guarded dictation insert path. Never submit. Keep optional LLM
   routing off by default with no silent fallback. Keep PCM and text in memory only,
   including diagnostics. No reference-project code was used.

## Release checks for #216

- Compare clean and cached release builds against the same baseline on all four
  [CI runners](../../.github/workflows/ci.yml). Record elapsed seconds, stripped app
  plus runtime library bytes and compressed installer deltas separately. Run cargo deny
  with the chosen features and review native and weight licenses for THIRD_PARTY_LICENSES.
- On Windows inspect recursive imports with dumpbin. Static Whisper and CPU Candle
  should need no engine DLL. Sherpa shared builds require staging the C API and ONNX
  Runtime DLLs in both bundles. Verify provenance and signatures for each PE before
  packaging. Test [Azure Artifact Signing](../../.github/workflows/windows-signed-installer.yml)
  on the app, NSIS and MSI, and verify Tauri updater signatures separately. Smoke-test
  install, offline recognition and upgrade on clean x64 Windows without developer tools.
  Keep weights out of signed installers and updater payloads.
- Feed each adapter the same synthetic five-second spoken command (80,000 samples,
  no microphone or file logging). Fix four threads, English, greedy decoding and CPU
  features. Record hardware, revisions, precision and model hashes. Time release to
  final text including conversion, once after restart and 30 times warm. Report cold,
  median, p95 and command match. Test silence, cancellation during decode, immediate
  restart and absence of stale insertion. Reopen the choice if cancellation fails
  or another engine meets the latency target at comparable accuracy where Whisper misses.
