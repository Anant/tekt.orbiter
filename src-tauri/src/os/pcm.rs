//! Device audio to `AudioFrame`s: downmix, resample to `SAMPLE_RATE_HZ`, quantise, and hand over
//! through a bounded in-memory queue. Shared by every platform's `AudioIn`, so all of them deliver
//! the same 16 kHz mono and a converter bug is found by one set of tests, not three.
//!
//! Nothing here touches a file, a log or a serialiser (principle: transient audio is never
//! persisted). The queue is bounded: a consumer that stops reading costs dropped frames, which
//! show as a gap in `first_sample`, never unbounded memory.
//!
//! Written fresh for #214; nothing here is taken from `opendive`.

use super::{AudioError, AudioFrame, SAMPLE_RATE_HZ};
use std::f64::consts::PI;
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Zero crossings of the windowed-sinc kernel on each side of the output point, measured at the
/// filter's cutoff. Eight gives about 60 dB of stop band, plenty ahead of speech recognition.
const ZERO_CROSSINGS: f64 = 8.0;

/// Interleaved samples at the device's rate and channel count in, 16 kHz mono `i16` out.
///
/// Downsampling low-pass filters first, at 90% of the output Nyquist, so a 48 kHz microphone's
/// 8–24 kHz content does not fold back into the speech band as it would with plain interpolation.
/// State carries across calls, so a stream cut into callbacks of any size converts exactly as if
/// it arrived in one piece.
#[derive(Clone, Debug)]
pub struct Converter {
    channels: usize,
    /// Input samples per output sample.
    step: f64,
    /// Cutoff as a fraction of the input Nyquist.
    cutoff: f64,
    half_width: usize,
    /// Mono input not yet fully consumed, starting with `half_width` samples of leading silence.
    history: Vec<f32>,
    /// Position of the next output sample, in `history` indices.
    pos: f64,
}

impl Converter {
    pub fn new(input_rate: u32, channels: u16) -> Result<Self, AudioError> {
        if input_rate == 0 || channels == 0 {
            return Err(AudioError::Format(format!(
                "device reports {input_rate} Hz with {channels} channels"
            )));
        }
        let step = input_rate as f64 / SAMPLE_RATE_HZ as f64;
        let cutoff = if step > 1.0 { 0.9 / step } else { 1.0 };
        let half_width = (ZERO_CROSSINGS / cutoff).ceil() as usize;
        Ok(Self {
            channels: channels as usize,
            step,
            cutoff,
            half_width,
            history: vec![0.0; half_width],
            pos: half_width as f64,
        })
    }

    /// Converts the next run of interleaved samples. A trailing partial frame (fewer samples than
    /// channels) is ignored; devices deliver whole frames.
    pub fn push(&mut self, interleaved: &[f32]) -> Vec<i16> {
        let n = self.channels as f32;
        self.history.extend(
            interleaved
                .chunks_exact(self.channels)
                .map(|frame| frame.iter().sum::<f32>() / n),
        );
        let mut out = Vec::with_capacity((interleaved.len() as f64 / self.step) as usize + 1);
        while (self.pos.floor() as usize) + self.half_width < self.history.len() {
            out.push(quantise(self.sample_at(self.pos)));
            self.pos += self.step;
        }
        let consumed = (self.pos.floor() as usize).saturating_sub(self.half_width);
        self.history.drain(..consumed);
        self.pos -= consumed as f64;
        out
    }

    fn sample_at(&self, pos: f64) -> f32 {
        let centre = pos.floor() as isize;
        let half = self.half_width as isize;
        let (mut acc, mut weight) = (0.0f64, 0.0f64);
        for i in (centre - half + 1).max(0)..=(centre + half).min(self.history.len() as isize - 1) {
            let x = pos - i as f64;
            let w = self.kernel(x);
            acc += self.history[i as usize] as f64 * w;
            weight += w;
        }
        // Normalising by the summed weights keeps DC gain at exactly one at every fractional
        // position, so a constant level stays constant instead of rippling at the step rate.
        if weight.abs() < 1e-12 {
            0.0
        } else {
            (acc / weight) as f32
        }
    }

    fn kernel(&self, x: f64) -> f64 {
        let half = self.half_width as f64;
        if x.abs() >= half {
            return 0.0;
        }
        let t = self.cutoff * x;
        let sinc = if t.abs() < 1e-9 {
            1.0
        } else {
            (PI * t).sin() / (PI * t)
        };
        // Blackman window over the kernel's span.
        let r = (x + half) / (2.0 * half);
        let window = 0.42 - 0.5 * (2.0 * PI * r).cos() + 0.08 * (4.0 * PI * r).cos();
        sinc * window
    }
}

fn quantise(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

// ---------------------------------------------------------------------------------------------

/// The device-side end: lives in the audio callback, converts, and never blocks it.
pub struct FrameTx {
    converter: Converter,
    tx: SyncSender<AudioFrame>,
    fault: Fault,
    next_sample: u64,
}

/// Where the device callback leaves a fatal error for the reader. Cloned into the backend's error
/// callback, which runs apart from the data callback.
#[derive(Clone, Default)]
pub struct Fault(Arc<Mutex<Option<AudioError>>>);

impl Fault {
    /// Keeps the first error: later ones are usually consequences of it.
    pub fn set(&self, error: AudioError) {
        let mut slot = self.0.lock().unwrap_or_else(|p| p.into_inner());
        slot.get_or_insert(error);
    }

    fn get(&self) -> Option<AudioError> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

/// The reader's end, behind an `AudioStream`.
pub struct FrameRx {
    rx: Receiver<AudioFrame>,
    fault: Fault,
}

/// A converter feeding a queue of at most `capacity` frames.
pub fn pipe(converter: Converter, capacity: usize) -> (FrameTx, FrameRx) {
    let (tx, rx) = sync_channel(capacity);
    let fault = Fault::default();
    (
        FrameTx {
            converter,
            tx,
            fault: fault.clone(),
            next_sample: 0,
        },
        FrameRx { rx, fault },
    )
}

impl FrameTx {
    pub fn fault(&self) -> Fault {
        self.fault.clone()
    }

    /// Point conversion at a new mix format after the default endpoint changes. The session
    /// timeline (`next_sample` / `first_sample`) keeps going; only the resampler state is rebuilt.
    pub fn retune(&mut self, input_rate: u32, channels: u16) -> Result<(), AudioError> {
        self.converter = Converter::new(input_rate, channels)?;
        Ok(())
    }

    /// Converts and queues one device buffer. When the reader is behind and the queue is full the
    /// frame is dropped, not waited on: blocking here would stall the OS audio thread. The sample
    /// counter still advances, so the reader sees the gap.
    pub fn push(&mut self, interleaved: &[f32]) {
        let samples = self.converter.push(interleaved);
        if samples.is_empty() {
            return;
        }
        let len = samples.len() as u64;
        let frame = AudioFrame {
            first_sample: self.next_sample,
            samples,
        };
        self.next_sample += len;
        match self.tx.try_send(frame) {
            Ok(()) | Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

impl FrameRx {
    /// Frames already queued come out before a fault, so the words captured before a device was
    /// unplugged are not lost.
    pub fn next_frame(&mut self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
        if let Ok(frame) = self.rx.try_recv() {
            return Ok(Some(frame));
        }
        if let Some(e) = self.fault.get() {
            return Err(e);
        }
        match self.rx.recv_timeout(timeout) {
            Ok(frame) => Ok(Some(frame)),
            Err(RecvTimeoutError::Timeout) => match self.fault.get() {
                Some(e) => Err(e),
                None => Ok(None),
            },
            Err(RecvTimeoutError::Disconnected) => {
                Err(self.fault.get().unwrap_or(AudioError::Closed))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f64, secs: f64, amp: f32) -> Vec<f32> {
        (0..(rate as f64 * secs) as usize)
            .map(|i| amp * (2.0 * PI * hz * i as f64 / rate as f64).sin() as f32)
            .collect()
    }

    fn rms(x: &[i16]) -> f64 {
        (x.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// Amplitude of `hz` in `x` at 16 kHz, by correlation.
    fn tone_level(x: &[i16], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &s) in x.iter().enumerate() {
            let p = 2.0 * PI * hz * i as f64 / SAMPLE_RATE_HZ as f64;
            re += s as f64 * p.cos();
            im += s as f64 * p.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    #[test]
    fn every_common_device_rate_comes_out_at_16_khz() {
        for rate in [
            8_000, 11_025, 16_000, 22_050, 32_000, 44_100, 48_000, 96_000,
        ] {
            let mut c = Converter::new(rate, 1).unwrap();
            let out = c.push(&vec![0.0; rate as usize * 2]);
            let expected = 2 * SAMPLE_RATE_HZ as usize;
            // The last half kernel of input is held back until more arrives.
            let held = (c.half_width as f64 / c.step).ceil() as usize + 1;
            assert!(
                out.len() <= expected && expected - out.len() <= held,
                "{rate} Hz gave {} samples for 2 s",
                out.len()
            );
        }
    }

    #[test]
    fn stereo_is_averaged_to_mono() {
        let mut c = Converter::new(16_000, 2).unwrap();
        let frames: Vec<f32> = (0..4_000).flat_map(|_| [0.5, -0.1]).collect();
        let out = c.push(&frames);
        let settled = &out[c.half_width..];
        assert!(
            settled.iter().all(|&s| (s - quantise(0.2)).abs() <= 1),
            "{:?}",
            &settled[..4]
        );
    }

    #[test]
    fn sixteen_khz_mono_passes_through_unchanged() {
        let input: Vec<f32> = (0..1_000)
            .map(|i| ((i % 50) as f32 - 25.0) / 30.0)
            .collect();
        let mut c = Converter::new(16_000, 1).unwrap();
        let mut out = c.push(&input);
        out.extend(c.push(&[0.0; 64]));
        let expected: Vec<i16> = input.iter().map(|&x| quantise(x)).collect();
        assert_eq!(&out[..expected.len()], &expected[..]);
    }

    #[test]
    fn speech_band_tone_survives_48_khz_downsampling() {
        let mut c = Converter::new(48_000, 1).unwrap();
        let out = c.push(&sine(48_000, 1_000.0, 1.0, 0.5));
        let level = tone_level(&out[200..], 1_000.0) / i16::MAX as f64;
        assert!((level - 0.5).abs() < 0.02, "1 kHz came out at {level}");
    }

    /// 12 kHz at 48 kHz would alias to 4 kHz, mid speech band, without the low-pass.
    #[test]
    fn content_above_8_khz_does_not_fold_into_speech() {
        let mut c = Converter::new(48_000, 1).unwrap();
        let out = c.push(&sine(48_000, 12_000.0, 1.0, 0.5));
        let alias = tone_level(&out[200..], 4_000.0) / i16::MAX as f64;
        assert!(alias < 0.005, "12 kHz leaked into 4 kHz at {alias}");
        assert!(rms(&out[200..]) < 0.005 * i16::MAX as f64);
    }

    #[test]
    fn split_callbacks_convert_exactly_like_one_buffer() {
        let input: Vec<f32> = sine(44_100, 440.0, 0.5, 0.7)
            .into_iter()
            .flat_map(|s| [s, s * 0.5])
            .collect();
        let whole = Converter::new(44_100, 2).unwrap().push(&input);
        let mut c = Converter::new(44_100, 2).unwrap();
        let mut pieces = Vec::new();
        for chunk in input.chunks(2 * 441 + 6) {
            pieces.extend(c.push(chunk));
        }
        assert_eq!(pieces, whole);
    }

    #[test]
    fn full_scale_clips_instead_of_wrapping() {
        let mut c = Converter::new(16_000, 1).unwrap();
        let out = c.push(&[4.0; 200]);
        assert!(out[c.half_width..].iter().all(|&s| s == i16::MAX));
    }

    #[test]
    fn a_device_with_no_rate_or_channels_is_a_format_error() {
        assert!(matches!(Converter::new(0, 1), Err(AudioError::Format(_))));
        assert!(matches!(
            Converter::new(48_000, 0),
            Err(AudioError::Format(_))
        ));
    }

    #[test]
    fn a_full_queue_drops_frames_and_leaves_a_gap_instead_of_growing() {
        let (mut tx, mut rx) = pipe(Converter::new(16_000, 1).unwrap(), 2);
        for _ in 0..10 {
            tx.push(&[0.1; 160]);
        }
        let a = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        let b = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        assert_eq!(rx.next_frame(Duration::ZERO), Ok(None));
        assert_eq!(b.first_sample, a.first_sample + a.samples.len() as u64);
        tx.push(&[0.1; 160]);
        let c = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        assert!(c.first_sample > b.first_sample + b.samples.len() as u64);
    }

    #[test]
    fn queued_frames_come_out_before_a_device_fault() {
        let (mut tx, mut rx) = pipe(Converter::new(16_000, 1).unwrap(), 8);
        tx.push(&[0.1; 160]);
        tx.fault().set(AudioError::DeviceLost);
        tx.fault().set(AudioError::Closed);
        assert!(rx.next_frame(Duration::ZERO).unwrap().is_some());
        assert_eq!(rx.next_frame(Duration::ZERO), Err(AudioError::DeviceLost));
    }

    #[test]
    fn a_dropped_device_end_closes_the_stream() {
        let (tx, mut rx) = pipe(Converter::new(16_000, 1).unwrap(), 8);
        drop(tx);
        assert_eq!(
            rx.next_frame(Duration::from_millis(10)),
            Err(AudioError::Closed)
        );
    }

    /// A default-device switch rebuilds the converter for the new mix format. `first_sample` is
    /// the session clock, so it must keep climbing rather than restart at 0.
    #[test]
    fn retuning_keeps_the_session_timeline() {
        let (mut tx, mut rx) = pipe(Converter::new(48_000, 2).unwrap(), 16);
        tx.push(&vec![0.1; 48_000 * 2 / 10]);
        let before = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        assert_eq!(before.first_sample, 0);
        let mut cursor = before.first_sample + before.samples.len() as u64;
        while let Ok(Some(frame)) = rx.next_frame(Duration::ZERO) {
            assert_eq!(frame.first_sample, cursor);
            cursor = frame.first_sample + frame.samples.len() as u64;
        }
        assert!(cursor > 0);

        tx.retune(16_000, 1).unwrap();
        tx.push(&[0.2; 320]);
        let after = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        assert!(
            after.first_sample >= cursor,
            "timeline reset across retune: {} then {}",
            cursor,
            after.first_sample
        );
        assert_ne!(after.first_sample, 0);
        tx.retune(44_100, 2).unwrap();
        tx.push(&vec![0.3; 44_100 * 2 / 20]);
        let later = rx.next_frame(Duration::ZERO).unwrap().unwrap();
        assert!(later.first_sample >= after.first_sample + after.samples.len() as u64);
    }
}
