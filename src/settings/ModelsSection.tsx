import { useRef, useState } from 'react';
import { allowsGuide, choices, usePreview, vendors, type Choice, type Task } from './voice-preview';
import type { KeyVendor } from './voice-contract';
import './voice-models.css';

export function submitKey(input: HTMLInputElement, save: (value: string) => void) {
  const value = input.value.trim();
  input.value = '';
  if (value) save(value);
}

function KeyRow({ vendor }: { vendor: KeyVendor }) {
  const api = usePreview();
  const saved = api.keys.has(vendor);
  return <form onSubmit={event => {
    event.preventDefault();
    submitKey(event.currentTarget.elements.namedItem('secret') as HTMLInputElement, value => api.setKey(vendor, value));
  }}>
    <div className="vm-line"><strong>{vendors[vendor]}</strong><small>{saved ? 'Saved in keychain' : 'Not set'}</small></div>
    <div className="vm-line">
      <input type="password" name="secret" required autoComplete="new-password" spellCheck={false}
        aria-label={vendors[vendor] + ' API key'} placeholder={api.native ? 'Paste your API key' : 'Paste a test key'} />
      <button className="outline-button" type="submit">{saved ? 'Replace' : 'Add'}</button>
      {saved && <button className="outline-button" type="button" onClick={event => {
        event.currentTarget.form?.reset();
        api.setKey(vendor, null);
      }}>Remove</button>}
    </div>
  </form>;
}

function Picker({ task }: { task: Task }) {
  const api = usePreview();
  const guide = task === 'guide';
  const options = guide ? choices.filter(allowsGuide) : choices;
  const [pending, setPending] = useState<Choice | null>(null);
  const [result, setResult] = useState<{ revision: number; message: string }>();
  const testSeq = useRef(0);
  const current = api.selected[task];
  const label = guide ? 'Guide' : 'Voice commands';
  return <div className="setting vm-picker">
    <label className="vm-line"><strong>{label}</strong>
      <select value={(pending ?? current)?.label ?? ''} onChange={event => {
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
      </select>
    </label>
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

export default function ModelsSection() {
  const api = usePreview();
  return <div className="vm">
    <p className="muted">{api.native ? 'Keys stay in this computer\'s keychain. Orbiter does not store them, and a missing key is not replaced with another provider.' : 'Preview only. Tests and keychain saves are simulated. Use dummy keys.'}</p>
    <Picker task="intent" />
    <Picker task="guide" />
    <details className="setting">
      <summary>API keys</summary>
      {(Object.keys(vendors) as KeyVendor[]).map(vendor => <KeyRow key={vendor} vendor={vendor} />)}
    </details>
    {api.disclosure_lines().map(line => <p className="vm-route" key={line}>{line}</p>)}
  </div>;
}
