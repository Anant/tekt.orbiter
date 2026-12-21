//! macOS microphone capture at 16 kHz mono through CoreAudio AudioQueue (`AudioToolbox.framework`).
//!
//! AudioQueue natively converts the default input device to 16 kHz mono signed 16-bit PCM.
//! Dropping the stream synchronously stops and disposes the AudioQueue, immediately releasing the
//! microphone.
//!
//! Note on Apple signing (#162): macOS TCC forgets the microphone grant after every unsigned build,
//! so persistent microphone testing on macOS requires a signed binary.

use crate::os::{AudioError, AudioFrame, AudioIn, AudioStream, CapabilityStatus};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const FRAME_SAMPLES: usize = 320; // 20 ms at 16 kHz
const MAX_QUEUED_FRAMES: usize = 64;

/// CoreAudio / AudioToolbox `OSStatus` codes used to classify failures without parsing text.
pub const OS_STATUS_PARAM_ERR: i32 = -50;
pub const OS_STATUS_FORMAT_UNSUPPORTED: i32 = 0x666d_743f; // 'fmt?'
pub const OS_STATUS_HARDWARE_NOT_RUNNING: i32 = 0x7374_6f70; // 'stop'
pub const OS_STATUS_BAD_DEVICE: i32 = 0x2164_6576; // '!dev'
pub const OS_STATUS_ILLEGAL_OP: i32 = 0x6e6f_7065; // 'nope'
pub const OS_STATUS_PERMISSION_DENIED: i32 = 0x2170_7269; // '!pri'
pub const OS_STATUS_UNIT_UNAUTHORIZED: i32 = -10851;
pub const OS_STATUS_DEVICE_DEAD: i32 = 0x6465_6164; // 'dead'
pub const OS_STATUS_BUSY: i32 = 0x6275_7379; // 'busy'

pub fn map_osstatus(status: i32, opening: bool) -> AudioError {
    match status {
        OS_STATUS_PERMISSION_DENIED | OS_STATUS_ILLEGAL_OP | OS_STATUS_UNIT_UNAUTHORIZED => {
            AudioError::PermissionDenied
        }
        OS_STATUS_FORMAT_UNSUPPORTED | OS_STATUS_PARAM_ERR => AudioError::Format(format!(
            "CoreAudio rejected 16 kHz mono PCM (OSStatus {status})"
        )),
        OS_STATUS_HARDWARE_NOT_RUNNING | OS_STATUS_BAD_DEVICE if opening => AudioError::NoDevice,
        OS_STATUS_HARDWARE_NOT_RUNNING | OS_STATUS_BAD_DEVICE | OS_STATUS_DEVICE_DEAD => {
            AudioError::DeviceLost
        }
        OS_STATUS_BUSY => AudioError::Busy,
        other => AudioError::Backend(format!("CoreAudio OSStatus {other}")),
    }
}

pub fn status_after_open(result: &Result<(), AudioError>) -> CapabilityStatus {
    const BACKEND: &str = "Core Audio, microphone consent";
    const FALLBACK: &str = "typed Find";
    match result {
        Ok(()) => CapabilityStatus::available("microphone opened at 16 kHz mono", BACKEND),
        Err(AudioError::NoDevice) => {
            CapabilityStatus::missing("no macOS audio input device was found", BACKEND, FALLBACK)
        }
        Err(AudioError::PermissionDenied) => CapabilityStatus::denied(
            "macOS microphone permission was denied (unsigned builds require #162)",
            BACKEND,
            FALLBACK,
        ),
        Err(_) => CapabilityStatus::unknown(
            "the microphone could not be opened right now",
            BACKEND,
            FALLBACK,
        ),
    }
}

/// Bounded in-memory queue between the CoreAudio callback thread and `AudioStream::next_frame`.
#[derive(Clone)]
pub(crate) struct FramePipe {
    inner: Arc<(Mutex<PipeState>, Condvar)>,
}

struct PipeState {
    frames: VecDeque<AudioFrame>,
    next_sample: u64,
    closed: bool,
    error: Option<AudioError>,
    capacity: usize,
}

impl FramePipe {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            inner: Arc::new((
                Mutex::new(PipeState {
                    frames: VecDeque::with_capacity(capacity),
                    next_sample: 0,
                    closed: false,
                    error: None,
                    capacity: capacity.max(1),
                }),
                Condvar::new(),
            )),
        }
    }

    pub(crate) fn push(&self, samples: Vec<i16>) {
        let (lock, cv) = &*self.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        if st.closed {
            return;
        }
        let first_sample = st.next_sample;
        st.next_sample += samples.len() as u64;
        if st.frames.len() >= st.capacity {
            st.frames.pop_front();
        }
        st.frames.push_back(AudioFrame {
            first_sample,
            samples,
        });
        cv.notify_one();
    }

    pub(crate) fn close(&self) {
        let (lock, cv) = &*self.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.closed = true;
        cv.notify_all();
    }

    pub(crate) fn recv_timeout(&self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
        let (lock, cv) = &*self.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(frame) = st.frames.pop_front() {
                return Ok(Some(frame));
            }
            if let Some(err) = st.error.take() {
                return Err(err);
            }
            if st.closed {
                return Err(AudioError::Closed);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let (guard, timed_out) = cv
                .wait_timeout(st, remaining)
                .unwrap_or_else(|e| e.into_inner());
            st = guard;
            if timed_out.timed_out() && st.frames.is_empty() && st.error.is_none() && !st.closed {
                return Ok(None);
            }
        }
    }
}

/// macOS `AudioIn` adapter backed by CoreAudio AudioQueue.
#[derive(Default)]
pub struct MacAudioIn;

impl MacAudioIn {
    pub fn new() -> Self {
        Self
    }
}

impl AudioIn for MacAudioIn {
    fn open(&mut self) -> Result<Box<dyn AudioStream>, AudioError> {
        #[cfg(target_os = "macos")]
        {
            core_audio::open_stream()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(AudioError::Backend(
                "MacAudioIn is only available on macOS".into(),
            ))
        }
    }
}

#[cfg(target_os = "macos")]
mod core_audio {
    use super::*;
    use crate::os::SAMPLE_RATE_HZ;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};

    const K_AUDIO_OBJECT_SYSTEM_OBJECT: u32 = 1;
    const K_AUDIO_OBJECT_UNKNOWN: u32 = 0;
    const K_AUDIO_HARDWARE_PROPERTY_DEFAULT_INPUT_DEVICE: u32 = 0x6449_6e20; // 'dIn '
    const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: u32 = 0x676c_6f62; // 'glob'
    const K_AUDIO_FORMAT_LINEAR_PCM: u32 = 0x6c70_636d; // 'lpcm'
    const K_LINEAR_PCM_SIGNED_PACKED: u32 = (1 << 2) | (1 << 3);
    const BUFFER_COUNT: usize = 3;

    type AudioQueueRef = *mut c_void;

    #[repr(C)]
    struct AudioObjectPropertyAddress {
        m_selector: u32,
        m_scope: u32,
        m_element: u32,
    }

    #[repr(C)]
    struct AudioStreamBasicDescription {
        m_sample_rate: f64,
        m_format_id: u32,
        m_format_flags: u32,
        m_bytes_per_packet: u32,
        m_frames_per_packet: u32,
        m_bytes_per_frame: u32,
        m_channels_per_frame: u32,
        m_bits_per_channel: u32,
        m_reserved: u32,
    }

    #[repr(C)]
    struct AudioQueueBuffer {
        m_audio_data_bytes_capacity: u32,
        m_audio_data: *mut c_void,
        m_audio_data_byte_size: u32,
        m_user_data: *mut c_void,
        m_packet_description_capacity: u32,
        m_packet_descriptions: *mut c_void,
        m_packet_description_count: u32,
    }

    type AudioQueueInputCallback = unsafe extern "C" fn(
        in_user_data: *mut c_void,
        in_aq: AudioQueueRef,
        in_buffer: *mut AudioQueueBuffer,
        in_start_time: *const c_void,
        in_num_packets: u32,
        in_packet_desc: *const c_void,
    );

    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectGetPropertyData(
            in_object_id: u32,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            io_data_size: *mut u32,
            out_data: *mut c_void,
        ) -> i32;
    }

    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {
        fn AudioQueueNewInput(
            in_format: *const AudioStreamBasicDescription,
            in_callback_proc: AudioQueueInputCallback,
            in_user_data: *mut c_void,
            in_callback_run_loop: *mut c_void,
            in_callback_run_loop_mode: *const c_void,
            in_flags: u32,
            out_aq: *mut AudioQueueRef,
        ) -> i32;
        fn AudioQueueAllocateBuffer(
            in_aq: AudioQueueRef,
            in_buffer_byte_size: u32,
            out_buffer: *mut *mut AudioQueueBuffer,
        ) -> i32;
        fn AudioQueueEnqueueBuffer(
            in_aq: AudioQueueRef,
            in_buffer: *mut AudioQueueBuffer,
            in_num_packet_descs: u32,
            in_packet_descs: *const c_void,
        ) -> i32;
        fn AudioQueueStart(in_aq: AudioQueueRef, in_start_time: *const c_void) -> i32;
        fn AudioQueueStop(in_aq: AudioQueueRef, in_immediate: u8) -> i32;
        fn AudioQueueDispose(in_aq: AudioQueueRef, in_immediate: u8) -> i32;
    }

    struct CallbackContext {
        pipe: FramePipe,
        stopped: AtomicBool,
    }

    unsafe extern "C" fn input_callback(
        in_user_data: *mut c_void,
        in_aq: AudioQueueRef,
        in_buffer: *mut AudioQueueBuffer,
        _in_start_time: *const c_void,
        _in_num_packets: u32,
        _in_packet_desc: *const c_void,
    ) {
        if in_user_data.is_null() || in_buffer.is_null() {
            return;
        }
        let ctx = &*(in_user_data as *const CallbackContext);
        if ctx.stopped.load(Ordering::SeqCst) {
            return;
        }
        let buf = &*in_buffer;
        let sample_count = (buf.m_audio_data_byte_size as usize) / std::mem::size_of::<i16>();
        if sample_count > 0 && !buf.m_audio_data.is_null() {
            let slice = std::slice::from_raw_parts(buf.m_audio_data as *const i16, sample_count);
            ctx.pipe.push(slice.to_vec());
        }
        if !ctx.stopped.load(Ordering::SeqCst) {
            let _ = AudioQueueEnqueueBuffer(in_aq, in_buffer, 0, ptr::null());
        }
    }

    struct MacAudioStream {
        queue: AudioQueueRef,
        ctx: *mut CallbackContext,
        pipe: FramePipe,
    }

    unsafe impl Send for MacAudioStream {}

    impl AudioStream for MacAudioStream {
        fn next_frame(&mut self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
            self.pipe.recv_timeout(timeout)
        }
    }

    impl Drop for MacAudioStream {
        fn drop(&mut self) {
            unsafe {
                (*self.ctx).stopped.store(true, Ordering::SeqCst);
                let _ = AudioQueueStop(self.queue, 1);
                let _ = AudioQueueDispose(self.queue, 1);
                self.pipe.close();
                drop(Box::from_raw(self.ctx));
            }
        }
    }

    fn has_default_input_device() -> Result<(), AudioError> {
        let addr = AudioObjectPropertyAddress {
            m_selector: K_AUDIO_HARDWARE_PROPERTY_DEFAULT_INPUT_DEVICE,
            m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            m_element: 0,
        };
        let mut device_id: u32 = K_AUDIO_OBJECT_UNKNOWN;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &addr,
                0,
                ptr::null(),
                &mut size,
                &mut device_id as *mut u32 as *mut c_void,
            )
        };
        if status != 0 {
            return Err(map_osstatus(status, true));
        }
        if device_id == K_AUDIO_OBJECT_UNKNOWN {
            return Err(AudioError::NoDevice);
        }
        Ok(())
    }

    pub fn open_stream() -> Result<Box<dyn AudioStream>, AudioError> {
        has_default_input_device()?;

        let asbd = AudioStreamBasicDescription {
            m_sample_rate: SAMPLE_RATE_HZ as f64,
            m_format_id: K_AUDIO_FORMAT_LINEAR_PCM,
            m_format_flags: K_LINEAR_PCM_SIGNED_PACKED,
            m_bytes_per_packet: 2,
            m_frames_per_packet: 1,
            m_bytes_per_frame: 2,
            m_channels_per_frame: 1,
            m_bits_per_channel: 16,
            m_reserved: 0,
        };

        let pipe = FramePipe::new(MAX_QUEUED_FRAMES);
        let ctx = Box::into_raw(Box::new(CallbackContext {
            pipe: pipe.clone(),
            stopped: AtomicBool::new(false),
        }));

        let mut queue: AudioQueueRef = ptr::null_mut();
        let status = unsafe {
            AudioQueueNewInput(
                &asbd,
                input_callback,
                ctx as *mut c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
                &mut queue,
            )
        };
        if status != 0 || queue.is_null() {
            unsafe { drop(Box::from_raw(ctx)) };
            return Err(map_osstatus(status, true));
        }

        let buf_bytes = (FRAME_SAMPLES * std::mem::size_of::<i16>()) as u32;
        for _ in 0..BUFFER_COUNT {
            let mut buf: *mut AudioQueueBuffer = ptr::null_mut();
            let s1 = unsafe { AudioQueueAllocateBuffer(queue, buf_bytes, &mut buf) };
            let s2 = if s1 == 0 {
                unsafe { AudioQueueEnqueueBuffer(queue, buf, 0, ptr::null()) }
            } else {
                s1
            };
            if s2 != 0 {
                unsafe {
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx));
                }
                return Err(map_osstatus(s2, true));
            }
        }

        let start_status = unsafe { AudioQueueStart(queue, ptr::null()) };
        if start_status != 0 {
            unsafe {
                let _ = AudioQueueDispose(queue, 1);
                drop(Box::from_raw(ctx));
            }
            return Err(map_osstatus(start_status, true));
        }

        Ok(Box::new(MacAudioStream { queue, ctx, pipe }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::CapabilityState;

    #[test]
    fn maps_coreaudio_osstatus_codes() {
        assert_eq!(
            map_osstatus(OS_STATUS_PERMISSION_DENIED, true),
            AudioError::PermissionDenied
        );
        assert_eq!(
            map_osstatus(OS_STATUS_BAD_DEVICE, true),
            AudioError::NoDevice
        );
        assert_eq!(
            map_osstatus(OS_STATUS_BAD_DEVICE, false),
            AudioError::DeviceLost
        );
        assert_eq!(map_osstatus(OS_STATUS_BUSY, true), AudioError::Busy);
        assert!(matches!(
            map_osstatus(OS_STATUS_FORMAT_UNSUPPORTED, true),
            AudioError::Format(_)
        ));
    }

    #[test]
    fn status_after_open_maps_probe_results() {
        assert_eq!(status_after_open(&Ok(())).state, CapabilityState::Available);
        assert_eq!(
            status_after_open(&Err(AudioError::NoDevice)).state,
            CapabilityState::Missing
        );
        assert_eq!(
            status_after_open(&Err(AudioError::PermissionDenied)).state,
            CapabilityState::Denied
        );
    }

    #[test]
    fn frame_pipe_tracks_sample_indices_and_closes() {
        let pipe = FramePipe::new(2);
        pipe.push(vec![10, 20]);
        pipe.push(vec![30, 40]);
        pipe.push(vec![50, 60]);

        let first = pipe
            .recv_timeout(Duration::from_millis(10))
            .unwrap()
            .unwrap();
        assert_eq!(first.first_sample, 2);
        assert_eq!(first.samples, vec![30, 40]);

        let second = pipe
            .recv_timeout(Duration::from_millis(10))
            .unwrap()
            .unwrap();
        assert_eq!(second.first_sample, 4);
        assert_eq!(second.samples, vec![50, 60]);

        pipe.close();
        assert_eq!(
            pipe.recv_timeout(Duration::from_millis(5)),
            Err(AudioError::Closed)
        );
    }
}
