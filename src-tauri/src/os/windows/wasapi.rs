//! `AudioIn` over WASAPI shared mode, through cpal. Opens the default capture endpoint in its own
//! mix format and leaves downmixing and resampling to `os::pcm`, so no Windows format conversion
//! (and no exclusive mode, which would take the microphone from other applications) is involved.
//!
//! Samples go from cpal's callback through `pcm::FrameTx` into a bounded queue and nowhere else.
//!
//! Written fresh for #214; nothing here is taken from `opendive`.

use super::audio::{classify, Kind, Phase};
use crate::os::pcm::{pipe, Converter, FrameRx, FrameTx};
use crate::os::{AudioError, AudioFrame, AudioIn, AudioStream};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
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
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, tx),
            SampleFormat::F64 => build::<f64>(&device, config, tx),
            SampleFormat::I16 => build::<i16>(&device, config, tx),
            SampleFormat::I24 => build::<cpal::I24>(&device, config, tx),
            SampleFormat::I32 => build::<i32>(&device, config, tx),
            SampleFormat::I8 => build::<i8>(&device, config, tx),
            SampleFormat::U8 => build::<u8>(&device, config, tx),
            SampleFormat::U16 => build::<u16>(&device, config, tx),
            other => Err(AudioError::Format(format!(
                "WASAPI mix format uses {other:?} samples, which Orbiter does not convert"
            ))),
        }?;
        }?;
        stream.play().map_err(opening)?;
        Ok(Box::new(WasapiStream {
            rx,
            _stream: stream,
        }))
    }
}

/// Dropping it drops the cpal stream, which stops capture and releases the endpoint.
struct WasapiStream {
    rx: FrameRx,
    _stream: cpal::Stream,
}

impl AudioStream for WasapiStream {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
        self.rx.next_frame(timeout)
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut tx: FrameTx,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let fault = tx.fault();
    let mut scratch: Vec<f32> = Vec::new();
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                scratch.clear();
                scratch.extend(data.iter().map(|s| s.to_sample::<f32>()));
                tx.push(&scratch);
            },
            move |e: cpal::Error| {
                if let Some(err) = classify(kind(e.kind()), &e.to_string(), Phase::Streaming) {
                    fault.set(err);
                }
            },
            None,
        )
        .map_err(opening)
}

fn opening(e: cpal::Error) -> AudioError {
    classify(kind(e.kind()), &e.to_string(), Phase::Opening)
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
