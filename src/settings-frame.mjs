// Settings borrows a larger frame and gives it back. The footprint in footprint.mjs is unchanged:
// this does not pick a layout, and the caller keeps layoutOf on the footprint width. A wider
// settings window must not flip compact or tiny.
import { WINDOW_MIN } from './footprint.mjs';

/** How far Settings opens the companion past the size it already had. Logical pixels. */
export const SETTINGS_BUMP = { width: 40, height: 96 };
/** The same air fittedOpenSize leaves at the edge of the work area. */
export const SETTINGS_MARGIN = 24;
/**
 * GTK counts an invisible resize border in outerSize and not in setSize. On the window that
 * walked, that border was 32 logical pixels (212 reported, 180 asked). A difference inside this
 * slack is still the size we asked for, not a resize the user made.
 */
export const SIZE_SLACK = 48;
/**
 * A collapsed window is at least ~250px shorter than the open panel. A size within this of the
 * footprint open size is still that panel, including one the user made a little shorter.
 */
export const OPEN_SPAN = 120;

function finiteSize(size) {
  if (!size) return null;
  const width = Number(size.width);
  const height = Number(size.height);
  if (!Number.isFinite(width) || !Number.isFinite(height)) return null;
  if (width < WINDOW_MIN.width || height < WINDOW_MIN.height) return null;
  return { width: Math.round(width), height: Math.round(height) };
}

function openEnough(size, open) {
  return !!size && size.height >= open.height - OPEN_SPAN && size.width >= WINDOW_MIN.width;
}

/**
 * The size to give back when Settings closes. Prefer the size setSize was given. outerSize is
 * only used on an axis that moved by more than the GTK border, so a settings open/close does
 * not walk the window by that border.
 * Opening from the collapsed window must not restore that short frame. Opening from a panel
 * the user already shortened keeps that height: it is a real resize, not the closed window.
 */
export function sizeToRemember({ lastAsked, measured, open, wasExpanded = false }) {
  const asked = finiteSize(lastAsked);
  const seen = finiteSize(measured);
  const fallback = { width: open.width, height: open.height };
  if (wasExpanded && (asked || seen)) {
    const width = asked && seen && Math.abs(asked.width - seen.width) > SIZE_SLACK ? seen.width : (asked?.width ?? seen.width);
    const height = asked && seen && Math.abs(asked.height - seen.height) > SIZE_SLACK ? seen.height : (asked?.height ?? seen.height);
    const mixed = finiteSize({ width, height });
    if (mixed) return mixed;
  }
  if (asked && seen && openEnough(asked, open)) {
    const width = Math.abs(asked.width - seen.width) > SIZE_SLACK ? seen.width : asked.width;
    const height = Math.abs(asked.height - seen.height) > SIZE_SLACK ? seen.height : asked.height;
    const mixed = finiteSize({ width, height });
    if (mixed && openEnough(mixed, open)) return mixed;
  }
  if (asked && openEnough(asked, open)) return asked;
  if (seen && openEnough(seen, open)) return seen;
  return fallback;
}

/** Larger than `base`, never under the window floor, never past the work area, and never smaller than `base`. */
export function settingsOpenSize(base, work, bump = SETTINGS_BUMP) {
  const widthCap = work?.workWidth > 0 ? Math.max(WINDOW_MIN.width, work.workWidth - SETTINGS_MARGIN) : Infinity;
  const heightCap = work?.workHeight > 0 ? Math.max(WINDOW_MIN.height, work.workHeight - SETTINGS_MARGIN) : Infinity;
  const width = Math.min(widthCap, Math.max(WINDOW_MIN.width, base.width + bump.width));
  const height = Math.min(heightCap, Math.max(WINDOW_MIN.height, base.height + bump.height));
  return {
    width: Math.round(Math.max(base.width, width)),
    height: Math.round(Math.max(base.height, height)),
  };
}

/**
 * `session` is `{ active, restore, openWidth, openHeight }` while Settings is up.
 * `size` null means the caller keeps the footprint size for this state.
 * A second pass while Settings stays open does not bump again. A footprint change (the robot
 * toggled) rebases on the new open size instead of treating the borrowed frame as the original.
 *
 * @param {{
 *   expanded: boolean,
 *   settings: boolean,
 *   open: {width: number, height: number},
 *   lastAsked?: {width: number, height: number} | null,
 *   measured?: {width: number, height: number} | null,
 *   session?: {active: boolean, restore: {width: number, height: number}, openWidth: number, openHeight: number} | null,
 *   work?: {workWidth: number, workHeight: number} | null,
 *   bump?: {width: number, height: number},
 *   wasExpanded?: boolean,
 * }} input
 * @returns {{
 *   session: {active: boolean, restore: {width: number, height: number}, openWidth: number, openHeight: number} | null,
 *   size: {width: number, height: number} | null,
 * }}
 */
export function nextSettingsFrame({ expanded, settings, open, lastAsked = null, measured = null, session = null, work = null, bump = SETTINGS_BUMP, wasExpanded = false }) {
  if (!expanded) return { session: null, size: null };
  if (settings) {
    const same = !!(session?.active && session.openWidth === open.width && session.openHeight === open.height);
    const remembered = same ? finiteSize(session.restore) : null;
    const restore = remembered
      ?? (session?.active ? { width: open.width, height: open.height } : sizeToRemember({ lastAsked, measured, open, wasExpanded }));
    return {
      session: { active: true, restore, openWidth: open.width, openHeight: open.height },
      size: settingsOpenSize(restore, work, bump),
    };
  }
  const restore = session?.active ? finiteSize(session.restore) : null;
  if (restore) return { session: null, size: restore };
  return { session: null, size: null };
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
