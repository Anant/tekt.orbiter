// Reading a provider's own conversation and project lists, through the endpoints its web app uses.
//
// These are internal endpoints: undocumented, unversioned and free to change without notice. Each
// scanner is therefore defensive about response shapes and fails with a message a person can act
// on, rather than assuming a schema. Only titles, ids and timestamps are read — never message
// content — and the request rides the session already in the browser, so no credential is handled
// here.
//
// A scanner never fetches for itself: it is handed an `ask` function by the caller, which is how
// the same scan can run from the background page or from inside a tab on the provider. Every
// request it makes is recorded, so a failed import can say exactly what came back.

/** ChatGPT rejects a limit above 100, so this is the largest page both services accept. */
const PAGE = 100;
/**
 * A stop so a runaway response cannot loop forever. Paging otherwise continues until the provider
 * says the list is finished: a short page, or a cursor that is missing or repeated. Stopping at a
 * fixed 3,000 chats (30 pages) left anything past that unindexed and still reported success.
 */
const SAFETY_PAGES = 200;
/** A short wait between pages, to stay gentle on the provider. The test runner does not wait. */
const PAUSE_MS = 250;

function pause() {
  if (globalThis.process?.env?.NODE_TEST_CONTEXT) return Promise.resolve();
  return wait(PAUSE_MS);
}

/** A note about what a scan could not finish. Kept off the item list so it is never saved. */
export function annotate(list, note) {
  if (!note) return list;
  const notes = Array.isArray(list.notes) ? list.notes : [];
  notes.push(note);
  Object.defineProperty(list, 'notes', { value: notes, writable: true, configurable: true });
  return list;
}

/**
 * The read did not see the whole list. Separate from the note: a note is for the person, and not
 * every note means entries are missing. A sweep must look at this, or it deletes what it never read.
 */
export function markIncomplete(list) {
  Object.defineProperty(list, 'incomplete', { value: true, writable: true, configurable: true });
  return list;
}

export function isIncomplete(list) {
  return list?.incomplete === true;
}

/**
 * A project list is safe to delete against only when that one read reached the end.
 * ChatGPT bots ride the same response as projects. A list of only bots is not a project
 * scan: it must not stand in for one and delete projects the sidebar did not name.
 */
export function projectSweep(sweeps, list) {
  if (!sweeps || isIncomplete(list)) return null;
  if (sweeps.provider === 'chatgpt' && sweeps.type === 'project') {
    const projects = (list ?? []).filter(item => !item?.tags?.includes('bot'));
    if (!projects.length) return null;
  }
  return sweeps;
}

/** Host permissions the import needs for the apps that are on. */
export function scanOrigins(apps) {
  return [...new Set(scannersFor(apps).map(scanner => scanner.origin))];
}

export function notesOf(list) {
  return Array.isArray(list?.notes) ? [...list.notes] : [];
}

/** "Claude chats 12, Grok chats 3", for the import report. */
export function importSummary(counts) {
  if (!Array.isArray(counts) || !counts.length) return '';
  return counts.map(row => `${row.label} ${row.found}`).join(', ');
}

export const SCAN_ORIGINS = ['https://claude.ai/*', 'https://chatgpt.com/*', 'https://grok.com/*'];

/** New-chat pages. The same urls as `src/providers.mjs`. A click opens the person's own browser. */
export const NEW_CHATS = [
  { id: 'claude', name: 'Claude', url: 'https://claude.ai/new' },
  { id: 'chatgpt', name: 'ChatGPT', url: 'https://chatgpt.com/' },
  { id: 'grok', name: 'Grok', url: 'https://grok.com/' },
];

/** Same paths as `src/provider-mark.tsx`. A test fails if the two copies drift. */
export const MARKS = {
  claude: 'M12 2.4 13.7 9.1 20.6 12 13.7 14.9 12 21.6 10.3 14.9 3.4 12 10.3 9.1Z',
  chatgpt: 'M5 5.5h14a2 2 0 0 1 2 2v7.2a2 2 0 0 1-2 2H10l-4.2 3.6v-3.6H5a2 2 0 0 1-2-2V7.5a2 2 0 0 1 2-2Z',
  grok: 'M12 3.2 19.2 7.4 19.2 16.6 12 20.8 4.8 16.6 4.8 7.4Z',
  'grok-bot': 'M8 7.2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2ZM9.2 11.2h1.6v1.6H9.2ZM13.2 11.2h1.6v1.6H13.2Z',
};

/** Shown on an import report. These lists have not been observed, so nothing is requested. */
export const NOT_INDEXED = 'Not indexed: Grok projects, Grok Bot, and Claude bots. No list or bot field has been observed.';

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

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));

/** Keys these services have been seen to hold their lists under, most likely first. */
const LIST_KEYS = ['items', 'data', 'conversations', 'projects', 'results', 'chat_conversations'];

/**
 * Finds the list inside a response whose shape we do not control. Returns null when there is no
 * array to be found, which the caller turns into a message naming what did arrive.
 */
export function rowsOf(payload) {
  if (Array.isArray(payload)) return payload;
  if (!payload || typeof payload !== 'object') return null;
  for (const key of LIST_KEYS) {
    if (Array.isArray(payload[key])) return payload[key];
  }
  const nested = Object.values(payload)
    .find(value => Array.isArray(value) && value.every(entry => entry && typeof entry === 'object'));
  return nested ?? null;
}

function describe(payload) {
  if (payload === null || payload === undefined) return 'nothing';
  if (Array.isArray(payload)) return 'an empty list';
  if (typeof payload !== 'object') return typeof payload;
  const keys = Object.keys(payload);
  return keys.length ? keys.slice(0, 8).join(', ') : 'an empty object';
}

/**
 * What a response held, for the report a person can hand back when an import goes wrong. Field
 * *names* only, never a value: naming the keys of the first row is what a wrong mapping needs, and
 * it cannot carry anything someone wrote in a conversation.
 */
export function held(data) {
  const rows = rowsOf(data);
  const shape = Array.isArray(data)
    ? `array(${data.length})`
    : data === undefined
      ? 'not JSON'
      : data === null || typeof data !== 'object'
        ? String(data)
        : Object.keys(data).slice(0, 8).join('|') || 'empty object';
  const first = rows?.find(row => row && typeof row === 'object');
  return first ? `${shape} rows:{${Object.keys(first).slice(0, 14).join('|')}}` : shape;
}

/**
 * Turns a transport — one GET reported as `{ status, data }`, never throwing for an HTTP status —
 * into the `ask` a scanner uses. It records every request for the import report, and turns a status
 * into a sentence that says what to do about it.
 */
export function asker(transport, trace, signIn) {
  return async (url, headers) => {
    const { status, data } = await transport(url, headers);
    trace.push({ url: url.replace(/^https:\/\/[^/]+/, ''), status, held: held(data) });
    if (status === 401 || status === 403) throw Error(signIn);
    if (status === 429) throw Error('that service asked us to slow down. Try again in a minute.');
    if (status < 200 || status >= 300) throw Error(`that request came back as ${status}.`);
    if (data === undefined) throw Error('that request did not return JSON. Open the service and sign in.');
    return data;
  };
}

/**
 * The project a conversation row says it belongs to. Claude names it `project_uuid`; ChatGPT ties a
 * conversation to a project through the gizmo it was started in. Both have been spelt more than one
 * way, so every known name is tried and the first that holds a string wins.
 */
function projectReference(row) {
  const candidates = [
    row?.project_uuid,
    row?.project_id,
    row?.project?.uuid,
    row?.project?.id,
    row?.gizmo_id,
    row?.conversation_origin?.gizmo_id,
    row?.conversation_origin?.id,
  ];
  return candidates.find(value => typeof value === 'string' && value) ?? '';
}

/** Keys a project row has been seen to carry its own conversations under. */
const CONVERSATION_KEYS = ['conversations', 'recent_conversations', 'items'];

/**
 * Remembers which project a conversation belongs to when the *project* row is the one that says so,
 * rather than the conversation. The projects of each service are read before its chats, so by the
 * time a chat is mapped the answer is already here.
 */
function rememberLinks(context, projectId, row) {
  for (const key of CONVERSATION_KEYS) {
    const list = row?.[key] ?? row?.gizmo?.[key];
    if (!Array.isArray(list)) continue;
    for (const entry of list) {
      const id = typeof entry === 'string' ? entry : (entry?.id ?? entry?.conversation_id);
      if (typeof id === 'string' && id) context.links.set(`chatgpt-${id}`, projectId);
    }
  }
}

/** A fresh set of cross-list findings for one import. */
export const newContext = () => ({ links: new Map(), bots: new Set() });

/** Accepts an ISO string or epoch seconds, which the two services use interchangeably. */
function toMillis(value) {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return Math.round(value > 1e12 ? value : value * 1000);
  }
  const parsed = Date.parse(value ?? '');
  return Number.isFinite(parsed) ? parsed : Date.now();
}

function title(value, fallback) {
  const text = typeof value === 'string' ? value.trim() : '';
  return text || fallback;
}

/**
 * Walks an offset-paged list until the provider returns a short page. A full page of nothing new
 * means the endpoint ignored `offset` and is repeating itself. Hitting the safety cap while the
 * page was still full is reported; those later entries were not indexed.
 */
async function pages(ask, url, map, onProgress, into, seen) {
  const joiner = url.includes('?') ? '&' : '?';
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const offset = page * PAGE;
    const payload = await ask(`${url}${joiner}limit=${PAGE}&offset=${offset}`);
    const rows = rowsOf(payload);
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    let fresh = 0;
    for (const row of rows) {
      const item = map(row);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      into.push(item);
      fresh += 1;
    }
    onProgress(into.length);
    if (rows.length < PAGE || !fresh) return into;
    await pause();
  }
  return markIncomplete(annotate(
    into,
    `listed ${into.length} and stopped while the service still returned a full page, so later entries were not indexed`,
  ));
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
      capabilities: Array.isArray(row.capabilities) ? row.capabilities : [],
    }));
  if (!all.length) throw Error('could not read your Claude account. Open claude.ai and try again.');
  const chatty = all.filter(entry => entry.capabilities.includes('chat'));
  const rest = all.filter(entry => !entry.capabilities.includes('chat'));
  return [...chatty, ...rest];
}

/**
 * Runs one read per organization and keeps whatever answers. A 403 from an organization that
 * cannot serve this list is expected, not a failure; only every organization refusing is.
 */
async function eachOrganisation(ask, onProgress, read) {
  const found = [];
  const seen = new Set();
  const refusals = [];
  for (const org of await organisations(ask)) {
    try {
      await read(org.uuid, found, seen);
      onProgress(found.length);
    } catch (failure) {
      refusals.push(failure);
    }
  }
  if (!found.length && refusals.length) throw refusals[0];
  if (refusals.length) {
    // The workspace name stays out of the report. Copy import report pastes this note.
    const which = refusals.length === 1 ? '1 workspace' : `${refusals.length} workspaces`;
    const why = refusals[0]?.message ? ` (${refusals[0].message})` : '';
    markIncomplete(annotate(found, `could not read ${which}${why}, so what they hold was not indexed`));
  }
  return found;
}

function claudeChats(ask, onProgress, context = newContext()) {
  return eachOrganisation(ask, onProgress, (uuid, found, seen) =>
    pages(
      ask,
      `https://claude.ai/api/organizations/${uuid}/chat_conversations`,
      row => {
        if (typeof row?.uuid !== 'string') return null;
        const id = `claude-${row.uuid}`;
        const project = projectReference(row);
        return {
          id,
          type: 'chat',
          provider: 'claude',
          title: title(row.name ?? row.summary, 'Saved conversation'),
          url: `https://claude.ai/chat/${row.uuid}`,
          updated: toMillis(row.updated_at ?? row.created_at),
          // Orbiter files a chat under the project it already belongs to in the service.
          projectId: project ? `claude-project-${project}` : (context.links.get(id) ?? ''),
        };
      },
      onProgress,
      found,
      seen,
    ),
  );
}

function claudeProjects(ask, onProgress, context = newContext()) {
  return eachOrganisation(ask, onProgress, (uuid, found, seen) =>
    pages(
      ask,
      `https://claude.ai/api/organizations/${uuid}/projects`,
      // Archived projects stay in the service rather than cluttering Orbiter.
      row => {
        if (typeof row?.uuid !== 'string' || row.archived_at || row.is_archived) return null;
        const id = `claude-project-${row.uuid}`;
        rememberLinks(context, id, row);
        return {
          id,
          type: 'project',
          provider: 'claude',
          title: title(row.name, 'Project'),
          url: `https://claude.ai/project/${row.uuid}`,
          updated: toMillis(row.updated_at ?? row.created_at),
        };
      },
      onProgress,
      found,
      seen,
    ),
  );
}

/** ChatGPT's own list endpoints are signed with the token its web app holds for the session. */
async function chatgptHeaders(ask) {
  const session = await ask('https://chatgpt.com/api/auth/session');
  const token = session?.accessToken;
  if (!token) throw Error('open chatgpt.com, sign in, and try again.');
  return { Authorization: `Bearer ${token}` };
}

async function chatgptChats(ask, onProgress, context = newContext()) {
  const headers = await chatgptHeaders(ask);
  const signed = (url, extra) => ask(url, { ...headers, ...extra });
  const looseIds = new Set();
  const found = await pages(
    signed,
    'https://chatgpt.com/backend-api/conversations?order=updated',
    row => {
      if (typeof row?.id !== 'string') return null;
      const id = `chatgpt-${row.id}`;
      const gizmo = projectReference(row);
      // A project gizmo files the chat under that project. A custom bot files it only when the
      // project list already named that bot — a gizmo id on its own is not a second request.
      const botId = isCustomGizmo(gizmo) ? `chatgpt-${gizmo}` : '';
      let project = '';
      if (gizmo.startsWith('g-p-')) project = `chatgpt-${gizmo}`;
      else if (botId && context.bots?.has(botId)) project = botId;
      else project = context.links.get(id) ?? '';
      if (!project && botId) looseIds.add(id);
      return {
        id,
        type: 'chat',
        provider: 'chatgpt',
        title: title(row.title, 'Saved conversation'),
        url: `https://chatgpt.com/c/${row.id}`,
        updated: toMillis(row.update_time ?? row.create_time),
        projectId: project,
      };
    },
    onProgress,
    [],
    new Set(),
  );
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
 * accepted. A gizmo id that does not start `g-p-` is a custom bot already in that same response,
 * saved as a project with a bot tag. Anything else is left out. If none of the paths answers,
 * the import says so instead of quietly skipping them.
 */
const PROJECT_PATHS = [
  'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar',
  'https://chatgpt.com/backend-api/gizmos/bootstrap',
];
const GIZMO_ID = /^g-[A-Za-z0-9-]{1,48}$/;

function isCustomGizmo(id) {
  return typeof id === 'string' && GIZMO_ID.test(id) && !id.startsWith('g-p-');
}

function chatgptProject(row) {
  const gizmo = row?.gizmo?.gizmo ?? row?.gizmo ?? row;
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

async function chatgptProjects(ask, onProgress, context = newContext()) {
  const headers = await chatgptHeaders(ask);
  const seen = new Set();
  const found = [];
  let refusal = null;
  for (const path of PROJECT_PATHS) {
    try {
      // This list is cursor-paged, not offset-paged: reading only the first page is why an earlier
      // import found five projects and stopped. A cursor that is missing or repeated is the end.
      // A new cursor is another page, even when this page added nothing.
      let cursor = '';
      const used = new Set();
      let more = false;
      for (let page = 0; page < SAFETY_PAGES; page += 1) {
        const joiner = path.includes('?') ? '&' : '?';
        const payload = await ask(cursor ? `${path}${joiner}cursor=${encodeURIComponent(cursor)}` : path, headers);
        for (const row of rowsOf(payload) ?? []) {
          const item = chatgptProject(row);
          if (!item || seen.has(item.id)) continue;
          seen.add(item.id);
          found.push(item);
          if (item.tags?.includes('bot')) context.bots?.add(item.id);
          rememberLinks(context, item.id, row);
        }
        onProgress(found.length);
        // A new cursor means the list is not finished, even when this page added no projects.
        const next = typeof payload?.cursor === 'string' ? payload.cursor : '';
        if (!next || used.has(next)) {
          more = false;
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
          `listed ${found.length} and stopped while ChatGPT still had another page, so later projects were not indexed`,
        ));
      }
      if (found.length) return found;
    } catch (failure) {
      refusal ??= failure;
    }
  }
  if (refusal) throw refusal;
  return found;
}

/**
 * grok.com pages its history with `pageToken` / `nextPageToken`, not offset. The page size is the
 * one the grok.com app itself asks for. Only the conversation id, title and timestamps are read.
 * No project list and no bot field have been observed, so neither is requested. A response that
 * is not the conversation list fails here rather than being mined for some other array.
 */
const GROK_PAGE = 60;

function grokConversationId(value) {
  return typeof value === 'string' && /^[A-Za-z0-9-]{1,59}$/.test(value) ? value : '';
}

async function grokChats(ask, onProgress) {
  const found = [];
  const seen = new Set();
  const used = new Set();
  let token = '';
  let more = false;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const url = token
      ? `https://grok.com/rest/app-chat/conversations?pageSize=${GROK_PAGE}&pageToken=${encodeURIComponent(token)}`
      : `https://grok.com/rest/app-chat/conversations?pageSize=${GROK_PAGE}`;
    const payload = await ask(url);
    const rows = Array.isArray(payload?.conversations) ? payload.conversations : null;
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    for (const row of rows) {
      const raw = grokConversationId(row?.conversationId);
      if (!raw) continue;
      const id = `grok-${raw}`;
      if (seen.has(id)) continue;
      seen.add(id);
      found.push({
        id,
        type: 'chat',
        provider: 'grok',
        title: title(row.title, 'Saved conversation'),
        url: `https://grok.com/c/${raw}`,
        updated: toMillis(row.modifyTime ?? row.createTime),
      });
    }
    onProgress(found.length);
    // An advancing token is another page, even when this one was only duplicates or filtered rows.
    const next = typeof payload?.nextPageToken === 'string' ? payload.nextPageToken : '';
    if (!next || used.has(next)) {
      more = false;
      break;
    }
    used.add(next);
    token = next;
    more = true;
    await pause();
  }
  if (more) {
    markIncomplete(annotate(
      found,
      `listed ${found.length} and stopped while grok.com still had another page, so later chats were not indexed`,
    ));
  }
  return found;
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
    id: 'grok-chats',
    provider: 'grok',
    confirm: 'grok',
    label: 'Grok chats',
    origin: 'https://grok.com/*',
    home: 'https://grok.com/',
    signIn: 'Open grok.com, sign in, and try again.',
    scan: grokChats,
  },
];
