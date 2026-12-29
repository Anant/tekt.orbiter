// The window's mirror of the voice grammar in src-tauri/src/voice/intent.rs. Rust owns the rules.
// Both run tests/fixtures/voice-grammar.json, so change that file first, then both sides.
// Nothing here looks at saved items: whether there is a clear winner is the index's to say.

export const NO_SAVED_CHATS = 'No saved chats yet. Import some?';
export const SCREEN_CONTROL_OFF = 'Screen control is off. Open Drive to use it.';
export const NOT_A_COMMAND = 'Orbiter did not catch a command. Say open and an app or a saved chat, or describe the task in Drive.';

const PROVIDERS = {
  claude: 'claude', claud: 'claude', 'claude code': 'claude-code',
  chatgpt: 'chatgpt', 'chat gpt': 'chatgpt', 'chat g p t': 'chatgpt', gpt: 'chatgpt',
  grok: 'grok', groq: 'grok', grokbot: 'grok', 'grok bot': 'grok',
  gemini: 'gemini', 'google gemini': 'gemini',
  copilot: 'copilot', 'co pilot': 'copilot', 'microsoft copilot': 'copilot',
  codex: 'codex',
};
const PROVIDER_WORDS = 4;
const FIND_VERBS = ['look for', 'look up', 'show me', 'show', 'find', 'search'];
const BROWSERS = ['chrome', 'safari', 'firefox', 'edge', 'browser'];
/** What a saved item can be opened in: as it is said, and as `browsers.rs` names it. */
const OPEN_IN = {
  chrome: 'Chrome', 'google chrome': 'Chrome', firefox: 'Firefox', 'fire fox': 'Firefox', 'mozilla firefox': 'Firefox',
  edge: 'Edge', 'microsoft edge': 'Edge', safari: 'Safari', brave: 'Brave', chromium: 'Chromium', opera: 'Opera',
  vivaldi: 'Vivaldi', arc: 'Arc', librewolf: 'LibreWolf', 'libre wolf': 'LibreWolf', waterfox: 'Waterfox',
  browser: '',
};
const BROWSER_WORDS = 3;
const SCREEN_VERBS = ['switch to', 'launch', 'export', 'send', 'click', 'delete', 'pay', 'type', 'download',
  'upload', 'scroll', 'press', 'paste', 'copy', 'save', 'print'];
const SCOPES = { chat: 'chat', chats: 'chat', project: 'project', projects: 'project', bot: 'bot', bots: 'bot' };

const SEPARATOR = /[\s!-/:-@[-`{-~—–…]/;
const tidy = text => text.replace(/[\s.?!,;:…]+$/, '').trimStart();
const collapse = text => text.trim().split(/\s+/).join(' ');
const plain = text => collapse(text.replace(/[^\p{L}\p{N}]/gu, ' ').toLowerCase());
const bare = word => tidy(word ?? '').toLowerCase();
const toWords = text => text.split(/\s+/).filter(Boolean);
const providerId = spoken => {
  const key = plain(spoken);
  return Object.hasOwn(PROVIDERS, key) ? PROVIDERS[key] : null;
};
const scopeOf = word => (Object.hasOwn(SCOPES, word) ? SCOPES[word] : null);

/** `word` at the start of `text`, and what follows. A period that belongs to the next word stays. */
function stripWord(text, word) {
  if (text === null || text.slice(0, word.length).toLowerCase() !== word) return null;
  let rest = text.slice(word.length);
  if (rest && (!SEPARATOR.test(rest[0]) || /['\-_/]/.test(rest[0]))) return null;
  let spaced = false;
  while (rest && SEPARATOR.test(rest[0])) {
    if (rest[0] === '.' && spaced && /^\s*[\p{L}\p{N}]/u.test(rest.slice(1))) break;
    spaced ||= /\s/.test(rest[0]);
    rest = rest.slice(1);
  }
  return rest;
}
const stripPhrase = (text, phrase) => phrase.split(' ').reduce(stripWord, text);

/** What follows "Orbiter", or one of the forms recognition makes of it. Null when unaddressed. */
function address(text) {
  const spoken = text.trim();
  const named = stripWord(spoken, 'hey') ?? spoken;
  for (const name of ['orbiter', 'orbital', 'orbit', 'or bit']) {
    const command = stripPhrase(named, name);
    if (command !== null) return command;
  }
  return null;
}

function joinDot(words) {
  if (words.length > 1 && (words[0].toLowerCase() === 'dot' || words[0] === '.')) {
    words.splice(0, 2, '.' + words[1]);
  }
}

function takeProviderSuffix(words) {
  for (let n = PROVIDER_WORDS; n > 0; n--) {
    const at = words.length - n - 1;
    const id = at >= 0 && bare(words[at]) === 'in' ? providerId(words.slice(at + 1).join(' ')) : null;
    if (id) {
      words.length = at;
      return id;
    }
  }
  return null;
}

/** "in chats", "in my saved projects" or "in Claude chats". A plural without "in" is a title. */
function takeScopeSuffix(words) {
  const kind = words.length - 1;
  const scope = scopeOf(bare(words[kind]));
  if (!scope) return null;
  for (let n = Math.min(PROVIDER_WORDS, kind); n >= 0; n--) {
    let at = kind - n;
    const provider = n ? providerId(words.slice(at, kind).join(' ')) : null;
    if (n && !provider) continue;
    while (at > 0 && ['my', 'the', 'saved'].includes(bare(words[at - 1]))) at--;
    if (at === 0 || bare(words[at - 1]) !== 'in') continue;
    words.length = at - 1;
    return { scope, provider };
  }
  return null;
}

function providerPrefix(words) {
  for (let n = Math.min(PROVIDER_WORDS, words.length); n > 0; n--) {
    const id = providerId(words.slice(0, n).join(' '));
    if (id) return { id, n };
  }
  return null;
}

/** Said as "in projects", so a miss stays a miss. Absent for a bare kind, as Rust sends it. */
const STRICT = { strict: true };

function subject(text) {
  const words = toWords(tidy(text));
  let provider = takeProviderSuffix(words);
  const suffix = takeScopeSuffix(words);
  if (suffix) provider ??= suffix.provider ?? takeProviderSuffix(words);
  // After "in chats", only another "chat" is redundant. "project Apollo in chats" is a name.
  const agrees = kind => !suffix || suffix.scope === kind;
  for (const determiners of [['my', 'the'], ['saved']]) {
    if (words.length > 1 && determiners.includes(bare(words[0]))) words.shift();
  }
  joinDot(words);
  let scope = suffix?.scope ?? 'all';
  const leading = scopeOf(bare(words[0]));
  const last = bare(words.at(-1));
  if (leading && agrees(leading)) {
    scope = leading;
    words.shift();
    if (words.length > 1 && ['on', 'for', 'about'].includes(bare(words[0]))) words.shift();
    joinDot(words);
  } else if (words.length > 1 && scopeOf(last) === last && agrees(last)) {
    scope = last;
    words.pop();
  }
  if (!provider) {
    const skip = words.length > 1 && bare(words[0]) === 'on' ? 1 : 0;
    const found = providerPrefix(words.slice(skip));
    const next = found && words[skip + found.n];
    if (found && (next === undefined || bare(next) === 'on')) {
      provider = found.id;
      words.splice(0, skip + found.n + 1);
      joinDot(words);
    }
  }
  return { name: tidy(words.join(' ')), provider, scope, ...(suffix && STRICT) };
}

/** Drops what only separates a prompt from the words before it. "-5 degrees" and ".NET" keep theirs. */
const skipDelimiters = text => text.replace(/^(?:[\s,;:?!…]|\.(?![\p{L}\p{N}])|[—–](?![0-9])|-+(?=\s|$))+/u, '');

function promptText(words) {
  const text = skipDelimiters(words.join(' '));
  const joiner = ['to', 'about', 'saying'].find(word => stripWord(text, word) !== null);
  return joiner ? skipDelimiters(text.slice(joiner.length)) : text;
}

function parseNewChat(said) {
  const words = toWords(said);
  const is = (at, options) => options.includes(bare(words[at]));
  const verb = is(0, ['start', 'begin', 'create', 'make', 'open']);
  let at = verb ? 1 : 0;
  const article = is(at, ['a']);
  if ((article && !verb) || (is(0, ['open']) && !article)) return null;
  if (article) at++;
  if (is(at, ['new'])) at++;
  else if (!is(0, ['start', 'begin'])) return null;
  let provider = null;
  const named = providerPrefix(words.slice(at));
  if (named && is(at + named.n, ['chat', 'conversation'])) {
    provider = named.id;
    at += named.n;
  }
  if (!is(at, ['chat', 'conversation'])) return null;
  const rest = words.slice(at + 1);
  if (!provider) {
    if (['in', 'on', 'with', 'using'].includes(bare(rest[0]))) {
      const found = providerPrefix(rest.slice(1));
      if (found) {
        provider = found.id;
        rest.splice(0, found.n + 1);
      } else if (bare(rest[0]) !== 'on') {
        return { intent: 'unknown_provider', spoken: tidy(rest.slice(1).join(' ')) };
      } else {
        rest.shift();
      }
    }
    provider ??= takeProviderSuffix(rest);
  }
  return { intent: 'new_chat', provider, prompt: promptText(rest) };
}

/** Verbs that ask for an app. "focus" is left out: after "Orbiter" it also starts a saved name. */
const APP_VERBS = ['open', 'launch', 'start', 'switch to'];
const asksForAnApp = said => {
  const text = politely(said);
  return APP_VERBS.some(verb => stripPhrase(text, verb));
};

const isScreenCommand = text => SCREEN_VERBS.some(verb => stripPhrase(text, verb) !== null);

// "then" inside a title is literal. Only "then" and a verb make a second step.
const hasSecondStep = text => [...text.matchAll(/ /g)].some(({ index }) => {
  const step = stripWord(text.slice(index + 1), 'then');
  return step !== null && (isScreenCommand(step)
    || [...FIND_VERBS, 'open', 'drive', 'do it in'].some(verb => stripPhrase(step, verb) !== null));
});

/** "open Chrome" is the browser itself. "open edge cases" is a title. */
function isBrowser(target) {
  const before = plain(target).split(' ');
  const browser = before.pop();
  if (!BROWSERS.includes(browser)) return false;
  if (browser === 'chrome' && before.at(-1) === 'google') before.pop();
  else if (['my', 'the', 'a'].includes(before.at(-1))) before.pop();
  return !before.length;
}

/** The browser named by the last words, "in Firefox" or "with the Brave browser", which are then
 *  removed. Null when there is none, and '' for "in my browser", which names none. */
function takeBrowserSuffix(words) {
  for (let n = Math.min(BROWSER_WORDS, words.length); n > 0; n--) {
    let at = words.length - n;
    const spoken = plain(words.slice(at).join(' ')).replace(/ browser$/, '');
    if (!Object.hasOwn(OPEN_IN, spoken)) continue;
    if (['my', 'the', 'a'].includes(bare(words[at - 1]))) at--;
    if (!['in', 'using', 'with'].includes(bare(words[at - 1]))) continue;
    words.length = at - 1;
    return OPEN_IN[spoken];
  }
  return null;
}

/** What was asked, without the wake word and the "please" that no command depends on. */
function parseRoutine(text) {
  const rest = stripPhrase(text, 'start routine') ?? stripPhrase(text, 'run routine') ?? stripWord(text, 'routine') ?? stripWord(text, 'run');
  if (rest === null) return null;
  const name = tidy(rest);
  return name ? { intent: 'routine', name } : { intent: 'empty', verb: 'run' };
}

function politely(utterance) {
  const said = collapse(address(utterance) ?? utterance);
  return stripWord(said, 'please') ?? said;
}

/** The question in "guide me how do I save", read as `parseCommand` reads it. Empty when the words
 *  only opened the panel. */
export function guideQuestion(said) {
  const asked = stripWord(politely(said), 'guide');
  return asked === null ? '' : stripWord(asked, 'me') ?? asked;
}

/**
 * The same command `voice/intent.rs` parses, in the same shape.
 * @returns {{intent: string, query?: string, target?: string, request?: string, provider?: string | null,
 *   scope?: string, strict?: boolean, browser?: string, prompt?: string, verb?: string, spoken?: string}}
 */
export function parseCommand(utterance) {
  const addressed = address(utterance);
  const heard = politely(utterance);
  const text = tidy(heard);
  if (!text) return { intent: 'unresolved' };
  if (stripWord(text, 'guide') !== null) return { intent: 'guide' };
  if (stripWord(text, 'drive') !== null || stripPhrase(text, 'do it in') !== null) return { intent: 'drive' };
  const routine = parseRoutine(text);
  if (routine) return routine;
  const started = parseNewChat(heard);
  if (started) return started;
  const request = stripWord(heard, 'ask') ?? stripWord(heard, 'prime');
  if (request !== null) return tidy(request) ? { intent: 'ask', request } : { intent: 'empty', verb: 'ask' };
  if (isScreenCommand(text) || hasSecondStep(text)) return { intent: 'screen' };
  const opened = stripWord(text, 'open');
  if (opened !== null) {
    if (isBrowser(opened)) return { intent: 'drive' };
    const words = toWords(opened);
    const browser = takeBrowserSuffix(words);
    const { name, ...rest } = subject(words.join(' '));
    // A service's page, or whatever "it" is, has no saved title to look up.
    if (browser !== null && (!name || ['it', 'this', 'that'].includes(bare(name)))) return { intent: 'drive' };
    return name || rest.provider ? { intent: 'open', target: name, ...rest, ...(browser && { browser }) } : { intent: 'empty', verb: 'open' };
  }
  for (const verb of FIND_VERBS) {
    const rest = stripPhrase(text, verb);
    if (rest === null) continue;
    const { name, ...kind } = subject(stripWord(rest, 'for') ?? rest);
    return name || kind.provider ? { intent: 'find', query: name, ...kind } : { intent: 'empty', verb };
  }
  if (addressed === null) return { intent: 'unresolved' };
  const words = toWords(text);
  const provider = takeProviderSuffix(words);
  joinDot(words);
  return { intent: 'find', query: tidy(words.join(' ')), provider, scope: 'all' };
}

/** Addressed speech with no verb is searched as a name. When nothing has that name, it was more
 *  likely an instruction, such as "calculate 5x5 in calculator". */
export const saysOnlyAName = command => parseCommand(address(command) ?? command).intent === 'unresolved';
export const nothingNamed = query =>
  `Nothing saved matches “${query}”. To use an app, say open and its name, or describe the task in Drive.`;

// Resolve the destination before adding the search title to the transcript.
export function drawerRequest(command, { query, filter, preferred }) {
  const spoken = command.trim().replace(/\s+/g, ' ').replace(/^please /i, '');
  const target = /\b(chrome|safari|firefox|edge)\b/i.exec(spoken)?.[1].toLowerCase();
  const browser = target ? target[0].toUpperCase() + target.slice(1) : '';
  const named = /\b(claude|chatgpt|grok|gemini|copilot)\b/i.exec(spoken)?.[1].toLowerCase();
  const provider = named || (filter === 'all' ? preferred : filter);
  const text = /^do it in /i.test(spoken) && query ? query + ' · ' + command : command;
  return { browser, provider, text };
}

/**
 * Whether the words ask for a provider's page in Chrome. Everything else that says Chrome, from
 * "open Chrome" to a task inside it, is Drive's: a handoff only ever opens a provider's home.
 * @param {string} command
 */
export function chromeHandoff(command) {
  const spoken = command.trim().replace(/\s+/g, ' ');
  const asked = /^(?:please )?(?:drive )?(do|open|launch|show|continue|resume|find|search)\b(.*) in (?:google )?chrome(?:,? please)?[.!?]?$/i.exec(spoken);
  if (!asked) return false;
  return /\b(?:claude|chatgpt|grok(?:bot)?|gemini|copilot|it|this|that|chats?|projects?|bots?)$/i.test(asked[2]);
}

/**
 * What the window does with a command. Consent is already checked, and only speech addressed to
 * Orbiter arrives here, so text that matches nothing is a search of the workspace.
 * `run` goes back to Rust, which has the index and the list of installed apps, and knows whether there
 * is a clear winner. Rust starts Drive itself for an app this computer has.
 * `drive` is whether the Drive panel is open. Without it nothing may act on the screen.
 * @returns {{kind:'idle'|'guide'|'drive'|'clarify'|'run'} | {kind:'blocked', message:string} |
 *   {kind:'routine', name:string} |
 *   {kind:'local', scope:'all'|'chat'|'project'|'bot', query:string, provider:string, strict?:boolean}}
 */
export function routeCommand(command, clarified = false, drive = false) {
  const text = (address(command) ?? command).trim();
  // "Which chat, project or bot?" is answered with a kind and a name, and no verb.
  const answer = clarified && /^(?:chat|project|bot)s?\b/i.test(text);
  const parsed = parseCommand('Orbiter ' + (answer ? 'find ' : '') + text);
  switch (parsed.intent) {
    case 'unresolved': return { kind: 'idle' };
    case 'guide': return { kind: 'guide' };
    case 'drive': return { kind: 'drive' };
    case 'screen': return drive ? { kind: 'drive' }
      : asksForAnApp(text) ? { kind: 'run' } : { kind: 'blocked', message: SCREEN_CONTROL_OFF };
    case 'empty': return { kind: clarified ? 'guide' : 'clarify' };
    case 'routine': return { kind: 'routine', name: parsed.name };
    case 'find': return {
      kind: 'local',
      scope: /** @type {'all'|'chat'|'project'|'bot'} */ (parsed.scope),
      query: parsed.query ?? '',
      provider: parsed.provider ?? 'all',
      ...(parsed.strict && STRICT),
    };
    default: return { kind: 'run' };
  }
}

/**
 * Searches to try in order, as in `voice/intent.rs`: "dot matrix" may be the title rather than
 * ".matrix", and "project" may be a word in it rather than its kind. A strict kind, said as
 * "in projects", never leaves its scope.
 * @template {string} S
 * @param {string} query
 * @param {S} scope
 * @param {boolean} [strict]
 * @returns {{query: string, scope: S | 'all'}[]}
 */
export function findSpellings(query, scope, strict = false) {
  /** @type {{query: string, scope: S | 'all'}[]} */
  const tries = [{ query, scope }];
  if (query.startsWith('.')) tries.push({ query: 'dot ' + query.slice(1), scope });
  if (scope !== 'all' && !strict && query) tries.push({ query: query + ' ' + scope, scope: 'all' });
  return tries;
}

/**
 * How much taller the window is for the voice drawer. The voice row is no reason to grow: it comes and
 * goes with the microphone, and a window the user has placed keeps its size and position through that
 * (#377). The open panel gives the row its room, and on a closed robot the pill lies over the robot.
 */
export function drawerHeight(floating, drawerOpen) {
  return floating && drawerOpen ? 32 : 0;
}

export function voiceFrame(size, extra, available) {
  return { width: size.width, height: Math.min(size.height + extra, available || Infinity) };
}
