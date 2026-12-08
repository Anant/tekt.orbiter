import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { browserNameError, clampBrowserName, nextBrowserDraft, renameNotice } from '../src/browser-name.mjs';

const emoji = '😀';

test('a browser name counts Unicode characters, so forty emoji fit', () => {
  assert.equal([...clampBrowserName(emoji.repeat(21))].length, 21);
  assert.equal([...clampBrowserName(emoji.repeat(41))].length, 40);
  assert.equal(browserNameError(emoji.repeat(40)), null);
  assert.equal(browserNameError(emoji.repeat(41)), 'Name the browser with 1 to 40 characters.');
  assert.equal(browserNameError('   '), 'Name the browser with 1 to 40 characters.');
  assert.equal(browserNameError('Work laptop'), null);
  assert.equal(browserNameError('line\nbreak'), 'That name has a character a browser name cannot use.');
});

test('a string rejection from rename_browser is shown as itself', () => {
  assert.equal(renameNotice('That browser is not paired.'), 'That browser is not paired.');
  assert.equal(renameNotice('Name the browser with 1 to 40 characters.'), 'Name the browser with 1 to 40 characters.');
  assert.equal(renameNotice(new Error('the service stopped')), 'the service stopped');
  assert.equal(renameNotice(''), 'Could not rename that browser.');
  assert.equal(renameNotice(new Error('  ')), 'Could not rename that browser.');
  assert.equal(renameNotice(null), 'Could not rename that browser.');
});

test('a newer draft survives the saved label coming back', () => {
  assert.equal(nextBrowserDraft({ draft: 'Chrome or Edge', saved: 'Chrome or Edge', previousSaved: 'Chrome or Edge', submitted: null }), 'Chrome or Edge');
  assert.equal(nextBrowserDraft({ draft: 'Work', saved: 'Chrome or Edge', previousSaved: 'Chrome or Edge', submitted: null }), 'Work');
  assert.equal(nextBrowserDraft({ draft: 'Work', saved: 'Work', previousSaved: 'Chrome or Edge', submitted: 'Work' }), 'Work');
  assert.equal(nextBrowserDraft({ draft: 'Work laptop', saved: 'Work', previousSaved: 'Chrome or Edge', submitted: 'Work', editedAfterSubmit: true }), 'Work laptop');
  assert.equal(nextBrowserDraft({ draft: '  Work  ', saved: 'Work', previousSaved: 'Chrome or Edge', submitted: '  Work  ' }), 'Work');
  assert.equal(nextBrowserDraft({ draft: 'Chrome or Edge', saved: 'Work', previousSaved: 'Chrome or Edge', submitted: 'Work', editedAfterSubmit: true }), 'Chrome or Edge');
});

test('each rename form is keyed by origin and shows that origin', () => {
  const source = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.match(source, /key=\{client\.origin\}/);
  assert.match(source, /className="browser-origin"/);
  assert.match(source, /aria-label=\{`Name for \$\{client\.origin\}`\}/);
  assert.equal(source.includes('maxLength'), false);
  assert.equal(source.includes('client.label}'), false);
});
