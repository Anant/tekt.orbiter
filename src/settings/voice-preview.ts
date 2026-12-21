import { useSyncExternalStore } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  createVoiceContractMock, recipientId, sanitizeModelSettings, sanitizeSelection, sanitizeVoiceSettings,
  STT_OPENAI_RECIPIENT, type KeyVendor, type LocalSttModel, type ModelSettings, type Selection,
  type VoiceCommand, type VoiceContractMock, type VoiceSettings,
} from './voice-contract';

export const vendors = { anthropic: 'Anthropic', openai: 'OpenAI', openrouter: 'OpenRouter' };
export const engines = { none: 'Off', local: 'This device', openai: 'OpenAI (with my key)' };

export type Choice = { label: string; recipient: string; vision: boolean; selection: Selection };
const keyed = (vendor: KeyVendor, model: string): Choice => ({
  label: vendors[vendor] + ' · ' + model + ' (my key)', recipient: vendors[vendor], vision: true,
  selection: { path: { kind: 'own_key', vendor, model }, billing: 'own_api_key' },
});
export const choices: Choice[] = [
  { label: 'Signed-in CLI · Claude', recipient: 'Claude CLI', vision: false,
    selection: { path: { kind: 'signed_in_cli', provider: 'claude-code' }, billing: 'subscription' } },
  { label: 'Local · LLaVA', recipient: 'Ollama on this device', vision: true,
    selection: { path: { kind: 'local_model', endpoint: 'http://localhost:11434', api: 'ollama', model: 'llava' }, billing: 'local' } },
  keyed('anthropic', 'claude-sonnet-4-6'), keyed('openai', 'gpt-4o'), keyed('openrouter', 'openai/gpt-4o'),
];
export const allowsGuide = (choice: Choice) => choice.vision && choice.selection.path.kind !== 'signed_in_cli';

// Preview metadata until the native catalog pins download artifacts.
export const catalog: Record<LocalSttModel, { name: string; size: string; license: string }> = {
  'moonshine-tiny-en': { name: 'Moonshine tiny (English)', size: '≈ 30 MB', license: 'MIT' },
  'parakeet-tdt-0.6b': { name: 'Parakeet TDT 0.6b · Multilingual', size: '≈ 600 MB', license: 'CC BY 4.0' },
};
export const devices = ['System default', 'Built-in microphone', 'USB microphone'];
export type Task = keyof ModelSettings;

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

export type VoiceApi = ReturnType<typeof createMockPreview>;

function createMockPreview(mock: VoiceContractMock) {
  const listeners = new Set<() => void>();
  const keys = new Set<KeyVendor>();
  const progress = new Map<LocalSttModel, number>();
  const timers = new Map<LocalSttModel, ReturnType<typeof setInterval>>();
  const selected: Record<Task, Choice | null> = { intent: null, guide: null };
  let input = { microphone: devices[0], push: false, shortcut: 'Ctrl + Alt + Space · Hold' };
  let keyRevision = 0;
  let revision = 0;
  function publish() {
    revision++;
    listeners.forEach(listener => listener());
    workspaceListener?.(mock.voice, mock.models);
  }

  function disclosure_lines() {
    const lines: string[] = [];
    if (mock.voice.stt.engine === 'openai') lines.push('Audio → OpenAI');
    if (selected.intent && selected.intent.selection.path.kind !== 'local_model') lines.push('Voice commands → ' + selected.intent.recipient);
    if (selected.guide && selected.guide.selection.path.kind !== 'local_model') lines.push('Screenshots → ' + selected.guide.recipient);
    return lines;
  }
  function model_test(task: Task) {
    const path = mock.models[task]?.path;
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
  function guideReady() {
    const choice = selected.guide;
    const id = choice && recipientId(choice.selection);
    return !!choice && allowsGuide(choice) && !!id && mock.models.guide?.confirmed_recipient === id;
  }
  async function consent(granted: boolean) {
    await mock.invoke('voice_consent_set', { granted });
    if (!granted) input = { ...input, push: false };
    await save(granted ? { enabled: true } : { enabled: false, guide: false, dictation: false });
  }
  async function select(task: Task, choice: Choice | null) {
    if (choice && (!choices.includes(choice) || (task === 'guide' && !allowsGuide(choice)))) return;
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
    if (secret === null) keys.delete(vendor);
    else if (secret.trim()) keys.add(vendor);
    keyRevision++;
    publish();
  }
  return {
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
    setInput(patch: Partial<typeof input>) { input = { ...input, ...patch }; publish(); },
    selected, keys, progress, consent, save, select, guideReady, download, discard, setKey,
    disclosure_lines, model_test,
    note(_seed: { voice?: VoiceSettings; models?: ModelSettings }) {},
  };
}

type DisclosureRow = { line?: string };

function createNativePreview() {
  const listeners = new Set<() => void>();
  const keys = new Set<KeyVendor>();
  const progress = new Map<LocalSttModel, number>();
  const selected: Record<Task, Choice | null> = { intent: null, guide: null };
  let voice = sanitizeVoiceSettings(undefined);
  let models = sanitizeModelSettings(undefined);
  let lines: string[] = [];
  let input = { microphone: devices[0], push: false, shortcut: 'Ctrl + Alt + Space · Hold' };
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
      const selection = next[task];
      selected[task] = selection ? choices.find(choice => recipientId(choice.selection) === selection.confirmed_recipient) ?? null : null;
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
    const current = () => seq === hydrateSeq;
    try {
      const next = sanitizeVoiceSettings(await invoke('voice_settings_get'));
      if (!current()) return;
      voice = next;
    } catch { /* The saved row stays as it was. */ }
    try {
      const raw = await invoke<string>('load_data');
      const parsed = raw ? JSON.parse(raw) as { settings?: { models?: unknown } } : null;
      if (!current()) return;
      rememberModels(sanitizeModelSettings(parsed?.settings?.models));
    } catch { /* A failed read leaves the last model row in place. */ }
    const nextLines = await reloadLines();
    if (!current()) return;
    lines = nextLines;
    try {
      const catalog = await invoke<{ models?: { id?: string; installed?: boolean }[] }>('stt_models');
      if (!current()) return;
      const installed = new Set((catalog.models ?? []).filter(model => model.installed).map(model => model.id));
      for (const id of ['moonshine-tiny-en', 'parakeet-tdt-0.6b'] as LocalSttModel[]) {
        const percent = progress.get(id);
        if (installed.has(id)) progress.set(id, 100);
        else if (percent == null || percent >= 100) progress.delete(id);
      }
    } catch { /* Downloads stay unmarked. */ }
    for (const vendor of Object.keys(vendors) as KeyVendor[]) {
      try {
        const present = await invoke<boolean>('model_key_present', { vendor });
        if (!current()) return;
        if (present) keys.add(vendor);
        else keys.delete(vendor);
      } catch { /* A missing keychain read is not a saved key. */ }
    }
    try {
      const ptt = await invoke<{ enabled?: boolean; hint?: string }>('push_to_talk_settings');
      if (!current()) return;
      input = { ...input, push: ptt.enabled === true, shortcut: ptt.hint || input.shortcut };
    } catch { /* The chord row below still edits push to talk. */ }
    if (!current()) return;
    hydrated = true;
    publish();
  }
  function disclosure_lines() { return lines; }
  async function model_test(task: Task) {
    try {
      await invoke('model_test', { kind: task });
      return 'Passed';
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      return message ? `Failed · ${message}` : 'Failed';
    }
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
      const saved = sanitizeVoiceSettings(await invoke('voice_settings_save', { settings: next }));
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
        guide: false,
        dictation: false,
        stt: { ...voice.stt, engine: 'none', confirmed_recipient: null },
        consent: voice.consent,
      });
      const saved = sanitizeVoiceSettings(await invoke('voice_settings_save', { settings: next }));
      voice = saved;
      lines = await reloadLines();
      commit();
    });
  }
  async function select(task: Task, choice: Choice | null) {
    if (choice && (!choices.includes(choice) || (task === 'guide' && !allowsGuide(choice)))) return;
    const selection = choice ? confirmed(choice) : null;
    if (choice && !selection) return;
    await enqueue(async () => {
      const next = sanitizeModelSettings({ ...models, [task]: selection });
      await invoke('voice_settings_save', { settings: { ...voice, models: next } });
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
    if (secret === null) await invoke('model_key_delete', { vendor });
    else if (secret.trim()) await invoke('model_key_set', { vendor, key: secret.trim() });
    const present = secret !== null && await invoke<boolean>('model_key_present', { vendor }).catch(() => false);
    if (present) keys.add(vendor);
    else keys.delete(vendor);
    keyRevision++;
    lines = await reloadLines();
    commit();
  }
  async function setInput(patch: Partial<typeof input>) {
    input = { ...input, ...patch };
    if (patch.push != null) {
      try {
        const current = await invoke<{ chord?: string; mode?: string }>('push_to_talk_settings');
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
  void hydrate();
  void listen('voice-settings', () => { void hydrate(); });
  return {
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
    setInput, selected, keys, progress, consent, save, select, guideReady, download, discard, setKey,
    disclosure_lines, model_test, note,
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
