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

/** Keep the menu inside the window. A click at the right or bottom edge must not hang off it. */
export function menuPosition(x, y, width, height, menuWidth = 180, menuHeight = 168) {
  const maxX = Math.max(8, width - menuWidth - 8);
  const maxY = Math.max(8, height - menuHeight - 8);
  return {
    x: Math.round(Math.min(Math.max(Number(x) || 0, 8), maxX)),
    y: Math.round(Math.min(Math.max(Number(y) || 0, 8), maxY)),
  };
}
