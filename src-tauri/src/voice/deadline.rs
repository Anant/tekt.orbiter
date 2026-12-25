//! How long transcription may take before it is stopped and reported (#334).
use std::time::Duration;

/// Model load, scheduling and a hosted engine's round trip. This was once the whole limit, so a
/// two-minute recording was given up on after the same eight seconds as a two-second one.
pub const TRANSCRIBE_BASE: Duration = Duration::from_secs(8);

/// The base plus the length of the recording: an engine that keeps up with speech is never cut
/// off, and one that does not is still reported rather than left spinning.
pub fn transcribe_timeout(recorded: Duration) -> Duration {
    TRANSCRIBE_BASE.saturating_add(recorded)
}

/// Length of `samples` at the 16 kHz every `Transcriber` is given.
pub fn recorded(samples: usize) -> Duration {
    Duration::from_millis(samples as u64 / 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_grows_with_the_recording_and_never_falls_below_the_base() {
        assert_eq!(transcribe_timeout(Duration::ZERO), TRANSCRIBE_BASE);
        assert_eq!(
            transcribe_timeout(recorded(32_000)),
            Duration::from_secs(10)
        );
        assert_eq!(
            transcribe_timeout(recorded(120 * 16_000)),
            Duration::from_secs(128)
        );
        assert_eq!(transcribe_timeout(Duration::MAX), Duration::MAX);
    }
}
