/** A glance is a sine of an accumulated phase. A new frequency changes the speed
 *  from this moment. It does not move the head to where the new speed would
 *  have been if it had always been that speed. */

export const REST_YAW = -0.15;
export const GLANCE_AMPLITUDE = 0.22;

export function advanceGlance(phase, dt, frequency) {
  const step = Number.isFinite(dt) && dt > 0 ? dt : 0;
  const rate = Number.isFinite(frequency) ? frequency : 0;
  return phase + step * rate;
}

export function glanceAngle(phase, amplitude, offset = 0) {
  return Math.sin(phase) * amplitude + offset;
}

/** Reduced motion holds one three-quarter pose. Otherwise the body sways a
 *  little around that pose and the head glances from the accumulated phase. */
export function robotPose(phase, time, reduced) {
  if (reduced) return { body: REST_YAW, head: 0 };
  const t = Number.isFinite(time) ? time : 0;
  const p = Number.isFinite(phase) ? phase : 0;
  return {
    body: Math.sin(t * 0.7) * 0.1 + REST_YAW,
    head: glanceAngle(p, GLANCE_AMPLITUDE),
  };
}

/** The open panel is a brighter chest lamp, not a faster one. Intensity does
 *  not depend on time, so a reduced-motion pose stays still. */
export const LAMP_REST = Object.freeze({ emissive: 1.15, light: 0.2 });
export const LAMP_OPEN = Object.freeze({ emissive: 5.5, light: 4.5 });

export function chestLamp(active) {
  return active ? { ...LAMP_OPEN } : { ...LAMP_REST };
}

const mix = (t) => ({
  emissive: LAMP_REST.emissive + (LAMP_OPEN.emissive - LAMP_REST.emissive) * t,
  light: LAMP_REST.light + (LAMP_OPEN.light - LAMP_REST.light) * t,
});

/** While voice is live the lamp is the listening meter (#276): it rides the audio level across
 *  the same 1.15..5.5 range, never outside it. Transcribing pulses; reduced motion holds it at
 *  half. Every other voice state is the shipped open/closed lamp. */
export function voiceLamp(active, voice, time, reduced) {
  const phase = voice?.phase;
  if (phase === 'listening') {
    const level = Number.isFinite(voice.level) ? Math.min(1, Math.max(0, voice.level)) : 0;
    return mix(level);
  }
  if (phase === 'arming') return mix(0.6 * 0.5);
  if (phase === 'transcribing') {
    if (reduced) return mix(0.5);
    const t = Number.isFinite(time) ? time : 0;
    return mix(0.35 + 0.3 * (0.5 + 0.5 * Math.sin(t * Math.PI * 2 * 1.2)));
  }
  if (phase === 'ready') return { ...LAMP_OPEN };
  return chestLamp(active);
}

/** The unlit cyan parts take the state colour while voice is live, and go back to the shipped
 *  cyan otherwise. Listening blends cyan to mint with the level. */
export const ROBOT_CYAN = '#3ee0d0';
export function voiceTint(voice) {
  const phase = voice?.phase;
  if (!phase || phase === 'idle') return ROBOT_CYAN;
  if (phase === 'listening' || phase === 'arming') {
    const level = Number.isFinite(voice.level) ? Math.min(1, Math.max(0, voice.level)) : 0;
    return blendHex('#22D3EE', '#9be6d5', phase === 'arming' ? 0 : level);
  }
  return voice.color || ROBOT_CYAN;
}

export function blendHex(from, to, t) {
  const a = parseInt(from.slice(1), 16), b = parseInt(to.slice(1), 16);
  const k = Math.min(1, Math.max(0, Number.isFinite(t) ? t : 0));
  const channel = (shift) => Math.round(((a >> shift) & 255) + ((((b >> shift) & 255) - ((a >> shift) & 255)) * k));
  return `#${[16, 8, 0].map(shift => channel(shift).toString(16).padStart(2, '0')).join('')}`;
}
