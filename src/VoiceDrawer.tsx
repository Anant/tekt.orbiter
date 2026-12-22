import { useEffect, useRef, useState } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { DriveLog } from './DriveLog';
import { updateLog, type DriveEntry } from './live-events';
import { routeCommand } from './voice-routing.mjs';

type Mode = 'Guide' | 'Drive';
type Scope = 'chat' | 'project' | 'bot';
export function useVoiceDrawer(context: { query: string; filter: string; preferred: string }, open: () => void, find: (scope: Scope, query: string, provider: string) => void) {
  const [error, setError] = useState('');
  const [mode, setMode] = useState<Mode | null>(null);
  const [request, setRequest] = useState('');
  const [clarify, setClarify] = useState(false);
  const [log, setLog] = useState<DriveEntry[]>([]);
  const command = useRef<(text: string) => void>(() => {});
  const show = (next: Mode, text = '') => {
    setClarify(false);
    setLog([]);
    setError('');
    setMode(next);
    setRequest(text);
    open();
  };
  const close = () => {
    setMode(null);
    setRequest('');
    setClarify(false);
    setLog([]);
  };
  command.current = text => {
    const route = routeCommand(text, clarify);
    if (route.kind === 'clarify') {
      setClarify(true);
    } else if (route.kind === 'local') {
      close();
      find(route.scope, route.query, route.provider);
    } else if (route.kind === 'guide' || route.kind === 'drive') {
      show(route.kind === 'guide' ? 'Guide' : 'Drive', /^do it in /i.test(text) && context.query ? context.query + ' · ' + text : text);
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
  const entry = log.at(-1);
  const busy = !!entry && !['done','stopped'].includes(entry.phase);
  const target = /\b(chrome|safari|firefox|edge)\b/i.exec(request)?.[1];
  const app = target && target[0].toUpperCase() + target.slice(1).toLowerCase();
  const label = mode + (app ? ' · ' + app : '');
  const status = entry && mode === 'Drive'
    ? entry.phase === 'executing' ? 'Driving' + (app ? ' in ' + app : '') + ' · Step ' + (entry.step ?? log.length) + (entry.total ? ' of ' + entry.total : '')
      : label + ' · ' + entry.phase
    : label;
  const provider = /\b(claude|chatgpt|grok|gemini|copilot)\b/i.exec(request)?.[1].toLowerCase()
    || (context.filter !== 'all' ? context.filter : context.preferred);
  const handoff = app === 'Chrome' && provider && isTauri();
  const service = provider === 'chatgpt' ? 'ChatGPT' : provider.charAt(0).toUpperCase() + provider.slice(1);
  const launch = () => {
    setError('');
    void invoke('drive_browser', {provider}).catch(reason => setError(String(reason)));
  };
  const panel = (partial: string, stop: () => void) => <section className="panel voice-panel" aria-label="Voice">
    <div className="panel-body">
      <div className="voice-path"><b>In Orbiter</b> → <b className={mode === 'Drive' ? 'amber' : ''}>{label}</b></div>
      <div className="scope-switch">{(['Guide','Drive'] as const).map(tab =>
        <button key={tab} disabled={busy} aria-pressed={tab === mode} className={tab === mode ? 'active' : ''} onClick={() => setMode(tab)}>{tab}</button>)}</div>
      <p className="spoken" aria-live="polite">{partial || request || 'Tell Orbiter what you want to do.'}</p>
      <div className="eyebrow">ACTION LOG</div>
      {mode === 'Guide' ? <p role="log">You control the next step. Say “Orbiter, find chat on Claude on GTM” to search saved chats.</p>
        : entry ? <DriveLog log={log}/> : handoff ? <>
          <p>Open the provider home in Chrome. Your search stays in Orbiter.</p>
          <button className="outline-button" onClick={launch}>Review opening {service} in Chrome</button>
        </> : <p role="log">No actions have run. To open a provider, say “Orbiter, open Claude in Chrome”.</p>}
      {error&&<p role="alert">{error}</p>}
    </div>
    <footer className="panel-footer"><button onClick={stop}>← Back to Orbiter</button><button onClick={stop}>Stop</button></footer>
  </section>;
  return { mode, show, close, clarify, panel, status };
}
