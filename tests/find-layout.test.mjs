import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { MIN } from '../src/footprint.mjs';

const chrome = ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser']
  .map(name => spawnSync('which', [name], { encoding: 'utf8' }))
  .find(result => result.status === 0)?.stdout.trim();

function fixture(css) {
  const rows = Array.from({ length: 24 }, (_, i) =>
    `<div class="result-row"><button class="result-main"><span class="item-icon chat"></span><span><strong>Saved chat ${i}</strong><small>Claude · Saved chat</small></span></button></div>`
  ).join('');
  return `<!doctype html><html><head><meta charset="utf-8"><style>${css}
html,body{margin:0;overflow:hidden;background:#10171c}
</style></head><body>
<div class="app native compact tiny" id="app">
  <main class="companion expanded">
    <div class="robot-stage"><button class="robot-button"><span class="robot-glyph">◉</span></button></div>
    <nav class="pill open"><button>New chat</button><button class="selected">Find</button><button>Projects</button></nav>
    <section class="panel">
      <div class="panel-heading"><div><div class="eyebrow">PICK UP WHERE YOU LEFT OFF</div><h2>Find your work.</h2></div><button class="icon-button">–</button></div>
      <div class="panel-body">
        <div class="search-box"><textarea rows="1" placeholder="Search"></textarea></div>
        <p class="prime-hint" id="prime-hint" hidden>The text after &gt; is typed into the chat, not sent. Enter uses the first result. Shift+Enter adds a line.</p>
        <div class="scope-switch"><button class="active">All</button><button>Chats</button><button>Projects</button><button>Bots</button></div>
        <div class="scope-switch"><button class="active">Recent</button><button>Alphabetical</button></div>
        <div class="section-label">SAVED WORK <span>24</span></div>
        <div class="results">${rows}</div>
        <div class="panel-tail">
          <div class="account-note">Searches saved links.</div>
          <div class="apps-section"><div class="section-label">APPS</div>
            <div class="filters" role="group" aria-label="Apps">
              <button class="active">All tools</button>
              <button>Claude</button><button>ChatGPT</button><button>Gemini</button><button>Grok</button><button>Copilot</button>
            </div>
          </div>
        </div>
      </div>
      <footer class="panel-footer"><span>LOCAL WORKSPACE</span><span>24 saved</span></footer>
    </section>
  </main>
</div>
<script>
const cases = [
  { cls: 'app native compact tiny', w: ${MIN.width}, h: ${MIN.height} },
  { cls: 'app native compact tiny', w: ${MIN.width}, h: ${MIN.height}, primeHint: true },
  { cls: 'app native compact tiny', w: ${MIN.width}, h: 460 },
  { cls: 'app native compact', w: 386, h: 621 },
  { cls: 'app native', w: 620, h: 540 },
  { cls: 'app native', w: 510, h: 820 },
];
const app = document.getElementById('app');
const hint = document.getElementById('prime-hint');
const body = document.querySelector('.panel-body');
const inView = (el, box) => {
  const r = el.getBoundingClientRect();
  return r.height > 0 && r.bottom > box.top + 1 && r.top < box.bottom - 1;
};
const report = cases.map(c => {
  hint.hidden = !c.primeHint;
  body.scrollTop = 0;
  app.className = c.cls;
  app.style.width = c.w + 'px';
  app.style.height = c.h + 'px';
  document.documentElement.style.width = c.w + 'px';
  document.documentElement.style.height = c.h + 'px';
  document.body.style.width = c.w + 'px';
  document.body.style.height = c.h + 'px';
  void app.offsetHeight;
  const appsEl = document.querySelector('.apps-section');
  const resultsEl = document.querySelector('.results');
  const panel = document.querySelector('.panel').getBoundingClientRect();
  const bodyBox = body.getBoundingClientRect();
  const apps = appsEl.getBoundingClientRect();
  const results = resultsEl.getBoundingClientRect();
  const visible = apps.height > 0 && apps.top >= 0 && apps.bottom <= c.h + 1 && apps.bottom <= panel.bottom + 1;
  const rowEl = document.querySelector('.result-row');
  rowEl.scrollIntoView({ block: 'nearest' });
  body.scrollTop = Math.max(body.scrollTop, rowEl.offsetTop - body.offsetTop);
  const rowBox = rowEl.getBoundingClientRect();
  const hit = document.elementFromPoint(rowBox.left + 8, rowBox.top + 8);
  const resultsReachable = rowBox.height > 0 && !!(hit && rowEl.contains(hit));
  appsEl.scrollIntoView({ block: 'nearest' });
  const appsBox = appsEl.getBoundingClientRect();
  const appsHit = document.elementFromPoint(appsBox.left + 8, appsBox.top + 8);
  const appsReachable = appsBox.height > 0 && !!(appsHit && appsEl.contains(appsHit));
  body.scrollTop = 0;
  return {
    ...c,
    appsTop: apps.top, appsBottom: apps.bottom, appsHeight: apps.height,
    resultsHeight: results.height,
    panelBottom: panel.bottom,
    visible,
    appsReachable,
    resultsReachable,
  };
});
const pre = document.createElement('pre');
pre.id = 'report';
pre.textContent = JSON.stringify(report);
document.body.appendChild(pre);
</script></body></html>`;
}

test('Apps chips stay visible in the default Find layout', { skip: !chrome }, () => {
  const dir = mkdtempSync(join(tmpdir(), 'orbiter-find-layout-'));
  const file = join(dir, 'find.html');
  writeFileSync(file, fixture(readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8')));
  const dumped = spawnSync(chrome, [
    `--user-data-dir=${dir}/profile`, '--no-first-run', '--disable-background-networking', '--headless=new', '--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage',
    '--window-size=900,900', '--dump-dom', `file://${file}`,
  ], { encoding: 'utf8', timeout: 90000 });
  assert.equal(dumped.status, 0, dumped.stderr || dumped.stdout);
  const match = dumped.stdout.match(/<pre id="report">([^<]*)<\/pre>/);
  assert.ok(match, 'headless Chrome did not write the layout report');
  const report = JSON.parse(match[1].replace(/&quot;/g, '"').replace(/&amp;/g, '&'));
  for (const row of report) {
    const label = `${row.w}x${row.h}${row.primeHint ? ' with prime-hint' : ''}`;
    assert.equal(row.appsReachable, true, `${label} left Apps unreachable`);
    assert.equal(row.resultsReachable, true, `${label} left the saved list unreachable`);
    assert.ok(row.appsHeight > 20, `${label} collapsed the Apps chips`);
    if (row.primeHint) continue;
    assert.equal(row.visible, true, `${label} hid Apps (bottom ${row.appsBottom}, panel ${row.panelBottom})`);
    assert.ok(row.resultsHeight >= 24, `${label} left the saved list with ${row.resultsHeight}px`);
  }
});
