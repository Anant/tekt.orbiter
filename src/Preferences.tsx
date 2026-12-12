import { useEffect, useRef, useState } from 'react';
import { ShieldCheck } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { browserNameError, clampBrowserName, nextBrowserDraft, renameNotice } from './browser-name.mjs';
import { ago, controlEnabled, copiedValue, countIndex, groups, indexLine, lastSyncLine, pairingLine, resyncNotice, settingsSection, settingsTabMove, writeClipboard } from './preference-groups.mjs';
import { BUNDLED_EXTENSION_VERSION, channelLabel, updateChannel } from './updates.mjs';
import { changeApp, LAUNCH_IDS } from './providers.mjs';
import { PILL_PLACES, pillPlace } from './placement.mjs';
import ProviderMark from './provider-mark';
import type { Item, LaunchId, PillPlace, Settings } from './types';

type Paired = { origin: string; label: string; paired_at: number; last_seen?: number };
type ServiceInfo = { port: number; pairing_seconds: number; paired: Paired[] } | null;
type Caps = { shortcut_label: string; shortcut: boolean; move_shortcut?: boolean; move_shortcut_label?: string } | null;
const MOVE_SHORTCUT = { mac: 'Cmd + Option + Shift + M', other: 'Ctrl + Alt + Shift + M' };
type IndexStatus = { chats: number; projects: number; last_import: number | null };
const APP_NAMES: Record<LaunchId, string> = { claude: 'Claude', chatgpt: 'ChatGPT', grok: 'Grok', gemini: 'Gemini', copilot: 'Copilot' };

export default function Preferences({
  native, ready, mac, caps, settings, service, pairing, extensionNotice, items, index, indexError,
  version, availableUpdate, updateError, checkNote, checking, checkedAt, updating,
  section = 'connect', onSection, pairFocus = 0,
  onToggle, onApps, onPlace, onExport, onImport, onOpen, onNotice, onPairing, onRefresh, onResync, onCheck, onInstall,
}: {
  section?: string;
  onSection?: (id: string) => void;
  pairFocus?: number;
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
  onToggle: (key: 'robot') => void;
  onPlace: (place: PillPlace) => void;
  onApps: (change: { ok: boolean; reason: string; apps: Settings['apps']; defaultApp: Settings['defaultApp']; grok: boolean }) => void;
  onExport: () => void;
  onImport: () => void;
  onOpen: (url: string) => void;
  onNotice: (message: string) => void;
  onPairing: (seconds: number) => void;
  onRefresh: () => void | Promise<void>;
  onResync: () => Promise<IndexStatus | null>;
  onCheck: () => void;
  onInstall: () => void;
}) {
  const [now, setNow] = useState(() => Date.now());
  const [reading, setReading] = useState(false);
  const open = settingsSection(section);
  const choose = (id: string) => { onSection?.(settingsSection(id)); };
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30000);
    return () => window.clearInterval(timer);
  }, []);
  useEffect(() => {
    if (!pairFocus || open !== 'connect') return;
    const block = document.getElementById('pref-pairing');
    const target = block?.querySelector<HTMLButtonElement>('button:not([disabled])') ?? block;
    block?.scrollIntoView({ block: 'nearest' });
    target?.focus();
  }, [pairFocus, open]);
  const state = { native, ready, service: !!service, paired: !!service?.paired.length };
  const enabled = (id: string) => controlEnabled(id, state);
  const counted = index ?? countIndex(items);
  const title = (id: string) => groups.find(group => group.id === id)?.title ?? id;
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
  return <div className="preferences">
    <div className="pref-tabs" role="tablist" aria-label="Settings" onKeyDown={event => {
      const next = settingsTabMove(open, event.key);
      if (!next) return;
      event.preventDefault();
      choose(next);
      queueMicrotask(() => document.getElementById(`pref-tab-${next}`)?.focus());
    }}>{groups.map(group => <button key={group.id} type="button" role="tab" id={`pref-tab-${group.id}`} aria-selected={open === group.id} aria-controls={`pref-panel-${group.id}`} tabIndex={open === group.id ? 0 : -1} className={open === group.id ? 'selected' : ''} onClick={() => choose(group.id)}>{group.tab}</button>)}</div>
    {open === 'apps' && <section className="preference-group" role="tabpanel" id="pref-panel-apps" aria-labelledby="pref-tab-apps">
      <h3 id="pref-apps">{title('apps')}</h3>
      <p className="pref-note">Turn a provider on or off. One stays on. One can be the default for a new chat.</p>
      {(LAUNCH_IDS as readonly LaunchId[]).map(id => {
        const on = settings.apps[id];
        const name = APP_NAMES[id];
        const isDefault = settings.defaultApp === id;
        const detail = !on
          ? 'Off. Saved chats stay findable. New chat and the next import skip it.'
          : isDefault
            ? 'Default for a new chat. Opens the official site.'
            : 'Opens the official site, signed in as you already are.';
        return <div className="setting app-row" key={id}>
          <span className="app-name"><ProviderMark id={id} /><span><strong>{name}</strong><small>{detail}</small></span></span>
          <span className="app-controls">
            <button type="button" className="text-button" aria-pressed={isDefault} aria-label={isDefault ? `Clear ${name} as the default` : `Set ${name} as the default`} disabled={!ready || !on} onClick={() => onApps(changeApp(settings, id, 'default'))}>{isDefault ? 'Default' : 'Set default'}</button>
            <button type="button" role="switch" aria-checked={on} aria-label={name} disabled={!ready} className={`toggle ${on ? 'on' : ''}`} onClick={() => onApps(changeApp(settings, id, 'toggle'))}><span /></button>
          </span>
        </div>;
      })}
    </section>}
    {open === 'connect' && <section className="preference-group" role="tabpanel" id="pref-panel-connect" aria-labelledby="pref-tab-connect">
      <h3 id="pref-connect">{title('connect')}</h3>
      <p className="pref-status" aria-live={pairing > 0 ? 'off' : 'polite'}>{pairingStatus}</p>
      <div className="pref-actions" id="pref-pairing" tabIndex={-1}>
        <button type="button" className="outline-button" disabled={!enabled('install-link')} onClick={() => service && onOpen(`http://127.0.0.1:${service.port}/`)}>Open steps</button>
        {pairing > 0
          ? <button type="button" className="outline-button" disabled={!enabled('pair')} onClick={() => { void invoke('stop_pairing').then(() => { onPairing(0); void Promise.resolve(onRefresh()).catch(() => {}); }).catch(() => onNotice('Could not close pairing.')); }}>Stop</button>
          : <button type="button" className="outline-button" disabled={!enabled('pair')} onClick={() => { void invoke<number>('start_pairing').then(seconds => { onPairing(seconds); void Promise.resolve(onRefresh()).catch(() => {}); onNotice('Pairing is open for 60 seconds. Open Orbiter Link in your browser and choose Pair with Orbiter.'); }).catch(() => onNotice('Pairing could not be opened.')); }}>Pair a browser</button>}
        <button type="button" className="outline-button" disabled={!enabled('forget-pairing')} onClick={() => { void invoke('unpair_browsers').then(() => { onPairing(0); void Promise.resolve(onRefresh()).catch(() => {}); onNotice('The pairing token was replaced. Browsers have to pair again, and a copied MCP connection has to be copied again.'); }).catch(() => onNotice('Could not forget the paired browsers.')); }}>Forget pairing</button>
      </div>
      <p className="pref-note">Forget pairing takes a new token. Browsers have to pair again, and a copied MCP connection has to be copied again.</p>
      {extensionNotice && <p className="pref-note">Orbiter Link {extensionNotice} is on this release. Load the new zip or xpi. Orbiter does not install it for you.</p>}
      {native && !!service?.paired.length && <div className="setting browser-names"><span><strong>Browser names</strong><small>Rename a browser after it connects. The name is only a label in Orbiter.</small></span><div>{service.paired.map(client => <BrowserNameForm key={client.origin} client={client} onRefresh={onRefresh} onNotice={onNotice} />)}</div></div>}
      <p className="pref-status">{service ? 'MCP on this computer' : 'No MCP URL yet'}</p>
      {service && <p className="pref-url">{mcpUrl(service.port)}</p>}
      <p className="pref-note">{service ? 'The URL has no pairing token. Copy connection JSON includes the token. Paste that into a client on this computer, not into a chat or a file you sync.' : 'The companion service is not running, so there is no URL yet.'}</p>
      <div className="pref-actions">
        <button type="button" className="outline-button" aria-label="Copy MCP URL" disabled={!enabled('copy-url')} onClick={() => void copy('copy-url')}>Copy URL</button>
        <button type="button" className="outline-button" aria-label="Copy connection JSON" disabled={!enabled('copy-connection')} onClick={() => void copy('copy-connection')}>Copy connection JSON</button>
        <button type="button" className="outline-button" disabled={!enabled('connect-claude')} onClick={() => { void invoke<string>('connect_claude_desktop').then(message => onNotice(message)).catch(() => onNotice('Could not connect Claude Desktop.')); }}>Connect with Claude</button>
      </div>
      <p className="pref-note">Connect with Claude adds Orbiter as a local MCP server. The previous config file is copied beside it. Restart Claude Desktop after.</p>
    </section>}
    {open === 'index' && <section className="preference-group" role="tabpanel" id="pref-panel-index" aria-labelledby="pref-tab-index">
      <h3 id="pref-index">{title('index')}</h3>
      <p className="pref-status" aria-live="polite">{native && indexError && !index ? 'The index could not be read.' : indexLine(counted)}</p>
      {!(native && indexError && !index) && <p className="pref-status">{native && indexError ? `${lastSyncLine(counted.last_import, now)} The latest read failed, so this may be stale.` : lastSyncLine(counted.last_import, now)}</p>}
      <p className="pref-note">Re-sync reads the index on this computer again. A new import from Claude, ChatGPT, Grok, Gemini, or Copilot runs in Orbiter Link.</p>
      <div className="pref-actions">
        <button type="button" className="outline-button" disabled={!enabled('resync') || reading} aria-busy={reading} onClick={() => void resync()}>{reading ? 'Reading…' : 'Re-sync now'}</button>
        <button type="button" className="outline-button" onClick={onExport}>Backup</button>
        <button type="button" className="outline-button" disabled={!enabled('restore')} onClick={onImport}>Restore</button>
      </div>
    </section>}
    {open === 'updates' && <section className="preference-group" role="tabpanel" id="pref-panel-updates" aria-labelledby="pref-tab-updates">
      <h3 id="pref-updates">{title('updates')}</h3>
      <p className="pref-status">Orbiter {version}</p>
      <p className="pref-status">Channel: {channelLabel(updateChannel(version))}</p>
      <p className="pref-status">Orbiter Link {BUNDLED_EXTENSION_VERSION} is bundled with this app.</p>
      {checkStatus && <p className="pref-status" aria-live="polite">{checkStatus}</p>}
      <div className="pref-actions">
        <button type="button" className="outline-button" disabled={!enabled('check-updates') || checking || updating} aria-busy={checking} onClick={onCheck}>{checking ? 'Checking…' : 'Check now'}</button>
        {availableUpdate && <button type="button" className="outline-button" disabled={updating} onClick={onInstall}>{updating ? 'Installing…' : 'Install and restart'}</button>}
      </div>
    </section>}
    {open === 'about' && <section className="preference-group" role="tabpanel" id="pref-panel-about" aria-labelledby="pref-tab-about">
      <h3 id="pref-about">{title('about')}</h3>
      <div className="settings-note"><ShieldCheck size={20} /><p>Orbiter opens official apps and websites. Sign in there with your existing subscriptions. Your saved links stay on this device.</p></div>
      <div className="shortcut-row"><span>{native ? 'Global shortcut' : 'Search shortcut in this window'}</span><kbd>{native ? (caps?.shortcut === false ? 'Unavailable here' : caps?.shortcut_label || 'Ctrl + Shift + Space') : mac ? '⌘ K' : 'Ctrl + K'}</kbd></div>
      <div className="shortcut-row"><span>{native ? 'Move the pill' : 'Move the pill in the desktop app'}</span><kbd>{native ? (caps?.move_shortcut === false ? 'Unavailable here' : caps?.move_shortcut_label || (mac ? MOVE_SHORTCUT.mac : MOVE_SHORTCUT.other)) : (mac ? MOVE_SHORTCUT.mac : MOVE_SHORTCUT.other)}</kbd></div>
      <label className="pill-place"><span>Where that shortcut puts it</span><select aria-label="Where the move shortcut puts the pill" value={pillPlace(settings.pillPlace)} disabled={!enabled('pill-place')} onChange={event => onPlace(pillPlace(event.target.value) as PillPlace)}>{PILL_PLACES.map(place => <option key={place.id} value={place.id}>{place.label}</option>)}</select></label>
      <div className="setting"><span><strong>3D robot</strong><small>The animated robot. Off leaves a flat mark and never loads the 3D renderer.</small></span><button type="button" role="switch" aria-checked={settings.robot} aria-label="3D robot" disabled={!enabled('robot')} className={`toggle ${settings.robot ? 'on' : ''}`} onClick={() => onToggle('robot')}><span /></button></div>
      <p className="muted">{native ? 'Local tools must already be installed and signed in. Orbiter removes API-key variables from terminals it launches.' : 'This preview saves to this browser. The desktop app uses a local SQLite database.'}</p>
    </section>}
  </div>;
}

function mcpUrl(port: number) {
  return `http://127.0.0.1:${port}/mcp`;
}

function BrowserNameForm({ client, onRefresh, onNotice }: {
  client: Paired;
  onRefresh: () => void | Promise<void>;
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
      <span className="browser-origin" title={client.origin}>{client.origin}</span>
      <input aria-label={`Name for ${client.origin}`} value={draft} onChange={event => { if (submitted.current !== null) editedAfterSubmit.current = true; setDraft(clampBrowserName(event.target.value)); }} required />
    </label>
    <button className="outline-button" type="submit" disabled={saving} aria-busy={saving}>{saving ? 'Saving…' : 'Rename'}</button>
  </form>;
}
