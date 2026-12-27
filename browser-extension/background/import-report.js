// One import becomes a row per provider and per account: added, filed, skipped,
// failed, and why. Skipped on a row is the number Orbiter already had.
//
// Claude organization notes are the only place a second account is named. The
// saved rows are not tagged with an organization, so those counts stay on the
// signed-in session instead of being split by guess. A Grok workspace is not an
// account: the note does not name it, and the id is redacted in the trace.
// Unsupported surfaces are named so a missing list is not mistaken for a failure
// that a retry would fix.

export const UNSUPPORTED = [
  {
    provider: 'claude',
    account: 'Project Coordinator threads',
    reason: 'Unsupported: the coordinator is catalogued; its threads are not on the chat list.',
  },
  {
    provider: 'gemini',
    account: 'preset gems',
    reason: "Unsupported: Google's catalog, not gems you made.",
  },
  {
    provider: 'gemini',
    account: 'projects',
    reason: 'Unsupported: no separate Gemini project list has been documented.',
  },
  {
    provider: 'copilot',
    account: 'Pages and notebooks',
    reason: 'Unsupported: they are stored in Microsoft 365, not on a copilot.microsoft.com list.',
  },
];

function count(value) {
  const number = Number(value);
  return Number.isFinite(number) && number > 0 ? Math.floor(number) : 0;
}

function sentence(text) {
  const trimmed = String(text ?? '').replace(/\s+/g, ' ').trim();
  if (!trimmed) return '';
  const capped = trimmed.charAt(0).toUpperCase() + trimmed.slice(1)
    .replace(/: ([a-z])/, (_, letter) => `: ${letter.toUpperCase()}`);
  return /[.!?]$/.test(capped) ? capped : `${capped}.`;
}

function joinSentences(parts) {
  return parts.map(sentence).filter(Boolean).join(' ');
}

/**
 * A note that names one Claude organization. The last parenthetical is the error, so a
 * label like "Acme (US)" is not cut at the first parenthesis. A comma inside a label cannot
 * be recovered from the thrown sentence; that path carries `accounts` instead.
 */
export function claudeAccount(note) {
  const text = String(note ?? '').trim();
  let match = text.match(/^could not read (.+?) after switching the active organization, so what it holds was not indexed$/);
  if (match) return { name: match[1], retry: true };
  match = text.match(/^(.+?) has no claude\.ai chats, so it was not indexed$/);
  if (match) return { name: match[1], retry: false, empty: true };
  match = text.match(/^could not read (.+) \((.*)\), so what it holds was not indexed$/);
  if (match && !surfaceNote(match[1])) return { name: match[1], retry: true };
  match = text.match(/^could not read (.+?), so what it holds was not indexed$/);
  if (match && !surfaceNote(match[1])) return { name: match[1], retry: true };
  return null;
}

function structuredAccounts(value) {
  if (!Array.isArray(value)) return [];
  return value
    .filter(item => item && typeof item.name === 'string' && item.name.trim())
    .map(item => ({ name: item.name.trim(), retry: item.retry === true }));
}

function accountSentence(named) {
  return named.retry
    ? `could not read ${named.name}, so what it holds was not indexed`
    : `${named.name} has no claude.ai chats, so it was not indexed`;
}

/** A retired list, or a chat that was saved but not filed, is not another import. */
function noteWarrantsRetry(note) {
  if (/is retired/.test(note) || /not filed under/.test(note)) return false;
  return /not indexed|was not read|were not read/.test(note);
}

function explainedByAccounts(note, accounts) {
  if (!accounts.length) return false;
  if (/^could not read legacy projects \(.+\), so they were not indexed$/.test(note)) return true;
  return accounts.some(item => note.includes(item.name) && (
    note.startsWith('could not read ') || note.includes('has no claude.ai chats')
  ));
}

function surfaceNote(name) {
  return /^(chats in|your |shared |legacy |Project Coordinators|every )/.test(name);
}

/** A scan that threw before any row was kept, naming the organizations in the message. */
function thrownAccounts(reason) {
  const text = String(reason ?? '').trim();
  const empty = text.match(/^(.+) (?:has|have) no claude\.ai chats\.$/);
  if (empty) {
    return empty[1].split(', ').filter(Boolean).map(name => ({ name, retry: false, empty: true }));
  }
  const failed = text.match(/^could not read (.+)\.$/);
  if (!failed || surfaceNote(failed[1]) || failed[1].includes('(')) return null;
  return failed[1].split(', ').filter(Boolean).map(name => ({ name, retry: true }));
}

function skipClass(reason) {
  const text = String(reason ?? '');
  if (/not in this catch-up/.test(text)) return 'catch-up';
  if (/is off/.test(text)) return 'off';
  if (/turned off/.test(text)) return 'stopped';
  if (/no permission/.test(text)) return 'permission';
  if (/slow down/.test(text)) return 'halted';
  if (/was not read/.test(text)) return 'unread';
  return 'unread';
}

function skipSentence(reason) {
  const kind = skipClass(reason);
  if (kind === 'off') {
    const name = String(reason).match(/^skipped:\s*(.+) is off$/)?.[1] ?? 'This app';
    return `${name} is off, so it was not read.`;
  }
  if (kind === 'catch-up') return 'Not in this catch-up run.';
  if (kind === 'stopped') return 'Import was turned off, so this list was not read.';
  if (kind === 'permission') return 'Permission to read that list was not granted.';
  if (kind === 'halted') return 'This service asked to slow down, so this list was not read.';
  return 'This list was not read.';
}

function blank(provider, providerName, account) {
  return {
    provider,
    providerName,
    account,
    added: 0,
    filed: 0,
    skipped: 0,
    failed: 0,
    reasons: [],
    retry: false,
    throttle: false,
    partial: false,
    ran: false,
    unsupported: false,
  };
}

function addAccount(accounts, provider, providerName, named) {
  const row = accounts.get(named.name) ?? blank(provider, providerName, named.name);
  if (!row.lists) row.lists = new Set();
  if (!row.reasons.includes(named.reason)) row.reasons.push(named.reason);
  if (named.retry) {
    row.retry = true;
    // Three notes about one list are one failure. A second list is another.
    const list = named.list ?? named.reason;
    if (!row.lists.has(list)) {
      row.lists.add(list);
      row.failed += 1;
    }
  }
  accounts.set(named.name, row);
  return row;
}

function finish(row) {
  const reason = joinSentences(row.reasons);
  if (reason) row.reason = reason;
  else if (row.partial) row.reason = 'The list stopped early, so nothing was removed.';
  else if (row.ran) row.reason = 'Read finished.';
  else row.reason = 'This list was not read.';
  if (row.partial || row.throttle) row.retry = true;
  delete row.reasons;
  delete row.ran;
  delete row.partial;
  return row;
}

function keepSession(session) {
  if (session.ran) return true;
  if (session.added || session.filed || session.skipped || session.failed || session.partial || session.throttle) return true;
  return session.reasons.length > 0;
}

function present(row) {
  return {
    provider: row.provider,
    providerName: row.providerName,
    account: row.account,
    added: row.added,
    filed: row.filed,
    skipped: row.skipped,
    failed: row.failed,
    reason: row.reason,
    retry: Boolean(row.retry),
    throttle: Boolean(row.throttle),
    unsupported: Boolean(row.unsupported),
  };
}

function showUnsupported(ran, skipped) {
  if (ran.length) return true;
  return skipped.some(item => {
    const kind = skipClass(item.reason);
    return kind !== 'off' && kind !== 'catch-up';
  });
}

function rowsForProvider(providerName, provider, ran, skipped) {
  const session = blank(provider, providerName, 'signed-in session');
  const accounts = new Map();
  for (const { scanner, outcome } of ran) {
    const structured = structuredAccounts(outcome.accounts);
    const thrown = structured.length ? [] : (thrownAccounts(outcome.reason) ?? []);
    const notes = outcome.notes ?? [];
    const namedFailure = structured.length ? structured : thrown;
    // A throw that only names organizations is those accounts. It is not a session that finished.
    const onlyThrow = namedFailure.length > 0 && !notes.length && !outcome.incomplete
      && !count(outcome.added) && !count(outcome.filed) && !count(outcome.skipped);
    if (!onlyThrow) session.ran = true;
    session.added += count(outcome.added);
    session.filed += count(outcome.filed);
    session.skipped += count(outcome.skipped);
    if (outcome.throttle || /slow down/.test(String(outcome.reason ?? ''))) session.throttle = true;
    if (outcome.refused) session.retry = true;
    for (const named of namedFailure) {
      addAccount(accounts, provider, providerName, {
        ...named,
        reason: structured.length ? accountSentence(named) : outcome.reason,
        list: scanner.id,
      });
    }
    if (!namedFailure.length && count(outcome.failed)) {
      session.failed += count(outcome.failed);
      session.retry = true;
      if (outcome.reason) session.reasons.push(`${scanner.label}: ${outcome.reason}`);
    } else if (!namedFailure.length && outcome.reason) {
      session.reasons.push(`${scanner.label}: ${outcome.reason}`);
    }
    const leftover = [];
    for (const note of notes) {
      if (explainedByAccounts(note, structured)) continue;
      const named = structured.length ? null : claudeAccount(note);
      if (named) addAccount(accounts, provider, providerName, { ...named, reason: note, list: scanner.id });
      else if (!session.reasons.includes(`${scanner.label}: ${note}`)) {
        session.reasons.push(`${scanner.label}: ${note}`);
        leftover.push(note);
        if (noteWarrantsRetry(note)) session.retry = true;
      }
    }
    // Incomplete is also set when the only gap is an organization with no claude.ai chats.
    // That is not a short page, and a retry will not create chats there.
    const emptyOrgsOnly = structured.length > 0 && structured.every(item => !item.retry)
      && leftover.every(note => !noteWarrantsRetry(note));
    if (outcome.incomplete && !emptyOrgsOnly) session.partial = true;
    const explained = namedFailure.length || outcome.reason || notes.length || outcome.incomplete;
    if (outcome.empty && !explained) session.reasons.push(`${scanner.label}: nothing came back to import.`);
  }
  const skipGroups = new Map();
  for (const item of skipped) {
    const kind = skipClass(item.reason);
    if (kind === 'permission' || kind === 'halted' || kind === 'unread') session.failed += 1;
    if (kind === 'permission' || kind === 'halted' || kind === 'unread') session.retry = true;
    if (kind === 'halted') session.throttle = true;
    const text = skipSentence(item.reason);
    const labels = skipGroups.get(text) ?? [];
    labels.push(item.scanner.label);
    skipGroups.set(text, labels);
  }
  for (const [text, labels] of skipGroups) {
    const wholeProvider = !ran.length && labels.length === skipped.length;
    session.reasons.push(wholeProvider ? text : `${labels.join(', ')}: ${text}`);
  }
  const rows = [];
  if (keepSession(session)) rows.push(finish(session));
  for (const row of accounts.values()) rows.push(finish(row));
  return rows.map(present);
}

function retryHint(rows) {
  if (!rows.length) return '';
  if (rows.every(row => row.throttle)) return 'Try again in a minute. A service asked to slow down, so its remaining lists were not read.';
  const lead = rows.some(row => row.throttle) ? 'Try again in a minute.' : 'Retry the import.';
  const named = rows.map(row => `${row.providerName} · ${row.account}`);
  const unique = [...new Set(named)];
  const verb = unique.length === 1 ? 'was' : 'were';
  return `${lead} ${unique.join('; ')} ${verb} not fully read.`;
}

/**
 * @param {{
 *   scanners: {id: string, provider: string, label: string}[],
 *   providers: {id: string, name: string}[],
 *   outcomes: object[],
 *   skips: {id: string, reason: string}[],
 * }} input
 */
export function buildImportReport({ scanners = [], providers = [], outcomes = [], skips = [] } = {}) {
  const outcomeById = new Map(outcomes.filter(item => item?.id).map(item => [item.id, item]));
  const skipById = new Map(skips.filter(item => item?.id).map(item => [item.id, item.reason]));
  const grouped = new Map();
  for (const scanner of scanners) {
    const list = grouped.get(scanner.provider) ?? [];
    list.push(scanner);
    grouped.set(scanner.provider, list);
  }
  const names = new Map(providers.map(provider => [provider.id, provider.name]));
  const seen = new Set();
  const order = [];
  for (const id of [...providers.map(provider => provider.id), ...grouped.keys()]) {
    if (seen.has(id) || !grouped.has(id)) continue;
    seen.add(id);
    order.push(id);
  }
  const rows = [];
  for (const provider of order) {
    const list = grouped.get(provider);
    const providerName = names.get(provider) ?? provider;
    const ran = [];
    const skipped = [];
    for (const scanner of list) {
      const outcome = outcomeById.get(scanner.id);
      if (outcome) ran.push({ scanner, outcome });
      else skipped.push({ scanner, reason: skipById.get(scanner.id) ?? 'skipped: this list was not read.' });
    }
    rows.push(...rowsForProvider(providerName, provider, ran, skipped));
    if (showUnsupported(ran, skipped)) {
      for (const surface of UNSUPPORTED) {
        if (surface.provider !== provider) continue;
        rows.push(present({
          ...blank(provider, providerName, surface.account),
          reason: surface.reason,
          unsupported: true,
        }));
      }
    }
  }
  const retryRows = rows.filter(row => row.retry);
  return { rows, retry: retryRows.length > 0, hint: retryHint(retryRows) };
}

export function formatRow(row) {
  const counts = `added ${row.added}, filed ${row.filed}, skipped ${row.skipped} (already saved), failed ${row.failed}`;
  return `${row.providerName} · ${row.account}: ${counts}. ${row.reason}`;
}

export function formatImportReport(report, extras = {}) {
  if (!report?.rows?.length) return report?.hint ? [report.hint] : [];
  const lines = report.rows.map(formatRow);
  if (extras.renamed) lines.push(`Renamed ${extras.renamed}.`);
  if (extras.removed) lines.push(`Removed ${extras.removed} no longer on the service.`);
  if (report.hint) lines.push(report.hint);
  return lines;
}

function stoppedRetry(error) {
  return /not running|pair|permission|not granted/i.test(String(error ?? ''));
}

/** Lines the popup shows once an import has finished. Older saved imports have no report. */
export function visibleImportLines(state) {
  if (!state || state.running) return [];
  if (state.report?.rows?.length) {
    const lines = formatImportReport(state.report, { renamed: state.renamed, removed: state.removed });
    return state.error ? [`Import stopped: ${state.error}`, ...lines] : lines;
  }
  if (state.error) {
    const lines = [`Import stopped: ${state.error}`];
    if (stoppedRetry(state.error)) lines.push(`Retry the import. ${state.error}`);
    return lines;
  }
  return [];
}
