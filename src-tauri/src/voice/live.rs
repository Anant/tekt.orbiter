//! Recognition of a recording while it is still being made (#334).
//!
//! Every sample goes in once. The endpointer cuts the recording into utterances: a finished one is
//! recognised once more and kept, and only the one still being spoken is recognised repeatedly.
//! The work after release is therefore the last utterance, not the recording.
use super::endpoint::{Endpointer, MAX_UTTERANCE};
use super::{SttError, Transcriber};
use crate::session::CancelToken;
use std::collections::VecDeque;
use std::ops::Range;

const MS: usize = 16;
/// The least audio worth recognising: 300 ms of speech and the padding before it. Looking 100 ms
/// sooner shows words sooner, but a third of them wrong (`.arkitype/research/local-stt.md`).
const FIRST_LOOK: usize = 400 * MS;
/// New audio between two readings. Readings of nearly the same audio agree on the same mistake.
const NEXT_LOOK: usize = 60 * MS;
/// Quiet this long means the word is finished, so there is nothing left to wait for.
const SETTLED: usize = 200 * MS;

#[derive(Default)]
pub struct Live {
    audio: Vec<i16>,
    vad: Endpointer,
    pending: VecDeque<Range<usize>>,
    kept: Vec<String>,
    /// Start of the open utterance `last` and `tail` belong to.
    reading: Option<usize>,
    /// The previous reading of the open utterance. A word is shown once two readings agree on it:
    /// a single reading of a third of a second is as often "so so" or "twenty" as the word spoken.
    last: Vec<String>,
    /// Length of the recording at that reading.
    last_at: usize,
    settled: bool,
    tail: String,
}

impl Live {
    pub fn heard(&self) -> usize {
        self.audio.len()
    }

    pub fn push(&mut self, samples: &[i16]) {
        self.audio.extend_from_slice(samples);
        let ended = self.vad.push(samples);
        self.pending.extend(ended);
    }

    /// What to show now, or `None` when there is nothing new to recognise. An engine failure is
    /// left for `finish`, which has to report it.
    pub fn read(
        &mut self,
        engine: &dyn Transcriber,
        cancel: &CancelToken,
    ) -> Result<Option<String>, SttError> {
        if !self.pending.is_empty() {
            self.settle(engine, cancel)?;
            return Ok(Some(self.text()));
        }
        let open = self.vad.open();
        if open != self.reading {
            // What was being read turned out to be a knock. Take back anything it put on screen.
            self.reading = open;
            let shown = !self.tail.is_empty();
            self.start_over();
            if shown {
                return Ok(Some(self.text()));
            }
        }
        let Some(start) = open else {
            return Ok(None);
        };
        let now = self.audio.len();
        if now - start < FIRST_LOOK || now - self.last_at < NEXT_LOOK {
            return Ok(None);
        }
        let quiet = self.vad.quiet_for() >= SETTLED;
        if quiet && self.settled {
            return Ok(None);
        }
        self.settled = quiet;
        self.last_at = now;
        let words = without_echo(&recognise(engine, &self.audio[start..], cancel)?);
        let agreed = if quiet {
            words.len()
        } else {
            words
                .iter()
                .zip(&self.last)
                .take_while(|(now, before)| bare(now) == bare(before))
                .count()
        };
        if agreed > 0 {
            self.tail = words[..agreed].join(" ");
            if !quiet {
                // Every early reading ends in a full stop, whatever comes next.
                let cut = self.tail.trim_end_matches(['.', ',', '?', '!']).len();
                self.tail.truncate(cut);
            }
        }
        self.last = words;
        Ok(Some(self.text()))
    }

    /// The whole recording's text.
    pub fn finish(
        mut self,
        engine: &dyn Transcriber,
        cancel: &CancelToken,
    ) -> Result<String, SttError> {
        // Short enough to recognise in one piece. Cutting a command at a hesitation would put a
        // full stop in the middle of it, which the grammar reads as two sentences.
        if self.audio.len() <= MAX_UTTERANCE {
            return engine.transcribe(&self.audio, cancel);
        }
        let last = self.vad.finish();
        self.pending.extend(last);
        self.start_over();
        if self.kept.is_empty() && self.pending.is_empty() {
            // Nothing stood out from the room. The engine may still hear a very quiet voice.
            let whole = 0..self.audio.len();
            self.pending = whole
                .clone()
                .step_by(MAX_UTTERANCE)
                .map(|at| at..(at + MAX_UTTERANCE).min(whole.end))
                .collect();
        }
        self.settle(engine, cancel)?;
        let text = self.text();
        if text.is_empty() {
            return Err(SttError::NoSpeech);
        }
        Ok(text)
    }

    /// Recognises finished utterances in order. One that fails stays queued.
    fn settle(&mut self, engine: &dyn Transcriber, cancel: &CancelToken) -> Result<(), SttError> {
        while let Some(range) = self.pending.front().cloned() {
            let text = recognise(engine, &self.audio[range], cancel)?;
            self.pending.pop_front();
            self.start_over();
            if !text.is_empty() {
                self.kept.push(text);
            }
        }
        Ok(())
    }

    fn start_over(&mut self) {
        self.last.clear();
        self.tail.clear();
        self.settled = false;
    }

    fn text(&self) -> String {
        let mut parts: Vec<&str> = self.kept.iter().map(String::as_str).collect();
        if !self.tail.is_empty() {
            parts.push(&self.tail);
        }
        parts.join(" ")
    }
}

/// One utterance. Hearing no words in it is an answer, not a failure of the recording.
fn recognise(
    engine: &dyn Transcriber,
    samples: &[i16],
    cancel: &CancelToken,
) -> Result<String, SttError> {
    cancel.check().map_err(|_| SttError::Cancelled)?;
    match engine.transcribe(samples, cancel) {
        Ok(text) => Ok(text.trim().to_string()),
        Err(SttError::NoSpeech) => Ok(String::new()),
        Err(error) => Err(error),
    }
}

fn bare(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Half a word is often read as the word several times over. Only live text is cleaned: in the
/// final text a repeated word may have been said.
fn without_echo(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    words.dedup_by(|next, kept| bare(next) == bare(kept));
    words
}

#[cfg(test)]
mod tests {
    use super::super::endpoint::tests::tone;
    use super::*;
    use std::sync::Mutex;

    /// Answers from a script and records how much audio each call was given.
    #[derive(Default)]
    struct Script {
        says: Mutex<VecDeque<Result<&'static str, SttError>>>,
        calls: Mutex<Vec<usize>>,
    }

    impl Script {
        fn new(says: impl IntoIterator<Item = Result<&'static str, SttError>>) -> Self {
            Self {
                says: Mutex::new(says.into_iter().collect()),
                calls: Mutex::default(),
            }
        }

        fn calls(&self) -> Vec<usize> {
            self.calls.lock().unwrap().iter().map(|n| n / MS).collect()
        }
    }

    impl Transcriber for Script {
        fn transcribe(&self, samples: &[i16], _: &CancelToken) -> Result<String, SttError> {
            self.calls.lock().unwrap().push(samples.len());
            let next = self.says.lock().unwrap().pop_front();
            next.unwrap_or(Err(SttError::NoSpeech)).map(str::to_string)
        }
    }

    fn speech(ms: usize) -> Vec<i16> {
        tone(ms, -25.0)
    }

    fn quiet(ms: usize) -> Vec<i16> {
        tone(ms, -65.0)
    }

    #[test]
    fn the_first_reading_happens_300_ms_into_speech_and_the_next_60_ms_later() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([Ok("Open."), Ok("Open my")]);
        live.push(&quiet(500));
        live.push(&speech(280));
        assert_eq!(live.read(&engine, &token), Ok(None));
        live.push(&speech(20));
        // Read, but not yet agreed on.
        assert_eq!(live.read(&engine, &token), Ok(Some(String::new())));
        live.push(&speech(40));
        assert_eq!(live.read(&engine, &token), Ok(None));
        live.push(&speech(20));
        assert_eq!(live.read(&engine, &token), Ok(Some("Open".into())));
        assert_eq!(engine.calls(), [400, 460]);
    }

    #[test]
    fn guesses_and_echoes_are_not_shown_and_a_lost_reading_does_not_blank_the_text() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([
            Ok("Twenty."),
            Ok("Open open open."),
            Ok("open my"),
            Err(SttError::NoSpeech),
            Ok("Open my marketing"),
            Ok("Open my marketing plan."),
        ]);
        live.push(&quiet(500));
        let mut shown = Vec::new();
        for _ in 0..6 {
            live.push(&speech(300));
            shown.push(live.read(&engine, &token).unwrap().unwrap());
        }
        assert_eq!(shown, ["", "", "open", "open", "open", "Open my marketing"]);
    }

    #[test]
    fn a_pause_settles_the_words_once_and_then_costs_nothing() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([Ok("Stop.")]);
        live.push(&quiet(200));
        live.push(&speech(400));
        live.push(&quiet(200));
        assert_eq!(live.read(&engine, &token), Ok(Some("Stop.".into())));
        live.push(&quiet(100));
        assert_eq!(live.read(&engine, &token), Ok(None));
        assert_eq!(engine.calls().len(), 1);
    }

    #[test]
    fn words_read_into_a_knock_are_taken_back() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([Ok("Oh.")]);
        live.push(&quiet(500));
        live.push(&tone(60, -20.0));
        live.push(&quiet(260));
        assert_eq!(live.read(&engine, &token), Ok(Some("Oh.".into())));
        live.push(&quiet(500));
        assert_eq!(live.read(&engine, &token), Ok(Some(String::new())));
        assert_eq!(live.read(&engine, &token), Ok(None));
    }

    #[test]
    fn finished_utterances_are_kept_and_never_recognised_again() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([Ok("First part."), Ok("Second"), Ok("Second part.")]);
        live.push(&speech(9_000));
        live.push(&quiet(1_000));
        assert_eq!(live.read(&engine, &token), Ok(Some("First part.".into())));
        assert_eq!(live.read(&engine, &token), Ok(None));
        live.push(&speech(6_000));
        live.read(&engine, &token).unwrap();
        assert_eq!(
            live.finish(&engine, &token),
            Ok("First part. Second part.".into())
        );
        assert_eq!(engine.calls(), [9_300, 6_100, 6_100]);
    }

    #[test]
    fn a_short_recording_is_recognised_whole_even_across_a_pause() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([Ok("Open my plan."), Ok("Open my plan in ChatGPT.")]);
        live.push(&speech(900));
        live.push(&quiet(800));
        live.read(&engine, &token).unwrap();
        live.push(&speech(700));
        assert_eq!(
            live.finish(&engine, &token),
            Ok("Open my plan in ChatGPT.".into())
        );
        assert_eq!(engine.calls().last(), Some(&2_400));
    }

    #[test]
    fn a_two_minute_recording_reaches_the_engine_only_in_short_pieces() {
        let token = CancelToken::default();
        let every_time = || Script::new((0..40).map(|_| Ok("word")));
        for audio in [speech(120_000), quiet(120_000), vec![0; 120_000 * MS]] {
            let mut live = Live::default();
            live.push(&audio);
            let engine = every_time();
            live.finish(&engine, &token).unwrap();
            let calls = engine.calls();
            assert!(calls.iter().all(|ms| ms * MS <= MAX_UTTERANCE), "{calls:?}");
            assert_eq!(calls.iter().sum::<usize>(), 120_000, "audio was dropped");
        }
    }

    #[test]
    fn speech_released_just_after_a_forced_cut_reaches_the_engine_to_the_last_sample() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([Ok("All of"), Ok("it.")]);
        live.push(&speech(14_980));
        live.push(&tone(20, -30.0));
        live.push(&speech(60));
        assert_eq!(live.finish(&engine, &token), Ok("All of it.".into()));
        assert_eq!(engine.calls(), [14_980, 80]);
    }

    #[test]
    fn a_guess_shown_for_a_last_knock_is_not_in_the_final_text() {
        let (mut live, token) = (Live::default(), CancelToken::default());
        let engine = Script::new([Ok("All of it."), Ok("Oh.")]);
        live.push(&speech(14_000));
        live.push(&quiet(1_500));
        live.read(&engine, &token).unwrap();
        live.push(&tone(60, -20.0));
        live.push(&quiet(260));
        assert_eq!(
            live.read(&engine, &token),
            Ok(Some("All of it. Oh.".into()))
        );
        assert_eq!(live.finish(&engine, &token), Ok("All of it.".into()));
    }

    #[test]
    fn a_failed_utterance_is_retried_at_the_end_and_then_reported() {
        let token = CancelToken::default();
        let broken = || Err(SttError::Engine("lost".into()));
        for (second, expected) in [
            (Ok("First."), Ok("First. Second.".to_string())),
            (broken(), Err(SttError::Engine("lost".into()))),
        ] {
            let mut live = Live::default();
            let engine = Script::new([broken(), second, Ok("Second.")]);
            live.push(&speech(9_000));
            live.push(&quiet(1_000));
            assert!(live.read(&engine, &token).is_err());
            live.push(&speech(6_000));
            assert_eq!(live.finish(&engine, &token), expected);
        }
    }

    #[test]
    fn a_long_recording_without_words_is_no_speech_and_a_stop_wins() {
        let token = CancelToken::default();
        let mut live = Live::default();
        live.push(&speech(20_000));
        assert_eq!(
            live.finish(&Script::default(), &token),
            Err(SttError::NoSpeech)
        );
        let mut live = Live::default();
        live.push(&speech(20_000));
        token.cancel();
        let engine = Script::new([Ok("late")]);
        assert_eq!(live.finish(&engine, &token), Err(SttError::Cancelled));
        assert!(engine.calls().is_empty());
    }
}
