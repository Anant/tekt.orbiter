import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { auditSourceManifest, DATA_COLLECTION } from '../scripts/package-extension.mjs';

// Windows can check these files out with CRLF, and the checks below look for whole lines.
const lines = text => text.replace(/\r\n/g, '\n');
const read = path => lines(readFileSync(new URL(`../${path}`, import.meta.url), 'utf8'));
const settle = () => new Promise(resolve => setTimeout(resolve, 5));

const store = {};
const seen = [];
const sent = [];
const asked = [];
let onApps = () => {};
globalThis.chrome = {
  storage: {
    local: {
      get: async keys => Object.fromEntries([keys].flat().map(key => [key, store[key]])),
      set: async data => { Object.assign(store, data); },
      remove: async key => { delete store[key]; },
    },
  },
  permissions: {
    contains: async () => true,
    request: async ({ origins }) => { asked.push(origins); return true; },
  },
  tabs: { query: async () => [], create: async () => null, get: async () => null, remove: async () => {} },
  runtime: { sendMessage: async data => { sent.push({ ...data, consent: store.importConsent }); } },
};
globalThis.fetch = async url => {
  const href = String(url);
  seen.push(href);
  const json = (data, status = 200) => new Response(JSON.stringify(data), { status });
  if (href.includes('/health')) return json({ orbit: true });
  if (href.includes('/apps')) { onApps(); return json({ apps: { claude: true, chatgpt: true } }); }
  if (href.includes('/search')) return json({ matches: [], total: 0 });
  if (href.includes('/renames')) return json({ renames: [] });
  return json({ error: 'nope' }, 500);
};

const {
  DISCLOSURE, DISCLOSURE_VERSION, NOT_AGREED, PRIVACY_POLICY_URL, agreeToImport, agreedTo, turnImportOff,
} = await import('../browser-extension/background/disclosure.js');
const { runImport } = await import('../browser-extension/background/import.js');

function reset(extra = {}) {
  for (const key of Object.keys(store)) delete store[key];
  Object.assign(store, { token: 'paired', port: 41479 }, extra);
  seen.length = sent.length = asked.length = 0;
  onApps = () => {};
}

const chatSites = () => seen.filter(url => !url.startsWith('http://127.0.0.1'));

function policySaysDisclosure(policy) {
  assert.ok(DISCLOSURE.lines.length > 0);
  for (const { name, text } of DISCLOSURE.lines) {
    assert.ok(policy.includes(`- **${name}.** ${text}\n`), name);
  }
  assert.ok(policy.includes(`**Disclosure version:** ${DISCLOSURE_VERSION} `));
}

function listingsLinkPolicy(listing) {
  const section = name => {
    const at = listing.indexOf(`\n### ${name}\n`);
    assert.notEqual(at, -1, name);
    return listing.slice(at + 1).split(/\n#{2,3} /)[0];
  };
  for (const name of ['Chrome Web Store', 'Microsoft Edge Add-ons', 'Firefox Add-ons']) {
    assert.ok(section(name).includes(`**Privacy policy URL:** <${PRIVACY_POLICY_URL}>`), name);
  }
  assert.ok(PRIVACY_POLICY_URL.endsWith('/docs/store/privacy-policy.md'));
  assert.match(section('Microsoft Edge Add-ons'), /\n> \*\*Requires the Orbiter desktop app\.\*\*/);
  for (const type of DATA_COLLECTION) assert.ok(section('Firefox Add-ons').includes(`| \`${type}\` |`), type);
}

test('the privacy policy says every line of the disclosure, word for word', () => {
  policySaysDisclosure(read('docs/store/privacy-policy.md'));
});

test('each store listing links the policy, and Edge says it needs the desktop app', () => {
  listingsLinkPolicy(read('docs/store/orbiter-link.md'));
});

test('both checks read a Windows checkout, where every line ends in CRLF', () => {
  for (const [path, check] of [
    ['docs/store/privacy-policy.md', policySaysDisclosure],
    ['docs/store/orbiter-link.md', listingsLinkPolicy],
  ]) {
    const windows = read(path).replace(/\n/g, '\r\n');
    assert.throws(() => check(windows), assert.AssertionError, `${path}: unread CRLF is what failed on Windows`);
    check(lines(windows));
  }
});

test('the packager refuses a Firefox manifest with no declaration, a false one, or an old Firefox', () => {
  const manifest = JSON.parse(read('browser-extension/manifest.json'));
  auditSourceManifest(manifest);
  const changed = edit => {
    const next = structuredClone(manifest);
    edit(next.browser_specific_settings.gecko);
    return () => auditSourceManifest(next);
  };
  assert.throws(changed(gecko => { delete gecko.data_collection_permissions; }), /data_collection_permissions are missing/);
  assert.throws(changed(gecko => { gecko.data_collection_permissions = { required: ['none'] }; }), /data_collection_permissions are none/);
  assert.throws(changed(gecko => { gecko.strict_min_version = '128.0'; }), /strict_min_version is 128/);
  assert.throws(changed(gecko => { delete gecko.strict_min_version; }), /strict_min_version is missing/);
});

test('an answer to an older disclosure does not count', () => {
  assert.equal(agreedTo(undefined), false);
  assert.equal(agreedTo({ version: DISCLOSURE_VERSION - 1 }), false);
  assert.equal(agreedTo({ version: DISCLOSURE_VERSION }), true);
});

test('the worker reads nothing until the person has agreed, and says why', async () => {
  reset();
  const refused = await runImport();
  assert.equal(refused.error, NOT_AGREED);
  assert.equal(store.import.error, NOT_AGREED);
  assert.deepEqual(seen, []);

  reset({ import: { running: false, added: 3 } });
  const quiet = await runImport(['grok'], { quiet: true });
  assert.equal(quiet.skipped, true);
  assert.deepEqual(seen, []);
  assert.equal(store.import.added, 3, 'a catch-up nobody saw must not replace the last report');

  reset();
  await agreeToImport();
  await runImport(['chatgpt']);
  assert.ok(chatSites().some(url => url.includes('chatgpt.com')));
});

test('turning import off stops one that is running', async () => {
  reset();
  await agreeToImport();
  onApps = () => { void turnImportOff(); };
  const state = await runImport();
  assert.match(state.error, /turned off/);
  assert.deepEqual(chatSites(), []);
});

class Element {
  constructor(tag = '') { this.tag = tag; }
  children = [];
  dataset = {};
  value = '';
  listeners = {};
  classes = new Set();
  classList = {
    add: name => this.classes.add(name),
    remove: name => this.classes.delete(name),
    toggle: (name, on) => (on ? this.classes.add(name) : this.classes.delete(name)),
  };
  setAttribute(key, value) { this[key] = value; }
  removeAttribute(key) { delete this[key]; }
  addEventListener(type, fn) { this.listeners[type] = fn; }
  append(...nodes) { for (const node of nodes) { this.children.push(node); if (node instanceof Element) node.parent = this; } }
  replaceChildren(...nodes) { this.children = nodes; }
  remove() { this.parent.children = this.parent.children.filter(node => node !== this); }
  click() { return this.listeners.click?.({ currentTarget: this }); }
  scrollIntoView() {}
  focus() { document.focused = this; }
  select() {}
  all() { return this.children.flatMap(node => (node instanceof Element ? [node, ...node.all()] : [])); }
}

test('both the popup and the docked panel can turn import off', () => {
  for (const page of ['popup.html', 'panel.html']) {
    const options = read(`browser-extension/${page}`).split('<section id="options"')[1].split('</section>')[0];
    assert.match(options, /<button id="import-privacy"/, page);
  }
});

test('both the popup and the docked panel have the automatic import switch, off and hidden', () => {
  for (const page of ['popup.html', 'panel.html']) {
    const options = read(`browser-extension/${page}`).split('<section id="options"')[1].split('</section>')[0];
    assert.match(options, /<div id="auto-import-choice" hidden>/, page);
    const box = options.match(/<input id="auto-import"[^>]*>/)?.[0] ?? '';
    assert.ok(box.includes('type="checkbox"') && !/\bchecked\b/.test(box), page);
  }
});

test('the popup shows the disclosure before the first import and only Agree starts it', async () => {
  const at = Date.now();
  const row = { providerName: 'ChatGPT', account: 'signed-in session', added: 0, filed: 0, skipped: 0, failed: 1, reason: 'ChatGPT asked to slow down.' };
  reset({ autoImportRuns: { chatgpt: { at, nextAt: at + 30 * 60_000, throttles: 1, rows: [row] } } });
  const els = Object.fromEntries([...read('browser-extension/popup.html').matchAll(/id="([^"]+)"/g)].map(([, id]) => [id, new Element()]));
  const body = new Element('body');
  let closed = false;
  globalThis.window = { close: () => { closed = true; } };
  globalThis.document = Object.assign(new Element(), {
    body,
    querySelector: selector => els[selector.slice(1)],
    createElement: tag => new Element(tag),
    createElementNS: () => new Element(),
    createTextNode: text => text,
  });
  await import('../browser-extension/popup.js');
  await settle();
  const dialog = () => body.children.find(node => node.id === 'disclosure');
  const button = name => dialog().all().find(node => node.tag === 'button' && node.textContent === name);
  const imports = () => sent.filter(message => message.type === 'import');
  assert.equal(els['import-privacy'].hidden, true);
  assert.equal(els['auto-import-choice'].hidden, true, 'no switch before there is an agreement');
  assert.equal(els['auto-import'].checked, false);

  els.import.click();
  assert.equal(body.classes.has('disclosing'), true);
  const shown = dialog().all().map(node => node.textContent);
  for (const { name, text } of DISCLOSURE.lines) assert.ok(shown.includes(name) && shown.includes(text), name);
  assert.equal(dialog().all().find(node => node.tag === 'a').href, PRIVACY_POLICY_URL);
  assert.equal(document.focused.textContent, 'Not now');

  button('Not now').click();
  await settle();
  assert.equal(dialog(), undefined);
  assert.equal(body.classes.has('disclosing'), false);
  assert.equal(store.importConsent, undefined);
  assert.deepEqual([asked, imports()], [[], []]);

  els.import.click();
  document.listeners.keydown({ key: 'Escape', preventDefault() {} });
  assert.equal(dialog(), undefined);
  assert.equal(closed, false, 'Escape answers the question; it does not close the popup');

  els.import.click();
  button('Agree and import').click();
  assert.equal(asked.length, 1, 'Firefox only allows the permission prompt inside the click');
  await settle();
  assert.equal(imports().length, 1);
  assert.equal(agreedTo(imports()[0].consent), true, 'the worker must find the answer already stored');

  els.import.disabled = false;
  els.import.click();
  await settle();
  assert.equal(dialog(), undefined, 'asked once');
  assert.equal(imports().length, 2);

  assert.equal(els['auto-import-choice'].hidden, false);
  assert.equal(store.autoImport, undefined, 'agreeing to import does not turn on automatic import');
  els['auto-import'].checked = true;
  await els['auto-import'].listeners.change();
  assert.deepEqual(store.autoImport, { on: true });
  assert.ok(els['auto-import-status'].children.includes(`Automatic, ${new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}: ChatGPT · signed-in session: added 0, filed 0, skipped 0 (already saved), failed 1. ChatGPT asked to slow down.`));
  await els.report.listeners.click();
  assert.match(els.diagnostics.value, /ChatGPT asked to slow down\.\nChatGPT is read again after /, 'the copied report says so too');

  els['import-privacy'].click();
  await button('Turn import off').click();
  assert.equal(store.autoImport, undefined);
  assert.equal(els['auto-import'].checked, false);
  assert.equal(els['auto-import-choice'].hidden, true);
  assert.equal(store.importConsent, undefined);
  assert.equal(els['import-privacy'].hidden, true);
  els.import.click();
  assert.ok(button('Agree and import'));
  assert.equal(imports().length, 2);
  // The popup polls while an import runs. A finished one ends that, and lets this process exit.
  store.import = { running: false, added: 0, skipped: 0 };
});
