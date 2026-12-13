// The provider catalog: which scanners exist, the new-chat pages and marks, and the checks that
// span every provider (sweeps, report coverage, upgrade catch-up).

import { hasOrgGap, isIncomplete } from './shared.js';
import { claudeChats, claudeProjects } from './claude.js';
import { chatgptChats, chatgptProjects } from './chatgpt.js';
import { grokBots, grokChats, grokProjects } from './grok.js';
import { geminiChats, geminiGems } from './gemini.js';
import { copilotAgents, copilotChats } from './copilot.js';

export const SCAN_ORIGINS = ['https://claude.ai/*', 'https://chatgpt.com/*', 'https://grok.com/*', 'wss://grok.com/*', 'https://gemini.google.com/*', 'https://copilot.microsoft.com/*', 'https://copilot.com/*', 'https://m365.cloud.microsoft/*'];

/** New-chat pages. The same urls as `src/providers.mjs`. A click opens the person's own browser. */
export const NEW_CHATS = [
  { id: 'claude', name: 'Claude', url: 'https://claude.ai/new' },
  { id: 'chatgpt', name: 'ChatGPT', url: 'https://chatgpt.com/' },
  { id: 'grok', name: 'Grok', url: 'https://grok.com/' },
  { id: 'gemini', name: 'Gemini', url: 'https://gemini.google.com/app' },
  { id: 'copilot', name: 'Copilot', url: 'https://copilot.microsoft.com/' },
];

/** Same paths as `src/provider-mark.tsx`. A test fails if the two copies drift. */
export const MARKS = {
  claude: 'M12 2.4 13.7 9.1 20.6 12 13.7 14.9 12 21.6 10.3 14.9 3.4 12 10.3 9.1Z',
  chatgpt: 'M5 5.5h14a2 2 0 0 1 2 2v7.2a2 2 0 0 1-2 2H10l-4.2 3.6v-3.6H5a2 2 0 0 1-2-2V7.5a2 2 0 0 1 2-2Z',
  grok: 'M12 3.2 19.2 7.4 19.2 16.6 12 20.8 4.8 16.6 4.8 7.4Z',
  'grok-bot': 'M8 7.2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2ZM9.2 11.2h1.6v1.6H9.2ZM13.2 11.2h1.6v1.6H13.2Z',
  gemini: 'M12 2.2 13.6 9.4 20.8 12 13.6 14.6 12 21.8 10.4 14.6 3.2 12 10.4 9.4Z M12 9.2 12.6 11.2 14.6 12 12.6 12.8 12 14.8 11.4 12.8 9.4 12 11.4 11.2Z',
  copilot: 'M12 4.5a7.5 7.5 0 1 0 5.6 12.6l-1.7-1.7A5.3 5.3 0 1 1 16.8 8l1.8-1.6A7.5 7.5 0 0 0 12 4.5Z',
};

/**
 * Shown on an import report. A Project Coordinator is catalogued; its threads are cloud
 * sessions and are not on the chat list. Grok bots are a separate roster.
 */
export const NOT_INDEXED = 'Not indexed separately: threads inside a Claude Project Coordinator (the coordinator is catalogued; its threads are not on the chat list), Gemini preset gems (Google\'s catalog, not gems you made), and Copilot Pages and notebooks (they are stored in Microsoft 365, not on a copilot.microsoft.com list). No separate Gemini project list has been documented.';

/**
 * One automatic Grok import after an upgrade from a build that indexed chats only.
 * The stored pairing token is reused. This does not open the pairing window.
 */
export const IMPORT_EPOCH = 'grok-bots';

export function upgradeImportPending(saved) {
  return typeof saved?.token === 'string' && saved.token.length > 0 && saved.importEpoch !== IMPORT_EPOCH;
}

/**
 * The upgrade catch-up is remembered only when Grok was off on purpose, or every Grok list
 * finished. A sign-in failure, a missing permission, or a list that stopped early stays pending,
 * so the next time the popup opens it tries again. An empty bot roster is finished.
 */
export function upgradeImportStamp(state) {
  if (!state || state.error != null || state.running === true || state.skipped === true) return false;
  return state.grok === 'done' || state.grok === 'off';
}

export function providerMark(id) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', '12');
  svg.setAttribute('height', '12');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('fill', 'currentColor');
  path.setAttribute('fill-rule', 'evenodd');
  path.setAttribute('d', MARKS[id] || '');
  svg.append(path);
  return svg;
}

/** Origins that make one scanner worth running. Copilot history is three hosts; any one of them is enough. */
export function scannerOrigins(scanner) {
  const listed = Array.isArray(scanner?.origins) && scanner.origins.length ? scanner.origins : [scanner?.origin];
  return [...new Set(listed.filter(origin => typeof origin === 'string' && origin))];
}

/** Host permissions the import needs for the apps that are on. */
export function scanOrigins(apps) {
  const origins = scannersFor(apps).map(scanner => scanner.origin);
  // https does not cover the bot socket. The Import button asks for both.
  if (origins.includes('https://grok.com/*')) origins.push('wss://grok.com/*');
  // Consumer history moved to copilot.com. Microsoft 365 Copilot is the work host (#170, #171).
  if (origins.includes('https://copilot.microsoft.com/*')) origins.push('https://copilot.com/*', 'https://m365.cloud.microsoft/*');
  return [...new Set(origins)];
}

/**
 * Projects come before chats for each service, and Orbiter saves them in that order, so a chat can be
 * filed under a project that is already there.
 *
 * `sweeps` says this list can be deleted against once the read reached the end. A safety cap or a
 * refused workspace marks the list incomplete, and that read is not swept: Orbiter would otherwise
 * delete entries it never saw. Chat lists carry `confirm` instead and are swept only when two
 * complete reads name the same ids. The companion applies that sweep to the row store, and refuses
 * one that would take too much.
 */
/**
 * A chat list is only safe to delete against when two complete reads name the same ids.
 * One walk of a recency-ordered list can miss a chat that moved pages while it was read, and a
 * read that stopped early has not seen the entries a sweep would delete.
 */
export function agreedChatSweep(provider, first, second) {
  const ids = items => [...new Set((items ?? []).map(item => item?.id).filter(Boolean))].sort();
  const left = ids(first);
  const right = ids(second);
  const items = right.length ? second : (first ?? []);
  if (!left.length || !right.length) {
    return {
      items,
      sweep: null,
      reason: left.length || right.length
        ? 'One of the two reads came back empty, so nothing was removed.'
        : null,
    };
  }
  const same = left.length === right.length && left.every((id, index) => id === right[index]);
  if (same && (isIncomplete(first) || isIncomplete(second))) {
    return {
      items: second,
      sweep: null,
      reason: 'a read stopped before the list ended, so nothing was removed.',
    };
  }
  // A refused organization is named on the list. It is not a page that stopped early.
  if (same && (hasOrgGap(first) || hasOrgGap(second))) {
    return { items: second, sweep: null, reason: null };
  }
  if (!same) {
    return {
      items: second,
      sweep: null,
      reason: 'The chat list changed between two reads, so nothing was removed.',
    };
  }
  return { items: second, sweep: { provider, type: 'chat' }, reason: null };
}

/**
 * Find filters: apps that are on, plus an app that is off but still has saved rows.
 * New chat uses the on list only.
 */
export function findProviders(apps, savedProviders) {
  const on = NEW_CHATS.filter(provider => !apps || apps[provider.id] !== false);
  const seen = new Set(on.map(provider => provider.id));
  const saved = new Set(savedProviders ?? []);
  return [...on, ...NEW_CHATS.filter(provider => !seen.has(provider.id) && saved.has(provider.id))];
}

/** Scanners whose app is on. A missing choice reads every app and the caller says why. */
export function scannersFor(apps) {
  if (!apps || typeof apps !== 'object') return SCANNERS;
  return SCANNERS.filter(scanner => apps[scanner.provider] !== false);
}

/**
 * Every scanner in this import gets a section. One that never ran still says why, so a provider
 * cannot vanish from the copied report the way Gemini and Copilot did.
 */
export function coverImport(scanners, trace, reasonFor) {
  const order = new Map(scanners.map((scanner, index) => [scanner.id, index]));
  const seen = new Set();
  const covered = [];
  for (const entry of trace ?? []) {
    if (!entry || seen.has(entry.scanner)) continue;
    seen.add(entry.scanner);
    covered.push(entry);
  }
  for (const scanner of scanners) {
    if (seen.has(scanner.id)) continue;
    covered.push({
      scanner: scanner.id,
      requests: [{ status: 'skipped', url: 'not called', held: reasonFor(scanner) }],
    });
  }
  covered.sort((left, right) =>
    (order.get(left.scanner) ?? scanners.length) - (order.get(right.scanner) ?? scanners.length));
  return covered;
}

export const SCANNERS = [
  {
    id: 'claude-projects',
    provider: 'claude',
    sweeps: { provider: 'claude', type: 'project' },
    label: 'Claude projects',
    origin: 'https://claude.ai/*',
    home: 'https://claude.ai/projects',
    signIn: 'Open claude.ai, sign in, and try again.',
    scan: claudeProjects,
  },
  {
    id: 'claude-chats',
    provider: 'claude',
    confirm: 'claude',
    label: 'Claude chats',
    origin: 'https://claude.ai/*',
    home: 'https://claude.ai/recents',
    signIn: 'Open claude.ai, sign in, and try again.',
    scan: claudeChats,
  },
  {
    id: 'chatgpt-projects',
    provider: 'chatgpt',
    sweeps: { provider: 'chatgpt', type: 'project' },
    label: 'ChatGPT projects',
    origin: 'https://chatgpt.com/*',
    home: 'https://chatgpt.com/',
    signIn: 'Open chatgpt.com, sign in, and try again.',
    scan: chatgptProjects,
  },
  {
    id: 'chatgpt-chats',
    provider: 'chatgpt',
    confirm: 'chatgpt',
    label: 'ChatGPT chats',
    origin: 'https://chatgpt.com/*',
    home: 'https://chatgpt.com/',
    signIn: 'Open chatgpt.com, sign in, and try again.',
    scan: chatgptChats,
  },
  {
    id: 'grok-projects',
    provider: 'grok',
    // No sweep. A row does not record which account it came from, so deleting
    // projects missing from this session would remove another account's projects.
    label: 'Grok projects',
    origin: 'https://grok.com/*',
    home: 'https://grok.com/project',
    signIn: 'Open grok.com, sign in, and try again.',
    scan: grokProjects,
  },
  {
    id: 'grok-bots',
    provider: 'grok',
    // No sweep, for the same reason as Grok projects: the row does not name the account.
    label: 'Grok bots',
    origin: 'https://grok.com/*',
    home: 'https://grok.com/',
    signIn: 'Open grok.com, sign in, and try again.',
    scan: grokBots,
  },
  {
    id: 'grok-chats',
    provider: 'grok',
    // No sweep. The list is one signed-in session, and a row does not record the
    // account, so deleting missing chats would remove another account's chats.
    label: 'Grok chats',
    origin: 'https://grok.com/*',
    home: 'https://grok.com/',
    signIn: 'Open grok.com, sign in, and try again.',
    scan: grokChats,
  },
  {
    id: 'gemini-gems',
    provider: 'gemini',
    // No sweep. A row does not record which Google account it came from.
    label: 'Gemini gems',
    origin: 'https://gemini.google.com/*',
    home: 'https://gemini.google.com/app',
    signIn: 'Open gemini.google.com, sign in, and try again.',
    scan: geminiGems,
  },
  {
    id: 'gemini-chats',
    provider: 'gemini',
    // No sweep, for the same reason. One session is not every account.
    label: 'Gemini chats',
    origin: 'https://gemini.google.com/*',
    home: 'https://gemini.google.com/app',
    signIn: 'Open gemini.google.com, sign in, and try again.',
    scan: geminiChats,
  },
  {
    id: 'copilot-agents',
    provider: 'copilot',
    // No sweep. A row does not record which Microsoft account it came from, and a
    // failed or partial agent list must not delete agents this read did not see.
    label: 'Copilot agents',
    origin: 'https://copilot.microsoft.com/*',
    home: 'https://copilot.microsoft.com/',
    signIn: 'Open copilot.microsoft.com, sign in, and try again.',
    scan: copilotAgents,
  },
  {
    id: 'copilot-chats',
    provider: 'copilot',
    // No sweep. A row does not record which Microsoft account it came from.
    label: 'Copilot chats',
    origin: 'https://copilot.microsoft.com/*',
    home: 'https://copilot.microsoft.com/',
    // Any one of these grants runs the import. The in-page retry opens a tab on that host only.
    origins: ['https://copilot.microsoft.com/*', 'https://copilot.com/*', 'https://m365.cloud.microsoft/*'],
    places: [
      { host: 'copilot.microsoft.com', origin: 'https://copilot.microsoft.com/*', home: 'https://copilot.microsoft.com/' },
      { host: 'copilot.com', origin: 'https://copilot.com/*', home: 'https://copilot.com/' },
      { host: 'm365.cloud.microsoft', origin: 'https://m365.cloud.microsoft/*', home: 'https://m365.cloud.microsoft/chat/' },
    ],
    signIn: 'Open copilot.microsoft.com, sign in, and try again.',
    scan: copilotChats,
  },
];
