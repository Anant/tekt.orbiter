import Dropdown from './Dropdown';
import { useRef, useState } from 'react';
import { allowsGuide, debugPaths, retentionNotice, usePreview, vendors, type Choice, type Task } from './voice-preview';
import type { KeyVendor } from './voice-contract';
import './voice-models.css';

export function submitKey(input: HTMLInputElement, save: (value: string) => void) {
  const value = input.value.trim();
  input.value = '';
  if (value) save(value);
}

function VendorModels({ vendor }: { vendor: KeyVendor }) {
  const api = usePreview();
  const [status, setStatus] = useState('');
  const [loading, setLoading] = useState<'verify' | 'list' | null>(null);
  return <div>
    <button type="button" className="outline-button" disabled={loading !== null || !api.native} onClick={async () => {
      setLoading('verify');
      setStatus(await api.model_verify_key(vendor));
      setLoading(null);
    }}>{loading === 'verify' ? 'Verifying…' : 'Verify key'}</button>
    <button type="button" className="outline-button" disabled={loading !== null || !api.native} onClick={async () => {
      setLoading('list');
      setStatus(await api.model_list(vendor));
      setLoading(null);
    }}>{loading === 'list' ? 'Loading…' : 'Load live models'}</button>
    <form className="vm-line" onSubmit={event => {
      event.preventDefault();
      const input = event.currentTarget.elements.namedItem('model') as HTMLInputElement;
      if (!api.addCustom(vendor, input.value)) {
        setStatus('Invalid model ID. Use up to 100 model ID characters and omit OpenRouter :online.');
        return;
      }
      input.value = '';
      setStatus('Model added to compatible menus');
    }}>
      <input type="text" name="model" required maxLength={100} autoComplete="off" spellCheck={false}
        aria-label={vendors[vendor] + ' custom model ID'} placeholder="Custom model ID" />
      <button className="outline-button">Add model</button>
    </form>
    <span role="status">{status}</span>
  </div>;
}

const debugKey = 'orbiter.settings.debugMode';

function DebugMode() {
  const api = usePreview();
  const [enabled, setEnabled] = useState(() => {
    try { return localStorage.getItem(debugKey) === 'true'; } catch { return false; }
  });
  return <div className="setting vm-debug">
    <label className="vm-line">Debug mode<input type="checkbox" checked={enabled} onChange={event => {
      const checked = event.target.checked;
      setEnabled(checked);
      try { localStorage.setItem(debugKey, String(checked)); } catch { /* Session only. */ }
    }} /></label>
    {enabled && <div>
      <pre>{JSON.stringify({ ...debugPaths(api.models), savedVendors: [...api.keys] }, null, 2)}</pre>
      {(['model_test', 'model_list'] as const).map(name => {
        const call = api.calls[name];
        if (!call) return <p key={name}>{name} · No calls yet</p>;
        return <div key={name}>
          <strong>{name} · {call.task ?? call.vendor} · {call.status} · {call.elapsedMs} ms</strong>
          {'message' in call.payload && <div>{call.payload.code} {call.payload.message}</div>}
          <strong>Sanitized JSON</strong><pre>{JSON.stringify(call.payload, null, 2)}</pre>
        </div>;
      })}
    </div>}
  </div>;
}

export function KeyRow({ vendor }: { vendor: KeyVendor }) {
  const api = usePreview();
  const saved = api.keys.has(vendor);
  const [error,setError] = useState('');
  async function update(value: string|null) {
    setError('');
    try { await api.setKey(vendor,value); }
    catch { setError('Could not update the OS keychain.'); }
  }
  return <div className="vm-vendor">
    <form onSubmit={event => {
      event.preventDefault();
      submitKey(event.currentTarget.elements.namedItem('secret') as HTMLInputElement, value => void update(value));
    }}>
      <div className="vm-line"><strong>{vendors[vendor]}</strong><small>{saved ? 'Saved in keychain' : 'Not set'}</small></div>
      <div className="vm-line">
        <input type="password" name="secret" required autoComplete="new-password" spellCheck={false}
          aria-label={vendors[vendor] + ' API key'} placeholder={api.native ? 'Paste your API key' : 'Paste a test key'} />
        <button className="outline-button" type="submit">{saved ? 'Replace' : 'Add'}</button>
        {saved && <button className="outline-button" type="button" onClick={event => {
          event.currentTarget.form?.reset();
          void update(null);
        }}>Remove</button>}
      </div>
    </form>
    {error && <p role="alert">{error}</p>}
    {saved && <VendorModels key={api.keyRevision} vendor={vendor} />}
  </div>;
}

function Picker({ task }: { task: Task }) {
  const api = usePreview();
  const guide = task === 'guide';
  const options = guide ? api.options.filter(allowsGuide) : api.options;
  const [pending, setPending] = useState<Choice | null>(null);
  const [result, setResult] = useState<{ revision: number; message: string }>();
  const testSeq = useRef(0);
  const current = api.selected[task];
  const pendingNotice = retentionNotice(task, pending);
  const label = guide ? 'Guide & Drive Model' : 'Chat & Commands Model';
  return <div className="setting vm-picker">
    <label className="vm-line"><span><strong>{label}</strong><small>{guide ? 'Vision for screen guidance.' : 'Interpret spoken requests.'}</small></span>
      <Dropdown aria-label={label} value={(pending ?? current)?.label ?? ''} onChange={event => {
        const choice = options.find(option => option.label === event.target.value);
        setResult(undefined);
        if (guide && choice) setPending(choice);
        else {
          setPending(null);
          void api.select(task, choice ?? null);
        }
      }}>
        <option value="">{guide ? 'Off' : 'Off / keywords only'}</option>
        {options.map(option => <option key={option.label}>{option.label}</option>)}
      </Dropdown>
    </label>
    {pendingNotice && <small>{pendingNotice}</small>}
    {pending ? <div className="vm-line">
      <button type="button" className="outline-button" onClick={() => setPending(null)}>Cancel</button>
      <button type="button" className="primary-button" onClick={() => {
        void api.select(task, pending);
        setPending(null);
      }}>Confirm {pending.recipient}</button>
    </div> : current && <div className="vm-line">
      <button type="button" className="outline-button" onClick={() => {
        const revision = api.keyRevision;
        const selection = current.label;
        const started = ++testSeq.current;
        const apply = (message: string) => {
          if (testSeq.current !== started || api.keyRevision !== revision || api.selected[task]?.label !== selection) return;
          setResult({ revision, message });
        };
        const message = api.model_test(task);
        if (typeof message === 'string') apply(message);
        else void message.then(apply);
      }}>Test (sends one short request)</button>
      <span role="status">{result?.revision === api.keyRevision && result.message}</span>
    </div>}
  </div>;
}

export function ModelPickers() {
  return <><Picker task="intent" /><Picker task="guide" /></>;
}

export default function ModelsSection({withPickers=true}: {withPickers?:boolean} = {}) {
  const [editing, edit] = useState<KeyVendor|null>(null);
  const api = usePreview();
  return <div className="vm">
    <p className="muted">{api.native ? 'Keys stay in this computer\'s keychain. Orbiter does not store them, and a missing key is not replaced with another provider.' : 'Preview only. Tests and keychain saves are simulated. Use dummy keys.'}</p>
    {withPickers && <ModelPickers/>}
    <h3>API keys</h3>
    <div className="key-grid">
      {(['openrouter','openai','openai-responses','anthropic','deepseek-chat'] as KeyVendor[]).map(vendor =>
        <button type="button" key={vendor} onClick={()=>edit(vendor)}>{vendors[vendor]}
          <small>{api.verified.has(vendor)?'Verified':api.keys.has(vendor)?'Saved':'Not set'}</small></button>)}
      <span>Ollama<small>Local, no key</small>
        <button type="button" className="outline-button" disabled={!api.native} onClick={() => void api.list_ollama()}>Load local models</button>
      </span>
    </div>
    <button type="button" className="text-button" onClick={()=>edit(editing?null:'openrouter')}>{editing?'Done':'+ Add or replace a key'}</button>
    {editing && <KeyRow key={editing} vendor={editing}/>}
    <DebugMode />
    {api.disclosure_lines().map(line => <p className="vm-route" key={line}>{line}</p>)}
  </div>;
}
