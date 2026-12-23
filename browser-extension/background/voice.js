import { api, linkUrl } from '../orbit.js';
import { onMessage } from './messages.js';

function official(raw) {
  const url = new URL(raw);
  return url.protocol === 'https:' && !url.username && !url.password && !url.port &&
    ['claude.ai', 'chatgpt.com', 'grok.com', 'gemini.google.com', 'copilot.microsoft.com',
      'copilot.com', 'm365.cloud.microsoft'].includes(url.hostname);
}

// Runs in the isolated world, top frame only. Never synthesize keys or click a button.
export function insertActive(url, text, deadline) {
  const field = document.activeElement;
  if (location.href !== url || document.hidden || Date.now() >= deadline || !field ||
      field.disabled || field.readOnly) return false;
  if (field.isContentEditable) return document.execCommand('insertText', false, text);
  if (!field.matches('textarea, input[type=text], input:not([type]), input[type=search]')) return false;
  field.setRangeText(text, field.selectionStart, field.selectionEnd, 'end');
  field.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: text }));
  return true;
}

export async function execute(browser, payload, pending, deadline) {
  const { kind, url, ids, ref_id } = payload;
  if (kind === 'insert_text') {
    const entry = pending.get(ref_id);
    pending.delete(ref_id);
    if (!entry) return false;
    let inserted = false;
    try {
      if (!official(entry.url)) return false;
      const [tab] = await browser.tabs.query({ active: true, lastFocusedWindow: true });
      if (tab?.id !== entry.id || tab.url !== entry.url || Date.now() >= deadline) return false;
      const [frame] = await browser.scripting.executeScript({
        target: { tabId: tab.id }, func: insertActive, args: [entry.url, entry.text, deadline],
      });
      inserted = frame?.result === true;
      return inserted;
    } finally {
      entry.finish(inserted);
    }
  }
  if (kind === 'show_results') {
    if (!Array.isArray(ids) || ids.length > 30 || !ids.every(id => typeof id === 'string' && id.length <= 128)) return false;
    await browser.tabs.create({ url: browser.runtime.getURL('voice.html') + '#' + encodeURIComponent(JSON.stringify(ids)) });
    return true;
  }
  if (!['open_item', 'focus_item'].includes(kind) || !official(url)) return false;
  if (kind === 'focus_item') {
    const tabs = await browser.tabs.query({});
    const tab = tabs.find(t => t.url === url);
    if (Date.now() >= deadline) return false;
    if (tab) {
      await browser.tabs.update(tab.id, { active: true });
      await browser.windows.update(tab.windowId, { focused: true });
      return true;
    }
    // Without the optional origin, an existing tab can have a redacted URL.
    const origins = [new URL(url).origin + '/*'];
    if (!await browser.permissions.contains({ origins }) || Date.now() >= deadline) return false;
  }
  await browser.tabs.create({ url });
  return true;
}

// v1 is a snapshot. A slow snapshot confers no ownership. Never retry a POST,
// including when its response was lost after the server committed the claim.
export async function poll(request, run, current = () => true) {
  const snapshot = await request('/commands');
  if (snapshot?.version !== 1 || snapshot.commands?.length !== 1 || !current()) return;
  const { version, command_id, session_id } = snapshot.commands[0];
  if (version !== 1 || !Number.isSafeInteger(command_id) || session_id !== command_id) return;
  const receipt = { version, command_id, session_id };
  const start = Date.now();
  const claim = await request('/commands/claim', receipt);
  if (!claim || claim.version !== 1 || claim.command_id !== command_id || claim.session_id !== session_id ||
      claim.submit !== false || !Number.isInteger(claim.expires_in_ms) || !current()) return;
  const deadline = start + claim.expires_in_ms;
  let ok = false;
  try {
    if (Date.now() < deadline) ok = await run(claim.payload, deadline);
  } finally {
    await request('/commands/result', { ...receipt, ok });
  }
}

const utf8 = new TextEncoder();

function unverified() {
  return Object.assign(Error('Unverified voice service'), { status: 403 });
}

// POST carries Origin even where Firefox omits it on host-permitted GETs.
export async function pairVoice(port, send = fetch) {
  const response = await send(await linkUrl(port, '/pair?voice=1'), {
    method: 'POST', redirect: 'error', cache: 'no-store', signal: AbortSignal.timeout(30000),
  });
  if (!response.ok) throw unverified();
  const { version, voice_token, response_key, token } = await response.json();
  if (version !== 1 || typeof voice_token !== 'string' || !voice_token || !token ||
      !/^[a-f0-9]{64}$/.test(response_key)) throw unverified();
  return { token, grant: { port, bearer: voice_token, responseKey: response_key } };
}

export function client({ port, bearer, responseKey }, send = fetch) {
  return async (path, body) => {
    if (!responseKey) throw unverified();
    const nonce = crypto.randomUUID();
    const response = await send(await linkUrl(port, '/voice' + path), {
      method: 'POST', redirect: 'error', cache: 'no-store',
      headers: { Authorization: 'Bearer ' + bearer, 'Content-Type': 'application/json', 'X-Orbiter-Nonce': nonce },
      body: JSON.stringify(body), signal: AbortSignal.timeout(2500),
    });
    if (response.status === 410) return null;
    if (!response.ok) throw Object.assign(Error('Voice request failed'), { status: response.status });

    // A replacement listener can echo Authorization. It never receives the
    // independent response key, and a captured response has a different nonce.
    const proof = response.headers.get('X-Orbiter-Proof');
    if (!/^[A-Za-z0-9+/]{43}=$/.test(proof)) throw unverified();
    const signature = Uint8Array.from(atob(proof), c => c.charCodeAt(0));
    const key = await crypto.subtle.importKey('raw', utf8.encode(responseKey),
      { name: 'HMAC', hash: 'SHA-256' }, false, ['verify']);
    const raw = await response.text();
    const message = utf8.encode('/voice' + path + '\n' + nonce + '\n' + raw);
    if (!await crypto.subtle.verify('HMAC', key, signature, message)) throw unverified();
    return JSON.parse(raw);
  };
}

// A 202 only queues the reference. Resolve the popup request from the actual
// top-frame insertion, or fail without clearing the draft on expiry or error.
export async function requestInsertion(pending, tab, text, request) {
  const ref_id = crypto.getRandomValues(new Uint32Array(1))[0];
  if (pending.has(ref_id)) return false;
  let timer;
  const inserted = new Promise(finish => {
    pending.set(ref_id, { id: tab.id, url: tab.url, text, finish });
    timer = setTimeout(() => finish(false), 10000);
  });
  try {
    const queued = await request('/intent', { version: 1, command: { kind: 'insert_text', ref_id } });
    return queued ? await inserted : false;
  } finally {
    clearTimeout(timer);
    pending.delete(ref_id);
  }
}

export function trustedPopup(runtime, sender) {
  return sender?.id === runtime.id
    && ['popup.html', 'panel.html'].some(page => sender.url === runtime.getURL(page));
}

export function registerVoice() {
  const pending = new Map();
  let active;
  let timer;

  // Resume from the session grant on every worker wake. No persistent command
  // queue or keepalive. A sleeping worker leaves safe launches to the desktop.
  async function tick(grant) {
    if (!grant || grant !== active) return;
    let delay = 300;
    try {
      await poll(client(grant), (payload, deadline) => execute(api, payload, pending, deadline),
        () => grant === active);
    } catch (error) {
      if (grant !== active) return;
      if ([401, 403].includes(error.status)) {
        active = null;
        await api.storage.session.remove('voice');
        return;
      }
      delay = 3000;
    }
    if (active === grant) timer = setTimeout(() => tick(grant), delay);
  }

  const ready = api.storage.session.get('voice').then(({ voice }) => {
    active = voice;
    void tick(active);
  });

  async function handle({ port, text, type }) {
    await ready;
    if (!Number.isInteger(port) || port < 41479 || port > 41483) return false;
    if (type === 'voice-pair') {
      const { token, grant } = await pairVoice(port);
      clearTimeout(timer);
      for (const entry of pending.values()) entry.finish(false);
      pending.clear();
      active = grant;
      await api.storage.local.set({ token, port });
      await api.storage.session.set({ voice: active });
      void tick(active);
      return true;
    }
    if (active?.port !== port || typeof text !== 'string' || !text.trim() || text.length > 4000) return false;
    const grant = active;
    const [tab] = await api.tabs.query({ active: true, lastFocusedWindow: true });
    if (active !== grant || !tab?.url || !official(tab.url)) return false;
    return requestInsertion(pending, tab, text, client(grant));
  }

  for (const type of ['voice-pair', 'voice-insert']) {
    onMessage(type, (message, sender, respond) => {
      if (!trustedPopup(api.runtime, sender)) return false;
      handle(message).then(respond, () => respond(false));
      return true;
    });
  }
}
