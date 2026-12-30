import { useEffect, useState, type FormEvent } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { emptyBook, findRoutine, newId, readPreviewBook, sanitizeBook, writePreviewBook } from '../routines.mjs';
import './routines.css';

type Prompt = { id: string; name: string; text: string };
type Routine = { id: string; name: string; steps: string[] };
type Book = { version: number; prompts: Prompt[]; routines: Routine[] };

const reason = (error: unknown) => error instanceof Error ? error.message : String(error);

async function loadBook(): Promise<Book> {
  const raw = isTauri() ? await invoke<Book>('routines_load') : readPreviewBook();
  return sanitizeBook(raw && typeof raw === 'object' ? raw : emptyBook()) as Book;
}

async function saveBook(book: Book): Promise<Book> {
  const next = sanitizeBook(book) as Book;
  if (isTauri()) return invoke<Book>('routines_save', { book: next });
  return writePreviewBook(next) as Book;
}

export default function RoutinesSection({ onNotice }: { onNotice: (message: string) => void }) {
  const [book, setBook] = useState<Book>(emptyBook() as Book);
  const [path, setPath] = useState('');
  const [problem, setProblem] = useState('');
  const [promptName, setPromptName] = useState('');
  const [promptText, setPromptText] = useState('');
  const [editingPrompt, setEditingPrompt] = useState('');
  const [routineName, setRoutineName] = useState('');
  const [routineSteps, setRoutineSteps] = useState('');
  const [editingRoutine, setEditingRoutine] = useState('');
  const [ready, setReady] = useState(false);
  const native = isTauri();

  useEffect(() => {
    let live = true;
    loadBook().then(next => { if (live) { setBook(next); setProblem(''); setReady(true); } }, error => { if (live) { setProblem(reason(error)); setReady(false); } });
    if (native) void invoke<string>('routines_path').then(next => { if (live) setPath(next); }).catch(() => {});
    return () => { live = false; };
  }, [native]);

  async function write(next: Book, said: string) {
    if (!ready) return;
    setProblem('');
    try {
      setBook(await saveBook(next));
      onNotice(said);
    } catch (error) {
      setProblem(reason(error));
    }
  }

  function editPrompt(prompt: Prompt) {
    setEditingPrompt(prompt.id);
    setPromptName(prompt.name);
    setPromptText(prompt.text);
  }

  function editRoutine(routine: Routine) {
    setEditingRoutine(routine.id);
    setRoutineName(routine.name);
    setRoutineSteps(routine.steps.join('\n'));
  }

  async function keepPrompt(event: FormEvent) {
    event.preventDefault();
    const row = { id: editingPrompt || newId('p'), name: promptName, text: promptText };
    const prompts = editingPrompt
      ? book.prompts.map(prompt => prompt.id === editingPrompt ? row : prompt)
      : [...book.prompts, row];
    await write({ ...book, prompts }, editingPrompt ? 'Prompt saved.' : 'Prompt added.');
    setEditingPrompt('');
    setPromptName('');
    setPromptText('');
  }

  async function keepRoutine(event: FormEvent) {
    event.preventDefault();
    const steps = routineSteps.split('\n').map(step => step.trim()).filter(Boolean);
    const row = { id: editingRoutine || newId('r'), name: routineName, steps };
    const routines = editingRoutine
      ? book.routines.map(routine => routine.id === editingRoutine ? row : routine)
      : [...book.routines, row];
    await write({ ...book, routines }, editingRoutine ? 'Routine saved.' : 'Routine added.');
    setEditingRoutine('');
    setRoutineName('');
    setRoutineSteps('');
  }

  async function runRoutine(name: string) {
    setProblem('');
    try {
      findRoutine(book, name);
      if (!native) {
        setProblem('A spoken routine runs in the desktop app.');
        return;
      }
      const report = await invoke<string>('routines_run', { name });
      onNotice(report);
    } catch (error) {
      setProblem(reason(error));
    }
  }

  return <>
    <h3>Saved prompts and routines</h3>
    <p className="pref-note">Your own words, kept on this computer. A prompt can use {'{title}'}, {'{url}'}, {'{provider}'} and {'{note}'}. Prime with… fills the composer and never sends. Say run and the routine name, or press Run. Each step goes through the same gates as if you had said it. Stop ends the rest.</p>
    <p className="pref-note">{path ? `Readable file: ${path}` : native ? 'The file sits beside the index, as routines.json.' : 'This preview keeps the same file in this browser.'}</p>
    {problem && <p className="pref-note" role="alert">{problem}</p>}

    <h3>Prompts</h3>
    {book.prompts.length === 0 && <p className="pref-note">No saved prompts yet.</p>}
    <ul className="routines-list">
      {book.prompts.map(prompt => <li key={prompt.id}>
        <span><strong>{prompt.name}</strong><small>{prompt.text}</small></span>
        <span className="pref-actions">
          <button type="button" className="text-button" disabled={!ready} onClick={() => editPrompt(prompt)}>Edit</button>
          <button type="button" className="text-button" disabled={!ready} onClick={() => void write({ ...book, prompts: book.prompts.filter(row => row.id !== prompt.id) }, 'Prompt deleted.')}>Delete</button>
        </span>
      </li>)}
    </ul>
    <form className="routines-form" onSubmit={event => void keepPrompt(event)}>
      <label>Name<input aria-label="Prompt name" maxLength={80} value={promptName} onChange={event => setPromptName(event.target.value)} /></label>
      <label>Text<textarea aria-label="Prompt text" maxLength={4000} rows={3} value={promptText} onChange={event => setPromptText(event.target.value)} /></label>
      <div className="pref-actions">
        <button className="outline-button" type="submit" disabled={!ready}>{editingPrompt ? 'Save prompt' : 'Add prompt'}</button>
        {editingPrompt && <button type="button" className="text-button" onClick={() => { setEditingPrompt(''); setPromptName(''); setPromptText(''); }}>Cancel</button>}
      </div>
    </form>

    <h3>Routines</h3>
    {book.routines.length === 0 && <p className="pref-note">No routines yet. One step per line, in the same words you would say.</p>}
    <ul className="routines-list">
      {book.routines.map(routine => <li key={routine.id}>
        <span><strong>{routine.name}</strong><small>{routine.steps.join(' · ')}</small></span>
        <span className="pref-actions">
          <button type="button" className="text-button" disabled={!ready} onClick={() => void runRoutine(routine.name)}>Run</button>
          <button type="button" className="text-button" disabled={!ready} onClick={() => editRoutine(routine)}>Edit</button>
          <button type="button" className="text-button" disabled={!ready} onClick={() => void write({ ...book, routines: book.routines.filter(row => row.id !== routine.id) }, 'Routine deleted.')}>Delete</button>
        </span>
      </li>)}
    </ul>
    <form className="routines-form" onSubmit={event => void keepRoutine(event)}>
      <label>Name<input aria-label="Routine name" maxLength={80} value={routineName} onChange={event => setRoutineName(event.target.value)} /></label>
      <label>Steps<textarea aria-label="Routine steps" rows={4} value={routineSteps} placeholder={'open my GTM chat\nask my GTM chat with Summarise risks'} onChange={event => setRoutineSteps(event.target.value)} /></label>
      <div className="pref-actions">
        <button className="outline-button" type="submit" disabled={!ready}>{editingRoutine ? 'Save routine' : 'Add routine'}</button>
        {editingRoutine && <button type="button" className="text-button" onClick={() => { setEditingRoutine(''); setRoutineName(''); setRoutineSteps(''); }}>Cancel</button>}
      </div>
    </form>
  </>;
}
