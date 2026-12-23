// A prompt typed in desktop Find. The desktop opens the chat with a one-time id in the link, which
// wakes this worker through tabs.onUpdated. A sleeping worker cannot poll for it, and the tab the
// person is looking at is then the only one that can be typed into.
import { api, findOrbit, linkUrl, stored } from '../orbit.js';
import { handoffId } from '../prime.js';
import { placeInTab } from './prime.js';

async function post(port, token, path, body) {
  return fetch(await linkUrl(port, path), {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(8000),
  });
}

/** The desktop's side of the handoff. A prompt that was already claimed, or expired, is null. */
export const desktop = {
  async claim(id) {
    const { token } = await stored(['token']);
    const port = token ? await findOrbit() : null;
    if (!port) return null;
    const response = await post(port, token, '/primes/claim', { id });
    if (!response.ok) return null;
    const { prime } = await response.json();
    return prime?.id === id ? { ...prime, port, token } : null;
  },
  async report({ id, port, token }, result) {
    await post(port, token, '/primes/result', { id, ok: result.ok === true, report: result.report });
  },
};

/** A tabs.onUpdated handler. One tab reports its link several times while it loads. */
export function handoffListener(browser, link = desktop) {
  const seen = new Set();
  return async (tabId, change, tab) => {
    const id = handoffId(change?.url ?? tab?.url);
    if (!id || seen.has(id)) return;
    seen.add(id);
    // The desktop waits for a result and says so when none comes, so a failure here is not silent.
    try {
      const prime = await link.claim(id);
      if (prime) await link.report(prime, await placeInTab(browser, tabId, prime));
    } catch { /* The desktop reports the missing answer. */ }
  };
}

export function registerHandoff() {
  api.tabs.onUpdated.addListener(handoffListener(api));
}
