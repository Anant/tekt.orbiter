//! Desktop glue for voice: consent, the session controller, the kill switch and the commands
//! the window calls. `voice/` itself names no Tauri type.

use crate::os::{self, AudioIn, KillSwitch, KillTrip};
use crate::session::{CancelToken, Controller, Phase, SessionKind, Snapshot, StopReason};
use crate::voice::consent::{refuse_reason, MicConsent};
use crate::voice::{PushToTalk, Step, SttError, Transcriber};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub struct VoiceHost {
    pub controller: Controller,
    consent: Mutex<MicConsent>,
    kill: Mutex<Box<dyn KillSwitch>>,
    kill_armed: Mutex<bool>,
    ptt: Mutex<PushToTalk>,
    last_error: Mutex<Option<String>>,
}

#[derive(Serialize, Clone, Debug)]
pub struct VoiceStatus {
    pub consent: MicConsent,
    pub microphone: bool,
    pub listening: bool,
    pub phase: Option<Phase>,
    pub kind: Option<SessionKind>,
    pub last_stop: Option<StopReason>,
    pub kill_switch: bool,
    pub error: Option<String>,
    pub snapshot: Snapshot,
}

struct MissingStt;

impl Transcriber for MissingStt {
    fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
        cancel.check().map_err(|_| SttError::Cancelled)?;
        Err(SttError::Missing(
            "speech recognition is not installed yet".into(),
        ))
    }
}

impl VoiceHost {
    pub fn new() -> Self {
        Self::with_devices(
            Box::new(os::UnavailableAudio {
                reason: os::AudioError::Backend("the microphone adapter is not built yet".into()),
            }),
            Arc::new(MissingStt),
        )
    }

    pub fn with_devices(audio: Box<dyn AudioIn>, stt: Arc<dyn Transcriber>) -> Self {
        let controller = Controller::default();
        Self {
            ptt: Mutex::new(PushToTalk::new(controller.clone(), audio, stt, true)),
            controller,
            consent: Mutex::new(MicConsent::Unset),
            kill: Mutex::new(os::kill_switch()),
            kill_armed: Mutex::new(false),
            last_error: Mutex::new(None),
        }
    }

    pub fn load_consent(&self, raw: Option<&str>) {
        let consent = raw.map(MicConsent::parse).unwrap_or(MicConsent::Unset);
        *self.consent.lock().unwrap_or_else(|e| e.into_inner()) = consent;
    }

    pub fn set_consent(&self, consent: MicConsent) {
        *self.consent.lock().unwrap_or_else(|e| e.into_inner()) = consent;
        if !consent.allows_mic() {
            self.stop(StopReason::Indicator);
            self.disarm_kill_switch();
        }
    }

    /// Apply consent saved by the desktop window or the browser preview, without a restart.
    pub fn apply_saved_consent(&self, app: &AppHandle, raw: Option<&str>) {
        let next = raw.map(MicConsent::parse).unwrap_or(MicConsent::Unset);
        if next == self.consent() {
            if next.allows_mic() {
                self.arm_kill_switch(app.clone());
            }
            return;
        }
        self.set_consent(next);
        if next.allows_mic() {
            self.arm_kill_switch(app.clone());
        }
        let status = self.status();
        let _ = app.emit("voice-status", status);
    }

    pub fn consent(&self) -> MicConsent {
        *self.consent.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn arm_kill_switch(&self, app: AppHandle) {
        let host = app.clone();
        let trip = Arc::new(move |_trip: KillTrip| {
            if let Some(state) = host.try_state::<VoiceHost>() {
                // Stop first. Emitting UI is not allowed to delay the cancel.
                state.stop(StopReason::KillSwitch);
                if let Some(models) = host.try_state::<crate::model_clients::InFlight>() {
                    models.cancel_all();
                }
                let status = state.status();
                let emit_app = host.clone();
                let _ = std::thread::Builder::new()
                    .name("orbit-kill-ui".into())
                    .spawn(move || {
                        let _ = emit_app.emit("voice-status", status);
                    });
            }
        });
        if *self.kill_armed.lock().unwrap_or_else(|e| e.into_inner()) {
            return;
        }
        let mut kill = self.kill.lock().unwrap_or_else(|e| e.into_inner());
        match kill.arm(trip) {
            Ok(()) => *self.kill_armed.lock().unwrap_or_else(|e| e.into_inner()) = true,
            Err(error) => {
                eprintln!("Esc-Esc kill switch unavailable: {error}");
                *self.kill_armed.lock().unwrap_or_else(|e| e.into_inner()) = false;
            }
        }
    }

    pub fn disarm_kill_switch(&self) {
        self.kill.lock().unwrap_or_else(|e| e.into_inner()).disarm();
        *self.kill_armed.lock().unwrap_or_else(|e| e.into_inner()) = false;
    }

    /// Cancels every worker of the live session and returns at once.
    pub fn stop(&self, reason: StopReason) -> Option<crate::session::SessionId> {
        self.clear_error();
        self.controller.stop(reason)
    }

    pub fn ptt(&self, pressed: bool) -> Result<VoiceStatus, String> {
        if pressed {
            if let Some(reason) = refuse_reason(self.consent()) {
                self.set_error(reason);
                return Err(reason.into());
            }
        }
        let edge = if pressed {
            os::Edge::Pressed
        } else {
            os::Edge::Released
        };
        let step = self
            .ptt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .on_hotkey(edge);
        match step {
            Ok(Step::Listening(_)) => {
                self.clear_error();
                Ok(self.status())
            }
            Ok(Step::Transcribing(utterance)) => {
                self.clear_error();
                let status = self.status();
                let _ = std::thread::Builder::new()
                    .name("orbit-stt-wait".into())
                    .spawn(move || {
                        let _ = utterance.wait(Duration::from_secs(120));
                    });
                Ok(status)
            }
            Ok(Step::Ignored) => Ok(self.status()),
            Err(error) => {
                let message = format!("{error:?}");
                self.set_error(&message);
                Err(message)
            }
        }
    }

    pub fn status(&self) -> VoiceStatus {
        let snapshot = self.controller.snapshot();
        let (phase, kind) = snapshot
            .active
            .as_ref()
            .map(|(_, kind, phase)| (Some(*phase), Some(*kind)))
            .unwrap_or((None, None));
        let last_stop = snapshot
            .last_stop
            .as_ref()
            .map(|(_, reason)| reason.clone());
        VoiceStatus {
            consent: self.consent(),
            microphone: self.consent().allows_mic(),
            listening: phase == Some(Phase::Listening),
            phase,
            kind,
            last_stop,
            kill_switch: *self.kill_armed.lock().unwrap_or_else(|e| e.into_inner()),
            error: self
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            snapshot,
        }
    }

    fn set_error(&self, message: &str) {
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(message.to_string());
    }

    fn clear_error(&self) {
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub fn consent_from_settings(settings: &serde_json::Value) -> Option<String> {
    settings
        .get("microphoneConsent")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// Re-read microphone consent from the workspace after any save, including one from the preview.
pub fn sync_consent_from_store(app: &AppHandle) {
    let Some(host) = app.try_state::<VoiceHost>() else {
        return;
    };
    let Some(db) = app.try_state::<crate::Database>() else {
        return;
    };
    let raw = db.0.lock().ok().and_then(|conn| {
        crate::store::load_settings(&conn)
            .ok()
            .and_then(|settings| consent_from_settings(&settings))
    });
    host.apply_saved_consent(app, raw.as_deref());
}

#[tauri::command]
pub fn voice_status(host: tauri::State<VoiceHost>) -> VoiceStatus {
    host.status()
}

#[tauri::command]
pub fn voice_stop(host: tauri::State<VoiceHost>, app: AppHandle) -> VoiceStatus {
    host.stop(StopReason::Indicator);
    if let Some(models) = app.try_state::<crate::model_clients::InFlight>() {
        models.cancel_all();
    }
    let status = host.status();
    let _ = app.emit("voice-status", status.clone());
    status
}

#[tauri::command]
pub fn set_microphone_consent(
    granted: bool,
    host: tauri::State<VoiceHost>,
    app: AppHandle,
) -> VoiceStatus {
    host.set_consent(if granted {
        MicConsent::Granted
    } else {
        MicConsent::Denied
    });
    if granted {
        host.arm_kill_switch(app.clone());
    }
    if !granted {
        if let Some(models) = app.try_state::<crate::model_clients::InFlight>() {
            models.cancel_all();
        }
    }
    let status = host.status();
    let _ = app.emit("voice-status", status.clone());
    status
}

#[tauri::command]
pub fn voice_ptt(
    pressed: bool,
    host: tauri::State<VoiceHost>,
    app: AppHandle,
) -> Result<VoiceStatus, String> {
    let result = host.ptt(pressed);
    let status = host.status();
    let _ = app.emit("voice-status", status);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::{FakeAudioIn, FakeKillSwitch};
    use crate::os::{Edge, KillSwitch, ObservedKey};
    use crate::session::{Phase, SessionKind};
    use std::time::Instant;

    struct SlowStt;
    impl Transcriber for SlowStt {
        fn transcribe(&self, _: &[i16], cancel: &CancelToken) -> Result<String, SttError> {
            cancel
                .wait(Duration::from_secs(60))
                .map_err(|_| SttError::Cancelled)?;
            Ok("too late".into())
        }
    }

    #[test]
    fn listening_is_refused_until_consent_is_granted() {
        let host =
            VoiceHost::with_devices(Box::new(FakeAudioIn::tones(2, 160)), Arc::new(MissingStt));
        assert_eq!(host.consent(), MicConsent::Unset);
        assert!(host.ptt(true).unwrap_err().contains("consent"));
        assert_eq!(host.controller.snapshot().active, None);
        host.set_consent(MicConsent::Granted);
        host.ptt(true).unwrap();
        assert_eq!(
            host.controller.snapshot().active.map(|a| a.2),
            Some(Phase::Listening)
        );
        host.stop(StopReason::Indicator);
        assert_eq!(host.controller.snapshot().active, None);
        assert_eq!(host.status().error, None);
    }

    #[test]
    fn stop_clears_a_microphone_error() {
        let host = VoiceHost::new();
        host.set_consent(MicConsent::Granted);
        assert!(host.ptt(true).is_err());
        assert!(host.status().error.is_some());
        host.stop(StopReason::Indicator);
        assert_eq!(host.status().error, None);
        assert!(!host.status().listening);
    }

    #[test]
    fn saved_consent_updates_the_running_controller() {
        let host = VoiceHost::new();
        host.load_consent(Some("granted"));
        assert!(host.consent().allows_mic());
        host.load_consent(Some("denied"));
        host.set_consent(MicConsent::Denied);
        assert!(!host.consent().allows_mic());
        assert!(!host.status().kill_switch);
    }

    #[test]
    fn stop_cancels_stt_search_and_model_workers_without_waiting() {
        let host = VoiceHost::new();
        host.set_consent(MicConsent::Granted);
        let session = host.controller.begin(SessionKind::VoiceSearch).unwrap();
        host.controller.set_phase(&session, Phase::Working);
        let workers: Vec<_> = ["stt", "search", "model"]
            .into_iter()
            .map(|name| {
                host.controller
                    .spawn(&session, move |cancel: &CancelToken| {
                        let _ = name;
                        cancel.wait(Duration::from_secs(60))
                    })
                    .unwrap()
            })
            .collect();
        let started = Instant::now();
        host.stop(StopReason::KillSwitch);
        // Workers wait 60s. 2s still fails a stop that joined them.
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "stop waited behind a worker"
        );
        for worker in &workers {
            assert_eq!(
                worker.join(Duration::from_secs(5)),
                crate::session::Outcome::Cancelled
            );
        }
        assert_eq!(host.controller.snapshot().active, None);
    }

    #[test]
    fn esc_esc_stops_a_working_session_and_forwards_every_key() {
        let host = VoiceHost::with_devices(Box::new(FakeAudioIn::tones(2, 160)), Arc::new(SlowStt));
        host.set_consent(MicConsent::Granted);
        let mut kill = FakeKillSwitch::default();
        let stop = host.controller.clone();
        kill.arm(Arc::new(move |_| {
            stop.stop(StopReason::KillSwitch);
        }))
        .unwrap();
        host.ptt(true).unwrap();
        host.ptt(false).unwrap();
        assert_eq!(
            host.controller.snapshot().active.map(|a| a.2),
            Some(Phase::Working)
        );
        kill.key(ObservedKey::Escape, Edge::Pressed, 0);
        kill.key(ObservedKey::Escape, Edge::Released, 40);
        assert!(host.controller.snapshot().active.is_some());
        let started = Instant::now();
        kill.key(ObservedKey::Escape, Edge::Pressed, 180);
        kill.key(ObservedKey::Escape, Edge::Released, 220);
        // SlowStt stays in the model until cancel. 2s still fails a stop that waited on it.
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(host.controller.snapshot().active, None);
        assert_eq!(kill.forwarded().len(), 4);
    }
}
