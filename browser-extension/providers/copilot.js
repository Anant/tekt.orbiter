// Copilot agents and chats: copilot.com, m365.cloud.microsoft, and the retired copilot.microsoft.com.

import { COPILOT_HOSTS, accountKey, annotate, describe, isIncomplete, isThrottled, markIncomplete, markThrottled, newContext, notesOf, pageIsKnown, pause, rethrowCancel, SAFETY_PAGES, signInError, slowed, stampAccount, title, toMillis } from './shared.js';

/**
 * Consumer Copilot used to list conversations at GET `/c/api/conversations`. That host now
 * redirects to copilot.com and its history moved: copilot.com and Microsoft 365 both answer
 * POST GetConversationPageHistoryList with `store.conversationPageHistoryList`.
 * The detail stream (`direction=`) and `enableLastMessage` are the transcript, so they
 * are not requested. Pages and notebooks stay out. `POST /c/api/start` creates a
 * conversation and is not called. A row does not name the account, so the list is not swept.
 */
const COPILOT_LIST = 'https://copilot.microsoft.com/c/api/conversations';
const WORK_HOST = 'm365.cloud.microsoft';
const HISTORY_ACTION = 'GetConversationPageHistoryList';

function copilotListUrl(cursor) {
  if (!cursor) return `${COPILOT_LIST}?api-version=2`;
  let url;
  try {
    url = new URL(cursor, 'https://copilot.microsoft.com');
  } catch {
    return '';
  }
  if (url.protocol !== 'https:' || url.hostname !== 'copilot.microsoft.com') return '';
  // The list only. /conversations/{id}/history is the transcript and is not a page of titles.
  if (url.pathname !== '/c/api/conversations') return '';
  return url.href;
}

/** A Copilot tab is one conversation only at /chats/{id}. The site root is a new chat. */
export function copilotConversationId(pathname) {
  const match = /^\/chats\/([A-Za-z0-9_-]+)\/?$/.exec(pathname || '');
  return match ? match[1] : '';
}

/** The URL import stores. A trailing slash on the tab must not become a second row. */
export function copilotChatUrl(pathname, host = 'copilot.microsoft.com') {
  const shell = /^\/chat\/conversation\/([A-Za-z0-9_-]+)\/?$/.exec(pathname || '');
  if (shell && COPILOT_HOSTS.has(host)) return `https://${host}/chat/conversation/${shell[1]}`;
  const id = copilotConversationId(pathname);
  if (!id || host !== 'copilot.microsoft.com') return '';
  return `https://copilot.microsoft.com/chats/${id}`;
}

function copilotRows(payload) {
  if (Array.isArray(payload)) return { rows: payload, next: '' };
  if (!payload || typeof payload !== 'object') return null;
  const rows = ['results', 'items', 'conversations', 'value'].map(key => payload[key]).find(Array.isArray);
  if (!rows) return null;
  return { rows, next: typeof payload.next === 'string' ? payload.next : '' };
}

function copilotStored(raw, prefix = 'copilot') {
  if (typeof raw !== 'string' || !/^[A-Za-z0-9_-]{1,80}$/.test(raw)) return '';
  // '_' and '-' are different ids. The row id cannot contain '_', so each is escaped.
  const body = raw.replace(/[-_]/g, ch => (ch === '_' ? '-1' : '-0'));
  const id = `${prefix}-${body}`;
  return id.length <= 64 && /^[A-Za-z0-9-]+$/.test(id) ? id : '';
}

/** The two sign-ins keep their own rows, so an agent id both use is two agents. ':' is in no id. */
const botPrefix = work => (work ? 'copilot-m365-bot' : 'copilot-bot');
const agentKey = (raw, work) => (work ? `m365:${raw}` : raw);

/** An agent id named on a conversation. The chat title is not that id. */
function copilotAgentRef(row) {
  const nested = row?.agent ?? row?.gpt ?? row?.customGpt ?? row?.character;
  const value = [row?.agentId, row?.gptId, row?.customGptId, row?.characterId, nested?.id, nested?.agentId]
    .find(item => typeof item === 'string' && item.trim());
  return typeof value === 'string' ? value.trim() : '';
}

/** Consumer Copilot and Microsoft 365 are different sign-ins. Cache each host on its own. */
function copilotIdentityHost(host) {
  return host === WORK_HOST ? WORK_HOST : 'copilot.com';
}

/** The signed-in user id for one host. A miss leaves it empty, and those rows stay unstamped. */
async function copilotAccountId(ask, context, host) {
  const key = copilotIdentityHost(host || (typeof ask?.host === 'string' ? ask.host : ''));
  if (context) context.copilotAccounts ??= {};
  if (context && typeof context.copilotAccounts[key] === 'string') return context.copilotAccounts[key];
  let id = '';
  const tried = key === WORK_HOST ? [WORK_HOST] : ['copilot.com', 'copilot.microsoft.com'];
  for (const candidate of tried) {
    // A tab can only ask its own site.
    if (ask?.host && candidate !== ask.host) continue;
    try {
      const payload = await ask(`https://${candidate}/c/api/user`);
      id = accountKey(payload?.id) || accountKey(payload?.userId) || accountKey(payload?.oid);
      if (id) break;
    } catch (failure) {
      rethrowCancel(failure);
      if (slowed(failure)) throw failure;
    }
  }
  if (context) context.copilotAccounts[key] = id;
  return id;
}

async function stampCopilotHost(ask, context, found, from, host) {
  const accountId = await copilotAccountId(ask, context, host);
  for (let at = from; at < found.length; at += 1) stampAccount(found[at], accountId);
}

/** Stamped here because an automatic import saves the page before the walk is over. */
async function copilotPageIsKnown(ask, context, items, host) {
  if (context?.savePage && items.length) await stampCopilotHost(ask, context, items, 0, host);
  return pageIsKnown(context, items);
}

function copilotChat(row, agents, prefix = 'copilot', linkFor = id => `https://copilot.microsoft.com/chats/${id}`) {
  if (!row || typeof row !== 'object') return null;
  const raw = [row.id, row.conversationId, row.currentConversationId].find(value => typeof value === 'string' && value.trim());
  const id = copilotStored(typeof raw === 'string' ? raw.trim() : '', prefix);
  if (!id) return null;
  const item = {
    id,
    type: 'chat',
    provider: 'copilot',
    title: title(row.chatName ?? row.title, 'Saved conversation'),
    url: linkFor(raw.trim()),
    updated: toMillis(row.updatedAt ?? row.updateTimeUtc ?? row.continuedAt ?? row.createdAt ?? row.createTimeUtc),
  };
  const agent = copilotAgentRef(row);
  const work = prefix === 'copilot-m365';
  const projectId = agent && agents?.has(agentKey(agent, work)) ? copilotStored(agent, botPrefix(work)) : '';
  if (projectId) item.projectId = projectId;
  return item;
}

/**
 * Copilot agents and custom GPTs. `/c/api/agents` is tried first, then `/c/api/customgpts`, on
 * each host. A path that is not a list is not this account's roster. Instructions and message
 * bodies are not stored. The list is not swept: a row does not name the account, and a read that
 * stopped early has not seen the agents a sweep would delete.
 *
 * One entry per sign-in. The retired host is the same consumer account as copilot.com, so it is
 * asked only when copilot.com has no list. Microsoft 365 is always asked.
 */
const COPILOT_AGENT_SITES = [['copilot.com', 'copilot.microsoft.com'], [WORK_HOST]];
const COPILOT_AGENT_PATHS = ['/c/api/agents', '/c/api/customgpts'];

function copilotAgentListUrl(cursor, start) {
  if (!cursor) return '';
  const base = new URL(start);
  let url;
  try {
    url = new URL(cursor, base.origin);
  } catch {
    return '';
  }
  return url.origin === base.origin && url.pathname === base.pathname ? url.href : '';
}

function copilotAgentPage(payload) {
  if (Array.isArray(payload)) return { rows: payload, next: '' };
  if (!payload || typeof payload !== 'object') return null;
  const rows = ['agents', 'gpts', 'customGpts', 'results', 'items', 'value'].map(key => payload[key]).find(Array.isArray);
  if (!rows) return null;
  return { rows, next: typeof payload.next === 'string' ? payload.next : '' };
}

function copilotAgent(row, host) {
  if (!row || typeof row !== 'object' || Array.isArray(row)) return null;
  const raw = [row.id, row.agentId, row.gptId, row.customGptId].find(value => typeof value === 'string' && value.trim());
  const id = copilotStored(typeof raw === 'string' ? raw.trim() : '', botPrefix(host === WORK_HOST));
  if (!id) return null;
  return {
    id,
    type: 'project',
    provider: 'copilot',
    title: title(row.name ?? row.displayName ?? row.title, 'Agent'),
    url: `https://${host}/agents/${raw.trim()}`,
    updated: toMillis(row.updatedAt ?? row.modifiedAt ?? row.createdAt),
    tags: ['bot'],
  };
}

async function copilotAgentPages(ask, start, onProgress, context) {
  const host = new URL(start).hostname;
  const found = [];
  const seen = new Set();
  const used = new Set();
  let cursor = '';
  let more = false;
  let skipped = 0;
  let hitCap = true;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const url = cursor ? copilotAgentListUrl(cursor, start) : start;
    if (!url) {
      more = true;
      hitCap = false;
      break;
    }
    let payload;
    try {
      payload = await ask(url);
    } catch (error) {
      rethrowCancel(error);
      if (!found.length) throw error;
      if (slowed(error)) markThrottled(found);
      more = true;
      hitCap = false;
      break;
    }
    const parsed = copilotAgentPage(payload);
    if (!parsed) {
      if (!found.length) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
      more = true;
      hitCap = false;
      break;
    }
    const listed = [];
    for (const row of parsed.rows) {
      const item = copilotAgent(row, host);
      if (!item) {
        if (row && typeof row === 'object') skipped += 1;
        continue;
      }
      listed.push(item);
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
      const raw = [row.id, row.agentId, row.gptId, row.customGptId].find(value => typeof value === 'string' && value.trim());
      if (typeof raw === 'string') context.copilotAgents.add(agentKey(raw.trim(), host === WORK_HOST));
    }
    onProgress(found.length);
    const next = parsed.next.trim();
    if (await copilotPageIsKnown(ask, context, listed, host) || !next) {
      hitCap = false;
      break;
    }
    if (used.has(next) || !copilotAgentListUrl(next, start)) {
      more = true;
      hitCap = false;
      break;
    }
    used.add(next);
    cursor = next;
    await pause();
  }
  if (hitCap) more = true;
  if (skipped) {
    markIncomplete(annotate(found, `${skipped} Copilot agents had an id Orbiter cannot store, so they were not indexed`));
  }
  return { found, more };
}

/** The host has no such list. copilot.com is one page app, so a path it does not know may answer with that page. */
function agentsAbsent(error) {
  return error?.absent === true || shellAbsent(error) || /did not return JSON/.test(error?.message ?? '');
}

/**
 * One sign-in's roster, from the first host and path that answers. Throws the failure worth reading:
 * a refusal, then anything else, then a missing list. A refusal is not the end of the walk, because
 * one path can refuse while the next one still answers. Only a throttle is.
 */
async function copilotAgentSite(ask, hosts, onProgress, context) {
  let failure = null;
  for (const host of hosts) {
    for (const path of COPILOT_AGENT_PATHS) {
      try {
        const result = await copilotAgentPages(ask, `https://${host}${path}?api-version=2`, onProgress, context);
        await stampCopilotHost(ask, context, result.found, 0, host);
        return result;
      } catch (error) {
        rethrowCancel(error);
        if (slowed(error)) throw error;
        if (signedOut(error)) {
          if (!failure?.signedOut) failure = signInError(`Open ${host}, sign in, and try again.`);
        } else if (!failure || (!failure.signedOut && !agentsAbsent(error))) failure = error;
      }
    }
  }
  throw failure;
}

/**
 * Both sign-ins in one list. `unread` names the ones that did not answer, on the list or on the
 * thrown error, so a tab can retry those alone. `settleCopilotAgents` reports what is left.
 */
export async function copilotAgents(ask, onProgress, context = newContext()) {
  context.copilotAgents ??= new Set();
  // Stays set if this throws or stops early. Chats must not treat a partial roster as complete.
  context.copilotAgentsIncomplete = true;
  const only = typeof ask.host === 'string' ? ask.host : '';
  const found = [];
  const unread = [];
  let answered = false;
  let more = false;
  for (const site of COPILOT_AGENT_SITES) {
    const hosts = only ? site.filter(host => host === only) : site;
    if (!hosts.length) continue;
    try {
      const result = await copilotAgentSite(ask, hosts, count => onProgress(found.length + count), context);
      answered = true;
      found.push(...result.found);
      for (const note of notesOf(result.found)) annotate(found, note);
      if (isIncomplete(result.found)) markIncomplete(found);
      if (result.more) more = true;
      if (isThrottled(result.found)) {
        context.rateLimited = true;
        markThrottled(found);
        break;
      }
    } catch (error) {
      rethrowCancel(error);
      if (slowed(error)) {
        context.rateLimited = true;
        if (!found.length) throw error;
        markThrottled(found);
        more = true;
        break;
      }
      unread.push({ hosts: site, failure: error });
    }
  }
  if (!answered) {
    const failures = unread.map(site => site.failure);
    const failure = failures.find(error => error.signedOut) ?? failures.find(error => !agentsAbsent(error))
      ?? Object.assign(Error('no Copilot site answered with an agent list, so agents were not indexed.'), { absent: true });
    throw Object.assign(failure, { unread });
  }
  if (more) {
    markIncomplete(annotate(
      found,
      `listed ${found.length} and stopped while Copilot still had another page of agents, so later agents were not indexed`,
    ));
  }
  context.copilotAgentsIncomplete = isIncomplete(found);
  Object.defineProperty(found, 'unread', { value: unread });
  return found;
}

/**
 * Runs once the worker and any tab retry are merged into `found`. `hosts` is what a tab read, and
 * `failures` is what a tab was told instead, by host. A sign-in nobody read is named here.
 */
export function settleCopilotAgents(found, unread, { hosts, failures }, context) {
  for (const site of unread) {
    if (site.hosts.some(host => hosts.has(host))) continue;
    const inTab = site.hosts.map(host => failures.get(host)).find(Boolean);
    // The tab is the live session, so its answer replaces the worker's. A tab with no answer has none.
    const failure = inTab && (inTab.signedOut || !inTab.noResponse) ? inTab : site.failure;
    if (agentsAbsent(failure)) continue;
    if (failure.signedOut) annotate(found, `${failure.message} Those agents were not indexed.`);
    else {
      if (slowed(failure)) markThrottled(found);
      markIncomplete(annotate(found, `could not read every Copilot agent list (${failure.message}), so what it holds was not indexed`));
    }
  }
  // Each tab read set this for its own site. A chat needs to know about all of them.
  context.copilotAgentsIncomplete = isIncomplete(found);
}

const SHELL_SOURCES = [
  {
    host: 'copilot.com',
    url: 'https://copilot.com/resources/app-shell-action',
    route: 'app-shell-action',
    prefix: 'copilot',
    session: true,
  },
  {
    host: WORK_HOST,
    url: 'https://m365.cloud.microsoft/chat',
    route: 'chat',
    prefix: 'copilot-m365',
    session: false,
  },
];

function shellHeaders(source) {
  const headers = {
    Accept: 'application/json',
    'Content-Type': 'application/json',
    'x-route-id': source.route,
    'x-host-context': JSON.stringify({
      clientPlatform: 'web',
      hostName: 'officeweb',
      appName: 'SSR',
      appMode: 'default',
    }),
  };
  // A request id, not a token. copilot.com's client sends one; the M365 client does not.
  if (source.session) headers['x-session-id'] = crypto.randomUUID();
  return headers;
}

/** Ids and titles only. The server pages by echoing the rows it already sent, and a message must not be one of them. */
function shellEcho(row) {
  const id = [row?.conversationId, row?.id].find(value => typeof value === 'string' && value.trim());
  if (typeof id !== 'string') return null;
  const echo = { conversationId: id.trim() };
  const name = [row?.chatName, row?.title].find(value => typeof value === 'string' && value.trim());
  if (typeof name === 'string') echo.chatName = name.trim();
  for (const key of ['updateTimeUtc', 'createTimeUtc']) {
    const value = row?.[key];
    if (typeof value === 'string' || (typeof value === 'number' && Number.isFinite(value))) echo[key] = value;
  }
  return echo;
}

function shellBody(syncState, chats) {
  return JSON.stringify({
    action: HISTORY_ACTION,
    syncState: syncState || '',
    conversationHistoryFilter: null,
    state: {
      conversationPageHistoryList: {
        chats,
        syncState: syncState || '',
      },
    },
  });
}

function shellPage(payload) {
  const history = payload?.store?.conversationPageHistoryList;
  if (!history || typeof history !== 'object' || Array.isArray(history) || !Array.isArray(history.chats)) return null;
  return { rows: history.chats, next: typeof history.syncState === 'string' ? history.syncState : '' };
}

/** The session is missing. A signed-out POST is redirected to /login and comes back as a 411. */
function signedOut(error) {
  return error?.signedOut === true || /signed out|\b(401|403|411)\b/.test(error?.message ?? '');
}

function shellSignIn(error) {
  return signedOut(error) || /sign in|not granted/i.test(error?.message ?? '');
}

function shellAbsent(error) {
  return /came back as 404\b/.test(error?.message ?? '');
}

async function readShell(ask, source, agents, found, seen, loose, onProgress, context) {
  const echoed = [];
  const used = new Set();
  let sync = '';
  let more = false;
  let skipped = 0;
  let hitCap = true;
  let answered = false;
  const local = new Set();
  const linkFor = id => `https://${source.host}/chat/conversation/${id}`;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    let payload;
    try {
      payload = await ask(source.url, shellHeaders(source), shellBody(sync, echoed));
    } catch (error) {
      rethrowCancel(error);
      if (!echoed.length) throw error;
      if (slowed(error)) markThrottled(found);
      more = true;
      hitCap = false;
      break;
    }
    const parsed = shellPage(payload);
    if (!parsed) {
      if (!echoed.length) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
      more = true;
      hitCap = false;
      break;
    }
    // An empty page is still this host answering. A retired-list error must not replace it.
    answered = true;
    let fresh = 0;
    const listed = [];
    for (const row of parsed.rows) {
      const echo = shellEcho(row);
      if (echo && !echoed.some(item => item.conversationId === echo.conversationId)) echoed.push(echo);
      // Growth is this host's own ids. A page of chats the retired list already stored is not the end.
      if (echo && !local.has(echo.conversationId)) {
        local.add(echo.conversationId);
        fresh += 1;
      }
      const ref = copilotAgentRef(row);
      const item = copilotChat(row, agents, source.prefix, linkFor);
      if (!item) {
        if (row && typeof row === 'object') skipped += 1;
        continue;
      }
      listed.push(item);
      if (ref && !item.projectId) loose.add(item.id);
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
    }
    onProgress(found.length);
    if (await copilotPageIsKnown(ask, context, listed, source.host)) {
      hitCap = false;
      break;
    }
    const next = parsed.next.trim();
    // A cursor this long is not a page token. Sending it back would hand the transcript to the next request.
    if (!next || next.length > 4000) {
      if (next.length > 4000) more = true;
      hitCap = false;
      break;
    }
    if (used.has(next) || fresh === 0) {
      if (used.has(next)) more = true;
      hitCap = false;
      break;
    }
    used.add(next);
    sync = next;
    await pause();
  }
  if (hitCap) more = true;
  return { more, skipped, answered };
}

async function appendShellHistories(ask, agents, found, seen, loose, onProgress, context) {
  const notes = [];
  let skipped = 0;
  let more = false;
  let answered = false;
  const only = typeof ask.host === 'string' ? ask.host : '';
  for (const source of SHELL_SOURCES) {
    if (only && source.host !== only) continue;
    const before = found.length;
    try {
      const result = await readShell(ask, source, agents, found, seen, loose, onProgress, context);
      skipped += result.skipped;
      if (result.more) more = true;
      if (result.answered) answered = true;
      await stampCopilotHost(ask, context, found, before, source.host);
    } catch (error) {
      rethrowCancel(error);
      if (slowed(error)) {
        markThrottled(found);
        more = true;
        notes.push(`${source.host} asked to slow down (${error.message}), so later chats were not indexed`);
        break;
      }
      if (shellAbsent(error)) continue;
      if (shellSignIn(error)) {
        notes.push(`Open ${source.host}, sign in, and try again. Those chats were not indexed.`);
        continue;
      }
      notes.push(`${source.host} could not be read (${error.message}), so its chats were not indexed.`);
    }
  }
  return { skipped, more, notes, answered };
}

export async function copilotChats(ask, onProgress, context = newContext()) {
  const agents = context.copilotAgents ?? new Set();
  const loose = new Set();
  const found = [];
  const seen = new Set();
  const used = new Set();
  let cursor = '';
  let triedPlain = false;
  let more = false;
  let failure = null;
  let skipped = 0;
  let hitCap = true;
  const only = typeof ask.host === 'string' ? ask.host : '';
  // An in-page retry sets ask.host so a tab on one site does not call the other two.
  const readLegacy = !only || only === 'copilot.microsoft.com';
  for (let page = 0; readLegacy && page < SAFETY_PAGES; page += 1) {
    const url = triedPlain && !cursor ? COPILOT_LIST : copilotListUrl(cursor);
    if (!url) {
      more = true;
      hitCap = false;
      break;
    }
    let payload;
    try {
      payload = await ask(url);
    } catch (error) {
      rethrowCancel(error);
      failure = error;
      more = found.length > 0 || slowed(error);
      hitCap = false;
      break;
    }
    const parsed = copilotRows(payload);
    if (!parsed) {
      if (!triedPlain && !cursor) {
        triedPlain = true;
        continue;
      }
      failure = Error(`could not find a list in that response (it held: ${describe(payload)}).`);
      more = found.length > 0;
      hitCap = false;
      break;
    }
    const listed = [];
    for (const row of parsed.rows) {
      const ref = copilotAgentRef(row);
      const item = copilotChat(row, agents);
      if (!item) {
        skipped += 1;
        continue;
      }
      listed.push(item);
      if (ref && !agents.has(ref)) loose.add(item.id);
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
    }
    onProgress(found.length);
    const next = parsed.next.trim();
    if (await copilotPageIsKnown(ask, context, listed, 'copilot.microsoft.com') || !next) {
      hitCap = false;
      break;
    }
    if (used.has(next) || !copilotListUrl(next)) {
      more = true;
      hitCap = false;
      break;
    }
    used.add(next);
    cursor = next;
    await pause();
  }
  if (readLegacy && hitCap) more = true;
  // Stamp the retired consumer list before the other hosts are appended.
  if (readLegacy) await stampCopilotHost(ask, context, found, 0, 'copilot.microsoft.com');
  // copilot.com and Microsoft 365 are different hosts. A miss on the retired list does not skip them.
  const shell = await appendShellHistories(ask, agents, found, seen, loose, onProgress, context);
  skipped += shell.skipped;
  if (shell.more) more = true;
  for (const note of shell.notes) annotate(found, note);
  // A current host that answered, even with no rows, is the list. A sign-in note has to be returned,
  // not thrown away under the retired endpoint's error.
  if (failure && !slowed(failure) && (shell.answered || shell.notes.length)) failure = null;
  if (loose.size) {
    const one = loose.size === 1;
    annotate(
      found,
      `${loose.size} chat${one ? '' : 's'} started in a Copilot agent the agent list did not name, so ${one ? 'it was' : 'they were'} not filed under an agent`,
    );
  }
  if (context.copilotAgentsIncomplete) {
    annotate(found, 'the agent list was incomplete, so a chat may not be filed under its agent');
  }
  if (skipped) {
    annotate(found, `${skipped} Copilot chats had an id Orbiter cannot store, so they were not indexed`);
    more = true;
  }
  if (more) {
    if (failure && slowed(failure)) markThrottled(found);
    markIncomplete(annotate(
      found,
      failure && slowed(failure)
        ? `Copilot asked to slow down (${failure.message}), so later chats were not indexed`
        : `listed ${found.length} and stopped while Copilot still had another page, so later chats were not indexed`,
    ));
  } else if (failure) {
    markIncomplete(annotate(found, `could not finish the Copilot chat list (${failure.message}), so later chats were not indexed`));
  }
  if (!found.length && failure) throw failure;
  return found;
}
