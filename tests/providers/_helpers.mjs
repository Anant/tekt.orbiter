// The provider scanners against stand-in responses, including the shapes that broke a real import:
// an account whose first Claude organization answers 403, and a list endpoint that returns JSON
// without a list in it.
import { readFileSync } from 'node:fs';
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

export const grokSession = JSON.parse(readFileSync(new URL('../fixtures/grok.session.json', import.meta.url), 'utf8'));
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
