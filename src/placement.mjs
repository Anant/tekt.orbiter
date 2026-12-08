// Where the window goes so the robot stays where the user left it and the panel opens into the room
// the work area actually has. Logical pixels throughout; `area` is the monitor's work area, so the
// taskbar or Dock is already excluded.
const clamp = (value, low, high) => Math.max(low, Math.min(value, Math.max(low, high)));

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

// `reach` is how far the robot may come to the window's edge as it slides sideways inside it.
// `keep` is how much of the robot's stage has to stay inside the work area vertically. The sides let
// the robot slide to the window's edge and hang past the screen's; the bottom had no equivalent, so
// the whole stage had to fit and a robot dropped over the taskbar sprang back up to 200px later.
export function place({ anchor, width, height, minHeight = height, stage, expanded, area, reach = width / 2, pad = 0, keep = stage }) {
  const { left, top, right, bottom } = area;
  const limit = Math.max(0, width / 2 - reach);
  if (!expanded) {
    // Closed, only the robot has to stay on screen. Where the pill would land behind the Dock or
    // taskbar it moves above the robot instead, and the window moves up so the robot does not.
    const x = Math.round(clamp(anchor.cx - width / 2, left - limit, right - width + limit));
    const robot = clamp(anchor.top, top - (stage - keep), bottom - keep), above = robot + height - 2 * pad > bottom;
    const y = Math.round(above ? robot + stage + pad - height : robot - pad);
    return { x, y, above, shift: Math.round(anchor.cx - (x + width / 2)), height };
  }
  const below = bottom - anchor.top + pad, overhead = anchor.top + stage + pad - top;
  const fits = below >= height || overhead >= height;
  const above = below < height && overhead > below;
  // Where neither side has room, a shorter panel (it scrolls) beats moving the robot.
  const tall = fits ? height : Math.round(clamp(Math.max(below, overhead), minHeight, height));
  const y = Math.round(clamp(above ? anchor.top + stage + pad - tall : anchor.top - pad, top, bottom - tall));
  const x = Math.round(clamp(anchor.cx - width / 2, left, right - width));
  const shift = Math.round(clamp(anchor.cx - (x + width / 2), -limit, limit));
  return { x, y, above, shift, height: tall };
}

/** The top of the window has to sit inside a work area. A remembered corner of a monitor that is
 * gone does not. */
export function positionFits(monitors, x, y, width, height) {
  if (!Number.isFinite(x) || !Number.isFinite(y) || !(width > 0) || !(height > 0)) return false;
  const ax = x + width / 2;
  const ay = y + Math.min(48, height);
  return monitors.some(area => ax >= area.left && ax <= area.right && ay >= area.top && ay <= area.bottom);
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
