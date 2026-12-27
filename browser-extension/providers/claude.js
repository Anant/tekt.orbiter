// claude.ai: organizations, projects, Project Coordinators and chats.

import { annotate, describe, isIncomplete, isThrottled, isThrottleError, markIncomplete, markOrgGap, markThrottled, newContext, pages, pause, projectReference, rememberLinks, rethrowCancel, rowsOf, SAFETY_PAGES, slowed, stampAccount, title, toMillis } from './shared.js';

/** An organization uuid, and nothing a cookie assignment could treat as a second attribute. */
export function isClaudeOrgId(value) {
  return typeof value === 'string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value);
}

/**
 * An account usually has more than one Claude organization — a Console one alongside the claude.ai
 * one — and only some of them will serve the chat list; the rest answer 403. Picking the first was
 * the bug behind "signed-out" imports. Chat-capable organizations are tried first, then the others,
 * and every one is tried, so a team workspace is picked up as well as a personal one.
 */
async function organisations(ask) {
  const rows = rowsOf(await ask('https://claude.ai/api/organizations')) ?? [];
  const all = rows
    .filter(row => typeof row?.uuid === 'string')
    .map(row => ({
      uuid: row.uuid,
      name: typeof row.name === 'string' ? row.name : '',
      capabilities: Array.isArray(row.capabilities) ? row.capabilities : [],
    }));
  if (!all.length) throw Error('could not read your Claude account. Open claude.ai and try again.');
  const chatty = all.filter(entry => entry.capabilities.includes('chat'));
  const rest = all.filter(entry => !entry.capabilities.includes('chat'));
  return [...chatty, ...rest];
}

/** The name in the import summary. Not a conversation title, and not the uuid. */
function orgLabel(org) {
  const name = org?.name?.replace(/\s+/g, ' ').trim() ?? '';
  if (!name) return 'Unnamed organization';
  return name.length > 80 ? `${name.slice(0, 79)}…` : name;
}

/**
 * A 401/403 from one organization. The session itself is fine when another organization answered.
 * "did not return JSON" is the shape a refusal takes when the body is a login page.
 */
function orgRefused(failure) {
  return /sign in|signed out|came back as 403|did not return JSON/i.test(String(failure?.message ?? ''));
}

/** Retries one organization with the header claude.ai sends for the organization in the path. */
function withOrgHeader(ask, uuid) {
  return (url, headers, body) => ask(url, { ...headers, 'x-organization-uuid': uuid }, body);
}

/**
 * One attempt, on its own pages. A retry must not reuse ids the previous attempt already
 * counted: `pages` stops when a full page adds nothing new, so a second walk of offset 0
 * would never ask for the offset that refused.
 */
async function orgAttempt(askForOrg, org, read) {
  const batch = [];
  try {
    await read(org, batch, new Set(), askForOrg);
    return { ok: true, batch, failure: null };
  } catch (failure) {
    rethrowCancel(failure);
    return { ok: false, batch, failure };
  }
}

function mergeOrg(found, seen, batch) {
  for (const item of batch) {
    if (!item?.id || seen.has(item.id)) continue;
    seen.add(item.id);
    found.push(item);
  }
  if (isIncomplete(batch)) markIncomplete(found);
}

/**
 * Reads one organization. A refusal is retried with `x-organization-uuid`, then once more after
 * the caller switches `lastActiveOrg` to this organization. claude.ai authorizes the chat list
 * for the active organization; a team organization the account can open otherwise answers 403
 * while the personal one reads cleanly. Each try starts at offset 0. Only a try that finishes
 * is the list. A try that dies mid-page is kept only as a gap, so those missing rows are not swept.
 */
async function tryOrg(ask, org, read, found, seen) {
  const attempts = [];
  const take = async (askForOrg) => {
    const attempt = await orgAttempt(askForOrg, org, read);
    attempts.push(attempt);
    if (attempt.ok) {
      mergeOrg(found, seen, attempt.batch);
      return null;
    }
    return attempt.failure;
  };
  const unfinished = failure => {
    const longest = attempts.reduce((best, item) => (item.batch.length > best.batch.length ? item : best), attempts[0]);
    if (longest?.batch.length) mergeOrg(found, seen, longest.batch);
    return Object.assign(failure, { partial: Boolean(longest?.batch.length) });
  };
  const first = await take(ask);
  if (!first) return null;
  if (slowed(first) || !orgRefused(first)) return unfinished(first);
  const headerFailure = await take(withOrgHeader(ask, org.uuid));
  if (!headerFailure) return null;
  if (slowed(headerFailure) || !orgRefused(headerFailure)) return unfinished(headerFailure);
  let switched = false;
  if (typeof ask.activateOrg === 'function' && isClaudeOrgId(org.uuid)) {
    try {
      switched = (await ask.activateOrg(org.uuid)) === true;
    } catch (failure) {
      rethrowCancel(failure);
      switched = false;
    }
  }
  if (!switched) return unfinished(Object.assign(headerFailure, { switched: false }));
  // The cookie alone, then the cookie and the header. A header the server rejects
  // must not hide a switch that would have answered.
  const cookieFailure = await take(ask);
  if (!cookieFailure) return null;
  if (slowed(cookieFailure) || !orgRefused(cookieFailure)) return unfinished(cookieFailure);
  const again = await take(withOrgHeader(ask, org.uuid));
  if (!again) return null;
  if (slowed(again)) return unfinished(again);
  return unfinished(Object.assign(again, { switched: true }));
}

/** The label and whether another import could read it. Kept off the saved rows. */
function accountOf(org, failure) {
  const empty = orgRefused(failure) && !org.capabilities.includes('chat');
  return { name: orgLabel(org), retry: !empty };
}

function rememberAccounts(list, entries) {
  const accounts = Array.isArray(list.accounts) ? [...list.accounts] : [];
  for (const entry of entries) {
    if (!entry?.name || accounts.some(item => item.name === entry.name && item.retry === entry.retry)) continue;
    accounts.push({ name: entry.name, retry: entry.retry === true });
  }
  Object.defineProperty(list, 'accounts', { value: accounts, writable: true, configurable: true });
  return list;
}

function orgNote(org, failure) {
  const name = orgLabel(org);
  if (!orgRefused(failure)) {
    return `could not read ${name} (${failure.message}), so what it holds was not indexed`;
  }
  // No chat capability, and the active-organization retry still refused: this is the Console
  // organization. It has no claude.ai chats. Saying "sign in" here sent people to a session that works.
  if (!org.capabilities.includes('chat')) return `${name} has no claude.ai chats, so it was not indexed`;
  if (failure?.switched) {
    return `could not read ${name} after switching the active organization, so what it holds was not indexed`;
  }
  return `could not read ${name}, so what it holds was not indexed`;
}

/**
 * Runs one read per organization and keeps whatever answers. A refusal stays on that organization:
 * it must not mark a finished sibling list incomplete, which is what turned a Console 403 into
 * "the list stopped early". A chat-capable organization that still refuses is a gap, so a sweep
 * cannot delete chats that may live only there.
 */
async function eachOrganisation(ask, onProgress, read) {
  const found = [];
  const seen = new Set();
  const failed = [];
  try {
    for (const org of await organisations(ask)) {
      const failure = await tryOrg(ask, org, read, found, seen);
      if (!failure) {
        onProgress(found.length);
        continue;
      }
      if (slowed(failure)) {
        if (!found.length) throw failure;
        markThrottled(markIncomplete(annotate(found, failure.message)));
        return found;
      }
      failed.push({ org, failure });
      // Rows kept from a page that later refused are not the end of that organization.
      if (failure.partial) markIncomplete(found);
    }
  } finally {
    if (typeof ask.finishOrg === 'function') {
      try {
        await ask.finishOrg();
      } catch {
        // Putting the previous organization back is best-effort. The lists are already in hand.
      }
    }
  }
  if (!found.length && failed.length) {
    const unexpected = failed.find(item => !orgRefused(item.failure));
    if (unexpected) throw unexpected.failure;
    const chatFailed = failed.filter(item => item.org.capabilities.includes('chat'));
    const named = chatFailed.length ? chatFailed : failed;
    const names = named.map(item => orgLabel(item.org)).join(', ');
    const error = Error(!chatFailed.length
      ? `${names} ${named.length === 1 ? 'has' : 'have'} no claude.ai chats.`
      : `could not read ${names}.`);
    // The sentence cannot be split back into labels: a name may contain a comma or parentheses.
    error.accounts = named.map(item => accountOf(item.org, item.failure));
    throw error;
  }
  for (const item of failed) {
    annotate(found, orgNote(item.org, item.failure));
    rememberAccounts(found, [accountOf(item.org, item.failure)]);
    // A Console organization has nothing to sweep away. A chat organization we could not read might.
    if (!orgRefused(item.failure) || item.org.capabilities.includes('chat')) markOrgGap(found);
  }
  return found;
}

/**
 * Stored ids cannot contain `_`. `chan_` is the coordinator id claude.ai uses; the link
 * keeps that id. A classic project uuid does not come through here.
 */
function claudeStored(raw) {
  if (typeof raw !== 'string' || !/^[A-Za-z0-9_-]{8,53}$/.test(raw)) return '';
  const id = `claude-bot-${raw.replace(/_/g, '-')}`;
  return id.length <= 64 && /^[A-Za-z0-9-]+$/.test(id) ? id : '';
}

/**
 * `is_coordinated` is the field that separates a Project Coordinator from a classic project.
 * The channel list often omits it and uses a `chan_` id instead. A classic uuid is neither.
 */
function isCoordinatorRow(row) {
  if (row?.is_coordinated === true) return true;
  if (row?.is_coordinated === false) return false;
  const id = typeof row?.id === 'string' ? row.id : '';
  const uuid = typeof row?.uuid === 'string' ? row.uuid : '';
  return id.startsWith('chan_') || uuid.startsWith('chan_');
}

function coordinatorRawId(row) {
  const id = typeof row?.id === 'string' ? row.id : '';
  const uuid = typeof row?.uuid === 'string' ? row.uuid : '';
  if (id.startsWith('chan_')) return id;
  if (uuid.startsWith('chan_')) return uuid;
  return id || uuid;
}

function claudeProjectId(reference) {
  if (typeof reference !== 'string' || !reference) return '';
  if (reference.startsWith('chan_')) return claudeStored(reference);
  return `claude-project-${reference}`;
}

/** A Project Coordinator. The channel session id and the goal text are not the title. */
function claudeCoordinator(row) {
  if (!row || row.archived_at || row.is_archived) return null;
  if (!isCoordinatorRow(row)) return null;
  const raw = coordinatorRawId(row);
  const id = claudeStored(raw);
  if (!id) return null;
  return {
    id,
    type: 'project',
    provider: 'claude',
    title: title(row.name, 'Project'),
    url: `https://claude.ai/code/project/${raw}`,
    updated: toMillis(row.updated_at ?? row.last_message_at ?? row.created_at),
    tags: ['bot'],
  };
}

function claudeProjectRow(row, context, orgUuid) {
  // Archived projects stay in the service rather than cluttering Orbiter.
  if (row?.archived_at || row?.is_archived) return null;
  const raw = coordinatorRawId(row);
  // A chan_ id was never a classic project. A uuid that later says is_coordinated keeps
  // claude-project-<uuid>: a new id would be swept in and the chats filed under the old one dropped.
  if (typeof raw === 'string' && raw.startsWith('chan_') && isCoordinatorRow(row)) {
    const item = claudeCoordinator(row);
    if (item) context?.bots?.add(item.id);
    return stampAccount(item, orgUuid);
  }
  if (typeof row?.uuid !== 'string' || !row.uuid) return null;
  const id = `claude-project-${row.uuid}`;
  rememberLinks(context, id, row);
  const item = {
    id,
    type: 'project',
    provider: 'claude',
    title: title(row.name, 'Project'),
    url: `https://claude.ai/project/${row.uuid}`,
    updated: toMillis(row.updated_at ?? row.created_at),
  };
  if (row.is_coordinated === true) {
    item.tags = ['bot'];
    context?.bots?.add(id);
  }
  return stampAccount(item, orgUuid);
}

export function claudeChats(ask, onProgress, context = newContext()) {
  return eachOrganisation(ask, onProgress, (org, found, seen, askForOrg) =>
    pages(
      askForOrg,
      `https://claude.ai/api/organizations/${org.uuid}/chat_conversations`,
      row => {
        if (typeof row?.uuid !== 'string') return null;
        const id = `claude-${row.uuid}`;
        const project = claudeProjectId(projectReference(row));
        return stampAccount({
          id,
          type: 'chat',
          provider: 'claude',
          title: title(row.name ?? row.summary, 'Saved conversation'),
          url: `https://claude.ai/chat/${row.uuid}`,
          updated: toMillis(row.updated_at ?? row.created_at),
          // Orbiter files a chat under the project it already belongs to in the service.
          projectId: project || (context.links.get(id) ?? ''),
        }, org.uuid);
      },
      onProgress,
      found,
      seen,
      context,
    ),
  );
}

/**
 * Project Coordinators are channels, not rows on the classic project list. Seen on claude.ai
 * as `GET /v1/code/channels?scope=joined`. The timeline and the session carry the conversation,
 * so neither is requested. A full page with no cursor is not the end.
 */
const CLAUDE_CHANNELS = 'https://claude.ai/v1/code/channels';
const CLAUDE_CHANNEL_PAGE = 200;

async function claudeCoordinators(ask, onProgress, found, context) {
  const seen = new Set(found.map(item => item.id));
  const used = new Set();
  let cursor = '';
  let more = false;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const url = new URL(CLAUDE_CHANNELS);
    url.searchParams.set('scope', 'joined');
    url.searchParams.set('include_archived', 'true');
    url.searchParams.set('limit', String(CLAUDE_CHANNEL_PAGE));
    if (cursor) url.searchParams.set('cursor', cursor);
    const payload = await ask(url.href);
    const rows = rowsOf(payload);
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    const kept = row => row?.archived_at || row?.is_archived || claudeCoordinator(row);
    if (rows.length && !rows.some(kept)) {
      throw Error(`could not find a project id in that response (it held: ${describe(rows[0])}).`);
    }
    for (const row of rows) {
      const item = claudeCoordinator(row);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
      context?.bots?.add(item.id);
    }
    onProgress(found.length);
    const next = typeof payload?.next_cursor === 'string' ? payload.next_cursor
      : typeof payload?.cursor === 'string' ? payload.cursor : '';
    if (!next) {
      more = rows.length >= CLAUDE_CHANNEL_PAGE;
      break;
    }
    if (used.has(next)) {
      more = true;
      break;
    }
    used.add(next);
    cursor = next;
    more = true;
    await pause();
  }
  if (more) {
    markIncomplete(annotate(
      found,
      `listed ${found.length} and stopped while claude.ai still had another page of Project Coordinators, so later ones were not indexed`,
    ));
  }
}

export async function claudeProjects(ask, onProgress, context = newContext()) {
  let found = [];
  let legacyFailure = null;
  try {
    found = await eachOrganisation(ask, onProgress, (org, batch, seen, askForOrg) =>
      pages(
        askForOrg,
        `https://claude.ai/api/organizations/${org.uuid}/projects`,
        row => claudeProjectRow(row, context, org.uuid),
        onProgress,
        batch,
        seen,
        context,
      ),
    );
  } catch (failure) {
    rethrowCancel(failure);
    if (isThrottleError(failure) || context.savePage) throw failure;
    legacyFailure = failure;
  }
  // A 429 already marked this list. Another request would keep going after the slow-down.
  if (isThrottled(found) || context.savePage) return found;
  let coordinatorFailure = null;
  try {
    await claudeCoordinators(ask, onProgress, found, context);
  } catch (failure) {
    rethrowCancel(failure);
    if (isThrottleError(failure) && !found.length) throw failure;
    coordinatorFailure = failure;
  }
  if (coordinatorFailure) {
    if (!found.length && legacyFailure) throw legacyFailure;
    if (isThrottleError(coordinatorFailure)) markThrottled(found);
    const note = `could not read Project Coordinators (${coordinatorFailure.message}), so they were not indexed`;
    if (found.length) markIncomplete(annotate(found, note));
    else annotate(found, note);
  }
  if (legacyFailure) {
    if (!found.length) throw legacyFailure;
    // Coordinators can still be on `found`. The organization labels stay with them, so a
    // Console organization is not reported as a short read of the coordinator list.
    markIncomplete(annotate(found, `could not read legacy projects (${legacyFailure.message}), so they were not indexed`));
    if (Array.isArray(legacyFailure.accounts)) rememberAccounts(found, legacyFailure.accounts);
  }
  return found;
}
