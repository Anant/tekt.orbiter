// The edge handle's part of Settings, in the panel and in the popup (#368).
import { SITE_PREFIX, SLIVER_KEY, SLIVER_SITES, allowedSites } from './background/sliver.js';

export async function hiddenSites(browser) {
  const saved = await browser.storage.local.get(null);
  return Object.fromEntries(Object.entries(saved ?? {}).filter(([key, site]) => key.startsWith(SITE_PREFIX) && site?.hidden));
}

export const showAgainLabel = count => `Show it again on ${count} hidden site${count === 1 ? '' : 's'}`;

export function wireSliver(el, browser, say) {
  const choice = el('edge-sliver'), again = el('sliver-again');
  let allowed = [];
  const refresh = async () => {
    const [saved, sites, hidden] = await Promise.all([browser.storage.local.get(SLIVER_KEY), allowedSites(browser), hiddenSites(browser)]);
    allowed = sites;
    const count = Object.keys(hidden).length;
    choice.checked = saved[SLIVER_KEY] === true;
    again.hidden = !choice.checked || !count;
    again.textContent = showAgainLabel(count);
  };
  choice.addEventListener('change', async () => {
    const on = choice.checked;
    try {
      // Asked for inside the click, which is the only place a browser lets it be asked.
      if (on && !allowed.length && !(await browser.permissions.request({ origins: SLIVER_SITES }))) {
        say('The edge handle needs access to a chat site to stand on.');
      } else {
        await browser.storage.local.set({ [SLIVER_KEY]: on });
      }
    } catch (failure) {
      say(`Could not change the edge handle: ${failure.message}`);
    }
    await refresh();
  });
  again.addEventListener('click', async () => {
    const hidden = await hiddenSites(browser);
    await browser.storage.local.set(Object.fromEntries(Object.entries(hidden).map(([key, site]) => [key, { ...site, hidden: false }])));
    await refresh();
  });
  browser.storage.onChanged?.addListener((changes, area) => {
    if (area === 'local' && Object.keys(changes).some(key => key === SLIVER_KEY || key.startsWith(SITE_PREFIX))) void refresh();
  });
  return refresh();
}
