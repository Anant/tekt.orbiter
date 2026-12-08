/** Preference groups. The headings and the enabled rule live here so a test can hold them
 *  without rendering the panel. Sync is never enabled: the control is visible and inert. */

export const groups = [
  {
    id: 'connect-link',
    title: 'Connect Link',
    controls: [
      { id: 'install-link', label: 'Install Orbiter Link' },
      { id: 'pair', label: 'Pair a browser' },
      { id: 'forget-pairing', label: 'Forget pairing' },
    ],
  },
  {
    id: 'mcp',
    title: 'MCP',
    controls: [
      { id: 'connect-claude', label: 'Connect with Claude' },
      { id: 'copy-connection', label: 'Copy connection JSON' },
      { id: 'copy-url', label: 'Copy MCP URL' },
    ],
  },
  {
    id: 'save',
    title: 'Save',
    controls: [
      { id: 'backup', label: 'Backup' },
      { id: 'sync', label: 'Sync', note: 'Coming soon' },
      { id: 'restore', label: 'Restore' },
    ],
  },
];

export function controlEnabled(id, state = {}) {
  const native = !!state.native;
  const service = !!state.service;
  switch (id) {
    case 'install-link':
    case 'pair':
    case 'copy-connection':
    case 'copy-url':
      return native && service;
    case 'forget-pairing':
      // A copied MCP connection holds the same token and is not a paired browser. Forgetting
      // replaces the token, so the control is available whenever the service is up.
      return native && service;
    case 'connect-claude':
      return native;
    case 'backup':
      return true;
    case 'restore':
      return !!state.ready;
    case 'sync':
      return false;
    default:
      return false;
  }
}

const LOOPBACK_MCP = /^http:\/\/127\.0\.0\.1:\d+\/mcp$/;

/** Which string a copy button may put on the clipboard. The URL never carries the token.
 *  The connection JSON does, and only that action may. */
export function copiedValue(link, action) {
  if (!link || typeof link.url !== 'string' || typeof link.connection !== 'string') return null;
  if (!LOOPBACK_MCP.test(link.url)) return null;
  let parsed;
  try { parsed = JSON.parse(link.connection); }
  catch { return null; }
  const entry = parsed?.mcpServers?.Orbiter;
  if (!entry || entry.url !== link.url) return null;
  const header = entry.headers?.Authorization;
  if (typeof header !== 'string' || !/^Bearer [0-9a-fA-F]{64}$/.test(header)) return null;
  const token = header.slice('Bearer '.length);
  if (link.url.includes(token)) return null;
  if (link.connection.split(token).length !== 2) return null;
  if (action === 'copy-url') return link.url;
  if (action === 'copy-connection') return link.connection;
  return null;
}

export async function writeClipboard(text) {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return;
    }
  } catch { /* A webview often rejects the async clipboard. The selection below is the one that works. */ }
  const area = document.createElement('textarea');
  area.value = text;
  area.setAttribute('readonly', '');
  area.style.position = 'fixed';
  area.style.left = '-9999px';
  document.body.appendChild(area);
  area.select();
  const ok = document.execCommand('copy');
  area.remove();
  if (!ok) throw Error('the clipboard refused it');
}
