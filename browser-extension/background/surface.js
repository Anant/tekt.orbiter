// Which surface the toolbar icon opens: the docked panel, or the popup.
//
// Chrome and Edge call it sidePanel and open it themselves once told to. Firefox calls it
// sidebarAction and toggles it from action.onClicked, which only fires while no popup is set.
// `_execute_action` runs whatever the icon runs, so one shortcut follows the icon in all three.
//
// The manifest names the popup. It is only taken away after the browser has accepted the panel,
// so a browser without one, or one that refuses, still has an icon that does something.
import { api } from '../orbit.js';

const POPUP = 'popup.html';
export const SURFACE_KEY = 'toolbarSurface';

/** `sidePanel`, `sidebarAction`, or null where there is nothing to dock in. */
export function panelKind(browser = api) {
  const side = browser?.sidePanel;
  if (typeof side?.open === 'function' && typeof side.setPanelBehavior === 'function') return 'sidePanel';
  const bar = browser?.sidebarAction;
  if (typeof bar?.open === 'function' && typeof bar.toggle === 'function') return 'sidebarAction';
  return null;
}

/** Call this inside the click, before any await: both browsers refuse it without a user gesture. */
export function openPanel(windowId, browser = api) {
  const kind = panelKind(browser);
  if (kind === 'sidePanel') return browser.sidePanel.open({ windowId });
  if (kind === 'sidebarAction') return browser.sidebarAction.open();
  return Promise.reject(Error('This browser has no side panel.'));
}

/** Points the icon at the panel unless the person chose the popup. Returns which one it opens. */
export async function applySurface(browser = api) {
  const kind = panelKind(browser);
  const saved = await browser.storage.local.get(SURFACE_KEY);
  let docked = kind !== null && saved?.[SURFACE_KEY] !== 'popup';
  if (kind === 'sidePanel') {
    try {
      await browser.sidePanel.setPanelBehavior({ openPanelOnActionClick: docked });
    } catch (failure) {
      console.warn(`Orbiter Link: the side panel refused the toolbar icon, so it opens the popup. ${failure?.message ?? failure}`);
      docked = false;
    }
  }
  await browser.action.setPopup({ popup: docked ? '' : POPUP });
  return docked ? 'panel' : 'popup';
}

export function registerSurface(browser = api) {
  // One at a time, so an earlier read of the choice cannot land after a later one.
  let last = Promise.resolve();
  const apply = () => {
    last = last.then(() => applySurface(browser)).catch(failure => {
      console.warn(`Orbiter Link: could not set what the toolbar icon opens. ${failure?.message ?? failure}`);
    });
    return last;
  };
  // Firefox forgets setPopup when it quits. Listening is what wakes this file at the next start.
  browser.runtime.onInstalled.addListener(() => { void apply(); });
  browser.runtime.onStartup.addListener(() => { void apply(); });
  browser.storage.onChanged.addListener((changes, area) => {
    if (area === 'local' && changes[SURFACE_KEY]) void apply();
  });
  browser.action.onClicked.addListener(() => {
    if (panelKind(browser) === 'sidebarAction') void browser.sidebarAction.toggle();
  });
  return apply();
}
