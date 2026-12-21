/** Voice consent, overlay copy and the focused-window Esc-Esc detector.
 *  The microphone stays off until consent is `granted`. A missing answer is not a yes.
 *  Screen capture is Phase 1B: this module never asks for it. */

export const CONSENT_UNSET = 'unset';
export const CONSENT_GRANTED = 'granted';
export const CONSENT_DENIED = 'denied';

export const CONSENT_TITLE = 'Allow the microphone?';
export const CONSENT_BODY =
  'Orbiter uses the microphone only while you hold to talk, and only after you allow it. Audio and the recognised text stay in memory for that request and are not saved. The operating system may ask next. Screen capture is not part of this.';
export const CONSENT_ALLOW = 'Allow microphone';
export const CONSENT_DENY = 'Not now';

export const ESC_ESC_WINDOW_MS = 400;
export const PREVIEW_MIC =
  'Voice runs in the desktop app. This preview does not open the microphone.';

/** @param {unknown} value */
export function keptConsent(value) {
  if (value === CONSENT_GRANTED || value === CONSENT_DENIED) return value;
  return CONSENT_UNSET;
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
