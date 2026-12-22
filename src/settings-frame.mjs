export function screenKey(monitor, state) {
  return 'orbiter.size.' + JSON.stringify([state, monitor.name, monitor.position.x, monitor.position.y, monitor.scaleFactor]);
}

export function savedSize(key, fallback, width, height, storage = localStorage) {
  let size;
  try { size = JSON.parse(storage.getItem(key)); } catch { /* Storage is optional. */ }
  if (!Number.isFinite(size?.width) || !Number.isFinite(size?.height) || size.width < 300 || size.height < 180) size = fallback;
  return {
    width: Math.max(300, Math.min(size.width, width - 48)),
    height: Math.max(180, Math.min(size.height, height - 80)),
  };
}

/**
 * Where collapse returns to. A settings pass must not stamp the new open position onto a home
 * whose closed spot is still the place from before a drag: collapse would then match and walk
 * back. A window that has moved gets a closed spot read from where the robot is now.
 *
 * @param {{
 *   expanded: boolean,
 *   home: {x: number, y: number, shift: number, above: boolean, opened: {x: number, y: number}} | null,
 *   here: {x: number, y: number, shift?: number, above?: boolean},
 *   opened: {x: number, y: number},
 *   kept?: {x: number, y: number, shift: number, above: boolean} | null,
 * }} input
 */
export function nextHome({ expanded, home, here, opened, kept = null }) {
  if (!expanded) return null;
  const near = !!home && Math.abs(here.x - home.opened.x) < 2 && Math.abs(here.y - home.opened.y) < 2;
  const at = { x: opened.x, y: opened.y };
  if (near) return { ...home, opened: at };
  if (home && kept) return { x: kept.x, y: kept.y, shift: kept.shift, above: kept.above, opened: at };
  return { x: here.x, y: here.y, shift: here.shift ?? 0, above: !!here.above, opened: at };
}
