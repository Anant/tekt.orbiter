/**
 * Ctrl/Cmd+Shift+Space is everything, +C is chats, +P is projects, +B is bots.
 * A chord that also holds Space is not a key the OS can register, so C, P, and B are the letter shortcuts.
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
  if (key === 'b') return 'bot';
  return null;
}

/** Ctrl/Cmd+K opens Find. Shift or Alt makes a different chord, so those stay available. */
export function findShortcut(event, dialogOpen = false) {
  if (dialogOpen || !event || event.altKey || event.shiftKey || event.repeat) return false;
  if (!(event.ctrlKey || event.metaKey)) return false;
  const key = typeof event.key === 'string' ? event.key.toLowerCase() : '';
  return key === 'k';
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

/** A held Escape repeats and would walk every level. One physical press is one step. */
export function dismissEscape(event) {
  return !!event && event.key === 'Escape' && !event.repeat && !event.isComposing && !event.altKey && !event.ctrlKey && !event.metaKey;
}

/**
 * One Escape used to dismiss the search and the pill together.
 * Each press steps back one level. Focus in the search field is not a level of its own:
 * clear the text, then hide the search, then hide the pill.
 * A dialog or an open project sits in front of the search, so it closes first.
 */
export function escapeDismiss(state) {
  if (state?.modal) return 'close-modal';
  if (state?.remove) return 'close-remove';
  if (state?.project) return 'close-project';
  if (state?.searchOpen && typeof state.query === 'string' && state.query !== '') return 'clear-search';
  if (state?.panelOpen) return 'hide-search';
  if (state?.pillVisible) return 'hide-pill';
  return 'none';
}

/** Hover does not bring a pill back while `hidden` is set. Keyboard focus still can. */
export function pillIsVisible(state) {
  if (!state || (state.hidden && !state.focused)) return false;
  if (state.panelOpen || state.held) return true;
  if (!state.native) return true;
  return !!(state.hovered || state.focused);
}

/** The screen after one Escape, including whether the pill stays up. */
export function escapeStep(state) {
  const current = {
    modal: !!state?.modal,
    remove: !!state?.remove,
    project: !!state?.project,
    searchOpen: !!state?.searchOpen,
    query: typeof state?.query === 'string' ? state.query : '',
    panelOpen: !!state?.panelOpen,
    held: !!state?.held,
    hidden: !!state?.hidden,
    native: !!state?.native,
    hovered: !!state?.hovered,
    focused: !!state?.focused,
  };
  const action = escapeDismiss({ ...current, pillVisible: pillIsVisible(current) });
  const next = { ...current };
  if (action === 'close-modal') next.modal = false;
  else if (action === 'close-remove') next.remove = false;
  else if (action === 'close-project') next.project = false;
  else if (action === 'clear-search') next.query = '';
  else if (action === 'hide-search') {
    next.panelOpen = false;
    next.searchOpen = false;
    next.held = true;
    next.hidden = false;
  } else if (action === 'hide-pill') {
    next.held = false;
    next.hidden = true;
    next.focused = false;
  }
  return { action, state: next };
}
