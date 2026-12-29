/** Right-click actions for a saved chat or project. Pin is the extra one: it is already a row control.
 *  Open in… is the per-item browser. It stays closed until asked, then lists the same options as
 *  the Default browser setting. Use as context marks the row for a later prompt; nothing leaves yet. */
export function rowMenu(item, state = {}) {
  const link = typeof item?.url === 'string' ? item.url : '';
  return [
    { id: 'copy-name', label: 'Copy name', text: item?.title || '' },
    { id: 'copy-link', label: 'Copy link', text: link, disabled: !link },
    { id: 'open', label: 'Go to source', disabled: !link },
    { id: 'prime-with', label: 'Prime with…', disabled: !link || item?.type === 'project' },
    { id: 'open-in', label: 'Open in…', disabled: !link, opens: true },
    { id: 'context', label: state.context ? 'Remove from context' : 'Use as context' },
    { id: 'pin', label: item?.pinned ? 'Unpin' : 'Pin' },
  ];
}

/** One row per option from `defaultBrowserOptions`. `browser` is `''` for the system default.
 *  The preview cannot launch a named browser, so those choices are disabled there. */
export function openInChoices(options, { native = true } = {}) {
  return (options || []).filter(option => option && typeof option.label === 'string').map(option => {
    const browser = option.id || '';
    const preview = !native && !!browser;
    return {
      id: `open-in:${browser || 'system'}`,
      label: option.label,
      browser,
      choice: true,
      disabled: preview,
      title: preview ? 'A chosen browser opens from the desktop app. This preview opens in this browser.' : '',
    };
  });
}

/**
 * The menu as shown. Choices sit under Open in… only while that list is open, and only when the link exists.
 * @param {any} item
 * @param {{ openIn?: boolean, native?: boolean, context?: boolean, options?: { id?: string, label?: string }[] }} [state]
 * @returns {{ id: string, label: string, text?: string, disabled?: boolean, opens?: boolean, choice?: boolean, browser?: string, title?: string }[]}
 */
export function menuActions(item, state = {}) {
  const openIn = !!state.openIn;
  const options = Array.isArray(state.options) ? state.options : [];
  const actions = rowMenu(item, state);
  if (!openIn) return actions;
  const at = actions.findIndex(action => action.id === 'open-in');
  if (at < 0 || actions[at].disabled) return actions;
  return [...actions.slice(0, at + 1), ...openInChoices(options, { native: state.native !== false }), ...actions.slice(at + 1)];
}

/** Width and height for `menuPosition`. A short window caps the height so the list can scroll. */
export function menuBox(rows, windowHeight) {
  const count = Math.max(1, Number(rows) || 1);
  const full = Math.max(168, 12 + count * 32);
  const room = Number(windowHeight);
  const limit = room > 16 ? Math.max(96, room - 16) : full;
  return { width: 220, height: Math.min(full, limit) };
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
