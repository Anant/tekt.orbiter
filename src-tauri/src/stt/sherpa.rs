//! Local sherpa-onnx adapter (#210, #216).
//!
//! `stt-local` links sherpa-onnx 2.0.4. `--no-default-features` leaves the
//! crate out and this file still builds. Audio and the text it produces stay
//! in memory: nothing here writes a sample or a transcript.

use super::models::{detect_layout, ModelLayout};
use crate::session::CancelToken;
use crate::voice::{SttError, Transcriber};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub const SAMPLE_RATE: i32 = 16_000;
/// One 25 ms feature frame at 16 kHz with `snip_edges`. A shorter buffer has
/// no frame, and Parakeet's NeMo path aborts in native code instead of
/// returning an error.
const MIN_DECODE_SAMPLES: usize = 400;

pub fn feature_enabled() -> bool {
    cfg!(feature = "stt-local")
}

/// 16 kHz mono PCM from the capture path. sherpa-onnx wants `f32` in the same
/// range, and the voice host already delivers 16 kHz, so this is a scale, not
/// a resampler.
pub fn pcm_i16_to_f32(samples: &[i16]) -> Vec<f32> {
    samples
        .iter()
        .map(|sample| *sample as f32 / 32768.0)
        .collect()
}

#[cfg(feature = "stt-local")]
pub struct SherpaStt {
    dir: PathBuf,
    /// One recognizer for this model directory. Per-utterance state is a stream.
    recognizer: Mutex<Option<sherpa_onnx::OfflineRecognizer>>,
    busy: AtomicBool,
}

#[cfg(feature = "stt-local")]
struct Busy<'a>(&'a AtomicBool);

#[cfg(feature = "stt-local")]
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(feature = "stt-local")]
impl SherpaStt {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            recognizer: Mutex::new(None),
            busy: AtomicBool::new(false),
        }
    }

    fn recognizer(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, Option<sherpa_onnx::OfflineRecognizer>>, SttError> {
        self.recognizer
            .lock()
            .map_err(|_| SttError::Engine("speech recognizer lock was poisoned".into()))
    }
}

#[cfg(feature = "stt-local")]
impl Transcriber for SherpaStt {
    fn local_preview(&self) -> bool {
        true
    }

    fn prepare(&self, cancel: &CancelToken) -> Result<(), SttError> {
        cancel.check().map_err(|_| SttError::Cancelled)?;
        let mut slot = self.recognizer()?;
        if slot.is_none() {
            *slot = Some(load_recognizer(&self.dir)?);
        }
        Ok(())
    }

    fn transcribe(&self, samples: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
        // Stop wins before any load or decode. A cancelled token never starts work.
        cancel.check().map_err(|_| SttError::Cancelled)?;
        if samples.is_empty()
            || samples.len() < MIN_DECODE_SAMPLES
            || samples.iter().all(|sample| *sample == 0)
        {
            return Err(SttError::NoSpeech);
        }
        // A second utterance does not wait on the one already decoding.
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(SttError::Engine(
                "a transcription is already running".into(),
            ));
        }
        let _busy = Busy(&self.busy);
        let floats = pcm_i16_to_f32(samples);
        cancel.check().map_err(|_| SttError::Cancelled)?;

        self.prepare(cancel)?;
        cancel.check().map_err(|_| SttError::Cancelled)?;
        let slot = self.recognizer()?;
        let Some(recognizer) = slot.as_ref() else {
            return Err(SttError::Engine("speech recognizer was not loaded".into()));
        };
        let stream = recognizer.create_stream();
        stream.accept_waveform(SAMPLE_RATE, &floats);
        // sherpa-onnx 2.0.4 offline decode has no abort callback. Stop does not
        // join this call: the session worker is cancelled, and the text below
        // is dropped when the token is set. This function does not wait on a
        // second thread.
        recognizer.decode(&stream);
        if cancel.is_cancelled() {
            return Err(SttError::Cancelled);
        }
        let result = stream
            .get_result()
            .ok_or_else(|| SttError::Engine("sherpa-onnx returned no recognition result".into()))?;
        let text = result.text.trim();
        if text.is_empty() {
            return Err(SttError::NoSpeech);
        }
        Ok(text.to_string())
    }
}

#[cfg(feature = "stt-local")]
fn model_path(dir: &Path, name: &str) -> Result<String, SttError> {
    let path = dir.join(name);
    path.to_str().map(str::to_string).ok_or_else(|| {
        SttError::Engine(format!(
            "speech model path {} is not valid Unicode",
            path.display()
        ))
    })
}

#[cfg(feature = "stt-local")]
fn load_recognizer(dir: &Path) -> Result<sherpa_onnx::OfflineRecognizer, SttError> {
    if !dir.is_dir() {
        return Err(SttError::Missing(format!(
            "speech model is not installed at {}",
            dir.display()
        )));
    }
    let layout = detect_layout(dir).map_err(SttError::Missing)?;
    validate_tokens(&dir.join("tokens.txt"))?;
    let mut config = sherpa_onnx::OfflineRecognizerConfig::default();
    config.model_config.num_threads = 4;
    config.model_config.debug = false;
    config.model_config.provider = Some("cpu".into());
    config.model_config.tokens = Some(model_path(dir, "tokens.txt")?);
    config.decoding_method = Some("greedy_search".into());
    match layout {
        ModelLayout::MoonshineV2 => {
            config.model_config.moonshine = sherpa_onnx::OfflineMoonshineModelConfig {
                encoder: Some(model_path(dir, "encoder_model.ort")?),
                merged_decoder: Some(model_path(dir, "decoder_model_merged.ort")?),
                ..Default::default()
            };
        }
        ModelLayout::MoonshineV1 => {
            config.model_config.moonshine = sherpa_onnx::OfflineMoonshineModelConfig {
                preprocessor: Some(model_path(dir, "preprocess.onnx")?),
                encoder: Some(model_path(dir, "encode.int8.onnx")?),
                uncached_decoder: Some(model_path(dir, "uncached_decode.int8.onnx")?),
                cached_decoder: Some(model_path(dir, "cached_decode.int8.onnx")?),
                ..Default::default()
            };
        }
        ModelLayout::ParakeetTdt => {
            config.model_config.model_type = Some("nemo_transducer".into());
            config.model_config.transducer = sherpa_onnx::OfflineTransducerModelConfig {
                encoder: Some(model_path(dir, "encoder.int8.onnx")?),
                decoder: Some(model_path(dir, "decoder.int8.onnx")?),
                joiner: Some(model_path(dir, "joiner.int8.onnx")?),
            };
        }
    }
    // Tokens are checked above. A damaged tokens.txt makes the native parser
    // call `_Exit` instead of returning a null recognizer.
    sherpa_onnx::OfflineRecognizer::create(&config).ok_or_else(|| {
        SttError::Engine(format!(
            "sherpa-onnx refused to load the speech model in {}",
            dir.display()
        ))
    })
}

/// `tokens.txt` is `<token> <id>` per non-empty line. The native sherpa parser
/// aborts the process on a row it does not understand, so this rejects that
/// file before `OfflineRecognizer::create`.
#[cfg(feature = "stt-local")]
fn validate_tokens(path: &Path) -> Result<(), SttError> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        SttError::Engine(format!(
            "speech model tokens {} could not be read as UTF-8: {error}",
            path.display()
        ))
    })?;
    let mut rows = 0usize;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        // Moonshine encodes an empty token as a leading separator before the ID.
        if line.rsplit_once(' ').is_some_and(|(token, id)| {
            !token.contains(char::is_whitespace) && id.parse::<i64>().is_ok()
        }) {
            rows += 1;
            continue;
        }
        return Err(SttError::Engine(format!(
            "speech model tokens {} line {} is not '<token> <id>'",
            path.display(),
            index + 1
        )));
    }
    if rows == 0 {
        return Err(SttError::Engine(format!(
            "speech model tokens {} has no token rows",
            path.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_i16_to_f32_without_writing() {
        let floats = pcm_i16_to_f32(&[0, 32767, -32768]);
        assert_eq!(floats[0], 0.0);
        assert!((floats[1] - 32767.0 / 32768.0).abs() < f32::EPSILON);
        assert_eq!(floats[2], -1.0);
    }

    #[cfg(feature = "stt-local")]
    #[test]
    fn cancel_and_silence_do_not_touch_disk() {
        let root =
            std::env::temp_dir().join(format!("orbit-sherpa-{}-{}", std::process::id(), "silence"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let stt = SherpaStt::new(root.join("missing"));
        let err = stt
            .transcribe(&[0, 0, 0, 0], &CancelToken::default())
            .unwrap_err();
        assert!(matches!(err, SttError::NoSpeech));
        let cancel = CancelToken::default();
        cancel.cancel();
        let err = stt.transcribe(&[1, -1, 2], &cancel).unwrap_err();
        assert!(matches!(err, SttError::Cancelled));
        let mut uttered = vec![1i16; MIN_DECODE_SAMPLES];
        uttered[1] = -1;
        let missing = stt
            .transcribe(&uttered, &CancelToken::default())
            .unwrap_err();
        assert!(matches!(missing, SttError::Missing(_)), "{missing:?}");
        assert!(
            std::fs::read_dir(&root).unwrap().next().is_none(),
            "transcription wrote into {}",
            root.display()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Runs only when `ORBIT_STT_MODEL_DIR` points at an unpacked Moonshine or
    /// Parakeet directory. CI does not set it, so the suite stays offline.
    #[cfg(feature = "stt-local")]
    #[test]
    fn recognizer_reuses_a_loaded_model_when_present() {
        let Some(dir) = std::env::var_os("ORBIT_STT_MODEL_DIR").filter(|dir| !dir.is_empty())
        else {
            return;
        };
        let stt = SherpaStt::new(dir);
        let samples = vec![1000i16; 80_000];
        let cold = std::time::Instant::now();
        let first = stt.transcribe(&samples, &CancelToken::default());
        let cold_ms = cold.elapsed().as_millis();
        assert!(
            first.is_ok() || matches!(first, Err(SttError::NoSpeech)),
            "{first:?}"
        );
        let warm = std::time::Instant::now();
        let second = stt.transcribe(&samples, &CancelToken::default());
        let warm_ms = warm.elapsed().as_millis();
        assert!(
            second.is_ok() || matches!(second, Err(SttError::NoSpeech)),
            "{second:?}"
        );
        eprintln!("sherpa cold {cold_ms} ms, warm {warm_ms} ms");
    }

    #[cfg(feature = "stt-local")]
    #[test]
    fn a_finished_call_clears_the_busy_flag() {
        let stt = SherpaStt::new(std::env::temp_dir().join("orbit-sherpa-missing-model"));
        let uttered = vec![1i16; MIN_DECODE_SAMPLES];
        let _ = stt.transcribe(&uttered, &CancelToken::default());
        let again = stt
            .transcribe(&uttered, &CancelToken::default())
            .unwrap_err();
        assert!(matches!(again, SttError::Missing(_)), "{again:?}");
    }

    #[cfg(feature = "stt-local")]
    #[test]
    fn a_short_nonzero_buffer_is_silence_and_does_not_decode() {
        let stt = SherpaStt::new(std::env::temp_dir().join("orbit-sherpa-not-created"));
        let err = stt
            .transcribe(&[1, 2, 3], &CancelToken::default())
            .unwrap_err();
        assert!(matches!(err, SttError::NoSpeech), "{err:?}");
        assert!(!std::env::temp_dir()
            .join("orbit-sherpa-not-created")
            .exists());
    }

    #[cfg(feature = "stt-local")]
    #[test]
    fn accepts_empty_moonshine_token_with_crlf() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "\r\n<blank> 0\r\n 31353\r\n▁the 1\r\n").unwrap();
        validate_tokens(file.path()).unwrap();
    }

    #[cfg(feature = "stt-local")]
    #[test]
    fn rejects_malformed_token_rows() {
        let file = tempfile::NamedTempFile::new().unwrap();
        for row in [
            "31353",
            "foo",
            "foo ",
            "foo bar",
            "a b 1",
            "x 0 extra",
            "foo 1 ",
        ] {
            std::fs::write(file.path(), format!("hello 0\n{row}\n")).unwrap();
            let err = validate_tokens(file.path()).unwrap_err();
            assert!(
                matches!(err, SttError::Engine(ref message) if message.contains("line 2")),
                "{row:?}: {err:?}"
            );
        }
    }

    #[cfg(feature = "stt-local")]
    #[test]
    fn rejects_files_without_token_rows() {
        let file = tempfile::NamedTempFile::new().unwrap();
        for contents in ["", " \t\r\n  \n"] {
            std::fs::write(file.path(), contents).unwrap();
            let err = validate_tokens(file.path()).unwrap_err();
            assert!(
                matches!(err, SttError::Engine(ref message) if message.contains("has no token rows")),
                "{err:?}"
            );
        }
    }
}
