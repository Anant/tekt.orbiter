//! The microphone the voice host opens. `default_audio` is real cpal capture on every desktop
//! target, so a listening session gets 16 kHz mono frames instead of the unavailable stub.

pub use crate::os::AudioIn as Audio;

use crate::voice::cpal_audio::CpalAudio;

/// The microphone for this build. The default input device is used until a named device is set.
pub fn default_audio() -> Box<dyn Audio> {
    Box::new(CpalAudio::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_audio_is_the_cpal_microphone() {
        let _audio = default_audio();
    }
}
