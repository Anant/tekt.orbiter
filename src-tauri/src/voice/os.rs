//! The microphone the voice host opens. `default_audio` is real cpal capture on every desktop
//! target, so a listening session gets 16 kHz mono frames instead of the unavailable stub.

pub use crate::os::AudioIn as Audio;

use crate::voice::cpal_audio::CpalAudio;

/// The microphone for this build. The default input device is used until a named device is set.
pub fn default_audio() -> Box<dyn Audio> {
    Box::new(CpalAudio::new())
}

/// The microphone with this cpal id, or the system default. Opens nothing.
pub fn chosen_audio(id: Option<String>) -> Box<dyn Audio> {
    Box::new(CpalAudio::with_device(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_audio_is_the_cpal_microphone() {
        let _audio = default_audio();
    }
}
