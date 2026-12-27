import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { readSource } from './_source.mjs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { DESIGN, MIN, monitorFootprint } from '../src/footprint.mjs';
import { RAIL_WIDTH } from '../browser-extension/rail.js';
import { screenKey } from '../src/settings-frame.mjs';

const chrome = ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser']
  .map(name => spawnSync('which', [name], { encoding: 'utf8' }))
  .find(result => result.status === 0)?.stdout.trim();
const read = path => readSource(new URL(path, import.meta.url));

const icon = size => `<svg width="${size}" height="${size}" viewBox="0 0 24 24"></svg>`;
const wide = text => `<span class="wide-label">${text}</span>`;

/** The Find panel as App.tsx draws it. The markup test below keeps the two in step. */
function find({ cls, prime, empty }) {
  const rows = Array.from({ length: 24 }, (_, i) =>
    `<div class="result-row"><button class="result-main"><span class="item-icon chat">${icon(18)}</span><span><strong>Saved chat ${i} with a title long enough that it has to be cut short somewhere in the row</strong><small>${icon(11)}<span>Claude · Edge · A note that is also long</span></small></span><span class="browser-mark source-mark">${icon(12)}</span>${icon(16)}</button><button class="icon-button">${icon(14)}</button><button class="icon-button delete">${icon(14)}</button></div>`
  ).join('');
  const none = `<div class="empty"><span class="empty-icon">${icon(26)}</span><strong>Nothing matches yet.</strong><button class="outline-button">Do it in Chrome</button><p>Try a different name or tool.</p></div>`;
  return `<!doctype html><html><head><meta charset="utf-8"><style>${read('../src/ui/tokens.css')}${read('../browser-extension/rail.css')}${read('../src/voice-ui.css')}${read('../src/styles.css').replace(/@import[^;]+;/g, '')}
*{animation:none!important}</style></head><body><div class="${cls}">
  <main class="companion expanded">
    ${cls.includes(' rail') ? `<header class="rail-header">${icon(22)}<strong>Orbiter</strong><span class="rail-actions"><button class="icon-button rail-side">${icon(16)}</button><button class="icon-button">${icon(16)}</button><button class="icon-button rail-hide">${icon(16)}</button></span></header>` : '<div class="robot-stage"><button class="robot-button"></button></div>'}
    <nav class="pill open${cls.includes(' rail') ? ' rail-tabs' : ''}" style="--row-height:0px"><button class="pill-mic rail-tab"><span>Voice</span></button><button class="rail-tab"><span>New chat</span></button><button class="rail-tab selected" aria-current="page"><span>Find</span></button><button class="rail-tab"><span>Projects</span></button></nav>
    <section class="panel list-panel">
      <div class="panel-body">
        <div class="find-row"><div class="search-box">${icon(18)}<textarea rows="1" placeholder="Search, then > and a prompt"></textarea><span class="result-count">593${wide(' of 1448')}</span><button class="icon-button">${icon(14)}</button></div>${cls.includes(' rail') ? '' : `<button class="icon-button">${icon(15)}</button>`}</div>
        ${prime ? `<p class="prime-hint">Enter types it into the first result, not sent.${wide(' Shift+Enter adds a line.')}</p>` : ''}
        <div class="find-bar"><div class="scope-switch"><button class="active">All</button><button>Chats</button><button>Projects</button><button>Bots</button></div><div class="find-tools"><div class="scope-switch sort-switch"><button class="active">${icon(13)}${wide('Recent')}</button><button>${icon(13)}${wide('A–Z')}</button></div><button class="find-add">${icon(13)}${wide('Save chat')}</button></div></div>
        <div class="results">${empty ? none : rows}</div>
      </div>
      <footer class="panel-footer${cls.includes(' rail') ? ' rail-footer' : ''}"><div class="apps-section"><div class="filters"><button class="active">All tools</button>${['Claude', 'ChatGPT', 'Grok', 'Gemini', 'Copilot'].map(name => `<button>${icon(12)}${wide(name)}</button>`).join('')}</div></div><span>${cls.includes(' rail') ? '' : '<button>Settings</button>'}</span></footer>
    </section>
  </main></div></body></html>`;
}

const tiny = 'app native compact tiny', docked = 'app native compact rail';
// The class App gives a window that was resized to `open` on a screen with room for the design size.
const resized = open => {
  const monitor = { name: 'desk', position: { x: 0, y: 0 }, scaleFactor: 1, workArea: { size: { width: 1440, height: 860 } } };
  const { layout } = monitorFootprint(monitor, true, { getItem: key => key === screenKey(monitor, 'open') ? JSON.stringify(open) : null });
  return { normal: 'app native', compact: 'app native compact', tiny }[layout];
};
const cases = [
  { name: 'default', cls: 'app native', w: DESIGN.width, h: DESIGN.height, rows: 5 },
  { name: 'default, priming', cls: 'app native', w: DESIGN.width, h: DESIGN.height, prime: true, rows: 4 },
  { name: 'default, no match', cls: 'app native', w: DESIGN.width, h: DESIGN.height, empty: true },
  { name: 'short screen', cls: tiny, w: DESIGN.width, h: 520, rows: 8 },
  { name: 'floor', cls: tiny, w: MIN.width, h: MIN.height, rows: 5 },
  { name: 'floor, priming', cls: tiny, w: MIN.width, h: MIN.height, prime: true, rows: 4 },
  { name: 'floor, no match', cls: tiny, w: MIN.width, h: MIN.height, empty: true },
  { name: 'resized to the floor', cls: resized(MIN), w: MIN.width, h: MIN.height, rows: 5 },
  { name: 'resized short', cls: resized({ width: DESIGN.width, height: MIN.height }), w: DESIGN.width, h: MIN.height, rows: 5 },
  { name: 'expanded', cls: 'app native', w: 510, h: 820, rows: 13 },
  { name: 'rail', cls: `${docked} dock-right`, w: RAIL_WIDTH, h: 1040, rail: true, rows: 24 },
  { name: 'rail on the left', cls: `${docked} dock-left`, w: RAIL_WIDTH, h: 1040, rail: true, rows: 24 },
  { name: 'rail, no match', cls: `${docked} dock-right`, w: RAIL_WIDTH, h: 1040, rail: true, empty: true },
  { name: 'rail on a short screen', cls: `${docked} dock-right`, w: RAIL_WIDTH, h: 728, rail: true, rows: 17 },
  { name: 'rail where the compositor places it', cls: docked, w: RAIL_WIDTH, h: 728, rail: true, rows: 17 },
  { name: 'rail at the floor', cls: `${docked} dock-right`, w: MIN.width, h: MIN.height, rail: true, rows: 6 },
];

const measure = `
const report = [...document.querySelectorAll('iframe')].map(frame => {
  const doc = frame.contentDocument, box = el => el.getBoundingClientRect(), one = s => doc.querySelector(s);
  const panel = box(one('.panel')), list = one('.results'), at = box(list), footer = box(one('.panel-footer')), body = one('.panel-body');
  const rows = [...doc.querySelectorAll('.result-row')];
  const outside = [...doc.querySelectorAll('.panel *')].filter(el => !list.contains(el)).filter(el => {
    const r = box(el);
    return r.width && (r.left < panel.left - .5 || r.right > panel.right + .5 || r.bottom > panel.bottom + .5);
  }).map(el => String(el.className?.baseVal ?? el.className) || el.tagName);
  list.scrollTop = list.scrollHeight;
  const last = rows.length ? box(rows.at(-1)) : null;
  const lastShown = !last || last.bottom <= at.bottom + .5;
  list.scrollTop = 0;
  const first = rows[0] && box(rows[0]);
  return {
    whole: rows.filter(row => box(row).top >= at.top - .5 && box(row).bottom <= at.bottom + .5).length,
    chrome: Math.round(panel.height - at.height), list: at.height, underFooter: at.bottom - footer.top,
    // What the header, the tabs and the panel leave uncovered inside the window's edge.
    bare: Math.round((box(one('.companion')).height - [...one('.companion').children].reduce((sum, el) => sum + box(el).height, 0)) + (one('.app').clientWidth - panel.width) + (one('.app').clientHeight - box(one('.companion')).height)),
    bodyOverflow: body.scrollHeight - body.clientHeight, sideways: list.scrollWidth - list.clientWidth,
    listOverflow: list.scrollHeight - list.clientHeight, lastShown, outside,
    chips: one('.apps-section .filters').scrollWidth - one('.apps-section .filters').clientWidth,
    hit: !first || rows[0].contains(doc.elementFromPoint(first.left + 40, first.top + first.height / 2)),
  };
});
const pre = document.createElement('pre');
pre.id = 'report';
pre.textContent = JSON.stringify(report);
document.body.appendChild(pre);`;

test('Find opens on whole rows, with nothing clipped, at every window size', { skip: !chrome }, () => {
  const dir = mkdtempSync(join(tmpdir(), 'orbiter-find-layout-'));
  const file = join(dir, 'find.html');
  // One frame per window size, so 100vh and the width queries see the window and not the test page.
  const frames = cases.map(c => `<iframe width="${c.w}" height="${c.h}" style="border:0" srcdoc="${find(c).replace(/&/g, '&amp;').replace(/"/g, '&quot;')}"></iframe>`).join('');
  writeFileSync(file, `<!doctype html><meta charset="utf-8"><body>${frames}<script>addEventListener('load',()=>{${measure}})</script></body>`);
  const dumped = spawnSync(chrome, [
    `--user-data-dir=${dir}/profile`, '--no-first-run', '--disable-background-networking', '--headless=new', '--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage',
    '--window-size=1400,5000', '--dump-dom', `file://${file}`,
  ], { encoding: 'utf8', timeout: 90000, maxBuffer: 16 * 1024 * 1024 });
  assert.equal(dumped.status, 0, dumped.stderr || dumped.stdout);
  const match = dumped.stdout.match(/<pre id="report">([^<]*)<\/pre>/);
  assert.ok(match, 'headless Chrome did not write the layout report');
  const report = JSON.parse(match[1].replace(/&quot;/g, '"').replace(/&amp;/g, '&'));
  report.forEach((row, i) => {
    const { name, w, h, rows, empty, rail } = cases[i];
    const label = `${name} (${w}x${h}), ${JSON.stringify(row)}:`;
    assert.deepEqual(row.outside, [], `${label} drew outside the panel`);
    assert.ok(row.underFooter <= 0.5, `${label} the list runs under the footer`);
    assert.ok(row.bodyOverflow <= 0, `${label} the panel body scrolls as well as the list`);
    assert.ok(row.sideways <= 0, `${label} the list scrolls sideways`);
    assert.ok(row.chips <= 0, `${label} the Apps chips do not fit`);
    if (rail) assert.equal(row.bare, 0, `${label} part of the window is not drawn on`);
    if (empty) { assert.ok(row.listOverflow <= 0, `${label} the empty state does not fit`); return; }
    assert.ok(row.whole >= rows, `${label} expected ${rows} whole rows`);
    assert.ok(row.hit && row.lastShown, `${label} a row cannot be reached`);
  });
});

test('the layout fixture has the structure App draws', () => {
  const app = read('../src/App.tsx');
  let from = app.indexOf("list-panel");
  assert.ok(from > 0, 'App.tsx no longer draws .list-panel');
  for (const part of ['find-row', 'search-box', 'result-count', 'prime-hint', 'find-bar', 'scope-switch', 'find-tools', 'scope-switch sort-switch', 'find-add', 'results', 'empty', 'panel-footer', 'apps-section', 'filters']) {
    const next = app.slice(from).search(new RegExp(`className=(?:"${part}"|\\{\`${part}\\$)`)) + from;
    assert.ok(next > from, `App.tsx no longer draws .${part} where the fixture has it`);
    from = next;
  }
});
