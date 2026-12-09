import { useEffect, useRef, useState } from 'react';
import { Download, ShieldCheck, Trash2, Upload } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { browserNameError, clampBrowserName, nextBrowserDraft, renameNotice } from './browser-name.mjs';
import { controlEnabled, copiedValue, groups, writeClipboard } from './preference-groups.mjs';
import { changeApp } from './providers.mjs';
import ProviderMark from './provider-mark';
import type { Settings } from './types';

type Paired = { origin: string; label: string; paired_at: number };
type ServiceInfo = { port: number; pairing_seconds: number; paired: Paired[] } | null;
type Caps = { shortcut_label: string; shortcut: boolean } | null;

export default function Preferences({
  native, ready, mac, caps, settings, service, pairing, extensionNotice,
  onToggle, onApps, onExport, onImport, onOpen, onNotice, onPairing, onRefresh,
}: {
  native: boolean;
  ready: boolean;
  mac: boolean;
  caps: Caps;
  settings: Settings;
  service: ServiceInfo;
  pairing: number;
  extensionNotice: string;
  onToggle: (key: 'robot') => void;
  onApps: (change: { ok: boolean; reason: string; apps: Settings['apps']; defaultApp: Settings['defaultApp']; grok: boolean }) => void;
  onExport: () => void;
  onImport: () => void;
  onOpen: (url: string) => void;
  onNotice: (message: string) => void;
  onPairing: (seconds: number) => void;
  onRefresh: () => void | Promise<void>;
}) {
  const state = { native, ready, service: !!service, paired: !!service?.paired.length };
  const enabled = (id: string) => controlEnabled(id, state);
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
  const detail = (id: string) => {
    if (id === 'install-link') return service ? 'How to load the extension in this browser, and where the zip is. Orbiter does not install it for you.' : 'The companion service is not running, so the steps page is unavailable.';
    if (id === 'pair') {
      if (!service) return 'The companion service is not running, so saving from a browser is unavailable.';
      if (pairing > 0) return `Pairing is open for ${pairing}s. Open Orbiter Link in your browser and choose Pair with Orbiter.`;
      if (service.paired.length) return `Paired: ${service.paired.map(client => client.label).join(', ')}. Chats you save in a browser appear here.`;
      return 'Pair a browser once, then chats you save there appear here.';
    }
    if (id === 'forget-pairing') return 'Orbiter takes a new token. Browsers have to pair again, and a copied MCP connection has to be copied again.';
    if (id === 'connect-claude') return 'Adds Orbiter as a local MCP server. The previous config file is copied beside it. Restart Claude Desktop after.';
    if (id === 'copy-connection') return 'Streamable HTTP for a local client. It contains the pairing token, so paste it into a client on this computer, not into a chat or a file you sync.';
    if (id === 'copy-url') return service ? `${mcpUrl(service.port)} No pairing token. Paste it into the client’s URL field.` : 'The companion service is not running, so there is no URL yet.';
    if (id === 'backup') return 'Export your saved links and projects.';
    if (id === 'sync') return 'Coming soon.';
    if (id === 'restore') return 'Merge an Orbiter backup.';
    return '';
  };
  const action = (id: string) => {
    if (id === 'install-link') return <button type="button" className="outline-button" disabled={!enabled(id)} onClick={() => service && onOpen(`http://127.0.0.1:${service.port}/`)}>Open steps</button>;
    if (id === 'pair' && pairing > 0) return <button type="button" className="outline-button" disabled={!enabled(id)} onClick={() => { void invoke('stop_pairing').then(() => { onPairing(0); void Promise.resolve(onRefresh()).catch(() => {}); }).catch(() => onNotice('Could not close pairing.')); }}>Stop</button>;
    if (id === 'pair') return <button type="button" className="outline-button" disabled={!enabled(id)} onClick={() => { void invoke<number>('start_pairing').then(seconds => { onPairing(seconds); void Promise.resolve(onRefresh()).catch(() => {}); onNotice('Pairing is open for 60 seconds. Open Orbiter Link in your browser and choose Pair with Orbiter.'); }).catch(() => onNotice('Pairing could not be opened.')); }}>Pair a browser</button>;
    if (id === 'forget-pairing') return <button type="button" className="icon-button" aria-label="Forget pairing" disabled={!enabled(id)} onClick={() => { void invoke('unpair_browsers').then(() => { onPairing(0); void Promise.resolve(onRefresh()).catch(() => {}); onNotice('The pairing token was replaced. Browsers have to pair again, and a copied MCP connection has to be copied again.'); }).catch(() => onNotice('Could not forget the paired browsers.')); }}><Trash2 size={18} /></button>;
    if (id === 'connect-claude') return <button type="button" className="outline-button" disabled={!enabled(id)} onClick={() => { void invoke<string>('connect_claude_desktop').then(message => onNotice(message)).catch(() => onNotice('Could not connect Claude Desktop.')); }}>Connect</button>;
    if (id === 'copy-connection') return <button type="button" className="outline-button" aria-label="Copy connection JSON" disabled={!enabled(id)} onClick={() => void copy(id)}>Copy</button>;
    if (id === 'copy-url') return <button type="button" className="outline-button" aria-label="Copy MCP URL" disabled={!enabled(id)} onClick={() => void copy(id)}>Copy</button>;
    if (id === 'backup') return <button type="button" className="icon-button" aria-label="Backup" onClick={onExport}><Download size={18} /></button>;
    if (id === 'restore') return <button type="button" className="icon-button" aria-label="Restore" disabled={!enabled(id)} onClick={onImport}><Upload size={18} /></button>;
    // Sync is visible and has no handler. `disabled` is what keeps it from being activated.
    if (id === 'sync') return <button type="button" className="outline-button" disabled aria-disabled="true">Coming soon</button>;
    return null;
  };
  return <div className="preferences">
    <div className="setting"><span><strong>Apps</strong><small>Turn a provider on or off. One stays on. One can be the default for a new chat.</small></span></div>
    {(['claude', 'chatgpt', 'grok'] as const).map(id => {
      const on = settings.apps[id];
      const name = id === 'chatgpt' ? 'ChatGPT' : id === 'grok' ? 'Grok' : 'Claude';
      const isDefault = settings.defaultApp === id;
      return <div className="setting app-row" key={id}>
        <span className="app-name"><ProviderMark id={id} /><span><strong>{name}</strong><small>{isDefault ? 'Default for a new chat. Opens the official site.' : 'Opens the official site, signed in as you already are.'}</small></span></span>
        <span className="app-controls">
          <button type="button" className="text-button" aria-pressed={isDefault} aria-label={isDefault ? `Clear ${name} as the default` : `Set ${name} as the default`} disabled={!ready || !on} onClick={() => onApps(changeApp(settings, id, 'default'))}>{isDefault ? 'Default' : 'Set default'}</button>
          <button type="button" role="switch" aria-checked={on} aria-label={name} disabled={!ready} className={`toggle ${on ? 'on' : ''}`} onClick={() => onApps(changeApp(settings, id, 'toggle'))}><span /></button>
        </span>
      </div>;
    })}
    <div className="setting app-row"><span className="app-name"><ProviderMark id="grok-bot" /><span><strong>Grok Bot</strong><small>Workspaces import as projects. The list does not say which are bots, so Grok Bot stays off.</small></span></span></div>
    <div className="setting"><span><strong>3D robot</strong><small>The animated robot. Off leaves a flat mark and never loads the 3D renderer.</small></span><button type="button" role="switch" aria-checked={settings.robot} aria-label="3D robot" disabled={!ready} className={`toggle ${settings.robot ? 'on' : ''}`} onClick={() => onToggle('robot')}><span /></button></div>
    {groups.map(group => <section className="preference-group" key={group.id} aria-labelledby={`pref-${group.id}`}>
      <h3 id={`pref-${group.id}`}>{group.title}</h3>
      {group.controls.map(control => <div className="setting" key={control.id}><span><strong>{control.label}</strong><small>{detail(control.id)}</small></span>{action(control.id)}</div>)}
      {group.id === 'connect-link' && extensionNotice && <div className="setting"><span><strong>Orbiter Link {extensionNotice}</strong><small>A newer extension is on this release. Load the new zip or xpi. Orbiter does not install it for you.</small></span></div>}
      {group.id === 'connect-link' && native && !!service?.paired.length && <div className="setting browser-names"><span><strong>Browser names</strong><small>Rename a browser after it connects. The name is only a label in Orbiter.</small></span><div>{service.paired.map(client => <BrowserNameForm key={client.origin} client={client} onRefresh={onRefresh} onNotice={onNotice} />)}</div></div>}
    </section>)}
    <div className="settings-note"><ShieldCheck size={20} /><p>Orbiter opens official apps and websites. Sign in there with your existing subscriptions. Your saved links stay on this device.</p></div>
    <div className="shortcut-row"><span>{native ? 'Global shortcut' : 'Search shortcut in this window'}</span><kbd>{native ? (caps?.shortcut === false ? 'Unavailable here' : caps?.shortcut_label || 'Ctrl + Shift + Space') : mac ? '⌘ K' : 'Ctrl + K'}</kbd></div>
    <p className="muted">{native ? 'Local tools must already be installed and signed in. Orbiter removes API-key variables from terminals it launches.' : 'This preview saves to this browser. The desktop app uses a local SQLite database.'}</p>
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
