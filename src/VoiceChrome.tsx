import { useEffect, useRef, useState } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  CONSENT_ALLOW,
  CONSENT_BODY,
  CONSENT_DENY,
  CONSENT_TITLE,
  freshEscapeState,
  keptConsent,
  observeEscape,
  overlayModel,
  talkKey,
} from './voice-ui.mjs';
import './voice-ui.css';

type Consent = 'unset' | 'granted' | 'denied';
type VoiceStatus = {
  consent: Consent;
  microphone: boolean;
  listening: boolean;
  phase: string | null;
  error: string | null;
};

const native = isTauri();

export default function VoiceChrome({
  consent,
  onConsent,
}: {
  consent: Consent;
  onConsent: (next: Consent) => void;
}) {
  const [status, setStatus] = useState<VoiceStatus>({
    consent,
    microphone: consent === 'granted',
    listening: false,
    phase: null,
    error: null,
  });
  const escape = useRef<{ escDown: boolean; lastRelease: number | null; tripped: boolean }>(freshEscapeState());
  const talking = useRef(false);

  useEffect(() => {
    setStatus(current => ({ ...current, consent, microphone: consent === 'granted' }));
  }, [consent]);

  useEffect(() => {
    if (!native) return;
    void invoke<VoiceStatus>('voice_status').then(next => {
      setStatus(next);
      if (next.consent !== consent) onConsent(next.consent);
    }).catch(() => {});
    const subscription = listen<VoiceStatus>('voice-status', event => {
      setStatus(event.payload);
      onConsent(event.payload.consent);
    });
    return () => {
      void subscription.then(unlisten => unlisten());
    };
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const result = observeEscape(escape.current, {
        key: event.key,
        type: event.type,
        repeat: event.repeat,
        at: event.timeStamp,
      });
      escape.current = result.state;
      if (!result.trip) return;
      stop();
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('keyup', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('keyup', onKey);
    };
  }, []);

  const model = overlayModel({ ...status, consent: native ? status.consent : consent, native });

  const decide = (granted: boolean) => {
    const next = granted ? 'granted' : 'denied';
    onConsent(next);
    if (native) {
      void invoke<VoiceStatus>('set_microphone_consent', { granted })
        .then(setStatus)
        .catch(error => setStatus(current => ({ ...current, error: String(error) })));
    }
  };

  const stop = () => {
    talking.current = false;
    if (native) {
      void invoke<VoiceStatus>('voice_stop')
        .then(next => setStatus({ ...next, error: null, listening: false, phase: null }))
        .catch(() => setStatus(current => ({ ...current, error: null, listening: false, phase: null })));
    } else {
      setStatus(current => ({ ...current, listening: false, phase: null, error: null }));
    }
  };

  const talk = (pressed: boolean) => {
    if (!model.canTalk) return;
    talking.current = pressed;
    if (!native) return;
    void invoke<VoiceStatus>('voice_ptt', { pressed })
      .then(setStatus)
      .catch(error => setStatus(current => ({ ...current, listening: false, phase: null, error: String(error) })));
  };

  const onTalkKey = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    const step = talkKey(event);
    if (!step) return;
    event.preventDefault();
    talk(step === 'press');
  };

  return <>
    {model.showConsent && <section className="voice-consent" role="dialog" aria-modal="false" aria-labelledby="voice-consent-title">
      <h2 id="voice-consent-title">{CONSENT_TITLE}</h2>
      <p>{CONSENT_BODY}</p>
      <div className="voice-consent-actions">
        <button type="button" className="outline-button" onClick={() => decide(false)}>{CONSENT_DENY}</button>
        <button type="button" className="primary-button" onClick={() => decide(true)}>{CONSENT_ALLOW}</button>
      </div>
    </section>}
    {(model.showOverlay || model.canTalk) && !model.showConsent && <div className="voice-overlay" role="status" aria-live="polite">
      {model.showIndicator && <span className="voice-indicator" aria-label="Microphone is open" />}
      {model.line && <strong>{model.line}</strong>}
      {model.canTalk && <button type="button" className="voice-talk" aria-pressed={talking.current || model.listening} onPointerDown={event => { event.preventDefault(); talk(true); }} onPointerUp={() => talk(false)} onPointerLeave={() => { if (talking.current) talk(false); }} onPointerCancel={() => { if (talking.current) talk(false); }} onKeyDown={onTalkKey} onKeyUp={onTalkKey} onBlur={() => { if (talking.current) talk(false); }}>Hold to talk</button>}
      {(model.listening || model.showOverlay) && <button type="button" className="voice-stop" onClick={stop}>Stop</button>}
    </div>}
  </>;
}

export function consentOf(settings: { microphoneConsent?: unknown } | undefined): Consent {
  return keptConsent(settings?.microphoneConsent) as Consent;
}
