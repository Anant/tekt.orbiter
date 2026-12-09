/**
 * Ctrl/Cmd+Shift+Space is everything, +C is chats, +P is projects.
 * A chord that also holds Space is not a key the OS can register, so C and P are the letter shortcuts.
 * Alt is left alone so this does not take another app's chord.
 */
export function searchScopeShortcut(event, dialogOpen = false) {
  if (dialogOpen || !event || event.altKey || event.repeat) return null;
  if (!(event.ctrlKey || event.metaKey) || !event.shiftKey) return null;
  if (event.code === 'Space') return 'all';
  // `key` is the character the layout produces. `code` is the physical key, so a
  // Dvorak C is KeyI and must still open Chats.
  const key = typeof event.key === 'string' ? event.key.toLowerCase() : '';
  if (key === 'c') return 'chat';
  if (key === 'p') return 'project';
  return null;
}

/** Find and Projects are opened in order to type. Focus only when that box is actually on screen. */
export function filterWantsFocus({ expanded, view, projectOpen, dialogOpen }) {
  return !!expanded && !projectOpen && !dialogOpen && (view === 'find' || view === 'projects');
}

/** Puts the caret in the filter and selects an existing query so the next key replaces it. */
export function focusFilter(input) {
  if (!input || typeof input.focus !== 'function') return;
  input.focus({ preventScroll: true });
  const value = typeof input.value === 'string' ? input.value : '';
  if (value && typeof input.setSelectionRange === 'function') input.setSelectionRange(0, value.length);
}
