// Takes the README pictures of the docked rail from the real build, in the Chromium Playwright has.
//
//   pnpm build && node docs/screenshots/capture/rail.mjs
//
// stub.js answers in place of the Rust side and workspace.py supplies the titles, so no picture
// holds anyone's conversations. The voice, Drive and Guide shots send the events the app listens for;
// no microphone, model or other application is involved. ORBIT_CHROMIUM names another browser.
import { chromium } from 'playwright';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../..');
const out = path.resolve(here, '..');
const dist = path.join(root, 'dist');
const only = process.argv.slice(2);
if (!existsSync(path.join(dist, 'index.html'))) throw Error('No dist/index.html. Run pnpm build first.');

const read = name => readFileSync(path.join(here, name), 'utf8');
const demo = JSON.parse(execFileSync('python3', ['-c', 'import json, workspace; print(json.dumps(workspace.rail_build()))'],
  { cwd: here, encoding: 'utf8', env: { ...process.env, PYTHONDONTWRITEBYTECODE: '1' } }));
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.png': 'image/png', '.json': 'application/json' };
const roots = { '/link/': path.join(root, 'browser-extension'), '/shots/': out, '/': dist };
const server = http.createServer((request, response) => {
  const url = decodeURIComponent(request.url.split('?')[0]);
  const at = Object.keys(roots).find(prefix => url.startsWith(prefix));
  const file = path.resolve(roots[at], url === '/' ? 'index.html' : url.slice(at.length));
  if (!file.startsWith(roots[at] + path.sep) || !existsSync(file)) { response.statusCode = 404; response.end(); return; }
  response.setHeader('content-type', types[path.extname(file)] || 'application/octet-stream');
  response.end(readFileSync(file));
});
await new Promise(ready => server.listen(0, '127.0.0.1', ready));
const base = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch(process.env.ORBIT_CHROMIUM ? { executablePath: process.env.ORBIT_CHROMIUM } : {});
const RAIL = { width: 400, height: 760 };
const service = { port: 41479, pairing_seconds: 0, paired: [{ origin: 'browser:chrome', label: 'Chrome' }] };
const status = { consent: 'granted', microphone: true, listening: false, phase: null, error: null };

async function open(context, { view = RAIL, label = 'main', data = demo, answers = {} } = {}) {
  const page = await context.newPage();
  page.on('pageerror', error => { throw Error(`The page failed: ${error.message}`); });
  await page.setViewportSize(view);
  const given = Object.entries({ voice_status: status, microphones: [], disclosure_lines: [], service_info: service, ...answers });
  await page.addInitScript(`window.__ORBIT_WORKSPACE__=${JSON.stringify(data)};window.__ORBIT_VIEW__=${JSON.stringify(view)};
    window.__ORBIT_LABEL__=${JSON.stringify(label)};
    window.__ORBIT_ANSWERS__=Object.fromEntries(${JSON.stringify(given)}.map(([k,v])=>[k,()=>v]));${read('stub.js')}`);
  await page.goto(base + '/');
  await page.waitForTimeout(900);
  return page;
}
const emit = (page, event, payload) => page.evaluate(([name, body]) => window.__ORBIT_EMIT__(name, body), [event, payload]);
const tab = (page, name) => page.locator('.rail-tabs button', { hasText: name }).click();
async function shot(page, name) {
  // A toast over the panel is a stub that answered wrongly, not a picture of the app.
  const toast = await page.locator('.toast').allInnerTexts();
  if (toast.length) throw Error(`${name}: a notice covers the panel: ${toast.join(' / ')}`);
  await page.mouse.move(0, 0);
  await page.waitForTimeout(350);
  await page.screenshot({ path: path.join(out, `${name}.png`) });
  console.log(`${name}.png`);
}

const shots = {
  async 'new-chat-saved'(context) { const page = await open(context); await tab(page, 'New chat'); return page; },
  async 'new-chat-empty'(context) {
    const page = await open(context, { data: { ...demo, items: [] } });
    await tab(page, 'New chat');
    return page;
  },
  async 'rail-find'(context) {
    const page = await open(context);
    await tab(page, 'Find');
    await page.locator('.search-box textarea').fill('launch');
    return page;
  },
  async 'rail-project'(context) {
    const page = await open(context);
    await tab(page, 'Projects');
    await page.getByText('Launch plan', { exact: true }).first().click();
    return page;
  },
  async 'rail-voice'(context) {
    const page = await open(context);
    await tab(page, 'Find');
    await emit(page, 'voice-status', { ...status, listening: true, phase: 'listening', session: 1, locked: true });
    await emit(page, 'voice:partial-transcript', { session_id: 1, text: 'Orbiter, find the launch checklist in Claude', is_final: false, seq: 1, elapsed_ms: 1800 });
    for (let i = 0; i < 12; i++) { await emit(page, 'voice-level', { session: 1, dbfs: -16 - (i % 4) * 5 }); await page.waitForTimeout(60); }
    return page;
  },
  async 'rail-drive'(context) {
    const page = await open(context);
    await emit(page, 'drive:asked', 'Open Notepad and type a shopping list');
    const step = { session_id: 1, total: 2, countdown_ms: null, escape: true };
    await emit(page, 'drive:action', { ...step, id: 1, step: 1, phase: 'done', description: 'Other · "Notepad" · window "new"\nElement: "application"\nParameters: "Start notepad"\nCommand: "open Notepad"' });
    await emit(page, 'drive:action', { ...step, id: 2, step: 2, phase: 'pending', description: 'Other · "Notepad (4242)" · window "Untitled - Notepad"\nElement: "Text editor"\nParameters: "type \\"Milk, eggs, bread\\""\nCommand: "type \\"Milk, eggs, bread\\""' });
    return page;
  },
  async 'rail-guide'(context) {
    const page = await open(context, { answers: {
      guide_look: { id: 1, app: 'Settings', disclosure: '' },
      guide_start: { id: 1, escape: true, notes: [], text: ['Dark mode is under Personalization. Change two things:'], cues: ['Choose Personalization', 'Open Colors', 'Set “Choose your mode” to Dark'] },
    } });
    await emit(page, 'voice-command', 'guide where do I turn on dark mode');
    await page.locator('#guide-request').fill('Where do I turn on dark mode?');
    await page.getByRole('button', { name: 'Ask Guide' }).click();
    await page.getByRole('button', { name: 'Take one picture' }).click();
    await page.locator('.guide-answer').waitFor();
    return page;
  },
  async 'first-run'(context) {
    await open(context);
    const page = await open(context, { view: { width: 860, height: 760 }, label: 'settings' });
    await page.getByText('Browser & MCP', { exact: true }).first().click();
    return page;
  },
  async 'link-panel'(context) {
    const page = await context.newPage();
    page.on('pageerror', error => { throw Error(`The side panel failed: ${error.message}`); });
    await page.setViewportSize(RAIL);
    await page.addInitScript(linkStub, demo.items);
    await page.goto(`${base}/link/panel.html`);
    await page.locator('#results [role=option]').first().waitFor();
    return page;
  },
};

/** The browser and Orbiter as panel.html sees them: paired, with a chat open in the tab. */
function linkStub(items) {
  const store = { token: 'ab'.repeat(32), port: 41479, queue: [] };
  const area = data => ({
    get: async keys => keys == null ? { ...data } : Object.fromEntries([keys].flat().filter(key => key in data).map(key => [key, data[key]])),
    set: async values => { Object.assign(data, values); },
    remove: async key => { delete data[key]; },
  });
  const never = { addListener() {} };
  globalThis.chrome = {
    storage: { local: area(store), session: area({}), onChanged: never },
    permissions: { contains: async () => true, request: async () => true },
    tabs: { query: async () => [{ url: 'https://claude.ai/chat/demo00099', title: 'Launch retro, what we would change' }], create: async () => ({}), getCurrent: async () => undefined, onActivated: never, onUpdated: never },
    windows: { getCurrent: async () => ({ id: 1 }) },
    runtime: { getURL: name => name, onMessage: never, sendMessage: async () => ({}) },
  };
  const load = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const url = new URL(typeof input === 'string' ? input : input.url ?? input, location.href);
    if (url.port !== '41479') {
      if (url.hostname === '127.0.0.1' && url.origin !== location.origin) throw TypeError('Nothing listens there.');
      return load(input, init);
    }
    const json = body => new Response(JSON.stringify(body), { headers: { 'Content-Type': 'application/json' } });
    if (url.pathname === '/health') return json({ orbit: true });
    if (url.pathname === '/apps') return json({ apps: { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true } });
    if (url.pathname === '/search') return json({ matches: items, total: items.length });
    if (url.pathname === '/renames') return json({ renames: [] });
    return json({});
  };
}

const wanted = Object.entries(shots).filter(([name]) => !only.length || only.includes(name));
const results = await Promise.allSettled(wanted.map(async ([name, take]) => {
  const context = await browser.newContext({ deviceScaleFactor: 2, viewport: RAIL, colorScheme: 'dark' });
  context.setDefaultTimeout(8000);
  await shot(await take(context), name);
}));
const failed = results.flatMap((result, i) => result.status === 'rejected' ? [`${wanted[i][0]}: ${result.reason.message}`] : []);
// The lead picture is three of the shots above, side by side.
if (!failed.length && (!only.length || only.includes('hero'))) {
  const page = await browser.newPage({ viewport: { width: 1360, height: 860 }, deviceScaleFactor: 1.5 });
  await page.setContent(`<style>body{margin:0;height:860px;display:flex;gap:36px;align-items:center;justify-content:center;
    background:radial-gradient(circle at 20% 0,#2c5a58,transparent 55%),radial-gradient(circle at 90% 100%,#3b3f6b,transparent 55%),#0c1216}
    img{width:400px;border-radius:12px;border:1px solid #ffffff24;box-shadow:0 24px 60px #000a}</style>
    ${['rail-find', 'rail-voice', 'rail-drive'].map(name => `<img src="${base}/shots/${name}.png">`).join('')}`);
  await page.waitForFunction(() => [...document.images].every(image => image.complete && image.naturalWidth));
  await page.screenshot({ path: path.join(out, 'hero.png') });
  console.log('hero.png');
}
await browser.close();
server.close();
if (failed.length) throw Error(failed.join('\n'));
