//! OS microphone capture through cpal. Opens the requested input (or the default), converts the
//! device's own format to 16 kHz mono `i16`, and hands frames to the existing in-memory queue.
//! Dropping the stream drops the cpal stream, which joins cpal's worker and releases the device
//! immediately. Captured samples stay in memory; nothing here writes a file or a log.
//!
//! Written fresh for #214; nothing here is taken from `opendive`.

use crate::os::pcm::{pipe, Converter, FrameRx, FrameTx};
use crate::os::{AudioError, AudioFrame, AudioIn, AudioStream, SAMPLE_RATE_HZ};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// About ten seconds of backlog. A reader that falls behind drops frames instead of growing.
const QUEUE_FRAMES: usize = 1024;
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);

/// One input the OS can record from. `id` is the cpal device id (`host:device`); `name` is only
/// the label. Two microphones can share a name, so selection uses the id.
#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ListedInput {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// cpal `AudioIn`. `None` or `"default"` opens the OS default input.
pub struct CpalAudio {
    requested: Option<String>,
    fell_back: bool,
}

impl CpalAudio {
    pub fn new() -> Self {
        Self::with_device(None)
    }

    /// `None`, empty, or `"default"` opens the OS default input. Anything else is a device id
    /// or, if no id matches, a display name.
    pub fn with_device(name: Option<String>) -> Self {
        let requested = name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("default"));
        Self {
            requested,
            fell_back: false,
        }
    }

    /// Default input plus every named input. A host with no microphone returns an empty list
    /// or a mapped error; it does not panic, including on a machine with no audio device.
    pub fn list_input_devices() -> Result<Vec<ListedInput>, AudioError> {
        let host = host()?;
        let default_id = host
            .default_input_device()
            .and_then(|device| device_id(&device));
        let mut listed = Vec::new();
        let devices = host.input_devices().map_err(|e| map_open(&e))?;
        for device in devices {
            let Some(id) = device_id(&device) else {
                continue;
            };
            remember(&mut listed, id, device_name(&device), default_id.as_deref());
        }
        if let Some(device) = host.default_input_device() {
            if let Some(id) = device_id(&device) {
                // ALSA's default is a virtual device whose description ("Default Audio Device")
                // is not the description of any enumerated pcm. Keep it in the list by id.
                let before = listed.len();
                remember(&mut listed, id, device_name(&device), default_id.as_deref());
                if listed.len() != before {
                    listed.rotate_right(1);
                }
            }
        }
        Ok(listed)
    }

    /// What the Settings picker offers beside the system default. Reads names and ids only: no
    /// stream is opened, so no operating system asks for permission or lights its indicator.
    pub fn pickable() -> Result<Vec<ListedInput>, AudioError> {
        Ok(real_inputs(Self::list_input_devices()?))
    }
}

impl Default for CpalAudio {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioIn for CpalAudio {
    fn open(&mut self) -> Result<Box<dyn AudioStream>, AudioError> {
        let (stream, fell_back) = or_default(self.requested.as_deref(), open_stream)?;
        self.fell_back = fell_back;
        Ok(stream)
    }

    fn fell_back(&self) -> bool {
        self.fell_back
    }
}

/// Opens the chosen input, or the system default when the chosen one is gone. Says which. A
/// refused permission or a busy device is reported, not papered over with another microphone.
fn or_default<T>(
    chosen: Option<&str>,
    mut open: impl FnMut(Option<&str>) -> Result<T, AudioError>,
) -> Result<(T, bool), AudioError> {
    match open(chosen) {
        Err(AudioError::NoDevice) if chosen.is_some() => open(None).map(|stream| (stream, true)),
        result => result.map(|stream| (stream, false)),
    }
}

fn open_stream(requested: Option<&str>) -> Result<Box<dyn AudioStream>, AudioError> {
    let device = select_device(requested)?;
    let supported = device.default_input_config().map_err(|e| map_open(&e))?;
    let config = supported.config();
    let (tx, rx) = pipe(
        Converter::new(config.sample_rate, config.channels)?,
        QUEUE_FRAMES,
    );
    let tx = Arc::new(Mutex::new(tx));
    let stream = start_stream(&device, supported.sample_format(), config, &tx)?;
    Ok(Box::new(CpalStream {
        rx,
        stream: Some(stream),
        _tx: tx,
    }))
}

/// Dropping the cpal stream first is what turns the OS microphone indicator off. The queue
/// sender is dropped with it, so a reader waiting on the next frame wakes up.
struct CpalStream {
    rx: FrameRx,
    stream: Option<cpal::Stream>,
    _tx: Arc<Mutex<FrameTx>>,
}

impl Drop for CpalStream {
    fn drop(&mut self) {
        self.stream.take();
    }
}

impl AudioStream for CpalStream {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
        self.rx.next_frame(timeout)
    }
}

fn host() -> Result<cpal::Host, AudioError> {
    // cpal's Linux default host panics when ALSA cannot start. A headless machine must get an
    // error, not an abort.
    std::panic::catch_unwind(cpal::default_host)
        .map_err(|_| AudioError::Backend("The audio system is not available.".into()))
}

fn device_id(device: &cpal::Device) -> Option<String> {
    device
        .id()
        .ok()
        .map(|id| id.to_string())
        .filter(|id| !id.is_empty())
}

fn device_name(device: &cpal::Device) -> String {
    device
        .description()
        .ok()
        .map(|d| d.name().trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| device.to_string())
        .trim()
        .to_string()
}

/// Same id is the same device. A repeated id is dropped; a repeated name is kept.
fn remember(listed: &mut Vec<ListedInput>, id: String, name: String, default_id: Option<&str>) {
    if id.is_empty() || listed.iter().any(|d| d.id == id) {
        return;
    }
    let is_default = default_id == Some(id.as_str());
    let name = if name.is_empty() { id.clone() } else { name };
    listed.push(ListedInput {
        id,
        name,
        is_default,
    });
}

/// ALSA lists each card several times over (`hw`, `front`, `dsnoop`, by name and by number) and
/// adds plugins that are no microphone. `plughw` by card name is the one that converts formats and
/// survives a reboot. Other hosts list real devices only.
fn real_inputs(listed: Vec<ListedInput>) -> Vec<ListedInput> {
    let named = |id: &str| {
        id.strip_prefix("plughw:CARD=")
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    listed
        .into_iter()
        .filter(|device| device.id.strip_prefix("alsa:").is_none_or(named))
        .collect()
}

fn select_device(requested: Option<&str>) -> Result<cpal::Device, AudioError> {
    let host = host()?;
    let Some(want) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return host.default_input_device().ok_or(AudioError::NoDevice);
    };
    if want.eq_ignore_ascii_case("default") {
        return host.default_input_device().ok_or(AudioError::NoDevice);
    }
    // Match the default before the named search. Its label may not appear on any enumerated
    // input, and opening that label must still open the default.
    if let Some(default) = host.default_input_device() {
        if device_id(&default).is_some_and(|id| id.eq_ignore_ascii_case(want))
            || device_name(&default).eq_ignore_ascii_case(want)
        {
            return Ok(default);
        }
    }
    if let Ok(parsed) = cpal::DeviceId::from_str(want) {
        if let Some(device) = host.device_by_id(&parsed) {
            return Ok(device);
        }
    }
    let devices = host.input_devices().map_err(|e| map_open(&e))?;
    let mut by_name = None;
    for device in devices {
        if device_id(&device).is_some_and(|id| id.eq_ignore_ascii_case(want)) {
            return Ok(device);
        }
        if by_name.is_none() && device_name(&device).eq_ignore_ascii_case(want) {
            by_name = Some(device);
        }
    }
    by_name.ok_or(AudioError::NoDevice)
}

fn start_stream(
    device: &cpal::Device,
    format: SampleFormat,
    config: cpal::StreamConfig,
    tx: &Arc<Mutex<FrameTx>>,
) -> Result<cpal::Stream, AudioError> {
    let stream = match format {
        SampleFormat::F32 => build::<f32>(device, config, tx),
        SampleFormat::F64 => build::<f64>(device, config, tx),
        SampleFormat::I16 => build::<i16>(device, config, tx),
        SampleFormat::I24 => build::<cpal::I24>(device, config, tx),
        SampleFormat::I32 => build::<i32>(device, config, tx),
        SampleFormat::I8 => build::<i8>(device, config, tx),
        SampleFormat::U8 => build::<u8>(device, config, tx),
        SampleFormat::U16 => build::<u16>(device, config, tx),
        SampleFormat::U24 => build::<cpal::U24>(device, config, tx),
        SampleFormat::U32 => build::<u32>(device, config, tx),
        other => Err(AudioError::Format(format!(
            "The microphone uses {other} samples, which cannot be converted to 16 kHz mono."
        ))),
    }?;
    stream.play().map_err(|e| map_open(&e))?;
    Ok(stream)
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    tx: &Arc<Mutex<FrameTx>>,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let fault = tx.lock().unwrap_or_else(|p| p.into_inner()).fault();
    let data_tx = tx.clone();
    let mut scratch = Vec::new();
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                scratch.clear();
                scratch.extend(data.iter().map(|s| s.to_sample::<f32>()));
                data_tx
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push(&scratch);
            },
            move |e: cpal::Error| {
                if let Some(err) = map_stream(&e) {
                    fault.set(err);
                }
            },
            Some(OPEN_TIMEOUT),
        )
        .map_err(|e| map_open(&e))
}

fn map_open(error: &cpal::Error) -> AudioError {
    map_cpal_error(error.kind(), error.message().unwrap_or(""), Phase::Opening)
        .unwrap_or_else(|| AudioError::Backend("The microphone could not be opened.".into()))
}

fn map_stream(error: &cpal::Error) -> Option<AudioError> {
    map_cpal_error(
        error.kind(),
        error.message().unwrap_or(""),
        Phase::Streaming,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Opening,
    Streaming,
}

/// What a cpal failure means for a listening session. `None` is not fatal: an overrun is a
/// glitch the frame counter already shows, a route change that keeps the stream alive is not
/// a disconnect, and a refused real-time priority still records.
pub fn map_cpal_error(kind: cpal::ErrorKind, detail: &str, phase: Phase) -> Option<AudioError> {
    use cpal::ErrorKind as K;
    if kind == K::PermissionDenied || access_denied(detail) {
        return Some(AudioError::PermissionDenied);
    }
    match kind {
        K::Xrun | K::DeviceChanged | K::RealtimeDenied => None,
        K::StreamInvalidated => Some(AudioError::DeviceLost),
        K::DeviceNotAvailable | K::UnsupportedOperation if phase == Phase::Opening => {
            Some(AudioError::NoDevice)
        }
        K::DeviceNotAvailable | K::UnsupportedOperation => Some(AudioError::DeviceLost),
        K::DeviceBusy | K::ResourceExhausted => Some(AudioError::Busy),
        K::UnsupportedConfig | K::InvalidInput => Some(AudioError::Format(
            "The microphone's audio format cannot be converted to 16 kHz mono.".into(),
        )),
        K::HostUnavailable => Some(AudioError::Backend(
            "The audio system is not available.".into(),
        )),
        _ if not_found(detail) && phase == Phase::Opening => Some(AudioError::NoDevice),
        _ if not_found(detail) => Some(AudioError::DeviceLost),
        _ if phase == Phase::Opening => Some(AudioError::Backend(
            "The microphone could not be opened.".into(),
        )),
        _ => Some(AudioError::Backend(
            "The microphone stopped unexpectedly.".into(),
        )),
    }
}

/// Plain English for an `AudioError`. The variant is what the rest of voice matches on; this is
/// the sentence a person can read. Raw OS dumps are not included.
pub fn message(error: &AudioError) -> String {
    match error {
        AudioError::NoDevice => "No microphone was found.".into(),
        AudioError::PermissionDenied => {
            "Microphone access was denied. Allow Orbiter to use the microphone in system settings."
                .into()
        }
        AudioError::Busy => "The microphone is in use or busy.".into(),
        AudioError::DeviceLost => "The microphone was disconnected.".into(),
        AudioError::Closed => "The microphone has stopped.".into(),
        AudioError::Format(text) | AudioError::Backend(text) => text.clone(),
    }
}

fn access_denied(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("-2147024891")
        || lower.contains("0x80070005")
        || matches!(os_error_code(&lower), Some(1 | 13))
}

fn not_found(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("-2147023728")
        || lower.contains("0x80070490")
        || matches!(os_error_code(&lower), Some(2 | 19))
}

fn os_error_code(lower: &str) -> Option<i32> {
    let rest = lower.split("os error ").nth(1)?;
    let digits: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    digits.parse().ok()
}

/// Native samples to the unit interval the resampler expects.
pub fn i16_to_f32(sample: i16) -> f32 {
    sample as f32 / 32768.0
}

pub fn u16_to_f32(sample: u16) -> f32 {
    (sample as f32 - 32768.0) / 32768.0
}

pub fn f32_to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

/// Average interleaved channels. A trailing partial frame is ignored.
pub fn downmix(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let channels = channels as usize;
    if channels == 0 {
        return Vec::new();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Downmix and resample a finite buffer to 16 kHz mono. The length is the input duration at
/// 16 kHz. Silence is fed only to release the filter tail, then discarded.
pub fn to_16k_mono(
    interleaved: &[f32],
    input_rate: u32,
    channels: u16,
) -> Result<Vec<i16>, AudioError> {
    let mut converter = Converter::new(input_rate, channels)?;
    let frames = interleaved.len() / channels as usize;
    let expected = (frames as u64 * u64::from(SAMPLE_RATE_HZ)) / u64::from(input_rate);
    let mut out = converter.push(interleaved);
    // One input frame of silence at a time. A tenth of a second would come back as audio.
    let silence = vec![0.0; channels as usize];
    let mut guard = 0usize;
    while (out.len() as u64) < expected && guard < expected as usize + 64 {
        out.extend(converter.push(&silence));
        guard += 1;
    }
    out.truncate(expected as usize);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::SAMPLE_RATE_HZ;
    use cpal::Sample;

    #[test]
    fn stereo_and_four_channel_audio_average_to_mono() {
        assert_eq!(downmix(&[0.5, -0.1, 0.5, -0.1], 2), vec![0.2, 0.2]);
        let mono = downmix(&[1.0, 0.0, -1.0, 0.0, 0.5, 0.5, 0.5, 0.5], 4);
        assert_eq!(mono.len(), 2);
        assert!((mono[0] - 0.0).abs() < 1e-6);
        assert!((mono[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn integer_samples_convert_to_the_unit_interval() {
        assert_eq!(i16_to_f32(0), 0.0);
        assert!((i16_to_f32(i16::MAX) - (i16::MAX as f32 / 32768.0)).abs() < 1e-6);
        assert!((i16_to_f32(i16::MIN) + 1.0).abs() < 1e-6);
        assert!((u16_to_f32(0) + 1.0).abs() < 1e-6);
        assert_eq!(u16_to_f32(32768), 0.0);
        assert!((u16_to_f32(u16::MAX) - (32767.0 / 32768.0)).abs() < 1e-6);
        assert_eq!(f32_to_i16(0.0), 0);
        assert_eq!(f32_to_i16(1.0), i16::MAX);
        assert_eq!(f32_to_i16(-1.0), -i16::MAX);
        assert_eq!(f32_to_i16(4.0), i16::MAX);
    }

    #[test]
    fn cpal_sample_conversion_matches_the_documented_scale() {
        assert!((16384i16.to_sample::<f32>() - i16_to_f32(16384)).abs() < 1e-6);
        assert!((0u16.to_sample::<f32>() - u16_to_f32(0)).abs() < 1e-6);
        assert!((32768u16.to_sample::<f32>() - u16_to_f32(32768)).abs() < 1e-6);
        assert!((0.25f32.to_sample::<f32>() - 0.25).abs() < 1e-6);
    }

    fn seconds_at(rate: u32, seconds: f32) -> Vec<f32> {
        vec![0.25; (rate as f32 * seconds) as usize]
    }

    #[test]
    fn forty_eight_and_forty_four_point_one_kilohertz_resample_to_16_khz() {
        for rate in [48_000, 44_100] {
            let out = to_16k_mono(&seconds_at(rate, 1.0), rate, 1).unwrap();
            let expected = SAMPLE_RATE_HZ as usize;
            assert_eq!(out.len(), expected, "{rate} Hz gave {} samples", out.len());
            let settled = &out[200..expected.saturating_sub(200).min(out.len())];
            assert!(
                settled.iter().all(|&s| (s - f32_to_i16(0.25)).abs() <= 2),
                "{rate} Hz did not stay at the input level"
            );
        }
    }

    #[test]
    fn stereo_48_khz_comes_out_mono_at_16_khz() {
        let frames: Vec<f32> = (0..48_000).flat_map(|_| [0.5, -0.1]).collect();
        let out = to_16k_mono(&frames, 48_000, 2).unwrap();
        let expected = SAMPLE_RATE_HZ as usize;
        assert_eq!(out.len(), expected);
        // The flush after the second is silence, so only the steady middle of that second is 0.2.
        let settled = &out[200..expected.saturating_sub(200).min(out.len())];
        assert!(settled.iter().all(|&s| (s - f32_to_i16(0.2)).abs() <= 2));
    }

    #[test]
    fn permission_missing_device_busy_and_disconnect_keep_their_variants() {
        use cpal::ErrorKind as K;
        assert_eq!(
            map_cpal_error(K::PermissionDenied, "denied", Phase::Opening),
            Some(AudioError::PermissionDenied)
        );
        assert_eq!(
            map_cpal_error(
                K::BackendError,
                "Access is denied. (os error -2147024891)",
                Phase::Opening
            ),
            Some(AudioError::PermissionDenied)
        );
        assert_eq!(
            map_cpal_error(K::BackendError, "open failed (os error 13)", Phase::Opening),
            Some(AudioError::PermissionDenied)
        );
        assert_eq!(
            map_cpal_error(K::DeviceNotAvailable, "", Phase::Opening),
            Some(AudioError::NoDevice)
        );
        assert_eq!(
            map_cpal_error(
                K::BackendError,
                "no such device (os error 19)",
                Phase::Opening
            ),
            Some(AudioError::NoDevice)
        );
        assert_eq!(
            map_cpal_error(K::DeviceNotAvailable, "", Phase::Streaming),
            Some(AudioError::DeviceLost)
        );
        assert_eq!(
            map_cpal_error(K::DeviceBusy, "", Phase::Opening),
            Some(AudioError::Busy)
        );
        assert_eq!(map_cpal_error(K::Xrun, "", Phase::Streaming), None);
        assert_eq!(
            map_cpal_error(
                K::HostUnavailable,
                "ALSA is not available: boom",
                Phase::Opening
            ),
            Some(AudioError::Backend(
                "The audio system is not available.".into()
            ))
        );
    }

    #[test]
    fn mapped_errors_are_plain_english_not_os_dumps() {
        let cases = [
            AudioError::NoDevice,
            AudioError::PermissionDenied,
            AudioError::Busy,
            AudioError::DeviceLost,
            AudioError::Closed,
            map_cpal_error(
                cpal::ErrorKind::BackendError,
                "WASAPI BackendError { kind: Other, message: \"0x80070005\" }",
                Phase::Opening,
            )
            .unwrap(),
            map_cpal_error(
                cpal::ErrorKind::UnsupportedConfig,
                "unsupported sample format I24 at 48000",
                Phase::Opening,
            )
            .unwrap(),
        ];
        for err in cases {
            let text = message(&err);
            let lower = text.to_ascii_lowercase();
            assert!(!text.is_empty());
            assert!(!lower.contains("errorkind"), "{text}");
            assert!(!lower.contains("os error"), "{text}");
            assert!(!lower.contains("0x8007"), "{text}");
            assert!(!text.contains("cpal::"), "{text}");
            assert!(!text.contains("BackendError"), "{text}");
        }
        assert_eq!(message(&AudioError::NoDevice), "No microphone was found.");
        assert!(message(&AudioError::PermissionDenied).contains("denied"));
        assert!(message(&AudioError::Busy).contains("busy"));
        assert!(message(&AudioError::DeviceLost).contains("disconnected"));
    }

    #[test]
    fn an_empty_buffer_converts_to_no_samples() {
        assert_eq!(to_16k_mono(&[], 48_000, 1).unwrap(), Vec::<i16>::new());
        assert_eq!(to_16k_mono(&[], 16_000, 2).unwrap(), Vec::<i16>::new());
    }

    #[test]
    fn the_same_name_does_not_collapse_two_device_ids() {
        let mut listed = Vec::new();
        remember(
            &mut listed,
            "alsa:hw:0,0".into(),
            "Microphone".into(),
            Some("alsa:hw:1,0"),
        );
        remember(
            &mut listed,
            "alsa:hw:1,0".into(),
            "Microphone".into(),
            Some("alsa:hw:1,0"),
        );
        remember(
            &mut listed,
            "alsa:hw:1,0".into(),
            "Microphone again".into(),
            Some("alsa:hw:1,0"),
        );
        assert_eq!(listed.len(), 2);
        assert_eq!(listed.iter().filter(|d| d.name == "Microphone").count(), 2);
        assert_eq!(
            listed
                .iter()
                .filter(|d| d.is_default)
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
            vec!["alsa:hw:1,0"]
        );
    }

    #[test]
    fn listing_input_devices_does_not_panic_without_a_microphone() {
        let listed = std::panic::catch_unwind(CpalAudio::list_input_devices)
            .expect("device listing panicked");
        match listed {
            Ok(devices) => {
                assert!(devices.iter().filter(|d| d.is_default).count() <= 1);
                let mut ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();
                let count = ids.len();
                ids.sort_unstable();
                ids.dedup();
                assert_eq!(ids.len(), count);
                assert!(devices
                    .iter()
                    .all(|d| !d.id.is_empty() && !d.name.is_empty()));
            }
            Err(err) => {
                let text = message(&err);
                assert!(!text.is_empty());
                assert!(!text.to_ascii_lowercase().contains("os error"));
                assert!(!text.contains("ErrorKind"));
            }
        }
    }

    #[test]
    fn a_missing_named_device_is_no_device() {
        match open_stream(Some("orbiter-no-such-microphone")) {
            Err(AudioError::NoDevice) => {}
            Err(err) => {
                // A host that cannot start at all is still a clean, named failure.
                assert!(
                    matches!(
                        err,
                        AudioError::Backend(_)
                            | AudioError::PermissionDenied
                            | AudioError::Busy
                            | AudioError::Format(_)
                    ),
                    "{err:?}"
                );
                let text = message(&err);
                assert!(!text.to_ascii_lowercase().contains("os error"));
            }
            Ok(stream) => {
                drop(stream);
                panic!("a device that does not exist opened");
            }
        }
    }

    #[test]
    fn a_chosen_microphone_that_is_gone_falls_back_to_the_default_and_says_so() {
        let gone = |device: Option<&str>| match device {
            Some(_) => Err(AudioError::NoDevice),
            None => Ok("default"),
        };
        assert_eq!(or_default(Some("usb"), gone), Ok(("default", true)));
        assert_eq!(or_default(None, gone), Ok(("default", false)));
        let there = |device: Option<&str>| Ok(device.map(str::to_owned));
        assert_eq!(
            or_default(Some("usb"), there),
            Ok((Some("usb".to_owned()), false))
        );
        // Nothing else moves to another microphone, and a missing default is still an error.
        for error in [AudioError::PermissionDenied, AudioError::Busy] {
            let mut opened = 0;
            let refused = or_default::<()>(Some("usb"), |_| {
                opened += 1;
                Err(error.clone())
            });
            assert_eq!((refused, opened), (Err(error.clone()), 1));
        }
        let none = or_default::<()>(Some("usb"), |_| Err(AudioError::NoDevice));
        assert_eq!(none, Err(AudioError::NoDevice));
    }

    #[test]
    fn the_picker_offers_each_real_microphone_once() {
        let listed = |ids: &[&str]| -> Vec<ListedInput> {
            let input = |id: &&str| ListedInput {
                id: id.to_string(),
                name: "Microphone".into(),
                is_default: false,
            };
            ids.iter().map(input).collect()
        };
        let alsa = listed(&[
            "alsa:default",
            "alsa:null",
            "alsa:pipewire",
            "alsa:hw:CARD=PCH,DEV=0",
            "alsa:plughw:CARD=PCH,DEV=0",
            "alsa:sysdefault:CARD=PCH",
            "alsa:dsnoop:CARD=PCH,DEV=0",
            "alsa:hw:CARD=0,DEV=0",
            "alsa:plughw:CARD=0,DEV=0",
        ]);
        assert_eq!(real_inputs(alsa), listed(&["alsa:plughw:CARD=PCH,DEV=0"]));
        let real = listed(&["wasapi:{0.0.1.00000000}.{a}", "coreaudio:BuiltInMicrophone"]);
        assert_eq!(real_inputs(real.clone()), real);
    }

    /// Asking the device for its formats opens it on ALSA and WASAPI. Listing must not.
    #[test]
    fn listing_asks_no_device_for_a_stream_or_its_formats() {
        let src = include_str!("cpal_audio.rs").replace("\r\n", "\n");
        let start = src.find("pub fn list_input_devices").unwrap();
        let listing = &src[start..start + src[start..].find("impl Default").unwrap()];
        for opens in [
            "input_config",
            "build_input_stream",
            "start_stream",
            "open_stream",
        ] {
            assert!(
                !listing.contains(opens),
                "{opens} would open the microphone"
            );
        }
    }

    #[test]
    fn captured_audio_is_not_written_or_printed() {
        let src = include_str!("cpal_audio.rs");
        let body = src.split("#[cfg(test)]").next().unwrap();
        for needle in [
            "std::fs",
            "File::create",
            "OpenOptions",
            "println!",
            "eprintln!",
            "writeln!",
        ] {
            assert!(
                !body.contains(needle),
                "{needle} would persist or print captured audio"
            );
        }
    }
}
