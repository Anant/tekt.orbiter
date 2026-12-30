import Wizard from './settings/Wizard';
import {scale,setScale} from './settings/scale';
import {pushToTalk,usePreview,type PushToTalkView} from './settings/voice-preview';
import Dropdown from './settings/Dropdown';
import { useEffect, useRef, useState } from 'react';
import { ShieldCheck } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { browserNameError, clampBrowserName, nextBrowserDraft, renameNotice } from './browser-name.mjs';
import { ago, connectedBrowserName, assistantFromReport, controlEnabled, copiedValue, countIndex, indexLine, lastSyncLine, otherClientGuidance, pairingLine, RESTORE_WARNING, restoreConfirm, resyncNotice, shownPairOrigin, writeClipboard } from './preference-groups.mjs';
import { BUNDLED_EXTENSION_VERSION, channelLabel, releaseChannel, releaseChannelLabel, updateChannel } from './updates.mjs';
import { EXTENSION_INSTALL_HINT, fallbackDownloads, resolveExtensionDownloads } from './extension-downloads.mjs';
import { ABOUT_LINES, BUILD_FRESH_NOTE, MODEL_WEIGHTS_NOTE, THIRD_PARTY_CREDITS } from './third-party.mjs';
import { changeApp, LAUNCH_IDS, providers } from './providers.mjs';
import { PILL_PLACES, pillPlace } from './placement.mjs';
import { defaultBrowserOptions, keptProviderBrowsers, providerBrowserOptions, resolveDefaultBrowser, selectedDefaultBrowser, selectedProviderBrowser } from './default-browser.mjs';
import ProviderMark from './provider-mark';
import VoiceSection from './settings/VoiceSection';
import ModelsSection, {ModelPickers} from './settings/ModelsSection';
import MessageTextSection from './settings/MessageTextSection';
import RoutinesSection from './settings/RoutinesSection';

import type { DockSide, Item, LaunchId, PillPlace, Settings } from './types';

type Paired = { origin: string; label: string; kind?: string; paired_at: number; last_seen?: number };
type ServiceInfo = { port: number; pairing_seconds: number; paired: Paired[] } | null;
type Caps = { docks?: boolean; layered?: boolean; shortcut_label: string; shortcut: boolean; move_shortcut?: boolean; move_shortcut_label?: string } | null;
const MOVE_SHORTCUT = { mac: 'Cmd + Option + Shift + M', other: 'Ctrl + Alt + Shift + M' };
type IndexStatus = { chats: number; projects: number; last_import: number | null };
type ClaudeReport = { status: string; changed: boolean; path: string; backup?: string | null; message: string };
const APP_NAMES: Record<LaunchId, string> = { claude: 'Claude', chatgpt: 'ChatGPT', grok: 'Grok', gemini: 'Gemini', copilot: 'Copilot' };
type SettingsFocus = { tab?: string; section: string; nonce: number } | null;

const pages = [
  {name:'Setup Wizard', sections:[]},
  {name:'AI & Voice', sections:['voice','ai-models','shortcuts','routines']},
  {name:'Providers & Sync', sections:['providers','sync','message-text','behavior']},
  {name:'Browser & MCP', sections:['pairing','connection']},
  {name:'Window & Robot', sections:['appearance']},
  {name:'Updates', sections:['advanced']},
];

export default function Preferences({
  native, ready, mac, caps, settings, service, pairing, extensionNotice, items, index, indexError,
  version, availableUpdate, updateError, checkNote, checking, checkedAt, updating, focus,
  installed, installedKnown, onToggle, onInsertDraft, onMicrophone, onApps, onDock, onPlace, onBrowser, onProviderBrowser, onReleaseChannel, onExport, onImport, onOpen, onNotice, onPairing, onRefresh, onResync, onCheck, onInstall,
}: {
  native: boolean;
  ready: boolean;
  mac: boolean;
  caps: Caps;
  settings: Settings;
  service: ServiceInfo;
  pairing: number;
  extensionNotice: string;
  items: Item[];
  index: IndexStatus | null;
  indexError: string;
  version: string;
  availableUpdate: string;
  updateError: string;
  checkNote: string;
  checking: boolean;
  checkedAt: number;
  updating: boolean;
  focus?: SettingsFocus;
  installed: Array<{ name?: string } | string>;
  installedKnown: boolean;
  onToggle: (key: 'robot' | 'floatingRobot' | 'edgeSliver') => void;
  onInsertDraft: () => void;
  onMicrophone: (granted: boolean) => void;
  onDock: (side: DockSide) => void;
  onPlace: (place: PillPlace) => void;
  onBrowser: (browser: string) => void;
  onProviderBrowser: (provider: string, browser: string) => void;
  onApps: (change: { ok: boolean; reason: string; apps: Settings['apps']; defaultApp: Settings['defaultApp']; grok: boolean }) => void;
  onExport: (format: 'markdown' | 'csv' | 'json') => void;
  onImport: (file: File) => void;
  onOpen: (url: string, provider?: string) => void;
  onNotice: (message: string) => void;
  onPairing: (seconds: number) => void;
  onRefresh: () => void | Promise<unknown>;
  onResync: () => Promise<IndexStatus | null>;
  onCheck: () => void;
  onInstall: () => void;
  onReleaseChannel: (channel: 'stable' | 'dev') => void;
}) {
  const [now, setNow] = useState(() => Date.now());
  const [ptt, setPtt] = useState<PushToTalkView | null>(null);
  const [pttChord, setPttChord] = useState('Ctrl + Alt + Space');
  const [pttMode, setPttMode] = useState<'hold' | 'toggle'>('hold');
  const [pttEnabled, setPttEnabled] = useState(false);
  const [pttError, setPttError] = useState('');
  const [reading, setReading] = useState(false);
  const [assistant, setAssistant] = useState('unchecked');
  const [repairing, setRepairing] = useState(false);
  const {setupDismissed,dismissSetup} = usePreview();
  // Until a page is picked, the one shown follows what is saved, which can arrive after this mounts.
  const [picked,setPage] = useState<number|null>(null);
  const page = picked ?? (setupDismissed?1:0);
  const [step,setStep] = useState(0);
  const [zoom,setZoom] = useState(()=>typeof localStorage === 'undefined'?100:scale());
  const browser = page===3 || (page===0 && step===3);
  useEffect(()=>{
    const change=()=>setZoom(scale());
    window.addEventListener('orbiter-scale',change);
    return ()=>window.removeEventListener('orbiter-scale',change);
  },[]);
  const [liveIndex, setLiveIndex] = useState<IndexStatus | null>(null);
  const [restoreArmed, setRestoreArmed] = useState(false);
  const backupInput = useRef<HTMLInputElement>(null);
  const restoreRef = useRef<HTMLButtonElement>(null);
  const confirmRestoreRef = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef<'confirm' | 'restore' | null>(null);
  const checkSeq = useRef(0);
  const noticeRef = useRef(onNotice);
  const refreshRef = useRef(onRefresh);
  noticeRef.current = onNotice;
  refreshRef.current = onRefresh;
  const channel = releaseChannel(settings.updateChannel, version);

  const [downloads, setDownloads] = useState(() => fallbackDownloads(channel));
  useEffect(() => {
    let stop = false;
    if(!browser)return;
    setDownloads(fallbackDownloads(channel));
    void resolveExtensionDownloads(channel).then(next => { if (!stop) setDownloads(next); });
    return () => { stop = true; };
  }, [channel,browser]);
  useEffect(() => {
    const which = restoreFocus.current;
    if (!which) return;
    restoreFocus.current = null;
    (which === 'confirm' ? confirmRestoreRef : restoreRef).current?.focus();
  }, [restoreArmed]);
  const state = { native, ready, service: !!service, paired: !!service?.paired.length };
  const enabled = (id: string) => controlEnabled(id, state);
  const counted = liveIndex ?? index ?? countIndex(items);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30000);
    return () => window.clearInterval(timer);
  }, []);
  useEffect(() => {
    if (!focus?.nonce) return;
    const target=pages.findIndex(item=>item.sections.includes(focus.section));
    if(target>=0)setPage(target);
  }, [focus?.nonce]);
  useEffect(() => {
    if (index) setLiveIndex(index);
  }, [index]);
  useEffect(() => {
    if (!native || page!==2) return;
    let stop = false;
    const timer = window.setInterval(() => {
      void invoke<IndexStatus>('index_status').then(status => { if (!stop && status) setLiveIndex(status); }).catch(() => {});
    }, 2000);
    return () => { stop = true; window.clearInterval(timer); };
  }, [native,page]);
  useEffect(()=>{
    if (!pushToTalk) return;
    setPtt(pushToTalk);
    setPttChord(pushToTalk.chord);
    setPttMode(pushToTalk.mode);
    setPttEnabled(pushToTalk.enabled);
  },[pushToTalk?.chord,pushToTalk?.mode,pushToTalk?.enabled,pushToTalk?.registered]);
  useEffect(() => {
    if (!native || page!==3) return;
    const seq = ++checkSeq.current;
    let stop = false;
    void invoke<ClaudeReport>('check_claude_desktop').then(report => {
      if (stop || seq !== checkSeq.current) return;
      setAssistant(assistantFromReport(report));
    }).catch(error => {
      if (stop || seq !== checkSeq.current) return;
      noticeRef.current(`Could not check Claude Desktop: ${error instanceof Error ? error.message : String(error)}`);
    });
    return () => { stop = true; };
  }, [native,page]);
  const waitingForPair = native && !!service && service.paired.length === 0 && browser;
  useEffect(() => {
    if (!waitingForPair) return;
    const pull = () => { void Promise.resolve(refreshRef.current()).catch(() => {}); };
    pull();
    const timer = window.setInterval(pull, 2000);
    return () => window.clearInterval(timer);
  }, [waitingForPair]);
  const browserOptions = defaultBrowserOptions({ paired: service?.paired ?? [], installed, selected: settings.defaultBrowser });
  const browserPlan = resolveDefaultBrowser(settings.defaultBrowser, { paired: service?.paired ?? [], installed, installedKnown });
  const copy = async (action: 'copy-url' | 'copy-connection') => {
    const named = action === 'copy-url' ? 'MCP URL' : 'connection JSON';
    try {
      const link = await invoke<{ url: string; connection: string }>('mcp_link');
      const text = copiedValue(link, action);
      if (!text) {
        onNotice(`The ${named} was not a loopback connection, so it was not copied.`);
        return;
      }
      await writeClipboard(text);
      onNotice(action === 'copy-url'
        ? 'MCP URL copied. Paste it into a local client’s URL field. It has no pairing token.'
        : 'Connection JSON copied. It contains the pairing token. Paste it into a client on this computer, not into a chat or a file you sync.');
    } catch (error) {
      onNotice(`Could not copy the ${named}: ${error instanceof Error ? error.message : String(error)}`);
    }
  };
  const resync = async () => {
    if (reading) return;
    setReading(true);
    setNow(Date.now());
    try {
      const status = await onResync();
      onNotice(status ? resyncNotice(status, Date.now()) : 'Could not read the index.');
    } catch (error) {
      onNotice(`Could not read the index: ${error instanceof Error ? error.message : String(error)}`);
    } finally {
      setReading(false);
    }
  };
  const pairingStatus = !native
    ? 'This preview has no companion service. Pairing runs in the desktop app.'
    : !service
      ? 'The companion service is not running, so saving from a browser is unavailable.'
      : pairing > 0
        ? `Pairing is open for ${pairing}s. Open Orbiter Link in your browser and choose Pair with Orbiter.`
        : pairingLine(service.paired, now);
  const checkStatus = !native
    ? 'Update checks run in the desktop app.'
    : checking
      ? 'Checking for an update…'
      : checkNote
        ? checkNote
        : updateError
          ? updateError
          : availableUpdate
            ? `Orbiter ${availableUpdate} is ready.`
            : checkedAt
              ? `Checked ${ago(checkedAt, now)}. This is the current build.`
              : '';
  const repairClaude = () => {
    if (repairing) return;
    const seq = ++checkSeq.current;
    setRepairing(true);
    void invoke<ClaudeReport>('connect_claude_desktop').then(report => {
      if (seq === checkSeq.current) setAssistant(assistantFromReport(report));
      onNotice(report?.message || 'Claude Desktop was checked.');
    }).catch(error => {
      onNotice(`Could not check Claude Desktop: ${error instanceof Error ? error.message : String(error)}`);
    }).finally(() => setRepairing(false));
  };
  const openInstall = () => { if (service) onOpen(`http://127.0.0.1:${service.port}/`); };
  const chooseRestore = (action: 'arm' | 'confirm' | 'cancel') => {
    const next = restoreConfirm(restoreArmed, action);
    restoreFocus.current = next.armed ? 'confirm' : action === 'cancel' ? 'restore' : null;
    setRestoreArmed(next.armed);
    if (next.open) backupInput.current?.click();
  };
  const pairControl = pairing > 0
    ? <button type="button" className="outline-button" disabled={!enabled('pair')} onClick={() => { void invoke('stop_pairing').then(() => { onPairing(0); void Promise.resolve(onRefresh()).catch(() => {}); }).catch(() => onNotice('Could not close pairing.')); }}>Stop</button>
    : <button type="button" className="outline-button" disabled={!enabled('pair')} onClick={() => { void invoke<number>('start_pairing').then(seconds => { onPairing(seconds); void Promise.resolve(onRefresh()).catch(() => {}); onNotice('Pairing is open for 60 seconds. Open Orbiter Link in your browser and choose Pair with Orbiter.'); }).catch(() => onNotice('Pairing could not be opened.')); }}>Pair a browser</button>;
  const forgetControl = <button type="button" className="outline-button" disabled={!enabled('forget-pairing')} onClick={() => { void invoke('unpair_browsers').then(() => { onPairing(0); void Promise.resolve(onRefresh()).catch(() => {}); onNotice('The pairing token was replaced. Browsers have to pair again, and a copied MCP connection has to be copied again.'); }).catch(() => onNotice('Could not forget the paired browsers.')); }}>Forget pairing</button>;
  const repairControl = <button type="button" className="outline-button" disabled={!enabled('connect-claude') || repairing} aria-busy={repairing} onClick={repairClaude}>{repairing ? 'Checking…' : 'Check and repair'}</button>;
  const copyControls = <>
    <button type="button" className="outline-button" aria-label="Copy MCP URL" disabled={!enabled('copy-url')} onClick={() => void copy('copy-url')}>Copy URL</button>
    <button type="button" className="outline-button" aria-label="Copy connection JSON" disabled={!enabled('copy-connection')} onClick={() => void copy('copy-connection')}>Copy connection JSON</button>
  </>;
  const sectionBody = (id: string) => {
    if (id === 'pairing') return <>

      <p className="pref-status" aria-live={pairing > 0 ? 'off' : 'polite'}>{pairingStatus}</p>
      <div className="setting extension-downloads"><span><strong>Download Orbiter Link</strong><small>{EXTENSION_INSTALL_HINT}</small></span><div className="pref-actions">
        <button type="button" className="outline-button" title={downloads.chrome.name || 'Releases page'} onClick={() => onOpen(downloads.chrome.url)}>Chrome / Edge (.zip)</button>
        <button type="button" className="outline-button" title={downloads.firefox.name || 'Releases page'} onClick={() => onOpen(downloads.firefox.url)}>Firefox ({downloads.firefox.name.endsWith('.zip') ? '.zip' : '.xpi'})</button>
      </div></div>
      {downloads.reason && <p className="pref-note">{downloads.reason}</p>}
      <div className="pref-actions">
        <button type="button" className="outline-button" disabled={!enabled('install-link')} onClick={openInstall}>Open steps</button>
        {pairControl}
      </div>
      <p className="pref-note">Forget pairing takes a new token. Browsers have to pair again, and a copied MCP connection has to be copied again.</p>
      {extensionNotice && <p className="pref-note">{extensionNotice.startsWith('unknown/invalid') ? `Orbiter Link version is ${extensionNotice}. The update feed's extensionVersion could not be read.` : `Orbiter Link ${extensionNotice} is on this release. Load the new zip or xpi. Orbiter does not install it for you.`}</p>}
      {native && !!service?.paired.length && <div className="setting browser-names"><span><strong>Browser names</strong><small>Rename a browser after it connects. The name is only a label in Orbiter.</small></span><div>{service.paired.map(client => <BrowserNameForm key={client.origin} client={client} onRefresh={onRefresh} onNotice={onNotice} />)}</div></div>}
      <div className="pref-actions">{forgetControl}</div>
    </>;
    if (id === 'connection') return <>
      <p className="pref-status">{service ? 'MCP on this computer' : 'No MCP URL yet'}</p>
      {service && <p className="pref-url">{mcpUrl(service.port)}</p>}
      <p className="pref-note">{service ? 'The URL has no pairing token. Copy connection JSON includes the token. Paste that into a client on this computer, not into a chat or a file you sync. Orbiter does not write a config for ChatGPT, Cursor, Grok, Grok Bot, or Claude Code.' : 'The companion service is not running, so there is no URL yet.'}</p>
      <p className="pref-status">Claude Desktop · {assistant}</p><OtherClients />
      <div className="pref-actions">
        {copyControls}
        {repairControl}
      </div>
      <p className="pref-note">Check and repair reads the Claude Desktop config. It copies that file to a timestamped backup before it changes anything. A file that is not JSON is left unchanged. Restart Claude Desktop after a repair. The pairing token is not written into that config.</p>
    </>;
    if (id === 'ai-models') return <ModelsSection withPickers={false}/>;
    if (id === 'providers') return <>
      <p className="pref-note">Turn a provider on or off. One stays on. One can be the default for a new chat.</p>
      {(LAUNCH_IDS as readonly LaunchId[]).map(appId => {
        const on = settings.apps[appId];
        const name = APP_NAMES[appId];
        const isDefault = settings.defaultApp === appId;
        const chats = items.filter(item => item.type === 'chat' && item.provider === appId).length;
        const detail = !on
          ? 'Off. Saved chats stay findable. New chat and the next import skip it.'
          : isDefault
            ? 'Default for a new chat. Opens the official site.'
            : 'Opens the official site, signed in as you already are.';
        return <div className="setting app-row" key={appId}>
          <span className="app-name"><ProviderMark id={appId} /><span><strong>{name}</strong><small>{chats} {chats === 1 ? 'chat' : 'chats'} · {detail}</small></span></span>
          <span className="app-controls">
            <button type="button" className="text-button" aria-pressed={isDefault} aria-label={isDefault ? `Clear ${name} as the default` : `Set ${name} as the default`} disabled={!ready || !on} onClick={() => onApps(changeApp(settings, appId, 'default'))}>{isDefault ? 'Default' : 'Set default'}</button>
            <button type="button" role="switch" aria-checked={on} aria-label={name} disabled={!ready} className={`toggle ${on ? 'on' : ''}`} onClick={() => onApps(changeApp(settings, appId, 'toggle'))}><span /></button>
          </span>
        </div>;
      })}
    </>;
    if (id === 'sync') return <>
      <input ref={backupInput} hidden type="file" accept="application/json,.json" onChange={event => {
        const file = event.currentTarget.files?.[0];
        event.currentTarget.value = '';
        if (file) onImport(file);
      }} />
      <p className="pref-status" aria-live="polite">{native && indexError && !index ? 'The index could not be read.' : indexLine(counted)}</p>
      {!(native && indexError && !index) && <p className="pref-status">{native && indexError ? `${lastSyncLine(counted.last_import, now)} The latest read failed, so this may be stale.` : lastSyncLine(counted.last_import, now)}</p>}
      <p className="pref-note">Re-sync reads the index on this computer again. A new import from Claude, ChatGPT, Grok, Gemini, or Copilot runs in Orbiter Link. Export writes titles, links, notes, tags, pins and accounts. Message text stays out. Restore reads an Orbiter JSON backup.</p>
      <div className="pref-actions" onKeyDown={event => {
        if (!restoreArmed || event.key !== 'Escape') return;
        event.preventDefault();
        event.stopPropagation();
        chooseRestore('cancel');
      }}>
        <button type="button" className="outline-button" disabled={!enabled('resync') || reading} aria-busy={reading} onClick={() => void resync()}>{reading ? 'Reading…' : 'Re-sync now'}</button>
        <button type="button" className="outline-button" disabled={!enabled('export-markdown')} onClick={() => onExport('markdown')}>Export Markdown</button>
        <button type="button" className="outline-button" disabled={!enabled('export-csv')} onClick={() => onExport('csv')}>Export CSV</button>
        <button type="button" className="outline-button" disabled={!enabled('export-json')} onClick={() => onExport('json')}>Export JSON</button>
        {restoreArmed ? <>
          <button ref={confirmRestoreRef} type="button" className="outline-button" aria-describedby="restore-warning" disabled={!enabled('restore')} onClick={() => chooseRestore('confirm')}>Confirm restore</button>
          <button type="button" className="outline-button" onClick={() => chooseRestore('cancel')}>Cancel</button>
        </> : <button ref={restoreRef} type="button" className="outline-button" disabled={!enabled('restore')} onClick={() => chooseRestore('arm')}>Restore</button>}
      </div>
      {restoreArmed && <p id="restore-warning" className="pref-note" role="status">{RESTORE_WARNING}</p>}
    </>;
    if (id === 'message-text') return <MessageTextSection onOpen={onOpen}/>;
    const docks = !settings.floatingRobot && caps?.docks !== false;
    if (id === 'appearance') return <>
      <label className="choice-row"><span>UI Scale</span><Dropdown aria-label="UI Scale" value={String(zoom)} onChange={e=>setScale(Number(e.target.value))}>
        {[100,115,125].map(n=><option key={n} value={String(n)}>{n}%</option>)}
      </Dropdown></label>
      <div className="settings-note"><ShieldCheck size={20} /><p>Orbiter opens official apps and websites. Sign in there with your existing subscriptions. Your saved links stay on this device.</p></div>
      <label className="choice-row"><span>Docked side</span><Dropdown aria-label="Docked side" value={settings.dockSide} disabled={!enabled('dock-side') || settings.floatingRobot || caps?.docks === false} onChange={event => onDock(event.target.value === 'left' ? 'left' : 'right')}><option value="left">Left edge</option><option value="right">Right edge</option></Dropdown></label>
      {caps?.docks === false && !settings.floatingRobot && <p className="pref-note">On this Wayland desktop Orbiter cannot dock itself to an edge. It can where the desktop has layer shell, as KDE and sway do, with gtk-layer-shell installed and a tray to call Orbiter from.</p>}
      <div className="setting"><span><strong>Edge handle</strong><small>Collapsing Orbiter leaves a thin handle on the edge it docks to. Click it to open Orbiter, drag it up or down, or right-click it to move or hide it.</small></span><button type="button" role="switch" aria-checked={settings.edgeSliver && docks} aria-label="Edge handle" disabled={!enabled('edge-sliver') || !docks} className={`toggle ${settings.edgeSliver && docks ? 'on' : ''}`} onClick={() => onToggle('edgeSliver')}><span /></button></div>
      <div className="setting"><span><strong>Floating robot</strong><small>The earlier look: a small window with the robot and its pill, placed where you drag it. Off docks Orbiter to the side of the screen.{caps?.layered && ' On this desktop the change shows when Orbiter next starts.'}</small></span><button type="button" role="switch" aria-checked={settings.floatingRobot} aria-label="Floating robot" disabled={!enabled('floating-robot')} className={`toggle ${settings.floatingRobot ? 'on' : ''}`} onClick={() => onToggle('floatingRobot')}><span /></button></div>
      <div className="setting"><span><strong>3D robot</strong><small>{settings.floatingRobot ? 'The animated robot. Off leaves a flat mark and never loads the 3D renderer.' : 'Used by the floating robot only.'}</small></span><button type="button" role="switch" aria-checked={settings.floatingRobot && settings.robot} aria-label="3D robot" disabled={!enabled('robot') || !settings.floatingRobot} className={`toggle ${settings.floatingRobot && settings.robot ? 'on' : ''}`} onClick={() => onToggle('robot')}><span /></button></div>
      <div className="shortcut-row"><span>{native ? 'Global shortcut' : 'Search shortcut in this window'}</span><kbd>{native ? (caps?.shortcut === false ? 'Unavailable here' : caps?.shortcut_label || 'Ctrl + Shift + Space') : mac ? '⌘ K' : 'Ctrl + K'}</kbd></div>
      <div className="shortcut-row"><span>{native ? 'Move Orbiter' : 'Move Orbiter in the desktop app'}</span><kbd>{native ? (caps?.move_shortcut === false ? 'Unavailable here' : caps?.move_shortcut_label || (mac ? MOVE_SHORTCUT.mac : MOVE_SHORTCUT.other)) : (mac ? MOVE_SHORTCUT.mac : MOVE_SHORTCUT.other)}</kbd></div>
      {settings.floatingRobot ? <label className="pill-place"><span>Where that shortcut puts it</span><Dropdown aria-label="Where the move shortcut puts Orbiter" value={pillPlace(settings.pillPlace)} disabled={!enabled('pill-place')} onChange={event => onPlace(pillPlace(event.target.value) as PillPlace)}>{PILL_PLACES.map(place => <option key={place.id} value={place.id}>{place.label}</option>)}</Dropdown></label> : <p className="pref-note">That shortcut brings Orbiter to the same side of the screen you are using.</p>}
    </>;
    if (id === 'voice') return <>
      <VoiceSection><ModelPickers/></VoiceSection>
    </>;
    if (id === 'routines') return <RoutinesSection onNotice={onNotice}/>;
    if (id === 'shortcuts') return <>
      <div className="setting"><span><strong>Microphone</strong><small>{settings.microphoneConsent === 'granted' ? 'On. Hold to talk opens the microphone. Esc twice stops listening. A red indicator shows while the mic is open.' : 'Off. Orbiter does not open the microphone until you allow it. Screen capture is not requested.'}</small></span><button type="button" role="switch" aria-checked={settings.microphoneConsent === 'granted'} aria-label="Microphone" disabled={!ready} className={`toggle ${settings.microphoneConsent === 'granted' ? 'on' : ''}`} onClick={() => onMicrophone(settings.microphoneConsent !== 'granted')}><span /></button></div>
      <p className="pref-note">Esc Esc stops listening and dictation. A single Esc still reaches the app you are using. Stop never waits on speech recognition or a model.</p>
      <div className="setting"><span><strong>Push to talk</strong><small>{pttEnabled ? 'On. The chord is reserved while Orbiter is open. Turn this off to release it.' : 'Off. Orbiter does not reserve a global chord until you turn this on.'}</small></span><button type="button" role="switch" aria-checked={pttEnabled} aria-label="Push to talk" disabled={!enabled('push-to-talk')} className={`toggle ${pttEnabled ? 'on' : ''}`} onClick={() => { const next = !pttEnabled; setPttError(''); void invoke<PushToTalkView>('set_push_to_talk_settings', { chord: pttChord, mode: pttMode, enabled: next }).then(view => { setPtt(view); setPttChord(view.chord); setPttMode(view.mode); setPttEnabled(view.enabled === true); onNotice(view.enabled ? 'Push to talk is on.' : 'Push to talk is off.'); }).catch(error => { const message = error instanceof Error ? error.message : String(error); setPttError(message); onNotice(message); }); }}><span /></button></div>
      <label className="choice-row"><span>Push-to-talk chord</span><input aria-label="Push-to-talk chord" value={pttChord} disabled={!enabled('push-to-talk')} onChange={event => setPttChord(event.target.value)} /></label>
      <label className="choice-row"><span>Talk mode</span><Dropdown aria-label="Push-to-talk mode" value={pttMode} disabled={!enabled('push-to-talk')} onChange={event => setPttMode(event.target.value === 'toggle' ? 'toggle' : 'hold')}><option value="hold">Hold to talk, release to send</option><option value="toggle">Press to start, press to stop</option></Dropdown></label>
      <div className="pref-actions"><button type="button" className="outline-button" disabled={!enabled('push-to-talk')} onClick={() => { setPttError(''); void invoke<PushToTalkView>('set_push_to_talk_settings', { chord: pttChord, mode: pttMode, enabled: pttEnabled }).then(view => { setPtt(view); setPttChord(view.chord); setPttMode(view.mode); setPttEnabled(view.enabled === true); onNotice('Push-to-talk settings saved.'); }).catch(error => { const message = error instanceof Error ? error.message : String(error); setPttError(message); onNotice(message); }); }}>Save push to talk</button></div>
      {pttError && <p className="pref-status" role="alert">{pttError}</p>}
      {ptt && !ptt.available && <p className="pref-status">This session gives apps no global key (Wayland does not), so push-to-talk cannot listen for a chord here. Click the microphone to talk. The chord is kept for an X11 session.</p>}
      {ptt?.enabled && ptt.available && !ptt.registered && <p className="pref-status">The push-to-talk chord is saved, but it is not registered.</p>}
      {ptt?.mode === 'hold' && ptt.effective_mode === 'toggle' && <p className="pref-status">This shortcut cannot report release, so hold works as press to start and press to stop.</p>}
      <p className="pref-note" style={{ marginBottom: 'var(--space-4)' }}>The push-to-talk chord cannot be the summon chord, the move chord, or an in-window search chord. Escape is refused because a global Escape would be taken from every other application.</p>
    </>;
    if (id === 'behavior') return <>
      <label className="choice-row"><span>Default browser</span><Dropdown aria-label="Default browser" value={selectedDefaultBrowser(settings.defaultBrowser, browserOptions)} disabled={!enabled('default-browser')} onChange={event => onBrowser(event.target.value)}>{browserOptions.map(option => <option key={option.id || 'system'} value={option.id}>{option.label}</option>)}</Dropdown></label>
      {browserPlan.status && <p className="pref-status" aria-live="polite">{browserPlan.status}</p>}
      <p className="pref-note">Web chats and links open in this browser. System default is the browser this computer already uses. Provider browser is the override: per provider, then this choice, then the system default.</p>
      {providers.map(provider => {
        const map = keptProviderBrowsers(settings.providerBrowsers);
        const stored = Object.prototype.hasOwnProperty.call(map, provider.id) ? map[provider.id] : undefined;
        const options = providerBrowserOptions({ paired: service?.paired ?? [], installed, selected: stored || '' });
        const value = selectedProviderBrowser(stored, options);
        const plan = stored === undefined ? null : resolveDefaultBrowser(stored, { paired: service?.paired ?? [], installed, installedKnown });
        return <div key={provider.id}>
          <label className="choice-row"><span>{provider.name}</span><Dropdown aria-label={`Default browser for ${provider.name}`} value={value} disabled={!enabled('provider-browser')} onChange={event => onProviderBrowser(provider.id, event.target.value)}>{options.map(option => <option key={option.id || 'system'} value={option.id}>{option.label}</option>)}</Dropdown></label>
          {plan?.status && plan.status !== browserPlan.status && <p className="pref-status" aria-live="polite">{plan.status}</p>}
        </div>;
      })}
      <div className="setting"><span><strong>Type into an open chat</strong><small>{settings.insertDraft ? 'On. Orbiter Link types a prompt into the composer and does not press Enter. A draft that is already there is left alone. If the composer cannot be found, Orbiter says so.' : 'Off. A prompt in Find opens the chat and leaves the composer alone. Turn this on to let Orbiter Link type into an open chat. It never sends.'}</small></span><button type="button" role="switch" aria-checked={settings.insertDraft === true} aria-label="Type into an open chat" disabled={!enabled('insert-draft')} className={`toggle ${settings.insertDraft ? 'on' : ''}`} onClick={onInsertDraft}><span /></button></div>
      <p className="muted">{native ? 'Local tools must already be installed and signed in. Orbiter removes API-key variables from terminals it launches.' : 'This preview saves to this browser. The desktop app uses a local SQLite database.'}</p>
    </>;
    return <>
      <p className="pref-status">Orbiter {version}</p>
      <p className="pref-status">Channel: {channelLabel(updateChannel(version))}</p>
      <label className="choice-row"><span>Release channel</span><Dropdown aria-label="Release channel" value={releaseChannel(settings.updateChannel, version)} disabled={!enabled('release-channel')} onChange={event => onReleaseChannel(event.target.value === 'dev' ? 'dev' : 'stable')}><option value="stable">{releaseChannelLabel('stable')}</option><option value="dev">{releaseChannelLabel('dev')}</option></Dropdown></label>
      <p className="pref-note">Stable reads the tagged-release feed. Dev reads the rolling prerelease from every merge to dev. Install and restart updates in place. The NSIS installer is what Windows updates; MSI does not.</p>
      <p className="pref-status">Orbiter Link {BUNDLED_EXTENSION_VERSION} is bundled with this app.</p>
      {checkStatus && <p className="pref-status" aria-live="polite">{checkStatus}</p>}
      <div className="pref-actions">
        <button type="button" className="outline-button" disabled={!enabled('check-updates') || checking || updating} aria-busy={checking} onClick={onCheck}>{checking ? 'Checking…' : checkNote || updateError ? 'Retry' : 'Check now'}</button>
        {availableUpdate && <button type="button" className="outline-button" disabled={updating} onClick={onInstall}>{updating ? 'Installing…' : 'Install and restart'}</button>}
      </div>
      {ABOUT_LINES.map(line => <p className="pref-status" key={line}>{line}</p>)}
      <p className="pref-note">{MODEL_WEIGHTS_NOTE}</p>
      <p className="pref-note">{BUILD_FRESH_NOTE}</p>
      <ul className="pref-note about-credits" aria-label="Third-party attribution">
        {THIRD_PARTY_CREDITS.map(entry => <li key={entry.name}><strong>{entry.name}.</strong> {entry.license}. {entry.detail}.</li>)}
      </ul>
    </>;
  };
  // Any way past setup answers it: a skip, a finish, another page, or closing Settings.
  const dismiss = useRef(()=>{});
  dismiss.current = () => {
    if(!setupDismissed) void dismissSetup().catch(error=>onNotice(`Could not save that setup is done: ${String(error)}`));
  };
  useEffect(()=>{
    if(!native||page!==0) return;
    const hidden=listen('settings-hidden',()=>dismiss.current());
    return ()=>void hidden.then(stop=>stop());
  },[native,page]);
  function open(next:number) {
    if(page===0 && next!==0) dismiss.current();
    setPage(next);
  }
  function go(next:number) {
    if(next>step) dismiss.current();
    setPage(next<4?0:1);
    setStep(next%4);
  }
  return <div className="preferences">
    <nav aria-label="Settings">
      {pages.map(({name},i)=><button key={name} type="button" aria-current={i===page?'page':undefined}
        onClick={()=>open(i)}>{name}{i===0 && (page===0||!setupDismissed) && <small>{step+1} of 4</small>}</button>)}
    </nav>
    <main key={page} tabIndex={0} aria-label={pages[page].name}>
      <h2>{page===0?'Welcome to Orbiter':pages[page].name}</h2>
      {page===0?<Wizard step={step} go={go} pairing={sectionBody('pairing')}/>:
        pages[page].sections.map(id=><section key={id} id={'settings-'+id}>{sectionBody(id)}</section>)}
    </main>
  </div>;
}

function mcpUrl(port: number) {
  return `http://127.0.0.1:${port}/mcp`;
}

function OtherClients() {
  return <ul className="pref-note">{otherClientGuidance().map(entry => <li key={entry.id}><strong>{entry.label}.</strong> {entry.detail}</li>)}</ul>;
}

function BrowserNameForm({ client, onRefresh, onNotice }: {
  client: Paired;
  onRefresh: () => void | Promise<unknown>;
  onNotice: (message: string) => void;
}) {
  const [draft, setDraft] = useState(client.label);
  const [saving, setSaving] = useState(false);
  const previousSaved = useRef(client.label);
  const submitted = useRef<string | null>(null);
  const editedAfterSubmit = useRef(false);
  useEffect(() => {
    setDraft(current => {
      const next = nextBrowserDraft({
        draft: current,
        saved: client.label,
        previousSaved: previousSaved.current,
        submitted: submitted.current,
        editedAfterSubmit: editedAfterSubmit.current,
      });
      if (submitted.current !== null) {
        submitted.current = null;
        editedAfterSubmit.current = false;
      }
      previousSaved.current = client.label;
      return next;
    });
  }, [client.origin, client.label]);
  return <form onSubmit={event => {
    event.preventDefault();
    if (saving) return;
    const problem = browserNameError(draft);
    if (problem) { onNotice(problem); return; }
    const sent = draft;
    submitted.current = sent;
    editedAfterSubmit.current = false;
    setSaving(true);
    void invoke('rename_browser', { origin: client.origin, label: draft.trim() }).then(() => onRefresh()).then(() => {
      onNotice('Browser name saved.');
    }).catch(failure => {
      const message = failure instanceof Error ? failure.message : '';
      if (message.startsWith('Could not refresh the companion service')) return;
      submitted.current = null;
      editedAfterSubmit.current = false;
      onNotice(renameNotice(failure));
    }).finally(() => setSaving(false));
  }}>
    <label>
      <span className="browser-origin" title={client.origin}>{connectedBrowserName(client) ? `${connectedBrowserName(client)} · ` : ''}{shownPairOrigin(client.origin)}</span>
      <input aria-label={`Name for ${client.origin}`} value={draft} onChange={event => { if (submitted.current !== null) editedAfterSubmit.current = true; setDraft(clampBrowserName(event.target.value)); }} required />
    </label>
    <button className="outline-button" type="submit" disabled={saving} aria-busy={saving}>{saving ? 'Saving…' : 'Rename'}</button>
  </form>;
}
