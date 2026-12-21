//! Linux microphone capture at 16 kHz mono through PipeWire / PulseAudio (`libpulse-simple.so.0`).
//!
//! `libpulse-simple.so.0` is loaded dynamically at runtime via `dlopen` so builds on CI do not
//! require PulseAudio or ALSA development headers. Dropping the stream stops the reader thread
//! and frees the PulseAudio handle, immediately releasing the microphone.

use crate::os::{AudioError, AudioFrame, AudioIn, AudioStream, CapabilityStatus};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const FRAME_SAMPLES: usize = 320; // 20 ms at 16 kHz
const MAX_QUEUED_FRAMES: usize = 64;

/// PulseAudio `pa_error_code_t` subset used to classify failures without parsing localised strings.
pub const PA_ERR_ACCESS: i32 = 1;
pub const PA_ERR_COMMAND: i32 = 2;
pub const PA_ERR_INVALID: i32 = 3;
pub const PA_ERR_NOENTITY: i32 = 5;
pub const PA_ERR_CONNECTIONREFUSED: i32 = 6;
pub const PA_ERR_CONNECTIONTERMINATED: i32 = 11;
pub const PA_ERR_KILLED: i32 = 12;
pub const PA_ERR_BADSTATE: i32 = 15;
pub const PA_ERR_NODATA: i32 = 16;
pub const PA_ERR_IO: i32 = 25;
pub const PA_ERR_BUSY: i32 = 26;

pub fn map_pulse_error(code: i32, opening: bool) -> AudioError {
    match code {
        PA_ERR_ACCESS => AudioError::PermissionDenied,
        PA_ERR_COMMAND | PA_ERR_INVALID => AudioError::Format(format!(
            "PulseAudio rejected 16 kHz mono s16le (code {code})"
        )),
        PA_ERR_NOENTITY | PA_ERR_CONNECTIONREFUSED | PA_ERR_BADSTATE | PA_ERR_NODATA if opening => {
            AudioError::NoDevice
        }
        PA_ERR_CONNECTIONTERMINATED | PA_ERR_KILLED | PA_ERR_IO | PA_ERR_NOENTITY => {
            AudioError::DeviceLost
        }
        PA_ERR_BUSY => AudioError::Busy,
        other => AudioError::Backend(format!("PulseAudio error code {other}")),
    }
}

pub fn status_after_open(result: &Result<(), AudioError>) -> CapabilityStatus {
    const BACKEND: &str = "PipeWire / PulseAudio";
    const FALLBACK: &str = "typed Find";
    match result {
        Ok(()) => CapabilityStatus::available("microphone opened at 16 kHz mono", BACKEND),
        Err(AudioError::NoDevice) => {
            CapabilityStatus::missing("no Linux audio input device was found", BACKEND, FALLBACK)
        }
        Err(AudioError::PermissionDenied) => {
            CapabilityStatus::denied("microphone access was denied", BACKEND, FALLBACK)
        }
        Err(_) => CapabilityStatus::unknown(
            "the microphone could not be opened right now",
            BACKEND,
            FALLBACK,
        ),
    }
}

/// Bounded in-memory queue between the audio reader thread and `AudioStream::next_frame`.
/// Drops oldest frames on overflow while preserving `first_sample` monotonicity so gaps are visible.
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

    pub(crate) fn fail(&self, err: AudioError) {
        let (lock, cv) = &*self.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        if st.error.is_none() {
            st.error = Some(err);
        }
        st.closed = true;
        cv.notify_all();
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

/// Linux `AudioIn` adapter backed by `libpulse-simple.so.0` (PulseAudio and PipeWire-Pulse).
#[derive(Default)]
pub struct LinuxAudioIn;

impl LinuxAudioIn {
    pub fn new() -> Self {
        Self
    }
}

impl AudioIn for LinuxAudioIn {
    fn open(&mut self) -> Result<Box<dyn AudioStream>, AudioError> {
        #[cfg(target_os = "linux")]
        {
            pulse::open_stream()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(AudioError::Backend(
                "LinuxAudioIn is only available on Linux".into(),
            ))
        }
    }
}

#[cfg(target_os = "linux")]
mod pulse {
    use super::*;
    use crate::os::SAMPLE_RATE_HZ;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::{self, JoinHandle};

    const PA_STREAM_RECORD: i32 = 2;
    const PA_SAMPLE_S16LE: i32 = 3;

    #[repr(C)]
    struct PaSampleSpec {
        format: i32,
        rate: u32,
        channels: u8,
    }

    #[repr(C)]
    struct PaBufferAttr {
        maxlength: u32,
        tlength: u32,
        prebuf: u32,
        minreq: u32,
        fragsize: u32,
    }

    type PaSimpleNewFn = unsafe extern "C" fn(
        server: *const libc::c_char,
        name: *const libc::c_char,
        dir: i32,
        dev: *const libc::c_char,
        stream_name: *const libc::c_char,
        ss: *const PaSampleSpec,
        map: *const c_void,
        attr: *const PaBufferAttr,
        error: *mut i32,
    ) -> *mut c_void;

    type PaSimpleReadFn = unsafe extern "C" fn(
        s: *mut c_void,
        data: *mut c_void,
        bytes: usize,
        error: *mut i32,
    ) -> i32;

    type PaSimpleFreeFn = unsafe extern "C" fn(s: *mut c_void);

    struct PulseLib {
        handle: *mut c_void,
        pa_simple_new: PaSimpleNewFn,
        pa_simple_read: PaSimpleReadFn,
        pa_simple_free: PaSimpleFreeFn,
    }

    unsafe impl Send for PulseLib {}
    unsafe impl Sync for PulseLib {}

    impl PulseLib {
        fn load() -> Result<Self, AudioError> {
            let candidates = [
                b"libpulse-simple.so.0\0".as_slice(),
                b"libpulse-simple.so\0".as_slice(),
            ];
            let mut handle = ptr::null_mut();
            for name in candidates {
                handle = unsafe {
                    libc::dlopen(
                        name.as_ptr() as *const libc::c_char,
                        libc::RTLD_LAZY | libc::RTLD_LOCAL,
                    )
                };
                if !handle.is_null() {
                    break;
                }
            }
            if handle.is_null() {
                return Err(AudioError::NoDevice);
            }
            let sym = |name: &[u8]| -> Option<*mut c_void> {
                let p = unsafe { libc::dlsym(handle, name.as_ptr() as *const libc::c_char) };
                (!p.is_null()).then_some(p)
            };
            let (Some(p_new), Some(p_read), Some(p_free)) = (
                sym(b"pa_simple_new\0"),
                sym(b"pa_simple_read\0"),
                sym(b"pa_simple_free\0"),
            ) else {
                unsafe { libc::dlclose(handle) };
                return Err(AudioError::Backend(
                    "libpulse-simple is missing expected symbols".into(),
                ));
            };
            Ok(Self {
                handle,
                pa_simple_new: unsafe { std::mem::transmute(p_new) },
                pa_simple_read: unsafe { std::mem::transmute(p_read) },
                pa_simple_free: unsafe { std::mem::transmute(p_free) },
            })
        }
    }

    impl Drop for PulseLib {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe { libc::dlclose(self.handle) };
            }
        }
    }

    struct RawHandle(*mut c_void);
    unsafe impl Send for RawHandle {}

    const DROP_JOIN_TIMEOUT: Duration = Duration::from_millis(250);

    struct LinuxAudioStream {
        pipe: FramePipe,
        stop: Arc<AtomicBool>,
        done: Arc<(Mutex<bool>, Condvar)>,
        worker: Option<JoinHandle<()>>,
    }

    impl AudioStream for LinuxAudioStream {
        fn next_frame(&mut self, timeout: Duration) -> Result<Option<AudioFrame>, AudioError> {
            self.pipe.recv_timeout(timeout)
        }
    }

    impl Drop for LinuxAudioStream {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            self.pipe.close();
            if let Some(worker) = self.worker.take() {
                let (lock, cv) = &*self.done;
                let mut finished = lock.lock().unwrap_or_else(|e| e.into_inner());
                let deadline = std::time::Instant::now() + DROP_JOIN_TIMEOUT;
                while !*finished {
                    let Some(rem) = deadline.checked_duration_since(std::time::Instant::now())
                    else {
                        break;
                    };
                    if rem.is_zero() {
                        break;
                    }
                    let (guard, res) = cv
                        .wait_timeout(finished, rem)
                        .unwrap_or_else(|e| e.into_inner());
                    finished = guard;
                    if res.timed_out() {
                        break;
                    }
                }
                if *finished {
                    let _ = worker.join();
                }
                // If pa_simple_read is stalled on a suspended source, detach
                // rather than hanging Stop; the worker owns RawHandle and
                // Arc<PulseLib> and frees both once pa_simple_read returns.
            }
        }
    }

    pub fn open_stream() -> Result<Box<dyn AudioStream>, AudioError> {
        let lib = Arc::new(PulseLib::load()?);
        let ss = PaSampleSpec {
            format: PA_SAMPLE_S16LE,
            rate: SAMPLE_RATE_HZ,
            channels: 1,
        };
        let attr = PaBufferAttr {
            maxlength: u32::MAX,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: (FRAME_SAMPLES * std::mem::size_of::<i16>()) as u32,
        };
        let mut err: i32 = 0;
        let raw_ptr = unsafe {
            (lib.pa_simple_new)(
                ptr::null(),
                b"Orbiter\0".as_ptr() as *const libc::c_char,
                PA_STREAM_RECORD,
                ptr::null(),
                b"voice-input\0".as_ptr() as *const libc::c_char,
                &ss,
                ptr::null(),
                &attr,
                &mut err,
            )
        };
        if raw_ptr.is_null() {
            return Err(map_pulse_error(err, true));
        }
        let raw = RawHandle(raw_ptr);
        let pipe = FramePipe::new(MAX_QUEUED_FRAMES);
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let worker_pipe = pipe.clone();
        let worker_stop = stop.clone();
        let worker_done = done.clone();
        let worker_lib = lib.clone();

        let worker = thread::Builder::new()
            .name("orbit-linux-audio".into())
            .spawn(move || {
                let raw = raw;
                let mut buf = vec![0i16; FRAME_SAMPLES];
                let byte_len = buf.len() * std::mem::size_of::<i16>();
                while !worker_stop.load(Ordering::SeqCst) {
                    let mut read_err: i32 = 0;
                    let rc = unsafe {
                        (worker_lib.pa_simple_read)(
                            raw.0,
                            buf.as_mut_ptr() as *mut c_void,
                            byte_len,
                            &mut read_err,
                        )
                    };
                    if worker_stop.load(Ordering::SeqCst) {
                        break;
                    }
                    if rc < 0 {
                        worker_pipe.fail(map_pulse_error(read_err, false));
                        break;
                    }
                    worker_pipe.push(buf.clone());
                }
                unsafe { (worker_lib.pa_simple_free)(raw.0) };
                worker_pipe.close();
                let (lock, cv) = &*worker_done;
                *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
                cv.notify_all();
            })
            .map_err(|e| {
                unsafe { (lib.pa_simple_free)(raw_ptr) };
                AudioError::Backend(format!("could not spawn audio thread: {e}"))
            })?;

        Ok(Box::new(LinuxAudioStream {
            pipe,
            stop,
            done,
            worker: Some(worker),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::CapabilityState;

    #[test]
    fn frame_pipe_drops_oldest_and_keeps_sample_index_gap_visible() {
        let pipe = FramePipe::new(2);
        pipe.push(vec![1, 2, 3]);
        pipe.push(vec![4, 5, 6]);
        pipe.push(vec![7, 8, 9]);

        let f1 = pipe
            .recv_timeout(Duration::from_millis(10))
            .unwrap()
            .unwrap();
        assert_eq!(f1.first_sample, 3);
        assert_eq!(f1.samples, vec![4, 5, 6]);

        let f2 = pipe
            .recv_timeout(Duration::from_millis(10))
            .unwrap()
            .unwrap();
        assert_eq!(f2.first_sample, 6);
        assert_eq!(f2.samples, vec![7, 8, 9]);

        assert_eq!(pipe.recv_timeout(Duration::from_millis(5)), Ok(None));
        pipe.close();
        assert_eq!(
            pipe.recv_timeout(Duration::from_millis(5)),
            Err(AudioError::Closed)
        );
    }

    #[test]
    fn maps_pulse_error_codes_by_open_vs_streaming_phase() {
        assert_eq!(
            map_pulse_error(PA_ERR_ACCESS, true),
            AudioError::PermissionDenied
        );
        assert_eq!(
            map_pulse_error(PA_ERR_CONNECTIONREFUSED, true),
            AudioError::NoDevice
        );
        assert_eq!(
            map_pulse_error(PA_ERR_NOENTITY, false),
            AudioError::DeviceLost
        );
        assert_eq!(map_pulse_error(PA_ERR_BUSY, true), AudioError::Busy);
        assert!(matches!(
            map_pulse_error(PA_ERR_INVALID, true),
            AudioError::Format(_)
        ));
    }

    #[test]
    fn status_after_open_reflects_probe_outcome() {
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
}
