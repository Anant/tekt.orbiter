/** Voice, STT and AI Models contract (#210, #216, #284).
 *  Mirrors `src-tauri/src/voice_settings.rs`. In the desktop app the window calls the
 *  Tauri commands. Tests inject `createVoiceContractMock` and never touch a keychain. */

export const VOICE_COMMANDS = [
  'voice_settings_get',
  'voice_settings_save',
  'voice_consent_set',
  'model_list',
  'model_verify_key',
  'model_test',
  'disclosure_lines',
  'stt_models',
  'stt_model_download',
  'stt_model_cancel',
  'stt_model_remove',
  'microphones',
] as const;

export type VoiceCommand = (typeof VOICE_COMMANDS)[number];

export type SttEngine = 'none' | 'local' | 'openai' | 'openrouter';
export const routerSttModels = [
  'openai/gpt-transcribe', 'elevenlabs/scribe-v3', 'x-ai/grok-stt-2.0',
  'google/gemini-3.5-transcribe', 'deepgram/nova-3',
] as const;
export type RouterSttModel = typeof routerSttModels[number];
export const routerSttRecipient = (model: RouterSttModel) => 'stt:openrouter:openrouter.ai:' + model;
export type LocalSttModel = 'moonshine-tiny-en' | 'parakeet-tdt-0.6b';
export type Billing = 'subscription' | 'local' | 'own_api_key';
export type LocalApi = 'ollama' | 'openai_compatible';
const VENDORS = ['anthropic', 'openai', 'openai-responses', 'deepseek-chat', 'openrouter'] as const;
export type KeyVendor = typeof VENDORS[number];
export const isKeyVendor = (value: unknown): value is KeyVendor => VENDORS.some(vendor => vendor === value);

export type ConsentRecord = { version: number; at: number };

export type SttSettings = {
  engine: SttEngine;
  openrouter_model: RouterSttModel;
  local_model: LocalSttModel;
  language: string;
  confirmed_recipient: string | null;
};

/** The input that was picked. The name is kept so it can be named while it is unplugged. */
export type Microphone = { id: string; name: string };

export type VoiceSettings = {
  enabled: boolean;
  consent: ConsentRecord | null;
  dictation: boolean;
  guide: boolean;
  /** Apps the user never lets Guide look at, on top of the built-in list. */
  guide_excluded: string[];
  /** `null` is the system default. */
  microphone: Microphone | null;
  stt: SttSettings;
};

export type ModelPath =
  | { kind: 'signed_in_cli'; provider: string; model?: string | null }
  | { kind: 'local_model'; endpoint: string; api: LocalApi; model: string }
  | { kind: 'own_key'; vendor: KeyVendor; model: string };

export type Selection = {
  path: ModelPath;
  billing: Billing;
  confirmed_recipient?: string | null;
};

export type ModelSettings = {
  intent: Selection | null;
  guide: Selection | null;
};

export type Unsupported = { code: 'unsupported'; message: string };

export const UNSUPPORTED: Unsupported = {
  code: 'unsupported',
  message: 'Not available in this build yet.',
};

/** Hosted speech recipient. Matches `voice_settings::STT_OPENAI_RECIPIENT`. */
export const STT_OPENAI_RECIPIENT = 'stt:openai:api.openai.com';

export const DEFAULT_LOCAL_MODEL: LocalSttModel = 'moonshine-tiny-en';
export const DEFAULT_LANGUAGE = 'en';
const LOCAL_MODELS: readonly LocalSttModel[] = ['moonshine-tiny-en', 'parakeet-tdt-0.6b'];
const ENGINES: readonly SttEngine[] = ['none', 'local', 'openai', 'openrouter'];
const BILLINGS: readonly Billing[] = ['subscription', 'local', 'own_api_key'];
const LOCAL_APIS: readonly LocalApi[] = ['ollama', 'openai_compatible'];

export const defaultSttSettings = (): SttSettings => ({
  engine: 'none',
  openrouter_model: routerSttModels[0],
  local_model: DEFAULT_LOCAL_MODEL,
  language: DEFAULT_LANGUAGE,
  confirmed_recipient: null,
});

export const defaultVoiceSettings = (): VoiceSettings => ({
  enabled: false,
  consent: null,
  dictation: false,
  guide: false,
  guide_excluded: [],
  microphone: null,
  stt: defaultSttSettings(),
});

export const defaultModelSettings = (): ModelSettings => ({
  intent: null,
  guide: null,
});

function asRecord(raw: unknown): Record<string, unknown> | null {
  return raw && typeof raw === 'object' && !Array.isArray(raw) ? raw as Record<string, unknown> : null;
}

function keptText(raw: unknown, max: number): string | null {
  if (typeof raw !== 'string') return null;
  const text = raw.trim();
  if (!text || text.length > max) return null;
  for (let i = 0; i < text.length; i++) {
    if (text.charCodeAt(i) < 32) return null;
  }
  return text;
}

/** What Rust stored. Only Rust decides what an entry has to be, and refuses the rest out loud. */
export const keptApps = (raw: unknown): string[] =>
  Array.isArray(raw) ? raw.filter((app): app is string => typeof app === 'string') : [];

export function sanitizeConsent(raw: unknown): ConsentRecord | null {
  const obj = asRecord(raw);
  if (!obj) return null;
  const version = obj.version;
  const at = obj.at;
  if (!Number.isInteger(version) || (version as number) <= 0 || (version as number) > 0xffff_ffff) return null;
  if (!Number.isInteger(at) || (at as number) <= 0) return null;
  return { version: version as number, at: at as number };
}

export function sanitizeMicrophone(raw: unknown): Microphone | null {
  const obj = asRecord(raw);
  const id = keptText(obj?.id, 512);
  return id ? { id, name: keptText(obj?.name, 512) ?? id } : null;
}

export function sanitizeEngine(raw: unknown): SttEngine {
  return ENGINES.includes(raw as SttEngine) ? raw as SttEngine : 'none';
}

export function sanitizeLocalModel(raw: unknown): LocalSttModel {
  return LOCAL_MODELS.includes(raw as LocalSttModel) ? raw as LocalSttModel : DEFAULT_LOCAL_MODEL;
}

export function sanitizeLanguage(raw: unknown): string {
  const text = keptText(raw, 16);
  if (!text || !/^[A-Za-z0-9_-]+$/.test(text)) return DEFAULT_LANGUAGE;
  return text;
}

export function sanitizeSttSettings(raw: unknown): SttSettings {
  const obj = asRecord(raw);
  const engine = sanitizeEngine(obj?.engine);
  const model = obj?.openrouter_model === undefined ? routerSttModels[0] : obj.openrouter_model;
  const valid = routerSttModels.find(id => id === model);
  const confirmation = keptText(obj?.confirmed_recipient, 200);
  return {
    engine,
    openrouter_model: valid ?? routerSttModels[0],
    local_model: sanitizeLocalModel(obj?.local_model),
    language: sanitizeLanguage(obj?.language),
    confirmed_recipient: engine === 'openrouter' && (!valid || confirmation !== routerSttRecipient(valid))
      ? null : confirmation,
  };
}

export function sanitizeVoiceSettings(raw: unknown): VoiceSettings {
  const obj = asRecord(raw);
  return {
    enabled: obj?.enabled === true,
    consent: sanitizeConsent(obj?.consent),
    dictation: obj?.dictation === true,
    guide: obj?.guide === true,
    guide_excluded: keptApps(obj?.guide_excluded),
    microphone: sanitizeMicrophone(obj?.microphone),
    stt: sanitizeSttSettings(obj?.stt),
  };
}

export function validModel(model: string): boolean {
  return model.length > 0 && model.length <= 100 && !model.startsWith('-') && /^[A-Za-z0-9._:/@-]+$/.test(model);
}

function sanitizePath(raw: unknown): ModelPath | null {
  const obj = asRecord(raw);
  if (!obj || typeof obj.kind !== 'string') return null;
  if (obj.kind === 'signed_in_cli') {
    if (typeof obj.provider !== 'string' || !obj.provider) return null;
    if (obj.model == null || obj.model === '') return { kind: 'signed_in_cli', provider: obj.provider };
    if (typeof obj.model !== 'string' || !validModel(obj.model)) return null;
    return { kind: 'signed_in_cli', provider: obj.provider, model: obj.model };
  }
  if (obj.kind === 'local_model') {
    if (typeof obj.endpoint !== 'string' || !LOCAL_APIS.includes(obj.api as LocalApi) || typeof obj.model !== 'string') return null;
    return { kind: 'local_model', endpoint: obj.endpoint, api: obj.api as LocalApi, model: obj.model };
  }
  if (obj.kind === 'own_key') {
    if (!isKeyVendor(obj.vendor) || typeof obj.model !== 'string') return null;
    return { kind: 'own_key', vendor: obj.vendor, model: obj.model };
  }
  return null;
}

function billingAgrees(path: ModelPath, billing: Billing): boolean {
  if (path.kind === 'signed_in_cli') return billing === 'subscription';
  if (path.kind === 'local_model') return billing === 'local';
  return billing === 'own_api_key';
}

function loopbackEndpoint(endpoint: string): boolean {
  try {
    const url = new URL(endpoint);
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return false;
    if (url.username || url.password) return false;
    const host = url.hostname.replace(/^\[|\]$/g, '').toLowerCase();
    return host === 'localhost' || host === '127.0.0.1' || host === '::1';
  } catch {
    return false;
  }
}

/** Keep a selection only when path and billing agree. Invalid values become null. */
export function sanitizeSelection(raw: unknown): Selection | null {
  const obj = asRecord(raw);
  if (!obj) return null;
  const path = sanitizePath(obj.path);
  const billing = BILLINGS.includes(obj.billing as Billing) ? obj.billing as Billing : null;
  if (!path || !billing || !billingAgrees(path, billing)) return null;
  if (path.kind === 'local_model' && !loopbackEndpoint(path.endpoint)) return null;
  const confirmed = obj.confirmed_recipient == null ? null : keptText(obj.confirmed_recipient, 200);
  return { path, billing, confirmed_recipient: confirmed };
}

const KEY_HOSTS: Record<KeyVendor, string> = {
  anthropic: 'api.anthropic.com',
  openai: 'api.openai.com',
  'openai-responses': 'api.openai.com',
  'deepseek-chat': 'api.deepseek.com',
  openrouter: 'openrouter.ai',
};

/** The id `model_clients::recipient` would assign. A mismatch is cleared on save, not guessed. */
export function recipientId(selection: Selection): string | null {
  const path = selection.path;
  if (path.kind === 'signed_in_cli') {
    const provider = path.provider === 'claude' ? 'claude-code' : path.provider;
    if (provider !== 'claude-code' && provider !== 'codex') return null;
    const model = path.model ? path.model : 'default';
    return `cli:${provider}:subscription:${model}`;
  }
  if (path.kind === 'local_model') {
    try {
      const url = new URL(path.endpoint);
      const api = path.api === 'ollama' ? 'ollama' : 'openai-compatible';
      return `local:${api}:${url.origin}:${path.model}`;
    } catch {
      return null;
    }
  }
  if (path.kind === 'own_key') return `key:${path.vendor}:${KEY_HOSTS[path.vendor]}:${path.model}`;
  return null;
}

export function sanitizeModelSettings(raw: unknown): ModelSettings {
  const obj = asRecord(raw);
  return {
    intent: sanitizeSelection(obj?.intent),
    guide: sanitizeSelection(obj?.guide),
  };
}

/** What the browser preview lists. It never asks the browser for a device. */
const SIMULATED_MICROPHONES: readonly Microphone[] = [
  { id: 'built-in', name: 'Built-in microphone' }, { id: 'usb', name: 'USB microphone' },
];

export type VoiceContractMock = {
  voice: VoiceSettings;
  models: ModelSettings;
  invoke: (command: VoiceCommand, args?: Record<string, unknown>) => Promise<unknown>;
};

/** In-memory stand-in for tests. The desktop app does not use this as its default. */
export function createVoiceContractMock(initial?: { voice?: unknown; models?: unknown }): VoiceContractMock {
  const state: VoiceContractMock = {
    voice: sanitizeVoiceSettings(initial?.voice),
    models: sanitizeModelSettings(initial?.models),
    invoke: async () => UNSUPPORTED,
  };
  state.invoke = async (command, args = {}) => {
    switch (command) {
      case 'voice_settings_get':
        return state.voice;
      case 'voice_settings_save':
        state.voice = sanitizeVoiceSettings(args.settings ?? args);
        return state.voice;
      case 'voice_consent_set':
        state.voice = {
          ...state.voice,
          consent: args.granted === true ? { version: 1, at: Date.now() } : null,
          enabled: args.granted === true ? state.voice.enabled : false,
        };
        return state.voice;
      case 'model_list':
        return { intent: state.models.intent, guide: state.models.guide, keys: [] };
      case 'microphones':
        return SIMULATED_MICROPHONES;
      case 'model_verify_key':
      case 'model_test':
      case 'disclosure_lines':
      case 'stt_models':
      case 'stt_model_download':
      case 'stt_model_cancel':
      case 'stt_model_remove':
        return UNSUPPORTED;
      default:
        return UNSUPPORTED;
    }
  };
  return state;
}
