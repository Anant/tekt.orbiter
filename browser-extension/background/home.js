// The new-tab companion has no pairing token of its own. It asks this add-on, which already has one.
import { api, findOrbit, readApps, searchChats, stored } from '../orbit.js';
import { HOME_MESSAGE, companionSender } from '../search-home.js';

async function answer(message) {
  if (message.op === 'stored') return { value: await stored(message.keys) };
  if (message.op === 'findOrbit') return { port: await findOrbit() };
  if (message.op === 'search') {
    const port = await findOrbit();
    const { token } = await stored('token');
    if (!port) throw Error("Orbiter isn't running. Open Orbiter to search your saved chats.");
    if (!token) throw Error('Pair this browser with Orbiter to search your saved chats.');
    return { found: await searchChats(port, token, message.query ?? {}) };
  }
  if (message.op === 'apps') {
    const port = await findOrbit();
    const { token } = await stored('token');
    if (!port || !token) throw Error('Pair this browser with Orbiter first.');
    return { apps: await readApps(port, token) };
  }
  throw Error(`Unknown home request ${message.op ?? ''}.`);
}

export function registerHome() {
  if (typeof api?.runtime?.onMessageExternal?.addListener !== 'function') return;
  api.runtime.onMessageExternal.addListener((message, sender, respond) => {
    if (message?.type !== HOME_MESSAGE) return false;
    if (!companionSender(sender)) {
      respond({ error: 'Only Orbiter Link New Tab may ask for the index.' });
      return false;
    }
    void answer(message).then(respond, error => respond({ error: error?.message || String(error) }));
    return true;
  });
}
