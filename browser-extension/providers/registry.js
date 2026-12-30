// The provider catalog: which scanners exist, the new-chat pages and marks, and the checks that
// span every provider (sweeps, report coverage, upgrade catch-up).

import { MARKS } from './marks.js';
import { hasOrgGap, isIncomplete } from './shared.js';
import { claudeChats, claudeProjects } from './claude.js';
import { chatgptChats, chatgptProjects } from './chatgpt.js';
import { grokBots, grokChats, grokProjects } from './grok.js';
import { geminiChats, geminiGems } from './gemini.js';
import { copilotAgents, copilotChats, settleCopilotAgents } from './copilot.js';

export const SCAN_ORIGINS = ['https://claude.ai/*', 'https://chatgpt.com/*', 'https://grok.com/*', 'wss://grok.com/*', 'https://gemini.google.com/*', 'https://copilot.microsoft.com/*', 'https://copilot.com/*', 'https://m365.cloud.microsoft/*'];

/** New-chat pages. The same urls as `src/providers.mjs`. A click opens the person's own browser. */
export const NEW_CHATS = [
  { id: 'claude', name: 'Claude', url: 'https://claude.ai/new' },
  { id: 'chatgpt', name: 'ChatGPT', url: 'https://chatgpt.com/' },
  { id: 'grok', name: 'Grok', url: 'https://grok.com/' },
  { id: 'gemini', name: 'Gemini', url: 'https://gemini.google.com/app' },
  { id: 'copilot', name: 'Copilot', url: 'https://copilot.com/' },
];

export { MARKS };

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
  svg.setAttribute('class', 'provider-glyph');
  svg.setAttribute('data-provider', id);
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

/** Host permissions the import needs for the apps that are on. Copilot is asked for on all three hosts (#170, #171). */
export function scanOrigins(apps) {
  const origins = scannersFor(apps).flatMap(scannerOrigins);
  // https does not cover the bot socket. The Import button asks for both.
  if (origins.includes('https://grok.com/*')) origins.push('wss://grok.com/*');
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
  // What only the first read listed was listed. Keeping the second alone dropped it (#96).
  // Appended, because what the second read could not finish is recorded on that array.
  const again = new Map(second.map(item => [item?.id, item]));
  for (const item of first) {
    if (!item?.id) continue;
    const copy = again.get(item.id);
    if (!copy) second.push(item);
    // A read cut short may not have reached the project that files this chat. A finished one did.
    else if (isIncomplete(second) && !copy.projectId && item.projectId) copy.projectId = item.projectId;
  }
  if (isIncomplete(first) || isIncomplete(second)) {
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

/**
 * Copilot is one app on three hosts, and any one of these grants runs the import. copilot.com is
 * first because copilot.microsoft.com redirects there. A tab opened on the retired host would only be
 * a second copilot.com tab, so it has no `home`: one that is already open is read, and none is opened.
 */
const COPILOT = {
  provider: 'copilot',
  origin: 'https://copilot.com/*',
  home: 'https://copilot.com/',
  origins: ['https://copilot.com/*', 'https://m365.cloud.microsoft/*', 'https://copilot.microsoft.com/*'],
  places: [
    { host: 'copilot.com', origin: 'https://copilot.com/*', home: 'https://copilot.com/' },
    { host: 'm365.cloud.microsoft', origin: 'https://m365.cloud.microsoft/*', home: 'https://m365.cloud.microsoft/chat/' },
    { host: 'copilot.microsoft.com', origin: 'https://copilot.microsoft.com/*' },
  ],
  signIn: 'Open copilot.com, sign in, and try again.',
};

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
    ...COPILOT,
    id: 'copilot-agents',
    // No sweep. A row does not record which Microsoft account it came from, and a
    // failed or partial agent list must not delete agents this read did not see.
    label: 'Copilot agents',
    scan: copilotAgents,
    settle: settleCopilotAgents,
  },
  {
    ...COPILOT,
    id: 'copilot-chats',
    // No sweep. A row does not record which Microsoft account it came from.
    label: 'Copilot chats',
    scan: copilotChats,
  },
];
