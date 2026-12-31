// The provider scanners against stand-in responses, including the shapes that broke a real import:
// an account whose first Claude organization answers 403, and a list endpoint that returns JSON
// without a list in it.
import { readSource } from '../_source.mjs';
import { SCANNERS } from '../../browser-extension/providers.js';

export const scanner = id => SCANNERS.find(entry => entry.id === id);
export const nothing = () => {};

/** Builds an `ask` over a routing table, mirroring what the background page does with statuses. */
export function asker(routes) {
  const seen = [];
  const ask = async (url, headers, posted) => {
    seen.push(url);
    // Longest prefix wins, so a specific list route beats the organizations route it sits under.
    const route = Object.keys(routes)
      .filter(key => url.startsWith(key))
      .sort((a, b) => b.length - a.length)[0];
    const answer = route ? routes[route] : { status: 404 };
    const { status = 200, body } = typeof answer === 'function' ? answer(url, headers, posted) : answer;
    if (status === 401 || status === 403) throw Error('signed out.');
    if (status < 200 || status >= 300) throw Error(`that request came back as ${status}.`);
    return body;
  };
  ask.seen = seen;
  return ask;
}

export const CHAT_ORG = '11111111-1111-1111-1111-111111111111';
export const API_ORG = '22222222-2222-2222-2222-222222222222';
/** The organizations call answers; only one of the two organizations will serve a chat list. */
export const twoOrganisations = {
  'https://claude.ai/api/organizations': {
    body: [
      { uuid: API_ORG, name: 'Console', capabilities: ['api'] },
      { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat', 'claude_pro'] },
    ],
  },
};

export const grokSession = JSON.parse(readSource(new URL('../fixtures/grok.session.json', import.meta.url)));
export const FIELD = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
export const SAME_SHAPE = 'eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee';

export const BOT = 'b0b0b0b0-b0b0-4b0b-8b0b-b0b0b0b0b0b0';
export const UNLISTED_BOT = 'a1a1a1a1-a1a1-4a1a-8a1a-a1a1a1a1a1a1';
export const LOOSE = '11111111-1111-4111-8111-111111111111';

export const GEMINI_SESSION = { at: 'session-token', bl: 'boq_test', sid: 'sid-value' };
export const GEMINI_PROMPT = 'DO NOT STORE THIS GEM INSTRUCTION';
export const GEMINI_CHAT = 'c_aaaabbbbccccdddd';
export const GEMINI_GEM = 'da23325c2fca';

export function geminiRoutes(byRpc) {
  return asker({
    'https://gemini.google.com/app': { body: GEMINI_SESSION },
    'https://gemini.google.com/_/BardChatUi/data/batchexecute': (url, headers, posted) => {
      const rpc = new URL(url).searchParams.get('rpcids');
      const answer = byRpc[rpc];
      if (!answer) return { status: 404 };
      return typeof answer === 'function' ? answer(url, headers, posted) : answer;
    },
  });
}

export function geminiBody(posted) {
  const params = new URLSearchParams(posted);
  const freq = JSON.parse(params.get('f.req'));
  const tuple = freq[0][0];
  return { at: params.get('at'), rpc: tuple[0], payload: JSON.parse(tuple[1]) };
}

export const COPILOT = 'https://copilot.microsoft.com/c/api/conversations';

export const GROK_USER = 'https://grok.com/rest/auth/get-user';
export const GROK_UID = 'user-abc-123';

export const COPILOT_AGENTS = 'https://copilot.microsoft.com/c/api/agents';
export const COPILOT_GPTS = 'https://copilot.microsoft.com/c/api/customgpts';

// orbit.js keeps the browser object it first saw, so every import below shares this one.
const browser = { runtime: {} };

/** The real import of one provider, over a browser whose worker and tabs answer separately. */
export async function importOne(provider, { worker, inTab, landing = {}, granted = () => true }) {
  const store = { token: 'paired', port: 41479 };
  const opened = [], removed = [], saved = [], sweeps = [], tabs = new Map();
  const answer = value => new Response(typeof value.body === 'string' ? value.body : JSON.stringify(value.body ?? {}), { status: value.status ?? 200 });
  const apps = Object.fromEntries(['claude', 'chatgpt', 'grok', 'gemini', 'copilot'].map(id => [id, id === provider]));
  const fetchFrom = site => async (url, init = {}) => {
    const href = String(url);
    if (href.includes('/health')) return answer({ body: { orbit: true } });
    if (href.includes('/apps')) return answer({ body: { apps } });
    if (href.startsWith('http://127.0.0.1')) {
      const { items, sweep } = JSON.parse(init.body ?? '{}');
      saved.push(...(items ?? []));
      if (sweep) sweeps.push(sweep);
      return answer({ body: { added: 1, skipped: 0, linked: 0, renamed: 0, removed: 0 } });
    }
    return answer(site(href));
  };
  const before = { chrome: globalThis.chrome, fetch: globalThis.fetch, setTimeout: globalThis.setTimeout };
  // A tab here is loaded at once, so the 400 ms between looks at it is not waited out.
  globalThis.setTimeout = (fn, ms, ...args) => before.setTimeout(fn, ms === 400 ? 0 : ms, ...args);
  globalThis.chrome = Object.assign(browser, {
    storage: { local: {
      get: async keys => Object.fromEntries([keys ?? Object.keys(store)].flat().map(key => [key, store[key]])),
      set: async data => { Object.assign(store, data); },
      remove: async key => { delete store[key]; },
    } },
    permissions: { contains: async ({ origins }) => origins.every(granted) },
    tabs: {
      query: async () => [],
      create: async ({ url }) => {
        const id = opened.push(url);
        tabs.set(id, landing[url] ?? url);
        return { id };
      },
      get: async id => ({ id, status: 'complete', url: tabs.get(id) }),
      remove: async id => { removed.push(id); },
    },
    scripting: {
      executeScript: async ({ target, args, func }) => {
        const host = new URL(tabs.get(target.tabId)).hostname;
        if (host === 'login.microsoftonline.com') throw Error('Cannot access contents of the page. Extension manifest must request permission to access the respective host.');
        const outer = globalThis.fetch;
        globalThis.fetch = fetchFrom(href => (new URL(href).hostname === host ? inTab(href) : { status: 599 }));
        try {
          return [{ result: await func(...args) }];
        } finally {
          globalThis.fetch = outer;
        }
      },
    },
  });
  globalThis.fetch = fetchFrom(worker);
  try {
    const { agreeToImport } = await import('../../browser-extension/background/disclosure.js');
    const { runImport } = await import('../../browser-extension/background/import.js');
    await agreeToImport();
    return { state: await runImport([provider]), opened, removed, saved, sweeps };
  } finally {
    Object.assign(globalThis, before);
  }
}
