/** What the saved-work list may add. A project made here is not a project on the
 *  service and cannot span tools, so the projects list never opens one. The
 *  dialog stays in the panel for when that changes. */

/** @param {string} view
 *  @param {string} [scope]
 *  @returns {{ type: 'chat', label: string, emptyLabel: string } | null} */
export function listAdd(view, scope = 'all') {
  if (view === 'projects' || scope === 'bot') return null;
  return { type: 'chat', label: 'Save chat', emptyLabel: 'Save your first chat' };
}

/** @param {string} view
 *  @param {boolean} narrowed
 *  @param {string} [scope] */
export function emptyDetail(view, narrowed, scope = 'all') {
  if (narrowed) return 'Try a different name or tool.';
  if (scope === 'bot') return 'Saved bots show up here.';
  if (view === 'projects') return 'Saved projects show up here.';
  return 'Save a conversation link to find it here later.';
}
