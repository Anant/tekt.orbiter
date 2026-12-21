import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { type DriveEntry, updateLog } from './live-events';

export function DriveLog() {
  const [log, setLog] = useState<DriveEntry[]>([]);
  const entry = log.at(-1);
  const [failed, setFailed] = useState<number | null>(null);
  useEffect(() => {
    const subscription = listen<DriveEntry>('drive:action', ({ payload }) => {
      setLog(previous => updateLog(previous, payload));
    });
    return () => { void subscription.then(remove => remove()); };
  }, []);

  useEffect(() => {
    if (!entry) return;
    if (entry.phase === 'done' || entry.phase === 'stopped') {
      const timer = window.setTimeout(() => setLog([]), 3000);
      return () => window.clearTimeout(timer);
    }
    if (entry.phase !== 'pending' || !entry.countdown_ms) return;
    const { id } = entry;
    const cancelHidden = () => {
      if (document.hidden) void invoke('plugin:drive|drive_cancel', { id }).catch(() => setFailed(id));
    };
    document.addEventListener('visibilitychange', cancelHidden);
    const frame = requestAnimationFrame(() => {
      if (!document.hidden) void invoke('plugin:drive|drive_reply', { id, decision: 'visible' }).catch(() => setFailed(id));
    });
    return () => {
      document.removeEventListener('visibilitychange', cancelHidden);
      cancelAnimationFrame(frame);
    };
  }, [entry]);

  if (!entry) return null;
  const respond = (decision: string) => {
    const { id } = entry;
    const action = decision === 'cancel' ? invoke('plugin:drive|drive_cancel', { id }) : invoke('plugin:drive|drive_reply', { id, decision });
    void action.catch(() => setFailed(id));
  };
  const pending = entry.phase === 'pending';
  const active = pending || entry.phase === 'executing' || entry.phase === 'planning';
  return <section className="voice-consent drive-log" aria-label="Drive action log">
    <h2>Drive · Action log</h2>
    <div role="log">
      <p>{entry.description}</p>
      <strong>{entry.phase}</strong>
    </div>
    {pending && entry.countdown_ms && <div key={entry.id} className="drive-countdown" style={{ animationDuration: entry.countdown_ms + 'ms' }}/>}
    {active && <div className="voice-consent-actions">
      <button type="button" onClick={() => respond('cancel')}>Cancel</button>
      {pending && (entry.countdown_ms
        ? <button type="button" onClick={() => respond('now')}>Now</button>
        : <><button type="button" onClick={() => respond('deny')}>Deny</button>
          <button type="button" onClick={() => respond('approve')}>Approve</button></>)}
    </div>}
    {active && <small>{failed === entry.id && 'Drive could not confirm your choice. '}Esc twice to stop</small>}
    {log.length > 1 && <details><summary>Earlier steps</summary>
      {log.slice(0, -1).reverse().map(row => <p key={row.id}>{row.phase} · {row.description}</p>)}
    </details>}
  </section>;
}
