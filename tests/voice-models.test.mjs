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
const { default: Models, KeyRow, submitKey } = await load('ModelsSection.tsx');
const { preview, choices, allowsGuide } = await load('voice-preview.ts');
const render = component => renderToStaticMarkup(createElement(component));
const voice = () => render(Voice);
const keyRow = vendor => renderToStaticMarkup(createElement(KeyRow,{vendor}));
const models = () => render(Models);

test('six rows, explicit consent, persistent grant across toggles and revoke', async () => {
  const html = voice();
  assert.equal(html.match(/class="setting[ "]/g).length, 6);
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
  const [intent, guide] = models().split('role="combobox"').slice(1).map(text=>text.split('</label>')[0]);
  assert.match(intent, /Off \/ keywords only.*Signed-in CLI.*Local.*my key/);
  assert.match(guide, /Guide &amp; Drive Model.*Off</);
  assert.doesNotMatch(guide, /CLI/);
  assert.equal(allowsGuide({ ...choices[0], vision: true }), false);
  assert.equal(allowsGuide({ ...choices[1], vision: false }), false);
  await preview.select('guide', choices[0]);
  await preview.save({ guide: true });
  assert.equal(preview.voice.guide, false);
  assert.match(voice(), /aria-label="Guide mode \(Preview\)"[^>]*disabled/);
  await preview.select('guide', choices[1]);
  assert.equal(preview.guideReady(), true);
  await preview.save({ guide: true });
  assert.equal(preview.voice.guide, true);
  // The microphone's consent is another permission: unset above, and refused here.
  assert.equal(preview.voice.consent, null);
  await preview.consent(false);
  assert.equal(preview.voice.guide, true);
  await preview.select('guide', null);
  assert.equal(preview.voice.guide, false);
  assert.equal(preview.selected.intent, null);
});

test('the apps Guide and Drive never touch are listed, editable and kept by every other change', async () => {
  assert.match(voice(), /Apps Guide and Drive never touch.*Password managers.*App Guide and Drive never touch/);
  await preview.save({ guide_excluded: ['outlook.exe'] });
  await preview.save({ dictation: false });
  await preview.consent(true);
  await preview.consent(false);
  assert.deepEqual(preview.voice.guide_excluded, ['outlook.exe']);
  assert.match(voice(), /outlook\.exe.*Let Guide and Drive use outlook\.exe again.*Remove/);
  const { sanitizeData } = await server.ssrLoadModule('/src/storage.ts');
  const kept = sanitizeData({ settings: { voice: { guide_excluded: ['outlook.exe', 7] } } });
  assert.deepEqual(kept.settings.voice.guide_excluded, ['outlook.exe']);
  await preview.save({ guide_excluded: [] });
  assert.deepEqual(preview.voice.guide_excluded, []);
});

test('write-only keys clear synchronously, test fails closed without a key', async () => {
  const choice = choices.find(c => c.selection.path.vendor === 'openai');
  await preview.select('intent', choice);
  assert.match(models(), /Test \(sends one short request\)/);
  assert.match(preview.model_test('intent'), /Failed/);
  assert.doesNotMatch(models(), /type="password"/);
  assert.match(keyRow('openai'), /type="password"/);
  assert.equal(models().match(/Not set/g).length, 5);
  for (const value of ['dummy-secret', 'another-secret']) {
    const input = { value };
    submitKey(input, secret => {
      assert.equal(input.value, '');
      assert.equal(secret, value);
      preview.setKey('openai', secret);
    });
    assert.match(keyRow('openai'), /Saved in keychain.*Replace.*Remove/);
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

const { createModelTools, formatModelError } = await load('voice-preview.ts');

test('Freefall defaults stay first and explicit additions preserve saved models', async () => {
  assert.deepEqual(choices.slice(1).map(c => c.selection.path.model), [
    'qwen3-vl:4b-instruct', 'qwen2.5vl', 'anthropic/claude-haiku-5.5', 'anthropic/claude-sonnet-5.5',
    'anthropic/claude-opus-5.5', 'openai/gpt-5.6-luna', 'google/gemini-3.8-flash', 'x-ai/grok-4.7',
    'deepseek/deepseek-v4.1-flash-1214', 'gpt-6-luna', 'gpt-5.6-luna',
    'gpt-6-luna', 'gpt-5.6-luna', 'deepseek-flash', 'deepseek-v4-pro',
    'claude-haiku-5-5', 'claude-sonnet-5-5', 'claude-sonnet-5',
  ]);
  assert.doesNotMatch(JSON.stringify(choices), /gpt-4o|gpt-4\.1-mini|llava/i);
  const calls = [];
  const tools = createModelTools(new Set(['openrouter']), () => {}, async (...args) => {
    calls.push(args);
    return { models: ['x-ai/grok-4.7', 'new/id', 'new/id', 'bad:ONLINE:free'], key_present: true, key: 'hidden' };
  });
  const saved = tools.restore({ path: { kind: 'own_key', vendor: 'openrouter', model: 'saved/id' } });
  assert.equal(tools.addCustom('openai', 'missing-key'), false);
  assert.equal(tools.addCustom('openrouter', 'bad:online'), false);
  assert.equal(tools.addCustom('openrouter', '-bad'), false);
  assert.equal(tools.addCustom('openrouter', 'custom/id'), true);
  assert.deepEqual(calls, []);
  await tools.model_list('openrouter');
  assert.deepEqual(calls, [['model_list', { vendor: 'openrouter' }]]);
  assert.deepEqual(tools.options.slice(0, choices.length), choices);
  assert.equal(tools.options[choices.length], saved);
  assert.deepEqual(tools.options.slice(choices.length).map(c => c.selection.path.model),
    ['saved/id', 'custom/id', 'new/id']);
  assert.doesNotMatch(JSON.stringify(tools.calls), /hidden/);
});

test('catalog metadata decides vision, and Ollama lists installed local models', async () => {
  const tools = createModelTools(new Set(['openrouter']), () => {}, async (command, args) => {
    if (command === 'model_list' && args.vendor === 'openrouter') {
      return { models: ['plain-text', 'odd-vision'], key_present: true, vision: { 'plain-text': false, 'odd-vision': true } };
    }
    if (command === 'model_list' && args.vendor === 'ollama') {
      return { models: ['llama3.2', 'qwen3-vl:4b-instruct'], vision: { 'llama3.2': false, 'qwen3-vl:4b-instruct': true } };
    }
    throw { message: 'unexpected' };
  });
  await tools.model_list('openrouter');
  assert.equal(tools.options.find(choice => choice.selection.path.model === 'plain-text')?.vision, false);
  assert.equal(tools.options.find(choice => choice.selection.path.model === 'odd-vision')?.vision, true);
  await tools.list_ollama();
  assert.equal(tools.options.find(choice => choice.selection.path.model === 'llama3.2')?.vision, false);
  assert.equal(tools.options.find(choice => choice.label === 'Local · Ollama · qwen3-vl:4b-instruct')?.vision, true);
});

test('saved Ollama vision model becomes Guide-capable after discovery', async () => {
  const tools = createModelTools(new Set(), () => {}, async (command, args) => {
    if (command === 'model_list' && args.vendor === 'ollama') {
      return { models: ['llava:latest', 'nomic-embed-text', 'gpt-oss:cloud'], vision: { 'llava:latest': true } };
    }
    throw { message: 'unexpected' };
  });
  const selection = {
    path: { kind: 'local_model', endpoint: 'http://localhost:11434', api: 'ollama', model: 'llava:latest' },
    billing: 'local',
    confirmed_recipient: 'local:ollama:http://localhost:11434:llava:latest',
  };
  const before = tools.restoreConfirmed(selection);
  assert.equal(before?.vision, false);
  assert.equal(allowsGuide(before), false);
  await tools.list_ollama();
  const after = tools.restoreConfirmed(selection);
  assert.equal(after, before);
  assert.equal(after?.vision, true);
  assert.equal(allowsGuide(after), true);
  assert.equal(selection.confirmed_recipient, 'local:ollama:http://localhost:11434:llava:latest');
  assert.equal(tools.options.filter(choice => choice.selection.path.model === 'llava:latest').length, 1);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'nomic-embed-text'), false);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'gpt-oss:cloud'), false);
});

test('live discovery drops retired GPT ids and keeps a saved selection', async () => {
  const tools = createModelTools(new Set(['openai', 'openrouter']), () => {}, async (command, args) => {
    if (command === 'model_list' && args.vendor === 'openai') {
      return { models: ['gpt-4.1-mini', 'gpt-4o', 'gpt-4o-mini', 'gpt-6-luna'], key_present: true };
    }
    if (command === 'model_list' && args.vendor === 'openrouter') {
      return { models: ['openai/gpt-4.1-mini', 'openai/gpt-4o', 'openai/gpt-6-luna'], key_present: true };
    }
    throw { message: 'unexpected' };
  });
  const saved = tools.restore({ path: { kind: 'own_key', vendor: 'openai', model: 'gpt-4.1-mini' } });
  assert.equal(saved?.selection.path.model, 'gpt-4.1-mini');
  await tools.model_list('openai');
  await tools.model_list('openrouter');
  assert.equal(tools.options.includes(saved), true);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'gpt-4o'), false);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'gpt-4o-mini'), false);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'openai/gpt-4.1-mini'), false);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'openai/gpt-4o'), false);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'gpt-6-luna'), true);
  assert.equal(tools.options.some(choice => choice.selection.path.model === 'openai/gpt-6-luna'), true);
});

test('model errors and opt-in diagnostics omit credentials and provider output', async t => {
  assert.equal(formatModelError({ code: 'no_key', message: 'Missing key' }), 'no_key · Missing key');
  assert.equal(formatModelError(new Error('Offline')), 'Offline');
  assert.equal(formatModelError('Offline'), 'Offline');
  assert.doesNotMatch(formatModelError({}), /object Object/);
  const tools = createModelTools(new Set(), () => {}, async command => {
    if (command === 'model_test') throw { code: 'provider', message: 'Rejected sk-private', secret: 'hidden' };
    throw { message: 'Offline', recipient: { key: 'hidden' } };
  });
  await tools.model_test('intent');
  await tools.model_list('openai');
  const previous = preview.calls;
  preview.calls = tools.calls;
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  t.after(() => {
    preview.calls = previous;
    if (descriptor) Object.defineProperty(globalThis, 'localStorage', descriptor);
    else delete globalThis.localStorage;
  });
  let enabled = false;
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: key => String(enabled && key === 'orbiter.settings.debugMode'),
  } });
  assert.doesNotMatch(models(), /Sanitized JSON/);
  enabled = true;
  const html = models();
  assert.match(html, /Debug mode.*checked/);
  assert.match(html, /model_test · intent · error · \d+ ms.*provider.*redacted/);
  assert.match(html, /model_list · openai · error.*Offline/);
  assert.doesNotMatch(html + JSON.stringify(tools.calls), /sk-private|hidden|object Object/);
});

test('saved vendor exposes the load action and custom choices in both menus', async () => {
  await preview.setKey('openrouter', 'dummy');
  assert.match(keyRow('openrouter'), /Load live models.*OpenRouter custom model ID/);
  assert.equal(preview.addCustom('openrouter', 'vendor/custom-vision'), true);
  assert.equal(models().match(/>OpenRouter · vendor\/custom-vision/g).length, 2);
  await preview.setKey('openrouter', null);
  assert.doesNotMatch(models(), /Load live models/);
  const tools = createModelTools(new Set(), () => {}, async () => ({
    kind: 'guide', text: 'private provider reply', key: 'hidden',
  }));
  assert.equal(await tools.model_test('guide'), 'Passed');
  assert.equal(tools.calls.model_test.status, 'ok');
  assert.doesNotMatch(JSON.stringify(tools.calls), /private|hidden/);
});

test('cleared or mismatched confirmations keep the saved option inactive until reconfirmed', () => {
  const tools = createModelTools(new Set(), () => {});
  const saved = { path: { kind: 'own_key', vendor: 'openai', model: 'custom-model' }, billing: 'own_api_key' };
  assert.equal(tools.restoreConfirmed({ ...saved, confirmed_recipient: null }), null);
  const option = tools.options.at(-1);
  assert.deepEqual(option.selection, saved);
  assert.equal(tools.restoreConfirmed({ ...saved, confirmed_recipient: 'key:openai:api.openai.com:other' }), null);
  assert.equal(tools.restoreConfirmed({ ...saved, confirmed_recipient: 'key:openai:api.openai.com:custom-model' }), option);
  assert.equal(tools.options.length, choices.length + 1);
});

test('live discovery excludes non-chat IDs and Guide requires a known vision family', async () => {
  const excluded = ['whisper-1', 'tts-1', 'text-embedding-3-small', 'omni-moderation-latest', 'dall-e-3',
    'gpt-image-1', 'gpt-4o-transcribe', 'gpt-5-realtime', 'sora-2', 'babbage-002', 'davinci-002', 'gpt-5:batch'];
  const tools = createModelTools(new Set(['openai']), () => {}, async () => ({
    models: [...excluded, 'o1-mini', 'gpt-5-preview'], key_present: true,
  }));
  await tools.model_list('openai');
  assert.ok(tools.addCustom('openai', 'custom-text-model'));
  const voiceIds = tools.options.map(c => c.selection.path.model);
  const guideIds = tools.options.filter(allowsGuide).map(c => c.selection.path.model);
  for (const id of excluded) assert.ok(!voiceIds.includes(id), id);
  for (const id of ['o1-mini', 'custom-text-model', 'deepseek/deepseek-v4.1-flash-1214']) {
    assert.ok(voiceIds.includes(id), id);
    assert.ok(!guideIds.includes(id), id);
  }
  assert.ok(guideIds.includes('gpt-5-preview'));
});

test('OpenRouter speech picker discloses the selected model and needs fresh confirmation', async () => {
  const { routerSttRecipient } = await load('voice-contract.ts');
  await preview.consent(true);
  await preview.save({ stt: { ...preview.voice.stt, engine: 'openrouter', confirmed_recipient: null } });
  assert.ok(voice().includes('OpenRouter'));
  assert.equal(preview.voice.stt.openrouter_model, 'openai/gpt-transcribe');
  for (const id of ['openai/gpt-transcribe', 'elevenlabs/scribe-v3', 'x-ai/grok-stt-2.0',
    'google/gemini-3.5-transcribe', 'deepgram/nova-3']) {
    assert.ok(voice().includes('value="' + id + '"'));
    await preview.save({ stt: { ...preview.voice.stt, openrouter_model: id } });
    assert.equal(preview.voice.stt.confirmed_recipient, null);
    assert.ok(voice().includes('Allow audio to be sent to OpenRouter (openrouter.ai -&gt; ' + id + ')'));
    assert.ok(preview.disclosure_lines().includes('Audio → OpenRouter (openrouter.ai -> ' + id + ')'));
    await preview.save({ stt: { ...preview.voice.stt, confirmed_recipient: routerSttRecipient(id) } });
    assert.match(voice(), /type="checkbox" checked=""/);
  }
  await preview.setKey('openrouter', null);
  assert.equal(preview.voice.stt.confirmed_recipient, null);
});

test('new key rows verify on demand and discover chat models per vendor', async () => {
  const calls = [];
  const tools = createModelTools(new Set(['openai-responses', 'deepseek-chat']), () => {}, async (command, args) => {
    calls.push([command, args]);
    if (command === 'model_verify_key') return { verified: true, model_count: 2 };
    return { models: ['gpt-6-preview', 'text-embedding-3-large', 'gpt-audio'], key_present: true };
  });
  assert.match(models(), /OpenAI Responses.*DeepSeek/);
  assert.deepEqual(calls, []);
  for (const vendor of ['openai-responses', 'deepseek-chat']) {
    preview.setKey(vendor, 'dummy');
    assert.match(keyRow(vendor), /Verify key.*Load live models/);
    preview.setKey(vendor, null);
    assert.equal(await tools.model_verify_key(vendor), '✓ Verified · 2 models');
    assert.deepEqual(calls.splice(0), [['model_verify_key', { vendor }]]);
    await tools.model_list(vendor);
    assert.deepEqual(calls.splice(0), [['model_list', { vendor }]]);
    const options = tools.options.filter(c => c.selection.path.vendor === vendor);
    assert.equal(options.at(-1).selection.path.model, 'gpt-6-preview');
    assert.ok(options.every(c => allowsGuide(c) === (vendor === 'openai-responses')));
    assert.ok(options.every(c => !/embedding|audio/.test(c.selection.path.model)));
  }
  const failed = createModelTools(new Set(), () => {}, async () => { throw Error('private-key'); });
  assert.equal(await failed.model_verify_key('deepseek-chat'), 'Could not verify the saved key.');
});

test('retention notices follow the selected provider and data being sent', async () => {
  const responses = choices.find(c => c.selection.path.vendor === 'openai-responses');
  const deepseek = choices.filter(c => c.selection.path.vendor === 'deepseek-chat');
  assert.deepEqual(deepseek.map(c => c.selection.path.model), ['deepseek-flash', 'deepseek-v4-pro']);
  await preview.select('intent', responses);
  await preview.select('guide', responses);
  for (const html of [models(), voice()]) {
    assert.match(html, /OpenAI may retain your voice-command text/);
    assert.match(html, /OpenAI may retain your Guide screenshots/);
  }
  await preview.select('intent', deepseek[0]);
  await preview.select('guide', null);
  for (const html of [models(), voice()]) {
    assert.match(html, /DeepSeek may retain your voice-command text/);
    assert.doesNotMatch(html, /OpenAI may retain|DeepSeek may retain your Guide/);
  }
  await preview.select('intent', null);
  assert.doesNotMatch(models(), /DeepSeek may retain/);
});

test('a replaced key cannot inherit a pending verification', async () => {
  let finish;
  const tools = createModelTools(new Set(['openrouter']), () => {}, command => {
    assert.equal(command, 'model_verify_key');
    return new Promise(resolve => { finish = resolve; });
  });
  const result = tools.model_verify_key('openrouter');
  tools.invalidateKey('openrouter');
  finish({verified: true, model_count: 1});
  assert.doesNotMatch(await result, /Verified/);
  assert.equal(tools.verified.has('openrouter'), false);
});
