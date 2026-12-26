import { preview, pushToTalk } from './settings/voice-preview';
import { livePartialText, nextTranscript, voiceBarLine, type Transcript } from './live-events';
import { useEffect, useReducer, useRef, useState, type CSSProperties } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Check, Mic } from 'lucide-react';
import {
  BREATHE_BELOW,
  CONSENT_ALLOW,
  CONSENT_BODY,
  CONSENT_DENY,
  CONSENT_TITLE,
  DEFAULT_TALK_HINT,
  ERROR_HOLD_MS,
  freshEscapeState,
  firstPress,
  freshVoice,
  keptConsent,
  levelOf,
  observeEscape,
  paintVoiceBars,
  PREVIEW_MIC,
  reduceVoice,
  smoothLevel,
  talkHint,
  talkKey,
  VOICE_BAR_FLOOR,
  VOICE_BAR_WEIGHTS,
  voiceAttrs,
  voiceBarScales,
  voiceBarsVisible,
  voiceView,
} from './voice-ui.mjs';
import './voice-ui.css';

type Consent = 'unset' | 'granted' | 'denied';
type VoiceStatus = {
  consent: Consent;
  microphone: boolean;
  listening: boolean;
  phase: string | null;
  error: string | null;
  notice?: string | null;
  session?: number | null;
  locked?: boolean;
  transcript?: string | null;
  last_stop?: unknown;
  snapshot?: unknown;
};
export type VoiceView = ReturnType<typeof voiceView>;
export type LevelRef = { current: number };

const native = isTauri();
const now = () => performance.now();

/** The one voice state the pill, the robot and the circle all paint (#276). Native owns capture,
 *  the chord and the session; this only renders what `voice-status` and `voice-level` say. */
export function useVoice({ consent, onConsent }: { consent: Consent; onConsent: (next: Consent) => void }) {
  const [state, dispatch] = useReducer(reduceVoice, undefined, freshVoice);
  const stateRef = useRef(state);
  stateRef.current = state;
  const [hint, setHint] = useState(DEFAULT_TALK_HINT);
  const [askAgain, setAskAgain] = useState(false);
  const [previewNote, setPreviewNote] = useState(false);
  const [breathe, setBreathe] = useState(true);
  const [disclosure, setDisclosure] = useState('');
  const [partial, setPartial] = useState<Transcript | null>(null);
  const level = useRef(0);
  const target = useRef(0);
  const trail = useRef(VOICE_BAR_WEIGHTS.map(() => 0));
  const pressed = useRef(false);
  const escape = useRef<{ escDown: boolean; lastRelease: number | null; tripped: boolean }>(freshEscapeState());
  const onConsentRef = useRef(onConsent);
  onConsentRef.current = onConsent;
  const kept = keptConsent(consent) as Consent;
  const keptRef = useRef(kept);
  keptRef.current = kept;
  const view = voiceView(state, { native, consent: kept, hint, level: breathe ? 0 : 1 });
  const viewRef = useRef(view);
  viewRef.current = view;

  const status = (next: VoiceStatus, settled = false) => {
    dispatch({ type: 'status', status: next, at: now(), settled });
    if (next.consent) onConsentRef.current(next.consent);
  };
  const failed = (error: unknown) => dispatch({ type: 'status', status: { consent: keptRef.current, phase: null, error: String(error) }, at: now(), settled: true });

  // The chord works while the window is hidden, and the question cannot be answered there.
  const askForMicrophone = () => {
    setAskAgain(true);
    void invoke('reveal_pill').catch(failed);
  };

  useEffect(() => {
    if (!native) return;
    const updateSettings = () => {
      if (pushToTalk) setHint(pushToTalk.hint || talkHint(pushToTalk.chord,pushToTalk.effective_mode));
      setDisclosure(preview.disclosure_lines().join(' · '));
    };
    updateSettings();
    const unsubscribe = preview.subscribe(updateSettings);
    void invoke<VoiceStatus>('voice_status').then(next => status(next)).catch(() => {});
    const statuses = listen<VoiceStatus>('voice-status', event => {
      status(event.payload);
      if (firstPress(event.payload)) askForMicrophone();
    });
    const transcripts = listen<Transcript>('voice:partial-transcript', ({ payload }) => {
      const live = stateRef.current;
      // A partial can arrive before voice-status, including from the chord while the window is idle.
      if (payload.session_id <= live.ended && live.phase !== 'listening' && live.phase !== 'transcribing') return;
      if (live.phase === 'ready' || live.phase === 'error' || live.phase === 'stopped' || live.phase === 'denied') return;
      setPartial(previous => nextTranscript(previous, payload, live.phase === 'listening' || live.phase === 'transcribing' ? live.session ?? null : null));
    });
    const levels = listen<{ session: number; dbfs: number }>('voice-level', event => {
      const live = stateRef.current;
      // A reading for any other session is late and must not light this one.
      if (live.phase !== 'listening' || live.session !== event.payload.session) return;
      target.current = levelOf(event.payload.dbfs);
    });
    return () => {
      unsubscribe();
      void statuses.then(unlisten => unlisten());
      void transcripts.then(remove => remove());
      void levels.then(unlisten => unlisten());
    };
  }, []);

  // Held states (ready, error, stopped) go back to idle on their own.
  useEffect(() => {
    if (state.until == null) return;
    const timer = window.setTimeout(() => dispatch({ type: 'tick', at: now() }), Math.max(0, state.until - now()) + 5);
    return () => window.clearTimeout(timer);
  }, [state.until]);

  // The level is smoothed per frame and painted as a CSS variable, so 30 Hz readings never re-render React.
  useEffect(() => {
    const root = document.documentElement.style;
    if (state.phase !== 'listening') {
      target.current = 0;
      level.current = 0;
      trail.current = VOICE_BAR_WEIGHTS.map(() => 0);
      root.setProperty('--voice-level', '0');
      paintVoiceBars(root, VOICE_BAR_WEIGHTS.map(() => VOICE_BAR_FLOOR));
      setBreathe(true);
      return;
    }
    let frame = 0;
    let last = now();
    let quiet = true;
    const motion = !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const step = () => {
      frame = requestAnimationFrame(step);
      const at = now();
      level.current = smoothLevel(level.current, target.current, (at - last) / 1000);
      last = at;
      trail.current = [level.current, ...trail.current.slice(0, VOICE_BAR_WEIGHTS.length - 1)];
      root.setProperty('--voice-level', level.current.toFixed(3));
      paintVoiceBars(root, voiceBarScales(level.current, at, trail.current, motion));
      const below = level.current < BREATHE_BELOW;
      if (below !== quiet) { quiet = below; setBreathe(below); }
    };
    step();
    return () => cancelAnimationFrame(frame);
  }, [state.phase, state.session]);

  const onStop = useRef<() => void>(() => {});
  const onExpand = useRef<() => void>(() => {});
  const hold = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(hold.current), []);
  const release = () => {
    window.clearTimeout(hold.current);
    press(false);
  };
  const stop = () => {
    window.clearTimeout(hold.current);
    onStop.current();
    pressed.current = false;
    dispatch({ type: 'stop', at: now() });
    if (native) void invoke<VoiceStatus>('voice_stop').then(next => status(next)).catch(() => {});
  };

  const send = () => {
    if (native) void invoke<VoiceStatus>('voice_send').then(next => status(next, true)).catch(failed);
  };

  // Esc-Esc is observed in the focused window only (#219); a single Esc keeps closing the panel.
  // Enter sends a locked capture.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.type === 'keydown' && event.key === 'Enter' && !event.repeat && viewRef.current.locked) {
        event.preventDefault();
        event.stopPropagation();
        send();
        return;
      }
      const result = observeEscape(escape.current, { key: event.key, type: event.type, repeat: event.repeat, at: event.timeStamp });
      escape.current = result.state;
      if (result.trip) stop();
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKey, true);
    };
  }, []);

  useEffect(() => {
    if (!previewNote) return;
    const timer = window.setTimeout(() => setPreviewNote(false), ERROR_HOLD_MS);
    return () => window.clearTimeout(timer);
  }, [previewNote]);

  const decide = (granted: boolean) => {
    const next: Consent = granted ? 'granted' : 'denied';
    setAskAgain(false);
    onConsentRef.current(next);
    if (native) void invoke<VoiceStatus>('set_microphone_consent', { granted }).then(next => status(next)).catch(failed);
  };

  const press = (down: boolean) => {
    const live = viewRef.current;
    if (down) {
      if (live.asksConsent) { setAskAgain(true); return; }
      if (live.preview) { setPreviewNote(true); return; }
      if (!live.canTalk) return;
      // A click while a capture is open ends it, whether the chord or a tap opened it.
      if (live.phase === 'listening') { pressed.current = false; send(); return; }
      if (live.phase === 'transcribing') return;
      pressed.current = true;
      dispatch({ type: 'arm', at: now() });
      void invoke<VoiceStatus>('voice_ptt', { pressed: true }).then(next => status(next, true)).catch(failed);
      return;
    }
    if (!pressed.current) return;
    pressed.current = false;
    void invoke<VoiceStatus>('voice_ptt', { pressed: false }).then(next => status(next, true)).catch(failed);
  };

  const micKey = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    const step = talkKey(event);
    if (!step) return;
    event.preventDefault();
    event.stopPropagation();
    press(step === 'press');
  };

  useEffect(() => {
    if (state.phase !== 'arming' && state.phase !== 'listening' && state.phase !== 'transcribing') setPartial(null);
  }, [state.phase]);
  const liveText = livePartialText(partial, state.phase, state.session, state.ended);
  // The bar wraps and scrolls; cutting the preview hid the words the speaker was checking.
  const previewLine = liveText;
  const line = previewNote ? PREVIEW_MIC : voiceBarLine({ phase: view.phase, liveText, line: view.line }) || (view.phase === 'idle' ? disclosure : '');
  const Icon = view.phase === 'ready' ? Check : Mic;
  const mic = <button
    type="button"
    className={`pill-mic rail-tab${view.micOutlined ? ' capture' : ''}`}
    aria-label={view.phase === 'listening' ? 'Send what you said' : view.asksConsent ? 'Set up voice' : 'Voice'}
    aria-pressed={view.micOutlined}
    title={view.title}
    data-voice={view.phase}
    onPointerDown={event => {
      if (event.button !== 0) return;
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      if (!view.asksConsent && view.phase !== 'listening') hold.current = window.setTimeout(() => onExpand.current(), 550);
      press(true);
    }}
    onPointerUp={release}
    onPointerCancel={release}
    onPointerLeave={release}
    onBlur={release}
    onKeyDown={micKey}
    onKeyUp={micKey}
  ><Icon size={17} aria-hidden="true"/><span>{view.asksConsent ? 'Set up voice' : 'Voice'}</span></button>;

  const voiceLine = <span className={`voice-line${line && view.phase !== 'idle' || previewNote ? ' shown' : ''}`} role="status" aria-live="polite" title={view.title}>{line || view.hint}</span>;

  const consentDialog = askAgain ? <section className="voice-consent" role="dialog" aria-modal="false" aria-labelledby="voice-consent-title">
    <h2 id="voice-consent-title">{CONSENT_TITLE}</h2>
    <p>{CONSENT_BODY}</p>
    <div className="voice-consent-actions">
      <button type="button" className="outline-button" onClick={() => decide(false)}>{CONSENT_DENY}</button>
      <button type="button" className="primary-button" onClick={() => decide(true)}>{CONSENT_ALLOW}</button>
    </div>
  </section> : null;

  const attrs = voiceAttrs(view, 'companion');
  return { view, liveText, previewLine, stop, onStop, onExpand, level: level as LevelRef, mic, voiceLine, consentDialog, attrs: { ...attrs, style: attrs.style as CSSProperties | undefined } };
}

/** Five bars in the expanding pill. Heights come from `--voice-bar-*`, painted per frame from the live level. */
export function VoiceBars({ phase }: { phase: string }) {
  if (!voiceBarsVisible(phase)) return null;
  return <span className="voice-bars" aria-hidden="true" data-voice={phase}>
    {VOICE_BAR_WEIGHTS.map((weight, i) => <i key={i} style={{ '--w': String(weight), '--i': String(i) } as CSSProperties}><span/></i>)}
  </span>;
}

/** Rings, halo, comet and check drawn around the robot or the circle; CSS picks by `data-voice`. */
export function VoiceRig({ view }: { view: VoiceView }) {
  return <span className="voice-rig" aria-hidden="true" data-voice={view.phase}>
    <span className="voice-halo"/>
    {view.reverb && <span className="voice-rings"><span/><span/><span/></span>}
    {view.phase === 'transcribing' && <span className="voice-comet"/>}
    {view.phase === 'ready' && <span className="voice-check"><Check size={18}/></span>}
  </span>;
}

export function consentOf(settings: { microphoneConsent?: unknown } | undefined): Consent {
  return keptConsent(settings?.microphoneConsent) as Consent;
}
