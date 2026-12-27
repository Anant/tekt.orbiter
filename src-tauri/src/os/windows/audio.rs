//! Windows microphone: how WASAPI's answers become `AudioError`s and a capability row. The
//! decisions live here, compiled and tested on every target; `wasapi.rs` is the thin cpal glue
//! that only builds on Windows.
//!
//! Written fresh for #214; nothing here is taken from `opendive`.

use crate::os::{AudioError, AudioIn, CapabilityState, CapabilityStatus};

/// The backend the capability row names.
pub const BACKEND: &str = "WASAPI shared mode (cpal)";

/// The Windows microphone adapter, on Windows; `None` elsewhere, like `report()`.
pub fn audio_in() -> Option<Box<dyn AudioIn>> {
    #[cfg(target_os = "windows")]
    {
        Some(Box::new(super::wasapi::WasapiAudioIn))
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// cpal's error kinds, mirrored so the mapping is testable where cpal is not compiled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    DeviceBusy,
    DeviceChanged,
    DeviceNotAvailable,
    HostUnavailable,
    PermissionDenied,
    RealtimeDenied,
    StreamInvalidated,
    UnsupportedConfig,
    Xrun,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Opening,
    Streaming,
}

/// `E_ACCESSDENIED`, as cpal renders it through `std::io::Error` ("… (os error -2147024891)") or
/// as the HRESULT itself. Windows answers this when Settings › Privacy & security › Microphone
/// blocks desktop apps, and cpal files it under `BackendError`, so the code is the only signal.
/// The message text is localised and is never matched.
const ACCESS_DENIED: [&str; 2] = ["-2147024891", "0x80070005"];
/// `E_NOTFOUND` / `ERROR_NOT_FOUND`: no endpoint for the default capture role.
const NOT_FOUND: [&str; 2] = ["-2147023728", "0x80070490"];

/// What a cpal error means for a listening session. `None` for the ones that are not fatal: an
/// overrun is a glitch the frame counter already shows, a reroute to the new default device keeps
/// the stream alive, and a refused real-time priority still records.
///
/// cpal 0.18.2 WASAPI does **not** emit `DeviceChanged` when Windows switches the default
/// microphone. `default_device_change_error` sends `StreamInvalidated` when a replacement default
/// endpoint still exists, and `DeviceNotAvailable` when none exists. cpal does not move the open
/// audio client, so `StreamInvalidated` is recovered by reopening, not by treating it as loss.
pub fn classify(kind: Kind, message: &str, phase: Phase) -> Option<AudioError> {
    let lower = message.to_ascii_lowercase();
    let has = |codes: [&str; 2]| codes.iter().any(|c| lower.contains(c));
    if kind == Kind::PermissionDenied || has(ACCESS_DENIED) {
        return Some(AudioError::PermissionDenied);
    }
    Some(match (kind, phase) {
        (Kind::Xrun | Kind::DeviceChanged | Kind::RealtimeDenied, _) => return None,
        (Kind::StreamInvalidated, Phase::Streaming) => return None,
        (Kind::DeviceNotAvailable, Phase::Opening) => AudioError::NoDevice,
        (_, Phase::Opening) if has(NOT_FOUND) => AudioError::NoDevice,
        (Kind::DeviceNotAvailable, Phase::Streaming) => AudioError::DeviceLost,
        (Kind::DeviceBusy, _) => AudioError::Busy,
        (Kind::UnsupportedConfig, _) => AudioError::Format(format!("WASAPI: {message}")),
        (Kind::HostUnavailable, _) => AudioError::Backend(format!(
            "the Windows Audio service is not running: {message}"
        )),
        (kind, _) => AudioError::Backend(format!("WASAPI {kind:?}: {message}")),
    })
}

/// What the streaming error callback should tell the reader. Reopening happens on the reader,
/// never inside the cpal callback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamSignal {
    Ignore,
    Reopen,
    Fatal(AudioError),
}

/// Classify a mid-stream cpal notification. `StreamInvalidated` asks for a reopen; it is not
/// `DeviceLost` while a replacement default endpoint may still exist.
pub fn stream_signal(kind: Kind, message: &str) -> StreamSignal {
    if kind == Kind::StreamInvalidated {
        if classify(kind, message, Phase::Streaming) == Some(AudioError::PermissionDenied) {
            return StreamSignal::Fatal(AudioError::PermissionDenied);
        }
        return StreamSignal::Reopen;
    }
    match classify(kind, message, Phase::Streaming) {
        Some(e) => StreamSignal::Fatal(e),
        None => StreamSignal::Ignore,
    }
}

/// A failed reopen after the session was already running. No default endpoint is `DeviceLost`,
/// not `NoDevice`: listening had started. Privacy and format errors keep their names.
pub fn after_reopen_error(error: AudioError) -> AudioError {
    match error {
        AudioError::NoDevice => AudioError::DeviceLost,
        other => other,
    }
}

/// Apply a streaming notification on the reader thread. `reopen` returns the new mix format
/// `(sample_rate, channels)` after the replacement default endpoint is open.
pub fn follow_default_device(
    signal: StreamSignal,
    tx: &mut crate::os::pcm::FrameTx,
    reopen: impl FnOnce() -> Result<(u32, u16), AudioError>,
) -> Result<(), AudioError> {
    match signal {
        StreamSignal::Ignore => Ok(()),
        StreamSignal::Fatal(e) => Err(e),
        StreamSignal::Reopen => {
            let (rate, channels) = reopen().map_err(after_reopen_error)?;
            tx.retune(rate, channels)
        }
    }
}

/// The capability row before anything has been tried. The microphone is opened only when the
/// user starts listening, never to fill in a report, so until then it is honestly unknown.
pub fn status_unprobed() -> CapabilityStatus {
    CapabilityStatus::unknown(
        "the microphone is checked when listening starts",
        BACKEND,
        "typed Find",
    )
}

/// The capability row after a real `open()`.
pub fn status_after_open(result: Result<(), &AudioError>) -> CapabilityStatus {
    let row = |state, reason, fallback| CapabilityStatus {
        state,
        reason,
        backend: BACKEND,
        fallback,
    };
    match result {
        Ok(()) => row(CapabilityState::Available, "the microphone opened", None),
        Err(AudioError::NoDevice) => row(
            CapabilityState::Missing,
            "Windows reports no microphone",
            Some("connect a microphone, or use typed Find"),
        ),
        Err(AudioError::PermissionDenied) => row(
            CapabilityState::Denied,
            "Windows privacy settings block microphone access for desktop apps",
            Some("allow it in Settings › Privacy & security › Microphone, or use typed Find"),
        ),
        Err(AudioError::Busy) => row(
            CapabilityState::Unknown,
            "another application holds the microphone exclusively",
            Some("close that application, or use typed Find"),
        ),
        Err(_) => row(
            CapabilityState::Unknown,
            "the microphone could not be opened",
            Some("typed Find"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Phase::{Opening, Streaming};

    #[test]
    fn no_default_endpoint_is_a_named_no_device_error() {
        assert_eq!(
            classify(
                Kind::DeviceNotAvailable,
                "Default device not found",
                Opening
            ),
            Some(AudioError::NoDevice)
        );
        assert_eq!(
            classify(
                Kind::Other,
                "Element not found. (os error -2147023728)",
                Opening
            ),
            Some(AudioError::NoDevice)
        );
    }

    #[test]
    fn privacy_block_is_a_named_permission_error_in_any_language() {
        for message in [
            "Failed to build audio client: Access is denied. (os error -2147024891)",
            "Zugriff verweigert (os error -2147024891)",
            "HRESULT(0x80070005)",
        ] {
            for phase in [Opening, Streaming] {
                assert_eq!(
                    classify(Kind::Other, message, phase),
                    Some(AudioError::PermissionDenied),
                    "{message}"
                );
            }
        }
        assert_eq!(
            classify(Kind::PermissionDenied, "", Opening),
            Some(AudioError::PermissionDenied)
        );
    }

    #[test]
    fn a_device_that_vanishes_mid_stream_is_lost_not_missing() {
        assert_eq!(
            classify(Kind::DeviceNotAvailable, "", Streaming),
            Some(AudioError::DeviceLost)
        );
        assert_eq!(
            stream_signal(Kind::DeviceNotAvailable, ""),
            StreamSignal::Fatal(AudioError::DeviceLost)
        );
    }

    /// cpal 0.18.2 WASAPI reports a default-microphone switch as `StreamInvalidated`, not
    /// `DeviceChanged`. That notification must reopen, not abort the session.
    #[test]
    fn stream_invalidated_asks_to_reopen_rather_than_losing_the_device() {
        assert_eq!(classify(Kind::StreamInvalidated, "", Streaming), None);
        assert_eq!(
            stream_signal(Kind::StreamInvalidated, ""),
            StreamSignal::Reopen
        );
        assert_ne!(
            stream_signal(Kind::StreamInvalidated, ""),
            StreamSignal::Fatal(AudioError::DeviceLost)
        );
        // DeviceChanged stays a no-op: it is not what the locked WASAPI backend sends.
        assert_eq!(stream_signal(Kind::DeviceChanged, ""), StreamSignal::Ignore);
    }

    #[test]
    fn stream_invalidated_reopens_and_retunes_without_resetting_the_timeline() {
        use crate::os::pcm::{pipe, Converter};
        use std::time::Duration;

        let (mut tx, mut rx) = pipe(Converter::new(48_000, 2).unwrap(), 16);
        tx.push(&vec![0.15; 9_600]);
        let first = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        let mut cursor = first.first_sample + first.samples.len() as u64;
        while let Ok(Some(frame)) = rx.next_frame(Duration::ZERO) {
            cursor = frame.first_sample + frame.samples.len() as u64;
        }
        assert!(cursor > 0);

        follow_default_device(stream_signal(Kind::StreamInvalidated, ""), &mut tx, || {
            Ok((16_000, 1))
        })
        .unwrap();
        tx.push(&[0.25; 320]);
        let next = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        assert!(
            next.first_sample >= cursor,
            "first_sample restarted at {}",
            next.first_sample
        );
        assert_ne!(next.first_sample, 0);
    }

    #[test]
    fn reopen_without_a_replacement_default_is_device_lost() {
        use crate::os::pcm::{pipe, Converter};

        let (mut tx, _rx) = pipe(Converter::new(48_000, 1).unwrap(), 4);
        assert_eq!(
            follow_default_device(StreamSignal::Reopen, &mut tx, || Err(AudioError::NoDevice)),
            Err(AudioError::DeviceLost)
        );
        assert_eq!(
            after_reopen_error(AudioError::NoDevice),
            AudioError::DeviceLost
        );
        assert_eq!(
            after_reopen_error(AudioError::PermissionDenied),
            AudioError::PermissionDenied
        );
        assert_eq!(
            follow_default_device(stream_signal(Kind::DeviceNotAvailable, ""), &mut tx, || {
                panic!("DeviceNotAvailable must not reopen")
            }),
            Err(AudioError::DeviceLost)
        );
    }

    #[test]
    fn glitches_and_reroutes_do_not_end_the_session() {
        for kind in [Kind::Xrun, Kind::DeviceChanged, Kind::RealtimeDenied] {
            assert_eq!(classify(kind, "", Streaming), None, "{kind:?}");
        }
    }

    #[test]
    fn anything_else_fails_loudly_naming_what_moved() {
        assert_eq!(
            classify(Kind::DeviceBusy, "", Opening),
            Some(AudioError::Busy)
        );
        assert!(matches!(
            classify(Kind::UnsupportedConfig, "no 24-bit", Opening),
            Some(AudioError::Format(m)) if m.contains("no 24-bit")
        ));
        assert!(matches!(
            classify(Kind::HostUnavailable, "AUDCLNT_E_SERVICE_NOT_RUNNING", Opening),
            Some(AudioError::Backend(m)) if m.contains("Windows Audio service")
        ));
        assert!(matches!(
            classify(Kind::Other, "something new", Streaming),
            Some(AudioError::Backend(m)) if m.contains("something new") && m.contains("Other")
        ));
    }

    #[test]
    fn the_capability_row_follows_what_open_said() {
        assert_eq!(status_unprobed().state, CapabilityState::Unknown);
        assert!(status_after_open(Ok(())).is_available());
        assert_eq!(status_after_open(Ok(())).fallback, None);
        let missing = status_after_open(Err(&AudioError::NoDevice));
        assert_eq!(missing.state, CapabilityState::Missing);
        let denied = status_after_open(Err(&AudioError::PermissionDenied));
        assert_eq!(denied.state, CapabilityState::Denied);
        assert!(denied.fallback.unwrap().contains("Privacy"));
        for e in [AudioError::Busy, AudioError::Closed, AudioError::DeviceLost] {
            let s = status_after_open(Err(&e));
            assert!(!s.is_available() && s.fallback.is_some(), "{e:?}");
            assert_eq!(s.backend, BACKEND);
        }
    }

    /// The in-memory guarantee (principle: transient audio is never persisted), enforced on the
    /// code that touches samples: no file, log, print or serialiser anywhere in the capture path,
    /// and samples reach nothing outside `os/` and `voice/`.
    #[test]
    fn audio_never_leaves_memory() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let capture_path = ["os/pcm.rs", "os/windows/audio.rs", "os/windows/wasapi.rs"];
        let forbidden = [
            "std::fs",
            "File::",
            "OpenOptions",
            "tempfile",
            "println!",
            "eprintln!",
            "print!(",
            "dbg!",
            "log::",
            "tracing",
            "serde",
            "Serialize",
            "std::io::Write",
            "write_all",
            "crate::store",
            "crate::workspace_api",
            "crate::index",
            "crate::service",
        ];
        for rel in capture_path {
            let text = std::fs::read_to_string(src.join(rel)).unwrap();
            // Tests sit at the bottom of each file and may read files, as this one does.
            let code = text.split("#[cfg(test)]").next().unwrap();
            for bad in forbidden {
                assert!(!code.contains(bad), "{rel} mentions {bad}");
            }
        }
        let mut stack = vec![src.clone()];
        while let Some(p) = stack.pop() {
            if p.is_dir() {
                stack.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            let rel = p
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with("os/") || rel.starts_with("voice/") || !rel.ends_with(".rs") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            for name in ["AudioFrame", "AudioStream", "os::pcm", "next_frame"] {
                assert!(!text.contains(name), "{rel} handles audio ({name})");
            }
        }
    }

    /// Workspace, sync, export and the import report are all serde JSON. A frame that cannot be
    /// serialised cannot be written into any of them by accident.
    #[test]
    // The borrow picks between the two probes; it is the whole point.
    #[allow(clippy::needless_borrow)]
    fn an_audio_frame_cannot_be_serialised() {
        use std::marker::PhantomData;
        struct Probe<T>(PhantomData<T>);
        trait Serialisable {
            fn serialisable(&self) -> bool {
                true
            }
        }
        impl<T: serde::Serialize> Serialisable for Probe<T> {}
        trait NotSerialisable {
            fn serialisable(&self) -> bool {
                false
            }
        }
        impl<T> NotSerialisable for &Probe<T> {}
        assert!((&Probe::<crate::os::CapabilityStatus>(PhantomData)).serialisable());
        assert!(!(&Probe::<crate::os::AudioFrame>(PhantomData)).serialisable());
    }

    #[test]
    fn only_windows_gets_an_adapter() {
        assert_eq!(audio_in().is_some(), cfg!(target_os = "windows"));
    }
}
