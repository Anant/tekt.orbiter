// What the open companion shows so it can be resized, paired, and given room for Settings,
// without changing the footprint the rest of the window is built on. Sizes here are a temporary
// frame around that footprint. `place()` still runs, so the robot stays where it was.

/** How far Settings grows the open window, in logical pixels. Enough for one tabbed section. */
export const SETTINGS_GROW = { width: 48, height: 96 };

/**
 * The corner the user can see, and the Tauri resize direction that matches it.
 * Below the robot the free corner is the window's south-east; above, the panel's outer
 * corner is the north-west. The collapse control already occupies the north-east.
 * A collapsed window is sized to the robot, so a grip there would invite a resize the
 * next pass puts back.
 * @returns {{ corner: 'south-east' | 'north-west', direction: 'SouthEast' | 'NorthWest' } | null}
 */
export function resizeAffordance({ expanded, above }) {
  if (!expanded) return null;
  if (above) return { corner: 'north-west', direction: 'NorthWest' };
  return { corner: 'south-east', direction: 'SouthEast' };
}

/**
 * A red Pair bubble while Orbiter Link has no paired browser.
 * Unknown stays quiet: the service has not answered yet, and a flash of Pair before that
 * answer is a claim we have not earned. The preview has no companion service, so it is
 * not "unpaired" either.
 * @returns {{ label: 'Pair', section: 'connect' } | null}
 */
export function pairBadge({ native, serviceKnown, paired }) {
  if (!native || !serviceKnown) return null;
  const list = Array.isArray(paired) ? paired : [];
  if (list.length > 0) return null;
  return { label: 'Pair', section: 'connect' };
}

/**
 * The window while Settings is open, and the size to return to.
 * Growth is applied to the size remembered on the way in, never to the already grown size,
 * so a second pass does not compound. It never asks for less than the window minimum — a
 * refused setSize never settles — and it never shrinks a window that is already at the
 * work-area cap. A zero work area has no cap. The remembered size is what the layout pass
 * last requested, not `outerSize`: GTK counts a resize border in one and not the other.
 */
export function settingsFrame({
  active,
  open,
  remembered,
  workWidth = 0,
  workHeight = 0,
  margin = 24,
  minWidth,
  minHeight,
  grow = SETTINGS_GROW,
}) {
  const base = remembered && remembered.width > 0 && remembered.height > 0
    ? { width: remembered.width, height: remembered.height }
    : { width: open.width, height: open.height };
  if (!active) return { width: Math.round(base.width), height: Math.round(base.height), remembered: base };
  const maxWidth = workWidth > 0 ? Math.max(base.width, workWidth - margin) : base.width + grow.width;
  const maxHeight = workHeight > 0 ? Math.max(base.height, workHeight - margin) : base.height + grow.height;
  const width = Math.round(Math.min(Math.max(base.width + grow.width, minWidth), Math.max(minWidth, maxWidth)));
  const height = Math.round(Math.min(Math.max(base.height + grow.height, minHeight), Math.max(minHeight, maxHeight)));
  return { width, height, remembered: base };
}

/**
 * What to remember across opening and closing Settings.
 * Entering from the open panel snapshots the size last applied. Entering from the closed
 * robot snapshots the footprint open size: the closed window is not a size to restore the
 * panel to. A later pass while Settings stays open keeps that snapshot, so the grown size
 * is not remembered as the way back. Leaving Settings while the panel stays open restores
 * the snapshot. Collapsing clears it — the closed footprint is the size that pass applies.
 */
export function nextSettingsMemory({ expanded, settings, wasExpanded, wasSettings, memory, applied, open }) {
  if (!expanded) return { memory: null, restore: null };
  if (settings) {
    if (wasSettings && memory && memory.width > 0 && memory.height > 0) return { memory, restore: null };
    const base = wasExpanded && applied && applied.width > 0 && applied.height > 0
      ? { width: Math.round(applied.width), height: Math.round(applied.height) }
      : { width: open.width, height: open.height };
    return { memory: base, restore: null };
  }
  if (wasSettings && memory && memory.width > 0 && memory.height > 0) return { memory: null, restore: memory };
  return { memory: null, restore: null };
}

/**
 * The robot toggle changes the footprint open size while Settings is up. If the snapshot
 * was that previous open size, follow the new one. A size the user had already changed
 * stays, and Settings still closes back to it.
 */
export function rebaseSettingsMemory(memory, previousOpen, nextOpen) {
  if (!memory || !previousOpen || !nextOpen) return memory ? { width: memory.width, height: memory.height } : null;
  if (memory.width === previousOpen.width && memory.height === previousOpen.height) {
    return { width: nextOpen.width, height: nextOpen.height };
  }
  return { width: memory.width, height: memory.height };
}
