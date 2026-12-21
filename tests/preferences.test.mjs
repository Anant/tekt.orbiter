import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { ago, ASSISTANT_STATUSES, assistantDetail, assistantFromReport, assistantMark, checklistKey, checklistVisible, connectedBrowserName, controlEnabled, copiedValue, countIndex, defaultSettingsFocus, focusSettings, groups, indexLine, itemsAfterResync, lastSyncLine, otherClientGuidance, pairingLine, requiredOpenIds, RESTORE_WARNING, restoreConfirm, resyncNotice, settingsSectionOrder, settingsTabKey, setupSection, settingsTabs, settledDismissal, setupLine, setupMark, setupSteps, shownPairOrigin, writeDismissed } from '../src/preference-groups.mjs';
import { APP_VERSION, channelLabel, explicitUpdateFailure, updateChannel, updateFailure, withTimeout } from '../src/updates.mjs';

const token = 'ab'.repeat(32);
const url = 'http://127.0.0.1:41479/mcp';
const connection = JSON.stringify({
  mcpServers: {
    Orbiter: { url, headers: { Authorization: `Bearer ${token}` } },
  },
}, null, 2);
const link = { url, connection };

test('settings order, keyboard navigation and saved destinations', () => {
  assert.deepEqual(settingsSectionOrder(), ['Sync', 'Providers', 'Pill & Robot', 'Voice', 'Opening Chats', 'Updates & About', 'Pair Browser', 'Agents / MCP', 'AI Models']);
  assert.deepEqual(settingsTabs.map(tab => tab.title), ['Work', 'Preferences', 'Connect']);
  const ids = settingsTabs.map(tab => tab.id);
  assert.equal(settingsTabKey('work', 'ArrowLeft', ids), 'connect');
  assert.equal(settingsTabKey('work', 'ArrowRight', ids), 'preferences');
  assert.equal(settingsTabKey('appearance', 'ArrowUp', settingsTabs[1].sections), 'advanced');
  assert.deepEqual(defaultSettingsFocus(), { tab: 'work', section: 'providers' });
  assert.deepEqual(defaultSettingsFocus(setupSteps({})), { tab: 'connect', section: 'pairing' });
  assert.deepEqual(defaultSettingsFocus(setupSteps({native:true, service:true, paired:true, chats:1})), defaultSettingsFocus());
  assert.deepEqual(focusSettings({tab:'more'}), {tab:'preferences', section:'appearance'});
  assert.deepEqual(focusSettings({tab:'setup'}), focusSettings('pairing'));
  assert.deepEqual(focusSettings('about'), {tab:'preferences', section:'advanced'});
  assert.deepEqual(setupSteps({}).map(step => setupSection(step.id)), ['pairing', 'pairing', 'sync', 'connection']);
  assert.equal(focusSettings('nope'), null);
  const providers = groups.find(group => group.id === 'providers');
  assert.deepEqual(providers.controls.map(control => control.label), ['Claude', 'ChatGPT', 'Grok', 'Gemini', 'Copilot']);
  assert.deepEqual(groups.find(group => group.id === 'pairing').controls.map(control => control.label), ['Install Orbiter Link', 'Pair a browser', 'Forget pairing']);
  assert.deepEqual(groups.find(group => group.id === 'connection').controls.map(control => control.label), ['Check and repair', 'Copy connection JSON', 'Copy MCP URL']);
  assert.deepEqual(groups.find(group => group.id === 'sync').controls.map(control => control.label), ['Re-sync now', 'Backup', 'Restore']);
  assert.deepEqual(groups.find(group => group.id === 'advanced').controls.map(control => control.label), ['Release channel', 'Check now']);
  assert.deepEqual(groups.find(group => group.id === 'behavior').controls.map(control => control.label), ['Default browser', 'Provider browser', 'Type into an open chat']);
  assert.deepEqual(groups.find(group => group.id === 'appearance').controls.map(control => control.label), ['3D robot', 'Move the pill']);
  assert.deepEqual(groups.find(group => group.id === 'voice').controls.map(control => control.label), ['Microphone', 'Push to talk']);
  assert.equal(groups.some(group => group.controls.some(control => control.id === 'sync' || control.note === 'Coming soon')), false);
});

test('the panel has no dead Sync or Show Grok control', () => {
  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  const places = readFileSync(new URL('../src/placement.mjs', import.meta.url), 'utf8');
  assert.equal(panel.includes('Coming soon'), false);
  assert.equal(panel.includes('Show Grok'), false);
  assert.equal(panel.includes('settingsTabs.map'), true);
  assert.equal(panel.includes('role="tablist"'), true);
  assert.equal(panel.includes('aria-expanded'), true);
  assert.equal(panel.includes('settingsTabKey'), true);
  assert.equal(panel.includes('title(id)'), true);
  for (const label of ['Re-sync now', 'Check now', 'Release channel', 'Forget pairing', 'Copy connection JSON', '3D robot', 'Move the pill', 'Push to talk', 'Default browser', 'Provider browser', 'Default browser for ', 'Type into an open chat', 'Microphone']) {
    assert.equal(panel.includes(label), true, label);
  }
  assert.equal(panel.includes('PILL_PLACES.map'), true);
  for (const label of ['Under the cursor', 'Center of the screen', 'Top left', 'Top right', 'Bottom left', 'Bottom right']) {
    assert.equal(places.includes(label), true, label);
  }
  assert.equal(panel.includes('Cmd + Option + Shift + M'), true);
  assert.equal(panel.includes('Ctrl + Alt + Shift + M'), true);
  const rust = readFileSync(new URL('../src-tauri/src/main.rs', import.meta.url), 'utf8');
  assert.equal(rust.includes('Cmd + Option + Shift + M'), true);
  assert.equal(rust.includes('Ctrl + Alt + Shift + M'), true);
  assert.equal(rust.includes('Code::KeyM'), true);
  assert.equal(rust.includes('Code::Space'), true);
});

test('sync cannot be activated, and the other controls follow the service', () => {
  const states = [{}, { native: true }, { native: true, service: true }, { native: true, service: true, paired: true, ready: true }];
  for (const state of states) assert.equal(controlEnabled('sync', state), false);
  assert.equal(controlEnabled('resync', {}), false);
  assert.equal(controlEnabled('resync', { ready: true }), true);
  assert.equal(controlEnabled('check-updates', { ready: true }), false);
  assert.equal(controlEnabled('check-updates', { native: true }), true);
  assert.equal(controlEnabled('release-channel', { native: true }), true);
  assert.equal(controlEnabled('release-channel', {}), false);
  assert.equal(controlEnabled('robot', {}), false);
  assert.equal(controlEnabled('robot', { ready: true }), true);
  assert.equal(controlEnabled('pill-place', {}), false);
  assert.equal(controlEnabled('pill-place', { ready: true }), true);
  assert.equal(controlEnabled('default-browser', {}), false);
  assert.equal(controlEnabled('default-browser', { native: true }), false);
  assert.equal(controlEnabled('default-browser', { ready: true }), true);
  assert.equal(controlEnabled('provider-browser', {}), false);
  assert.equal(controlEnabled('provider-browser', { native: true }), false);
  assert.equal(controlEnabled('provider-browser', { ready: true }), true);
  assert.equal(controlEnabled('insert-draft', {}), false);
  assert.equal(controlEnabled('insert-draft', { ready: true }), true);
  assert.equal(controlEnabled('push-to-talk', { ready: true }), false);
  assert.equal(controlEnabled('push-to-talk', { native: true, ready: true }), true);
  assert.equal(controlEnabled('copy-url', {}), false);
  assert.equal(controlEnabled('copy-connection', { native: true }), false);
  assert.equal(controlEnabled('copy-url', { native: true, service: true }), true);
  assert.equal(controlEnabled('copy-connection', { native: true, service: true }), true);
  assert.equal(controlEnabled('connect-claude', { native: true }), true);
  assert.equal(controlEnabled('connect-claude', {}), false);
  assert.equal(controlEnabled('forget-pairing', { native: true, service: true }), true);
  assert.equal(controlEnabled('forget-pairing', { native: true, paired: true }), false);
  assert.equal(controlEnabled('forget-pairing', {}), false);
  assert.equal(controlEnabled('backup', {}), true);
  assert.equal(controlEnabled('restore', {}), false);
  assert.equal(controlEnabled('restore', { ready: true }), true);
  assert.equal(controlEnabled('install-link', { native: true, service: true }), true);
});

test('the update channel is read from the version, and Check now speaks when the timer would stay quiet', () => {
  const pkg = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
  const tauri = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
  assert.equal(pkg.version, APP_VERSION);
  assert.equal(tauri.version, APP_VERSION);
  assert.equal(updateChannel('0.3.0-alpha.3'), 'alpha');
  assert.equal(updateChannel('0.3.0'), 'release');
  assert.equal(channelLabel('alpha'), 'Alpha');
  assert.equal(channelLabel('release'), 'Release');
  assert.equal(updateFailure(Error('error sending request')), '');
  assert.equal(explicitUpdateFailure(Error('error sending request')), 'Could not reach the update source.');
  assert.match(explicitUpdateFailure(Error('signature was tampered')), /tampered/);
});

test('live status names the pairing, the index, and the last import', () => {
  const now = 1_700_000_000_000;
  assert.equal(ago(now - 120_000, now), '2 minutes ago');
  assert.equal(ago(now - 30_000, now), 'just now');
  assert.equal(ago(now - 60_000, now), '1 minute ago');
  assert.equal(pairingLine([], now), 'Not paired. Pair a browser once, then chats you save there appear here.');
  assert.equal(pairingLine([{ label: 'Chrome', paired_at: now - 120_000, last_seen: now - 120_000 }], now), 'Paired with Chrome, last seen 2 minutes ago.');
  assert.equal(pairingLine([
    { label: 'Chrome', paired_at: 1, last_seen: now - 120_000 },
    { label: 'Firefox', paired_at: 1, last_seen: now - 3_600_000 },
  ], now), 'Paired with Chrome and Firefox. Last seen 2 minutes ago.');
  assert.equal(pairingLine([{ label: 'Brave', kind: 'Brave', paired_at: 1, last_seen: now - 120_000 }], now), 'Paired with Brave, last seen 2 minutes ago.');
  assert.equal(pairingLine([{ label: 'Work laptop', kind: 'Brave', paired_at: 1, last_seen: now - 120_000 }], now), 'Paired with Work laptop (Brave), last seen 2 minutes ago.');
  assert.equal(connectedBrowserName({ label: 'Edge', kind: 'Edge' }), 'Edge');
  assert.equal(shownPairOrigin('chrome-extension://abcdefghijklmnopabcdefghijklmnop browser:Brave'), 'chrome-extension://abcdefghijklmnopabcdefghijklmnop');
  assert.equal(shownPairOrigin('browser:firefox'), 'browser:firefox');
  assert.equal(indexLine({ chats: 1240, projects: 0 }), '1,240 chats indexed');
  assert.equal(indexLine({ chats: 1, projects: 0 }), '1 chat indexed');
  assert.equal(indexLine({ chats: 1240, projects: 18 }), '1,240 chats indexed and 18 projects');
  assert.equal(indexLine({ chats: 0, projects: 0 }), 'Nothing indexed yet.');
  assert.equal(lastSyncLine(now - 120_000, now), 'Last sync 2 minutes ago.');
  assert.equal(lastSyncLine(null, now), 'No import yet. Open Orbiter Link and import your chats.');
  assert.equal(resyncNotice({ chats: 1240, projects: 0, last_import: now - 120_000 }, now), '1,240 chats indexed. Last sync 2 minutes ago.');
  assert.equal(countIndex([{ type: 'chat' }, { type: 'project' }, { type: 'chat' }]).chats, 2);
  assert.equal(countIndex([{ type: 'chat' }, { type: 'project' }]).projects, 1);
});

test('a hung manifest read does not run forever', async () => {
  await assert.rejects(() => withTimeout(() => new Promise(() => {}), 30), /timed out/);
  assert.equal(await withTimeout(() => 'ready', 30), 'ready');
});

test('re-sync drops a row the database no longer has and keeps a newer local edit', () => {
  const stored = [{ id: 'a', updated: 2, title: 'stored' }, { id: 'd', updated: 3, title: 'new' }];
  const local = [{ id: 'a', updated: 5, title: 'edited' }, { id: 'c', updated: 9, title: 'removed upstream' }];
  assert.deepEqual(itemsAfterResync(local, stored).map(item => item.id), ['a', 'd']);
  assert.equal(itemsAfterResync(local, stored).find(item => item.id === 'a').title, 'edited');
  assert.deepEqual(itemsAfterResync(local, stored, ['a']).map(item => item.id), ['d']);
  assert.deepEqual(itemsAfterResync([], [{ id: 'only', updated: 1 }]).map(item => item.id), ['only']);
});

test('the URL copy has no token and the connection copy is the only one that does', () => {
  assert.equal(copiedValue(link, 'copy-url'), url);
  assert.equal(copiedValue(link, 'copy-connection'), connection);
  assert.equal(copiedValue(link, 'copy-url').includes(token), false);
  assert.equal(copiedValue({ url: `${url}?token=${token}`, connection }, 'copy-url'), null);
  assert.equal(copiedValue({ url: `http://127.0.0.1:41479/mcp/${token}`, connection: connection.replace(url, `http://127.0.0.1:41479/mcp/${token}`) }, 'copy-connection'), null);
  assert.equal(copiedValue({ url, connection: connection.replace(token, `${token}${token}`) }, 'copy-connection'), null);
  assert.equal(copiedValue(link, 'sync'), null);
});

test('first-run setup follows pairing and the index, and the panel shows it', () => {
  const fresh = setupSteps({ native: true, service: true, paired: false, chats: 0, projects: 0 });
  assert.deepEqual(fresh.map(step => [step.id, step.done, step.optional]), [
    ['install', false, false],
    ['pair', false, false],
    ['import', false, false],
    ['assistant', null, true],
  ]);
  assert.match(setupLine(fresh), /Install Orbiter Link/);
  assert.equal(setupMark(fresh[0]), 'To do.');
  assert.equal(setupMark(fresh[3]), 'Optional.');
  const paired = setupSteps({ native: true, service: true, paired: true, chats: 0, projects: 0 });
  assert.equal(paired.find(step => step.id === 'install').done, true);
  assert.equal(paired.find(step => step.id === 'pair').done, true);
  assert.equal(paired.find(step => step.id === 'import').done, false);
  assert.match(setupLine(paired), /Nothing indexed yet/);
  const done = setupSteps({ native: true, service: true, paired: true, chats: 2, projects: 1 });
  assert.equal(done.filter(step => !step.optional).every(step => step.done === true), true);
  assert.match(setupLine(done), /Orbiter Link is paired/);
  assert.match(done.find(step => step.id === 'import').detail, /2 chats indexed and 1 project/);
  const down = setupSteps({ native: true, service: false, paired: false, chats: 0, projects: 0 });
  assert.equal(down[0].done, null);
  assert.equal(setupMark(down[0]), 'Not checked.');
  assert.match(setupLine(down), /companion service is not running/);
  const preview = setupSteps({ native: false, service: false, paired: false, chats: 3, projects: 0 });
  assert.equal(preview.find(step => step.id === 'install').done, null);
  assert.equal(preview.find(step => step.id === 'import').done, true);
  assert.match(setupLine(preview), /Load Orbiter Link from the desktop app/);
  assert.notEqual(preview[0].detail, preview[1].detail);
  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.equal(panel.includes('setupLine(steps)'), true);
  assert.equal(panel.includes('setupSteps('), true);
  assert.equal(panel.includes('setupMark(step)'), true);
  assert.equal(panel.includes('aria-label="First-run checklist"'), true);
  assert.equal(panel.includes('Dismiss checklist'), true);
  assert.equal(panel.includes('Show checklist'), true);
  assert.equal(panel.includes('checklistVisible'), true);
  assert.equal(panel.includes('settledDismissal'), true);
  assert.equal(panel.includes('check_claude_desktop'), true);
  assert.equal(panel.includes("invoke<ClaudeReport>('connect_claude_desktop')"), true);
  assert.ok(panel.indexOf('First-run checklist') < panel.indexOf('role="tablist"'));
  assert.equal(/[0-9a-fA-F]{64}/.test(panel), false);
});

test('the checklist advances as each step completes and a dismiss does not hide a later step', () => {
  const base = { native: true, service: true, chats: 0, projects: 0, assistant: 'unchecked' };
  const fresh = setupSteps({ ...base, paired: false });
  assert.deepEqual(fresh.map(step => step.done), [false, false, false, null]);
  assert.deepEqual(requiredOpenIds(fresh), ['install', 'pair', 'import']);
  assert.equal(checklistVisible('', fresh, false), true);
  const storage = { value: '', getItem: () => storage.value, setItem: (_key, value) => { storage.value = value; } };
  const hidden = writeDismissed(storage, fresh);
  assert.equal(hidden, checklistKey(fresh));
  assert.equal(checklistVisible(hidden, fresh, false), false);
  assert.equal(checklistVisible(hidden, fresh, true), true);
  const opening = setupSteps({ ...base, paired: [], pairingOpen: true });
  assert.match(opening.find(step => step.id === 'pair').detail, /Pairing is open/);
  assert.equal(opening.find(step => step.id === 'pair').done, false);
  const paired = setupSteps({ ...base, paired: [{ label: 'Chrome', kind: 'Chrome' }] });
  assert.equal(paired.find(step => step.id === 'install').done, true);
  assert.equal(paired.find(step => step.id === 'pair').done, true);
  assert.equal(paired.find(step => step.id === 'pair').detail, 'Paired with Chrome.');
  assert.deepEqual(requiredOpenIds(paired), ['import']);
  assert.equal(settledDismissal(hidden, paired), 'import');
  assert.equal(checklistVisible(hidden, paired, false), false);
  const imported = setupSteps({ ...base, paired: true, chats: 4, projects: 1 });
  assert.deepEqual(requiredOpenIds(imported), []);
  assert.match(imported.find(step => step.id === 'import').detail, /4 chats indexed and 1 project/);
  assert.equal(checklistVisible(hidden, imported, false), false);
  assert.match(setupLine(imported), /Orbiter Link is paired/);
  const stale = setupSteps({ ...base, paired: true, chats: 4, projects: 1, assistant: 'stale' });
  assert.equal(checklistVisible('', stale, false), true);
  const dismissedStale = writeDismissed(storage, stale);
  assert.equal(checklistVisible(dismissedStale, stale, false), false);
  const repaired = setupSteps({ ...base, paired: true, chats: 4, projects: 1, assistant: 'repaired' });
  assert.equal(repaired.find(step => step.id === 'assistant').done, true);
  assert.equal(settledDismissal(dismissedStale, repaired), '');
  assert.equal(checklistVisible('', repaired, false), false);
});

test('a resolved dismiss does not hide the same steps when they open again', () => {
  const saved = { native: true, service: true, chats: 2, projects: 0, assistant: 'unchecked' };
  const unpaired = setupSteps({ ...saved, paired: false });
  assert.equal(checklistKey(unpaired), 'install,pair');
  let stored = checklistKey(unpaired);
  assert.equal(checklistVisible(stored, unpaired, false), false);
  const paired = setupSteps({ ...saved, paired: true });
  stored = settledDismissal(stored, paired);
  assert.equal(stored, '');
  const forgotten = setupSteps({ ...saved, paired: false });
  assert.equal(checklistVisible(stored, forgotten, false), true);

  const stale = setupSteps({ ...saved, paired: true, assistant: 'stale' });
  stored = checklistKey(stale);
  assert.equal(stored, 'assistant:stale');
  assert.equal(checklistVisible(stored, stale, false), false);
  const unknown = setupSteps({ ...saved, paired: true, assistant: 'unchecked' });
  assert.equal(settledDismissal(stored, unknown), 'assistant:stale');
  assert.equal(checklistVisible(stored, unknown, false), false);
  const fixed = setupSteps({ ...saved, paired: true, assistant: 'repaired' });
  stored = settledDismissal(stored, fixed);
  assert.equal(stored, '');
  const staleAgain = setupSteps({ ...saved, paired: true, assistant: 'stale' });
  assert.equal(checklistVisible(stored, staleAgain, false), true);
});

test('each assistant status has its own mark and detail', () => {
  const marks = {
    unchecked: 'Optional.',
    missing: 'Not connected.',
    valid: 'Done.',
    stale: 'Out of date.',
    malformed: 'Left unchanged.',
    repaired: 'Done.',
  };
  const seen = new Set();
  for (const status of ASSISTANT_STATUSES) {
    const steps = setupSteps({ native: true, service: true, paired: true, chats: 1, projects: 0, assistant: status });
    const step = steps.find(item => item.id === 'assistant');
    assert.equal(step.status, status);
    assert.equal(step.optional, true);
    assert.equal(assistantMark(status), marks[status]);
    assert.equal(setupMark(step), marks[status]);
    const detail = assistantDetail(status);
    assert.equal(step.detail, detail);
    assert.equal(seen.has(detail), false, status);
    seen.add(detail);
    if (status === 'malformed') assert.match(detail, /left unchanged/);
    if (status === 'valid' || status === 'repaired') assert.equal(step.done, true);
    else if (status === 'unchecked') assert.equal(step.done, null);
    else assert.equal(step.done, false);
  }
  assert.equal(assistantFromReport({ status: 'stale' }), 'stale');
  assert.equal(assistantFromReport({ status: 'nope' }), 'unchecked');
  assert.equal(assistantFromReport(null), 'unchecked');
  const guidance = otherClientGuidance();
  assert.deepEqual(guidance.map(item => item.id), ['chatgpt', 'cursor', 'grok', 'grok-bot', 'claude-code']);
  for (const item of guidance) {
    assert.match(item.detail, /does not write|does not open/);
    assert.equal(/[0-9a-fA-F]{64}/.test(item.detail), false);
  }
  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.equal(panel.includes('OtherClients'), true);
  assert.match(panel, /does not write a config for ChatGPT, Cursor, Grok, Grok Bot, or Claude Code/);
});

test('local setup names the streamable HTTP transport for each client', () => {
  const guide = readFileSync(new URL('../INSTALL.md', import.meta.url), 'utf8');
  for (const heading of ['### Claude', '### ChatGPT', '### Grok', '### Grok Bot', '### Cursor']) {
    assert.equal(guide.includes(heading), true, heading);
  }
  assert.match(guide, /Streamable HTTP/);
  assert.match(guide, /POST \/mcp/);
  assert.match(guide, /127\.0\.0\.1/);
  assert.match(guide, /<pairing token>/);
  assert.match(guide, /no event stream|There is no event stream|405/);
  assert.equal(/[0-9a-f]{64}/.test(guide), false);
  assert.match(guide, /does not listen on the LAN|not on the LAN|loopback only/i);
});

test('the Pair setup step names each paired browser and keeps the Install and unpaired texts', () => {
  const base = { native: true, service: true, chats: 0, projects: 0 };
  const pairOf = paired => setupSteps({ ...base, paired }).find(step => step.id === 'pair');
  const installOf = paired => setupSteps({ ...base, paired }).find(step => step.id === 'install');

  assert.equal(pairOf([]).done, false);
  assert.equal(pairOf([]).detail, 'Choose Pair a browser, then Pair with Orbiter in Orbiter Link.');
  assert.equal(
    setupSteps({ ...base, paired: [], pairingOpen: true }).find(step => step.id === 'pair').detail,
    'Pairing is open. In Orbiter Link, choose Pair with Orbiter. This step updates when the browser connects.',
  );

  const one = [{ label: 'Chrome', kind: 'Chrome' }];
  assert.equal(pairOf(one).done, true);
  assert.equal(pairOf(one).detail, 'Paired with Chrome.');
  assert.equal(installOf(one).detail, 'Orbiter Link has paired, so it is installed.');

  assert.equal(pairOf([{ label: 'Work laptop', kind: 'Brave' }]).detail, 'Paired with Work laptop (Brave).');
  assert.equal(
    pairOf([{ label: 'Chrome', kind: 'Chrome' }, { label: 'Firefox', kind: 'Firefox' }]).detail,
    'Paired with Chrome and Firefox.',
  );
  assert.equal(
    pairOf([{ label: 'Chrome', kind: 'Chrome' }, { label: 'Firefox', kind: 'Firefox' }, { label: 'Work laptop', kind: 'Brave' }]).detail,
    'Paired with Chrome, Firefox, and Work laptop (Brave).',
  );

  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.match(panel, /setupSteps\(\{[^}]*paired:\s*service\?\.paired/);
});

test('Restore asks in the panel and never calls window.confirm', () => {
  assert.deepEqual(restoreConfirm(false, 'arm'), { armed: true, open: false });
  assert.deepEqual(restoreConfirm(true, 'confirm'), { armed: false, open: true });
  assert.deepEqual(restoreConfirm(true, 'cancel'), { armed: false, open: false });
  assert.deepEqual(restoreConfirm(false, 'confirm'), { armed: false, open: false });
  assert.deepEqual(restoreConfirm(false, 'cancel'), { armed: false, open: false });
  assert.match(RESTORE_WARNING, /replaces local data/);

  let armed = false;
  let opened = 0;
  const choose = action => {
    const next = restoreConfirm(armed, action);
    armed = next.armed;
    if (next.open) opened += 1;
  };
  choose('arm');
  assert.equal(opened, 0);
  choose('cancel');
  assert.equal(armed, false);
  assert.equal(opened, 0);
  choose('confirm');
  assert.equal(opened, 0);
  choose('arm');
  choose('confirm');
  assert.equal(armed, false);
  assert.equal(opened, 1);

  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.equal(/\bwindow\.confirm\s*\(/.test(panel), false);
  assert.match(panel, /if \(next\.open\) onImport\(\)/);
  const sync = panel.slice(panel.indexOf("id === 'sync'"), panel.indexOf("id === 'appearance'"));
  assert.match(sync, /chooseRestore\('arm'\)/);
  assert.match(sync, /chooseRestore\('confirm'\)/);
  assert.match(sync, /chooseRestore\('cancel'\)/);
  assert.match(sync, />Confirm restore</);
  assert.match(sync, />Cancel</);
  assert.match(sync, /\{RESTORE_WARNING\}/);
  assert.match(sync, /event\.key !== 'Escape'/);
  assert.match(sync, /stopPropagation\(\)/);
  assert.match(sync, /aria-describedby="restore-warning"/);
});
