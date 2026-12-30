/** Saved prompts and spoken routines. The desktop keeps them in routines.json; the preview
 *  keeps the same shape in this browser. A prompt is the person's own words, like a note. */

export const PREVIEW_KEY = 'orbiter.routines';
export const MAX_PROMPTS = 50;
export const MAX_ROUTINES = 50;
export const MAX_STEPS = 20;
export const MAX_NAME = 80;
export const MAX_TEXT = 4000;
export const MAX_STEP = 500;

export const emptyBook = () => ({ version: 1, prompts: [], routines: [] });

const keptId = id => {
  const text = String(id || '').trim();
  if (!text || text.length > 80 || !/^[A-Za-z0-9-]+$/.test(text)) {
    throw Error('A saved prompt or routine needs an id of letters, digits or hyphens.');
  }
  return text;
};

const keptName = (name, kind) => {
  const text = String(name || '').trim();
  if (!text) throw Error(`Give this ${kind} a name.`);
  if (text.length > MAX_NAME) throw Error(`A ${kind} name is at most ${MAX_NAME} characters.`);
  if ([...text].some(ch => ch.charCodeAt(0) < 32)) throw Error(`A ${kind} name cannot contain control characters.`);
  return text;
};

const keptText = (text, max, what) => {
  const value = String(text || '').trim();
  if (!value) throw Error(`${what} cannot be empty.`);
  if (value.length > max) throw Error(`${what} is at most ${max} characters.`);
  return value;
};

export function sanitizeBook(raw) {
  const book = raw && typeof raw === 'object' ? raw : {};
  const prompts = Array.isArray(book.prompts) ? book.prompts : [];
  const routines = Array.isArray(book.routines) ? book.routines : [];
  if (prompts.length > MAX_PROMPTS) throw Error(`At most ${MAX_PROMPTS} saved prompts.`);
  if (routines.length > MAX_ROUTINES) throw Error(`At most ${MAX_ROUTINES} routines.`);
  const promptNames = [];
  const nextPrompts = prompts.map(row => {
    const prompt = {
      id: keptId(row?.id),
      name: keptName(row?.name, 'prompt'),
      text: keptText(row?.text, MAX_TEXT, 'A prompt'),
    };
    if (promptNames.some(name => name.toLowerCase() === prompt.name.toLowerCase())) {
      throw Error(`Two prompts are named ${prompt.name}.`);
    }
    promptNames.push(prompt.name);
    return prompt;
  });
  const routineNames = [];
  const nextRoutines = routines.map(row => {
    const name = keptName(row?.name, 'routine');
    const steps = Array.isArray(row?.steps) ? row.steps : [];
    if (!steps.length) throw Error(`Routine ${name} has no steps.`);
    if (steps.length > MAX_STEPS) throw Error(`Routine ${name} has more than ${MAX_STEPS} steps.`);
    if (routineNames.some(seen => seen.toLowerCase() === name.toLowerCase())) {
      throw Error(`Two routines are named ${name}.`);
    }
    routineNames.push(name);
    return {
      id: keptId(row?.id),
      name,
      steps: steps.map(step => keptText(step, MAX_STEP, 'A routine step')),
    };
  });
  return { version: 1, prompts: nextPrompts, routines: nextRoutines };
}

export function findNamed(rows, name, kind) {
  const want = String(name || '').trim();
  if (!want) throw Error(`Say the ${kind} name.`);
  const hits = (rows || []).filter(row => String(row?.name || '').toLowerCase() === want.toLowerCase());
  if (hits.length === 1) return hits[0];
  if (!hits.length) throw Error(`No saved ${kind} named ${want}.`);
  throw Error(`Several saved ${kind}s are named ${want}.`);
}

export const findPrompt = (book, name) => findNamed(book?.prompts, name, 'prompt');
export const findRoutine = (book, name) => findNamed(book?.routines, name, 'routine');

export function fillPrompt(text, item) {
  const fill = {
    title: item?.title || '',
    url: item?.url || '',
    provider: item?.provider || '',
    note: item?.note || '',
  };
  return String(text || '')
    .replaceAll('{title}', fill.title)
    .replaceAll('{url}', fill.url)
    .replaceAll('{provider}', fill.provider)
    .replaceAll('{note}', fill.note);
}

/** `with Summarise risks` names a saved prompt. Anything else is the person's own words. */
export function withPromptName(prompt) {
  const text = String(prompt || '').trim();
  const match = /^with\s+(.+)$/i.exec(text);
  return match ? match[1].trim() : '';
}

export function expandPrompt(prompt, book, item) {
  const named = withPromptName(prompt);
  if (!named) return fillPrompt(prompt, item);
  try {
    return fillPrompt(findPrompt(book, named).text, item);
  } catch {
    return fillPrompt(prompt, item);
  }
}

export function newId(prefix) {
  const rand = Math.random().toString(36).slice(2, 10);
  return `${prefix}-${Date.now().toString(36)}-${rand}`;
}

export function readPreviewBook(storage = globalThis.localStorage) {
  try {
    const raw = storage?.getItem(PREVIEW_KEY);
    return raw ? sanitizeBook(JSON.parse(raw)) : emptyBook();
  } catch (error) {
    throw Error(error instanceof Error ? error.message : String(error));
  }
}

export function writePreviewBook(book, storage = globalThis.localStorage) {
  const next = sanitizeBook(book);
  storage?.setItem(PREVIEW_KEY, JSON.stringify(next, null, 2));
  return next;
}
