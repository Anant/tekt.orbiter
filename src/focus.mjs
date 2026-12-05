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
