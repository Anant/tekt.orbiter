// gemini.google.com: gems and chats, through batchexecute.

import { accountKey, annotate, describe, markIncomplete, markThrottled, newContext, pageIsKnown, pause, rethrowCancel, SAFETY_PAGES, slowed, stampAccount, title, toMillis } from './shared.js';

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
  // A guest page never gets here: `asker` turns it into a sign-in failure, and the tab is tried next.
  // `signedIn` lets this replace the worker's guest error. Signing in again would not bring the token back.
  if (!at) {
    throw Object.assign(
      Error('the Gemini page held no session token (SNlM0e), so its lists could not be read.'),
      { signedIn: true },
    );
  }
  const session = {
    at,
    bl: typeof page.bl === 'string' ? page.bl : '',
    sid: typeof page.sid === 'string' ? page.sid : '',
    gaiaId: accountKey(page.gaiaId) || accountKey(page.S06Grb),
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

function stampGemini(item, session) {
  return stampAccount(item, session?.gaiaId);
}

function geminiListRetired(inner) {
  const state = Array.isArray(inner?.[4]) ? inner[4][0] : null;
  return typeof state === 'number' && state >= 4;
}

export async function geminiGems(ask, onProgress, context = newContext()) {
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
      if (parsed.cursor && !context.savePage) cursorLeft = true;
      const listed = [];
      for (const row of parsed.rows) {
        if (Array.isArray(row) && typeof row[0] === 'string' && !geminiStored('gemini-gem', row[0].trim())) skipped += 1;
        const item = stampGemini(geminiGem(row), session);
        if (item) listed.push(item);
        if (!item || seen.has(item.id)) continue;
        seen.add(item.id);
        found.push(item);
        context.geminiGems.add(row[0].trim());
      }
      onProgress(found.length);
      await pageIsKnown(context, listed);
      if (context.savePage) break;
    } catch (error) {
      rethrowCancel(error);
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
  const listed = [];
  for (const row of parsed.rows) {
    if (Array.isArray(row) && typeof row[0] === 'string' && row[0].trim() && !geminiChat(row, gems)) skipped.count += 1;
    const item = stampGemini(geminiChat(row, gems), session);
    if (item) listed.push(item);
    if (!item || seen.has(item.id)) continue;
    seen.add(item.id);
    found.push(item);
  }
  onProgress(found.length);
  return { ...parsed, listed };
}

/** One MaZiqc category. `[0, null, 1]` is the regular list. `[1, null, 1]` is pinned.
 * The current sidebar asks for 29 rows with a longer filter. An empty or unreadable classic
 * page tries that before the bare `[200]` fallback, so a shape change does not look like
 * an account with no chats.
 */
const GEMINI_SIDEBAR_PAGE = 29;
const GEMINI_SIDEBAR = [null, null, 1, null, null, null, null, null, null, 1];

async function geminiChatCategory(ask, session, category, allowBare, gems, onProgress, found, seen, skipped, context) {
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
      rethrowCancel(error);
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
    if (await pageIsKnown(context, parsed.listed)) {
      hitCap = false;
      break;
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

export async function geminiChats(ask, onProgress, context = newContext()) {
  const session = await geminiSession(ask, context);
  const gems = context.geminiGems ?? new Set();
  const found = [];
  const seen = new Set();
  const skipped = { count: 0 };
  const regular = await geminiChatCategory(ask, session, [0, null, 1], true, gems, onProgress, found, seen, skipped, context);
  // A throttle stops the walk. Any other outcome still reads pinned chats, which are a separate list.
  const pinned = slowed(regular.failure) || context.savePage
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
