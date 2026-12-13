// copilot.microsoft.com: agents and chats.

import { annotate, describe, isIncomplete, isThrottled, markIncomplete, markThrottled, newContext, pause, SAFETY_PAGES, slowed, title, toMillis } from './shared.js';

/**
 * Consumer Copilot (copilot.microsoft.com) lists conversations at `/c/api/conversations`.
 * Public exporters describe `{ results, next }` and `?api-version=2`. A `next` value is followed
 * only when it stays on that path. Pages and notebooks are Microsoft 365 storage, not this host,
 * so they are not requested. `POST /c/api/start` creates a conversation and is not called.
 * Message bodies on a row are ignored. The list is not swept: a row does not name the account.
 */
const COPILOT_LIST = 'https://copilot.microsoft.com/c/api/conversations';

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
export function copilotChatUrl(pathname) {
  const id = copilotConversationId(pathname);
  return id ? `https://copilot.microsoft.com/chats/${id}` : '';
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

/** An agent id named on a conversation. The chat title is not that id. */
function copilotAgentRef(row) {
  const nested = row?.agent ?? row?.gpt ?? row?.customGpt ?? row?.character;
  const value = [row?.agentId, row?.gptId, row?.customGptId, row?.characterId, nested?.id, nested?.agentId]
    .find(item => typeof item === 'string' && item.trim());
  return typeof value === 'string' ? value.trim() : '';
}

function copilotChat(row, agents) {
  if (!row || typeof row !== 'object') return null;
  const raw = [row.id, row.conversationId, row.currentConversationId].find(value => typeof value === 'string' && value.trim());
  const id = copilotStored(typeof raw === 'string' ? raw.trim() : '');
  if (!id) return null;
  const item = {
    id,
    type: 'chat',
    provider: 'copilot',
    title: title(row.title, 'Saved conversation'),
    url: `https://copilot.microsoft.com/chats/${raw.trim()}`,
    updated: toMillis(row.updatedAt ?? row.continuedAt ?? row.createdAt),
  };
  const agent = copilotAgentRef(row);
  const projectId = agent && agents?.has(agent) ? copilotStored(agent, 'copilot-bot') : '';
  if (projectId) item.projectId = projectId;
  return item;
}

/**
 * Consumer Copilot agents and custom GPTs. The same host as the chat list.
 * `/c/api/agents` is tried first, then `/c/api/customgpts`. A path that is not a
 * list is not this account's roster. Instructions and message bodies are not stored.
 * The list is not swept: a row does not name the account, and a read that stopped
 * early has not seen the agents a sweep would delete.
 */
const COPILOT_AGENT_PATHS = [
  'https://copilot.microsoft.com/c/api/agents?api-version=2',
  'https://copilot.microsoft.com/c/api/customgpts?api-version=2',
];

function copilotAgentListUrl(cursor, pathname) {
  if (!cursor) return '';
  let url;
  try {
    url = new URL(cursor, 'https://copilot.microsoft.com');
  } catch {
    return '';
  }
  if (url.protocol !== 'https:' || url.hostname !== 'copilot.microsoft.com') return '';
  if (url.pathname !== pathname) return '';
  return url.href;
}

function copilotAgentPage(payload) {
  if (Array.isArray(payload)) return { rows: payload, next: '' };
  if (!payload || typeof payload !== 'object') return null;
  const rows = ['agents', 'gpts', 'customGpts', 'results', 'items', 'value'].map(key => payload[key]).find(Array.isArray);
  if (!rows) return null;
  return { rows, next: typeof payload.next === 'string' ? payload.next : '' };
}

function copilotAgent(row) {
  if (!row || typeof row !== 'object' || Array.isArray(row)) return null;
  const raw = [row.id, row.agentId, row.gptId, row.customGptId].find(value => typeof value === 'string' && value.trim());
  const id = copilotStored(typeof raw === 'string' ? raw.trim() : '', 'copilot-bot');
  if (!id) return null;
  return {
    id,
    type: 'project',
    provider: 'copilot',
    title: title(row.name ?? row.displayName ?? row.title, 'Agent'),
    url: `https://copilot.microsoft.com/agents/${raw.trim()}`,
    updated: toMillis(row.updatedAt ?? row.modifiedAt ?? row.createdAt),
    tags: ['bot'],
  };
}

async function copilotAgentPages(ask, start, onProgress, context) {
  const pathname = new URL(start).pathname;
  const found = [];
  const seen = new Set();
  const used = new Set();
  let cursor = '';
  let more = false;
  let skipped = 0;
  let hitCap = true;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const url = cursor ? copilotAgentListUrl(cursor, pathname) : start;
    if (!url) {
      more = true;
      hitCap = false;
      break;
    }
    let payload;
    try {
      payload = await ask(url);
    } catch (error) {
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
    for (const row of parsed.rows) {
      const item = copilotAgent(row);
      if (!item) {
        if (row && typeof row === 'object') skipped += 1;
        continue;
      }
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
      const raw = [row.id, row.agentId, row.gptId, row.customGptId].find(value => typeof value === 'string' && value.trim());
      if (typeof raw === 'string') context.copilotAgents.add(raw.trim());
    }
    onProgress(found.length);
    const next = parsed.next.trim();
    if (!next) {
      hitCap = false;
      break;
    }
    if (used.has(next) || !copilotAgentListUrl(next, pathname)) {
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

export async function copilotAgents(ask, onProgress, context = newContext()) {
  context.copilotAgents ??= new Set();
  // Stays set if this throws or stops early. Chats must not treat a partial roster as complete.
  context.copilotAgentsIncomplete = true;
  let failure = null;
  let result = null;
  for (const path of COPILOT_AGENT_PATHS) {
    try {
      result = await copilotAgentPages(ask, path, onProgress, context);
      failure = null;
      break;
    } catch (error) {
      if (slowed(error)) {
        context.rateLimited = true;
        throw error;
      }
      failure = error;
    }
  }
  if (!result) throw failure ?? Error('could not read Copilot agents.');
  if (isThrottled(result.found)) context.rateLimited = true;
  if (result.more) {
    markIncomplete(annotate(
      result.found,
      `listed ${result.found.length} and stopped while Copilot still had another page of agents, so later agents were not indexed`,
    ));
  }
  context.copilotAgentsIncomplete = result.more || isIncomplete(result.found);
  return result.found;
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
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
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
    for (const row of parsed.rows) {
      const ref = copilotAgentRef(row);
      const item = copilotChat(row, agents);
      if (!item) {
        skipped += 1;
        continue;
      }
      if (ref && !agents.has(ref)) loose.add(item.id);
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
    }
    onProgress(found.length);
    const next = parsed.next.trim();
    if (!next) {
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
  if (hitCap) more = true;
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
