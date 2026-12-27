// How a scan reaches a provider. The first attempt fetches from this worker, which carries the
// host permission's cookies. The fallback runs the same request inside a tab on the provider,
// same-origin with the signed-in session. Both transports share the Claude organization cookie
// hooks, because a list retry switches org and then reads again through whichever attempt is live.
import { api } from '../orbit.js';
import { GROK_ROSTER_HELLO, grokRosterStep, isClaudeOrgId, signInError } from '../providers.js';

const REQUEST_MS = 20000;
const TAB_READY_MS = 20000;

function parse(text) {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

/**
 * The sidebar's bot roster. The service worker holds the grok.com cookies once that host
 * permission is granted. Frames are the page's hello, then `bot.roster`.
 */
function readGrokRoster(url) {
  const timeoutMs = 15000;
  return new Promise((resolve, reject) => {
    let socket;
    let sent = false;
    let settled = false;
    const finish = (error, data) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try { socket?.close(); } catch { /* The socket may already be closed. */ }
      if (error) reject(error);
      else resolve({ status: 200, data });
    };
    const noResponseError = message => Object.assign(Error(message), { noResponse: true });
    const timer = setTimeout(() => finish(noResponseError('grok.com did not answer the bot list.')), timeoutMs);
    try {
      socket = new WebSocket(url);
    } catch (failure) {
      const error = failure instanceof Error ? failure : Error('Open grok.com, sign in, and try again.');
      error.noResponse = true;
      finish(error);
      return;
    }
    socket.onopen = () => {
      socket.send(JSON.stringify(GROK_ROSTER_HELLO));
    };
    socket.onmessage = event => {
      if (typeof event.data !== 'string') return;
      let frame;
      try { frame = JSON.parse(event.data); } catch { return; }
      const step = grokRosterStep(frame, sent);
      sent = step.sent;
      if (step.send) socket.send(JSON.stringify(step.send));
      if (step.error) finish(Object.assign(Error(step.error), { noResponse: false }));
      else if (step.done) finish(null, step.done);
    };
    socket.onerror = () => finish(noResponseError('Open grok.com, sign in, and try again.'));
    socket.onclose = () => { if (!settled) finish(noResponseError('Open grok.com, sign in, and try again.')); };
  });
}

/** A request from this page: the extension's own origin, with the granted host permission's cookies. */
export async function direct(url, headers, body) {
  if (url.startsWith('wss://')) return readGrokRoster(url);
  const response = await fetch(url, {
    method: body ? 'POST' : 'GET',
    credentials: 'include',
    headers: { Accept: body ? '*/*' : 'application/json', ...headers },
    body: body || undefined,
    signal: AbortSignal.timeout(REQUEST_MS),
  });
  const text = await response.text();
  return { status: response.status, url: response.url, data: parse(text), text };
}

/**
 * claude.ai answers chat and project lists for the organization in `lastActiveOrg`.
 * A second organization, including a team one the account can open, otherwise 403s while the
 * active one reads to the end. The cookie is set from a claude.ai page — the extension fetch
 * cannot write it — and put back when the Claude lists are done. The value is an organization
 * uuid and nothing else, so it cannot become a second cookie attribute.
 */
let claudeOrgRestore;

async function writeClaudeOrg(uuid) {
  if (uuid !== '' && !isClaudeOrgId(uuid)) return null;
  const tab = await providerTab({ origin: 'https://claude.ai/*', home: 'https://claude.ai/new' });
  if (!tab) return null;
  try {
    const [injected] = await api.scripting.executeScript({
      target: { tabId: tab.id },
      args: [uuid],
      func: id => {
        const read = () => {
          const match = document.cookie.match(/(?:^|;\s*)lastActiveOrg=([^;]*)/);
          if (!match) return '';
          try {
            return decodeURIComponent(match[1]);
          } catch {
            return match[1];
          }
        };
        const previous = read();
        // Host-only. A domain cookie written beside it would still be there after the value
        // is put back, and the browser can send both.
        const row = id
          ? `lastActiveOrg=${encodeURIComponent(id)}; path=/; max-age=31536000; Secure; SameSite=Lax`
          : 'lastActiveOrg=; path=/; max-age=0';
        if (id && !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id)) {
          return { previous, now: previous };
        }
        document.cookie = row;
        return { previous, now: read() };
      },
    });
    return injected?.result ?? null;
  } catch {
    return null;
  } finally {
    if (tab.opened) await api.tabs.remove(tab.id).catch(() => {});
  }
}

async function activateClaudeOrg(uuid) {
  if (!isClaudeOrgId(uuid)) return false;
  const result = await writeClaudeOrg(uuid);
  if (!result || result.now !== uuid) return false;
  if (claudeOrgRestore === undefined) claudeOrgRestore = result.previous;
  return true;
}

async function finishClaudeOrg() {
  if (claudeOrgRestore === undefined) return;
  const previous = claudeOrgRestore;
  if (previous !== '' && !isClaudeOrgId(previous)) {
    claudeOrgRestore = undefined;
    return;
  }
  const result = await writeClaudeOrg(previous);
  const restored = previous === '' ? result?.now === '' : result?.now === previous;
  // Keep the saved value when the write does not stick, so the next Claude list can try again.
  if (restored) claudeOrgRestore = undefined;
}

direct.activateOrg = activateClaudeOrg;
direct.finishOrg = finishClaudeOrg;

/**
 * Runs `spec` in the tab. A tab opened on a granted site that this extension may no longer read was
 * redirected off it, and a signed-out site is what does that (login.microsoftonline.com).
 */
async function inject(spec) {
  try {
    return await api.scripting.executeScript(spec);
  } catch (failure) {
    if (!/cannot access|missing host permission/i.test(failure?.message ?? '')) throw failure;
    throw signInError('that tab left the site for a page Orbiter Link cannot read. Open the site, sign in, and try again.');
  }
}

/** The same request, run inside a tab on the provider, so it is same-origin with the live session. */
export function inPage(tabId) {
  const request = async (url, headers, body) => {
    if (url.startsWith('wss://')) {
      const results = await api.scripting.executeScript({
        target: { tabId },
        args: [url],
        // Isolated world (no world: MAIN, which Firefox MV3 does not support).
        // Prefer Firefox's content.WebSocket when available so the page's cookie jar is used.
        func: async target => {
          const timeoutMs = 15000;
          const Socket = typeof content !== 'undefined' && typeof content.WebSocket === 'function'
            ? content.WebSocket
            : WebSocket;
          const step = (frame, sent) => {
            if (!frame || typeof frame !== 'object') return { send: null, done: null, sent, error: null };
            if (frame.method === 'ping') {
              const ts = typeof frame.ts_ms === 'number' ? frame.ts_ms : Date.now();
              return { send: { method: 'pong', ts_ms: ts }, done: null, sent, error: null };
            }
            if (Object.prototype.hasOwnProperty.call(frame, 'connection_id') && !sent) {
              return {
                send: { jsonrpc: '2.0', id: '1', method: 'bot.roster', params: {} },
                done: null,
                sent: true,
                error: null,
              };
            }
            if (String(frame.id ?? '') === '1' && ('result' in frame || 'error' in frame)) {
              if (frame.error) return { send: null, done: null, sent, error: 'grok.com refused the bot list.' };
              return { send: null, done: frame.result, sent, error: null };
            }
            return { send: null, done: null, sent, error: null };
          };
          return await new Promise(resolve => {
            let socket;
            let sent = false;
            let settled = false;
            const finish = (error, data, refused = false) => {
              if (settled) return;
              settled = true;
              clearTimeout(timer);
              try { socket?.close(); } catch { /* already closed */ }
              if (error) resolve({ status: 0, failure: String(error?.message ?? error), refused });
              else resolve({ status: 200, data });
            };
            const timer = setTimeout(() => finish(Error('grok.com did not answer the bot list.')), timeoutMs);
            try {
              socket = new Socket(target);
            } catch (failure) {
              finish(failure instanceof Error ? failure : Error('Open grok.com, sign in, and try again.'));
              return;
            }
            socket.onopen = () => {
              socket.send(JSON.stringify({ protocol_version: '1.0.0', kind: 'bot_client' }));
            };
            socket.onmessage = event => {
              if (typeof event.data !== 'string') return;
              let frame;
              try { frame = JSON.parse(event.data); } catch { return; }
              const next = step(frame, sent);
              sent = next.sent;
              if (next.send) socket.send(JSON.stringify(next.send));
              if (next.error) finish(Error(next.error), null, true);
              else if (next.done) finish(null, next.done);
            };
            socket.onerror = () => finish(Error('Open grok.com, sign in, and try again.'));
            socket.onclose = () => { if (!settled) finish(Error('Open grok.com, sign in, and try again.')); };
          });
        },
      });
      const injected = Array.isArray(results) ? results[0] : null;
      const result = injected?.result;
      if (!result || result.status === 0) {
        const error = Error(result?.failure || 'Open grok.com, sign in, and try again.');
        error.noResponse = !result?.refused;
        throw error;
      }
      return result;
    }
    const results = await inject({
      target: { tabId },
      args: [url, headers ?? {}, body ?? null],
      // Isolated world (no world: MAIN). On Firefox, content.fetch sends the page's
      // same-origin cookies and Total Cookie Protection jar; Chrome uses fetch directly.
      func: async (target, extra, posted) => {
        const init = {
          method: posted ? 'POST' : 'GET',
          credentials: 'include',
          headers: { Accept: posted ? '*/*' : 'application/json', ...extra },
          body: posted || undefined,
        };
        const run = async fn => {
          const response = await fn(target, init);
          return { status: response.status, url: response.url, text: await response.text() };
        };
        try {
          if (typeof content !== 'undefined' && typeof content.fetch === 'function') {
            try {
              return await run(content.fetch.bind(content));
            } catch {
              // Fall back to the isolated-world fetch if content.fetch rejects.
            }
          }
          return await run(fetch);
        } catch (failure) {
          return { status: 0, text: '', failure: String(failure?.message ?? failure) };
        }
      },
    });
    const injected = Array.isArray(results) ? results[0] : null;
    const result = injected?.result;
    if (!result || result.status === 0) {
      throw Error(result?.failure || 'that page could not be reached.');
    }
    return { status: result.status, url: result.url, data: parse(result.text), text: result.text };
  };
  request.activateOrg = activateClaudeOrg;
  request.finishOrg = finishClaudeOrg;
  return request;
}

function sleep(ms) {
  return new Promise(resolve => setTimeout(resolve, ms));
}

/**
 * A tab already on the provider, or a background one opened for the attempt and closed after. `url`
 * is where it ended up, which a redirect can make another host. It is undefined on a host this
 * extension may not read.
 */
export async function providerTab(scanner) {
  let open = [];
  try {
    open = await api.tabs.query({ url: scanner.origin });
  } catch {
    open = [];
  }
  const usable = open.find(tab => typeof tab.id === 'number' && !tab.discarded);
  if (usable) return { id: usable.id, url: usable.url, opened: false };
  if (!scanner.home) return null;
  let created;
  try {
    created = await api.tabs.create({ url: scanner.home, active: false });
  } catch {
    return null;
  }
  if (typeof created?.id !== 'number') return null;
  let url;
  for (let waited = 0; waited < TAB_READY_MS; waited += 400) {
    await sleep(400);
    const tab = await api.tabs.get(created.id).catch(() => null);
    if (!tab) return null;
    url = tab.url;
    if (tab.status === 'complete') break;
  }
  return { id: created.id, url, opened: true };
}
