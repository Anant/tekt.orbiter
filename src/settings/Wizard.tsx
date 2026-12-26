import { useState, type ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { keyPages, wizardSteps } from '../first-run.mjs';
import { usePreview, vendors } from './voice-preview';
import VoiceSection from './VoiceSection';

function KeyStep({vendor}: {vendor: keyof typeof keyPages}) {
  const api = usePreview();
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState('');
  const saved = api.keys.has(vendor);
  const name = vendors[vendor];
  async function verify(key?: string) {
    setBusy(true);
    setStatus('Verifying…');
    try {
      if (key) await api.setKey(vendor,key);
      setStatus(await api.model_verify_key(vendor));
    } catch { setStatus('Could not save to the OS keychain.'); }
    finally { setBusy(false); }
  }
  return <>
    <p>Orbiter works without a key. Add one only if you want to use {name}. Verification only reads the model list. It sends no prompts.</p>
    <button className="primary-button" onClick={()=>{
      if (api.native) void invoke('open_url',{url:keyPages[vendor]}).catch(()=>setStatus('Could not open the key page.'));
      else window.open(keyPages[vendor],'_blank','noopener,noreferrer');
    }}>Get {name} API Key ↗</button>
    <form onSubmit={event=>{
      event.preventDefault();
      const input = event.currentTarget.elements.namedItem('secret') as HTMLInputElement;
      const key = input.value.trim();
      input.value='';
      if(key) void verify(key);
    }}>
      <input type="password" name="secret" aria-label={name+' API key'} autoComplete="new-password"
        placeholder={saved?'Replacement API key':'Paste API key'} required disabled={busy||!api.native} />
      <button className="outline-button" disabled={busy||!api.native}>Save & verify</button>
    </form>
    <small>{api.native ? (saved?'Saved in OS keychain':'Keys are saved only in your OS keychain.'):'Desktop app required to save and verify.'}</small>
    {saved && !api.verified.has(vendor) && <button className="text-button" disabled={busy} onClick={()=>void verify()}>Verify saved key</button>}
    <p role="status">{status || (api.verified.has(vendor)?'✓ Verified':'')}</p>
  </>;
}

export default function Wizard({step, go, pairing}: {step:number; go:(step:number)=>void; pairing:ReactNode}) {
  return <div className="wizard">
    <progress value={step+1} max={4} aria-label="Setup progress"/>
    <h3>{wizardSteps[step]}</h3>
    <p>Every step can be skipped, and changed later in Settings.</p>
    {step<2?<KeyStep key={step} vendor={step===0?'openrouter':'openai'}/>:step===2?<VoiceSection wizard/>:pairing}
    <footer>
      {step>0 && <button className="text-button" onClick={()=>go(step-1)}>Back</button>}
      <button className="text-button" onClick={()=>go(step+1)}>Skip for now</button>
      <button className="outline-button" onClick={()=>go(step+1)}>{step===3?'Finish':'Continue'}</button>
    </footer>
  </div>;
}
