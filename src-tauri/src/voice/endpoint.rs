//! Voice-activity endpointing (#334): where speech starts, and where an utterance ends.
//!
//! Works on frame loudness against a noise floor it learns, so it needs no model, no download and
//! no consent. It only decides where to cut. Audio it hears as quiet still reaches the final pass
//! of a short recording.
use super::{frame_dbfs, SILENCE_DBFS};
use std::ops::Range;

const MS: usize = 16;
const FRAME: usize = 20 * MS;
/// Kept before the first loud frame, so a soft consonant is not cut off.
const PAD: usize = 100 * MS;
/// Two frames open an utterance. A single one is a click.
const ONSET_FRAMES: usize = 2;
/// Less loud audio than this in a whole utterance is a key press or a knock, not a word.
const MIN_VOICED_FRAMES: usize = 5;
const PAUSE: usize = 600 * MS;
/// Past this length a shorter pause is enough, so a long sentence is cut between words.
const RELAX_AFTER: usize = 10_000 * MS;
const SHORT_PAUSE: usize = 200 * MS;
/// No utterance is longer than this. Moonshine and Parakeet are trained on short ones: Moonshine
/// tiny took 27 s over a 53 s recording and returned a loop of repeated words for a 134 s one.
pub const MAX_UTTERANCE: usize = 15_000 * MS;
/// Where a forced cut looks for its quietest frame.
const CUT_SEARCH: usize = 3_000 * MS;

const MARGIN_DB: f32 = 10.0;
const FLOOR_MIN: f32 = -70.0;
/// Highest floor believed. A louder room is heard as speech throughout and cut at
/// `MAX_UTTERANCE`, which costs time but loses no words.
const FLOOR_MAX: f32 = -45.0;
/// The first frame may already be speech, so it cannot set the floor higher than this.
const FIRST_FLOOR_MAX: f32 = -50.0;
/// 3 dB a second. Gaps between syllables pull the floor back down faster than speech lifts it.
const FLOOR_RISE_DB: f32 = 0.06;

struct Open {
    start: usize,
    /// Loudness of every frame from `heard_from` on.
    levels: Vec<f32>,
    heard_from: usize,
    voiced: usize,
    last_voiced: usize,
    /// Began at a forced cut, in the middle of speech already known to be speech. However little is
    /// left of it is the end of a word, not a knock.
    continues: bool,
}

#[derive(Default)]
pub struct Endpointer {
    carry: Vec<i16>,
    at: usize,
    cut: usize,
    floor: Option<f32>,
    run: usize,
    open: Option<Open>,
}

impl Endpointer {
    /// Takes the next samples of the recording and returns the utterances they finished, as
    /// ranges into it, in order and never overlapping.
    pub fn push(&mut self, samples: &[i16]) -> Vec<Range<usize>> {
        self.carry.extend_from_slice(samples);
        let whole = self.carry.len() / FRAME * FRAME;
        let frames: Vec<i16> = self.carry.drain(..whole).collect();
        frames
            .chunks_exact(FRAME)
            .filter_map(|frame| self.step(frame_dbfs(frame)))
            .collect()
    }

    /// Ends the recording. Whatever is open is its last utterance.
    pub fn finish(&mut self) -> Option<Range<usize>> {
        let end = self.at + self.carry.len();
        self.open.take().and_then(|open| spoken(&open, end))
    }

    /// Where the utterance being spoken started, padding included.
    pub fn open(&self) -> Option<usize> {
        self.open.as_ref().map(|open| open.start)
    }

    /// Samples since the last loud frame of the open utterance.
    pub fn quiet_for(&self) -> usize {
        self.open
            .as_ref()
            .map_or(0, |open| self.at - open.last_voiced)
    }

    fn step(&mut self, level: f32) -> Option<Range<usize>> {
        let frame = self.at;
        self.at += FRAME;
        let voiced = self.is_voiced(level);
        let threshold = self.threshold();
        let Some(open) = &mut self.open else {
            self.run = if voiced { self.run + 1 } else { 0 };
            if self.run == ONSET_FRAMES {
                self.run = 0;
                let onset = self.at - ONSET_FRAMES * FRAME;
                self.open = Some(Open {
                    start: onset.saturating_sub(PAD).max(self.cut),
                    levels: vec![level; ONSET_FRAMES],
                    heard_from: onset,
                    voiced: ONSET_FRAMES,
                    last_voiced: self.at,
                    continues: false,
                });
            }
            return None;
        };
        open.levels.push(level);
        if voiced {
            open.voiced += 1;
            open.last_voiced = self.at;
        }
        let length = self.at - open.start;
        let pause = if length >= RELAX_AFTER {
            SHORT_PAUSE
        } else {
            PAUSE
        };
        if self.at - open.last_voiced >= pause {
            // Half the pause goes to each side.
            let end = open.last_voiced + pause / 2;
            self.cut = end;
            return self.open.take().and_then(|open| spoken(&open, end));
        }
        if length < MAX_UTTERANCE {
            return None;
        }
        let from = (frame - CUT_SEARCH - open.heard_from) / FRAME;
        let quietest = (from..open.levels.len())
            .min_by(|&a, &b| open.levels[a].total_cmp(&open.levels[b]))
            .unwrap_or(from);
        let end = open.heard_from + quietest * FRAME;
        let levels = open.levels.split_off(quietest);
        let loud = |level: &f32| *level >= threshold;
        let rest = Open {
            start: end,
            heard_from: end,
            voiced: levels.iter().filter(|level| loud(level)).count(),
            last_voiced: end + levels.iter().rposition(loud).map_or(0, |i| (i + 1) * FRAME),
            levels,
            continues: true,
        };
        self.cut = end;
        self.open.replace(rest).and_then(|open| spoken(&open, end))
    }

    fn threshold(&self) -> f32 {
        self.floor.unwrap_or(FLOOR_MIN) + MARGIN_DB
    }

    fn is_voiced(&mut self, level: f32) -> bool {
        // A device that is still starting delivers zeros. They say nothing about the room.
        if level <= SILENCE_DBFS {
            return false;
        }
        let floor = *self
            .floor
            .get_or_insert(level.clamp(FLOOR_MIN, FIRST_FLOOR_MAX));
        let voiced = level >= floor + MARGIN_DB;
        let next = if level < floor {
            (floor + level) / 2.0
        } else {
            floor + FLOOR_RISE_DB
        };
        self.floor = Some(next.clamp(FLOOR_MIN, FLOOR_MAX));
        voiced
    }
}

fn spoken(open: &Open, end: usize) -> Option<Range<usize>> {
    let least = if open.continues { 1 } else { MIN_VOICED_FRAMES };
    (open.voiced >= least).then_some(open.start..end)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A square wave, so every frame has exactly this loudness.
    pub fn tone(ms: usize, dbfs: f32) -> Vec<i16> {
        let peak = (32_768.0 * 10f32.powf(dbfs / 20.0)) as i16;
        (0..ms * MS)
            .map(|i| if i / 8 % 2 == 0 { peak } else { -peak })
            .collect()
    }

    fn heard(parts: &[Vec<i16>]) -> Vec<Range<usize>> {
        let mut vad = Endpointer::default();
        let mut cuts = vad.push(&parts.concat());
        cuts.extend(vad.finish());
        cuts
    }

    fn ms(range: &Range<usize>) -> (usize, usize) {
        (range.start / MS, range.end / MS)
    }

    #[test]
    fn a_pause_ends_an_utterance_and_a_breath_does_not() {
        let cuts = heard(&[
            tone(500, -65.0),
            tone(800, -25.0),
            tone(400, -65.0),
            tone(800, -25.0),
            tone(1_000, -65.0),
            tone(600, -25.0),
        ]);
        assert_eq!(
            cuts.iter().map(ms).collect::<Vec<_>>(),
            vec![(400, 2_800), (3_400, 4_100)]
        );
    }

    #[test]
    fn speech_is_noticed_within_two_frames() {
        let mut vad = Endpointer::default();
        vad.push(&tone(500, -65.0));
        assert_eq!(vad.open(), None);
        vad.push(&tone(20, -25.0));
        assert_eq!(vad.open(), None);
        vad.push(&tone(20, -25.0));
        assert_eq!(vad.open(), Some(400 * MS));
        vad.push(&tone(100, -65.0));
        assert_eq!(vad.quiet_for(), 100 * MS);
    }

    #[test]
    fn frame_boundaries_do_not_move_the_cuts() {
        let audio = [
            tone(310, -65.0),
            tone(700, -25.0),
            tone(900, -65.0),
            tone(333, -25.0),
        ]
        .concat();
        let whole = heard(std::slice::from_ref(&audio));
        assert_eq!(whole.len(), 2);
        for size in [1, 7, 160, 441] {
            let mut vad = Endpointer::default();
            let mut cuts: Vec<_> = audio.chunks(size).flat_map(|c| vad.push(c)).collect();
            cuts.extend(vad.finish());
            assert_eq!(cuts, whole, "chunks of {size}");
        }
    }

    #[test]
    fn a_click_silence_and_steady_noise_are_not_utterances() {
        assert!(heard(&[tone(500, -65.0), tone(60, -20.0), tone(900, -65.0)]).is_empty());
        assert!(heard(&[vec![0; 32_000]]).is_empty());
        assert!(heard(&[tone(5_000, -48.0)]).is_empty());
        // Zeros while the device starts, then a room with a fan in it.
        let fan = heard(&[vec![0; 3_200], tone(3_000, -45.0), tone(800, -20.0)]);
        assert_eq!(fan.len(), 1, "{fan:?}");
        assert_eq!(ms(&fan[0]).0, 3_100);
    }

    #[test]
    fn speech_from_the_first_sample_and_a_quiet_voice_are_heard() {
        assert_eq!(heard(&[tone(700, -20.0)]), vec![0..700 * MS]);
        assert_eq!(heard(&[tone(400, -72.0), tone(700, -55.0)]).len(), 1);
    }

    #[test]
    fn nothing_runs_past_the_longest_utterance_and_no_speech_falls_between_cuts() {
        // A dip far too short to be a pause is still the best place for a forced cut.
        let cuts = heard(&[tone(13_000, -25.0), tone(40, -40.0), tone(20_000, -25.0)]);
        assert_eq!(ms(&cuts[0]), (0, 13_000));
        assert!(cuts.iter().all(|c| c.len() <= MAX_UTTERANCE), "{cuts:?}");
        assert!(cuts.windows(2).all(|w| w[0].end == w[1].start), "{cuts:?}");
        assert_eq!(cuts.last().unwrap().end, 33_040 * MS);
    }

    #[test]
    fn the_end_of_a_word_after_a_forced_cut_is_kept_however_short() {
        // The quietest place is 20 ms before the limit, so 80 ms of speech is left after it.
        let speech = || [tone(14_980, -25.0), tone(20, -30.0), tone(60, -25.0)].concat();
        let released = heard(&[speech()]);
        assert_eq!(
            released.iter().map(ms).collect::<Vec<_>>(),
            vec![(0, 14_980), (14_980, 15_060)]
        );
        // The same at a pause. The knock after it is a new utterance and still too short.
        let paused = heard(&[
            speech(),
            tone(1_000, -65.0),
            tone(80, -25.0),
            tone(1_000, -65.0),
        ]);
        assert_eq!(
            paused.iter().map(ms).collect::<Vec<_>>(),
            vec![(0, 14_980), (14_980, 15_360)]
        );
    }

    #[test]
    fn silence_after_a_forced_cut_is_not_an_utterance() {
        let cuts = heard(&[tone(14_900, -25.0), tone(1_000, -65.0)]);
        assert_eq!(cuts.iter().map(ms).collect::<Vec<_>>(), vec![(0, 14_900)]);
    }

    #[test]
    fn a_long_utterance_ends_at_a_shorter_pause() {
        let gap = || tone(240, -65.0);
        assert_eq!(
            heard(&[tone(5_000, -25.0), gap(), tone(700, -25.0)]).len(),
            1
        );
        assert_eq!(
            heard(&[tone(10_500, -25.0), gap(), tone(700, -25.0)]).len(),
            2
        );
    }
}
