// An upgrade from a build that only indexed Grok chats. The pairing token already in this
// browser is what the import uses. Nothing here opens pairing or replaces the token.
import { api, stored } from '../orbit.js';
import { IMPORT_EPOCH } from '../providers.js';
import { runImport } from './import.js';
import { onMessage } from './messages.js';

let catchUp = null;

function scheduleGrokCatchUp() {
  catchUp ??= (async () => {
    const saved = await stored(['token', 'importEpoch']);
    if (typeof saved.token !== 'string' || !saved.token || saved.importEpoch === IMPORT_EPOCH) return;
    await runImport(['grok'], { quiet: true });
  })().finally(() => { catchUp = null; });
  return catchUp;
}

export function registerCatchUp() {
  api.runtime.onInstalled?.addListener(details => {
    if (details?.reason === 'update') void scheduleGrokCatchUp();
  });
  api.runtime.onStartup?.addListener(() => { void scheduleGrokCatchUp(); });
  onMessage('import-if-due', (_message, _sender, respond) => {
    void scheduleGrokCatchUp();
    respond({ started: true });
    return false;
  });
}
