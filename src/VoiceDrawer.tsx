import { useEffect, useRef, useState } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { DriveLog } from './DriveLog';
import { useGuide } from './GuidePanel';
import RobotGlyph from './ui/robot-glyph';
import { updateLog, type DriveEntry } from './live-events';
import { LAUNCH_IDS, providers } from './providers.mjs';
import { chromeHandoff, drawerRequest, guideQuestion, routeCommand, saysOnlyAName } from './voice-routing.mjs';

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

export function DriveStart({ text, change, start }: {
  text: string;
  change: (text: string) => void;
  start: () => void;
}) {
  return <form className="drive-start" onSubmit={event => { event.preventDefault(); start(); }}>
    <label htmlFor="drive-request">What should Drive do?</label>
    <textarea id="drive-request" rows={2} maxLength={500} value={text} placeholder="Open Notepad and type a shopping list"
      onChange={event => change(event.target.value)}
      onKeyDown={event => { if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); start(); } }}/>
    <button type="submit" className="primary-button" disabled={!text.trim()}>Start Drive</button>
    <small>Routine steps in the app you name run after a countdown you can cancel. Anything risky or unclear, and every paste, waits for your approval here. Using the mouse or keyboard in that app stops Drive.</small>
  </form>;
}

export function useVoiceDrawer(context: { query: string; filter: string; preferred: string }, open: () => void, find: (scope: Scope, query: string, provider: string, onlyAName: boolean, strict: boolean) => void, say: (message: string) => void) {
  const [error, setError] = useState('');
  const [mode, setMode] = useState<Mode | null>(null);
  const [request, setRequest] = useState({ text: '', browser: '', provider: '' });
  const [clarify, setClarify] = useState(false);
  const [log, setLog] = useState<DriveEntry[]>([]);
  const [task, setTask] = useState('');
  const [running, setRunning] = useState(false);
  const [report, setReport] = useState('');
  const guide = useGuide();
  const command = useRef<(text: string) => void>(() => {});
  const asked = useRef<(request: string) => void>(() => {});
  const show = (next: Mode, text = '') => {
    setClarify(false);
    setLog([]);
    setError('');
    setReport('');
    setTask(text.replace(/^drive\b[\s,:]*/i, ''));
    guide.reset(next === 'Guide' ? guideQuestion(text) : '');
    setMode(next);
    setRequest(drawerRequest(text, context));
    open();
  };
  const close = () => {
    setMode(null);
    setRequest({ text: '', browser: '', provider: '' });
    setClarify(false);
    setLog([]);
    setReport('');
    guide.reset();
  };
  command.current = text => {
    const route = routeCommand(text, clarify, mode === 'Drive');
    if (route.kind === 'clarify') {
      setClarify(true);
    } else if (route.kind === 'local') {
      close();
      find(route.scope, route.query, route.provider, !clarify && saysOnlyAName(text), !!route.strict);
    } else if (route.kind === 'run') {
      // True: nothing saved has that name, and Drive is open for "open Gmail in Chrome".
      void invoke<boolean>('voice_run', {text}).then(drives => drives ? show('Drive', text) : close(),
        reason => { close(); say(String(reason)); });
    } else if (route.kind === 'routine') {
      if (!isTauri()) { say('A spoken routine runs in the desktop app.'); return; }
      void invoke<string>('routines_run', { name: route.name }).then(report => { say(report); },
        reason => { close(); say(String(reason)); });
    } else if (route.kind === 'blocked') {
      setClarify(false);
      say(route.message);
    } else if (route.kind === 'guide' || route.kind === 'drive') {
      show(route.kind === 'guide' ? 'Guide' : 'Drive', text);
    }
  };
  // Rust started Drive on what was said, so the panel shows it as if Start Drive had been pressed.
  asked.current = request => { show('Drive', request); setRunning(true); };
  useEffect(() => {
    if (!isTauri()) return;
    const asks = listen<string>('drive:asked', e => asked.current(e.payload));
    const ends = listen<{ok: boolean; message: string}>('drive:ended', ({payload}) => {
      (payload.ok ? setReport : setError)(payload.message);
      setRunning(false);
    });
    const commands = listen<string>('voice-command', e => command.current(e.payload));
    const actions = listen<DriveEntry>('drive:action', ({payload}) => {
      setLog(previous => updateLog(previous, payload));
      if (['planning','executing','pending'].includes(payload.phase)) {
        setMode('Drive');
        open();
      }
    });
    return () => {
      void asks.then(remove => remove());
      void ends.then(remove => remove());
      void commands.then(remove => remove());
      void actions.then(remove => remove());
    };
  }, []);
  // Speech that was not addressed to Orbiter is refused in Rust, so Rust has to know too.
  useEffect(() => {
    if (isTauri()) void invoke('set_drive_open', {open: mode === 'Drive'}).catch(reason => say(String(reason)));
  }, [mode]);
  const entry = log.at(-1);
  const busy = running || guide.busy || !!entry && !['done','stopped'].includes(entry.phase);
  const asks = entry?.phase === 'pending' ? entry : null;
  const { browser: app, provider } = request;
  const label = mode + ' Preview' + (app ? ' · ' + app : '');
  const status = entry && mode === 'Drive'
    ? entry.phase === 'executing' ? 'Drive Preview' + (app ? ' in ' + app : '') + ' · Step ' + (entry.step ?? log.length) + (entry.total ? ' of ' + entry.total : '')
      : label + ' · ' + entry.phase
    : label;
  // `task` is what was said. `request.text` can start with the search the words referred to.
  const handoff = app === 'Chrome' && isTauri() && chromeHandoff(task);
  const launch = () => {
    if (!handoff || !provider) return;
    setError('');
    void invoke('drive_browser', {provider}).catch(reason => setError(String(reason)));
  };
  const start = () => {
    const request = task.trim();
    if (!isTauri() || !request || busy) return;
    setError('');
    setReport('');
    setLog([]);
    setRunning(true);
    // Both outcomes carry the list of steps that ran.
    void invoke<string>('drive_start', {request})
      .then(setReport, reason => setError(String(reason)))
      .finally(() => setRunning(false));
  };
  const halt = () => void invoke('voice_stop').catch(reason => setError(String(reason)));
  const panel = (partial: string, back: () => void, stop: () => void) => <section className="panel voice-panel" aria-label="Voice">
    <div className="panel-body">
      <div className="voice-path"><RobotGlyph size={20}/><b>In Orbiter</b> → <b className={mode === 'Drive' ? 'amber' : ''}>{label}</b></div>
      <div className="scope-switch">{(['Guide','Drive'] as const).map(tab =>
        <button key={tab} disabled={busy} aria-pressed={tab === mode} className={tab === mode ? 'active' : ''} onClick={() => { if (tab !== mode) guide.reset(); setMode(tab); }}>{tab} Preview</button>)}</div>
      <p className="spoken" aria-live="polite">{partial || request.text || 'Listening…'}</p>
      <div className="eyebrow">{mode === 'Guide' ? 'POINTS AND EXPLAINS ONLY' : 'ACTION LOG'}</div>
      {mode === 'Guide' ? <>{guide.panel}<p>To search, say “Orbiter, find GTM in Claude”. To open a saved chat, say “Orbiter, open GTM”.</p></>
        : entry ? <DriveLog log={log}/> : handoff ?
          <ChromeReview provider={provider} choose={id => setRequest({...request, provider: id})} review={launch}/>
          : <p role="log">{isTauri() ? 'No actions have run.' : 'Drive runs in the desktop app.'}</p>}
      {mode === 'Drive' && report && <p className="drive-report" role="status">{report}</p>}
      {mode === 'Drive' && error && <p className="drive-report" role="alert">{error}</p>}
      {mode === 'Drive' && isTauri() && !handoff && (busy
        ? <button type="button" className="outline-button danger drive-stop" onClick={halt}>Stop Drive</button>
        : <DriveStart text={task} change={setTask} start={start}/>)}
    </div>
    <footer className="panel-footer"><button onClick={back}>← Back to Orbiter</button><button onClick={stop}>Stop</button></footer>
  </section>;
  return { mode, show, close, clarify, panel, status, busy, asks };
}
