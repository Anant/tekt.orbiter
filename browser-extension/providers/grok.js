// grok.com: projects, the bot roster and chats.

import { annotate, describe, isThrottleError, keepRead, markIncomplete, markThrottled, newContext, pageIsKnown, pause, rethrowCancel, retryWithBackoff, SAFETY_PAGES, stampAccount, title, toMillis } from './shared.js';

/**
 * grok.com pages with `pageToken` / `nextPageToken`. Cookies only: the same-origin session, no
 * Authorization header. A request that fails is tried once more with `x-xai-request-id`, because
 * the page sends that header and a session has not shown which headers are required.
 */
const GROK_PAGE = 60;
/** The page size the grok.com sidebar asks for. A full page with no token is read again, larger. */
const GROK_PROJECT_PAGE = 50;
const GROK_PROJECT_PAGE_MAX = 200;

/** `grok-project-` plus the id has to fit the 64-character id the service stores. */
const GROK_WORKSPACE_ID = 51;
/** `grok-bot-` is shorter, so the agent id can be longer and still fit. */
const GROK_BOT_ID = 55;
/**
 * The sidebar's bot socket. Cookies only. The page appends `uid` from the signed-in
 * session when it has one; without it the hub does not answer this account's roster.
 * The id is a query parameter and is redacted in the report. It is not stored.
 */
export const GROK_BOT_URL = 'wss://grok.com/ws/bot/';
const GROK_USER_URL = 'https://grok.com/rest/auth/get-user';
/** Sent when the socket opens, before any roster request. The page sends this shape. */
export const GROK_ROSTER_HELLO = { protocol_version: '1.0.0', kind: 'bot_client' };

/**
 * One frame from `wss://grok.com/ws/bot/`. The hello ack carries `connection_id`; the roster
 * answer carries the jsonrpc id. A ping is answered and is not the roster. Anything else waits.
 */
export function grokRosterStep(frame, sent) {
  if (!frame || typeof frame !== 'object') return { send: null, done: null, sent, error: null };
  if (frame.method === 'ping') {
    const ts = typeof frame.ts_ms === 'number' ? frame.ts_ms : Date.now();
    return { send: { method: 'pong', ts_ms: ts }, done: null, sent, error: null };
  }
  if (Object.prototype.hasOwnProperty.call(frame, 'connection_id') && !sent) {
    return {
      send: { jsonrpc: '2.0', id: '1', method: 'bot.roster', params: {} },
      done: null,
      sent: true,
      error: null,
    };
  }
  if (String(frame.id ?? '') === '1' && ('result' in frame || 'error' in frame)) {
    if (frame.error) return { send: null, done: null, sent, error: 'grok.com refused the bot list.' };
    return { send: null, done: frame.result, sent, error: null };
  }
  return { send: null, done: null, sent, error: null };
}

function grokId(value, limit = 59) {
  return typeof value === 'string' && value.length >= 1 && value.length <= limit && /^[A-Za-z0-9-]+$/.test(value)
    ? value
    : '';
}

function grokSlowed(failure) {
  return isThrottleError(failure);
}

function grokRequestId() {
  const id = globalThis.crypto?.randomUUID?.();
  return typeof id === 'string' && id ? id : '';
}

async function grokAsk(ask, url) {
  try {
    return await ask(url);
  } catch (failure) {
    rethrowCancel(failure);
    if (grokSlowed(failure)) throw failure;
    const id = grokRequestId();
    if (!id) throw failure;
    return ask(url, { 'x-xai-request-id': id });
  }
}

function grokWorkspaceUrl(shared, pageSize, token) {
  const url = new URL(shared ? 'https://grok.com/rest/workspaces/shared' : 'https://grok.com/rest/workspaces');
  url.searchParams.set('pageSize', String(pageSize));
  url.searchParams.set('orderBy', 'ORDER_BY_LAST_USE_TIME');
  // Shared workspaces are a different path. The sidebar does not send `kind` there.
  if (!shared) url.searchParams.set('kind', 'WORKSPACE_KIND_ALL');
  if (token) url.searchParams.set('pageToken', token);
  return url.href;
}

function grokChatUrl(workspaceId, token, botAgentId) {
  const url = new URL('https://grok.com/rest/app-chat/conversations');
  url.searchParams.set('pageSize', String(GROK_PAGE));
  if (workspaceId) url.searchParams.set('workspaceId', workspaceId);
  if (botAgentId) url.searchParams.set('botAgentId', botAgentId);
  if (token) url.searchParams.set('pageToken', token);
  return url.href;
}

/**
 * A workspace is a project. The bundle's workspace kinds are UNSPECIFIED, IMAGINE,
 * IMAGINE_ALL, UNIFIED, and ALL — none of them is a bot. Do not guess from
 * conversationStarters, isPublic, or kind.
 */
function grokProject(row) {
  const raw = grokId(row?.workspaceId, GROK_WORKSPACE_ID);
  if (!raw || row?.shareDecision === 'SHARE_DECISION_REJECTED') return null;
  return {
    id: `grok-project-${raw}`,
    type: 'project',
    provider: 'grok',
    title: title(row.name, 'Project'),
    url: `https://grok.com/project/${raw}`,
    updated: toMillis(row.lastUseTime ?? row.createTime),
  };
}

async function grokStampList(ask, context, found) {
  const accountId = await grokAccountId(ask, context);
  for (const item of found) stampGrok(item, accountId);
  return found;
}

/** Stamped here because an automatic import saves the page before the walk is over. */
async function grokPageIsKnown(ask, context, items) {
  if (context?.savePage && items.length) await grokStampList(ask, context, items);
  return pageIsKnown(context, items);
}

async function grokWorkspaceList(ask, shared, onProgress, context) {
  const found = [];
  const seen = new Set();
  const used = new Set();
  let pageSize = GROK_PROJECT_PAGE;
  let token = '';
  let raised = false;
  let more = false;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const payload = await grokAsk(ask, grokWorkspaceUrl(shared, pageSize, token));
    const rows = Array.isArray(payload?.workspaces) ? payload.workspaces : null;
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    if (rows.length && rows.every(row => !grokId(row?.workspaceId, GROK_WORKSPACE_ID))) {
      throw Error(`could not find a workspace id in that response (it held: ${describe(rows[0])}).`);
    }
    const listed = [];
    for (const row of rows) {
      const item = grokProject(row);
      if (item) listed.push(item);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
    }
    onProgress(found.length);
    if (await grokPageIsKnown(ask, context, listed)) return { found, more: false };
    const next = typeof payload?.nextPageToken === 'string' ? payload.nextPageToken : '';
    if (next && !used.has(next)) {
      used.add(next);
      token = next;
      more = true;
      await pause();
      continue;
    }
    // Eleven rows and no token means the list ended. A full page and no token may be a cap.
    if (!next && rows.length >= pageSize && !raised && pageSize < GROK_PROJECT_PAGE_MAX) {
      raised = true;
      pageSize = GROK_PROJECT_PAGE_MAX;
      token = '';
      used.clear();
      found.length = 0;
      seen.clear();
      more = false;
      continue;
    }
    // A repeated token is not proof the list ended. A short page with no token is.
    more = Boolean(next) || (rows.length >= pageSize && pageSize >= GROK_PROJECT_PAGE_MAX);
    break;
  }
  return { found, more };
}

export async function grokProjects(ask, onProgress, context = newContext()) {
  context.grokProjects ??= [];
  // Stays set if this throws. The chat sweep must not delete chats from a workspace
  // this read never reached, including one that belongs to another signed-in session.
  context.grokProjectsIncomplete = true;
  let own = { found: [], more: false };
  let shared = { found: [], more: false };
  let ownFailure = null;
  let sharedFailure = null;
  try {
    own = await grokWorkspaceList(ask, false, onProgress, context);
  } catch (failure) {
    rethrowCancel(failure);
    ownFailure = failure;
  }
  // A throttle stops the walk. Any other failure of one list still reads the other.
  if (!grokSlowed(ownFailure) && !context.savePage) {
    try {
      shared = await grokWorkspaceList(ask, true, count => onProgress(own.found.length + count));
    } catch (failure) {
      rethrowCancel(failure);
      sharedFailure = failure;
    }
  }
  const seen = new Set();
  const found = [];
  for (const item of [...own.found, ...shared.found]) {
    if (seen.has(item.id)) continue;
    seen.add(item.id);
    found.push(item);
    const raw = item.id.slice('grok-project-'.length);
    if (!context.grokProjects.includes(raw)) context.grokProjects.push(raw);
  }
  if (own.more || shared.more) {
    annotate(found, `listed ${found.length} and stopped while grok.com still had another page, so later projects were not indexed`);
  }
  if (ownFailure) {
    annotate(found, `could not read your Grok projects (${ownFailure.message}), so what they hold was not indexed`);
  }
  if (sharedFailure) {
    annotate(found, `could not read shared projects (${sharedFailure.message}), so what they hold was not indexed`);
  }
  const stopped = own.more || shared.more || ownFailure || sharedFailure;
  context.grokProjectsIncomplete = Boolean(stopped);
  if (grokSlowed(ownFailure) || grokSlowed(sharedFailure)) markThrottled(found);
  if (stopped) markIncomplete(found);
  if (grokSlowed(ownFailure) || (ownFailure && sharedFailure)) throw ownFailure ?? sharedFailure;
  return grokStampList(ask, context, found);
}

/**
 * The sidebar's Bots section. `bot.roster` on `wss://grok.com/ws/bot/`, after the hello ack.
 * A hidden row is the one the sidebar does not show. A group is not a bot page. The link is
 * `/bot/{agentId}`. Prompt text is not on this roster; nothing past the name and the time is kept.
 */
function grokBot(row) {
  if (row?.hiddenFromSidebar === true || row?.isGroup === true) return null;
  const raw = grokId(row?.agentId, GROK_BOT_ID);
  if (!raw) return null;
  return {
    id: `grok-bot-${raw}`,
    type: 'project',
    provider: 'grok',
    title: title(row.name, 'Bot'),
    url: `https://grok.com/bot/${raw}`,
    updated: toMillis(row.lastTurnAt),
    tags: ['bot'],
  };
}

/** `userId` only. The rest of the account row (email, name, image) is not kept. */
function grokSessionUserId(payload) {
  return grokId(payload?.userId, 80) || grokId(payload?.user?.userId, 80);
}

/** One get-user read per import. A miss leaves the id empty, and a sweep then deletes nothing. */
async function grokAccountId(ask, context) {
  if (typeof context?.grokAccountId === 'string' && context.grokAccountId) return context.grokAccountId;
  let userId = '';
  try {
    userId = grokSessionUserId(await grokAsk(ask, GROK_USER_URL));
  } catch (failure) {
    rethrowCancel(failure);
    if (grokSlowed(failure)) throw failure;
  }
  if (context) context.grokAccountId = userId;
  return userId;
}

function stampGrok(item, accountId) {
  return stampAccount(item, accountId);
}

/** The socket the sidebar opens. A missing id is the bare path, which an older session still answers. */
export function grokBotSocketUrl(userId) {
  const url = new URL(GROK_BOT_URL);
  const id = grokId(userId, 80);
  if (id) url.searchParams.set('uid', id);
  return url.href;
}

async function grokRosterRows(ask, url) {
  const payload = await retryWithBackoff(() => ask(url), {
    shouldRetry: failure => failure?.noResponse === true && !grokSlowed(failure),
  });
  const rows = Array.isArray(payload?.agents) ? payload.agents : null;
  if (!rows) throw Error(`could not find a bot list in that response (it held: ${describe(payload)}).`);
  if (rows.length && rows.every(row => !grokId(row?.agentId, GROK_BOT_ID))) {
    throw Error(`could not find a bot id in that response (it held: ${describe(rows[0])}).`);
  }
  return rows;
}

export async function grokBots(ask, onProgress, context = newContext()) {
  context.grokBots ??= [];
  context.grokHiddenBots ??= [];
  // Stays set if this throws. A roster that never answered is not the whole set.
  context.grokBotsIncomplete = true;
  let userId = '';
  try {
    userId = await grokAccountId(ask, context);
  } catch (failure) {
    rethrowCancel(failure);
    // A throttle stops the walk. Any other miss still tries the socket the page used to open.
    if (grokSlowed(failure)) throw failure;
  }
  let rows;
  try {
    rows = await grokRosterRows(ask, userId ? grokBotSocketUrl(userId) : GROK_BOT_URL);
  } catch (failure) {
    rethrowCancel(failure);
    if (grokSlowed(failure) || !userId) throw failure;
    // The uid the account row named was refused. The bare socket is the older path.
    rows = await grokRosterRows(ask, GROK_BOT_URL);
  }
  const found = [];
  const seen = new Set();
  for (const row of rows) {
    if (row?.hiddenFromSidebar === true && row?.isGroup !== true) {
      const hidden = grokId(row?.agentId, GROK_BOT_ID);
      if (hidden && !context.grokHiddenBots.includes(hidden)) context.grokHiddenBots.push(hidden);
    }
    const item = grokBot(row);
    if (!item || seen.has(item.id)) continue;
    seen.add(item.id);
    found.push(item);
    const raw = item.id.slice('grok-bot-'.length);
    if (!context.grokBots.includes(raw)) context.grokBots.push(raw);
  }
  onProgress(found.length);
  context.grokBotsIncomplete = false;
  for (const item of found) stampGrok(item, userId);
  await pageIsKnown(context, found);
  return found;
}

/** The workspace a conversation row names. The filtered list puts it on `workspaceId`. */
function grokWorkspaceRef(row) {
  const direct = grokId(row?.workspaceId, GROK_WORKSPACE_ID);
  if (direct) return direct;
  if (!Array.isArray(row?.workspaces)) return '';
  for (const entry of row.workspaces) {
    const id = grokId(typeof entry === 'string' ? entry : (entry?.workspaceId ?? entry?.id), GROK_WORKSPACE_ID);
    if (id) return id;
  }
  return '';
}

function grokChat(row, projectId) {
  const raw = grokId(row?.conversationId);
  if (!raw) return null;
  const item = {
    id: `grok-${raw}`,
    type: 'chat',
    provider: 'grok',
    title: title(row.title, 'Saved conversation'),
    url: `https://grok.com/c/${raw}`,
    updated: toMillis(row.modifyTime ?? row.createTime),
  };
  if (projectId) item.projectId = projectId;
  return item;
}

/**
 * Walks one conversation list. `workspaceId` set asks for the chats inside that project.
 * Only an id, a title, and timestamps are kept. A message body on the row is ignored.
 */
async function grokChatPages(ask, workspaceId, projectFor, onProgress, found, seen, botAgentId = '', context = null) {
  const used = new Set();
  let token = '';
  let more = false;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const payload = await grokAsk(ask, grokChatUrl(workspaceId, token, botAgentId));
    const rows = Array.isArray(payload?.conversations) ? payload.conversations : null;
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    const listed = [];
    for (const row of rows) {
      const projectId = projectFor(row);
      const item = grokChat(row, projectId);
      if (!item) continue;
      listed.push(item);
      const existing = seen.get(item.id);
      if (existing) {
        const incomingBot = typeof item.projectId === 'string' && item.projectId.startsWith('grok-bot-');
        const heldBot = typeof existing.projectId === 'string' && existing.projectId.startsWith('grok-bot-');
        if (incomingBot && !heldBot) existing.projectId = item.projectId;
        else if (!existing.projectId && item.projectId) existing.projectId = item.projectId;
        continue;
      }
      seen.set(item.id, item);
      found.push(item);
    }
    onProgress(found.length);
    if (await grokPageIsKnown(ask, context, listed)) return false;
    const next = typeof payload?.nextPageToken === 'string' ? payload.nextPageToken : '';
    // No token is the end. The same token again is not, so the read stays unfinished.
    if (!next) {
      more = false;
      break;
    }
    if (used.has(next)) {
      more = true;
      break;
    }
    used.add(next);
    token = next;
    more = true;
    await pause();
  }
  return more;
}

export async function grokChats(ask, onProgress, context = newContext()) {
  const found = [];
  const seen = new Map();
  const known = new Set(context.grokProjects ?? []);
  const knownBots = new Set(context.grokBots ?? []);
  const looseBots = new Set();
  const projectFor = row => {
    const bot = grokId(row?.botAgentId, GROK_BOT_ID);
    const chat = grokId(row?.conversationId);
    if (bot && knownBots.has(bot)) return `grok-bot-${bot}`;
    if (bot && chat && !looseBots.has(chat)) looseBots.add(chat);
    const raw = grokWorkspaceRef(row);
    return raw && known.has(raw) ? `grok-project-${raw}` : '';
  };
  let more;
  try {
    more = await grokChatPages(ask, '', projectFor, onProgress, found, seen, '', context);
  } catch (failure) {
    // The id the project read already found. Asking again here would follow a 429 with another request.
    for (const item of found) stampGrok(item, context.grokAccountId);
    throw keepRead(failure, found);
  }
  if (context.savePage) return found;
  let projectMore = false;
  let projectFailure = null;
  for (const raw of known) {
    try {
      const again = await grokChatPages(
        ask,
        raw,
        () => `grok-project-${raw}`,
        onProgress,
        found,
        seen,
      );
      projectMore = projectMore || again;
    } catch (failure) {
      rethrowCancel(failure);
      // One project refusing must not drop the chats the main list already read.
      // A throttle stops the walk instead of asking for every remaining workspace.
      projectFailure = failure;
      if (grokSlowed(failure)) break;
    }
  }
  let botMore = false;
  let botFailure = null;
  // Query bot conversations per agentId rather than kind=CONVERSATION_KIND_BOT (which returns 400).
  const hiddenBots = new Set(context.grokHiddenBots ?? []);
  const botIds = [...new Set([...knownBots, ...hiddenBots])];
  for (const botId of botIds) {
    try {
      const botProjectFor = row => {
        const listed = grokId(row?.botAgentId, GROK_BOT_ID);
        if (listed && knownBots.has(listed)) return `grok-bot-${listed}`;
        if (listed || grokWorkspaceRef(row)) return projectFor(row);
        if (knownBots.has(botId)) return `grok-bot-${botId}`;
        return projectFor(row);
      };
      const again = await grokChatPages(ask, '', botProjectFor, onProgress, found, seen, botId);
      botMore = botMore || again;
    } catch (failure) {
      rethrowCancel(failure);
      botFailure = failure;
      if (grokSlowed(failure)) break;
      // If the endpoint rejects botAgentId with 400, stop after recording the first 400 body.
      if (/came back as 400\b/.test(String(failure?.message ?? ''))) break;
    }
  }
  if (looseBots.size) {
    const one = looseBots.size === 1;
    annotate(
      found,
      `${looseBots.size} chat${one ? '' : 's'} started in a Grok bot the bot list did not name, so ${one ? 'it was' : 'they were'} not filed under a bot`,
    );
  }
  if (context.grokProjectsIncomplete) {
    markIncomplete(annotate(
      found,
      'the project list was incomplete, so chats that appear only inside an unread workspace were not indexed',
    ));
  }
  if (more || projectMore || botMore) {
    markIncomplete(annotate(
      found,
      `listed ${found.length} and stopped while grok.com still had another page, so later chats were not indexed`,
    ));
  }
  if (context.grokBotsIncomplete) {
    markIncomplete(annotate(
      found,
      'the bot list was incomplete, so chats that appear only inside an unread bot were not indexed',
    ));
  }
  if (botFailure) {
    if (grokSlowed(botFailure)) markThrottled(found);
    markIncomplete(annotate(
      found,
      `could not read chats in a bot (${botFailure.message}), so what it holds was not indexed`,
    ));
  }
  if (projectFailure) {
    if (grokSlowed(projectFailure)) markThrottled(found);
    markIncomplete(annotate(
      found,
      `could not read chats in a project (${projectFailure.message}), so what it holds was not indexed`,
    ));
  }
  return grokStampList(ask, context, found);
}
