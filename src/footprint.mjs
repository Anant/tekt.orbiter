// How big the companion is on a given screen, in both states. Logical pixels; `workWidth` and
// `workHeight` are the monitor's work area, so the taskbar or Dock is already excluded.
import { savedSize, screenKey } from './settings-frame.mjs';
import { anchorOf, place } from './placement.mjs';

export const DESIGN = { width: 620, height: 540 };
/** The open panel's floor. */
export const MIN = { width: 330, height: 430 };
/** The window's own floor, paired with minWidth/minHeight in tauri.conf.json. A smaller size is
 *  refused, so `outerSize` never reports it back and a pass that waits for it never settles. */
export const WINDOW_MIN = { width: 300, height: 180 };
/** Below this open width the panel switches to its tighter layout. */
export const COMPACT_WIDTH = 480;
/** Narrow windows on shorter work areas use the smallest stage. */
export const SHORT_HEIGHT = 900;
/** The stage with the robot off: the flat mark on its own. */
export const FLAT_STAGE = 84;

/**
 * Per layout, paired with .native / .compact / .tiny in styles.css. `stage` is the robot's stage
 * height, `pillHalf` half the pill with its labels showing (measured at 265 and 259 with DM Sans,
 * so a wider fallback font still fits), `padX` the window's side padding, and `collapsed` the
 * closed window's height: padding, stage and pill.
 */
export const LAYOUTS = {
  normal: { stage: 185, pillHalf: 165, padX: 12, collapsed: 270 },
  compact: { stage: 126, pillHalf: 150, padX: 9, collapsed: 205 },
  tiny: { stage: 100, pillHalf: 150, padX: 9, collapsed: 180 },
};

/**
 * From the open window's size, so the stage never outgrows it. An open window shorter than the design
 * needs the smallest stage, whether the screen or the user made it short.
 * @returns {'normal' | 'compact' | 'tiny'}
 */
export function layoutOf(openWidth, workHeight, openHeight = DESIGN.height) {
  if (Math.round(openHeight) < DESIGN.height) return 'tiny';
  if (!(openWidth < COMPACT_WIDTH)) return 'normal';
  return workHeight > 0 && workHeight < SHORT_HEIGHT ? 'tiny' : 'compact';
}

/**
 * Both window sizes for a work area. Closed, the window is only as wide as the pill: it is
 * mostly empty, but it still takes the clicks meant for whatever is under
 * it, so the open panel's width there was a dead strip across someone else's window. A zero work
 * area (no monitor) keeps the design size.
 *
 * `open` is a remembered open size, and it decides the layout: the panel gets what the stage leaves.
 * The closed window keeps the size this screen gives it, so closing puts the robot back where it was.
 * @param {{ workWidth: number, workHeight: number, robot?: boolean, open?: { width: number, height: number } }} input
 */
export function footprint({ workWidth, workHeight, robot = true, open }) {
  const fitted = {
    width: workWidth > 0 ? Math.floor(Math.min(DESIGN.width, workWidth - 48)) : DESIGN.width,
    height: workHeight > 0 ? Math.floor(Math.min(DESIGN.height, workHeight - 80)) : DESIGN.height,
  };
  const size = open ?? { width: fitted.width, height: Math.max(WINDOW_MIN.height, fitted.height) };
  const layout = layoutOf(size.width, workHeight, size.height);
  const spec = LAYOUTS[layout];
  const closed = LAYOUTS[layoutOf(fitted.width, workHeight, fitted.height)];
  // With the robot off the stage is a flat mark, and the window gives that height back.
  const reliefOf = item => robot ? 0 : Math.max(0, item.stage - FLAT_STAGE);
  const relief = reliefOf(spec);
  const closedWidth = Math.min(fitted.width, Math.max(WINDOW_MIN.width, 2 * (closed.pillHalf + closed.padX)));
  return {
    layout,
    stage: spec.stage - relief,
    pillHalf: spec.pillHalf,
    // The shortest the open panel may be made where neither side of the robot has room.
    floor: Math.min(fitted.height, MIN.height - relief),
    open: size,
    collapsed: { width: closedWidth, height: Math.max(WINDOW_MIN.height, closed.collapsed - reliefOf(closed)) },
  };
}

/** Resolve the destination screen before deriving an anchor from a saved corner. */
export function monitorFootprint(monitor, robot, storage = localStorage) {
  const scale = monitor?.scaleFactor || 1;
  const workWidth = (monitor?.workArea.size.width ?? 0) / scale;
  const workHeight = (monitor?.workArea.size.height ?? 0) / scale;
  const fit = footprint({workWidth, workHeight, robot});
  if (!monitor) return fit;
  const saved = state => savedSize(screenKey(monitor, state), fit[state], workWidth, workHeight, storage);
  return { ...footprint({workWidth, workHeight, robot, open: saved('open')}), collapsed: saved('collapsed') };
}

/** The inverse of `anchorOf`: the top-left that puts the robot's stage at `anchor` in a window
 *  laid out as `width` x `height`, with `stage`, `shift` and `above` as it is drawn now. */
export function windowFor(anchor, { width, height, stage, shift = 0, above = false, pad = 0 }) {
  return { x: anchor.cx - width / 2 - shift, y: above ? anchor.top + stage + pad - height : anchor.top - pad };
}

/**
 * Where a remembered closed window goes when the window is not yet the size it was remembered at.
 * The remembered top-left belongs to the closed window of the screen it is on, `fit`, so the robot
 * is read from that size. The window is then moved so the robot lands there as the window is drawn
 * now; the sizing pass that follows resizes around the robot and ends on the remembered corner.
 * Moving the old-size window to the remembered corner would shift the robot by half the width
 * difference, and the shorter screen's layout would never be applied.
 * Closed, `place` stands the robot at the foot of the window wherever the window then fits under
 * `top`, the top of that screen's work area. Read from the head instead, the sizing pass would lift
 * the window by the pill's height, and by as much again at every return.
 */
export function restoreAt({ saved, fit, current, pad = 0, top = Infinity }) {
  const robot = anchorOf({ x: saved.x, y: saved.y, width: fit.collapsed.width, height: fit.collapsed.height, stage: fit.stage, above: saved.y >= top, pad });
  const at = windowFor(robot, { ...current, pad });
  return { x: Math.round(at.x), y: Math.round(at.y) };
}

/**
 * The closed window to remember for a window that is open now, possibly on another screen. The
 * robot is read with the stage the window is drawn with (`drawn`), not the destination's: with the
 * panel above, the robot's top is the window's bottom less that stage, and the destination's would
 * put it 26 points off between the compact and tiny layouts. The destination's sizes are used only
 * for the closed window placed around it.
 */
export function keptClosed({ window: win, drawn, shift = 0, above = false, fit, area, pad = 0, reach = fit.collapsed.width / 2, keep = fit.stage }) {
  const robot = anchorOf({ ...win, stage: drawn, shift, above, pad });
  return place({
    anchor: robot, pad, width: fit.collapsed.width, height: fit.collapsed.height, stage: fit.stage,
    expanded: false, area, reach, keep,
  });
}
