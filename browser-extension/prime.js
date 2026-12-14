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
 * into a page, and it is the one that can leave the tab inactive.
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
      return {
        mode: 'needs-link',
        url: safeUrl,
        selector,
        open: false,
        submitted: false,
        report: `${why} Orbiter Link can type it into the composer instead, and will not send it. Open the new chat from Orbiter Link. Nothing was sent from this window.`,
      };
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
    return {
      mode: 'needs-link',
      url: safeUrl,
      selector,
      open: false,
      submitted: false,
      report: 'In-thread typing is on. Orbiter Link types into the composer and leaves the tab in the background. Open this chat from Orbiter Link with the same > prompt. Nothing was sent from this window.',
    };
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
 * @param {Document | { selector?: string, text?: string, waitMs?: number, now?: () => number, sleep?: (ms: number) => Promise<void> }} doc
 * @param {{ selector?: string, text?: string, waitMs?: number, now?: () => number, sleep?: (ms: number) => Promise<void> }} [options]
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
