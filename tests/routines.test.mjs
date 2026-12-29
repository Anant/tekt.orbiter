import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import {
  emptyBook, expandPrompt, fillPrompt, findPrompt, findRoutine, readPreviewBook,
  sanitizeBook, withPromptName, writePreviewBook,
} from '../src/routines.mjs';
import { parseCommand, routeCommand } from '../src/voice-routing.mjs';
import { rowMenu } from '../src/row-menu.mjs';

test('a prompt fills the saved item and leaves other braces alone', () => {
  assert.equal(
    fillPrompt('Read {title} at {url} ({provider}): {note}. Keep {other}.', {
      title: 'GTM', url: 'https://claude.ai/chat/1', provider: 'claude', note: 'pricing',
    }),
    'Read GTM at https://claude.ai/chat/1 (claude): pricing. Keep {other}.',
  );
});

test('with a saved name expands, and unknown with stays the spoken words', () => {
  const book = sanitizeBook({
    prompts: [{ id: 'p-risks', name: 'Summarise risks', text: 'Risks in {title}' }],
    routines: [],
  });
  assert.equal(withPromptName('with Summarise risks'), 'Summarise risks');
  assert.equal(expandPrompt('with Summarise risks', book, { title: 'GTM' }), 'Risks in GTM');
  assert.equal(expandPrompt('with care', book, { title: 'GTM' }), 'with care');
  assert.equal(findPrompt(book, 'summarise risks').id, 'p-risks');
});

test('two prompts cannot share a name, and a routine needs a step', () => {
  assert.throws(() => sanitizeBook({
    prompts: [
      { id: 'p-a', name: 'Risks', text: 'one' },
      { id: 'p-b', name: 'risks', text: 'two' },
    ],
  }), /Two prompts/);
  assert.throws(() => sanitizeBook({
    routines: [{ id: 'r-a', name: 'morning', steps: [] }],
  }), /no steps/);
});

test('the preview keeps the same readable book', () => {
  const store = new Map();
  const storage = {
    getItem: key => store.get(key) ?? null,
    setItem: (key, value) => { store.set(key, value); },
  };
  const saved = writePreviewBook({
    prompts: [{ id: 'p-1', name: 'Risks', text: 'Risks in {title}' }],
    routines: [{ id: 'r-1', name: 'morning', steps: ['open GTM'] }],
  }, storage);
  assert.deepEqual(readPreviewBook(storage), saved);
  assert.equal(findRoutine(saved, 'Morning').steps[0], 'open GTM');
  assert.deepEqual(readPreviewBook({ getItem: () => null }), emptyBook());
});

test('saying run names a routine, and prime is ask', () => {
  assert.deepEqual(parseCommand('run morning'), { intent: 'routine', name: 'morning' });
  assert.deepEqual(routeCommand('run morning'), { kind: 'routine', name: 'morning' });
  assert.deepEqual(parseCommand('prime GTM with Summarise risks'), { intent: 'ask', request: 'GTM with Summarise risks' });
});

test('a chat row offers Prime with, and a project does not', () => {
  const chat = rowMenu({ title: 'GTM', url: 'https://claude.ai/chat/1', type: 'chat' });
  assert.equal(chat.find(action => action.id === 'prime-with').disabled, false);
  const project = rowMenu({ title: 'Apollo', url: 'https://claude.ai/project/1', type: 'project' });
  assert.equal(project.find(action => action.id === 'prime-with').disabled, true);
});

test('saved prompts stay out of the workspace save path', () => {
  const save = readSource(new URL('../src-tauri/src/main.rs', import.meta.url));
  const store = readSource(new URL('../src-tauri/src/store.rs', import.meta.url));
  const service = readSource(new URL('../src-tauri/src/service.rs', import.meta.url));
  assert.match(save, /routines_load/);
  assert.doesNotMatch(store, /routines\.json/);
  assert.doesNotMatch(service, /routines\.json/);
  const rust = readSource(new URL('../src-tauri/src/routines.rs', import.meta.url));
  assert.match(rust, /routines\.json/);
  assert.doesNotMatch(rust, /save_data|fn save_workspace/);
});

test('an unreadable book is not replaced, and a new-chat prompt keeps {provider} until a tool is chosen', () => {
  const rust = readSource(new URL('../src-tauri/src/routines.rs', import.meta.url));
  assert.match(rust, /if path\.exists\(\) \{\s*load\(path\)\?/);
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.match(app, /pick\.provider\?fillPrompt\(prompt\.text,\{provider:pick\.provider\.id\}\):prompt\.text/);
  const panel = readSource(new URL('../src/settings/RoutinesSection.tsx', import.meta.url));
  assert.match(panel, /disabled=\{!ready\}/);
});

test('Settings can edit the readable file, and a routine never claims to send', () => {
  const panel = readSource(new URL('../src/settings/RoutinesSection.tsx', import.meta.url));
  assert.match(panel, /Saved prompts and routines/);
  assert.match(panel, /never sends/);
  assert.match(panel, /routines_save/);
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.match(app, /Prime with/);
  assert.match(app, /never sent/);
});
