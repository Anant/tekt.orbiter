// Prime a composer. Never submit.
//
// A new chat can take the prompt in the link only where that has been seen to fill the
// composer and wait. Grok's ?q= sends, so it is refused. Gemini and Copilot ignore a prompt
// in the link. An existing chat is typed by Orbiter Link, and only when the setting is on.
// One selector per provider: a miss is a report. A second selector would be a guess, and
// the send control is the thing we must not hit.

export const PROMPT_LIMIT = 4000;

export const COMPOSERS = {
  claude: 'fieldset div.ProseMirror[contenteditable="true"]',
  chatgpt: '#prompt-textarea',
  // TipTap on grok.com. A bare textarea would also match things that are not the composer.
  grok: 'div.tiptap.ProseMirror[contenteditable="true"]',
  gemini: 'rich-textarea .ql-editor[contenteditable="true"]',
};

const NAMES = {
  claude: 'Claude',
  chatgpt: 'ChatGPT',
  grok: 'Grok',
  gemini: 'Gemini',
  copilot: 'Copilot',
  codex: 'Codex',
  'claude-code': 'Claude Code',
};

// Why ?q= is not attached. Grok is the one that would send.
const PREFILL_WHY = {
  // A signed-out ChatGPT session has been seen to send ?q= on load. Orbiter cannot see that
  // session before the navigation, and a notice afterwards cannot take the send back.
  chatgpt: 'ChatGPT has been seen to send a prompt that arrives in the link when you are signed out, so Orbiter does not put one there.',
  grok: 'Grok sends a prompt that arrives in the link, so Orbiter does not put one there.',
  gemini: 'Gemini ignores a prompt in the link.',
  copilot: 'Copilot does not take a prompt in the new-chat link.',
};

const INSERT_WHY = {
  copilot: 'Copilot has no composer Orbiter can type into safely, so the prompt was not placed.',
  codex: 'Codex is a local coding tool, so there is no page composer to type into.',
  'claude-code': 'Claude Code is a local coding tool, so there is no page composer to type into.',
};

/** The find box is `search > prompt`. The first `>` splits them. The rest of the prompt may contain `>`. */
export function splitFindPrompt(raw) {
  const text = String(raw ?? '');
  const at = text.indexOf('>');
  if (at < 0) return { query: text, prompt: '' };
  return { query: text.slice(0, at).trim(), prompt: text.slice(at + 1).trim() };
}

export function sameConversation(left, right) {
  try {
    const a = new URL(left);
    const b = new URL(right);
    const path = value => value.pathname.replace(/\/$/, '') || '/';
    return a.origin === b.origin && path(a) === path(b);
  } catch {
    return false;
  }
}

// The desktop puts this in the link it opens, with a one-time id. `src-tauri/src/handoff.rs`
// writes the same name. The prompt is never in the link.
const HANDOFF = /^#orbiter-prime=(ph-[0-9a-f]{32})$/;

/** The id of the prompt the desktop queued for this tab, or ''. */
export function handoffId(raw) {
  try {
    return HANDOFF.exec(new URL(raw).hash)?.[1] ?? '';
  } catch {
    return '';
  }
}

/** The link without that id, so a chat saved from the tab is the chat and not a second copy of it. */
export function withoutHandoff(raw) {
  if (!handoffId(raw)) return raw;
  const url = new URL(raw);
  url.hash = '';
  return url.href;
}

/**
 * Whether a tab is on the chat it was opened for. Providers move the front of the path:
 * chatgpt.com/c/<id> becomes /g/<project>/c/<id>, and Gemini adds /u/1. The last part is the
 * chat, and a sign-in page or another chat does not share it. A Grok chat inside a project is
 * /project/<id>?chat=<id>, so that part has to match as well. Every ChatGPT project ends in
 * /project, after an id that may gain the project's name: /g/g-p-<id>-<name>/project.
 */
export function landedOn(at, wanted) {
  try {
    const a = new URL(at);
    const b = new URL(wanted);
    const last = url => /\/(g-p-[^/-]+)[^/]*\/project\/?$/.exec(url.pathname)?.[1] ?? url.pathname.replace(/\/$/, '').split('/').pop();
    const chat = b.searchParams.get('chat');
    return a.origin === b.origin && last(a) === last(b) && (!chat || a.searchParams.get('chat') === chat);
  } catch {
    return false;
  }
}

function pathOf(url) {
  const parsed = new URL(url);
  return { parsed, host: parsed.hostname, path: parsed.pathname.replace(/\/$/, '') || '/' };
}

export function isNewChatUrl(provider, url) {
  let where;
  try { where = pathOf(url); } catch { return false; }
  if (provider === 'claude') return where.host === 'claude.ai' && where.path === '/new';
  if (provider === 'chatgpt') return where.host === 'chatgpt.com' && where.path === '/';
  if (provider === 'grok') return where.host === 'grok.com' && where.path === '/';
  if (provider === 'gemini') return where.host === 'gemini.google.com' && where.path === '/app';
  if (provider === 'copilot') {
    return (where.host === 'copilot.com' || where.host === 'copilot.microsoft.com') && where.path === '/';
  }
  return false;
}

function prefillUrl(provider, url, text) {
  // Claude fills and waits. ChatGPT's ?q= can send when the browser is signed out, so it is not used.
  if (provider !== 'claude') return null;
  const next = new URL(url);
  next.searchParams.set('q', text);
  next.hash = '';
  return next.href;
}

function prefillReport() {
  return 'Opened Claude with the prompt in the link. Nothing was sent from here. If the composer is empty, Claude ignored it.';
}

function stopped(url, report) {
  return { mode: 'stop', url, selector: null, open: false, submitted: false, report };
}

/**
 * What to do with a prompt. `surface` is `desktop` or `extension`. Only the extension can type
 * into a page, so the desktop opens the chat and hands the prompt to it.
 * `settingsKnown` is false until Orbiter Link has read the setting. It does not guess that the
 * setting is on.
 * @param {{ provider?: string, url?: string, prompt?: string, insertEnabled?: boolean, surface?: string, settingsKnown?: boolean }} [request]
 */
export function decidePrime({ provider, url, prompt, insertEnabled = false, surface = 'desktop', settingsKnown = true } = {}) {
  const text = String(prompt ?? '').trim();
  const safeUrl = typeof url === 'string' ? url : '';
  if (!text) return { mode: 'open', url: safeUrl, selector: null, open: true, submitted: false, report: '' };
  const length = [...text].length;
  if (length > PROMPT_LIMIT) {
    return stopped(safeUrl, `That prompt is ${length} characters. Orbiter places at most ${PROMPT_LIMIT} and does not shorten one. Nothing was sent.`);
  }
  try {
    const parsed = new URL(safeUrl);
    if (parsed.protocol !== 'https:') return stopped(safeUrl, 'This link cannot take a prompt. Nothing was sent.');
  } catch {
    return stopped(safeUrl, 'This link cannot take a prompt. Nothing was sent.');
  }

  const name = NAMES[provider] || 'That app';
  const selector = COMPOSERS[provider] || null;
  if (isNewChatUrl(provider, safeUrl)) {
    const filled = prefillUrl(provider, safeUrl, text);
    if (filled) return { mode: 'prefill', url: filled, selector: null, open: true, submitted: false, report: prefillReport() };
    const why = PREFILL_WHY[provider] || `${name} does not take a prompt in the new-chat link.`;
    if (!settingsKnown) {
      return { mode: 'skipped', url: safeUrl, selector: null, open: true, submitted: false, report: `${why} Orbiter Link has not read Settings yet, so the prompt was not typed. Nothing was sent.` };
    }
    if (insertEnabled && selector && surface === 'extension') {
      return { mode: 'insert', url: safeUrl, selector, open: true, submitted: false, report: '' };
    }
    if (insertEnabled && selector) {
      return { mode: 'handoff', url: safeUrl, selector, open: true, submitted: false, report: '' };
    }
    return { mode: 'refused', url: safeUrl, selector: null, open: true, submitted: false, report: `${why} The page will open without the prompt. Paste it. Nothing was sent.` };
  }

  if (!settingsKnown) {
    return { mode: 'skipped', url: safeUrl, selector: null, open: true, submitted: false, report: 'Orbiter Link has not read Settings yet, so the prompt was not placed. Nothing was sent.' };
  }
  if (!insertEnabled) {
    return { mode: 'skipped', url: safeUrl, selector: null, open: true, submitted: false, report: 'In-thread typing is off, so the prompt was not placed. Turn it on in Settings, under Behavior. Nothing was sent.' };
  }
  if (!selector) {
    const why = INSERT_WHY[provider] || `${name} has no composer Orbiter can type into safely, so the prompt was not placed.`;
    return { mode: 'unsupported', url: safeUrl, selector: null, open: true, submitted: false, report: `${why} Nothing was sent.` };
  }
  if (surface !== 'extension') {
    return { mode: 'handoff', url: safeUrl, selector, open: true, submitted: false, report: '' };
  }
  return { mode: 'insert', url: safeUrl, selector, open: true, submitted: false, report: '' };
}

/**
 * Type `text` into the one element `selector` names. A miss, a second match, or a draft
 * stops. This does not click, and it does not press Enter.
 *
 * The extension passes this function itself to `scripting.executeScript`. Chrome's isolated
 * world forbids `eval` and `new Function`, so the call cannot compile a source string there.
 * A first argument with no `querySelectorAll` is the payload, and the page's document is used.
 *
 * `url` is the chat the text is for. These sites switch chats without a reload, so this can still
 * be waiting when the person has moved on, and the next composer to appear is another chat's.
 * @param {Document | { selector?: string, text?: string, url?: string, waitMs?: number, now?: () => number, sleep?: (ms: number) => Promise<void> }} doc
 * @param {{ selector?: string, text?: string, url?: string, waitMs?: number, now?: () => number, sleep?: (ms: number) => Promise<void> }} [options]
 */
export async function primeComposer(doc, options = {}) {
  if (!doc || typeof doc.querySelectorAll !== 'function') {
    options = doc && typeof doc === 'object' ? doc : options;
    doc = globalThis.document;
  }
  const selector = typeof options.selector === 'string' ? options.selector : '';
  const text = typeof options.text === 'string' ? options.text : '';
  const waitMs = Number(options.waitMs) > 0 ? Number(options.waitMs) : 0;
  const now = typeof options.now === 'function' ? options.now : () => Date.now();
  const sleep = typeof options.sleep === 'function' ? options.sleep : (ms => new Promise(resolve => setTimeout(resolve, ms)));
  const missing = {
    ok: false,
    code: 'missing',
    submitted: false,
    wrote: false,
    report: 'The composer was not found, so nothing was typed. Paste the prompt and press Enter yourself. Nothing was sent.',
  };
  if (!selector || !doc || typeof doc.querySelectorAll !== 'function') return missing;

  const started = now();
  let nodes = [...doc.querySelectorAll(selector)];
  while (!nodes.length && now() - started < waitMs) {
    await sleep(200);
    nodes = [...doc.querySelectorAll(selector)];
  }
  // Nothing from here to the write waits, so the page cannot change chats in between.
  if (options.url && !onChat(doc.location?.href, options.url)) {
    return {
      ok: false,
      code: 'moved',
      submitted: false,
      wrote: false,
      report: 'The tab moved to a different page than that chat, so nothing was typed. Open the chat again, then paste the prompt. Nothing was sent.',
    };
  }
  if (!nodes.length) return missing;
  if (nodes.length > 1) {
    return {
      ok: false,
      code: 'ambiguous',
      submitted: false,
      wrote: false,
      report: 'More than one composer matched, so nothing was typed. Nothing was sent.',
    };
  }
  const node = nodes[0];
  if (readText(node)) {
    return {
      ok: false,
      code: 'draft',
      submitted: false,
      wrote: false,
      report: 'The composer already has a draft, so it was left as it is. Nothing was sent.',
    };
  }
  let wrote = false;
  try {
    wrote = typeInto(doc, node, text);
  } catch {
    wrote = false;
  }
  if (!wrote) {
    return {
      ok: false,
      code: 'unusable',
      submitted: false,
      wrote: false,
      report: 'The composer was found but did not take the text. Nothing was sent.',
    };
  }
  return {
    ok: true,
    code: 'typed',
    submitted: false,
    wrote: true,
    report: 'The prompt is in the composer. Nothing was sent.',
  };

  // `landedOn`, again: the injected function cannot reach anything outside itself.
  function onChat(at, wanted) {
    try {
      const a = new URL(at);
      const b = new URL(wanted);
      const last = url => /\/(g-p-[^/-]+)[^/]*\/project\/?$/.exec(url.pathname)?.[1] ?? url.pathname.replace(/\/$/, '').split('/').pop();
      const chat = b.searchParams.get('chat');
      return a.origin === b.origin && last(a) === last(b) && (!chat || a.searchParams.get('chat') === chat);
    } catch {
      return false;
    }
  }

  function readText(target) {
    const raw = target && target.isContentEditable
      ? String(target.textContent ?? '')
      : typeof target?.value === 'string'
        ? target.value
        : String(target?.textContent ?? '');
    return raw.replace(/\u200b/g, '').replace(/\u00a0/g, ' ').trim();
  }

  function typeInto(documentRef, target, value) {
    if (target.isContentEditable) {
      try {
        if (typeof target.focus === 'function') target.focus();
      } catch { /* The editor can still take the text without focus. */ }
      try {
        if (typeof documentRef.execCommand === 'function' && documentRef.execCommand('insertText', false, value)) return true;
      } catch { /* Fall through to the input event. A failed command is not a click. */ }
      if (typeof InputEvent !== 'function' || typeof target.dispatchEvent !== 'function') return false;
      const before = new InputEvent('beforeinput', { inputType: 'insertText', data: value, bubbles: true, cancelable: true });
      if (target.dispatchEvent(before) === false) return false;
      target.dispatchEvent(new InputEvent('input', { inputType: 'insertText', data: value, bubbles: true }));
      return readText(target).length > 0;
    }
    if (typeof target.value === 'string') {
      target.value = value;
      if (typeof target.dispatchEvent === 'function' && typeof Event === 'function') {
        target.dispatchEvent(new Event('input', { bubbles: true }));
      }
      return true;
    }
    return false;
  }
}
