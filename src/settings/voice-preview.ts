import { useSyncExternalStore } from 'react';
import { createVoiceContractMock, sanitizeSelection, type KeyVendor, type LocalSttModel,
  type Selection, type VoiceSettings, type ModelSettings } from './voice-contract';

export const vendors = { anthropic: 'Anthropic', openai: 'OpenAI', openrouter: 'OpenRouter' };
export const engines = { none: 'Off', local: 'This device', openai: 'OpenAI (with my key)' };

export type Choice = { label: string; recipient: string; vision: boolean; selection: Selection };
const keyed = (vendor: KeyVendor, model: string): Choice => ({
  label: vendors[vendor] + ' · ' + model + ' (my key)', recipient: vendors[vendor], vision: true,
  selection: { path: { kind: 'own_key', vendor, model }, billing: 'own_api_key' },
});
export const choices: Choice[] = [
  { label: 'Signed-in CLI · Claude', recipient: 'Claude CLI', vision: false,
    selection: { path: { kind: 'signed_in_cli', provider: 'claude' }, billing: 'subscription' } },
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

export function createPreview() {
  const mock = createVoiceContractMock();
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
  }

  // Supply only the missing mock operations here. No retries on a different path.
  function disclosure_lines() {
    const lines: string[] = [];
    if (mock.voice.stt.engine === 'openai') lines.push('Audio → OpenAI');
    if (mock.voice.stt.engine === 'local') lines.push('Audio → This device');
    if (selected.intent) lines.push('Voice commands → ' + selected.intent.recipient);
    if (selected.guide) lines.push('Screenshots → ' + selected.guide.recipient);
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
    return !!choice && allowsGuide(choice) && mock.models.guide?.confirmed_recipient === choice.recipient;
  }
  async function consent(granted: boolean) {
    await mock.invoke('voice_consent_set', { granted });
    if (!granted) input = { ...input, push: false };
    await save(granted ? { enabled: true } : { enabled: false, guide: false, dictation: false });
  }
  async function select(task: Task, choice: Choice | null) {
    if (choice && (!choices.includes(choice) || (task === 'guide' && !allowsGuide(choice)))) return;
    const selection = choice && sanitizeSelection({ ...choice.selection, confirmed_recipient: choice.recipient });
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
    // Only presence survives the call. Never retain even a preview credential.
    if (secret === null) keys.delete(vendor);
    else if (secret.trim()) keys.add(vendor);
    keyRevision++;
    publish();
  }
  return {
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    snapshot: () => revision,
    get keyRevision() { return keyRevision; },
    get voice() { return mock.voice; },
    get input() { return input; },
    setInput(patch: Partial<typeof input>) { input = { ...input, ...patch }; publish(); },
    selected, keys, progress, consent, save, select, guideReady, download, discard, setKey,
    disclosure_lines, model_test,
  };
}
export const preview = createPreview();
export function usePreview() {
  useSyncExternalStore(preview.subscribe, preview.snapshot, preview.snapshot);
  return preview;
}
