/** Voice consent, overlay copy and the focused-window Esc-Esc detector.
 *  The microphone stays off until consent is `granted`. A missing answer is not a yes.
 *  Screen capture is Phase 1B: this module never asks for it. */

export const CONSENT_UNSET = 'unset';
export const CONSENT_GRANTED = 'granted';
export const CONSENT_DENIED = 'denied';

export const CONSENT_TITLE = 'Allow the microphone?';
export const CONSENT_BODY =
  'Only clicks or push-to-talk start recording. Audio and text stay in memory for this request. Your OS may ask next. No screen access.';
export const CONSENT_ALLOW = 'Allow';
export const CONSENT_DENY = 'Not now';

export const ESC_ESC_WINDOW_MS = 400;
export const PREVIEW_MIC =
  'Voice runs in the desktop app. This preview does not open the microphone.';

/** @param {unknown} value */
export function keptConsent(value) {
  if (value === CONSENT_GRANTED || value === CONSENT_DENIED) return value;
  return CONSENT_UNSET;
}

/** Voice was used and refused because nobody has said yes or no yet. This, and not launch, is
 *  when to ask. The text is `consent::refuse_reason`'s.
 *  @param {{ consent?: unknown, error?: string | null }} status */
export function firstPress(status) {
  return keptConsent(status?.consent) === CONSENT_UNSET && String(status?.error ?? '').startsWith('Orbiter needs your consent');
}

/** @param {unknown} settings */
export function microphoneOn(settings) {
  return keptConsent(settings && typeof settings === 'object' ? settings.microphoneConsent : undefined) === CONSENT_GRANTED;
}

/**
 * @param {{ consent?: unknown, listening?: boolean, phase?: string | null, error?: string | null, native?: boolean }} status
 */
export function overlayModel(status = {}) {
  const consent = keptConsent(status.consent);
  const native = status.native !== false;
  const phase = status.phase || null;
  // A Listening indicator is only honest when a real stream can be open.
  const listening = native && (status.listening === true || phase === 'listening');
  const working = native && (phase === 'working' || phase === 'inserting');
  let line = '';
  if (listening) line = 'Listening';
  else if (phase === 'inserting') line = 'Inserting';
  else if (working) line = 'Working';
  if (!native && consent === CONSENT_GRANTED) line = PREVIEW_MIC;
  if (status.error) line = status.error;
  return {
    consent,
    showConsent: consent === CONSENT_UNSET,
    microphone: consent === CONSENT_GRANTED,
    listening,
    showOverlay: listening || working || !!status.error || (!native && consent === CONSENT_GRANTED),
    showIndicator: listening,
    line,
    canTalk: native && consent === CONSENT_GRANTED,
    preview: !native,
  };
}

/** Space or Enter on the focused hold-to-talk button. Auto-repeat is not a new press. */
export function talkKey(event) {
  if (!event || event.repeat || event.isComposing) return null;
  const key = event.key;
  if (key !== ' ' && key !== 'Enter' && event.code !== 'Space') return null;
  if (event.type === 'keydown') return 'press';
  if (event.type === 'keyup') return 'release';
  return null;
}

/**
 * Double Esc: Escape down within `windowMs` of the previous Escape coming up, with no other
 * key between. Auto-repeat is not a second press.
 * @param {{ escDown: boolean, lastRelease: number | null, tripped: boolean }} state
 * @param {{ key: string, type: string, repeat?: boolean, at: number }} event
 * @param {number} [windowMs]
 */
export function observeEscape(state, event, windowMs = ESC_ESC_WINDOW_MS) {
  const next = { ...state };
  const isEsc = event.key === 'Escape';
  if (!isEsc) {
    if (event.type === 'keydown') next.lastRelease = null;
    return { state: next, trip: false };
  }
  if (event.repeat) return { state: next, trip: false };
  if (event.type === 'keydown') {
    if (next.escDown) return { state: next, trip: false };
    next.escDown = true;
    if (next.lastRelease != null && event.at - next.lastRelease <= windowMs) {
      next.tripped = true;
      next.lastRelease = null;
      return { state: next, trip: true };
    }
    return { state: next, trip: false };
  }
  if (event.type === 'keyup') {
    next.escDown = false;
    if (next.tripped) {
      next.tripped = false;
      next.lastRelease = null;
    } else {
      next.lastRelease = event.at;
    }
  }
  return { state: next, trip: false };
}

export function freshEscapeState() {
  return { escDown: false, lastRelease: null, tripped: false };
}

// ---------------------------------------------------------------------------------------------
// Push-to-talk states across the pill, the robot and the circle (#276, locked v3 spec).
// Cyan-to-mint means listening; red is reserved for errors. The old coral open-mic dot is retired.

export const VOICE_COLORS = Object.freeze({
  arming: '#22D3EE',
  listening: '#22D3EE',
  listeningTo: '#9be6d5',
  transcribing: '#A78BFA',
  ready: '#34D399',
  error: '#F87171',
  denied: '#BDD0D1',
  stopped: '#6B7280',
});

export const VOICE_PHASES = Object.freeze(['idle', 'arming', 'listening', 'transcribing', 'ready', 'error', 'denied', 'stopped']);

export const TAP_LOCK_MS = 250;
export const READY_RIPPLE_MS = 450;
export const READY_HOLD_MS = 900;
export const ERROR_SHAKE_MS = 320;
export const ERROR_HOLD_MS = 2400;
export const STOPPED_HOLD_MS = 600;
/** Below this level the halo breathes instead of following the voice. */
export const BREATHE_BELOW = 0.12;
export const LEVEL_FLOOR_DBFS = -50;
export const LEVEL_CEIL_DBFS = -10;
export const DEFAULT_TALK_HINT = 'Hold Ctrl Alt Space to talk · tap to lock';
export const DEFAULT_TOGGLE_HINT = 'Press Ctrl Alt Space to talk · press again to send';
export const DENIED_LINE = 'Microphone is off. Click to allow it.';
export const ERROR_LINE = "Didn't catch that. Hold the key and try again.";

/** -50..-10 dBFS onto 0..1. Anything quieter is 0, anything louder is 1. */
export function levelOf(dbfs) {
  if (!Number.isFinite(dbfs)) return 0;
  const t = (dbfs - LEVEL_FLOOR_DBFS) / (LEVEL_CEIL_DBFS - LEVEL_FLOOR_DBFS);
  return Math.min(1, Math.max(0, t));
}

/** Fast rise, slow fall: a syllable lights the glow at once and it settles over ~half a second. */
export function smoothLevel(previous, target, dt) {
  const from = Number.isFinite(previous) ? previous : 0;
  const to = Math.min(1, Math.max(0, Number.isFinite(target) ? target : 0));
  const step = Number.isFinite(dt) && dt > 0 ? dt : 0;
  const tau = to > from ? 0.04 : 0.35;
  return from + (to - from) * (1 - Math.exp(-step / tau));
}

/** Five bars in the expanding pill. Weights keep the centre taller; the floor keeps a quiet mic visible. */
export const VOICE_BAR_WEIGHTS = Object.freeze([0.62, 0.86, 1, 0.8, 0.58]);
export const VOICE_BAR_FLOOR = 0.2;
export const VOICE_BAR_VARS = Object.freeze(VOICE_BAR_WEIGHTS.map((_, i) => `--voice-bar-${i}`));

export function voiceBarsVisible(phase) {
  return phase === 'arming' || phase === 'listening' || phase === 'transcribing';
}

function clamp01(value) {
  return Math.min(1, Math.max(0, Number.isFinite(value) ? value : 0));
}

/** Per-bar scale 0.2..1 from the live level, a short trail, and a staggered cadence.
 *  `motion: false` drops the trail and the wobble so reduced-motion stays a plain meter. */
export function voiceBarScales(level, atMs = 0, trail = [], motion = true) {
  const live = clamp01(level);
  const at = Number.isFinite(atMs) ? atMs : 0;
  return VOICE_BAR_WEIGHTS.map((weight, i) => {
    const delayed = motion && Array.isArray(trail) ? clamp01(trail[i]) : live;
    const mix = motion ? 0.58 * live + 0.42 * delayed : live;
    const wobble = motion ? 0.84 + 0.16 * Math.sin((at / 1000) * (6.2 + i * 0.85) + i * 0.9) : 1;
    const scale = VOICE_BAR_FLOOR + (1 - VOICE_BAR_FLOOR) * mix * weight * wobble;
    return Math.min(1, Math.max(VOICE_BAR_FLOOR, scale));
  });
}

export function paintVoiceBars(style, scales) {
  if (!style || typeof style.setProperty !== 'function') return;
  const values = Array.isArray(scales) ? scales : voiceBarScales(0, 0, [], false);
  VOICE_BAR_VARS.forEach((name, i) => style.setProperty(name, clamp01(values[i] ?? VOICE_BAR_FLOOR).toFixed(3)));
}

/** The tooltip, from the chord label and the mode the gesture actually uses.
 *  Hold: "Hold Ctrl Alt Space to talk · tap to lock".
 *  Toggle: "Press Ctrl Alt Space to talk · press again to send". */
export function talkHint(chord, mode) {
  const toggle = mode === 'toggle';
  if (typeof chord !== 'string' || !chord.trim()) return toggle ? DEFAULT_TOGGLE_HINT : DEFAULT_TALK_HINT;
  const keys = chord.split('+').map(part => part.trim()).filter(Boolean)
    .map((part, i, all) => i === all.length - 1 ? part.replace(/^Key(?=[A-Z]$)/, '').replace(/^Digit(?=\d$)/, '') : part);
  const named = keys.join(' ');
  return toggle ? `Press ${named} to talk · press again to send` : `Hold ${named} to talk · tap to lock`;
}

/** One plain sentence for the line under the pill; the raw reason stays in the tooltip. */
export function plainError(raw) {
  const said = String(raw || '').trim();
  const text = said.toLowerCase();
  if (!text) return ERROR_LINE;
  if (text.startsWith('orbiter needs your consent') || text.includes('microphone is off')) return DENIED_LINE;
  // A refusal written for people starts like a sentence, and rewording it hides why nothing
  // happened. Adapter failures start lowercase ("microphone: …") or are a bare code ("Stuck").
  // This comes before the keywords, because a refusal may quote a title with "audio" in it.
  if (/^(?:'|\p{Lu}[\p{L}']*\s)/u.test(said)) return said;
  if (text.includes('speech recognition') && (text.includes('not installed') || text.includes('missing'))) return 'Speech recognition is not installed yet.';
  if (text.includes('microphone') || text.includes('audio') || text.includes('nodevice') || text.includes('no device')) return 'The microphone did not open. Check that one is connected.';
  if (text.includes('timed out') || text.includes('longer than')) return 'That took too long. Hold the key and try again.';
  if (text.includes('another voice session') || text.includes('busy')) return 'Orbiter is already listening.';
  return ERROR_LINE;
}

/** A refusal written out stays long enough to read: only it says that the words were copied. */
const errorHold = raw => plainError(raw) === raw ? Math.max(ERROR_HOLD_MS, 60 * raw.length) : ERROR_HOLD_MS;

/** The stop reason as the window sees it: "finished", or { failed: "..." }. */
function stopKind(reason) {
  if (reason == null) return null;
  if (typeof reason === 'string') return reason;
  if (typeof reason === 'object' && 'failed' in reason) return 'failed';
  return 'other';
}

function sessionOf(status) {
  if (Number.isFinite(status?.session)) return status.session;
  const active = status?.snapshot?.active;
  if (Array.isArray(active) && Number.isFinite(active[0])) return active[0];
  const last = status?.snapshot?.last_stop;
  if (Array.isArray(last) && Number.isFinite(last[0])) return last[0];
  return null;
}

export function freshVoice() {
  return { phase: 'idle', session: null, ended: -1, locked: false, until: null, since: 0, error: null, transcript: '', notice: '' };
}

const LIVE = new Set(['arming', 'listening', 'transcribing']);
const HELD = new Set(['ready', 'error', 'stopped']);

/**
 * The shared voice state, numbered by session so a late event cannot repaint a finished capture.
 * Events: `arm` (chord or mic down, before the stream opens), `status` (from the native side),
 * `stop` (Esc-Esc or the window's stop), `tick` (time passing for the held states).
 */
export function reduceVoice(state, event) {
  const s = state || freshVoice();
  const at = Number.isFinite(event?.at) ? event.at : 0;
  const to = (phase, extra = {}) => ({ ...s, phase, since: at, ...extra });
  switch (event?.type) {
    case 'arm':
      if (s.phase === 'denied' || s.phase === 'listening' || s.phase === 'transcribing') return s;
      return to('arming', { until: null, error: null, transcript: '', locked: false });
    case 'stop':
      if (!LIVE.has(s.phase)) return s;
      return to('stopped', { until: at + STOPPED_HOLD_MS, ended: Math.max(s.ended, s.session ?? -1), locked: false });
    case 'tick':
      if (s.until != null && at >= s.until) return to('idle', { until: null, error: null, transcript: '', locked: false });
      return s;
    case 'status': {
      const status = event.status || {};
      if (keptConsent(status.consent) === CONSENT_DENIED) return s.phase === 'denied' ? s : to('denied', { until: null, locked: false });
      const session = sessionOf(status);
      const phase = status.phase || null;
      if (s.phase === 'denied') {
        if (!phase) return to('idle', { until: null });
      }
      if (phase) {
        // A reading from a session this window already saw end is late, not new.
        if (session != null && session <= s.ended) return s;
        const next = phase === 'listening' ? 'listening' : 'transcribing';
        const locked = next === 'listening' && status.locked === true;
        const notice = next === 'listening' ? status.notice || '' : '';
        if (s.phase === next && s.session === session && s.locked === locked && s.notice === notice) return s;
        return to(next, { session, locked, notice, until: null, error: null, transcript: '' });
      }
      const kind = stopKind(status.last_stop);
      const unseen = session != null && session > s.ended;
      if (LIVE.has(s.phase) && unseen && (s.session == null || s.session === session)) {
        const ended = session;
        if (status.error || kind === 'failed') return to('error', { session, ended, until: at + errorHold(status.error), error: status.error || 'failed', locked: false });
        if (kind === 'finished') return to('ready', { session, ended, until: at + READY_HOLD_MS, transcript: status.transcript || '', locked: false });
        return to('stopped', { session, ended, until: at + STOPPED_HOLD_MS, locked: false });
      }
      if (status.error && !HELD.has(s.phase)) return to('error', { until: at + errorHold(status.error), error: status.error, locked: false });
      if (s.phase === 'arming' && event.settled) return to('idle', { until: null });
      return s;
    }
    default:
      return s;
  }
}

/**
 * What the surfaces paint. `level` is 0..1 and only means something while listening.
 * @param {{ phase: string, locked?: boolean, error?: string | null, transcript?: string }} state
 */
export function voiceView(state, { native = true, consent = CONSENT_GRANTED, hint = DEFAULT_TALK_HINT, level = 0 } = {}) {
  const kept = keptConsent(consent);
  let phase = state?.phase || 'idle';
  if (kept === CONSENT_DENIED) phase = 'denied';
  const locked = phase === 'listening' && !!state?.locked;
  let line = '';
  if (phase === 'arming') line = 'Opening the microphone…';
  else if (phase === 'listening') line = state?.transcript || state?.notice || (locked ? 'Listening · tap or press Enter to send' : 'Listening · release to send');
  else if (phase === 'transcribing') line = 'Transcribing…';
  else if (phase === 'ready') line = state?.transcript ? `✓ ${state.transcript}` : '✓ Got it.';
  else if (phase === 'error') line = plainError(state?.error);
  else if (phase === 'denied') line = DENIED_LINE;
  else if (phase === 'stopped') line = 'Stopped.';
  const capture = phase === 'arming' || phase === 'listening';
  const color = phase === 'idle' ? null : VOICE_COLORS[phase];
  return {
    phase,
    locked,
    line,
    hint,
    title: phase === 'error' && state?.error ? (line === state.error ? line : `${line} (${state.error})`) : phase === 'denied' ? DENIED_LINE : hint,
    // The outlined capsule is the mic's alone, and only while it captures.
    micOutlined: capture,
    // Setup stays neutral: no ring on the pill.
    pillRing: phase !== 'idle' && phase !== 'denied',
    reverb: phase === 'listening',
    breathe: phase === 'listening' && level < BREATHE_BELOW,
    color,
    colorTo: phase === 'listening' || phase === 'arming' ? VOICE_COLORS.listeningTo : color,
    ringOpacity: phase === 'arming' ? 0.6 : phase === 'idle' ? 0 : 1,
    canTalk: native && kept === CONSENT_GRANTED,
    asksConsent: kept !== CONSENT_GRANTED,
    preview: !native,
  };
}

/** The attributes one surface carries. CSS reads only these, so every surface agrees. */
export function voiceAttrs(view, surface) {
  return {
    'data-surface': surface,
    'data-voice': view.phase,
    'data-locked': view.locked ? 'true' : 'false',
    'data-breathe': view.breathe ? 'true' : 'false',
    style: view.color ? { '--voice': view.color, '--voice-to': view.colorTo, '--voice-ring': String(view.ringOpacity) } : undefined,
  };
}
