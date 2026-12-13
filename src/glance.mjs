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
export function chestLamp(active) {
  return active ? { emissive: 5.5, light: 4.5 } : { emissive: 1.15, light: 0.2 };
}
