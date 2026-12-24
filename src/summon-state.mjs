/**
 * Find on All is the only screen a second summon hides. The window does not
 * blur when the panel changes, so Rust cannot see Projects, Settings, New chat,
 * an open project, or a Chats / Projects / Bots scope unless the webview says so.
 * `drawer` is a voice drawer the summon would close; one that Drive is using stays, so it does not count.
 * @param {{ expanded?: boolean, view?: string, scope?: string, project?: unknown, drawer?: boolean }} [screen]
 */
export function allSearchOpen(screen) {
  const { expanded, view, scope, project, drawer } = screen ?? {};
  return !!(expanded && view === 'find' && scope === 'all' && !project && !drawer);
}
