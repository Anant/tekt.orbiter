/** The native shell cannot trust `100vh` in the same turn the window is resized.
 *  WebKit may keep the collapsed viewport, so an expanded panel draws as a sliver
 *  under the robot. The height the sizing pass asked for is the one the shell uses.
 *  A later grip drag reports the inner height and replaces it. */

/** Collapsed windows are at most 270px. An open panel asked to be taller than that. */
export const COLLAPSED_CEILING = 280;
export const OPEN_FLOOR = 400;

export function nativeFrameHeight(requested, innerHeight) {
  const asked = Number(requested);
  if (Number.isFinite(asked) && asked > 0) return Math.round(asked);
  const inner = Number(innerHeight);
  if (Number.isFinite(inner) && inner > 0) return Math.round(inner);
  return null;
}

export function nativeFrameStyle(height) {
  const next = nativeFrameHeight(height, null);
  return next ? { height: `${next}px` } : undefined;
}

/** The panel mounts only while a view is open. Collapsed, nothing below the pill remains. */
export function panelMounted(expanded) {
  return !!expanded;
}

/**
 * Height the native shell paints. An open panel never keeps the collapsed height:
 * that is the empty dark bar under the pill. A closed panel uses the collapsed height.
 */
export function shellHeight({ expanded, settings, nativeHeight, collapsed, open, settingsHeight }) {
  const current = nativeFrameHeight(nativeHeight, null);
  if (!expanded) return current ?? nativeFrameHeight(collapsed, null);
  const want = settings
    ? nativeFrameHeight(settingsHeight, open)
    : nativeFrameHeight(open, null);
  // A grip drag may shorten the open panel. Only a collapsed-sized height is refused.
  if (current && current > COLLAPSED_CEILING) return current;
  return nativeFrameHeight(Math.max(want || 0, OPEN_FLOOR), null);
}

/**
 * After a resize, keep the asked open height when the viewport is still the collapsed one.
 * A real grip drag reports an inner height in the open range and is kept.
 */
export function frameHeightAfterResize({ asked, inner, expanded }) {
  const askedHeight = nativeFrameHeight(asked, null);
  const innerHeight = nativeFrameHeight(null, inner);
  if (expanded && innerHeight && innerHeight <= COLLAPSED_CEILING) {
    if (askedHeight && askedHeight > innerHeight) return askedHeight;
    return OPEN_FLOOR;
  }
  if (expanded && askedHeight && innerHeight && askedHeight >= OPEN_FLOOR && askedHeight - innerHeight > 120 && innerHeight <= COLLAPSED_CEILING) {
    return askedHeight;
  }
  return innerHeight ?? askedHeight;
}
