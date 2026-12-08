/** Right-click actions for a saved chat or project. Pin is the extra one: it is already a row control. */
export function rowMenu(item) {
  const link = typeof item?.url === 'string' ? item.url : '';
  return [
    { id: 'copy-name', label: 'Copy name', text: item?.title || '' },
    { id: 'copy-link', label: 'Copy link', text: link, disabled: !link },
    { id: 'open', label: 'Go to source', disabled: !link },
    { id: 'pin', label: item?.pinned ? 'Unpin' : 'Pin' },
  ];
}

/** The control Tab should land on once the menu has closed. The menu's own items are not in `elements`. */
export function tabNeighbor(current, elements, backward) {
  const at = elements.indexOf(current);
  if (at < 0) return null;
  const next = backward ? at - 1 : at + 1;
  if (next < 0 || next >= elements.length) return null;
  return elements[next];
}

/** The next enabled action. `active` is -1 when the menu has just opened and nothing in it is focused. */
export function nextMenuIndex(actions, active, key) {
  const enabled = [];
  actions.forEach((action, index) => { if (!action?.disabled) enabled.push(index); });
  if (!enabled.length) return null;
  if (key === 'Home') return enabled[0];
  if (key === 'End') return enabled[enabled.length - 1];
  if (key !== 'ArrowDown' && key !== 'ArrowUp') return null;
  const at = enabled.indexOf(active);
  if (at < 0) return key === 'ArrowUp' ? enabled[enabled.length - 1] : enabled[0];
  const step = key === 'ArrowDown' ? 1 : -1;
  return enabled[(at + step + enabled.length) % enabled.length];
}

/** Keep the menu inside the window. A click at the right or bottom edge must not hang off it. */
export function menuPosition(x, y, width, height, menuWidth = 180, menuHeight = 168) {
  const maxX = Math.max(8, width - menuWidth - 8);
  const maxY = Math.max(8, height - menuHeight - 8);
  return {
    x: Math.round(Math.min(Math.max(Number(x) || 0, 8), maxX)),
    y: Math.round(Math.min(Math.max(Number(y) || 0, 8), maxY)),
  };
}
