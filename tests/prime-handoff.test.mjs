// Desktop Find with `<query> > <prompt>` used to stop at a notice telling the person to type the
// same thing again in Orbiter Link (#354).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import { COMPOSERS, decidePrime, handoffId, landedOn, primeComposer, splitFindPrompt, withoutHandoff } from '../browser-extension/prime.js';
import { HANDED_OFF, HANDOFF_WAIT_MS, NOT_CLAIMED, NO_ANSWER, handOffPrime } from '../src/prime-handoff.mjs';

// orbit.js reads the extension API once, when it is first imported.
const storage = { token: 'paired', port: 41479 };
const listeners = [];
globalThis.chrome = {
  storage: { local: {
    get: async keys => Object.fromEntries([keys].flat().map(key => [key, storage[key]])),
    set: async data => { Object.assign(storage, data); },
  } },
  tabs: { onUpdated: { addListener: listener => { listeners.push(listener); } } },
};
const { placeInTab, placePrime } = await import('../browser-extension/background/prime.js');
const { desktop, handoffListener, registerHandoff } = await import('../browser-extension/background/handoff.js');

const ID = `ph-${'0af3'.repeat(8)}`;
const CHAT = 'https://claude.ai/chat/abc';
const MARKED = `${CHAT}#orbiter-prime=${ID}`;
const prompt = 'update';

/** The window's side. `queue` and `withdraw` are the two Tauri commands. */
function desktopWindow(over = {}) {
  const log = { opened: [], notices: [], queued: [], withdrawn: [], timers: [] };
  const run = () => handOffPrime({
    url: CHAT, provider: 'claude', prompt, native: true,
    queue: async request => { log.queued.push(request); return { id: ID, url: MARKED }; },
    withdraw: async id => { log.withdrawn.push(id); return 'gone'; },
    open: async url => { log.opened.push(url); return true; },
    notice: text => log.notices.push(text),
    later: (fn, ms) => log.timers.push({ fn, ms }),
    ...over,
  });
  return { log, run };
}

/**
 * A browser whose page has one empty composer. The real primeComposer runs against it.
 * `during` runs while it waits for that composer, which is only there afterwards.
 */
function browserOn(url, { draft = '', scripting = true, during = null } = {}) {
  const page = { text: draft, scripts: 0, commands: [], url, ready: !during };
  const node = { isContentEditable: true, get textContent() { return page.text; }, focus() {}, dispatchEvent() { throw new Error('sent an event'); } };
  const doc = {
    get location() { return { href: page.url }; },
    querySelectorAll: selector => (page.ready && Object.values(COMPOSERS).includes(selector) ? [node] : []),
    execCommand(command, _ui, value) { page.commands.push(command); page.text += value; return true; },
  };
  const api = {
    tabs: {
      get: async id => ({ id, status: 'complete', url: page.url }),
      query: async () => [{ id: 7, url: page.url }],
      create: async () => { throw new Error('opened a second tab'); },
      update: async () => { throw new Error('moved the tab'); },
    },
  };
  if (scripting) {
    api.scripting = {
      executeScript: async ({ target, func, args }) => {
        assert.equal(target.tabId, 7);
        assert.equal(func, primeComposer);
        page.scripts += 1;
        const sleep = async () => { during?.(page); page.ready = true; };
        return [{ result: await func(doc, { ...args[0], sleep }) }];
      },
    };
  }
  return { api, page };
}

test('Find with a prompt opens the chat and Orbiter Link types it, unsent', async () => {
  const asked = splitFindPrompt('@ gtd - automate > update');
  assert.deepEqual(asked, { query: '@ gtd - automate', prompt });
  const decision = decidePrime({ provider: 'claude', url: CHAT, prompt: asked.prompt, insertEnabled: true, surface: 'desktop' });
  assert.equal(decision.mode, 'handoff');
  assert.equal(decision.open, true);

  const { log, run } = desktopWindow({ url: decision.url, prompt: asked.prompt });
  assert.equal(await run(), true);
  assert.deepEqual(log.queued, [{ provider: 'claude', url: CHAT, prompt }]);
  assert.deepEqual(log.opened, [MARKED]);
  assert.equal(log.opened[0].includes(prompt), false);
  assert.deepEqual(log.notices, [HANDED_OFF]);

  const { api, page } = browserOn(MARKED);
  const reports = [];
  const onUpdated = handoffListener(api, {
    claim: async id => ({ id, provider: 'claude', url: CHAT, prompt }),
    report: async (prime, result) => { reports.push([prime.id, result]); },
  });
  // Chrome reports the link while the tab loads, then again when it is done.
  await Promise.all([
    onUpdated(7, { status: 'loading', url: log.opened[0] }, { url: log.opened[0] }),
    onUpdated(7, { status: 'complete' }, { url: log.opened[0] }),
  ]);
  assert.equal(page.text, prompt);
  assert.deepEqual(page.commands, ['insertText']);
  assert.equal(reports.length, 1);
  assert.equal(reports[0][0], ID);
  assert.equal(reports[0][1].ok, true);
  assert.equal(reports[0][1].submitted, false);
  assert.match(reports[0][1].report, /Nothing was sent/);
});

test('a new chat that cannot take the prompt in its link is handed over too', () => {
  for (const [provider, url] of [['chatgpt', 'https://chatgpt.com/'], ['grok', 'https://grok.com/'], ['gemini', 'https://gemini.google.com/app']]) {
    const decision = decidePrime({ provider, url, prompt, insertEnabled: true, surface: 'desktop' });
    assert.equal(decision.mode, 'handoff', provider);
    assert.equal(decision.url, url);
  }
  // With typing off, and with no composer to type into, the chat still opens and nothing is queued.
  assert.equal(decidePrime({ provider: 'claude', url: CHAT, prompt, surface: 'desktop' }).mode, 'skipped');
  assert.equal(decidePrime({ provider: 'copilot', url: 'https://copilot.com/chats/a', prompt, insertEnabled: true, surface: 'desktop' }).mode, 'unsupported');
});

test('when nothing can claim the prompt the chat opens anyway and the notice says why', async () => {
  const unpaired = desktopWindow({ queue: async () => { throw 'No browser is paired with Orbiter.'; } });
  assert.equal(await unpaired.run(), true);
  assert.deepEqual(unpaired.log.opened, [CHAT]);
  assert.match(unpaired.log.notices[0], /^No browser is paired with Orbiter\. .*without the prompt.*Nothing was sent\.$/);
  assert.equal(unpaired.log.timers.length, 0);

  const preview = desktopWindow({ native: false });
  assert.equal(await preview.run(), true);
  assert.deepEqual(preview.log.queued, []);
  assert.deepEqual(preview.log.opened, [CHAT]);
});

test('a browser that does not open takes the prompt back', async () => {
  const { log, run } = desktopWindow({ open: async () => false });
  assert.equal(await run(), false);
  assert.deepEqual(log.withdrawn, [ID]);
  assert.deepEqual(log.notices, []);
  assert.equal(log.timers.length, 0);
});

test('silence from Orbiter Link is reported, and an answer is not talked over', async () => {
  for (const [state, expected] of [['waiting', NOT_CLAIMED], ['claimed', NO_ANSWER], ['gone', null]]) {
    const { log, run } = desktopWindow({ withdraw: async () => state });
    await run();
    assert.equal(log.timers[0].ms, HANDOFF_WAIT_MS);
    await log.timers[0].fn();
    assert.deepEqual(log.notices.slice(1), expected ? [expected] : []);
  }
  const rust = readSource(new URL('../src-tauri/src/handoff.rs', import.meta.url));
  const ttl = Number(rust.match(/const TTL: Duration = Duration::from_secs\((\d+)\)/)[1]) * 1000;
  assert.ok(HANDOFF_WAIT_MS < ttl);
  assert.match(rust, /MARK: &str = "orbiter-prime"/);
});

test('only a link the desktop marked is claimed, and a spent one types nothing', async () => {
  const claims = [];
  const { api, page } = browserOn(MARKED);
  const onUpdated = handoffListener(api, {
    claim: async id => { claims.push(id); return null; },
    report: async () => { throw new Error('reported nothing'); },
  });
  await onUpdated(7, { url: CHAT }, { url: CHAT });
  await onUpdated(7, { url: `${CHAT}#orbiter-prime=nope` }, {});
  await onUpdated(7, { status: 'loading' }, {});
  assert.deepEqual(claims, []);
  await onUpdated(7, { url: MARKED }, {});
  assert.deepEqual(claims, [ID]);
  assert.equal(page.scripts, 0);
});

test('a draft, a sign-in page, and a blocked page are reported and not typed over', async () => {
  const drafted = browserOn(MARKED, { draft: 'keep this' });
  const kept = await placeInTab(drafted.api, 7, { provider: 'claude', url: CHAT, prompt });
  assert.equal(kept.code, 'draft');
  assert.equal(drafted.page.text, 'keep this');

  for (const url of ['https://claude.ai/login?returnTo=%2Fchat%2Fabc', 'https://claude.ai/chat/other', 'https://accounts.example/chat/abc']) {
    const moved = browserOn(url);
    const result = await placeInTab(moved.api, 7, { provider: 'claude', url: CHAT, prompt });
    assert.equal(result.ok, false, url);
    assert.match(result.report, /different page/);
    assert.equal(moved.page.scripts, 0);
  }

  const blocked = await placeInTab(browserOn(MARKED, { scripting: false }).api, 7, { provider: 'claude', url: CHAT, prompt });
  assert.equal(blocked.ok, false);
  assert.match(blocked.report, /could not type.*Nothing was sent/);
});

test('a provider may move the front of the path without losing the chat', () => {
  assert.equal(landedOn('https://chatgpt.com/g/g-p-1/c/abc', 'https://chatgpt.com/c/abc'), true);
  assert.equal(landedOn('https://gemini.google.com/u/1/app/abc', 'https://gemini.google.com/app/abc'), true);
  assert.equal(landedOn('https://chatgpt.com/', 'https://chatgpt.com/c/abc'), false);
  assert.equal(landedOn(undefined, CHAT), false);
});

test('switching chats while the composer loads types nothing into the other chat', async () => {
  const request = { provider: 'claude', url: CHAT, prompt, insertEnabled: true, settingsKnown: true };
  // Desktop Find, then a prompt from Orbiter Link into a tab that is already open.
  for (const place of [api => placeInTab(api, 7, request), api => placePrime(api, request)]) {
    const switched = browserOn(MARKED, { during: page => { page.url = 'https://claude.ai/chat/other'; } });
    const result = await place(switched.api);
    assert.equal(switched.page.scripts, 1);
    assert.equal(switched.page.text, '');
    assert.deepEqual(switched.page.commands, []);
    assert.equal(result.ok, false);
    assert.equal(result.code, 'moved');
    assert.equal(result.submitted, false);
    assert.match(result.report, /different page.*Nothing was sent/);

    // The site drops the id from the address bar while it loads. That is still the chat.
    const stayed = browserOn(MARKED, { during: page => { page.url = CHAT; } });
    assert.equal((await place(stayed.api)).ok, true);
    assert.equal(stayed.page.text, prompt);
  }
});

test('the check inside the page agrees with the one outside it', async () => {
  const grok = 'https://grok.com/project/p1?chat=a';
  for (const [at, wanted, same] of [
    [MARKED, CHAT, true],
    ['https://claude.ai/chat/other', CHAT, false],
    ['https://claude.ai/new', CHAT, false],
    ['https://chatgpt.com/g/g-p-1/c/abc', 'https://chatgpt.com/c/abc', true],
    ['https://chatgpt.com/c/abc', 'https://chatgpt.com/', false],
    ['https://gemini.google.com/u/1/app/abc', 'https://gemini.google.com/app/abc', true],
    [`${grok}&rid=2`, grok, true],
    ['https://grok.com/project/p1?chat=b', grok, false],
    ['https://grok.com/project/p1', grok, false],
    ['https://accounts.example/chat/abc', CHAT, false],
    ['https://chatgpt.com/g/g-p-1/project', 'https://chatgpt.com/g/g-p-1/project', true],
    ['https://chatgpt.com/g/g-p-1-apollo/project', 'https://chatgpt.com/g/g-p-1/project', true],
    ['https://chatgpt.com/g/g-p-2/project', 'https://chatgpt.com/g/g-p-1/project', false],
    ['https://chatgpt.com/g/g-p-12/project', 'https://chatgpt.com/g/g-p-1/project', false],
    [undefined, CHAT, false],
  ]) {
    let typed = false;
    const node = { isContentEditable: true, textContent: '' };
    const doc = { location: { href: at }, querySelectorAll: () => [node], execCommand() { typed = true; return true; } };
    const result = await primeComposer(doc, { selector: COMPOSERS.claude, text: prompt, url: wanted });
    assert.equal(landedOn(at, wanted), same, `${at} for ${wanted}`);
    assert.equal(typed, same, `${at} for ${wanted}`);
    assert.equal(result.code, same ? 'typed' : 'moved');
  }
});

test('the id does not follow a chat saved from that tab', () => {
  assert.equal(handoffId(MARKED), ID);
  assert.equal(handoffId('not a link'), '');
  assert.equal(withoutHandoff(MARKED), CHAT);
  assert.equal(withoutHandoff(`${CHAT}#part`), `${CHAT}#part`);
  assert.match(readSource(new URL('../browser-extension/popup.js', import.meta.url)), /url: withoutHandoff\(url\.href\)/);
});

test('Orbiter Link claims and reports with the pairing token, and asks nothing when unpaired', async () => {
  const realFetch = globalThis.fetch;
  const calls = [];
  globalThis.fetch = async (url, options = {}) => {
    const { pathname } = new URL(url);
    if (pathname === '/health') return Response.json({ orbit: true });
    calls.push([pathname, options.method, options.headers.Authorization, JSON.parse(options.body)]);
    return Response.json(pathname === '/primes/claim' ? { prime: { id: ID, provider: 'claude', url: CHAT, prompt } } : {});
  };
  try {
    const prime = await desktop.claim(ID);
    assert.equal(prime.prompt, prompt);
    await desktop.report(prime, { ok: true, report: 'Typed.' });
    assert.deepEqual(calls, [
      ['/primes/claim', 'POST', 'Bearer paired', { id: ID }],
      ['/primes/result', 'POST', 'Bearer paired', { id: ID, ok: true, report: 'Typed.' }],
    ]);
    delete storage.token;
    assert.equal(await desktop.claim(ID), null);
    assert.equal(calls.length, 2);
  } finally {
    globalThis.fetch = realFetch;
  }
});

test('the desktop routes the Find result, the new-chat launch and a spoken open through the handoff', () => {
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.equal(app.match(/decision\.mode==='handoff'/g).length, 1);
  assert.match(app, /decision\.mode==='handoff'\?handOff\(decision\.url,provider,prompt,open,say\)/);
  assert.equal(app.match(/placePrimed\(/g).length, 3);
  assert.match(app, /if\(asked\.prompt&&results\[0\]\)void openItem\(results\[0\], asked\.prompt\)/);
  assert.match(app, /onOpen=\{item=>void openItem\(item, asked\.prompt\)\}/);
  assert.match(app, /listen<\{report\?:string\}>\('prime-result'/);
  const worker = readSource(new URL('../browser-extension/background.js', import.meta.url));
  assert.match(worker, /registerHandoff\(\);/);
  registerHandoff();
  assert.equal(listeners.length, 1);
});
