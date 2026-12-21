//! `AudioIn` over WASAPI shared mode, through cpal. Opens the default capture endpoint in its own
//! mix format and leaves downmixing and resampling to `os::pcm`, so no Windows format conversion
//! (and no exclusive mode, which would take the microphone from other applications) is involved.
//!
//! Samples go from cpal's callback through `pcm::FrameTx` into a bounded queue and nowhere else.
//! When Windows switches the default microphone, cpal reports `StreamInvalidated` and does not
//! move the open client; the reader drops that stream and reopens the new default endpoint.
//!
//! Written fresh for #214; nothing here is taken from `opendive`.

use super::audio::{after_reopen_error, stream_signal, Kind, Phase, StreamSignal};
use crate::os::pcm::{pipe, Converter, FrameRx, FrameTx};
use crate::os::{AudioError, AudioFrame, AudioIn, AudioStream};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// cpal delivers about every 10 ms, so this is roughly ten seconds of backlog before frames are
/// dropped, and a few hundred kilobytes of samples at most however long a reader stalls.
const QUEUE_FRAMES: usize = 1024;

pub struct WasapiAudioIn;

impl AudioIn for WasapiAudioIn {
    fn open(&mut self) -> Result<Box<dyn AudioStream>, AudioError> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or(AudioError::NoDevice)?;
        let supported = device.default_input_config().map_err(opening)?;
        let config = supported.config();
        let (tx, rx) = pipe(
            Converter::new(config.sample_rate, config.channels)?,
            QUEUE_FRAMES,
        );
        let tx = Arc::new(Mutex::new(tx));
        let reopen = Arc::new(AtomicBool::new(false));
        let stream = start_stream(&device, supported.sample_format(), config, &tx, &reopen)?;
        Ok(Box::new(WasapiStream {
            rx,
            stream: Some(stream),
            tx,
            reopen,
        }))
    }
}

/// Dropping it drops the cpal stream, which stops capture and releases the endpoint.
struct WasapiStream {
    rx: FrameRx,
    stream: Option<cpal::Stream>,
    tx: Arc<Mutex<FrameTx>>,
    reopen: Arc<AtomicBool>,
}

impl WasapiStream {
    /// Reopen on the reader thread. The cpal error callback only raises the flag: rebuilding a
    /// stream from inside that callback would re-enter WASAPI on the audio thread.
    fn follow_default(&mut self) -> Result<(), AudioError> {
        if !self.reopen.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        self.stream.take();
        match open_default(&self.tx, &self.reopen, true) {
            Ok(stream) => {
                self.stream = Some(stream);
                Ok(())
            }
            Err(e) => Err(after_reopen_error(e)),
        }
    }
}

impl AudioStream for WasapiStream {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
        // Frames already queued stay ahead of a reopen, the same way they stay ahead of a fault.
        match self.rx.next_frame(Duration::ZERO) {
            Ok(Some(frame)) => return Ok(Some(frame)),
            Err(e) => return Err(e),
            Ok(None) => {}
        }
        self.follow_default()?;
        self.rx.next_frame(timeout)
    }
}

fn open_default(
    tx: &Arc<Mutex<FrameTx>>,
    reopen: &Arc<AtomicBool>,
    retune: bool,
) -> Result<cpal::Stream, AudioError> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or(AudioError::NoDevice)?;
    let supported = device.default_input_config().map_err(opening)?;
    let config = supported.config();
    if retune {
        tx.lock()
            .unwrap_or_else(|p| p.into_inner())
            .retune(config.sample_rate, config.channels)?;
    }
    start_stream(&device, supported.sample_format(), config, tx, reopen)
}

fn start_stream(
    device: &cpal::Device,
    format: SampleFormat,
    config: cpal::StreamConfig,
    tx: &Arc<Mutex<FrameTx>>,
    reopen: &Arc<AtomicBool>,
) -> Result<cpal::Stream, AudioError> {
    let stream = match format {
        SampleFormat::F32 => build::<f32>(device, config, tx, reopen),
        SampleFormat::F64 => build::<f64>(device, config, tx, reopen),
        SampleFormat::I16 => build::<i16>(device, config, tx, reopen),
        SampleFormat::I24 => build::<cpal::I24>(device, config, tx, reopen),
        SampleFormat::I32 => build::<i32>(device, config, tx, reopen),
        SampleFormat::I8 => build::<i8>(device, config, tx, reopen),
        SampleFormat::U8 => build::<u8>(device, config, tx, reopen),
        SampleFormat::U16 => build::<u16>(device, config, tx, reopen),
        other => Err(AudioError::Format(format!(
            "WASAPI mix format uses {other:?} samples, which Orbiter does not convert"
        ))),
    }?;
    stream.play().map_err(opening)?;
    Ok(stream)
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    tx: &Arc<Mutex<FrameTx>>,
    reopen: &Arc<AtomicBool>,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let fault = tx.lock().unwrap_or_else(|p| p.into_inner()).fault();
    let data_tx = tx.clone();
    let reopen = reopen.clone();
    let mut scratch: Vec<f32> = Vec::new();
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
            move |e: cpal::Error| match stream_signal(kind(e.kind()), &e.to_string()) {
                StreamSignal::Ignore => {}
                StreamSignal::Reopen => reopen.store(true, Ordering::SeqCst),
                StreamSignal::Fatal(err) => fault.set(err),
            },
            None,
        )
        .map_err(opening)
}

fn opening(e: cpal::Error) -> AudioError {
    super::audio::classify(kind(e.kind()), &e.to_string(), Phase::Opening)
        .unwrap_or_else(|| AudioError::Backend(format!("WASAPI: {e}")))
}

fn kind(k: cpal::ErrorKind) -> Kind {
    use cpal::ErrorKind as K;
    match k {
        K::DeviceBusy => Kind::DeviceBusy,
        K::DeviceChanged => Kind::DeviceChanged,
        K::DeviceNotAvailable => Kind::DeviceNotAvailable,
        K::HostUnavailable => Kind::HostUnavailable,
        K::PermissionDenied => Kind::PermissionDenied,
        K::RealtimeDenied => Kind::RealtimeDenied,
        K::StreamInvalidated => Kind::StreamInvalidated,
        K::UnsupportedConfig => Kind::UnsupportedConfig,
        K::Xrun => Kind::Xrun,
        _ => Kind::Other,
    }
}
