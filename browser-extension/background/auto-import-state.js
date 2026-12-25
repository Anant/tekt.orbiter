// The automatic import switch, and what each provider's last automatic read came to. The popup
// loads this file. The reading itself is in auto-import.js, which only the worker loads.
import { api, stored } from '../orbit.js';
import { NEW_CHATS } from '../providers/registry.js';
import { formatRow } from './import-report.js';

/**
 * Off until the person turns it on. A release that turns it on by default has to say so in
 * DISCLOSURE and raise DISCLOSURE_VERSION: that text is the only thing everyone has agreed to.
 */
export const AUTO_IMPORT_KEY = 'autoImport';
export const AUTO_RUNS_KEY = 'autoImportRuns';
export const AUTO_WINDOW_MS = 15 * 60_000;
export const AUTO_BACKOFF_MAX_MS = 4 * 60 * 60_000;

export async function autoImportOn() {
  return (await stored(AUTO_IMPORT_KEY))[AUTO_IMPORT_KEY]?.on === true;
}

export function setAutoImport(on) {
  return on
    ? api.storage.local.set({ [AUTO_IMPORT_KEY]: { on: true } })
    : api.storage.local.remove(AUTO_IMPORT_KEY);
}

/** Each 429 in a row doubles the wait, up to four hours. A read that was not refused starts over. */
export function waitAfter(throttles) {
  return Math.min(AUTO_WINDOW_MS * 2 ** throttles, AUTO_BACKOFF_MAX_MS);
}

/** When a provider may be read again. A wait longer than any this sets is a clock that was put back. */
export function dueAt(run, now) {
  const at = Number(run?.nextAt) || 0;
  return at - now > AUTO_BACKOFF_MAX_MS ? 0 : at;
}

const clock = at => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

/** What the popup shows under the switch, and what Copy import report adds to the report. */
export function autoImportLines(runs, now = Date.now()) {
  return NEW_CHATS.flatMap(({ id, name }) => {
    const run = runs?.[id];
    if (!run?.rows?.length) return [];
    const next = dueAt(run, now) > now ? `after ${clock(run.nextAt)}` : `when a ${name} tab is open`;
    return [
      ...run.rows.map(row => `Automatic, ${clock(run.at)}: ${formatRow(row)}`),
      `${name} is read again ${next}.`,
    ];
  });
}
