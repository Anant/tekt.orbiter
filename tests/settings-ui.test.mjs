import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { readSource } from './_source.mjs';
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
  const css = readSource(new URL('../src/styles.css', import.meta.url));
  assert.match(css, /\.toggle\{[^}]*width:33px;[^}]*min-width:33px;[^}]*flex-shrink:0/);
  assert.match(css, /\.toggle span\{[^}]*width:13px;[^}]*flex-shrink:0/);
  assert.match(css, /\.preferences \.setting\{[^}]*gap:var\(--space-3\)/);
  assert.match(css, /\.preferences \.setting>span:first-child\{[^}]*min-width:0/);
  assert.match(css, /\.app-controls\{[^}]*flex-shrink:0/);

  const panel = readSource(new URL('../src/Preferences.tsx', import.meta.url));
  const switches = panel.match(/role="switch"[^>]*className=\{`toggle \$\{/g) || [];
  assert.equal(switches.length, 7);
  for (const label of ['Edge handle', 'Floating robot', '3D robot', 'Push to talk', 'Type into an open chat', 'Microphone']) {
    assert.match(panel, new RegExp(`aria-label="${label}"[^>]*className=\\{\`toggle`));
  }
});

test('custom dropdowns use the dark theme and expose keyboard navigation', () => {
  const css = readSource(new URL('../src/first-run.css', import.meta.url));
  const dropdown = readSource(new URL('../src/settings/Dropdown.tsx',import.meta.url));
  for (const color of ['#1a2022','#232b2d','#7ee8c9']) assert.ok(css.includes(color));
  for (const role of ['combobox','listbox','option']) assert.ok(dropdown.includes('role="'+role+'"'));
  for (const key of ['ArrowDown','ArrowUp','Enter','Escape','End','Home']) assert.ok(dropdown.includes(key));
  for (const file of ['Preferences','settings/ModelsSection','settings/VoiceSection']) {
    assert.doesNotMatch(readSource(new URL('../src/'+file+'.tsx',import.meta.url)), /<select[ >]/);
  }
});

test('footer Settings link has at least a 32x24 hit target and toasts sit above the footer', () => {
  const css = readSource(new URL('../src/styles.css', import.meta.url));
  const buttonRule = css.match(/\.panel-footer button\{[^}]*min-width:(\d+)px;[^}]*min-height:(\d+)px/);
  assert.ok(buttonRule, 'expected explicit min-width and min-height on .panel-footer button');
  assert.ok(Number(buttonRule[1]) >= 32, `min-width ${buttonRule[1]} < 32`);
  assert.ok(Number(buttonRule[2]) >= 24, `min-height ${buttonRule[2]} < 24`);
  assert.match(css, /\.panel-footer button:focus-visible\{[^}]*outline:/);
  assert.match(css, /\.toast-stack\{[^}]*pointer-events:none/);
  assert.match(css, /\.toast-stack \.toast\{[^}]*pointer-events:auto/);

  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  const toastsAt = app.indexOf('<div className="panel-toasts">');
  const footerAt = app.indexOf('<footer className={`panel-footer');
  assert.ok(toastsAt > 0 && footerAt > toastsAt, 'panel toasts must render above the panel footer');
});

test('Settings shows six persistent destinations and a four-step wizard', async () => {
  const panel = readSource(new URL('../src/Preferences.tsx', import.meta.url));
  assert.match(panel, /<nav aria-label="Settings"/);
  assert.doesNotMatch(panel,/setup-strip|role="tablist"/);
  for(const label of ['Setup Wizard','AI & Voice','Providers & Sync','Browser & MCP','Window & Robot','Updates']) assert.ok(panel.includes(label));
  assert.match(panel, /sections:\['voice','ai-models','shortcuts','routines'\]/);
  const {wizardSteps,keyPages}=await import('../src/first-run.mjs');
  assert.deepEqual(wizardSteps,['OpenRouter Key (optional)','OpenAI Key (optional)','Mic & Voice (optional)','Pair Browser (optional)']);
  assert.deepEqual(Object.values(keyPages),['https://openrouter.ai/keys','https://platform.openai.com/api-keys']);
  const wizard=readSource(new URL('../src/settings/Wizard.tsx',import.meta.url));
  assert.match(wizard,/model_verify_key/);
  assert.doesNotMatch(wizard,/model_test|localStorage/);
  const voice = panel.slice(panel.indexOf("if (id === 'voice')"), panel.indexOf("if (id === 'behavior')"));
  assert.match(voice, /<VoiceSection><ModelPickers\/>/);
  assert.match(voice, /aria-label="Microphone"/);
  assert.match(voice, /aria-label="Push to talk"/);
  assert.ok((voice.match(/className="(?:setting|choice-row|pref-actions)"/g) || []).length <= 6);
  assert.match(panel, /if \(id === 'ai-models'\) return <ModelsSection withPickers={false}\/>/);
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
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  const found = app.match(/className=\{`panel\$[^\n]*? onMouseDown=\{e=>\{if\(native&&e\.button===0&&!\(e\.target as Element\)\.closest\('([^']+)'\)\)startDrag\(\)/);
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

  const panel = readSource(new URL('../src/Preferences.tsx', import.meta.url));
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

test('voice hydration uses a single cached settings snapshot',()=>{
  const source=readSource(new URL('../src/settings/voice-preview.ts',import.meta.url));
  const hydration=source.slice(source.indexOf('async function hydrate'),source.indexOf('hydrated = true'));
  assert.equal(hydration.match(/invoke</g).length,1);
  assert.ok(hydration.includes("'settings_snapshot'"));
});

test('every setup step says it is optional and offers a skip that no key, microphone or browser holds up', async t => {
  const { createServer } = await import('vite');
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const server = await createServer({
    configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }, esbuild: { jsx: 'automatic' },
  });
  t.after(() => server.close());
  const { default: Wizard } = await server.ssrLoadModule('/src/settings/Wizard.tsx');
  for (const step of [0, 1, 2, 3]) {
    const html = renderToStaticMarkup(createElement(Wizard, { step, go() {}, pairing: 'Pair here' }));
    assert.match(html, /<h3>[^<]+\(optional\)<\/h3><p>Every step can be skipped/);
    const footer = html.slice(html.indexOf('<footer>'));
    assert.match(footer, step === 3 ? /Skip for now.*Finish/ : /Skip for now.*Continue/);
    assert.doesNotMatch(footer, /disabled/);
    assert.equal(/Orbiter works without a key/.test(html), step < 2);
    // Choosing a microphone lists the devices, which setup has no need to do.
    assert.doesNotMatch(html, /Microphone input/);
  }
});

test('UI scale handles Ctrl+ and Ctrl- and stays within the three supported levels', async t => {
  const { setupScale, scale } = await import('../src/settings/scale.ts');
  const events = new EventTarget();
  const memory = new Map();
  globalThis.window = events;
  globalThis.document = { documentElement: {style:{setProperty(){}}} };
  globalThis.localStorage = { getItem:k=>memory.get(k), setItem:(k,v)=>memory.set(k,v) };
  t.after(()=>{delete globalThis.window;delete globalThis.document;delete globalThis.localStorage;});
  setupScale();
  const press = key => events.dispatchEvent(Object.assign(new Event('keydown'),{ctrlKey:true,key}));
  assert.equal(scale(),100);
  press('+');
  assert.equal(scale(),115);
  press('=');
  press('+');
  assert.equal(scale(),125);
  press('-');
  assert.equal(scale(),115);
});
