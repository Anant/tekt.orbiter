// chatgpt.com: projects and chats.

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
  const mapRow = (row, fallbackProject = '') => {
    if (typeof row?.id !== 'string') return null;
    const id = `chatgpt-${row.id}`;
    const gizmo = projectReference(row);
    const project = gizmo.startsWith('g-p-') ? `chatgpt-${gizmo}` : context.links.get(id) ?? fallbackProject;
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
  return found;
}

// The sidebar still mixes retired custom GPTs with projects. Only g-p- ids are projects.
const PROJECT_PATHS = [
  'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar',
  'https://chatgpt.com/backend-api/gizmos/bootstrap',
];

function chatgptProject(row) {
  const gizmo = row?.gizmo?.gizmo ?? row?.gizmo ?? row?.resource?.gizmo ?? row;
  const id = gizmo?.id ?? row?.id;
  if (typeof id !== 'string' || !/^g-p-[A-Za-z0-9-]{1,46}$/.test(id)) return null;
  return {
    id: `chatgpt-${id}`,
    type: 'project',
    provider: 'chatgpt',
    title: title(gizmo?.display?.name ?? gizmo?.name ?? row?.title, 'Project'),
    url: `https://chatgpt.com/g/${id}/project`,
    updated: toMillis(gizmo?.updated_at ?? row?.update_time ?? row?.updated_at),
  };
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
      const rawProject = item.id.slice('chatgpt-'.length);
      if (!context.chatgptProjects.includes(rawProject)) context.chatgptProjects.push(rawProject);
      rememberLinks(context, item.id, row);
    }
    onProgress(found.length);
    if (listed.length && await pageIsKnown(context, listed)) return false;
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
  if (!walked || (!found.length && refusal)) throw refusal;
  context.chatgptProjectsIncomplete = isIncomplete(found);
  return found;
}
