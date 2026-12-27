import { useEffect, useState, type FormEvent } from 'react';
import { matchedLine, messageTextLine, nextStep, offWarning, providerName } from '../message-text.mjs';
import ProviderMark from '../provider-mark';
import { messageTextStatus, recall, setMessageText, type ProviderText, type Recall, type RecallSource } from '../storage';
import './message-text.css';

const reason = (error: unknown) => error instanceof Error ? error.message : String(error);

type Open = (url: string, provider: string) => void;

export function ProviderControl({ row, busy, onAsk, onChange }: {
  row: ProviderText; busy: boolean; onAsk: () => void; onChange: (on: boolean) => void;
}) {
  const name = providerName(row.provider);
  const step = nextStep(row);
  if (step.kind === 'retry') return <button type="button" className="outline-button" disabled={busy} aria-label={`Retry deleting ${name} message text`} onClick={() => onChange(step.on)}>Retry deletion</button>;
  return <button type="button" role="switch" aria-checked={row.on} aria-label={`Message text for ${name}`} disabled={busy} className={`toggle ${row.on ? 'on' : ''}`}
    onClick={() => step.kind === 'confirm' ? onAsk() : onChange(step.on)}><span /></button>;
}

/** The provider goes with the link, so the chat opens in the browser chosen for that provider. */
export function SourceLink({ item, onOpen }: { item: RecallSource['item']; onOpen: Open }) {
  return <button type="button" className="text-button" onClick={() => onOpen(item.url, item.provider)}>{item.title}</button>;
}

export default function MessageTextSection({ onOpen }: { onOpen: Open }) {
  const [rows, setRows] = useState<ProviderText[]>([]);
  const [problem, setProblem] = useState('');
  const [busy, setBusy] = useState('');
  const [asking, setAsking] = useState('');
  const [query, setQuery] = useState('');
  const [answer, setAnswer] = useState<Recall | null>(null);
  const [recallProblem, setRecallProblem] = useState('');

  useEffect(() => {
    let live = true;
    messageTextStatus().then(next => { if (live) setRows(next); }, error => { if (live) setProblem(reason(error)); });
    return () => { live = false; };
  }, []);

  async function change(provider: string, on: boolean) {
    setAsking('');
    setProblem('');
    setBusy(provider);
    // An answer on screen can quote text this change deletes.
    setAnswer(null);
    try {
      setRows(await setMessageText(provider, on));
    } catch (error) {
      setProblem(reason(error));
      // Off can be recorded even when clearing the last copies failed, so read what is true.
      try { setRows(await messageTextStatus()); } catch { /* The reason above already says it. */ }
    } finally {
      setBusy('');
    }
  }

  async function ask(event: FormEvent) {
    event.preventDefault();
    setRecallProblem('');
    try {
      setAnswer(await recall(query));
    } catch (error) {
      setAnswer(null);
      setRecallProblem(reason(error));
    }
  }

  return <>
    <h3>Message text</h3>
    <p className="pref-note">Off for every provider until you turn it on here. Orbiter then may keep the text of your requests and the replies, so Recall can search inside chats and not only their titles.</p>
    <p className="pref-note">The text stays on this computer, in Orbiter's own database, which is not encrypted. It is left out of backups, and the MCP tools connected agents use never return it. Orbiter Link does not send message text yet, so turning this on stores nothing until something does.</p>
    {problem && <p className="pref-note" role="alert">{problem}</p>}
    {rows.map(row => {
      const name = providerName(row.provider);
      return <div className="setting app-row" key={row.provider}>
        <span className="app-name"><ProviderMark id={row.provider} /><span><strong>{name}</strong><small>{messageTextLine(row)}</small></span></span>
        <ProviderControl row={row} busy={!!busy} onAsk={() => setAsking(row.provider)} onChange={on => void change(row.provider, on)} />
        {asking === row.provider && <div className="message-text-confirm" onKeyDown={event => {
          if (event.key !== 'Escape') return;
          event.preventDefault();
          event.stopPropagation();
          setAsking('');
        }}>
          <p id="message-text-warning" className="pref-note" role="status">{offWarning(row)}</p>
          <div className="pref-actions">
            <button autoFocus type="button" className="outline-button" aria-describedby="message-text-warning" onClick={() => void change(row.provider, false)}>Turn off and delete</button>
            <button type="button" className="outline-button" onClick={() => setAsking('')}>Keep it on</button>
          </div>
        </div>}
      </div>;
    })}
    {rows.length > 0 && <><h3>Recall</h3>
    <form onSubmit={event => void ask(event)}>
      <input type="text" required aria-label="What to recall" placeholder="What did I decide about pricing?" autoComplete="off" value={query} onChange={event => setQuery(event.target.value)} />
      <button className="outline-button">Recall</button>
    </form></>}
    {recallProblem && <p className="pref-note" role="alert">{recallProblem}</p>}
    {answer && <div className="recall-answer" role="status">
      <p className="pref-status">{answer.sources.length ? `From ${answer.sources.length} saved ${answer.sources.length === 1 ? 'chat' : 'chats'}` : `No saved chat matches ${answer.terms.join(' ')}.`}</p>
      <p className="pref-note">{answer.note}</p>
      <ul>{answer.sources.map(source => <li key={source.item.id}>
        <SourceLink item={source.item} onOpen={onOpen} />
        <small>{providerName(source.item.provider)} · {matchedLine(source)}</small>
        {source.snippets.map((snippet, at) => <blockquote key={at}><strong>{snippet.role === 'user' ? 'You' : providerName(source.item.provider)}:</strong> {snippet.text}</blockquote>)}
      </li>)}</ul>
    </div>}
  </>;
}
