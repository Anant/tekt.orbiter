import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { emptyData, sanitizeData } from '../src/storage.ts';

test('insertDraft defaults to off in emptyData and sanitizeData', () => {
  assert.equal(emptyData.settings.insertDraft, false);
  assert.equal(sanitizeData({}).settings.insertDraft, false);
  assert.equal(sanitizeData({ settings: {} }).settings.insertDraft, false);
  assert.equal(sanitizeData({ settings: { insertDraft: 'true' } }).settings.insertDraft, false);
  assert.equal(sanitizeData({ settings: { insertDraft: true } }).settings.insertDraft, true);
});

test('updateChannel is kept only when it is Stable or Dev', () => {
  assert.equal(sanitizeData({ settings: {} }).settings.updateChannel, undefined);
  assert.equal(sanitizeData({ settings: { updateChannel: 'dev' } }).settings.updateChannel, 'dev');
  assert.equal(sanitizeData({ settings: { updateChannel: 'stable' } }).settings.updateChannel, 'stable');
  assert.equal(sanitizeData({ settings: { updateChannel: 'nightly' } }).settings.updateChannel, undefined);
});

test('Preferences toggles keep a 33px track that cannot shrink beside a long label', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.match(css, /\.toggle\{[^}]*width:33px;[^}]*min-width:33px;[^}]*flex-shrink:0/);
  assert.match(css, /\.toggle span\{[^}]*width:13px;[^}]*flex-shrink:0/);
  assert.match(css, /\.preferences \.setting\{[^}]*gap:var\(--space-3\)/);
  assert.match(css, /\.preferences \.setting>span:first-child\{[^}]*min-width:0/);
  assert.match(css, /\.app-controls\{[^}]*flex-shrink:0/);

  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  const switches = panel.match(/role="switch"[^>]*className=\{`toggle \$\{/g) || [];
  assert.equal(switches.length, 5);
  for (const label of ['3D robot', 'Push to talk', 'Type into an open chat', 'Microphone']) {
    assert.match(panel, new RegExp(`aria-label="${label}"[^>]*className=\\{\`toggle`));
  }
});

test('Preferences selects set color-scheme: dark and explicit option colors for WebKitGTK', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.match(css, /\.pill-place select,\.choice-row select[^{]*\{[^}]*color-scheme:\s*dark/);
  assert.match(css, /\.pill-place select option,\.choice-row select option\{[^}]*background:#[0-9a-f]+;[^}]*color:#[0-9a-f]+/i);
});

test('footer Settings link has at least a 32x24 hit target and toasts sit above the footer', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  const buttonRule = css.match(/\.panel-footer button\{[^}]*min-width:(\d+)px;[^}]*min-height:(\d+)px/);
  assert.ok(buttonRule, 'expected explicit min-width and min-height on .panel-footer button');
  assert.ok(Number(buttonRule[1]) >= 32, `min-width ${buttonRule[1]} < 32`);
  assert.ok(Number(buttonRule[2]) >= 24, `min-height ${buttonRule[2]} < 24`);
  assert.match(css, /\.panel-footer button:focus-visible\{[^}]*outline:/);
  assert.match(css, /\.toast-stack\{[^}]*pointer-events:none/);
  assert.match(css, /\.toast-stack \.toast\{[^}]*pointer-events:auto/);

  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const toastsAt = app.indexOf('<div className="panel-toasts">');
  const footerAt = app.indexOf('<footer className="panel-footer">');
  assert.ok(toastsAt > 0 && footerAt > toastsAt, 'panel toasts must render above the panel footer');
});

test('Settings keeps the setup strip above the tabs and preserves the Voice and AI Models mounts', () => {
  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.match(panel, /<h2>Settings \/ Preferences<\/h2>/);
  assert.match(panel, /className="setup-strip"[\s\S]*role="tablist"/);
  const voice = panel.slice(panel.indexOf("if (id === 'voice')"), panel.indexOf("if (id === 'behavior')"));
  assert.match(voice, /<VoiceSection \/>/);
  assert.match(voice, /aria-label="Microphone"/);
  assert.match(voice, /aria-label="Push to talk"/);
  assert.ok((voice.match(/className="(?:setting|choice-row|pref-actions)"/g) || []).length <= 6);
  assert.match(panel, /if \(id === 'ai-models'\) return <ModelsSection \/>/);
  assert.match(panel, /!open && <span className="settings-badge"/);
});

function matchesDragSkip(selector, node) {
  const parts = selector.split(',').map(part => part.trim());
  let current = node;
  while (current) {
    const hit = parts.some(part => part.startsWith('.')
      ? current.classes?.includes(part.slice(1))
      : current.tag === part);
    if (hit) return true;
    current = current.parent || null;
  }
  return false;
}

test('mousedown on a disclosure summary does not start a window drag', () => {
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const found = app.match(/className="panel" onMouseDown=\{e=>\{if\(native&&e\.button===0&&!\(e\.target as Element\)\.closest\('([^']+)'\)\)void getCurrentWindow\(\)\.startDragging\(\)/);
  assert.ok(found, 'panel drag guard');
  const selector = found[1];
  const summary = { tag: 'summary', parent: { tag: 'details' } };
  assert.equal(matchesDragSkip(selector, summary), true);
  assert.equal(matchesDragSkip(selector, { tag: 'span', parent: summary }), true);
  assert.equal(matchesDragSkip(selector, { tag: 'p', parent: { tag: 'div', classes: ['section-body'] } }), false);
  for (const tag of ['button', 'a', 'input', 'select', 'textarea', 'label']) {
    assert.equal(matchesDragSkip(selector, { tag }), true, tag);
  }
  assert.equal(matchesDragSkip(selector, { tag: 'div', classes: ['result-row'] }), true);
  assert.equal(matchesDragSkip(selector, { tag: 'span', parent: { tag: 'div', classes: ['result-row'] } }), true);

  const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.match(panel, /<details><summary>Other clients<\/summary>/);
});

test('workspace preserves OpenRouter speech confirmation only for its exact model', () => {
  const confirmed_recipient = 'stt:openrouter:openrouter.ai:deepgram/nova-3';
  const restore = openrouter_model => sanitizeData({ settings: { voice: {
    stt: { engine: 'openrouter', openrouter_model, confirmed_recipient },
  } } }).settings.voice.stt;
  assert.equal(restore('deepgram/nova-3').engine, 'openrouter');
  assert.equal(restore('deepgram/nova-3').confirmed_recipient, confirmed_recipient);
  assert.equal(restore('deepgram/nova-3:online').confirmed_recipient, null);
  assert.equal(restore('elevenlabs/scribe-v3').confirmed_recipient, null);
  assert.equal(restore(undefined).openrouter_model, 'openai/gpt-transcribe');
});

test('audio sharing confirmation displays the retention notice for both hosted engines', async t => {
  const { createServer } = await import('vite');
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const server = await createServer({
    configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }, esbuild: { jsx: 'automatic' },
  });
  t.after(() => server.close());
  const { default: Voice } = await server.ssrLoadModule('/src/settings/VoiceSection.tsx');
  const { preview } = await server.ssrLoadModule('/src/settings/voice-preview.ts');
  await preview.consent(true);
  for (const engine of ['openrouter', 'openai', 'local', 'none']) {
    await preview.save({ stt: { ...preview.voice.stt, engine } });
    const html = renderToStaticMarkup(createElement(Voice));
    if (engine === 'local' || engine === 'none') {
      assert.doesNotMatch(html, /retention policy/);
    } else {
      assert.match(html, /Allow audio to be sent to [^<]+<small>The selected provider may process or retain your audio according to its retention policy\.<\/small><\/span><\/label>/);
    }
  }
});

test('workspace keeps separate Responses and DeepSeek key recipients', async () => {
  const { recipientId } = await import('../src/settings/voice-contract.ts');
  for (const [vendor, host, model] of [
    ['openai-responses', 'api.openai.com', 'gpt-6-luna'],
    ['deepseek-chat', 'api.deepseek.com', 'deepseek-flash'],
    ['deepseek-chat', 'api.deepseek.com', 'deepseek-v4-pro'],
  ]) {
    const confirmed_recipient = `key:${vendor}:${host}:${model}`;
    const intent = { path: { kind: 'own_key', vendor, model }, billing: 'own_api_key', confirmed_recipient };
    const saved = sanitizeData({ settings: { models: { intent } } }).settings.models.intent;
    assert.deepEqual(saved, intent);
    assert.equal(recipientId(saved), confirmed_recipient);
  }
});
