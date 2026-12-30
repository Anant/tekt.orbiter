// chatgpt.com: projects, custom GPTs and chats.

import { accountKey, annotate, describe, isIncomplete, isThrottleError, keepRead, markIncomplete, markThrottled, newContext, pageIsKnown, pages, pause, projectReference, rememberLinks, rethrowCancel, rowsOf, SAFETY_PAGES, stampAccount, title, toMillis } from './shared.js';

/** ChatGPT's own list endpoints are signed with the token its web app holds for the session. */
async function chatgptSession(ask) {
  const session = await ask('https://chatgpt.com/api/auth/session');
  const token = session?.accessToken;
  if (!token) throw Error('open chatgpt.com, sign in, and try again.');
  // account.id is the workspace. user.id is the fallback when that field is missing.
  const accountId = accountKey(session?.account?.id) || accountKey(session?.user?.id);
  return { headers: { Authorization: `Bearer ${token}` }, accountId };
}

async function walkChatgptProjectChats(ask, rawProject, headers, mapRow, found, seen, onProgress) {
  const path = `https://chatgpt.com/backend-api/gizmos/${encodeURIComponent(rawProject)}/conversations`;
  let cursor = '';
  const used = new Set();
  let more = false;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const payload = await ask(cursor ? `${path}?cursor=${encodeURIComponent(cursor)}` : path, headers);
    const rows = rowsOf(payload);
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    for (const row of rows) {
      const item = mapRow(row, `chatgpt-${rawProject}`);
      if (!item) continue;
      if (seen.has(item.id)) {
        const existing = found.find(entry => entry.id === item.id);
        if (existing && !existing.projectId) existing.projectId = `chatgpt-${rawProject}`;
        continue;
      }
      seen.add(item.id);
      found.push(item);
    }
    onProgress(found.length);
    const next = typeof payload?.cursor === 'string' ? payload.cursor : '';
    if (!next || used.has(next)) {
      more = Boolean(next);
      break;
    }
    used.add(next);
    cursor = next;
    more = true;
    await pause();
  }
  return more;
}

export async function chatgptChats(ask, onProgress, context = newContext()) {
  const session = await chatgptSession(ask);
  context.chatgptAccountId = session.accountId;
  const headers = session.headers;
  const signed = (url, extra) => ask(url, { ...headers, ...extra });
  const looseIds = new Set();
  const mapRow = (row, fallbackProject = '') => {
    if (typeof row?.id !== 'string') return null;
    const id = `chatgpt-${row.id}`;
    const gizmo = projectReference(row);
    // A project gizmo files the chat under that project. A custom bot files it only when the
    // project list already named that bot — a gizmo id on its own is not a second request.
    const botId = isCustomGizmo(gizmo) ? `chatgpt-${gizmo}` : '';
    let project = '';
    if (gizmo.startsWith('g-p-')) project = `chatgpt-${gizmo}`;
    else if (botId && context.bots?.has(botId)) project = botId;
    else project = context.links.get(id) ?? fallbackProject;
    if (!project && botId) looseIds.add(id);
    return stampAccount({
      id,
      type: 'chat',
      provider: 'chatgpt',
      title: title(row.title, 'Saved conversation'),
      url: `https://chatgpt.com/c/${row.id}`,
      updated: toMillis(row.update_time ?? row.create_time),
      projectId: project,
    }, context.chatgptAccountId);
  };
  const found = [];
  const seen = new Set();
  try {
    await pages(
      signed,
      'https://chatgpt.com/backend-api/conversations?order=updated',
      row => mapRow(row),
      onProgress,
      found,
      seen,
      context,
    );
  } catch (failure) {
    throw keepRead(failure, found);
  }
  if (context.savePage) return found;
  // Conversations created inside a ChatGPT Project (g-p-*) are not always on the main list.
  let projectMore = false;
  let projectFailure = null;
  for (const rawProject of context.chatgptProjects ?? []) {
    try {
      const again = await walkChatgptProjectChats(ask, rawProject, headers, mapRow, found, seen, onProgress);
      projectMore = projectMore || again;
    } catch (failure) {
      rethrowCancel(failure);
      if (isThrottleError(failure)) {
        markThrottled(markIncomplete(annotate(found, failure.message)));
        return found;
      }
      projectFailure = failure;
    }
  }
  if (context.chatgptProjectsIncomplete) {
    markIncomplete(annotate(
      found,
      'the project list was incomplete, so chats that appear only inside an unread project were not indexed',
    ));
  }
  if (projectMore) {
    markIncomplete(annotate(
      found,
      `listed ${found.length} and stopped while ChatGPT still had another page of project chats, so later chats were not indexed`,
    ));
  }
  if (projectFailure) {
    markIncomplete(annotate(
      found,
      `could not read chats in a ChatGPT project (${projectFailure.message}), so what it holds was not indexed`,
    ));
  }
  const looseBots = looseIds.size;
  if (looseBots) {
    const one = looseBots === 1;
    annotate(found, `${looseBots} chat${one ? '' : 's'} started in a custom bot the project list did not name, so ${one ? 'it was' : 'they were'} not filed under a bot`);
  }
  return found;
}

/**
 * ChatGPT projects are gizmos whose ids begin `g-p-`, listed by the same endpoint the sidebar uses.
 * No public source documents it, so more than one known path is tried and only `g-p-` ids are
 * accepted. A gizmo id that does not start `g-p-` is a custom bot. The sidebar mixes some of
 * those in with projects. The rest are on the mine list the GPT page calls, read into this same
 * scan so a project sweep cannot drop them. Anything else is left out. Instructions on a gizmo
 * are not read. If none of the paths answers, the import says so instead of quietly skipping them.
 */
const PROJECT_PATHS = [
  'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar',
  'https://chatgpt.com/backend-api/gizmos/bootstrap',
];
const GPT_PATHS = [
  'https://chatgpt.com/backend-api/gizmos/discovery/mine',
  'https://chatgpt.com/public-api/gizmos/discovery/mine',
];
const GIZMO_ID = /^g-[A-Za-z0-9-]{1,48}$/;

function isCustomGizmo(id) {
  return typeof id === 'string' && GIZMO_ID.test(id) && !id.startsWith('g-p-');
}

function chatgptProject(row) {
  const gizmo = row?.gizmo?.gizmo ?? row?.gizmo ?? row?.resource?.gizmo ?? row;
  const id = gizmo?.id ?? row?.id;
  if (typeof id !== 'string' || !GIZMO_ID.test(id)) return null;
  const bot = isCustomGizmo(id);
  if (!bot && !id.startsWith('g-p-')) return null;
  const item = {
    id: `chatgpt-${id}`,
    type: 'project',
    provider: 'chatgpt',
    title: title(gizmo?.display?.name ?? gizmo?.name ?? row?.title, bot ? 'Bot' : 'Project'),
    url: bot ? `https://chatgpt.com/g/${id}` : `https://chatgpt.com/g/${id}/project`,
    updated: toMillis(gizmo?.updated_at ?? row?.update_time ?? row?.updated_at),
  };
  if (bot) item.tags = ['bot'];
  return item;
}

function stampChatgpt(item, context) {
  return stampAccount(item, context?.chatgptAccountId);
}

/** The mine list nests its rows under `list`. The sidebar puts them on the payload. */
function gizmoPage(payload) {
  const nested = payload?.list;
  const page = nested && typeof nested === 'object' && !Array.isArray(nested) ? nested : payload;
  const rows = rowsOf(page);
  if (!rows) return null;
  return { rows, cursor: typeof page?.cursor === 'string' ? page.cursor : '' };
}

/**
 * Cursor-paged, not offset-paged: reading only the first page is why an earlier import found
 * five projects and stopped. A missing cursor is the end. The same cursor again is not — the
 * list did not move on, so a sweep would delete what the unread page still holds. A new cursor
 * is another page, even when this page added nothing.
 */
async function walkGizmos(ask, path, headers, found, seen, onProgress, context) {
  let cursor = '';
  const used = new Set();
  let more = false;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const joiner = path.includes('?') ? '&' : '?';
    const payload = await ask(cursor ? `${path}${joiner}cursor=${encodeURIComponent(cursor)}` : path, headers);
    const parsed = gizmoPage(payload);
    if (!parsed) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    const listed = [];
    for (const row of parsed.rows) {
      const item = stampChatgpt(chatgptProject(row), context);
      if (item) listed.push(item);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
      if (item.tags?.includes('bot')) {
        context.bots?.add(item.id);
      } else if (item.id.startsWith('chatgpt-g-p-')) {
        const rawProject = item.id.slice('chatgpt-'.length);
        context.chatgptProjects ??= [];
        if (!context.chatgptProjects.includes(rawProject)) context.chatgptProjects.push(rawProject);
      }
      rememberLinks(context, item.id, row);
    }
    onProgress(found.length);
    if (await pageIsKnown(context, listed)) return false;
    const next = parsed.cursor;
    if (!next || used.has(next)) {
      more = Boolean(next);
      break;
    }
    used.add(next);
    cursor = next;
    more = true;
    await pause();
  }
  return more;
}

/** A 429 stops the walk. Rows already read are kept and marked so the next list is not asked for. */
function throttledList(found, failure) {
  if (!isThrottleError(failure)) return false;
  if (!found.length) throw failure;
  markThrottled(markIncomplete(annotate(found, failure.message)));
  return true;
}

export async function chatgptProjects(ask, onProgress, context = newContext()) {
  context.chatgptProjects ??= [];
  context.chatgptProjectsIncomplete = true;
  const session = await chatgptSession(ask);
  context.chatgptAccountId = session.accountId;
  const headers = session.headers;
  const seen = new Set();
  const found = [];
  let refusal = null;
  let walked = false;
  let projectHit = false;
  for (const path of PROJECT_PATHS) {
    try {
      const more = await walkGizmos(ask, path, headers, found, seen, onProgress, context);
      walked = true;
      if (more) {
        markIncomplete(annotate(
          found,
          `listed ${found.length} and stopped while ChatGPT still had another page, so later projects were not indexed`,
        ));
      }
      if (found.some(item => !item.tags?.includes('bot'))) projectHit = true;
      // A page of only bots is still this path's list. The next path is the fallback
      // for when this one named nothing, not a second copy of the same sidebar.
      if (found.length || context.savePage) break;
    } catch (failure) {
      rethrowCancel(failure);
      if (throttledList(found, failure)) return found;
      refusal ??= failure;
    }
  }
  if (context.savePage) {
    if (!walked) throw refusal;
    return found;
  }
  let botFailure = null;
  let botWalked = false;
  for (const path of GPT_PATHS) {
    try {
      const more = await walkGizmos(ask, path, headers, found, seen, onProgress, context);
      botWalked = true;
      if (more) {
        markIncomplete(annotate(
          found,
          `listed ${found.length} and stopped while ChatGPT still had another page of custom GPTs, so later bots were not indexed`,
        ));
      }
      botFailure = null;
      break;
    } catch (failure) {
      rethrowCancel(failure);
      if (throttledList(found, failure)) return found;
      botFailure = failure;
    }
  }
  if (botFailure && (found.length || walked)) {
    markIncomplete(annotate(
      found,
      `could not read custom GPTs (${botFailure.message}), so bots the project list did not name were not indexed`,
    ));
  }
  // A fallback that answered after an earlier path refused is the list. A refusal with
  // no project row is not: bots from the mine list must not stand in and delete projects.
  if (!projectHit && refusal) {
    if (!found.length) throw refusal;
    markIncomplete(annotate(found, `could not read ChatGPT projects (${refusal.message}), so they were not indexed`));
  }
  if (!found.length && botFailure && !botWalked) throw botFailure;
  context.chatgptProjectsIncomplete = isIncomplete(found);
  return found;
}
