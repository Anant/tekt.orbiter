//! Shows a recording's words while it is still being made, without ever blocking capture.
//!
//! The capture loop hands over each frame once. A worker feeds them to [`Live`], which keeps
//! finished utterances, so the final text needs only what is left.
use super::live::Live;
use super::*;
use std::sync::mpsc::{channel, Sender};
use std::time::Instant;

/// Once words are showing, or a reading failed, rest this many times longer than it took, so a slow
/// engine is not kept running, or a broken one reloaded, for the whole recording.
const REST: u32 = 2;

#[derive(Clone, serde::Serialize, Debug)]
pub struct Transcript {
    pub session_id: u64,
    pub text: String,
    pub is_final: bool,
    pub seq: u64,
    pub elapsed_ms: u64,
}
pub type Sink = Arc<dyn Fn(Transcript) + Send + Sync>;

/// Unbounded, because a dropped frame would be a hole in the recording. It holds at most the
/// recording itself.
pub(super) struct Frames(Sender<Vec<i16>>);

impl Frames {
    pub fn offer(&self, samples: &[i16]) {
        let _ = self.0.send(samples.to_vec());
    }
}

pub(super) struct Preview {
    worker: Worker<(Live, u64)>,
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
    ) -> Option<(Frames, Self)> {
        let (tx, rx) = channel::<Vec<i16>>();
        let start = Instant::now();
        let id = session.id.0;
        let emit = sink.clone();
        let worker = controller
            .spawn(session, move |cancel| {
                let stopping = || end.load(Ordering::Acquire) || cancel.is_cancelled();
                let (mut live, mut shown, mut seq) = (Live::default(), String::new(), 0);
                // Load the model while the user is still drawing breath. A failure here comes
                // back from the final pass, which reports it.
                let _ = engine.prepare(cancel);
                let mut rest_until = Instant::now();
                while let Ok(frame) = rx.recv() {
                    live.push(&frame);
                    rx.try_iter().for_each(|frame| live.push(&frame));
                    if stopping() {
                        break;
                    }
                    if Instant::now() < rest_until {
                        continue;
                    }
                    let began = Instant::now();
                    let read = live.read(engine.as_ref(), cancel);
                    if stopping() {
                        break;
                    }
                    if !matches!(&read, Ok(text) if text.as_deref().unwrap_or("").is_empty()) {
                        rest_until = Instant::now() + began.elapsed() * REST;
                    }
                    let Ok(Some(text)) = read else {
                        continue;
                    };
                    if text != shown {
                        shown.clone_from(&text);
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
                (live, seq)
            })
            .ok()?;
        Some((
            Frames(tx),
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
        let (mut live, seq) = loop {
            match self.worker.join(FRAME_POLL) {
                Outcome::Done(done) => break done,
                Outcome::Pending => continue,
                Outcome::Cancelled => return Err(SttError::Cancelled),
            }
        };
        // The capture worker's copy is the recording. The preview saw a prefix of it.
        live.push(&samples[live.heard()..]);
        let text = live.finish(engine, cancel)?;
        cancel.check().map_err(|_| SttError::Cancelled)?;
        (self.sink)(Transcript {
            session_id: self.id,
            text: text.clone(),
            is_final: true,
            seq: seq + 1,
            elapsed_ms: self.start.elapsed().as_millis() as u64,
        });
        Ok(text)
    }
}

/// A recording made without a preview. A local engine still gets it one utterance at a time.
pub(super) fn transcribe(
    engine: &dyn Transcriber,
    samples: &[i16],
    cancel: &CancelToken,
) -> Result<String, SttError> {
    if !engine.local_preview() {
        return engine.transcribe(samples, cancel);
    }
    let mut live = Live::default();
    live.push(samples);
    live.finish(engine, cancel)
}

#[cfg(test)]
mod tests {
    use super::super::endpoint::{tests::tone, MAX_UTTERANCE};
    use super::*;
    use crate::os::fake::FakeAudioIn;

    /// Reads as the number of samples it was given, after a word two readings can agree on.
    struct Local;
    impl Transcriber for Local {
        fn local_preview(&self) -> bool {
            true
        }
        fn transcribe(&self, samples: &[i16], _: &CancelToken) -> Result<String, SttError> {
            Ok(format!("heard {}", samples.len()))
        }
    }

    type Events = std::sync::mpsc::Receiver<Transcript>;

    fn preview(controller: &Controller, session: &Session) -> (Frames, Preview, Events) {
        let (tx, rx) = channel();
        let (frames, preview) = Preview::start(
            controller,
            session,
            Arc::new(Local),
            Arc::new(move |event| tx.send(event).unwrap()),
            Arc::default(),
        )
        .unwrap();
        (frames, preview, rx)
    }

    fn next(events: &Events) -> Transcript {
        events.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    #[test]
    fn events_are_ordered_and_the_final_text_covers_audio_the_preview_never_saw() {
        let controller = Controller::default();
        let session = controller.begin(SessionKind::VoiceSearch).unwrap();
        let (frames, preview, events) = preview(&controller, &session);
        let mut samples = tone(600, -25.0);
        frames.offer(&samples);
        // The second reading is the one that can agree with the first.
        while events.try_recv().map(|e| e.text) != Ok("heard".into()) {
            samples.extend(tone(20, -25.0));
            frames.offer(&samples[samples.len() - 320..]);
            std::thread::sleep(Duration::from_millis(1));
        }
        samples.extend(tone(1_000, -65.0));
        frames.offer(&samples[samples.len() - 16_000..]);
        let settled = next(&events);
        drop(frames);
        samples.extend(tone(300, -25.0));
        let text = preview.finish(&Local, &samples, &session.token).unwrap();
        let last = next(&events);
        assert_eq!(text, format!("heard {}", samples.len()));
        assert_eq!((last.is_final, last.text), (true, text));
        assert!(!settled.is_final && settled.seq == 2 && last.seq == 3);
        assert_eq!(last.session_id, session.id.0);
        assert!(settled.elapsed_ms <= last.elapsed_ms);
    }

    #[test]
    fn a_stop_ends_the_preview_and_discards_the_final_text() {
        let controller = Controller::default();
        let session = controller.begin(SessionKind::VoiceSearch).unwrap();
        let (frames, preview, events) = preview(&controller, &session);
        controller.stop(StopReason::Hotkey);
        let samples = tone(600, -25.0);
        frames.offer(&samples);
        assert_eq!(
            preview.finish(&Local, &samples, &session.token),
            Err(SttError::Cancelled)
        );
        assert!(events.recv_timeout(Duration::from_secs(5)).is_err());
    }

    #[test]
    fn an_engine_that_fails_slowly_is_not_retried_on_every_frame() {
        struct Broken(std::sync::atomic::AtomicUsize);
        impl Transcriber for Broken {
            fn transcribe(&self, _: &[i16], _: &CancelToken) -> Result<String, SttError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(100));
                Err(SttError::Engine("refused to load".into()))
            }
        }
        let engine = Arc::new(Broken(Default::default()));
        let controller = Controller::default();
        let session = controller.begin(SessionKind::VoiceSearch).unwrap();
        let (frames, preview) = Preview::start(
            &controller,
            &session,
            engine.clone(),
            Arc::new(|_| panic!("a failed reading was shown")),
            Arc::default(),
        )
        .unwrap();
        let samples = tone(6_000, -25.0);
        let began = Instant::now();
        for frame in samples.chunks(960) {
            frames.offer(frame);
            std::thread::sleep(Duration::from_millis(6));
        }
        let spent = began.elapsed();
        drop(frames);
        assert!(matches!(
            preview.finish(engine.as_ref(), &samples, &session.token),
            Err(SttError::Engine(_))
        ));
        // Each failure takes 100 ms and rests 200. The last two are the final pass and a reading
        // that had already started.
        let most = spent.as_millis() as usize / 300 + 3;
        let calls = engine.0.load(Ordering::SeqCst);
        assert!(calls <= most, "{calls} attempts in {spent:?}");
    }

    #[test]
    fn a_long_recording_is_split_for_a_local_engine_and_sent_whole_to_a_hosted_one() {
        struct Hosted;
        impl Transcriber for Hosted {
            fn transcribe(&self, samples: &[i16], _: &CancelToken) -> Result<String, SttError> {
                Local.transcribe(samples, &CancelToken::default())
            }
        }
        let samples = tone(20_000, -25.0);
        let token = CancelToken::default();
        let split = transcribe(&Local, &samples, &token).unwrap();
        let pieces: Vec<usize> = split.split(' ').filter_map(|w| w.parse().ok()).collect();
        assert!(pieces.len() > 1 && pieces.iter().all(|n| *n <= MAX_UTTERANCE));
        assert_eq!(pieces.iter().sum::<usize>(), samples.len());
        assert_eq!(
            transcribe(&Hosted, &samples, &token),
            Ok("heard 320000".into())
        );
    }

    #[test]
    fn capture_previews_only_for_opted_in_engines() {
        struct Batch;
        impl Transcriber for Batch {
            fn transcribe(&self, samples: &[i16], _: &CancelToken) -> Result<String, SttError> {
                assert_eq!(samples.len(), 26 * 320);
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
            let (tx, rx) = channel();
            ptt.preview_sink = Some(Arc::new(move |event| tx.send(event).unwrap()));
            assert!(matches!(
                ptt.on_hotkey(Edge::Pressed).unwrap(),
                Step::Listening(_)
            ));
            let Step::Transcribing(utterance) = ptt.on_hotkey(Edge::Released).unwrap() else {
                panic!()
            };
            assert_eq!(utterance.recorded, Duration::from_millis(520));
            let text = utterance.wait(Duration::from_secs(5)).unwrap().unwrap();
            if local {
                let last = rx.try_recv().unwrap();
                assert!(last.is_final);
                assert_eq!((last.text, text.as_str()), (text.clone(), "heard 8320"));
            } else {
                assert_eq!(text, "batch");
            }
            assert!(rx.try_recv().is_err());
        }
    }

    /// 16 kHz mono 16-bit WAV files named `<anything>_<sample the first word starts at>.wav`, from
    /// `ORBIT_STT_SPEECH_DIR`, and the model in `ORBIT_STT_MODEL_DIR`. CI sets neither.
    #[cfg(feature = "stt-local")]
    fn real_speech() -> Option<(Arc<dyn Transcriber>, Vec<(u64, Vec<i16>)>)> {
        let dir = |name| std::env::var_os(name).filter(|dir| !dir.is_empty());
        let (model, speech) = (dir("ORBIT_STT_MODEL_DIR")?, dir("ORBIT_STT_SPEECH_DIR")?);
        let engine = crate::stt::sherpa::SherpaStt::new(model);
        engine.prepare(&CancelToken::default()).unwrap();
        let mut paths: Vec<_> = std::fs::read_dir(speech)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        let clips = paths.iter().map(|path| {
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let samples = std::fs::read(path).unwrap()[44..]
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect();
            (stem.rsplit('_').next().unwrap().parse().unwrap(), samples)
        });
        Some((Arc::new(engine), clips.collect()))
    }

    /// Fed at the speed it was spoken, so the wait measured is the one a user would see.
    #[cfg(feature = "stt-local")]
    #[test]
    fn real_model_shows_first_words_within_500_ms() {
        let Some((engine, clips)) = real_speech() else {
            return;
        };
        let mut waits = Vec::new();
        for (onset, samples) in &clips {
            let controller = Controller::default();
            let session = controller.begin(SessionKind::VoiceSearch).unwrap();
            let (tx, events) = channel();
            let began = Instant::now();
            let (frames, preview) = Preview::start(
                &controller,
                &session,
                engine.clone(),
                Arc::new(move |event: Transcript| tx.send((began.elapsed(), event)).unwrap()),
                Arc::default(),
            )
            .unwrap();
            for (i, frame) in samples.chunks(320).enumerate() {
                let due = Duration::from_millis(20 * (i as u64 + 1));
                std::thread::sleep(due.saturating_sub(began.elapsed()));
                frames.offer(frame);
            }
            drop(frames);
            let released = Instant::now();
            let text = preview.finish(engine.as_ref(), samples, &session.token);
            let final_ms = released.elapsed().as_millis();
            let (at, first) = events.recv().unwrap();
            let wait = at.as_millis() as i64 - *onset as i64 / 16;
            eprintln!(
                "{wait:>5} ms {:?} | final after {final_ms} ms: {text:?}",
                first.text
            );
            waits.push(wait);
        }
        waits.sort_unstable();
        let (median, p95) = (waits[waits.len() / 2], waits[(waits.len() - 1) * 95 / 100]);
        let met = waits.iter().filter(|wait| **wait < 500).count();
        eprintln!(
            "first words: median {median} ms, p95 {p95} ms, under 500 ms {met}/{}",
            waits.len()
        );
        assert!(median < 500, "median first word took {median} ms");
    }

    #[cfg(feature = "stt-local")]
    #[test]
    fn real_model_finishes_a_long_recording_within_its_limit() {
        let Some((engine, clips)) = real_speech() else {
            return;
        };
        let once: Vec<i16> = clips.into_iter().flat_map(|(_, samples)| samples).collect();
        let samples: Vec<i16> = once.iter().copied().cycle().take(120 * 16_000).collect();
        let began = Instant::now();
        let text = transcribe(engine.as_ref(), &samples, &CancelToken::default()).unwrap();
        let took = began.elapsed();
        eprintln!("120 s recording took {took:?}: {text}");
        assert!(took < deadline::transcribe_timeout(deadline::recorded(samples.len())));
    }
}
