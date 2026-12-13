// Open a provider tab in the background and, when the setting allows, type into its composer.
// The prompt is not stored. A failure report does not repeat it.
import { api } from '../orbit.js';
import { decidePrime, primeComposer, sameConversation } from '../prime.js';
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
  // The same function the tests call. executeScript cannot see this module's
  // other bindings, so the function source is what runs in the tab.
  const source = primeComposer.toString();
  const [injected] = await browser.scripting.executeScript({
    target: { tabId },
    args: [source, selector, text],
    func: async (body, chosen, value) => {
      const fn = new Function(`return (${body})`)();
      return fn(document, {
        selector: chosen,
        text: value,
        waitMs: 8000,
        now: () => Date.now(),
        sleep: ms => new Promise(resolve => setTimeout(resolve, ms)),
      });
    },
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

export function registerPrime() {
  onMessage('prime', (message, _sender, respond) => {
    void placePrime(api, message).then(respond, () => respond(quiet(FAILED)));
    return true;
  });
}
