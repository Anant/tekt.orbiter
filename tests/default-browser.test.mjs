import assert from 'node:assert/strict';
import test from 'node:test';
import { defaultBrowserOptions, keptDefaultBrowser, launchStatus, openFailure, openingStatus, resolveDefaultBrowser, selectedDefaultBrowser } from '../src/default-browser.mjs';
import { mergeWorkspace } from '../src/workspace.mjs';

const brave = {
  origin: 'chrome-extension://abcdefghijklmnopabcdefghijklmnop browser:Brave',
  label: 'Work laptop',
  kind: 'Brave',
};
const firefox = { origin: 'browser:firefox', label: 'Firefox', kind: 'Firefox' };

test('a default browser is a name or the system default, and the origin suffix is not a choice', () => {
  assert.equal(keptDefaultBrowser(''), '');
  assert.equal(keptDefaultBrowser('  '), '');
  assert.equal(keptDefaultBrowser('system'), '');
  assert.equal(keptDefaultBrowser('System default'), '');
  assert.equal(keptDefaultBrowser('Firefox'), 'Firefox');
  assert.equal(keptDefaultBrowser('  Brave  '), 'Brave');
  assert.equal(keptDefaultBrowser('Chrome or Edge'), '');
  assert.equal(keptDefaultBrowser('A browser'), '');
  assert.equal(keptDefaultBrowser(brave.origin), '');
  assert.equal(keptDefaultBrowser('browser:firefox'), '');
  assert.equal(keptDefaultBrowser('firefox;rm'), '');
  assert.equal(keptDefaultBrowser('line\nbreak'), '');
  assert.equal(keptDefaultBrowser('x'.repeat(41)), '');
  assert.equal(keptDefaultBrowser('x'.repeat(40)), 'x'.repeat(40));
});

test('the choice is saved when it changes and left alone when this window did not touch it', () => {
  const changed = mergeWorkspace(
    { items: [], settings: { robot: true, defaultBrowser: 'Firefox' } },
    { items: [], settings: { robot: true, defaultBrowser: 'Brave' } },
    { items: [], settings: { robot: true, defaultBrowser: 'Firefox', compact: true } },
    [],
  );
  assert.equal(changed.settings.defaultBrowser, 'Brave');
  assert.equal(changed.settings.compact, undefined);
  assert.equal(changed.settings.robot, undefined);

  const untouched = mergeWorkspace(
    { items: [], settings: { robot: true, defaultBrowser: '' } },
    { items: [], settings: { robot: true, defaultBrowser: '' } },
    { items: [], settings: { robot: true, defaultBrowser: 'Firefox' } },
    [],
  );
  assert.equal(untouched.settings.defaultBrowser, undefined);

  const cleared = mergeWorkspace(
    { items: [], settings: { defaultBrowser: 'Firefox' } },
    { items: [], settings: { defaultBrowser: '' } },
    { items: [], settings: { defaultBrowser: 'Firefox' } },
    [],
  );
  assert.equal(cleared.settings.defaultBrowser, '');
});

test('the list is the system default, paired kinds with their rename, and installed browsers', () => {
  const options = defaultBrowserOptions({
    paired: [brave, firefox, { origin: 'browser:brave', label: 'Brave', kind: 'Brave' }, { label: 'Somewhere', kind: 'Chrome or Edge' }],
    installed: [{ name: 'Brave' }, { name: 'Edge' }, 'Safari'],
    selected: 'Opera',
  });
  assert.deepEqual(options.map(option => option.id), ['', 'Brave', 'Firefox', 'Edge', 'Safari', 'Opera']);
  assert.equal(options[0].label, 'System default');
  assert.equal(options[1].label, 'Work laptop (Brave)');
  assert.equal(options[2].label, 'Firefox');
  assert.equal(options[3].label, 'Edge');
  assert.equal(options.find(option => option.id === 'Opera').unavailable, true);
  assert.equal(options.some(option => String(option.id).includes('browser:')), false);
  assert.equal(options.some(option => option.label === 'Chrome or Edge'), false);
  assert.equal(selectedDefaultBrowser('brave', options), 'Brave');
  assert.equal(selectedDefaultBrowser('', options), '');
  assert.equal(selectedDefaultBrowser('browser:firefox', options), '');
});

test('a missing, unpaired, or forgotten browser opens in the system default and says so', () => {
  const quiet = { browser: 'Brave', status: '', reason: '' };
  assert.deepEqual(resolveDefaultBrowser('', { paired: [brave], installed: [] }), { browser: '', status: '', reason: '' });
  assert.deepEqual(resolveDefaultBrowser('system', { paired: [], installed: [] }), { browser: '', status: '', reason: '' });
  assert.deepEqual(
    resolveDefaultBrowser('Brave', { paired: [], installed: [{ name: 'Brave' }], installedKnown: true }),
    quiet,
  );
  assert.deepEqual(
    resolveDefaultBrowser('brave', { paired: [brave], installed: [{ name: 'Brave' }] }),
    quiet,
  );

  const missing = resolveDefaultBrowser('Brave', {
    paired: [brave],
    installed: [{ name: 'Firefox' }],
    installedKnown: true,
  });
  assert.equal(missing.browser, '');
  assert.equal(missing.reason, 'missing');
  assert.equal(missing.status, 'Brave is not installed, so this opens in the system default browser.');

  const unpaired = resolveDefaultBrowser('Brave', {
    paired: [firefox],
    installed: [{ name: 'Firefox' }],
    installedKnown: true,
  });
  assert.equal(unpaired.browser, '');
  assert.equal(unpaired.reason, 'unpaired');
  assert.equal(unpaired.status, 'Brave is no longer paired, so this opens in the system default browser.');

  const forgotten = resolveDefaultBrowser('Brave', { paired: [], installed: [], installedKnown: true });
  assert.equal(forgotten.browser, '');
  assert.equal(forgotten.reason, 'forgotten');
  assert.equal(forgotten.status, 'The paired browsers were forgotten, so Brave opens in the system default browser.');

  const waiting = resolveDefaultBrowser('Brave', { paired: [], installed: [], installedKnown: false });
  assert.deepEqual(waiting, { browser: 'Brave', status: '', reason: '' });
  assert.equal(
    openingStatus(waiting, { fallback: 'Brave is not installed, so this opens in the system default browser.' }),
    'Brave is not installed, so this opens in the system default browser.',
  );
  assert.equal(openingStatus(missing, { fallback: 'from the launcher' }), missing.status);
  assert.equal(openingStatus({ status: '' }, { warning: 'Safari has no profile flag.' }), 'Safari has no profile flag.');
  assert.equal(openingStatus({ status: '' }, {}), '');
});

test('a launch asks the machine, and a fallback names unpaired, forgotten, or missing', () => {
  const notInstalled = { fallback: 'Brave is not installed, so this opens in the system default browser.' };
  assert.equal(launchStatus('Brave', [brave], { browser: 'Brave', fallback: null }), '');
  assert.equal(
    launchStatus('Brave', [brave], notInstalled),
    'Brave is not installed, so this opens in the system default browser.',
  );
  assert.equal(
    launchStatus('Brave', [firefox], notInstalled),
    'Brave is no longer paired, so this opens in the system default browser.',
  );
  assert.equal(
    launchStatus('Brave', [], notInstalled),
    'The paired browsers were forgotten, so Brave opens in the system default browser.',
  );
  assert.equal(launchStatus('', [], notInstalled), notInstalled.fallback);
  assert.equal(launchStatus('Brave', [], { warning: 'left as it was' }), 'left as it was');
});

test('an open that fails names the failure', () => {
  assert.equal(openFailure('Could not open Firefox: no such file'), 'Could not open Firefox: no such file');
  assert.equal(openFailure(new Error('the browser exited')), 'the browser exited');
  assert.equal(openFailure(''), 'Could not open the link. Check your default browser.');
  assert.equal(openFailure(null), 'Could not open the link. Check your default browser.');
});
