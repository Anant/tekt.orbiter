import { useRef, type ReactNode } from 'react';
import { catalog, devices, engines, usePreview } from './voice-preview';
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
  return <details className="setting">
    <summary>Speech recognition <span>{engines[stt.engine]}</span></summary>
    <label className="vm-line">Engine
      <select disabled={!api.voice.consent} value={stt.engine} onChange={event => {
        const engine = event.target.value as SttEngine;
        void api.save({ stt: { ...stt, engine, confirmed_recipient: null } });
      }}>
        {Object.entries(engines).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
      </select>
    </label>
    {!api.voice.consent && <small>Allow microphone access under Voice to choose a speech recognition engine.</small>}
    {stt.engine === 'openrouter' && <>
      <label className="vm-line">OpenRouter model
        <select value={stt.openrouter_model} onChange={event => api.save({ stt: {
          ...stt, openrouter_model: event.target.value as RouterSttModel, confirmed_recipient: null,
        } })}>
          {routerSttModels.map(id => <option key={id} value={id}>{id}</option>)}
        </select>
      </label>
      {!api.keys.has('openrouter') && <small>Add an OpenRouter key under AI Models to use speech recognition.</small>}
    </>}
    {recipient && <label className="vm-line">
      <input type="checkbox" checked={stt.confirmed_recipient === recipient}
        onChange={event => api.save({ stt: { ...stt, confirmed_recipient: event.target.checked ? recipient : null } })} />
      <span>Allow audio to be sent to {stt.engine === 'openrouter'
        ? 'OpenRouter (openrouter.ai -> ' + stt.openrouter_model + ')' : 'OpenAI (api.openai.com, gpt-transcribe)'}
        <small>The selected provider may process or retain your audio according to its retention policy.</small>
      </span>
    </label>}
    {stt.engine === 'openai' && !api.keys.has('openai') && <small>Add an OpenAI key under AI Models to use speech recognition.</small>}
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
  </details>;
}

export default function VoiceSection() {
  const api = usePreview();
  const { voice, input } = api;
  const sheet = useRef<HTMLDialogElement>(null);
  const lines = api.disclosure_lines();
  return <div className="vm">
    <Toggle label="Enable voice" checked={voice.enabled} onClick={() => {
      if (!voice.consent) sheet.current?.showModal();
      else void api.save({ enabled: !voice.enabled });
    }}>
      {voice.consent && <>Consent given {new Date(voice.consent.at).toLocaleDateString()} · <button type="button"
        onClick={() => api.consent(false)}>Revoke</button></>}
    </Toggle>
    {!api.native && <label className="setting"><strong>Microphone</strong>
      <select value={input.microphone} onChange={event => api.setInput({ microphone: event.target.value })}>
        {devices.map(device => <option key={device}>{device}</option>)}
      </select>
    </label>}
    {!api.native && <Toggle label="Push to talk" checked={input.push} onClick={() => api.setInput({ push: !input.push })}>
      {input.shortcut}
    </Toggle>}
    <Recognition />
    <Toggle label="Dictation" checked={voice.dictation} onClick={() => api.save({ dictation: !voice.dictation })} />
    <Toggle label="Guide mode (Beta)" checked={voice.guide} disabled={!api.guideReady()}
      onClick={() => api.save({ guide: !voice.guide })}>
      {!api.guideReady() && 'Confirm a vision model under Connect › AI Models.'}
    </Toggle>
    {lines.map(line => <p className="vm-route" key={line}>{line}</p>)}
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
