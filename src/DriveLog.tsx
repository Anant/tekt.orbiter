import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { DriveEntry } from './live-events';

export function DriveLog({ log }: { log: DriveEntry[] }) {
  const entry = log.at(-1);
  const [failed, setFailed] = useState<number | null>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  // Approve on the last step may still have the keyboard.
  useEffect(() => {
    if (entry?.phase === 'pending' && entry.paste) cancel.current?.focus();
  }, [entry]);
  useEffect(() => {
    if (!entry) return;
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
    <div role="log">
      {pending && entry.risk && <p className="drive-risk">{entry.risk}</p>}
      <p>{entry.description}</p>
      <strong>{entry.total ? `Step ${entry.step} of ${entry.total} · ` : entry.step ? `Step ${entry.step} · ` : ''}{entry.phase}</strong>
    </div>
    {pending && entry.countdown_ms && <div key={entry.id} className="drive-countdown" style={{ animationDuration: entry.countdown_ms + 'ms' }}/>}
    {active && <div className={'voice-consent-actions' + (pending && entry.paste ? ' cancel-first' : '')}>
      <button ref={cancel} type="button" onClick={() => respond('cancel')}>Cancel</button>
      {pending && (entry.countdown_ms
        ? <button type="button" onClick={() => respond('now')}>Now</button>
        : <><button type="button" onClick={() => respond('deny')}>Deny</button>
          <button type="button" onClick={() => respond('approve')}>Approve</button></>)}
    </div>}
    {active && <small>{failed === entry.id && 'Drive could not confirm your choice. '}{pending && entry.countdown_ms && 'Runs when the bar ends. Any key, or a click outside Orbiter, stops Drive. '}{entry.escape ? 'Esc twice to stop' : 'Cancel stops Drive. On this computer Esc twice works only while Orbiter has focus.'}</small>}
    {log.length > 1 && <details><summary>Earlier steps</summary>
      {log.slice(0, -1).reverse().map(row => <p key={row.id}>{row.phase} · {row.description}</p>)}
    </details>}
  </section>;
}
