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

/** A real 429. Separate from the note text, so a workspace named "slow down" is not a throttle. */
export function markThrottled(list) {
  Object.defineProperty(list, 'throttled', { value: true, writable: true, configurable: true });
  return list;
}

export function isThrottled(list) {
  return list?.throttled === true;
}

/** The 429 we throw. A workspace name in some other sentence is not this. */
export function throttleError(message = 'that service asked us to slow down. Try again in a minute.') {
  const error = Error(message);
  error.throttled = true;
  return error;
}

export function isThrottleError(failure) {
  if (failure?.throttled === true) return true;
  const message = String(failure?.message ?? '');
  return message.includes('asked us to slow down') || message.includes('asked to slow down');
}

/**
 * One Claude organization refused while another was read to the end. The finished pages are not
 * "stopped early". A sweep still must not run: the refused organization may hold chats of its own.
 */
export function markOrgGap(list) {
  Object.defineProperty(list, 'orgGap', { value: true, writable: true, configurable: true });
  return list;
}

export function hasOrgGap(list) {
  return list?.orgGap === true;
}

/** An organization uuid, and nothing a cookie assignment could treat as a second attribute. */
export function isClaudeOrgId(value) {
  return typeof value === 'string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value);
}

/**
 * A project list is safe to delete against only when that one read reached the end.
 * ChatGPT bots ride the project scan: some in the sidebar response, the rest from the
 * custom-GPT list. A list of only bots is not a project scan, so it must not stand in
 * for one and delete projects the sidebar did not name. Claude Project Coordinators are
 * tagged bot on the Claude project scan. A coordinator read that fails marks that scan
 * incomplete, so the sweep does not run.
 */
export function projectSweep(sweeps, list) {
  if (!sweeps || isIncomplete(list) || hasOrgGap(list)) return null;
  if (sweeps.provider === 'chatgpt' && sweeps.type === 'project') {
    const projects = (list ?? []).filter(item => !item?.tags?.includes('bot'));
    if (!projects.length) return null;
  }
  return sweeps;
}

/** Host permissions the import needs for the apps that are on. */
export function scanOrigins(apps) {
  const origins = scannersFor(apps).map(scanner => scanner.origin);
  // https does not cover the bot socket. The Import button asks for both.
  if (origins.includes('https://grok.com/*')) origins.push('wss://grok.com/*');
  // M365 Copilot lives on a separate host from consumer Copilot (#170, #171).
  if (origins.includes('https://copilot.microsoft.com/*')) origins.push('https://m365.cloud.microsoft/*');
  return [...new Set(origins)];
}

export function notesOf(list) {
  return Array.isArray(list?.notes) ? [...list.notes] : [];
}

/** "Claude chats 12, Grok chats 3", for the import report. */
export function importSummary(counts) {
  if (!Array.isArray(counts) || !counts.length) return '';
  return counts.map(row => `${row.label} ${row.found}`).join(', ');
}

export const SCAN_ORIGINS = ['https://claude.ai/*', 'https://chatgpt.com/*', 'https://grok.com/*', 'wss://grok.com/*', 'https://gemini.google.com/*', 'https://copilot.microsoft.com/*', 'https://m365.cloud.microsoft/*'];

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

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));

/** Retries transient failures (such as a cold-start socket no-response) with backoff. */
export async function retryWithBackoff(fn, { delays = [400, 1200], shouldRetry = () => true, sleep } = {}) {
  const customSleep = typeof sleep === 'function';
  const sleeper = customSleep ? sleep : wait;
  const waits = !customSleep && globalThis.process?.env?.NODE_TEST_CONTEXT ? delays.map(() => 0) : delays;
  let lastError;
  for (let attempt = 0; attempt <= waits.length; attempt += 1) {
    try {
      return await fn(attempt);
    } catch (failure) {
      lastError = failure;
      if (attempt >= waits.length || !shouldRetry(failure, attempt)) throw failure;
      const delay = waits[attempt];
      if (delay > 0) await sleeper(delay);
    }
  }
  throw lastError;
}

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
 * The path stored in the copied import report. A Grok workspace id and a project-list page
 * token are private identifiers, so those query values are not what gets pasted. A chat page
 * token stays: that cursor was already in the chat trace before projects were imported.
 */
/**
 * Short, redacted API error summary for HTTP 400 diagnostics (#171).
 * Only reads structured JSON error fields and strips UUIDs, emails, and opaque tokens
 * so raw response bodies or session values never enter the shareable import report.
 */
export function errorDetail(data) {
  const clean = value => String(value ?? '')
    .replace(/\s+/g, ' ')
    .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi, 'redacted')
    .replace(/\b[^\s@]+@[^\s@]+\.[^\s@]+\b/g, 'redacted')
    .replace(/\bBearer\s+\S+/gi, 'Bearer redacted')
    .replace(/\b[A-Za-z0-9_-]{24,}\b/g, 'redacted')
    .trim();
  if (data && typeof data === 'object' && !Array.isArray(data)) {
    const code = data.code ?? data.error?.code;
    const msg = typeof data.message === 'string' ? data.message
      : typeof data.error === 'string' ? data.error
        : typeof data.error?.message === 'string' ? data.error.message
          : typeof data.detail === 'string' ? data.detail : '';
    const extra = Array.isArray(data.details)
      ? data.details
        .map(entry => (typeof entry === 'string' ? entry : (entry?.message ?? entry?.reason ?? '')))
        .filter(Boolean)
        .slice(0, 2)
        .join('; ')
      : '';
    const parts = [];
    if (code !== undefined && code !== null && clean(code)) parts.push(clean(code));
    if (clean(msg)) parts.push(clean(msg));
    if (clean(extra)) parts.push(clean(extra));
    const joined = parts.join(': ');
    if (joined) return joined.length > 180 ? `${joined.slice(0, 179)}…` : joined;
  }
  return '';
}

function reportedUrl(url) {
  const bare = url.replace(/^[a-z]+:\/\/[^/]+/i, '');
  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    return bare;
  }
  const workspaceList = parsed.pathname === '/rest/workspaces' || parsed.pathname === '/rest/workspaces/shared';
  const hideWorkspace = parsed.searchParams.has('workspaceId');
  const hideBotAgent = parsed.hostname === 'grok.com' && parsed.searchParams.has('botAgentId');
  const hideCursor = workspaceList && parsed.searchParams.has('pageToken');
  // f.sid is the Gemini page session. `at` is the batchexecute token. Neither belongs in a paste.
  const hideSid = parsed.hostname === 'gemini.google.com' && parsed.searchParams.has('f.sid');
  const hideAt = parsed.hostname === 'gemini.google.com' && parsed.searchParams.has('at');
  // The Copilot continuation cursor is an account-specific token, same as a Grok page token.
  // Agent lists page the same way. api-version is not a secret.
  const copilotList = parsed.hostname === 'copilot.microsoft.com'
    && (parsed.pathname === '/c/api/conversations' || parsed.pathname === '/c/api/agents' || parsed.pathname === '/c/api/customgpts');
  const hideCopilot = copilotList && [...parsed.searchParams.keys()].some(key => key !== 'api-version');
  // The bot socket's uid is the session user id. It is not a title and does not belong in a paste.
  const hideGrokUid = parsed.hostname === 'grok.com' && parsed.searchParams.has('uid');
  // The channel page cursor is an account token, same as a Grok page token.
  const hideChannel = parsed.hostname === 'claude.ai' && parsed.pathname === '/v1/code/channels'
    && parsed.searchParams.has('cursor');
  // A ChatGPT gizmo cursor is the same kind of token. Chat lists page by offset, not cursor.
  const hideGizmo = parsed.hostname === 'chatgpt.com' && parsed.searchParams.has('cursor');
  const hideChatgptProject = parsed.hostname === 'chatgpt.com' && /^\/backend-api\/gizmos\/[^/]+\/conversations$/.test(parsed.pathname);
  if (!hideWorkspace && !hideBotAgent && !hideCursor && !hideSid && !hideAt && !hideCopilot && !hideChannel && !hideGizmo && !hideGrokUid && !hideChatgptProject) return bare;
  if (hideWorkspace) parsed.searchParams.set('workspaceId', 'redacted');
  if (hideBotAgent) parsed.searchParams.set('botAgentId', 'redacted');
  if (hideCursor) parsed.searchParams.set('pageToken', 'redacted');
  if (hideSid) parsed.searchParams.set('f.sid', 'redacted');
  if (hideAt) parsed.searchParams.set('at', 'redacted');
  if (hideGrokUid) parsed.searchParams.set('uid', 'redacted');
  if (hideCopilot) {
    for (const key of [...parsed.searchParams.keys()]) {
      if (key !== 'api-version') parsed.searchParams.set(key, 'redacted');
    }
  }
  if (hideChannel || hideGizmo) parsed.searchParams.set('cursor', 'redacted');
  const pathname = hideChatgptProject ? '/backend-api/gizmos/redacted/conversations' : parsed.pathname;
  const query = parsed.searchParams.toString();
  return `${pathname}${query ? `?${query}` : ''}`;
}

/**
 * Turns a transport — one request reported as `{ status, data, text }`, never throwing for an HTTP
 * status — into the `ask` a scanner uses. A third argument is a POST body. Gemini's page is HTML
 * and its list is a batchexecute frame, so those are parsed here before the report is written:
 * the report keeps field names, and the session token never reaches it. It records every request,
 * and turns a status into a sentence that says what to do about it.
 */
export function asker(transport, trace, signIn) {
  const ask = async (url, headers, body) => {
    let response;
    try {
      response = await transport(url, headers, body);
    } catch (failure) {
      if (failure && typeof failure === 'object' && failure.noResponse !== false) {
        failure.noResponse = true;
      }
      // A socket that never answers still has to show up in the copied report.
      trace.push({ url: reportedUrl(url), status: 0, held: 'no response' });
      throw failure;
    }
    const status = response?.status;
    let data = response?.data;
    if (data === undefined && typeof response?.text === 'string') {
      data = geminiPage(response.text) ?? batchEnvelope(response.text) ?? undefined;
    }
    // Log structured, redacted error detail only for HTTP 400 (#171); other errors keep field names only.
    const detail = status === 400 ? errorDetail(data) : '';
    trace.push({ url: reportedUrl(url), status, held: detail ? `${held(data)} (${detail})` : held(data) });
    if (status === 401 || status === 403) throw Error(signIn);
    if (status === 429) throw throttleError();
    if (status < 200 || status >= 300) {
      throw Error(detail ? `that request came back as ${status} (${detail}).` : `that request came back as ${status}.`);
    }
    if (data === undefined) throw Error('that request did not return JSON. Open the service and sign in.');
    return data;
  };
  // The Claude retry sets the active organization, then reads again through this same ask.
  if (typeof transport?.activateOrg === 'function') ask.activateOrg = transport.activateOrg;
  if (typeof transport?.finishOrg === 'function') ask.finishOrg = transport.finishOrg;
  return ask;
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
    row?.conversation_template_id,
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
    const raw = row?.[key] ?? row?.gizmo?.[key];
    const list = Array.isArray(raw) ? raw : rowsOf(raw);
    if (!Array.isArray(list)) continue;
    for (const entry of list) {
      const id = typeof entry === 'string' ? entry : (entry?.id ?? entry?.conversation_id);
      if (typeof id === 'string' && id) context.links.set(`chatgpt-${id}`, projectId);
    }
  }
}

/** A fresh set of cross-list findings for one import. */
export const newContext = () => ({
  links: new Map(),
  bots: new Set(),
  chatgptProjects: [],
  grokProjects: [],
  grokBots: [],
  grokHiddenBots: [],
  geminiGems: new Set(),
  copilotAgents: new Set(),
});

/** The lists one scan attempt has filed, copied so a later attempt can be discarded. */
export function snapshotContext(context) {
  return {
    links: new Map(context?.links ?? []),
    bots: new Set(context?.bots ?? []),
    chatgptProjects: [...(context?.chatgptProjects ?? [])],
    chatgptProjectsIncomplete: context?.chatgptProjectsIncomplete === true,
    grokProjects: [...(context?.grokProjects ?? [])],
    grokProjectsIncomplete: context?.grokProjectsIncomplete === true,
    grokBots: [...(context?.grokBots ?? [])],
    grokHiddenBots: [...(context?.grokHiddenBots ?? [])],
    grokBotsIncomplete: context?.grokBotsIncomplete === true,
    geminiGems: new Set(context?.geminiGems ?? []),
    geminiGemsIncomplete: context?.geminiGemsIncomplete === true,
    geminiSession: context?.geminiSession,
    copilotAgents: new Set(context?.copilotAgents ?? []),
    copilotAgentsIncomplete: context?.copilotAgentsIncomplete === true,
    rateLimited: context?.rateLimited === true,
  };
}

/** Puts a snapshot back. A failed page retry must not leave the worker's flags changed. */
export function restoreContext(context, saved) {
  context.links.clear();
  for (const [id, project] of saved.links) context.links.set(id, project);
  context.bots.clear();
  for (const id of saved.bots) context.bots.add(id);
  context.chatgptProjects = saved.chatgptProjects;
  context.chatgptProjectsIncomplete = saved.chatgptProjectsIncomplete;
  context.grokProjects = saved.grokProjects;
  context.grokProjectsIncomplete = saved.grokProjectsIncomplete;
  context.grokBots = saved.grokBots;
  context.grokHiddenBots = saved.grokHiddenBots;
  context.grokBotsIncomplete = saved.grokBotsIncomplete;
  context.geminiGems = saved.geminiGems;
  context.geminiGemsIncomplete = saved.geminiGemsIncomplete;
  context.geminiSession = saved.geminiSession;
  context.copilotAgents = saved.copilotAgents;
  context.copilotAgentsIncomplete = saved.copilotAgentsIncomplete;
  context.rateLimited = saved.rateLimited;
}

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
  let offset = 0;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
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
    if (!rows.length || !fresh) return into;
    // Some endpoints cap the returned page size below PAGE or filter rows out of a slice while
    // reporting a larger `total`. Respect the server's `limit` and `total` so paging does not stop early.
    const step = typeof payload?.limit === 'number' && Number.isInteger(payload.limit) && payload.limit > 0 && payload.limit < PAGE
      ? payload.limit
      : PAGE;
    const total = typeof payload?.total === 'number' && Number.isFinite(payload.total) && payload.total >= 0
      ? payload.total
      : null;
    offset += step;
    if (total !== null) {
      if (offset >= total) return into;
    } else if (rows.length < step) {
      return into;
    }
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
    } catch {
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
    if (!chatFailed.length) {
      throw Error(`${names} ${named.length === 1 ? 'has' : 'have'} no claude.ai chats.`);
    }
    throw Error(`could not read ${names}.`);
  }
  for (const item of failed) {
    annotate(found, orgNote(item.org, item.failure));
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

function claudeProjectRow(row, context) {
  // Archived projects stay in the service rather than cluttering Orbiter.
  if (row?.archived_at || row?.is_archived) return null;
  const raw = coordinatorRawId(row);
  // A chan_ id was never a classic project. A uuid that later says is_coordinated keeps
  // claude-project-<uuid>: a new id would be swept in and the chats filed under the old one dropped.
  if (typeof raw === 'string' && raw.startsWith('chan_') && isCoordinatorRow(row)) {
    const item = claudeCoordinator(row);
    if (item) context?.bots?.add(item.id);
    return item;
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
  return item;
}

function claudeChats(ask, onProgress, context = newContext()) {
  return eachOrganisation(ask, onProgress, (org, found, seen, askForOrg) =>
    pages(
      askForOrg,
      `https://claude.ai/api/organizations/${org.uuid}/chat_conversations`,
      row => {
        if (typeof row?.uuid !== 'string') return null;
        const id = `claude-${row.uuid}`;
        const project = claudeProjectId(projectReference(row));
        return {
          id,
          type: 'chat',
          provider: 'claude',
          title: title(row.name ?? row.summary, 'Saved conversation'),
          url: `https://claude.ai/chat/${row.uuid}`,
          updated: toMillis(row.updated_at ?? row.created_at),
          // Orbiter files a chat under the project it already belongs to in the service.
          projectId: project || (context.links.get(id) ?? ''),
        };
      },
      onProgress,
      found,
      seen,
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

async function claudeProjects(ask, onProgress, context = newContext()) {
  let found = [];
  let legacyFailure = null;
  try {
    found = await eachOrganisation(ask, onProgress, (org, batch, seen, askForOrg) =>
      pages(
        askForOrg,
        `https://claude.ai/api/organizations/${org.uuid}/projects`,
        row => claudeProjectRow(row, context),
        onProgress,
        batch,
        seen,
      ),
    );
  } catch (failure) {
    if (isThrottleError(failure)) throw failure;
    legacyFailure = failure;
  }
  // A 429 already marked this list. Another request would keep going after the slow-down.
  if (isThrottled(found)) return found;
  let coordinatorFailure = null;
  try {
    await claudeCoordinators(ask, onProgress, found, context);
  } catch (failure) {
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
    markIncomplete(annotate(found, `could not read legacy projects (${legacyFailure.message}), so they were not indexed`));
  }
  return found;
}

/** ChatGPT's own list endpoints are signed with the token its web app holds for the session. */
async function chatgptHeaders(ask) {
  const session = await ask('https://chatgpt.com/api/auth/session');
  const token = session?.accessToken;
  if (!token) throw Error('open chatgpt.com, sign in, and try again.');
  return { Authorization: `Bearer ${token}` };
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

async function chatgptChats(ask, onProgress, context = newContext()) {
  const headers = await chatgptHeaders(ask);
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
    return {
      id,
      type: 'chat',
      provider: 'chatgpt',
      title: title(row.title, 'Saved conversation'),
      url: `https://chatgpt.com/c/${row.id}`,
      updated: toMillis(row.update_time ?? row.create_time),
      projectId: project,
    };
  };
  const found = [];
  const seen = new Set();
  await pages(
    signed,
    'https://chatgpt.com/backend-api/conversations?order=updated',
    row => mapRow(row),
    onProgress,
    found,
    seen,
  );
  // Conversations created inside a ChatGPT Project (g-p-*) are not always on the main list.
  let projectMore = false;
  let projectFailure = null;
  for (const rawProject of context.chatgptProjects ?? []) {
    try {
      const again = await walkChatgptProjectChats(ask, rawProject, headers, mapRow, found, seen, onProgress);
      projectMore = projectMore || again;
    } catch (failure) {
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
    for (const row of parsed.rows) {
      const item = chatgptProject(row);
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

async function chatgptProjects(ask, onProgress, context = newContext()) {
  context.chatgptProjects ??= [];
  context.chatgptProjectsIncomplete = true;
  const headers = await chatgptHeaders(ask);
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
      if (found.length) break;
    } catch (failure) {
      if (throttledList(found, failure)) return found;
      refusal ??= failure;
    }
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

async function grokWorkspaceList(ask, shared, onProgress) {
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
    for (const row of rows) {
      const item = grokProject(row);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      found.push(item);
    }
    onProgress(found.length);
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

async function grokProjects(ask, onProgress, context = newContext()) {
  context.grokProjects ??= [];
  // Stays set if this throws. The chat sweep must not delete chats from a workspace
  // this read never reached, including one that belongs to another signed-in session.
  context.grokProjectsIncomplete = true;
  let own = { found: [], more: false };
  let shared = { found: [], more: false };
  let ownFailure = null;
  let sharedFailure = null;
  try {
    own = await grokWorkspaceList(ask, false, onProgress);
  } catch (failure) {
    ownFailure = failure;
  }
  // A throttle stops the walk. Any other failure of one list still reads the other.
  if (!grokSlowed(ownFailure)) {
    try {
      shared = await grokWorkspaceList(ask, true, count => onProgress(own.found.length + count));
    } catch (failure) {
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
  return found;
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

async function grokBots(ask, onProgress, context = newContext()) {
  context.grokBots ??= [];
  context.grokHiddenBots ??= [];
  // Stays set if this throws. A roster that never answered is not the whole set.
  context.grokBotsIncomplete = true;
  let userId = '';
  try {
    userId = grokSessionUserId(await grokAsk(ask, GROK_USER_URL));
  } catch (failure) {
    // A throttle stops the walk. Any other miss still tries the socket the page used to open.
    if (grokSlowed(failure)) throw failure;
  }
  let rows;
  try {
    rows = await grokRosterRows(ask, userId ? grokBotSocketUrl(userId) : GROK_BOT_URL);
  } catch (failure) {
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
async function grokChatPages(ask, workspaceId, projectFor, onProgress, found, seen, botAgentId = '') {
  const used = new Set();
  let token = '';
  let more = false;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const payload = await grokAsk(ask, grokChatUrl(workspaceId, token, botAgentId));
    const rows = Array.isArray(payload?.conversations) ? payload.conversations : null;
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    for (const row of rows) {
      const projectId = projectFor(row);
      const item = grokChat(row, projectId);
      if (!item) continue;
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

async function grokChats(ask, onProgress, context = newContext()) {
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
  const more = await grokChatPages(ask, '', projectFor, onProgress, found, seen);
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
  return found;
}

/**
 * gemini.google.com lists chats and gems through batchexecute (`MaZiqc`, `CNgdBe`). The ids,
 * the form body, and the inner array indexes are from public clients, not from a signed-in
 * session here. Parsing accepts the documented index and a bare list of rows. A session token
 * (`SNlM0e`) comes from the app HTML. It is sent as `at` and is not written into the report.
 * Gem instructions and chat bodies are not stored. `hNvQHb` reads a chat, so it is not called.
 */
const GEMINI_PAGE = 20;
const GEMINI_CHAT_RPC = 'MaZiqc';
const GEMINI_GEM_RPC = 'CNgdBe';
/** Custom gems, then other gems on the account. Type 3 is Google's preset catalog. */
const GEMINI_GEM_KINDS = [2, 1];
let geminiReq = 0;

function slowed(failure) {
  return isThrottleError(failure);
}

/** The app HTML holds the batchexecute token. Values stay out of the import report. */
export function geminiPage(text) {
  if (typeof text !== 'string' || !text.includes('"SNlM0e"')) return null;
  const pick = key => {
    const match = text.match(new RegExp(`"${key}":"([^"\\\\]{1,400})"`));
    return match?.[1] ?? '';
  };
  const at = pick('SNlM0e');
  if (!at) return null;
  return { at, bl: pick('cfb2h'), sid: pick('FdrFJe') };
}

/**
 * A batchexecute body is `)]}'` plus length-prefixed JSON frames. The inner payload is a
 * JSON string on the `wrb.fr` tuple. Returns `{ batch: { rpcid: inner } }`, or null.
 */
export function batchEnvelope(text) {
  if (typeof text !== 'string' || !text.includes('wrb.fr')) return null;
  const frames = [];
  let rest = text.replace(/^\)\]\}'\s*/, '');
  for (let guard = 0; guard < 20 && rest.length; guard += 1) {
    const nl = rest.indexOf('\n');
    if (nl <= 0) break;
    const len = Number(rest.slice(0, nl).trim());
    if (!Number.isInteger(len) || len <= 0) break;
    const chunk = rest.slice(nl + 1, nl + 1 + len);
    if (chunk.length !== len) break;
    try {
      frames.push(JSON.parse(chunk));
    } catch {
      break;
    }
    rest = rest.slice(nl + 1 + len).replace(/^\s+/, '');
  }
  if (!frames.length) {
    const start = text.indexOf('[');
    if (start >= 0) {
      try { frames.push(JSON.parse(text.slice(start))); } catch { /* not one JSON value */ }
    }
  }
  const batch = {};
  const visit = value => {
    if (!Array.isArray(value)) return;
    if (value[0] === 'wrb.fr' && typeof value[1] === 'string' && typeof value[2] === 'string') {
      try { batch[value[1]] = JSON.parse(value[2]); } catch { /* the frame was not a list */ }
      return;
    }
    for (const entry of value) visit(entry);
  };
  for (const frame of frames) visit(frame);
  return Object.keys(batch).length ? { batch } : null;
}

function innerOf(data, rpc) {
  if (Array.isArray(data)) return data;
  const inner = data?.batch?.[rpc];
  return inner === undefined ? null : inner;
}

function geminiRow(row) {
  return Array.isArray(row) && typeof row[0] === 'string';
}

/**
 * The documented envelope is `[…, cursor, rows]`. A bare list of rows is also accepted.
 * The bare list is recognized first. A gem row is `[id, [name, …]]`, so the third gem's
 * metadata array starts with a string and would otherwise be read as the row list.
 */
function geminiRows(inner) {
  if (!Array.isArray(inner)) return null;
  if (inner.length === 0 || inner.every(geminiRow)) return { rows: inner, cursor: '' };
  const nested = inner[2];
  if (Array.isArray(nested) && (nested.length === 0 || nested.some(geminiRow))) {
    return { rows: nested, cursor: typeof inner[1] === 'string' ? inner[1] : '' };
  }
  return null;
}

function geminiUrl(session, rpc) {
  geminiReq += 100000;
  const url = new URL('https://gemini.google.com/_/BardChatUi/data/batchexecute');
  url.searchParams.set('rpcids', rpc);
  url.searchParams.set('source-path', '/app');
  if (session.bl) url.searchParams.set('bl', session.bl);
  if (session.sid) url.searchParams.set('f.sid', session.sid);
  url.searchParams.set('hl', 'en');
  url.searchParams.set('_reqid', String(geminiReq));
  url.searchParams.set('rt', 'c');
  return url.href;
}

function geminiHeaders() {
  return {
    'Content-Type': 'application/x-www-form-urlencoded;charset=UTF-8',
    'X-Same-Domain': '1',
    'x-goog-ext-73010989-jspb': '[0]',
  };
}

function geminiBody(session, rpc, payload) {
  const freq = JSON.stringify([[[rpc, JSON.stringify(payload), null, 'generic']]]);
  return `f.req=${encodeURIComponent(freq)}&at=${encodeURIComponent(session.at)}&`;
}

/** Stored ids cannot contain `_`. The URL keeps the id Gemini uses. */
function geminiStored(prefix, raw) {
  if (typeof raw !== 'string' || !/^[A-Za-z0-9_-]{1,80}$/.test(raw)) return '';
  const id = `${prefix}-${raw.replace(/_/g, '-')}`;
  return id.length <= 64 && /^[A-Za-z0-9-]+$/.test(id) ? id : '';
}

function geminiTime(value) {
  if (Array.isArray(value)) return toMillis(value[0]);
  if (typeof value === 'number') return toMillis(value);
  return Date.now();
}

async function geminiSession(ask, context) {
  if (context?.geminiSession?.at) return context.geminiSession;
  const page = await ask('https://gemini.google.com/app');
  const at = typeof page?.at === 'string' ? page.at : '';
  if (!at) throw Error('could not read the Gemini page. Open gemini.google.com and sign in.');
  const session = {
    at,
    bl: typeof page.bl === 'string' ? page.bl : '',
    sid: typeof page.sid === 'string' ? page.sid : '',
  };
  if (context) context.geminiSession = session;
  return session;
}

async function geminiRpc(ask, session, rpc, payload) {
  const data = await ask(geminiUrl(session, rpc), geminiHeaders(), geminiBody(session, rpc, payload));
  const inner = innerOf(data, rpc);
  if (inner == null) throw Error(`could not find a list in that response (it held: ${describe(data)}).`);
  return inner;
}

/**
 * A gem row is `[id, [name, description, ...], [instruction]]`. The instruction is a prompt.
 * It is not stored. A state of 2 or more is migrated, retired, or read-only in the public client.
 */
function geminiGem(row) {
  if (!Array.isArray(row)) return null;
  const raw = typeof row[0] === 'string' ? row[0].trim() : '';
  const meta = Array.isArray(row[1]) ? row[1] : null;
  if (!meta) return null;
  const state = Array.isArray(meta[16]) ? meta[16][0] : null;
  if (typeof state === 'number' && state >= 2) return null;
  const id = geminiStored('gemini-gem', raw);
  if (!id) return null;
  return {
    id,
    type: 'project',
    provider: 'gemini',
    title: title(meta[0], 'Gem'),
    url: `https://gemini.google.com/gem/${raw}`,
    updated: Date.now(),
    tags: ['bot'],
  };
}

function geminiListRetired(inner) {
  const state = Array.isArray(inner?.[4]) ? inner[4][0] : null;
  return typeof state === 'number' && state >= 4;
}

async function geminiGems(ask, onProgress, context = newContext()) {
  context.geminiGems ??= new Set();
  context.geminiGemsIncomplete = true;
  const session = await geminiSession(ask, context);
  const found = [];
  const seen = new Set();
  let skipped = 0;
  let failure = null;
  let cursorLeft = false;
  for (const kind of GEMINI_GEM_KINDS) {
    if (slowed(failure)) break;
    try {
      const inner = await geminiRpc(ask, session, GEMINI_GEM_RPC, [kind, ['en'], 0]);
      if (geminiListRetired(inner)) {
        annotate(found, 'Gemini said that gem list is retired, so it was not indexed');
        continue;
      }
      const parsed = geminiRows(inner);
      if (!parsed) throw Error(`could not find a list in that response (it held: ${describe(inner)}).`);
      if (parsed.cursor) cursorLeft = true;
      for (const row of parsed.rows) {
        if (Array.isArray(row) && typeof row[0] === 'string' && !geminiStored('gemini-gem', row[0].trim())) skipped += 1;
        const item = geminiGem(row);
        if (!item || seen.has(item.id)) continue;
        seen.add(item.id);
        found.push(item);
        context.geminiGems.add(row[0].trim());
      }
      onProgress(found.length);
    } catch (error) {
      failure = error;
    }
  }
  if (skipped) {
    annotate(found, `${skipped} Gemini gems had an id Orbiter cannot store, so they were not indexed`);
  }
  if (cursorLeft) {
    annotate(found, 'Gemini returned another gem page and no public client says how to ask for it, so later gems were not indexed');
  }
  if (failure && !slowed(failure)) {
    annotate(found, `could not read every Gemini gem list (${failure.message}), so what it holds was not indexed`);
  }
  if (slowed(failure)) {
    context.rateLimited = true;
    markThrottled(annotate(found, `Gemini asked to slow down (${failure.message}), so later gems were not indexed`));
  }
  const stopped = Boolean(failure) || cursorLeft || skipped > 0;
  context.geminiGemsIncomplete = stopped;
  if (stopped) markIncomplete(found);
  if (!found.length && failure) throw failure;
  return found;
}

/** A nested string that is an imported gem id files the chat. The title and the chat id do not. */
function geminiGemRef(row, gems) {
  if (!gems?.size) return '';
  let found = '';
  const walk = (value, depth, skipTitle) => {
    if (found || depth > 6 || value == null) return;
    if (typeof value === 'string') {
      if (!skipTitle && gems.has(value)) found = value;
      return;
    }
    if (!Array.isArray(value)) return;
    value.forEach((entry, index) => walk(entry, depth + 1, skipTitle && depth === 0 && index < 2));
  };
  walk(row, 0, true);
  return found ? geminiStored('gemini-gem', found) : '';
}

function geminiChat(row, gems) {
  if (!Array.isArray(row)) return null;
  const raw = typeof row[0] === 'string' ? row[0].trim() : '';
  const id = geminiStored('gemini', raw);
  if (!id) return null;
  const projectId = geminiGemRef(row, gems);
  const item = {
    id,
    type: 'chat',
    provider: 'gemini',
    title: title(row[1], 'Saved conversation'),
    // The list id is c_<hex>. The page the browser opens drops that prefix.
    url: `https://gemini.google.com/app/${raw.startsWith('c_') ? raw.slice(2) : raw}`,
    updated: geminiTime(row[5]),
  };
  if (projectId) item.projectId = projectId;
  return item;
}

async function geminiChatPages(ask, session, payload, gems, onProgress, found, seen, skipped) {
  const inner = await geminiRpc(ask, session, GEMINI_CHAT_RPC, payload);
  const parsed = geminiRows(inner);
  if (!parsed) throw Error(`could not find a list in that response (it held: ${describe(inner)}).`);
  for (const row of parsed.rows) {
    if (Array.isArray(row) && typeof row[0] === 'string' && row[0].trim() && !geminiChat(row, gems)) skipped.count += 1;
    const item = geminiChat(row, gems);
    if (!item || seen.has(item.id)) continue;
    seen.add(item.id);
    found.push(item);
  }
  onProgress(found.length);
  return parsed;
}

/** One MaZiqc category. `[0, null, 1]` is the regular list. `[1, null, 1]` is pinned.
 * The current sidebar asks for 29 rows with a longer filter. An empty or unreadable classic
 * page tries that before the bare `[200]` fallback, so a shape change does not look like
 * an account with no chats.
 */
const GEMINI_SIDEBAR_PAGE = 29;
const GEMINI_SIDEBAR = [null, null, 1, null, null, null, null, null, null, 1];

async function geminiChatCategory(ask, session, category, allowBare, gems, onProgress, found, seen, skipped) {
  const used = new Set();
  let cursor = null;
  let more = false;
  let failure = null;
  let shape = 'classic';
  // Set only when the classic payload was not a list. An empty sidebar is then
  // not proof the account has no chats: the bare [200] list is still tried.
  let classicUnreadable = false;
  let hitCap = true;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const payload = shape === 'bare'
      ? [200]
      : shape === 'sidebar'
        ? [GEMINI_SIDEBAR_PAGE, cursor, GEMINI_SIDEBAR]
        : [GEMINI_PAGE, cursor, category];
    let parsed;
    try {
      parsed = await geminiChatPages(ask, session, payload, gems, onProgress, found, seen, skipped);
    } catch (error) {
      const missed = /could not find a list/.test(String(error?.message ?? ''));
      if (allowBare && cursor == null && !slowed(error) && missed) {
        if (shape === 'classic') {
          classicUnreadable = true;
          shape = 'sidebar';
          continue;
        }
        if (shape === 'sidebar') {
          shape = 'bare';
          continue;
        }
      }
      failure = error;
      // Chats already kept belong to this category or the one before it. A failed
      // pinned request is that request, not a sign that the regular list had another page.
      more = slowed(error);
      hitCap = false;
      break;
    }
    // A finished empty classic page is what a retired payload returns. The sidebar
    // list is the one the page loads. A real empty account is empty there too.
    if (shape === 'classic' && allowBare && cursor == null && !parsed.cursor && parsed.rows.length === 0) {
      shape = 'sidebar';
      continue;
    }
    // The sidebar answered nothing after a classic payload that was not a list.
    // [200] is still the older list, so an empty sidebar must not skip it.
    if (shape === 'sidebar' && classicUnreadable && cursor == null && !parsed.cursor && parsed.rows.length === 0) {
      shape = 'bare';
      continue;
    }
    const next = parsed.cursor;
    if (!next) {
      const cap = shape === 'bare' ? 200 : shape === 'sidebar' ? GEMINI_SIDEBAR_PAGE : GEMINI_PAGE;
      more = parsed.rows.length >= cap;
      hitCap = false;
      break;
    }
    if (used.has(next)) {
      more = true;
      hitCap = false;
      break;
    }
    used.add(next);
    cursor = next;
    // [200] is only the first page. The cursor belongs on the classic payload.
    if (shape === 'bare') shape = 'classic';
    await pause();
  }
  if (hitCap) more = true;
  return { more, failure };
}

async function geminiChats(ask, onProgress, context = newContext()) {
  const session = await geminiSession(ask, context);
  const gems = context.geminiGems ?? new Set();
  const found = [];
  const seen = new Set();
  const skipped = { count: 0 };
  const regular = await geminiChatCategory(ask, session, [0, null, 1], true, gems, onProgress, found, seen, skipped);
  // A throttle stops the walk. Any other outcome still reads pinned chats, which are a separate list.
  const pinned = slowed(regular.failure)
    ? { more: false, failure: null }
    : await geminiChatCategory(ask, session, [1, null, 1], false, gems, onProgress, found, seen, skipped);
  const failure = slowed(regular.failure) ? regular.failure : (pinned.failure || regular.failure);
  if (slowed(failure)) {
    context.rateLimited = true;
    markThrottled(found);
  }
  let more = regular.more || pinned.more || slowed(pinned.failure);
  if (context.geminiGemsIncomplete) {
    annotate(found, 'the gem list was incomplete, so a chat may not be filed under its gem');
  }
  if (skipped.count) {
    annotate(found, `${skipped.count} Gemini chats had an id Orbiter cannot store, so they were not indexed`);
    more = true;
  }
  if (more) {
    markIncomplete(annotate(
      found,
      failure && slowed(failure)
        ? `Gemini asked to slow down (${failure.message}), so later chats were not indexed`
        : `listed ${found.length} and stopped while Gemini still had another page, so later chats were not indexed`,
    ));
  } else if (failure) {
    markIncomplete(annotate(found, `could not finish the Gemini chat list (${failure.message}), so later chats were not indexed`));
  }
  if (!found.length && failure) throw failure;
  return found;
}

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

async function copilotAgents(ask, onProgress, context = newContext()) {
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

async function copilotChats(ask, onProgress, context = newContext()) {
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
    signIn: 'Open copilot.microsoft.com, sign in, and try again.',
    scan: copilotChats,
  },
];
