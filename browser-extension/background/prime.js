// Open a provider tab in the background and, when the setting allows, type into its composer.
// The prompt is not stored. A failure report does not repeat it.
import { api } from '../orbit.js';
import { decidePrime, landedOn, primeComposer, sameConversation } from '../prime.js';
import { onMessage } from './messages.js';

const FAILED = 'Orbiter Link could not place that prompt. Nothing was sent.';

function quiet(report) {
  return { ok: false, code: 'failed', submitted: false, open: false, report: report || FAILED };
}

async function whenLoaded(browser, tabId) {
  for (let attempt = 0; attempt < 20; attempt += 1) {
    const tab = await browser.tabs.get(tabId).catch(() => null);
    if (!tab) return null;
    if (tab.status === 'complete' || tab.status == null) return tab;
    await new Promise(resolve => setTimeout(resolve, 200));
  }
  return browser.tabs.get(tabId).catch(() => null);
}

async function openInactive(browser, url) {
  const created = await browser.tabs.create({ url, active: false });
  if (typeof created?.id !== 'number') return null;
  return whenLoaded(browser, created.id);
}

async function existingTab(browser, url) {
  let parsed;
  try { parsed = new URL(url); } catch { return null; }
  const path = parsed.pathname.replace(/\/$/, '');
  const pattern = `${parsed.origin}${path}*`;
  let open = [];
  try {
    open = await browser.tabs.query({ url: pattern });
  } catch {
    return null;
  }
  return open.find(tab => typeof tab.id === 'number' && !tab.discarded && sameConversation(tab.url, url)) ?? null;
}

async function typeInTab(browser, tabId, selector, text) {
  // primeComposer is the function Chrome runs. Isolated-world pages reject dynamic code.
  const [injected] = await browser.scripting.executeScript({
    target: { tabId },
    args: [{ selector, text, waitMs: 8000 }],
    func: primeComposer,
  });
  return injected?.result ?? {
    ok: false,
    code: 'missing',
    submitted: false,
    report: 'The composer was not found, so nothing was typed. Paste the prompt and press Enter yourself. Nothing was sent.',
  };
}

function withBackground(report, created) {
  const text = report || 'Nothing was sent.';
  if (!created || text.includes('background')) return text;
  return `${text} The tab was left in the background.`;
}

/**
 * @param {{ tabs: { create: Function, query: Function, get: Function }, scripting?: { executeScript: Function } }} browser
 * @param {{ url?: string, provider?: string, prompt?: string, insertEnabled?: boolean, settingsKnown?: boolean }} request
 */
export async function placePrime(browser, request = {}) {
  const decision = decidePrime({
    provider: request.provider,
    url: request.url,
    prompt: request.prompt,
    insertEnabled: request.insertEnabled === true,
    surface: 'extension',
    settingsKnown: request.settingsKnown !== false,
  });
  if (!decision.open) return { ...decision, ok: false };
  if (decision.mode !== 'insert') {
    try {
      const tab = await openInactive(browser, decision.url);
      if (!tab) return quiet(FAILED);
    } catch {
      return quiet(FAILED);
    }
    return { ...decision, ok: decision.mode === 'prefill', report: withBackground(decision.report, true) };
  }
  let tab = null;
  let created = false;
  try {
    tab = await existingTab(browser, decision.url);
    if (!tab) {
      tab = await openInactive(browser, decision.url);
      created = true;
    }
  } catch {
    return quiet(FAILED);
  }
  if (!tab || typeof tab.id !== 'number') return quiet(FAILED);
  if (typeof browser.scripting?.executeScript !== 'function') {
    return {
      ...decision,
      ok: false,
      code: 'blocked',
      submitted: false,
      report: withBackground('Orbiter Link cannot type into that page yet. Allow access to the site, then try again. Nothing was sent.', created),
    };
  }
  let typed;
  try {
    typed = await typeInTab(browser, tab.id, decision.selector, String(request.prompt ?? '').trim());
  } catch {
    return {
      ...decision,
      ok: false,
      code: 'blocked',
      submitted: false,
      report: withBackground('Orbiter Link could not type into that page. Nothing was sent.', created),
    };
  }
  return {
    ...decision,
    ok: typed?.ok === true,
    code: typed?.code || 'failed',
    submitted: false,
    report: withBackground(typed?.report || FAILED, created),
  };
}

/**
 * Type a prompt the desktop handed over into the tab the desktop opened. That setting was on when
 * the desktop queued it. The tab stays where it is: the person opened it and is looking at it.
 * @param {{ tabs: { get: Function }, scripting?: { executeScript: Function } }} browser
 * @param {number} tabId
 * @param {{ provider?: string, url?: string, prompt?: string }} request
 */
export async function placeInTab(browser, tabId, { provider, url, prompt } = {}) {
  const decision = decidePrime({ provider, url, prompt, insertEnabled: true, surface: 'extension' });
  if (decision.mode !== 'insert') return quiet(FAILED);
  const tab = await whenLoaded(browser, tabId);
  if (!tab) return quiet('That tab closed before the prompt was placed. Nothing was sent.');
  if (!landedOn(tab.url, url)) {
    return quiet('The browser went to a different page than that chat, so nothing was typed. Sign in if it asks, then paste the prompt. Nothing was sent.');
  }
  try {
    const typed = await typeInTab(browser, tabId, decision.selector, String(prompt).trim());
    return { ok: typed.ok === true, code: typed.code || 'failed', submitted: false, report: typed.report || FAILED };
  } catch {
    return quiet('Orbiter Link could not type into that page. Nothing was sent.');
  }
}

export function registerPrime() {
  onMessage('prime', (message, _sender, respond) => {
    void placePrime(api, message).then(respond, () => respond(quiet(FAILED)));
    return true;
  });
}
