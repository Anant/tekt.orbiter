/**
 * Find on All is the only screen a second summon hides. The window does not
 * blur when the panel changes, so Rust cannot see Projects, Settings, New chat,
 * an open project, or a Chats / Projects / Bots scope unless the webview says so.
 * @param {{ expanded?: boolean, view?: string, scope?: string, project?: unknown }} [screen]
 */
export function allSearchOpen(screen) {
  const { expanded, view, scope, project } = screen ?? {};
  return !!(expanded && view === 'find' && scope === 'all' && !project);
}
