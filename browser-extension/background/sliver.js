// The worker's half of the edge handle on chat sites (#368). It puts sliver.js on the sites the person
// allowed, opens the panel for it, and tells the desktop which tab has a handle so that the desktop's own
// stands down.
//
// The handle is off until it is turned on in Settings. It is only ever on sites Link was already
// allowed to see: turning it on adds no permission.
import { SCAN_ORIGINS } from '../providers.js';
import { api, linkUrl, stored } from '../orbit.js';
import { onMessage } from './messages.js';
import { openPanel } from './surface.js';

export const SLIVER_KEY = 'edgeSliver';
/** Where the handle stands on one site: `{ side, y, hidden }`. A key for each, so that two tabs cannot
 *  write over each other's. */
export const SITE_PREFIX = 'sliver:';
const SCRIPT = 'orbiter-sliver';
const QUICK = { width: 400, height: 620 };
const TELL_MS = 1000;

/** A bot socket is not a page. */
export const SLIVER_SITES = SCAN_ORIGINS.filter(origin => origin.startsWith('https://'));

export async function allowedSites(browser = api) {
  const held = await Promise.all(SLIVER_SITES.map(origin => browser.permissions.contains({ origins: [origin] })));
  return SLIVER_SITES.filter((_, at) => held[at]);
}

/** Registers the handle for new pages, and puts it on the ones already open. Returns the sites it is on. */
export async function applySliver(browser = api) {
  const on = (await browser.storage.local.get(SLIVER_KEY))[SLIVER_KEY] === true;
  const matches = on ? await allowedSites(browser) : [];
  const [held] = await browser.scripting.getRegisteredContentScripts({ ids: [SCRIPT] });
  if (!matches.length) {
    // sliver.js hears the setting itself, and leaves an open page without a reload.
    if (held) await browser.scripting.unregisterContentScripts({ ids: [SCRIPT] });
    return matches;
  }
  const script = { id: SCRIPT, js: ['sliver.js'], matches, runAt: 'document_idle' };
  if (held) await browser.scripting.updateContentScripts([script]);
  else await browser.scripting.registerContentScripts([script]);
  const tabs = await browser.tabs.query({ url: matches, discarded: false });
  // An error page or one still loading refuses. It gets the registered script when it loads.
  await Promise.allSettled(tabs.map(tab => browser.scripting.executeScript({ target: { tabId: tab.id }, files: ['sliver.js'] })));
  return matches;
}

/** The panel answers this itself, from panel.js. With no panel there is nobody to answer. */
export async function panelIsOpen(windowId, browser = api) {
  try {
    return await browser.runtime.sendMessage({ type: 'panel-here', windowId }) === true;
  } catch {
    return false;
  }
}

/** Call this in the turn the message arrived in: the click it came from is only good for that long.
 *  Firefox does not carry one across a message, and gets the quick panel in a window of its own. */
export async function openFromSliver(windowId, browser = api) {
  try {
    await openPanel(windowId, browser);
    return 'panel';
  } catch (failure) {
    console.warn(`Orbiter Link: the side panel would not open from the edge handle, so the quick panel did. ${failure?.message ?? failure}`);
    await browser.windows.create({ url: browser.runtime.getURL('popup.html'), type: 'popup', ...QUICK });
    return 'popup';
  }
}

/** The tab's number and whether its handle is up. Not the site, and nothing from the page. */
export async function tellDesktop(tab, up) {
  const { port, token } = await stored(['port', 'token']);
  if (!port || !token) return;
  try {
    await fetch(await linkUrl(port, '/handle'), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
      body: JSON.stringify({ tab, up }),
      signal: AbortSignal.timeout(TELL_MS),
    });
  } catch { /* Orbiter is not running, and then it has no handle of its own either. */ }
}

export function registerSliver(browser = api) {
  const inTurn = work => {
    let last = Promise.resolve();
    return (...args) => { last = last.then(() => work(...args)); return last; };
  };
  // In the order the pages said it: an `up` that overtook the `down` before it would be undone.
  const tell = inTurn(tellDesktop);
  const apply = inTurn(() => applySliver(browser).catch(failure => {
    console.warn(`Orbiter Link: could not put the edge handle on your chat sites. ${failure?.message ?? failure}`);
  }));
  onMessage('sliver-open', (_message, sender) => {
    if (sender.tab) void openFromSliver(sender.tab.windowId, browser);
  });
  onMessage('sliver-up', (message, sender, respond) => {
    if (!sender.tab) return false;
    void tell(sender.tab.id, message.up === true);
    void panelIsOpen(sender.tab.windowId, browser).then(panel => respond({ panel }));
    return true;
  });
  onMessage('sliver-panel', async message => {
    const tabs = await browser.tabs.query({ windowId: message.windowId, url: SLIVER_SITES });
    await Promise.allSettled(tabs.map(tab => browser.tabs.sendMessage(tab.id, { type: 'sliver-panel' })));
  });
  // Registered scripts outlive a restart but not an update.
  browser.runtime.onInstalled.addListener(() => { void apply(); });
  browser.runtime.onStartup.addListener(() => { void apply(); });
  browser.permissions.onAdded?.addListener(() => { void apply(); });
  browser.permissions.onRemoved?.addListener(() => { void apply(); });
  browser.storage.onChanged.addListener((changes, area) => {
    if (area === 'local' && changes[SLIVER_KEY]) void apply();
  });
}
