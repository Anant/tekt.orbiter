import { useSyncExternalStore } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Listed } from './microphones';
import {
  validModel, createVoiceContractMock, recipientId, sanitizeModelSettings, sanitizeSelection, sanitizeVoiceSettings,
  type KeyVendor, type LocalSttModel, type Microphone, type ModelSettings, type Selection,
  type VoiceCommand, type VoiceContractMock, type VoiceSettings,
} from './voice-contract';

export const vendors = { anthropic: 'Anthropic', openai: 'OpenAI', 'openai-responses': 'OpenAI Responses', 'deepseek-chat': 'DeepSeek', openrouter: 'OpenRouter' };
export const engines = { none: 'Off', openrouter: 'OpenRouter', openai: 'OpenAI', local: 'Local' };

export type Choice = { label: string; recipient: string; vision: boolean; selection: Selection };
const nonChat = /(?:^|[-_/:.])(?:audio|whisper|tts|embeddings?|moderation|dall-e|gpt-image|transcribe|realtime|sora|babbage|davinci)(?=$|[-_/:.])|:batch(?:$|:)/i;
const retired = /(?:^|\/)(?:gpt-4\.1-mini|gpt-4o)(?:$|[-_.:])/i;
const localOnly = (model: string) => !/(?:^|[-_:])cloud(?:$|[-_:])/i.test(model) && !/(?:^|[-_/:.])embed(?:ding)?s?(?:$|[-_/:.])/i.test(model);

function supportsVision(model: string, metadata?: boolean) {
  if (typeof metadata === 'boolean') return metadata;
  const name = model.split('/').pop() ?? '';
  return !nonChat.test(model) && /^(?:claude-|gpt-[56]|gemini-|grok-|qwen3-vl|qwen2\.5vl|llama3\.2-vision|gemma3)|-vl|vision/i.test(name);
}

const keyed = (vendor: KeyVendor, model: string, vision?: boolean): Choice => ({
  label: vendors[vendor] + ' · ' + model + ' (my key)', recipient: vendors[vendor],
  vision: vendor !== 'deepseek-chat' && supportsVision(model, vision),
  selection: { path: { kind: 'own_key', vendor, model }, billing: 'own_api_key' },
});
const localChoice = (model: string, vision?: boolean): Choice => ({
  label: 'Local · Ollama · ' + model, recipient: 'Ollama on this device',
  vision: supportsVision(model, vision),
  selection: { path: { kind: 'local_model', endpoint: 'http://localhost:11434', api: 'ollama', model }, billing: 'local' },
});
export const choices: Choice[] = [
  { label: 'Signed-in CLI · Claude CLI', recipient: 'Claude CLI', vision: false,
    selection: { path: { kind: 'signed_in_cli', provider: 'claude-code' }, billing: 'subscription' } },
  ...['qwen3-vl:4b-instruct', 'qwen2.5vl'].map(model => localChoice(model, true)),
  ...['anthropic/claude-haiku-5.5', 'anthropic/claude-sonnet-5.5', 'anthropic/claude-opus-5.5',
    'openai/gpt-5.6-luna', 'google/gemini-3.8-flash', 'x-ai/grok-4.7',
    'deepseek/deepseek-v4.1-flash-1214'].map(model => keyed('openrouter', model)),
  ...(['openai', 'openai-responses'] as const).flatMap(vendor =>
    ['gpt-6-luna', 'gpt-5.6-luna'].map(model => keyed(vendor, model))),
  ...['deepseek-flash', 'deepseek-v4-pro'].map(model => keyed('deepseek-chat', model)),
  ...['claude-haiku-5-5', 'claude-sonnet-5-5', 'claude-sonnet-5'].map(model => keyed('anthropic', model)),
];
export const allowsGuide = (choice: Choice) => choice.vision && choice.selection.path.kind !== 'signed_in_cli';

// Preview metadata until the native catalog pins download artifacts.
export const catalog: Record<LocalSttModel, { name: string; size: string; license: string }> = {
  'moonshine-tiny-en': { name: 'Moonshine tiny (English)', size: '≈ 30 MB', license: 'MIT' },
  'parakeet-tdt-0.6b': { name: 'Parakeet TDT 0.6b · Multilingual', size: '≈ 600 MB', license: 'CC BY 4.0' },
};
export type Task = keyof ModelSettings;

export function retentionNotice(task: Task, choice: Choice | null) {
  const path = choice?.selection.path;
  if (path?.kind !== 'own_key') return null;
  if (path.vendor === 'openai-responses') {
    const data = task === 'guide' ? 'Guide screenshots' : 'voice-command text';
    return 'OpenAI may retain your ' + data + ' under its API retention policy.';
  }
  if (path.vendor === 'deepseek-chat' && task === 'intent') {
    return 'DeepSeek may retain your voice-command text under its retention policy.';
  }
  return null;
}

function retentionLines(selected: Record<Task, Choice | null>) {
  return (['intent', 'guide'] as const).map(task => retentionNotice(task, selected[task]))
    .filter((notice): notice is string => notice !== null);
}

function safeText(value: unknown) {
  if (typeof value !== 'string' || value.includes('[object Object]')) return '';
  return /\bsk-|bearer\s|authorization|(?:api[_ -]?key|token|secret|password)\s*[:=]|[A-Za-z0-9]{32,}/i.test(value)
    ? '[redacted]' : value.trim();
}

export function debugPaths(models: ModelSettings) {
  function describe(selection: Selection | null | undefined) {
    if (!selection) return null;
    const { path, billing, confirmed_recipient } = selection;
    const id = recipientId(selection);
    return { kind: path.kind, billing, model: safeText(path.model) || null,
      vendor: path.kind === 'own_key' ? path.vendor : undefined,
      api: path.kind === 'local_model' ? path.api : undefined,
      confirmed_recipient: id && confirmed_recipient === id ? safeText(id) : null };
  }
  return { intent: describe(models.intent), guide: describe(models.guide) };
}

function errorFields(error: unknown) {
  const dto = error as { code?: unknown; message?: unknown } | null;
  const code = safeText(dto?.code);
  const message = safeText(typeof error === 'string' ? error : dto?.message) || 'Model request failed';
  return { code, message };
}

export function formatModelError(error: unknown) {
  const { code, message } = errorFields(error);
  return code ? code + ' · ' + message : message;
}

type Call = {
  task?: Task; vendor?: KeyVendor; status: 'ok' | 'error'; elapsedMs: number;
  payload: { code: string; message: string } | { kind: Task; recipient?: string } |
    { vendor: KeyVendor; key_present: boolean; models: string[] };
};

export function createModelTools(keys: Set<KeyVendor>, publish: () => void, request: typeof invoke = invoke) {
  const options = [...choices];
  const calls: Partial<Record<'model_test' | 'model_list', Call>> = {};

  function findChoice(selection: Selection) {
    const id = recipientId(selection);
    return id ? options.find(item => recipientId(item.selection) === id) : undefined;
  }

  function add(vendor: KeyVendor, model: string, vision?: boolean, discovered = false) {
    if (!validModel(model) || /\bsk-/i.test(model) ||
        (vendor === 'openrouter' && model.toLowerCase().split(':').slice(1).includes('online'))) return null;
    if (discovered && retired.test(model)) return null;
    const choice = keyed(vendor, model, vision);
    const existing = findChoice(choice.selection) ?? options.find(item => item.label === choice.label);
    if (existing) {
      if (typeof vision === 'boolean') existing.vision = vendor !== 'deepseek-chat' && vision;
      return existing;
    }
    options.push(choice);
    return choice;
  }

  function addLocal(model: string, vision?: boolean) {
    if (!validModel(model) || /\bsk-/i.test(model) || !localOnly(model)) return null;
    const choice = localChoice(model, vision);
    const existing = findChoice(choice.selection) ?? options.find(item => item.label === choice.label);
    if (existing) {
      existing.label = choice.label;
      existing.recipient = choice.recipient;
      existing.selection = choice.selection;
      if (typeof vision === 'boolean') existing.vision = vision;
      else existing.vision = choice.vision;
      return existing;
    }
    options.push(choice);
    return choice;
  }

  function restore(selection: Selection) {
    const path = selection.path;
    if (path.kind === 'own_key') return add(path.vendor, path.model);
    const id = recipientId(selection);
    if (!id) return null;
    const existing = findChoice(selection);
    if (existing) return existing;
    const choice = { selection, label: 'Saved · ' + id, recipient: id, vision: path.kind === 'local_model' && supportsVision(path.model) };
    options.push(choice);
    return choice;
  }

  function restoreConfirmed(selection: Selection | null) {
    const choice = selection ? restore(selection) : null;
    return choice && selection?.confirmed_recipient === recipientId(choice.selection) ? choice : null;
  }

  function addCustom(vendor: KeyVendor, model: string) {
    if (!keys.has(vendor) || !add(vendor, model.trim())) return false;
    publish();
    return true;
  }

  // Project only known fields. Never retain the provider reply text or arbitrary DTO properties.
  const verified = new Set<KeyVendor>();
  const attempts = new Map<KeyVendor,number>();
  function invalidateKey(vendor: KeyVendor) {
    verified.delete(vendor);
    attempts.set(vendor, (attempts.get(vendor) ?? 0) + 1);
  }
  async function model_verify_key(vendor: KeyVendor) {
    const attempt = (attempts.get(vendor) ?? 0) + 1;
    attempts.set(vendor,attempt);
    try {
      const result = await request<{ verified: boolean; model_count: number; message: string }>('model_verify_key', { vendor });
      if (attempts.get(vendor) !== attempt || !keys.has(vendor)) return 'Key changed. Verify again.';
      if (result.verified) verified.add(vendor);
      else verified.delete(vendor);
      publish();
      return result.verified ? '✓ Verified · ' + result.model_count + ' models' : safeText(result.message);
    } catch {
      if (attempts.get(vendor) !== attempt) return 'Key changed. Verify again.';
      verified.delete(vendor);
      publish();
      return 'Could not verify the saved key.';
    }
  }

  async function model_list(vendor: KeyVendor) {
    const start = Date.now();
    try {
      const list = await request<{ models: string[]; key_present: boolean; vision?: Record<string, boolean> }>('model_list', { vendor });
      const vision = list.vision && typeof list.vision === 'object' ? list.vision : {};
      const models = [...new Set(list.models)].filter(id => typeof id === 'string' && !nonChat.test(id) && !retired.test(id) && add(vendor, id, vision[id], true));
      calls.model_list = { vendor, status: 'ok', elapsedMs: Date.now() - start,
        payload: { vendor, key_present: list.key_present === true, models: models.map(safeText) } };
      publish();
      return 'Loaded ' + models.length + ' models';
    } catch (error) {
      calls.model_list = { vendor, status: 'error', elapsedMs: Date.now() - start, payload: errorFields(error) };
      publish();
      return 'Failed · ' + formatModelError(error);
    }
  }

  async function list_ollama() {
    try {
      const list = await request<{ models: string[]; vision?: Record<string, boolean> }>('model_list', { vendor: 'ollama' });
      const vision = list.vision && typeof list.vision === 'object' ? list.vision : {};
      const models = [...new Set(list.models)].filter(id => typeof id === 'string' && localOnly(id) && addLocal(id, vision[id]));
      publish();
      return 'Loaded ' + models.length + ' local models';
    } catch (error) {
      publish();
      return 'Failed · ' + formatModelError(error);
    }
  }

  async function model_test(task: Task) {
    const start = Date.now();
    try {
      const result = await request<{ recipient?: string }>('model_test', { kind: task });
      const recipient = options.map(option => recipientId(option.selection)).find(id => id === result?.recipient);
      calls.model_test = { task, status: 'ok', elapsedMs: Date.now() - start, payload: { kind: task, recipient: safeText(recipient) || undefined } };
      publish();
      return 'Passed';
    } catch (error) {
      calls.model_test = { task, status: 'error', elapsedMs: Date.now() - start, payload: errorFields(error) };
      publish();
      return 'Failed · ' + formatModelError(error);
    }
  }
  return { invalidateKey, verified, options, calls, restore, restoreConfirmed, addCustom, model_list, list_ollama, model_verify_key, model_test };
}

type WorkspaceListener = (voice: VoiceSettings, models: ModelSettings) => void;
let workspaceListener: WorkspaceListener | null = null;

export function watchVoiceWorkspace(listener: WorkspaceListener) {
  workspaceListener = listener;
  return () => { if (workspaceListener === listener) workspaceListener = null; };
}

function confirmed(choice: Choice): Selection | null {
  const id = recipientId(choice.selection);
  if (!id) return null;
  return sanitizeSelection({ ...choice.selection, confirmed_recipient: id });
}

const SETUP_DONE = 'orbiter.wizard.done';
const store = () => typeof localStorage === 'undefined' ? null : localStorage;

export type VoiceApi = ReturnType<typeof createMockPreview>;

function createMockPreview(mock: VoiceContractMock) {
  const listeners = new Set<() => void>();
  const keys = new Set<KeyVendor>();
  const tools = createModelTools(keys, publish);
  const progress = new Map<LocalSttModel, number>();
  const timers = new Map<LocalSttModel, ReturnType<typeof setInterval>>();
  const selected: Record<Task, Choice | null> = { intent: null, guide: null };
  let input = { push: false, shortcut: 'Ctrl + Alt + Space · Hold' };
  let microphones: Listed = null;
  let setupDismissed = !!store()?.getItem(SETUP_DONE);
  let keyRevision = 0;
  let revision = 0;
  function publish() {
    revision++;
    listeners.forEach(listener => listener());
    workspaceListener?.(mock.voice, mock.models);
  }

  function disclosure_lines() {
    const lines: string[] = [];
    if (mock.voice.stt.engine === 'openrouter') lines.push('Audio → OpenRouter (openrouter.ai -> ' + mock.voice.stt.openrouter_model + ')');
    if (mock.voice.stt.engine === 'openai') lines.push('Audio → OpenAI');
    if (selected.intent && selected.intent.selection.path.kind !== 'local_model') lines.push('Voice commands → ' + selected.intent.recipient);
    if (selected.guide && selected.guide.selection.path.kind !== 'local_model') lines.push('Screenshots → ' + selected.guide.recipient);
    return [...lines, ...retentionLines(selected)];
  }
  function model_test(task: Task) {
    const path = mock.models[task]?.path;
    const missing = path?.kind === 'own_key' && !keys.has(path.vendor);
    tools.calls.model_test = { task, elapsedMs: 0, status: missing || !path ? 'error' : 'ok',
      payload: missing || !path ? { code: missing ? 'no_key' : 'invalid_selection',
        message: missing ? 'Missing key' : 'No model selected' } : { kind: task } };
    publish();
    if (!path) return 'Failed · No model selected';
    if (path.kind === 'own_key' && !keys.has(path.vendor)) return 'Failed · Add your ' + vendors[path.vendor] + ' key';
    return 'Passed';
  }
  async function save(patch: Partial<Omit<VoiceSettings, 'consent'>>) {
    if (patch.enabled && !mock.voice.consent) return;
    if (patch.guide && !guideReady()) return;
    await mock.invoke('voice_settings_save', { settings: { ...mock.voice, ...patch } });
    publish();
  }
  async function listMicrophones() {
    microphones = await mock.invoke('microphones') as Microphone[];
    publish();
  }
  async function dismissSetup() {
    store()?.setItem(SETUP_DONE, 'true');
    setupDismissed = true;
    publish();
  }
  function guideReady() {
    const choice = selected.guide;
    const id = choice && recipientId(choice.selection);
    return !!choice && allowsGuide(choice) && !!id && mock.models.guide?.confirmed_recipient === id;
  }
  async function consent(granted: boolean) {
    await mock.invoke('voice_consent_set', { granted });
    if (!granted) input = { ...input, push: false };
    await save(granted ? { enabled: true } : {
      enabled: false, dictation: false,
      stt: { ...mock.voice.stt, engine: 'none', confirmed_recipient: null },
    });
  }
  async function select(task: Task, choice: Choice | null) {
    if (choice && (!tools.options.includes(choice) || (task === 'guide' && !allowsGuide(choice)))) return;
    const selection = choice ? confirmed(choice) : null;
    if (choice && !selection) return;
    selected[task] = choice;
    mock.models[task] = selection;
    if (task === 'guide') await save({ guide: false });
    else publish();
  }
  function download(id: LocalSttModel) {
    if (progress.has(id)) return;
    progress.set(id, 0);
    timers.set(id, setInterval(() => {
      const percent = progress.get(id)! + 5;
      progress.set(id, percent);
      if (percent === 100) {
        clearInterval(timers.get(id));
        timers.delete(id);
      }
      publish();
    }, 250));
    publish();
  }
  function discard(id: LocalSttModel) {
    clearInterval(timers.get(id));
    timers.delete(id);
    progress.delete(id);
    publish();
  }
  function setKey(vendor: KeyVendor, secret: string | null) {
    if (secret === null) {
      keys.delete(vendor);
      if (mock.voice.stt.engine === vendor) mock.voice.stt.confirmed_recipient = null;
    }
    else if (secret.trim()) keys.add(vendor);
    tools.invalidateKey(vendor);
    keyRevision++;
    publish();
  }
  return {
    ...tools,
    native: false as boolean,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    snapshot: () => revision,
    get keyRevision() { return keyRevision; },
    get voice() { return mock.voice; },
    get models() { return mock.models; },
    get input() { return input; },
    get microphones() { return microphones; },
    get setupDismissed() { return setupDismissed; },
    listMicrophones, dismissSetup,
    setInput(patch: Partial<typeof input>) { input = { ...input, ...patch }; publish(); },
    selected, keys, progress, consent, save, select, guideReady, download, discard, setKey,
    disclosure_lines, model_test,
    note(_seed: { voice?: VoiceSettings; models?: ModelSettings }) {},
  };
}

type DisclosureRow = { line?: string };

export type PushToTalkView = { hint?: string; enabled: boolean; chord: string; mode: 'hold' | 'toggle'; effective_mode: 'hold' | 'toggle'; supports_release: boolean; registered: boolean; available: boolean };
type Snapshot = {
  voice: VoiceSettings; models: ModelSettings; lines: DisclosureRow[];
  catalog?: { models: { id: string; installed: boolean }[] };
  keys: Record<KeyVendor,boolean|null>; setup_dismissed?: boolean; ptt?: PushToTalkView;
};
export let pushToTalk: PushToTalkView | undefined;
function createNativePreview() {
  const listeners = new Set<() => void>();
  const keys = new Set<KeyVendor>();
  const tools = createModelTools(keys, publish);
  const progress = new Map<LocalSttModel, number>();
  const selected: Record<Task, Choice | null> = { intent: null, guide: null };
  let voice = sanitizeVoiceSettings(undefined);
  let models = sanitizeModelSettings(undefined);
  let lines: string[] = [];
  let input = { push: false, shortcut: 'Ctrl + Alt + Space · Hold' };
  let microphones: Listed = null;
  // The webview's copy answers at once. The database's outlives the webview's profile.
  let setupDismissed = !!store()?.getItem(SETUP_DONE);
  let keyRevision = 0;
  let revision = 0;
  let hydrated = false;
  function publish() {
    revision++;
    listeners.forEach(listener => listener());
  }
  function commit() {
    publish();
    workspaceListener?.(voice, models);
  }
  function rememberModels(next: ModelSettings) {
    models = next;
    (['intent', 'guide'] as const).forEach(task => {
      const choice = tools.restoreConfirmed(next[task]);
      selected[task] = task === 'guide' && choice && !allowsGuide(choice) ? null : choice;
    });
  }
  async function reloadLines() {
    try {
      const rows = await invoke<DisclosureRow[]>('disclosure_lines');
      return rows.map(row => row.line || '').filter(Boolean);
    } catch {
      return [];
    }
  }
  let hydrateSeq = 0;
  async function hydrate() {
    const seq = ++hydrateSeq;
    const snapshot = await invoke<Snapshot | null>('settings_snapshot').catch(()=>null);
    if (!snapshot || seq !== hydrateSeq) return;
    voice = sanitizeVoiceSettings(snapshot.voice);
    rememberModels(sanitizeModelSettings(snapshot.models));
    lines = snapshot.lines.map(row=>row.line || '').filter(Boolean);
    for (const model of snapshot.catalog?.models ?? []) {
      const id = model.id as LocalSttModel;
      if (model.installed) progress.set(id, 100);
      else if (progress.get(id) === 100) progress.delete(id);
    }
    for (const vendor of Object.keys(vendors) as KeyVendor[]) {
      if (snapshot.keys[vendor]) keys.add(vendor);
      else if (snapshot.keys[vendor] === false) {
        keys.delete(vendor);
        tools.invalidateKey(vendor);
      }
    }
    if (snapshot.setup_dismissed) setupDismissed = true;
    pushToTalk = snapshot.ptt;
    if (pushToTalk) input = { ...input, push: pushToTalk.enabled, shortcut: pushToTalk.chord };
    hydrated = true;
    publish();
    // Setup was finished in a version that kept that only here.
    if (snapshot.setup_dismissed === false && setupDismissed) void dismissSetup().catch(() => {});
    void tools.list_ollama().then(() => {
      rememberModels(models);
      publish();
    });
  }
  function disclosure_lines() { return [...lines, ...retentionLines(selected)]; }
  /** Rust keeps the excluded apps and the microphone it has when they are not sent, so only an
   *  edit of them sends them. */
  function row(settings: VoiceSettings, edited: Partial<VoiceSettings> = {}) {
    const { guide_excluded, microphone, ...rest } = settings;
    return { ...rest, ...(edited.guide_excluded && { guide_excluded }), ...(edited.microphone !== undefined && { microphone }) };
  }
  async function listMicrophones() {
    microphones = await invoke<Microphone[]>('microphones');
    publish();
  }
  async function dismissSetup() {
    store()?.setItem(SETUP_DONE, 'true');
    setupDismissed = true;
    publish();
    await invoke('setup_dismiss');
  }
  let writes = Promise.resolve();
  function enqueue<T>(work: () => Promise<T>) {
    const run = writes.then(work, work);
    writes = run.then(() => undefined, () => undefined);
    return run;
  }
  async function save(patch: Partial<Omit<VoiceSettings, 'consent'>>) {
    return enqueue(async () => {
      const next = sanitizeVoiceSettings({ ...voice, ...patch, consent: voice.consent });
      if (patch.enabled && !voice.consent) return;
      if (patch.guide && !guideReady()) return;
      const saved = sanitizeVoiceSettings(await invoke('voice_settings_save', { settings: row(next, patch) }));
      voice = saved;
      lines = await reloadLines();
      commit();
    });
  }
  function guideReady() {
    const choice = selected.guide;
    const id = choice && recipientId(choice.selection);
    return !!choice && allowsGuide(choice) && !!id && models.guide?.confirmed_recipient === id;
  }
  async function consent(granted: boolean) {
    await enqueue(async () => {
      voice = sanitizeVoiceSettings(await invoke('voice_consent_set', { granted }));
      if (!granted) input = { ...input, push: false };
    });
    if (granted) {
      await save({ enabled: true });
      return;
    }
    await enqueue(async () => {
      // Read stt when this write starts, so a local_model save queued during consent is kept.
      const next = sanitizeVoiceSettings({
        ...voice,
        enabled: false,
        dictation: false,
        stt: { ...voice.stt, engine: 'none', confirmed_recipient: null },
        consent: voice.consent,
      });
      const saved = sanitizeVoiceSettings(await invoke('voice_settings_save', { settings: row(next) }));
      voice = saved;
      lines = await reloadLines();
      commit();
    });
  }
  async function select(task: Task, choice: Choice | null) {
    if (choice && (!tools.options.includes(choice) || (task === 'guide' && !allowsGuide(choice)))) return;
    const selection = choice ? confirmed(choice) : null;
    if (choice && !selection) return;
    await enqueue(async () => {
      const next = sanitizeModelSettings({ ...models, [task]: selection });
      await invoke('voice_settings_save', { settings: { ...row(voice), models: next } });
      rememberModels(next);
      if (task !== 'guide') {
        lines = await reloadLines();
        commit();
      }
    });
    if (task === 'guide') await save({ guide: false });
  }
  async function download(id: LocalSttModel) {
    if (progress.has(id) && progress.get(id)! < 100) return;
    progress.set(id, 0);
    publish();
    const unlisten = await listen<{ id?: string; received?: number; total?: number }>('stt-model-progress', (event) => {
      if (event.payload.id !== id) return;
      const total = event.payload.total || 0;
      const received = event.payload.received || 0;
      progress.set(id, total > 0 ? Math.min(99, Math.round(received / total * 100)) : 0);
      publish();
    });
    try {
      await invoke('stt_model_download', { id });
      progress.set(id, 100);
    } catch {
      progress.delete(id);
    } finally {
      unlisten();
      publish();
    }
  }
  async function discard(id: LocalSttModel) {
    const percent = progress.get(id);
    try {
      if (percent != null && percent < 100) {
        await invoke('stt_model_cancel', { id });
        const catalog = await invoke<{ models?: { id?: string; installed?: boolean }[] }>('stt_models');
        const installed = (catalog.models ?? []).some(model => model.id === id && model.installed);
        if (installed) progress.set(id, 100);
        else progress.delete(id);
      } else {
        await invoke('stt_model_remove', { id });
        progress.delete(id);
      }
    } catch { /* The row stays until the next catalog read. */ }
    publish();
  }
  async function setKey(vendor: KeyVendor, secret: string | null) {
    if (secret === null) {
      await invoke('model_key_delete', { vendor });
      if (voice.stt.engine === vendor) voice = { ...voice, stt: { ...voice.stt, confirmed_recipient: null } };
      // Mirror the backend before committing settings back to the workspace.
      const next = { ...models };
      for (const task of ['intent', 'guide'] as const) {
        const selection = next[task];
        if (selection?.path.kind === 'own_key' && selection.path.vendor === vendor) {
          next[task] = { ...selection, confirmed_recipient: null };
        }
      }
      rememberModels(next);
    } else if (secret.trim()) await invoke('model_key_set', { vendor, key: secret.trim() });
    const present = secret !== null;
    if (present) keys.add(vendor);
    else keys.delete(vendor);
    tools.invalidateKey(vendor);
    keyRevision++;
    lines = await reloadLines();
    commit();
  }
  async function setInput(patch: Partial<typeof input>) {
    input = { ...input, ...patch };
    if (patch.push != null) {
      try {
        const current = pushToTalk;
        if (!current) return;
        const saved = await invoke<{ enabled?: boolean; hint?: string }>('set_push_to_talk_settings', {
          chord: current.chord || 'Ctrl+Alt+Space',
          mode: current.mode || 'hold',
          enabled: patch.push,
        });
        input = { ...input, push: saved.enabled === true, shortcut: saved.hint || input.shortcut };
      } catch { /* The Preferences chord row reports the failure. */ }
    }
    publish();
  }
  function note(seed: { voice?: VoiceSettings; models?: ModelSettings }) {
    if (seed.voice && !hydrated) voice = sanitizeVoiceSettings(seed.voice);
    if (seed.models) rememberModels(sanitizeModelSettings(seed.models));
    publish();
  }
  void listen('settings-refreshed', hydrate).then(hydrate);
  return {
    ...tools,
    native: true as boolean,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    snapshot: () => revision,
    get keyRevision() { return keyRevision; },
    get voice() { return voice; },
    get models() { return models; },
    get input() { return input; },
    get microphones() { return microphones; },
    get setupDismissed() { return setupDismissed; },
    listMicrophones, dismissSetup,
    setInput, selected, keys, progress, consent, save, select, guideReady, download, discard, setKey,
    disclosure_lines, note,
  };
}

/** `injected` is the test adapter. The desktop app calls the Tauri commands. */
export function createPreview(injected?: VoiceContractMock) {
  if (!injected && isTauri()) return createNativePreview();
  return createMockPreview(injected ?? createVoiceContractMock());
}

export const preview = createPreview();

/** Preferences hands the saved model row to the desktop adapter without remounting the section. */
export function noteVoiceModels(models: ModelSettings | undefined) {
  if (models) preview.note({ models });
}

export function usePreview() {
  useSyncExternalStore(preview.subscribe, preview.snapshot, preview.snapshot);
  return preview;
}

export type { VoiceCommand };
