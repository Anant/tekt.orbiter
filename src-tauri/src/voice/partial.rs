//! Preview the trailing eight seconds without blocking capture or queuing stale audio.
use super::*;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::Instant;

const STRIDE: usize = 8_000;
const WINDOW: usize = 8 * 16_000;

#[derive(Clone, serde::Serialize, Debug)]
pub struct Transcript {
    pub session_id: u64,
    pub text: String,
    pub is_final: bool,
    pub seq: u64,
    pub elapsed_ms: u64,
}
pub type Sink = Arc<dyn Fn(Transcript) + Send + Sync>;

pub(super) struct Chunks {
    tx: SyncSender<Vec<i16>>,
    next: usize,
}

impl Chunks {
    pub fn offer(&mut self, samples: &[i16]) {
        if samples.len() >= self.next {
            self.next = samples.len() + STRIDE;
            let start = samples.len().saturating_sub(WINDOW);
            let _ = self.tx.try_send(samples[start..].to_vec());
        }
    }
}

pub(super) struct Preview {
    worker: Worker<u64>,
    sink: Sink,
    id: u64,
    start: Instant,
}

impl Preview {
    pub fn start(
        controller: &Controller,
        session: &Session,
        engine: Arc<dyn Transcriber>,
        sink: Sink,
        end: Arc<AtomicBool>,
    ) -> Option<(Chunks, Self)> {
        let (tx, rx) = sync_channel::<Vec<i16>>(1);
        let start = Instant::now();
        let id = session.id.0;
        let emit = sink.clone();
        let worker = controller
            .spawn(session, move |cancel| {
                let mut seq = 0;
                for samples in rx {
                    if end.load(Ordering::Acquire) || cancel.is_cancelled() {
                        break;
                    }
                    if let Ok(text) = engine.transcribe(&samples, cancel) {
                        if end.load(Ordering::Acquire) || cancel.is_cancelled() {
                            break;
                        }
                        seq += 1;
                        emit(Transcript {
                            session_id: id,
                            text,
                            is_final: false,
                            seq,
                            elapsed_ms: start.elapsed().as_millis() as u64,
                        });
                    }
                }
                seq
            })
            .ok()?;
        Some((
            Chunks { tx, next: STRIDE },
            Self {
                worker,
                sink,
                id,
                start,
            },
        ))
    }

    // Sherpa allows one decode at a time. Only the transcription worker waits
    // for an outstanding preview. Release and microphone handover never do.
    pub fn finish(
        self,
        engine: &dyn Transcriber,
        samples: &[i16],
        cancel: &CancelToken,
    ) -> Result<String, SttError> {
        let seq = loop {
            match self.worker.join(FRAME_POLL) {
                Outcome::Done(seq) => break seq + 1,
                Outcome::Pending => continue,
                Outcome::Cancelled => return Err(SttError::Cancelled),
            }
        };
        let text = engine.transcribe(samples, cancel)?;
        cancel.check().map_err(|_| SttError::Cancelled)?;
        (self.sink)(Transcript {
            session_id: self.id,
            text: text.clone(),
            is_final: true,
            seq,
            elapsed_ms: self.start.elapsed().as_millis() as u64,
        });
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Local;
    impl Transcriber for Local {
        fn local_preview(&self) -> bool {
            true
        }
        fn transcribe(&self, samples: &[i16], _: &CancelToken) -> Result<String, SttError> {
            Ok(format!("{}:{}", samples[0], samples.len()))
        }
    }

    #[test]
    fn ordered_previews_use_bounded_windows_and_final_uses_all_audio() {
        let controller = Controller::default();
        let session = controller.begin(SessionKind::VoiceSearch).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (mut chunks, preview) = Preview::start(
            &controller,
            &session,
            Arc::new(Local),
            Arc::new(move |event| tx.send(event).unwrap()),
            Arc::default(),
        )
        .unwrap();
        let mut samples = vec![2; WINDOW + STRIDE];
        samples[0] = 1;
        chunks.offer(&samples[..STRIDE - 1]);
        assert!(rx.try_recv().is_err());
        let receive = || rx.recv_timeout(Duration::from_secs(2)).unwrap();
        chunks.offer(&samples[..STRIDE]);
        let first = receive();
        chunks.offer(&samples[..STRIDE + 1]);
        chunks.offer(&samples);
        let second = receive();
        drop(chunks);
        preview.finish(&Local, &samples, &session.token).unwrap();
        let last = receive();
        assert_eq!(first.text, "1:8000");
        assert_eq!(second.text, "2:128000");
        assert_eq!(last.text, "1:136000");
        assert!(first.elapsed_ms <= second.elapsed_ms && second.elapsed_ms <= last.elapsed_ms);
        for (i, event) in [first, second, last].iter().enumerate() {
            assert_eq!(event.session_id, session.id.0);
            assert_eq!(event.seq, i as u64 + 1);
            assert_eq!(event.is_final, i == 2);
        }
    }

    #[test]
    fn capture_streams_before_release_only_for_opted_in_engines() {
        use crate::os::fake::FakeAudioIn;
        struct Batch;
        impl Transcriber for Batch {
            fn transcribe(&self, samples: &[i16], _: &CancelToken) -> Result<String, SttError> {
                assert_eq!(samples.len(), STRIDE + 320);
                Ok("batch".into())
            }
        }
        for local in [true, false] {
            let engine: Arc<dyn Transcriber> = if local {
                Arc::new(Local)
            } else {
                Arc::new(Batch)
            };
            let mut ptt = PushToTalk::new(
                Controller::default(),
                Box::new(FakeAudioIn::tones(26, 320)),
                engine,
                true,
            );
            let (tx, rx) = std::sync::mpsc::channel();
            ptt.preview_sink = Some(Arc::new(move |event| tx.send(event).unwrap()));
            let Step::Listening(session) = ptt.on_hotkey(Edge::Pressed).unwrap() else {
                panic!()
            };
            if local {
                let first = rx.recv_timeout(Duration::from_secs(3)).unwrap();
                assert_eq!(first.session_id, session.id.0);
                assert!(!first.is_final);
            }
            let Step::Transcribing(utterance) = ptt.on_hotkey(Edge::Released).unwrap() else {
                panic!()
            };
            let text = utterance.wait(Duration::from_secs(3)).unwrap().unwrap();
            if local {
                let last = rx.try_recv().unwrap();
                assert!(last.is_final);
                assert_eq!(last.text, text);
                assert_eq!(text, "0:8320");
            } else {
                assert_eq!(text, "batch");
            }
            assert!(rx.try_recv().is_err());
        }
    }
}
