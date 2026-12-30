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
 * A provider account key Orbiter will store. Emails are refused: issue 31 keeps addresses
 * out of the index. An unreadable id stays empty, and a sweep then deletes nothing.
 */
export function accountKey(value) {
  return typeof value === 'string' && value.length >= 1 && value.length <= 128 && /^[A-Za-z0-9_-]+$/.test(value)
    ? value
    : '';
}

/** Writes `accountId` only when the scanner actually read a stable key. */
export function stampAccount(item, accountId) {
  const id = accountKey(accountId);
  if (item && id) item.accountId = id;
  return item;
}
/**
 * A stop so a runaway response cannot loop forever. Paging otherwise continues until the provider
 * says the list is finished: a short page, or a cursor that is missing or repeated. Stopping at a
 * fixed 3,000 chats (30 pages) left anything past that unindexed and still reported success.
 */
export const SAFETY_PAGES = 200;
/** A short wait between pages, to stay gentle on the provider. The test runner does not wait. */
const PAUSE_MS = 250;

export function pause() {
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
 * A walk that fails part way still read the pages before it. They ride on the error rather than being
 * returned, because the same list read in a signed-in tab may yet reach the end, and that is better.
 */
export function keepRead(failure, found) {
  return found.length ? Object.assign(failure, { kept: found }) : failure;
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

export function cancelError(message) {
  return Object.assign(Error(message), { cancelled: true });
}

/**
 * First in every catch that carries on after a failed request. A person turning import off is not
 * a failure to work around with a retry, another path or the next project.
 */
export function rethrowCancel(failure) {
  if (failure?.cancelled === true) throw failure;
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



export function notesOf(list) {
  return Array.isArray(list?.notes) ? [...list.notes] : [];
}

/** "Claude chats 12, Grok chats 3", for the import report. */
export function importSummary(counts) {
  if (!Array.isArray(counts) || !counts.length) return '';
  return counts.map(row => `${row.label} ${row.found}`).join(', ');
}


/** The consumer site, the work site, and the retired host that now redirects to the consumer one. */
export const COPILOT_HOSTS = new Set(['copilot.com', 'm365.cloud.microsoft', 'copilot.microsoft.com']);
const COPILOT_LISTS = new Set(['/c/api/conversations', '/c/api/agents', '/c/api/customgpts']);
const SIGN_IN_HOSTS = new Set(['login.microsoftonline.com', 'login.live.com', 'accounts.google.com']);

function parsedUrl(value) {
  try {
    return new URL(value);
  } catch {
    return null;
  }
}

/** A failure that means the session is missing, not that the endpoint moved. */
export function signInError(message) {
  return Object.assign(Error(message), { signedOut: true });
}

/** `landed` is where the redirects ended. A sign-in page there is not an answer to the request. */
function signInPage(landed) {
  const url = parsedUrl(landed);
  return Boolean(url) && (SIGN_IN_HOSTS.has(url.hostname) || /^\/(login|sign-?in)(\/|$)/i.test(url.pathname));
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
      rethrowCancel(failure);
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

export function describe(payload) {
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
  const copilotList = COPILOT_HOSTS.has(parsed.hostname) && COPILOT_LISTS.has(parsed.pathname);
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
 * and turns a status into a sentence that says what to do about it. `check` throws once the import
 * is cancelled. Every provider request comes through here, so none goes out after that.
 */
export function asker(transport, trace, signIn, check) {
  const ask = async (url, headers, body) => {
    await check?.();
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
    const asked = parsedUrl(url);
    const bounced = signInPage(response?.url);
    // Without the session's cookies /app is still a 200: the guest page, which has no token.
    const guest = status === 200 && data === undefined && asked?.hostname === 'gemini.google.com' && asked.pathname === '/app';
    // Log structured, redacted error detail only for HTTP 400 (#171); other errors keep field names only.
    const detail = status === 400 ? errorDetail(data) : '';
    const what = bounced ? 'redirected to a sign-in page' : guest ? 'a signed-out page' : held(data);
    trace.push({ url: reportedUrl(url), status, held: detail ? `${what} (${detail})` : what });
    if (status === 429) throw throttleError();
    // Signed out, the Copilot hosts redirect the POST to /login, and what comes back is a 411.
    if (status === 401 || status === 403 || bounced || guest || (status === 411 && COPILOT_HOSTS.has(asked?.hostname))) {
      throw signInError(signIn);
    }
    if (status < 200 || status >= 300) {
      throw Error(detail ? `that request came back as ${status} (${detail}).` : `that request came back as ${status}.`);
    }
    if (data === undefined) throw Error('that request did not return JSON. Open the service and sign in.');
    return data;
  };
  // The Claude retry sets the active organization, then reads again through this same ask.
  if (typeof transport?.activateOrg === 'function') {
    ask.activateOrg = async uuid => {
      await check?.();
      return transport.activateOrg(uuid);
    };
  }
  // Not checked: a cancelled import still has to put the person's own organization back.
  if (typeof transport?.finishOrg === 'function') ask.finishOrg = transport.finishOrg;
  return ask;
}

/**
 * The project a conversation row says it belongs to. Claude names it `project_uuid`; ChatGPT ties a
 * conversation to a project through the gizmo it was started in. Both have been spelt more than one
 * way, so every known name is tried and the first that holds a string wins.
 */
export function projectReference(row) {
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
export function rememberLinks(context, projectId, row) {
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
  grokAccountId: '',
  copilotAccounts: {},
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
    grokAccountId: typeof context?.grokAccountId === 'string' ? context.grokAccountId : '',
    copilotAgents: new Set(context?.copilotAgents ?? []),
    copilotAgentsIncomplete: context?.copilotAgentsIncomplete === true,
    copilotAccounts: { ...(context?.copilotAccounts ?? {}) },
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
  context.grokAccountId = saved.grokAccountId;
  context.copilotAgents = saved.copilotAgents;
  context.copilotAgentsIncomplete = saved.copilotAgentsIncomplete;
  context.copilotAccounts = { ...(saved.copilotAccounts ?? {}) };
  context.rateLimited = saved.rateLimited;
}

/**
 * An automatic import hands each page over as it arrives, and stops at the first one that held
 * nothing new. True means stop here. `savePage` also means the main list only: the lists inside a
 * project or a bot, and the second rosters, are a full import's. A full import has no `savePage`.
 */
export async function pageIsKnown(context, items) {
  return context?.savePage ? !(await context.savePage(items)) : false;
}

/** Accepts an ISO string or epoch seconds, which the two services use interchangeably. */
/** Undefined when the provider gave no time. Now is not activity: Orbiter moves a chat up when its
 *  time is newer, so a made-up one would lift the row to the top on every import. */
export function toMillis(value) {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return Math.round(value > 1e12 ? value : value * 1000);
  }
  const parsed = Date.parse(value ?? '');
  return Number.isFinite(parsed) ? parsed : undefined;
}

export function title(value, fallback) {
  const text = typeof value === 'string' ? value.trim() : '';
  return text || fallback;
}

/** The provider's own id for a row, including a row Orbiter leaves out. */
const rowId = row => row?.uuid ?? row?.id;

/**
 * Walks an offset-paged list until the provider's `total`, or until a short page when it gives none.
 * Only that is the end. A page the provider emptied, or one whose rows are all archived, has more
 * after it (#96). A full page of rows already listed means the endpoint ignored `offset`: that and
 * the safety cap are reported, because those later entries were not indexed.
 */
export async function pages(ask, url, map, onProgress, into, seen, context) {
  const joiner = url.includes('?') ? '&' : '?';
  const listedBefore = new Set();
  let offset = 0;
  for (let page = 0; page < SAFETY_PAGES; page += 1) {
    const payload = await ask(`${url}${joiner}limit=${PAGE}&offset=${offset}`);
    const rows = rowsOf(payload);
    if (!rows) throw Error(`could not find a list in that response (it held: ${describe(payload)}).`);
    if (rows.length && rows.every(row => rowId(row) === undefined)) {
      throw Error(`could not find an id in that response (it held: ${describe(rows[0])}).`);
    }
    const repeated = rows.length > 0 && rows.every(row => listedBefore.has(rowId(row)));
    const listed = [];
    for (const row of rows) {
      listedBefore.add(rowId(row));
      const item = map(row);
      if (item) listed.push(item);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      into.push(item);
    }
    onProgress(into.length);
    if (await pageIsKnown(context, listed)) return into;
    // Some endpoints cap the returned page size below PAGE or filter rows out of a slice while
    // reporting a larger `total`. Respect the server's `limit` and `total` so paging does not stop early.
    const step = typeof payload?.limit === 'number' && Number.isInteger(payload.limit) && payload.limit > 0 && payload.limit < PAGE
      ? payload.limit
      : PAGE;
    const total = typeof payload?.total === 'number' && Number.isFinite(payload.total) && payload.total >= 0
      ? payload.total
      : null;
    offset += step;
    // Before the end is accepted: a page that repeats up to `total` would otherwise be a finished list,
    // and a sweep would remove what it never showed. With no `total`, a short page is the end, and more
    // rows than were asked for means `limit` is ignored too and the first answer was the whole list.
    if (repeated) {
      if (total !== null ? listedBefore.size >= total : rows.length !== step) return into;
      return markIncomplete(annotate(
        into,
        `listed ${into.length} and got the same page again instead of the next one, so later entries were not indexed`,
      ));
    }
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

export function slowed(failure) {
  return isThrottleError(failure);
}

// Gemini answers with page HTML or a batchexecute body, not JSON. `asker` decodes both here, so
// the transport does not depend on a provider module.
/** The app HTML holds the batchexecute token. Values stay out of the import report. */
export function geminiPage(text) {
  if (typeof text !== 'string') return null;
  const pick = key => {
    const match = text.match(new RegExp(`"${key}":"([^"\\\\]{1,400})"`));
    return match?.[1] ?? '';
  };
  const at = pick('SNlM0e');
  // S06Grb is the Gaia id. The email beside it is not kept.
  const gaiaId = pick('S06Grb');
  // An account with no token is a key that moved, not a guest, and asking that person to sign in is wrong.
  if (!at && !gaiaId) return null;
  return { at, bl: pick('cfb2h'), sid: pick('FdrFJe'), gaiaId };
}

/** The index just past the JSON array that opens at `start`, or -1 when it never closes. */
function arrayEnd(text, start) {
  let depth = 0;
  let quoted = false;
  for (let at = start; at < text.length; at += 1) {
    const ch = text[at];
    if (quoted) {
      if (ch === '\\') at += 1;
      else if (ch === '"') quoted = false;
    } else if (ch === '"') quoted = true;
    else if (ch === '[') depth += 1;
    else if (ch === ']') {
      depth -= 1;
      if (depth === 0) return at + 1;
    }
  }
  return -1;
}

/** Every complete `wrb.fr` tuple, wherever it sits. Inside a string its quotes are escaped, so a title cannot match. */
function scanTuples(text) {
  const tuples = [];
  const opening = /\[\s*"wrb\.fr"/g;
  for (let match = opening.exec(text); match; match = opening.exec(text)) {
    const end = arrayEnd(text, match.index);
    if (end < 0) continue;
    try { tuples.push(JSON.parse(text.slice(match.index, end))); } catch { /* not a tuple */ }
    opening.lastIndex = end;
  }
  return tuples;
}

/**
 * A batchexecute body is `)]}'` plus length-prefixed JSON frames. The inner payload is a
 * JSON string on the `wrb.fr` tuple. Returns `{ batch: { rpcid: inner } }`, or null.
 *
 * The length is read as UTF-8 bytes. A public client reads it as UTF-16 units that include the
 * newlines around the payload, and the two agree only by accident. So a length is trusted only while
 * the bytes it names are whole JSON, and everything after the first that is not gets scanned.
 */
export function batchEnvelope(text) {
  if (typeof text !== 'string' || !text.includes('wrb.fr')) return null;
  const bytes = new TextEncoder().encode(text.replace(/^\)\]\}'\s*/, ''));
  const read = (from, to) => new TextDecoder().decode(bytes.subarray(from, to));
  const frames = [];
  let at = 0;
  while (at < bytes.length) {
    const nl = bytes.indexOf(10, at);
    if (nl < 0) break;
    const len = Number(read(at, nl));
    const end = nl + 1 + len;
    if (!Number.isInteger(len) || len <= 0 || end > bytes.length) break;
    try {
      frames.push(JSON.parse(read(nl + 1, end)));
    } catch {
      break;
    }
    at = end;
    while (bytes[at] <= 32) at += 1;
  }
  frames.push(...scanTuples(read(at)));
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
