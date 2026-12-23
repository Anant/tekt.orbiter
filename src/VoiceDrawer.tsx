import { useEffect, useRef, useState } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { DriveLog } from './DriveLog';
import { updateLog, type DriveEntry } from './live-events';
import { LAUNCH_IDS, providers } from './providers.mjs';
import { drawerRequest, routeCommand, saysOnlyAName } from './voice-routing.mjs';

type Mode = 'Guide' | 'Drive';
type Scope = 'all' | 'chat' | 'project' | 'bot';
export function ChromeReview({ provider, choose, review }: {
  provider: string;
  choose: (id: string) => void;
  review: () => void;
}) {
  const service = providers.find(item => item.id === provider);
  return <>
    <p>{service ? 'Open the provider home in Chrome.' : 'Choose a provider to open in Chrome.'} Your search stays in Orbiter.</p>
    {service ? <button className="outline-button" onClick={review}>Review opening {service.name} in Chrome</button>
      : <div className="filters" role="group" aria-label="Choose a provider">
        {providers.filter(item => LAUNCH_IDS.includes(item.id)).map(item =>
          <button key={item.id} onClick={() => choose(item.id)}>{item.name}</button>)}
      </div>}
  </>;
}

export function useVoiceDrawer(context: { query: string; filter: string; preferred: string }, open: () => void, find: (scope: Scope, query: string, provider: string, onlyAName: boolean, strict: boolean) => void, say: (message: string) => void) {
  const [error, setError] = useState('');
  const [mode, setMode] = useState<Mode | null>(null);
  const [request, setRequest] = useState({ text: '', browser: '', provider: '' });
  const [clarify, setClarify] = useState(false);
  const [log, setLog] = useState<DriveEntry[]>([]);
  const command = useRef<(text: string) => void>(() => {});
  const show = (next: Mode, text = '') => {
    setClarify(false);
    setLog([]);
    setError('');
    setMode(next);
    setRequest(drawerRequest(text, context));
    open();
  };
  const close = () => {
    setMode(null);
    setRequest({ text: '', browser: '', provider: '' });
    setClarify(false);
    setLog([]);
  };
  command.current = text => {
    const route = routeCommand(text, clarify, mode === 'Drive');
    if (route.kind === 'clarify') {
      setClarify(true);
    } else if (route.kind === 'local') {
      close();
      find(route.scope, route.query, route.provider, !clarify && saysOnlyAName(text), !!route.strict);
    } else if (route.kind === 'run') {
      close();
      void invoke('voice_run', {text}).catch(reason => say(String(reason)));
    } else if (route.kind === 'blocked') {
      setClarify(false);
      say(route.message);
    } else if (route.kind === 'guide' || route.kind === 'drive') {
      show(route.kind === 'guide' ? 'Guide' : 'Drive', text);
    }
  };
  useEffect(() => {
    if (!isTauri()) return;
    const commands = listen<string>('voice-command', e => command.current(e.payload));
    const actions = listen<DriveEntry>('drive:action', ({payload}) => {
      setLog(previous => updateLog(previous, payload));
      if (['planning','executing','pending'].includes(payload.phase)) {
        setMode('Drive');
        open();
      }
    });
    return () => {
      void commands.then(remove => remove());
      void actions.then(remove => remove());
    };
  }, []);
  // Speech that was not addressed to Orbiter is refused in Rust, so Rust has to know too.
  useEffect(() => {
    if (isTauri()) void invoke('set_drive_open', {open: mode === 'Drive'}).catch(reason => setError(String(reason)));
  }, [mode]);
  const entry = log.at(-1);
  const busy = !!entry && !['done','stopped'].includes(entry.phase);
  const { browser: app, provider } = request;
  const label = mode + ' Preview' + (app ? ' · ' + app : '');
  const status = entry && mode === 'Drive'
    ? entry.phase === 'executing' ? 'Drive Preview' + (app ? ' in ' + app : '') + ' · Step ' + (entry.step ?? log.length) + (entry.total ? ' of ' + entry.total : '')
      : label + ' · ' + entry.phase
    : label;
  const handoff = app === 'Chrome' && isTauri();
  const launch = () => {
    if (!handoff || !provider) return;
    setError('');
    void invoke('drive_browser', {provider}).catch(reason => setError(String(reason)));
  };
  const panel = (partial: string, stop: () => void) => <section className="panel voice-panel" aria-label="Voice">
    <div className="panel-body">
      <div className="voice-path"><b>In Orbiter</b> → <b className={mode === 'Drive' ? 'amber' : ''}>{label}</b></div>
      <div className="scope-switch">{(['Guide','Drive'] as const).map(tab =>
        <button key={tab} disabled={busy} aria-pressed={tab === mode} className={tab === mode ? 'active' : ''} onClick={() => setMode(tab)}>{tab} Preview</button>)}</div>
      <p className="spoken" aria-live="polite">{partial || request.text || 'Tell Orbiter what you want to do.'}</p>
      <div className="eyebrow">ACTION LOG</div>
      {mode === 'Guide' ? <p role="log">You control the next step. Say “Orbiter, find GTM in Claude” to search, or “Orbiter, open GTM” to open it.</p>
        : entry ? <DriveLog log={log}/> : handoff ?
          <ChromeReview provider={provider} choose={id => setRequest({...request, provider: id})} review={launch}/>
          : <p role="log">No actions have run. To open a provider, say “Orbiter, open Claude in Chrome”.</p>}
      {error&&<p role="alert">{error}</p>}
    </div>
    <footer className="panel-footer"><button onClick={stop}>← Back to Orbiter</button><button onClick={stop}>Stop</button></footer>
  </section>;
  return { mode, show, close, clarify, panel, status };
}
