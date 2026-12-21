import assert from 'node:assert/strict';
import test, { after } from 'node:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer } from 'vite';

const server = await createServer({
  configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true }, esbuild: { jsx: 'automatic' },
});
after(() => server.close());
const load = name => server.ssrLoadModule('/src/settings/' + name);
const { default: Voice } = await load('VoiceSection.tsx');
const { default: Models, submitKey } = await load('ModelsSection.tsx');
const { preview, choices, allowsGuide } = await load('voice-preview.ts');
const render = component => renderToStaticMarkup(createElement(component));
const voice = () => render(Voice);
const models = () => render(Models);

test('six rows, explicit consent, persistent grant across toggles and revoke', async () => {
  const html = voice();
  assert.equal(html.match(/class="setting"/g).length, 6);
  assert.match(html, /<dialog.*Allow the microphone\?.*Cancel.*Allow microphone/);
  assert.doesNotMatch(html, /Consent given/);
  await preview.save({ enabled: true });
  assert.equal(preview.voice.enabled, false);
  await preview.consent(true);
  assert.equal(preview.voice.enabled, true);
  const date = new Date(preview.voice.consent.at).toLocaleDateString();
  assert.ok(voice().includes('Consent given ' + date));
  await preview.save({ enabled: false });
  assert.match(voice(), /Revoke/);
  await preview.save({ enabled: true, dictation: true });
  preview.setInput({ push: true });
  await preview.consent(false);
  assert.equal(preview.voice.enabled, false);
  assert.equal(preview.voice.dictation, false);
  assert.equal(preview.input.push, false);
  assert.equal(preview.voice.consent, null);
  assert.doesNotMatch(voice(), /Revoke/);
});

test('off defaults, explicit downloads, cancellation and removal never switch engines', async t => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  assert.equal(preview.voice.stt.engine, 'none');
  assert.equal(preview.voice.stt.local_model, 'moonshine-tiny-en');
  const id = 'parakeet-tdt-0.6b';
  await preview.save({ stt: { ...preview.voice.stt, engine: 'local', local_model: id } });
  assert.equal(preview.progress.size, 0);
  assert.match(voice(), /Moonshine tiny.*MB.*MIT.*Download.*Parakeet.*MB.*CC BY.*Download/);
  preview.download(id);
  t.mock.timers.tick(250);
  assert.match(voice(), /5%.*<progress.*Cancel/);
  preview.discard(id);
  t.mock.timers.tick(6000);
  assert.equal(preview.progress.size, 0);
  preview.download(id);
  for (let i = 0; i < 20; i++) t.mock.timers.tick(250);
  assert.match(voice(), /Installed.*Remove/);
  preview.discard(id);
  assert.equal(preview.voice.stt.local_model, id);
  assert.equal(preview.voice.stt.engine, 'local');
  assert.doesNotMatch(voice(), /Installed/);
});

test('Guide requires confirmation and excludes even CLI entries marked vision capable', async () => {
  const [intent, guide] = [...models().matchAll(/<select.*?<\/select>/g)].map(match => match[0]);
  assert.match(intent, /selected="">Off \/ keywords only.*Signed-in CLI.*Local.*my key/);
  assert.match(guide, /selected="">Off</);
  assert.doesNotMatch(guide, /CLI/);
  assert.equal(allowsGuide({ ...choices[0], vision: true }), false);
  assert.equal(allowsGuide({ ...choices[1], vision: false }), false);
  await preview.select('guide', choices[0]);
  await preview.save({ guide: true });
  assert.equal(preview.voice.guide, false);
  assert.match(voice(), /aria-label="Guide mode \(Beta\)"[^>]*disabled/);
  await preview.select('guide', choices[1]);
  assert.equal(preview.guideReady(), true);
  await preview.save({ guide: true });
  assert.equal(preview.voice.guide, true);
  await preview.select('guide', null);
  assert.equal(preview.voice.guide, false);
  assert.equal(preview.selected.intent, null);
});

test('write-only keys clear synchronously, test fails closed without a key', async () => {
  const choice = choices.find(c => c.selection.path.vendor === 'openai');
  await preview.select('intent', choice);
  assert.match(models(), /Test \(sends one short request\)/);
  assert.match(preview.model_test('intent'), /Failed/);
  assert.equal(models().match(/type="password"/g).length, 3);
  assert.equal(models().match(/Not set/g).length, 3);
  for (const value of ['dummy-secret', 'another-secret']) {
    const input = { value };
    submitKey(input, secret => {
      assert.equal(input.value, '');
      assert.equal(secret, value);
      preview.setKey('openai', secret);
    });
    assert.match(models(), /Saved in keychain.*Replace.*Remove/);
    assert.ok(!models().includes(value));
    assert.equal(preview.model_test('intent'), 'Passed');
  }
  preview.setKey('openai', null);
  assert.match(preview.model_test('intent'), /Failed/);
  assert.equal(preview.selected.intent, choice);
  assert.doesNotMatch(models(), /Saved in keychain/);
});

test('both sections render only disclosure_lines, including an empty response', t => {
  const lines = t.mock.method(preview, 'disclosure_lines', () => ['Example → Destination']);
  for (const html of [voice(), models()]) {
    assert.match(html, /Example → Destination/);
    assert.doesNotMatch(html, /Audio →|Voice commands →/);
  }
  lines.mock.mockImplementation(() => []);
  assert.doesNotMatch(voice() + models(), /→/);
});
