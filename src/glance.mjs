/** A glance is a sine of an accumulated phase. A new frequency changes the speed
 *  from this moment. It does not move the head to where the new speed would
 *  have been if it had always been that speed. */

export function advanceGlance(phase, dt, frequency) {
  const step = Number.isFinite(dt) && dt > 0 ? dt : 0;
  const rate = Number.isFinite(frequency) ? frequency : 0;
  return phase + step * rate;
}

export function glanceAngle(phase, amplitude, offset = 0) {
  return Math.sin(phase) * amplitude + offset;
}
