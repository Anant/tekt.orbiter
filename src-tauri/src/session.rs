//! The one owner of voice, dictation and (Phase 1B) Guide and Drive sessions: what is running,
//! how to cancel it, and which window it may type into. Native hotkeys, the kill switch and HTTP
//! requests from `service.rs` all reach the same controller, so there is one safety path.
//!
//! Stop always wins (principle 9). `stop` takes the state lock only for bookkeeping, never while
//! work runs: STT, model and search calls run on bounded worker threads that hold a
//! `CancelToken`, and stop cancels the token and returns without waiting for them. A worker that
//! finishes after a stop has its result discarded by `Worker::join`, so nothing is applied once
//! the user has said stop, and nothing resumes by itself.
//!
//! OS-neutral: this file names no platform and no Tauri type.

// Host wiring uses the controller; a few helpers are still reached from tests first.
#![allow(dead_code)]

use crate::os::FocusTarget;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

// ---------------------------------------------------------------------------------------------
// Cancellation

/// Shared between the controller and every worker of one session. Cheap to clone, and `wait`
/// wakes as soon as it is cancelled, so a polling loop never sleeps through a stop.
#[derive(Clone, Default)]
pub struct CancelToken(Arc<(Mutex<bool>, Condvar)>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        let (flag, wake) = &*self.0;
        *lock(flag) = true;
        wake.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        *lock(&self.0 .0)
    }

    /// `Err(Cancelled)` once stopped; for `?` between the steps of a worker.
    pub fn check(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }

    /// Sleeps up to `timeout`, waking early on cancel. Use instead of `thread::sleep` in any loop
    /// that polls a browser, a CLI or a server.
    pub fn wait(&self, timeout: Duration) -> Result<(), Cancelled> {
        let (flag, wake) = &*self.0;
        let guard = lock(flag);
        let (guard, _) = wake
            .wait_timeout_while(guard, timeout, |c| !*c)
            .unwrap_or_else(|e| e.into_inner());
        if *guard {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Session state

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionId(pub u64);

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    VoiceSearch,
    Dictation,
    Guide,
    Drive,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The microphone is open (the indicator must be showing).
    Listening,
    /// The microphone is closed; STT, model or search work is in flight.
    Working,
    /// Inserting into the bound focus target (dictation).
    Inserting,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// The session ended normally.
    Finished,
    Hotkey,
    Indicator,
    Spoken,
    KillSwitch,
    /// The user typed, moved the mouse or took focus (principle 9).
    UserInput,
    FocusMoved,
    Failed(String),
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub active: Option<(SessionId, SessionKind, Phase)>,
    pub last_stop: Option<(SessionId, StopReason)>,
    pub workers_in_flight: usize,
    pub worker_limit: usize,
}

/// What a worker or a caller holds for one session. The id makes a stale handle harmless: every
/// controller method checks it against the active session.
#[derive(Clone)]
pub struct Session {
    pub id: SessionId,
    pub kind: SessionKind,
    pub token: CancelToken,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BeginError {
    /// One session at a time; the caller stops the current one first if it means to.
    Busy(SessionId, SessionKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpawnError {
    /// The session was stopped (or replaced) before the work could start.
    Stale,
    /// Every worker slot is taken. Work is refused rather than queued without bound.
    Full { limit: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusCheck {
    Stale,
    /// Dictation was never bound to a window.
    Unbound,
    Excluded(String),
    /// Focus left the bound window; the session has been stopped with `FocusMoved`.
    Moved,
}

/// What a dictation will be typed into.
enum Bound {
    /// The field that had the caret.
    Field(FocusTarget),
    /// Orbiter itself was in front, so only the window used before it is known.
    Window(FocusTarget),
}

struct Active {
    session: Session,
    phase: Phase,
    focus: Option<Bound>,
}

struct Inner {
    active: Option<Active>,
    last_stop: Option<(SessionId, StopReason)>,
    /// Application ids the user excluded (principle 8); matched exactly.
    excluded: HashSet<String>,
}

/// Clone it freely: every clone is the same controller.
#[derive(Clone)]
pub struct Controller {
    inner: Arc<Mutex<Inner>>,
    next_id: Arc<AtomicU64>,
    in_flight: Arc<AtomicUsize>,
    worker_limit: usize,
}

impl Controller {
    /// STT, a model call and a search can overlap for one utterance; more than that is a bug.
    pub const DEFAULT_WORKERS: usize = 4;

    pub fn new(worker_limit: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                active: None,
                last_stop: None,
                excluded: HashSet::new(),
            })),
            next_id: Arc::new(AtomicU64::new(1)),
            in_flight: Arc::new(AtomicUsize::new(0)),
            worker_limit: worker_limit.max(1),
        }
    }

    pub fn set_excluded(&self, apps: impl IntoIterator<Item = String>) {
        self.lock().excluded = apps.into_iter().collect();
    }

    pub fn begin(&self, kind: SessionKind) -> Result<Session, BeginError> {
        let mut inner = self.lock();
        if let Some(a) = &inner.active {
            return Err(BeginError::Busy(a.session.id, a.session.kind));
        }
        let session = Session {
            id: SessionId(self.next_id.fetch_add(1, Ordering::Relaxed)),
            kind,
            token: CancelToken::new(),
        };
        inner.active = Some(Active {
            session: session.clone(),
            phase: Phase::Listening,
            focus: None,
        });
        Ok(session)
    }

    /// Returns false, and changes nothing, when `session` is no longer the active one.
    pub fn set_phase(&self, session: &Session, phase: Phase) -> bool {
        match self
            .lock()
            .active
            .as_mut()
            .filter(|a| a.session.id == session.id)
        {
            Some(a) => {
                a.phase = phase;
                true
            }
            None => false,
        }
    }

    /// Stops whatever is running. Never blocks on a worker. Returns the session it stopped.
    pub fn stop(&self, reason: StopReason) -> Option<SessionId> {
        let mut inner = self.lock();
        let active = inner.active.take()?;
        active.session.token.cancel();
        inner.last_stop = Some((active.session.id, reason));
        Some(active.session.id)
    }

    /// Stops `session` only if it is still the active one, so a late `finish` from an old session
    /// cannot end a new one.
    pub fn end(&self, session: &Session, reason: StopReason) -> bool {
        let mut inner = self.lock();
        if !inner
            .active
            .as_ref()
            .is_some_and(|a| a.session.id == session.id)
        {
            return false;
        }
        inner.active = None;
        session.token.cancel();
        inner.last_stop = Some((session.id, reason));
        true
    }

    pub fn is_live(&self, session: &Session) -> bool {
        !session.token.is_cancelled()
            && self
                .lock()
                .active
                .as_ref()
                .is_some_and(|a| a.session.id == session.id)
    }

    pub fn snapshot(&self) -> Snapshot {
        let inner = self.lock();
        Snapshot {
            active: inner
                .active
                .as_ref()
                .map(|a| (a.session.id, a.session.kind, a.phase)),
            last_stop: inner.last_stop.clone(),
            workers_in_flight: self.in_flight.load(Ordering::SeqCst),
            worker_limit: self.worker_limit,
        }
    }

    /// Runs `job` on its own thread with the session's token. Refused when the session is no
    /// longer live or every slot is in use. A job that ignores its token keeps its slot until it
    /// returns; that is what bounds the damage of one that does.
    pub fn spawn<R, F>(&self, session: &Session, job: F) -> Result<Worker<R>, SpawnError>
    where
        R: Send + 'static,
        F: FnOnce(&CancelToken) -> R + Send + 'static,
    {
        if !self.is_live(session) {
            return Err(SpawnError::Stale);
        }
        let limit = self.worker_limit;
        self.in_flight
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                (n < limit).then_some(n + 1)
            })
            .map_err(|_| SpawnError::Full { limit })?;
        let slot = Slot(self.in_flight.clone());
        let token = session.token.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name(format!("orbit-{:?}-{}", session.kind, session.id.0))
            .spawn(move || {
                let _slot = slot;
                let _ = tx.send(job(&token));
            })
            .map_err(|e| {
                eprintln!("orbit: the OS refused a worker thread: {e}");
                SpawnError::Full { limit }
            })?;
        Ok(Worker {
            rx,
            token: session.token.clone(),
        })
    }

    /// Binds dictation to the window that had focus when it started. Refused for an excluded
    /// application before anything is heard.
    pub fn bind_focus(&self, session: &Session, target: FocusTarget) -> Result<(), FocusCheck> {
        self.bind(session, target, Bound::Field)
    }

    /// Binds to the window used before Orbiter. Nothing is typed until `bind_focus` has named the
    /// field in it.
    pub fn bind_window(&self, session: &Session, window: FocusTarget) -> Result<(), FocusCheck> {
        self.bind(session, window, Bound::Window)
    }

    /// Whether `session` is live and has something to type into.
    pub fn is_bound(&self, session: &Session) -> bool {
        self.lock()
            .active
            .as_ref()
            .is_some_and(|a| a.session.id == session.id && a.focus.is_some())
    }

    /// The window a session is waiting to be put back into, when it is bound to no field yet.
    pub fn bound_window(&self, session: &Session) -> Option<FocusTarget> {
        match self.lock().active.as_ref() {
            Some(a) if a.session.id == session.id => match &a.focus {
                Some(Bound::Window(window)) => Some(window.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    fn bind(
        &self,
        session: &Session,
        target: FocusTarget,
        to: fn(FocusTarget) -> Bound,
    ) -> Result<(), FocusCheck> {
        let mut inner = self.lock();
        if inner.excluded.contains(&target.app_id) {
            return Err(FocusCheck::Excluded(target.app_id));
        }
        let active = inner
            .active
            .as_mut()
            .filter(|a| a.session.id == session.id)
            .ok_or(FocusCheck::Stale)?;
        active.focus = Some(to(target));
        Ok(())
    }

    /// Called with what has focus now, immediately before every insertion. Any difference from the
    /// bound window is the user taking focus back, and stops the session.
    pub fn revalidate_focus(
        &self,
        session: &Session,
        now: &FocusTarget,
    ) -> Result<FocusTarget, FocusCheck> {
        let inner = self.lock();
        let active = inner
            .active
            .as_ref()
            .filter(|a| a.session.id == session.id)
            .ok_or(FocusCheck::Stale)?;
        let Some(Bound::Field(bound)) = &active.focus else {
            // An excluded application is refused at the press, which leaves nothing bound.
            return Err(if inner.excluded.contains(&now.app_id) {
                FocusCheck::Excluded(now.app_id.clone())
            } else {
                FocusCheck::Unbound
            });
        };
        let bound = bound.clone();
        let refused = if bound != *now {
            FocusCheck::Moved
        } else if inner.excluded.contains(&now.app_id) {
            // Excluded after dictation started.
            FocusCheck::Excluded(now.app_id.clone())
        } else {
            return Ok(bound);
        };
        drop(inner);
        self.end(session, StopReason::FocusMoved);
        Err(refused)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }
}

impl Default for Controller {
    fn default() -> Self {
        Self::new(Self::DEFAULT_WORKERS)
    }
}

struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome<R> {
    Done(R),
    /// The session was stopped. Any result the job produced has been dropped unread.
    Cancelled,
    /// Still running at the deadline. The worker keeps its slot; call `join` again or drop it.
    Pending,
}

pub struct Worker<R> {
    rx: mpsc::Receiver<R>,
    token: CancelToken,
}

impl<R> Worker<R> {
    /// Waits up to `timeout`. Checks the token after the result arrives as well as before, so a
    /// job that completed in the instant of a stop is still not applied.
    pub fn join(&self, timeout: Duration) -> Outcome<R> {
        if self.token.is_cancelled() {
            return Outcome::Cancelled;
        }
        match self.rx.recv_timeout(timeout) {
            Ok(_) if self.token.is_cancelled() => Outcome::Cancelled,
            Ok(r) => Outcome::Done(r),
            Err(mpsc::RecvTimeoutError::Timeout) if !self.token.is_cancelled() => Outcome::Pending,
            Err(_) => Outcome::Cancelled,
        }
    }
}

impl crate::os::CancelFlag for CancelToken {
    fn is_cancelled(&self) -> bool {
        CancelToken::is_cancelled(self)
    }
}

/// A poisoned lock here means a worker panicked mid-bookkeeping; the state is still a plain value,
/// and refusing to stop because of it would break principle 9.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn target(app: &str, window: u64) -> FocusTarget {
        FocusTarget {
            app_id: app.into(),
            pid: 7,
            window,
            control: 0,
            element: 0,
        }
    }

    #[test]
    fn one_session_at_a_time_and_stop_does_not_resume() {
        let c = Controller::default();
        let s = c.begin(SessionKind::VoiceSearch).unwrap();
        assert_eq!(
            c.begin(SessionKind::Dictation).err(),
            Some(BeginError::Busy(s.id, SessionKind::VoiceSearch))
        );
        assert_eq!(c.stop(StopReason::Hotkey), Some(s.id));
        assert!(s.token.is_cancelled());
        assert_eq!(c.snapshot().active, None);
        assert_eq!(c.snapshot().last_stop, Some((s.id, StopReason::Hotkey)));
        assert!(
            !c.set_phase(&s, Phase::Working),
            "a stopped session must not come back"
        );
        assert_eq!(c.stop(StopReason::Hotkey), None);
    }

    #[test]
    fn stop_cancels_in_flight_workers_without_waiting_for_them() {
        let c = Controller::default();
        let s = c.begin(SessionKind::VoiceSearch).unwrap();
        // Stand-ins for STT, a model call and a browser poll: each would run for a minute.
        let workers: Vec<_> = (0..3)
            .map(|i| {
                c.spawn(&s, move |t: &CancelToken| {
                    t.wait(Duration::from_secs(60))?;
                    Ok::<_, Cancelled>(i)
                })
                .unwrap()
            })
            .collect();
        assert_eq!(c.snapshot().workers_in_flight, 3);

        let started = Instant::now();
        c.stop(StopReason::KillSwitch);
        // Workers wait 60s. 2s still fails a stop that joined them, and a loaded CI runner can pass.
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "stop waited behind a worker"
        );
        for w in &workers {
            assert_eq!(w.join(Duration::from_secs(5)), Outcome::Cancelled);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while c.snapshot().workers_in_flight > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            c.snapshot().workers_in_flight,
            0,
            "cancelled workers kept their slots"
        );
    }

    #[test]
    fn a_result_that_lands_after_stop_is_discarded() {
        let c = Controller::default();
        let s = c.begin(SessionKind::VoiceSearch).unwrap();
        let (go_tx, go_rx) = mpsc::channel::<()>();
        // Ignores its token entirely, as a blocking library call would.
        let w = c
            .spawn(&s, move |_: &CancelToken| {
                go_rx.recv().unwrap();
                "transcript"
            })
            .unwrap();
        c.stop(StopReason::Hotkey);
        go_tx.send(()).unwrap();
        assert_eq!(w.join(Duration::from_secs(5)), Outcome::Cancelled);
    }

    #[test]
    fn workers_are_bounded_and_refused_for_a_stale_session() {
        let c = Controller::new(2);
        let s = c.begin(SessionKind::VoiceSearch).unwrap();
        let block = |t: &CancelToken| t.wait(Duration::from_secs(60));
        let _a = c.spawn(&s, block).unwrap();
        let _b = c.spawn(&s, block).unwrap();
        assert_eq!(
            c.spawn(&s, block).err(),
            Some(SpawnError::Full { limit: 2 })
        );
        c.stop(StopReason::Finished);
        assert_eq!(c.spawn(&s, block).err(), Some(SpawnError::Stale));
    }

    #[test]
    fn a_finished_worker_returns_its_result() {
        let c = Controller::default();
        let s = c.begin(SessionKind::VoiceSearch).unwrap();
        let w = c.spawn(&s, |_: &CancelToken| 42).unwrap();
        assert_eq!(w.join(Duration::from_secs(5)), Outcome::Done(42));
    }

    #[test]
    fn a_late_end_from_an_old_session_cannot_stop_a_new_one() {
        let c = Controller::default();
        let old = c.begin(SessionKind::VoiceSearch).unwrap();
        c.stop(StopReason::Hotkey);
        let new = c.begin(SessionKind::Dictation).unwrap();
        assert!(!c.end(&old, StopReason::Finished));
        assert!(c.is_live(&new));
    }

    #[test]
    fn dictation_is_bound_to_one_window_and_stops_when_focus_moves() {
        let c = Controller::default();
        c.set_excluded(["com.1password".to_string()]);
        let s = c.begin(SessionKind::Dictation).unwrap();
        assert_eq!(
            c.revalidate_focus(&s, &target("code", 1)),
            Err(FocusCheck::Unbound)
        );
        assert_eq!(
            c.bind_focus(&s, target("com.1password", 9)),
            Err(FocusCheck::Excluded("com.1password".into()))
        );
        assert_eq!(
            c.revalidate_focus(&s, &target("com.1password", 9)),
            Err(FocusCheck::Excluded("com.1password".into()))
        );
        // A window alone is not a field: nothing may be typed on the strength of it.
        c.bind_window(&s, target("code", 1)).unwrap();
        assert_eq!(c.bound_window(&s), Some(target("code", 1)));
        assert_eq!(
            c.revalidate_focus(&s, &target("code", 1)),
            Err(FocusCheck::Unbound)
        );
        c.bind_focus(&s, target("code", 1)).unwrap();
        assert_eq!(c.bound_window(&s), None);
        assert_eq!(
            c.revalidate_focus(&s, &target("code", 1)),
            Ok(target("code", 1))
        );
        assert_eq!(
            c.revalidate_focus(&s, &target("code", 2)),
            Err(FocusCheck::Moved)
        );
        assert!(!c.is_live(&s));
        assert_eq!(c.snapshot().last_stop, Some((s.id, StopReason::FocusMoved)));
    }

    #[test]
    fn cancel_token_wait_wakes_on_cancel() {
        let t = CancelToken::new();
        assert_eq!(t.wait(Duration::from_millis(1)), Ok(()));
        let t2 = t.clone();
        let h = std::thread::spawn(move || t2.wait(Duration::from_secs(60)));
        std::thread::sleep(Duration::from_millis(20));
        let started = Instant::now();
        t.cancel();
        assert_eq!(h.join().unwrap(), Err(Cancelled));
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(t.check(), Err(Cancelled));
    }
}
