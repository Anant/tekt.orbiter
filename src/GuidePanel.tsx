import { useEffect, useRef, useState } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export type GuideLook = { id: number; app: string; disclosure: string };
export type GuideReply = { id: number; text: string[]; cues: string[]; notes: string[]; escape: boolean };
type Phase = 'ask' | 'looking' | 'approve' | 'working' | 'answer';
export type GuideView = {
  phase: Phase;
  text: string;
  look: GuideLook | null;
  reply: GuideReply | null;
  /** The step the pointer is on. */
  step: number;
  /** Why the pointer is no longer up. Empty while it is. */
  lowered: string;
  error: string;
};
export const GUIDE_IDLE: GuideView = { phase: 'ask', text: '', look: null, reply: null, step: 0, lowered: '', error: '' };

export function GuidePanel({ view, change, ask, approve, cancel, show, hide }: {
  view: GuideView;
  change: (text: string) => void;
  ask: () => void;
  approve: () => void;
  cancel: () => void;
  show: (step: number) => void;
  hide: () => void;
}) {
  const { phase, text, look, reply, step, lowered, error } = view;
  const up = !!reply?.cues.length && !lowered;
  return <div className="guide">
    {phase === 'approve' && look && <section className="guide-approve" aria-label="Approve one picture">
      <p><b>Let Guide look at {look.app}?</b></p>
      <p>{look.disclosure}</p>
      <div className="guide-actions">
        <button type="button" className="outline-button" onClick={cancel}>Cancel</button>
        <button type="button" className="primary-button" onClick={approve}>Take one picture</button>
      </div>
    </section>}
    {phase === 'working' && <>
      <p role="status">Looking at {look?.app}…</p>
      <button type="button" className="outline-button danger drive-stop" onClick={cancel}>Stop Guide</button>
    </>}
    {phase === 'answer' && reply && <section className="guide-answer" aria-label="Guide's answer">
      <div role="status">{reply.text.map((line, i) => <p key={i}>{line}</p>)}</div>
      {reply.cues.length > 0 && <ol>{reply.cues.map((cue, i) => <li key={i}>
        <button type="button" disabled={!up} aria-current={up && i === step ? 'step' : undefined} onClick={() => show(i)}>{cue}</button>
      </li>)}</ol>}
      {up && <div className="guide-actions">
        <button type="button" className="outline-button" onClick={hide}>Hide pointer</button>
        {step + 1 < reply.cues.length && <button type="button" className="primary-button" onClick={() => show(step + 1)}>Next step</button>}
      </div>}
      {up && <small>{reply.escape ? 'Esc twice hides the pointer.' : 'Stop hides the pointer. On this computer Esc twice works only while Orbiter has focus.'}</small>}
      {lowered && <p role="status">{lowered}</p>}
      {reply.notes.map((note, i) => <p key={i} className="guide-note">{note}</p>)}
    </section>}
    {error && <p className="drive-report" role="alert">{error}</p>}
    {(phase === 'ask' || phase === 'looking' || phase === 'answer') && <form className="drive-start" onSubmit={event => { event.preventDefault(); ask(); }}>
      <label htmlFor="guide-request">What do you need help with?</label>
      <textarea id="guide-request" rows={2} maxLength={500} value={text} placeholder="Where do I turn on dark mode?"
        onChange={event => change(event.target.value)}
        onKeyDown={event => { if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); ask(); } }}/>
      <button type="submit" className="primary-button" disabled={!text.trim() || phase === 'looking'}>Ask Guide</button>
      <small>Guide looks at the window behind Orbiter once, after you approve. It points and explains. It never clicks, types or opens anything.</small>
    </form>}
  </div>;
}

export function useGuide() {
  const [view, setView] = useState<GuideView>(GUIDE_IDLE);
  // Native events close this panel from a callback kept since the first render, so whether there is
  // anything to take down cannot be read from that render.
  const phase = useRef<Phase>('ask');
  // Bumped whenever the panel moves on, so an answer to the previous question is dropped.
  const turn = useRef(0);
  // The pointer can come down before the answer it belongs to has reached this window.
  const fallen = useRef({ id: -1, why: '' });
  const update = (change: Partial<GuideView>) => {
    phase.current = change.phase ?? phase.current;
    setView(current => ({ ...current, ...change }));
  };
  const restart = (change: Partial<GuideView>) => update({ ...GUIDE_IDLE, ...change });
  useEffect(() => {
    if (!isTauri()) return;
    const lowered = listen<{ id: number; why: string }>('guide:pointer', ({ payload }) => {
      fallen.current = payload;
      setView(current => current.reply?.id === payload.id ? { ...current, lowered: payload.why } : current);
    });
    return () => { void lowered.then(remove => remove()); };
  }, []);

  const lower = () => { if (isTauri()) void invoke('guide_hide').catch(reason => update({ error: String(reason) })); };
  const reset = (text = '') => {
    turn.current++;
    if (phase.current !== 'ask') lower();
    restart({ text });
  };
  const ask = () => {
    const request = view.text.trim();
    if (!isTauri() || !request || view.phase === 'looking') return;
    const mine = ++turn.current;
    restart({ text: view.text, phase: 'looking' });
    void invoke<GuideLook>('guide_look', { request }).then(
      look => { if (mine === turn.current) update({ phase: 'approve', look }); },
      reason => { if (mine === turn.current) update({ phase: 'ask', error: String(reason) }); });
  };
  const approve = () => {
    if (view.phase !== 'approve' || !view.look) return;
    const mine = ++turn.current;
    update({ phase: 'working', error: '' });
    void invoke<GuideReply>('guide_start', { id: view.look.id }).then(
      reply => {
        if (mine !== turn.current) return;
        update({ phase: 'answer', reply, step: 0, lowered: fallen.current.id === reply.id ? fallen.current.why : '' });
      },
      reason => { if (mine === turn.current) update({ phase: 'ask', look: null, error: String(reason) }); });
  };
  const show = (step: number) => {
    const { reply } = view;
    if (!reply) return;
    void invoke('guide_show', { id: reply.id, cue: step }).then(
      () => setView(current => current.reply?.id === reply.id ? { ...current, step, error: '' } : current),
      reason => setView(current => current.reply?.id === reply.id && !current.lowered ? { ...current, error: String(reason) } : current));
  };
  const cancel = () => {
    // A running turn answers for itself, so its last word is not lost.
    if (view.phase === 'working') lower();
    else reset(view.text);
  };
  const panel = isTauri()
    ? <GuidePanel view={view} change={text => update({ text })} ask={ask} approve={approve} cancel={cancel} show={show} hide={lower}/>
    : <p>Guide runs in the desktop app.</p>;
  return { panel, reset, busy: view.phase === 'working' };
}
