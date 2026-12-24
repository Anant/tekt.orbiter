// Where the window goes so the robot stays where the user left it and the panel opens into the room
// the work area actually has. Logical pixels throughout; `area` is the monitor's work area, so the
// taskbar or Dock is already excluded.
const clamp = (value, low, high) => Math.max(low, Math.min(value, Math.max(low, high)));
// Round inside the integer range that still fits. Rounding the clamped edge of a fractional
// scale (412.5px in a work area that ends at 1920) would step one pixel back out.
const snapInside = (value, low, high) => {
  if (!(high >= low)) return Math.round(low);
  const rounded = Math.round(clamp(value, low, high));
  return Math.min(Math.floor(high), Math.max(Math.ceil(low), rounded));
};

/**
 * Open size for the companion. It scales down from the design size so it stays within `footprint`
 * of the work area, and it never asks for less than the window minimum — a smaller request is
 * refused and a pass that waits for that size never settles.
 */
export function fittedOpenSize({
  workWidth,
  workHeight,
  designWidth,
  designHeight,
  footprint,
  minWidth,
  minHeight,
  margin = 24,
}) {
  const area = workWidth > 0 && workHeight > 0 ? workWidth * workHeight : 0;
  const design = designWidth * designHeight;
  const ratio = area && design ? Math.min(1, Math.sqrt((area * footprint) / design)) : 1;
  const capWidth = workWidth ? Math.min(designWidth, workWidth - margin) : designWidth;
  const capHeight = workHeight ? Math.min(designHeight, workHeight - margin) : designHeight;
  const budget = area * footprint;
  let width = Math.min(designWidth * ratio, capWidth);
  let height = Math.min(designHeight * ratio, capHeight);
  // Raising one side to its floor spends area the proportion had left for the other,
  // so that side gives the area back. When the floor rectangle itself is over the
  // budget, both floors stand: a smaller request is refused. A zero work area has
  // no budget and keeps the design size.
  const floorOver = budget > 0 && minWidth * minHeight > budget;
  if (floorOver) {
    width = minWidth;
    height = minHeight;
  } else if (budget > 0) {
    if (width < minWidth) {
      width = minWidth;
      height = Math.min(height, budget / width);
    }
    if (height < minHeight) {
      height = minHeight;
      width = Math.min(width, budget / height);
    }
  }
  width = clamp(width, minWidth, Math.max(minWidth, capWidth));
  height = clamp(height, minHeight, Math.max(minHeight, capHeight));
  const fitted = { width: Math.round(width), height: Math.round(height) };
  if (!floorOver && budget > 0 && fitted.width * fitted.height > budget) {
    if (fitted.height > minHeight && fitted.width <= minWidth) fitted.height = Math.max(minHeight, Math.floor(budget / fitted.width));
    else if (fitted.width > minWidth && fitted.height <= minHeight) fitted.width = Math.max(minWidth, Math.floor(budget / fitted.height));
  }
  return fitted;
}

// The robot's on-screen anchor — horizontal centre and top of its stage — from the window as laid out now.
// `pad` is the window's own vertical padding, which sits between its edge and the robot's stage.
export function anchorOf({ x, y, width, height, stage, shift = 0, above = false, pad = 0 }) {
  return { cx: x + width / 2 + shift, top: above ? y + height - stage - pad : y + pad };
}

// `reach` is half the drawn robot's width (from its centre to its side edge): closed, the
// transparent window padding may hang past a side edge so the robot can sit flush against it;
// open, the robot may slide sideways inside the window up to that margin.
// `keep` is how much of the robot's stage has to stay inside the work area vertically, defaulting
// to the whole stage so the drawn robot stays fully inside the work area on all four sides.
export function place({ anchor, width, height, minHeight = height, stage, expanded, area, reach = width / 2, pad = 0, keep = stage, preferAbove = false }) {
  const { left, top, right, bottom } = area;
  const limit = Math.max(0, width / 2 - reach);
  if (!expanded) {
    // Closed, the drawn robot stays inside the work area on all four sides; only the transparent
    // window padding may extend past an edge. Where the pill would land behind the Dock or taskbar
    // it moves above the robot instead, and the window moves up so the robot does not.
    const x = snapInside(anchor.cx - width / 2, left - limit, right - width + limit);
    const robot = snapInside(anchor.top, top - (stage - keep), bottom - keep), above = (preferAbove && robot + stage + pad - height >= top) || robot + height - 2 * pad > bottom;
    const y = Math.round(above ? robot + stage + pad - height : robot - pad);
    return { x, y, above, shift: 0, height };
  }
  const below = bottom - anchor.top + pad, overhead = anchor.top + stage + pad - top;
  const fits = below >= height || overhead >= height;
  const above = (preferAbove && overhead >= height) || (below < height && overhead > below);
  // Where neither side has room, a shorter panel (it scrolls) beats moving the robot.
  const tall = fits ? height : Math.round(clamp(Math.max(below, overhead), minHeight, height));
  const y = Math.round(clamp(above ? anchor.top + stage + pad - tall : anchor.top - pad, top, bottom - tall));
  const x = Math.round(clamp(anchor.cx - width / 2, left, right - width));
  const shift = Math.round(clamp(anchor.cx - (x + width / 2), -limit, limit));
  return { x, y, above, shift, height: tall };
}

/** A window nudged back into the work area whole, or pinned to its top-left where it is too big. */
export function keepInside({ x, y, width, height, area }) {
  return { x: snapInside(x, area.left, area.right - width), y: snapInside(y, area.top, area.bottom - height) };
}

/** The top of the window has to sit inside a work area. A remembered corner of a monitor that is
 * gone does not. */
export function positionFits(monitors, x, y, width, height) {
  if (!Number.isFinite(x) || !Number.isFinite(y) || !(width > 0) || !(height > 0)) return false;
  const ax = x + width / 2;
  const ay = y + Math.min(48, height);
  return monitors.some(area => ax >= area.left && ax <= area.right && ay >= area.top && ay <= area.bottom);
}

/** Logical pixels of air between the window and a corner of the work area. */
export const PILL_MARGIN = 16;

/** Where the move shortcut can put the pill. The first is the default. */
export const PILL_PLACES = [
  { id: 'cursor', label: 'Under the cursor' },
  { id: 'center', label: 'Center of the screen' },
  { id: 'top-left', label: 'Top left' },
  { id: 'top-right', label: 'Top right' },
  { id: 'bottom-left', label: 'Bottom left' },
  { id: 'bottom-right', label: 'Bottom right' },
];

export function pillPlace(value) {
  return PILL_PLACES.some(place => place.id === value) ? value : 'cursor';
}

const finitePoint = (point) => !!point && Number.isFinite(point.x) && Number.isFinite(point.y);

function rectOf(rect, scale, pointerScale) {
  if (!rect || !(rect.width > 0) || !(rect.height > 0)) return null;
  if (pointerScale == null) return { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
  const factor = scale > 0 ? scale : 1;
  return { x: rect.x / factor, y: rect.y / factor, width: rect.width / factor, height: rect.height / factor };
}

/** Tao on macOS builds the monitor size as device pixels times the scale again, so the reported
 * bounds are `scale` too big and overlap the next display. The origin is only scaled once.
 * Dividing the size by `scale` a second time recovers the point size `CGDisplayBounds` has.
 * If that guess does not cover the work area it is the wrong reading and is dropped. */
function boundsInSpace(monitor, scale, pointerScale, macosBounds) {
  if (!monitor.bounds || !(monitor.bounds.width > 0) || !(monitor.bounds.height > 0)) return null;
  if (!macosBounds) return rectOf(monitor.bounds, scale, pointerScale);
  const factor = scale > 0 ? scale : 1;
  const bounds = {
    x: monitor.bounds.x / factor,
    y: monitor.bounds.y / factor,
    width: monitor.bounds.width / (factor * factor),
    height: monitor.bounds.height / (factor * factor),
  };
  const work = rectOf(monitor.work, scale, pointerScale);
  if (!work || !(bounds.width > 0) || !(bounds.height > 0)) return null;
  const covers = bounds.x <= work.x + 1 && bounds.y <= work.y + 1
    && bounds.x + bounds.width >= work.x + work.width - 1
    && bounds.y + bounds.height >= work.y + work.height - 1;
  return covers ? bounds : null;
}

function contains(rect, point) {
  return point.x >= rect.x && point.x < rect.x + rect.width && point.y >= rect.y && point.y < rect.y + rect.height;
}

function nearestWork(monitors, point) {
  let best = null;
  let bestDistance = Infinity;
  for (const monitor of monitors) {
    const rect = monitor.work;
    const dx = point.x < rect.x ? rect.x - point.x : point.x > rect.x + rect.width ? point.x - (rect.x + rect.width) : 0;
    const dy = point.y < rect.y ? rect.y - point.y : point.y > rect.y + rect.height ? point.y - (rect.y + rect.height) : 0;
    const distance = dx * dx + dy * dy;
    if (distance < bestDistance) {
      bestDistance = distance;
      best = monitor;
    }
  }
  return best;
}

/**
 * The screen the user is on. The pointer wins when it can be read, including when it sits in
 * the menu bar, Dock or taskbar (outside the work area, still nearest that screen). The focused
 * window is the fallback when the pointer cannot be read. A shared edge belongs to the monitor
 * on the right / below, so two screens do not both claim it.
 */
function activeScreen(monitors, pointer, focus) {
  const point = finitePoint(pointer) ? pointer : finitePoint(focus) ? focus : null;
  if (!point) return null;
  return monitors.find(monitor => monitor.bounds && contains(monitor.bounds, point))
    || monitors.find(monitor => contains(monitor.work, point))
    || nearestWork(monitors, point);
}

/**
 * Where to move the window so the pill lands on the active screen.
 *
 * `monitors[].work` and `bounds` are Tauri physical pixels. `scale` is that monitor's factor.
 * `window` and `anchor` are logical pixels: the size Tauri keeps while the window changes
 * screens, and the pill's center measured from the window's top-left.
 *
 * `pointerScale` is set when the pointer was reported in a space that is *not* per-monitor
 * physical pixels. macOS multiplies a global point by the primary scale; Linux multiplies a
 * GDK point by the default scale. Pass that scale and each monitor is divided by its own, so
 * a 2x built-in beside a 1x external shares one point space. Pass `1` when the pointer is
 * already in that point space. Leave it null on Windows, where the cursor and the work areas
 * are already the same physical pixels — and where dividing by each monitor's scale would
 * pull a 1.5x screen out of line with a 1x neighbour.
 *
 * The display that contains the pointer is chosen from its full bounds, then the window is
 * placed in the work area. Nearest-work-area is only the fallback when the point is on no
 * display — a menu bar stacked under another screen is closer to that neighbour's work area
 * than to its own, and would otherwise send the pill upstairs. Pass `macosBounds` so the
 * doubled Tao size is put back before that test. Linux bounds are scaled once and are used.
 *
 * Cursor placement puts `anchor` (the pill's center) on the pointer, then clamps the whole
 * window inside the work area. Center and corners place the window itself. Corners keep
 * `margin` logical pixels of air, and give that air up only when the window cannot fit, so it
 * still cannot slide under the taskbar. Returns null when cursor placement has no pointer, or
 * when no screen qualifies.
 *
 * `logicalX/Y` is the top-left to remember, and what macOS and Linux expect from
 * `setPosition(LogicalPosition)` — that call is *not* multiplied by the window's current scale.
 * `x/y` is the physical top-left Windows expects from `setPosition(PhysicalPosition)`, which
 * *is* used as-is. Passing the logical value through the Windows call would multiply it by
 * whichever screen the window happens to be on.
 *
 * @param {{
 *   place: string,
 *   monitors: Array<{ scale?: number, work?: { x: number, y: number, width: number, height: number }, bounds?: { x: number, y: number, width: number, height: number } }>,
 *   pointer?: { x: number, y: number } | null,
 *   focus?: { x: number, y: number } | null,
 *   window: { width: number, height: number },
 *   anchor?: { x: number, y: number },
 *   margin?: number,
 *   pointerScale?: number | null,
 *   macosBounds?: boolean,
 * }} args
 * @returns {{ x: number, y: number, logicalX: number, logicalY: number, scale: number, monitorIndex: number, place: string, fellBack: boolean, area: { left: number, top: number, right: number, bottom: number } } | null}
 */
export function placePill({
  place,
  monitors,
  pointer = null,
  focus = null,
  window: win,
  anchor,
  margin = PILL_MARGIN,
  pointerScale = null,
  macosBounds = false,
}) {
  if (!PILL_PLACES.some(item => item.id === place)) return null;
  if (!Array.isArray(monitors) || !monitors.length) return null;
  if (!(win?.width > 0) || !(win?.height > 0)) return null;
  // Under the cursor needs a pointer. When only the focused window is known, the pill goes to
  // the centre of that screen instead of staying on the old one. Neither point means no move.
  const cursorFallback = place === 'cursor' && !finitePoint(pointer);
  if (cursorFallback && !finitePoint(focus)) return null;
  const mode = cursorFallback ? 'center' : place;
  const scaleOfPointer = pointerScale == null ? null : (pointerScale > 0 ? pointerScale : 1);
  const into = (point) => {
    if (!finitePoint(point)) return null;
    if (scaleOfPointer == null) return { x: point.x, y: point.y };
    return { x: point.x / scaleOfPointer, y: point.y / scaleOfPointer };
  };
  const prepared = monitors.map((monitor, monitorIndex) => {
    const scale = monitor.scale > 0 ? monitor.scale : 1;
    return {
      scale,
      monitorIndex,
      work: rectOf(monitor.work, scale, scaleOfPointer),
      bounds: boundsInSpace(monitor, scale, scaleOfPointer, macosBounds),
    };
  }).filter(monitor => monitor.work);
  const host = activeScreen(prepared, into(pointer), into(focus));
  if (!host) return null;
  const width = scaleOfPointer == null ? win.width * host.scale : win.width;
  const height = scaleOfPointer == null ? win.height * host.scale : win.height;
  const anchorX = scaleOfPointer == null ? (anchor?.x || 0) * host.scale : (anchor?.x || 0);
  const anchorY = scaleOfPointer == null ? (anchor?.y || 0) * host.scale : (anchor?.y || 0);
  const gap = scaleOfPointer == null ? margin * host.scale : margin;
  const { x: left, y: top, width: workWidth, height: workHeight } = host.work;
  const right = left + workWidth;
  const bottom = top + workHeight;
  let x;
  let y;
  if (mode === 'cursor') {
    const at = into(pointer);
    x = at.x - anchorX;
    y = at.y - anchorY;
  } else if (mode === 'center') {
    x = left + (workWidth - width) / 2;
    y = top + (workHeight - height) / 2;
  } else {
    const inset = Math.max(0, gap);
    x = place.endsWith('right') ? right - width - inset : left + inset;
    y = place.startsWith('bottom') ? bottom - height - inset : top + inset;
  }
  x = snapInside(x, left, right - width);
  y = snapInside(y, top, bottom - height);
  const logicalX = scaleOfPointer == null ? x / host.scale : x;
  const logicalY = scaleOfPointer == null ? y / host.scale : y;
  const toLogical = (value) => scaleOfPointer == null ? value / host.scale : value;
  return {
    x: scaleOfPointer == null ? x : Math.round(x * host.scale),
    y: scaleOfPointer == null ? y : Math.round(y * host.scale),
    logicalX,
    logicalY,
    scale: host.scale,
    monitorIndex: host.monitorIndex,
    place,
    fellBack: cursorFallback,
    area: { left: toLogical(left), top: toLogical(top), right: toLogical(right), bottom: toLogical(bottom) },
  };
}

/**
 * A Windows position remembered in physical pixels. Putting the logical value through
 * `setPosition` multiplies it by the scale of the screen the window is starting on, so a
 * corner of a 150% display comes back on the 100% display beside it. Returns that physical
 * top-left when it still lies on a monitor, otherwise null and the older logical memory is used.
 *
 * @param {{ saved?: { x: number, y: number } | null, monitors?: Array<{ scale?: number, work?: { x: number, y: number, width: number, height: number }, bounds?: { x: number, y: number, width: number, height: number } }>, width: number, height: number }} args
 * @returns {{ x: number, y: number, physical: true } | null}
 */
export function restorePhysical({ saved, monitors, width, height }) {
  if (!finitePoint(saved) || !monitors?.length || !(width > 0) || !(height > 0)) return null;
  const host = monitors.find(monitor => {
    const scale = monitor.scale > 0 ? monitor.scale : 1;
    const wide = width * scale;
    const tall = height * scale;
    const ax = saved.x + wide / 2;
    const ay = saved.y + Math.min(48 * scale, tall);
    // The work area is the bar the window has to clear. Full bounds would accept a corner the
    // taskbar has since grown over, and the logical path used to reject that.
    const area = monitor.work && monitor.work.width > 0 && monitor.work.height > 0 ? monitor.work : monitor.bounds;
    return !!area && ax >= area.x && ax <= area.x + area.width && ay >= area.y && ay <= area.y + area.height;
  });
  if (!host) return null;
  return { x: Math.round(saved.x), y: Math.round(saved.y), physical: true };
}

/** macOS and Linux take the logical top-left. Windows takes the physical one: a logical
 * position is multiplied by the scale of the screen the window is on now, which is the wrong
 * screen when the pill is moving to another.
 *
 * @param {{ x: number, y: number, logicalX: number, logicalY: number } | null} placed
 * @param {string} os
 * @returns {{ physical: boolean, x: number, y: number } | null}
 */
export function placeTarget(placed, os) {
  if (!placed) return null;
  if (os === 'windows') return { physical: true, x: placed.x, y: placed.y };
  return { physical: false, x: placed.logicalX, y: placed.logicalY };
}

/** Where the window should come back: the remembered place when it still lies on a monitor,
 * otherwise the centre of the monitor under the pointer. */
export function restorePosition({ saved, monitors, pointer, width, height }) {
  if (!monitors?.length || !(width > 0) || !(height > 0)) return null;
  if (saved && positionFits(monitors, saved.x, saved.y, width, height)) {
    return { x: Math.round(saved.x), y: Math.round(saved.y), centred: false };
  }
  const point = pointer && Number.isFinite(pointer.x) && Number.isFinite(pointer.y) ? pointer : null;
  const host = (point && monitors.find(area => point.x >= area.left && point.x < area.right && point.y >= area.top && point.y < area.bottom)) || monitors[0];
  return {
    x: Math.round(host.left + (host.right - host.left - width) / 2),
    y: Math.round(host.top + (host.bottom - host.top - height) / 2),
    centred: true,
  };
}
