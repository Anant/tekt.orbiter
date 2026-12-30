import Dropdown from './Dropdown';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { microphoneChoices, pickMicrophone } from './microphones';
import { catalog, engines, usePreview } from './voice-preview';
import { routerSttModels, routerSttRecipient, type RouterSttModel, STT_OPENAI_RECIPIENT, type LocalSttModel, type SttEngine } from './voice-contract';
import './voice-models.css';

function Toggle({ label, checked, disabled, onClick, children }: {
  label: string; checked: boolean; disabled?: boolean; onClick: () => void; children?: ReactNode;
}) {
  return <div className="setting">
    <span><strong>{label}</strong>{children && <small>{children}</small>}</span>
    <button type="button" role="switch" aria-label={label} aria-checked={checked} disabled={disabled}
      className={checked ? 'toggle on' : 'toggle'} onClick={onClick}><span /></button>
  </div>;
}

function Recognition() {
  const api = usePreview();
  const { stt } = api.voice;
  const recipient = stt.engine === 'openrouter' ? routerSttRecipient(stt.openrouter_model)
    : stt.engine === 'openai' ? STT_OPENAI_RECIPIENT : null;
  return <div className="setting vm-picker">
    <label className="vm-line"><span><strong>Speech-to-Text</strong><small>Choose where to transcribe audio.</small></span>
      <Dropdown aria-label="Speech-to-Text" disabled={!api.voice.consent} value={stt.engine} onChange={event => {
        const engine = event.target.value as SttEngine;
        void api.save({ stt: { ...stt, engine, confirmed_recipient: null } });
      }}>
        {Object.entries(engines).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
      </Dropdown>
    </label>
    {!api.voice.consent && <small>Allow microphone access under Voice to choose a speech recognition engine.</small>}
    {stt.engine === 'openrouter' && <>
      <label className="vm-line">OpenRouter model
        <Dropdown aria-label="OpenRouter model" value={stt.openrouter_model} onChange={event => api.save({ stt: {
          ...stt, openrouter_model: event.target.value as RouterSttModel, confirmed_recipient: null,
        } })}>
          {routerSttModels.map(id => <option key={id} value={id}>{id}</option>)}
        </Dropdown>
      </label>
      {!api.keys.has('openrouter') && <small>Add an OpenRouter key under API keys to use speech recognition.</small>}
    </>}
    {recipient && <label className="vm-line">
      <input type="checkbox" checked={stt.confirmed_recipient === recipient}
        onChange={event => api.save({ stt: { ...stt, confirmed_recipient: event.target.checked ? recipient : null } })} />
      <span>Allow audio to be sent to {stt.engine === 'openrouter'
        ? 'OpenRouter (openrouter.ai -> ' + stt.openrouter_model + ')' : 'OpenAI (api.openai.com, gpt-transcribe)'}
        <small>The selected provider may process or retain your audio according to its retention policy.</small>
      </span>
    </label>}
    {stt.engine === 'openai' && !api.keys.has('openai') && <small>Add an OpenAI key under API keys to use speech recognition.</small>}
    {stt.engine === 'local' && (Object.keys(catalog) as LocalSttModel[]).map(id => {
      const model = catalog[id];
      const percent = api.progress.get(id);
      return <div key={id} className="vm-line">
        <label>
          <input type="radio" name="local-stt" checked={id === stt.local_model}
            onChange={() => api.save({ stt: { ...stt, local_model: id } })} />
          {model.name}
          <small>{model.size} · {model.license} · {percent === 100 ? 'Installed' : percent == null ? 'Not installed' : percent + '%'}</small>
          {percent != null && percent < 100 && <progress aria-label={model.name} value={percent} max={100} />}
        </label>
        {percent == null
          ? <button type="button" className="outline-button" onClick={() => api.download(id)}>Download</button>
          : <button type="button" className="outline-button" onClick={() => api.discard(id)}>{percent === 100 ? 'Remove' : 'Cancel'}</button>}
      </div>;
    })}
  </div>;
}

/** Lists names only. Nothing here opens a microphone or makes the system ask for one. */
function MicrophonePicker() {
  const api = usePreview();
  const { value, options, note } = microphoneChoices(api.microphones, api.voice.microphone);
  const [error, setError] = useState('');
  useEffect(() => {
    const list = () => void api.listMicrophones().then(() => setError(''), reason => setError('Could not list microphones: ' + String(reason)));
    list();
    // One plugged in while Settings was behind another window.
    window.addEventListener('focus', list);
    return () => window.removeEventListener('focus', list);
  }, [api]);
  return <div className="setting vm-picker">
    <label className="vm-line"><span><strong>Microphone input</strong><small>The microphone Orbiter listens to when you talk.</small></span>
      <Dropdown aria-label="Microphone input" value={value} onChange={event => void api.save({
        microphone: pickMicrophone(api.microphones, api.voice.microphone, event.target.value),
      }).then(() => setError(''), reason => setError(String(reason)))}>
        {options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
      </Dropdown>
    </label>
    {note && <small role="status">{note}</small>}
    {error && <small role="alert">{error}</small>}
  </div>;
}

/** Stays editable while Guide is off, so the list can be right before the first look. */
export function GuideExclusions() {
  const api = usePreview();
  const apps = api.voice.guide_excluded;
  const [name, setName] = useState('');
  const [error, setError] = useState('');
  const keep = (next: string[]) => api.save({ guide_excluded: next })
    .then(() => { setError(''); return true; }, reason => { setError(String(reason)); return false; });
  const add = () => { if (name.trim()) void keep([...apps, name.trim()]).then(saved => { if (saved) setName(''); }); };
  return <div className="vm-under">
    <span><strong>Apps Guide and Drive never touch</strong>
      <small>Password managers and system sign-in windows are always on this list. Add any other app by its program name, such as outlook.exe. Guide never looks at these apps, and Drive never opens, reads or clicks in them. Guide also shows the name when it asks to look.</small></span>
    {apps.map(app => <div key={app} className="vm-line"><span>{app}</span>
      <button type="button" className="outline-button" aria-label={'Let Guide and Drive use ' + app + ' again'}
        onClick={() => void keep(apps.filter(other => other !== app))}>Remove</button></div>)}
    <div className="vm-line">
      <input type="text" aria-label="App Guide and Drive never touch" placeholder="outlook.exe" maxLength={260} value={name}
        onChange={event => setName(event.target.value)}
        // Preferences is a form, and Enter in it would save and close.
        onKeyDown={event => { if (event.key === 'Enter') { event.preventDefault(); add(); } }} />
      <button type="button" className="outline-button" disabled={!name.trim()} onClick={add}>Add</button>
    </div>
    {error && <small role="alert">{error}</small>}
  </div>;
}

export default function VoiceSection({wizard=false,children}: {wizard?:boolean;children?:ReactNode} = {}) {
  const api = usePreview();
  const { voice, input } = api;
  const sheet = useRef<HTMLDialogElement>(null);
  const lines = api.disclosure_lines();
  return <div className="vm">
    <Toggle label="Voice" checked={voice.enabled} onClick={() => {
      if (!voice.consent) sheet.current?.showModal();
      else void api.save({ enabled: !voice.enabled });
    }}>
      {!voice.consent && "Allow microphone access to start."}
      {voice.consent && <>Consent given {new Date(voice.consent.at).toLocaleDateString()} · <button type="button"
        onClick={() => api.consent(false)}>Revoke</button></>}
    </Toggle>
    <Recognition />
    {children}
    {!wizard && <MicrophonePicker />}
    {!api.native && <Toggle label="Push to talk" checked={input.push} onClick={() => api.setInput({ push: !input.push })}>
      {input.shortcut}
    </Toggle>}
    {!wizard && <><Toggle label="Dictation" checked={voice.dictation} onClick={() => api.save({ dictation: !voice.dictation })} />
    <Toggle label="Guide mode (Preview)" checked={voice.guide} disabled={!api.guideReady()}
      onClick={() => api.save({ guide: !voice.guide })}>
      {!api.guideReady() && 'Confirm a vision model under AI & Voice.'}
    </Toggle>
    <GuideExclusions />
    </>}
    {!api.native && <p className="muted">Preview only. Devices and downloads are simulated. Your microphone stays off.</p>}
    <dialog ref={sheet} className="modal" aria-labelledby="vm-consent">
      <h2 id="vm-consent">Allow the microphone?</h2>
      <p>Voice uses your microphone to recognize speech when you talk. You can revoke access here at any time. This permission excludes screen capture.</p>
      {lines.map(line => <p key={line}>{line}</p>)}
      <div className="form-actions">
        <button type="button" className="outline-button" onClick={() => sheet.current?.close()}>Cancel</button>
        <button type="button" className="primary-button" onClick={() => {
          sheet.current?.close();
          void api.consent(true);
        }}>Allow microphone</button>
      </div>
    </dialog>
  </div>;
}
