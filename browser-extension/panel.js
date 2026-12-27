// What the docked rail adds to popup.js: tabs, and noticing that the browser moved on underneath it.
// popup.js runs both pages. The popup is thrown away on every click, so it never needed either.
import { splitFindPrompt } from './prime.js';
import { RAIL_TABS, ROBOT_GLYPH } from './rail.js';

/** How often following the person's tabs may read Orbiter again. */
export const PANEL_REFRESH_MS = 15000;

/** Session storage is shared by every window, so a draft is addressed to the one it was typed in. */
const DRAFT = 'panelDraft:';
export const draftKey = windowId => `${DRAFT}${windowId}`;
/** Set by a page that cannot pair by itself, so the panel it opens shows Settings (#394). */
export const SETUP_KEY = 'panelSetup';
export const isDraftKey = key => key.startsWith(DRAFT);

const VIEWS = {
  voice: ['voice-view'],
  new: ['compose', 'new-view'],
  find: ['compose', 'list-view'],
  projects: ['compose', 'list-view'],
};

/**
 * The field as a tab wants it. New chat writes a prompt, so the `>` is put there for the person;
 * leaving takes back a `>` that nothing was typed after.
 */
export function fieldForTab(tab, raw) {
  const { query, prompt } = splitFindPrompt(raw);
  if (tab === 'new') return raw.includes('>') ? raw : query.trim() ? `${query.trim()} > ` : '> ';
  return prompt || !raw.includes('>') ? raw : query;
}

/** Left and Right move along the tabs, Home and End go to the ends. Anything else is not a move. */
export function tabForKey(tab, key) {
  const at = RAIL_TABS.findIndex(entry => entry.id === tab);
  const last = RAIL_TABS.length - 1;
  const next = { ArrowRight: at === last ? 0 : at + 1, ArrowLeft: at <= 0 ? last : at - 1, Home: 0, End: last }[key];
  return next === undefined ? null : RAIL_TABS[next].id;
}

function robotMark(size) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  for (const [name, value] of Object.entries({
    class: 'rail-robot', viewBox: '0 0 24 24', width: size, height: size, 'aria-hidden': 'true',
  })) svg.setAttribute(name, String(value));
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('fill', 'currentColor');
  path.setAttribute('fill-rule', 'evenodd');
  path.setAttribute('d', ROBOT_GLYPH);
  svg.append(path);
  return svg;
}

/** Draws the tabs and the robot. `onTab(tab, byHand)` runs after each change of tab. */
export function createRail(el, onTab) {
  el('robot').replaceChildren(robotMark(22));
  el('voice-robot').replaceChildren(robotMark(72));
  const buttons = new Map();
  const rail = {
    tab: 'find',
    show() {
      for (const [id, button] of buttons) {
        button.setAttribute('aria-selected', String(id === rail.tab));
        button.tabIndex = id === rail.tab ? 0 : -1;
      }
      const shown = VIEWS[rail.tab];
      for (const id of new Set(Object.values(VIEWS).flat())) el(id).hidden = !shown.includes(id);
      el('view').setAttribute('aria-labelledby', `tab-${rail.tab}`);
    },
    select(tab, byHand = false) {
      const moved = tab !== rail.tab;
      rail.tab = tab;
      rail.show();
      if (moved || byHand) onTab(tab, byHand);
    },
  };
  for (const { id, label } of RAIL_TABS) {
    const button = document.createElement('button');
    button.type = 'button';
    button.id = `tab-${id}`;
    button.className = 'rail-tab';
    button.textContent = label;
    button.setAttribute('role', 'tab');
    button.setAttribute('aria-controls', 'view');
    button.addEventListener('click', () => rail.select(id, true));
    button.addEventListener('keydown', event => {
      const next = tabForKey(id, event.key);
      if (!next) return;
      event.preventDefault();
      rail.select(next);
      buttons.get(next).focus();
    });
    buttons.set(id, button);
  }
  el('tabs').replaceChildren(...buttons.values());
  rail.show();
  return rail;
}

/** The panel stays open while the person changes tab, imports, or pairs from somewhere else. */
export function watchBrowser(browser, { tab, stored }) {
  browser.tabs.onActivated.addListener(() => tab());
  browser.tabs.onUpdated.addListener((_id, change, updated) => {
    // Without the site's permission the url and title are left out. The load itself is still told.
    if (updated?.active && (change.url || change.title || change.status === 'complete')) tab();
  });
  browser.storage.onChanged.addListener((changes, area) => stored(changes, area));
}

/** The edge handle has nothing to open while the panel is, so it leaves this window's pages (#368).
 *  The panel answers for itself because nobody else can: Chrome lists it with a window id of -1. */
export async function tellSliver(browser) {
  // The same page is the options page, in a tab. That one is not the panel.
  const [tab, here] = await Promise.all([browser.tabs.getCurrent(), browser.windows.getCurrent()]);
  if (tab) return;
  browser.runtime.onMessage.addListener((message, _sender, respond) => {
    if (message?.type === 'panel-here' && message.windowId === here.id) respond(true);
  });
  void browser.runtime.sendMessage({ type: 'sliver-panel', windowId: here.id });
}
