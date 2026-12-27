import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync, mkdtempSync, writeFileSync } from 'node:fs';
import { readSource } from './_source.mjs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { place } from '../src/placement.mjs';
import { chromeHandoff, drawerRequest, findSpellings, parseCommand, routeCommand, NO_SAVED_CHATS, NOT_A_COMMAND, drawerHeight, nothingNamed, saysOnlyAName, SCREEN_CONTROL_OFF, voiceFrame } from '../src/voice-routing.mjs';
import { CONSENT_ALLOW, CONSENT_DENY, CONSENT_BODY, CONSENT_TITLE, plainError } from '../src/voice-ui.mjs';

test('the window parses the shared fixture exactly as Rust does', () => {
  const rows = JSON.parse(readSource(new URL('./fixtures/voice-grammar.json', import.meta.url)));
  assert.ok(rows.length > 60);
  for (const { said, command } of rows) assert.deepEqual(parseCommand(said), command, said);
});

test('the window says the same refusals as Rust, and the pill does not reword them', () => {
  const rust = readSource(new URL('../src-tauri/src/voice/intent.rs', import.meta.url));
  for (const line of [NO_SAVED_CHATS, SCREEN_CONTROL_OFF, NOT_A_COMMAND]) {
    assert.ok(rust.includes(`"${line}"`), line);
    assert.equal(plainError(line), line);
  }
});

test('widget searches stay local, and an unqualified one searches every kind', () => {
  assert.deepEqual(routeCommand('find chat on claude on GTM'), {kind:'local',scope:'chat',provider:'claude',query:'GTM'});
  assert.deepEqual(routeCommand('find project on grokbot on GTM'), {kind:'local',scope:'project',provider:'grok',query:'GTM'});
  assert.deepEqual(routeCommand('Roadmap Helper'), {kind:'local',scope:'all',provider:'all',query:'Roadmap Helper'});
  assert.deepEqual(routeCommand('find dot projects in ChatGPT.'), {kind:'local',scope:'all',provider:'chatgpt',query:'.projects'});
  assert.equal(routeCommand('find chat nonexistent', true).kind, 'local');
  assert.equal(routeCommand('do it in Chrome').kind, 'drive');
});

test('a kind after "in" picks the tab, whichever verb asked', () => {
  for (const verb of ['find', 'search', 'look for', 'look up', 'show me', 'show']) {
    for (const [kind, scope] of [['chats','chat'],['my projects','project'],['saved bots','bot']]) {
      assert.deepEqual(routeCommand(`${verb} gtd in ${kind}`), {kind:'local',scope,provider:'all',query:'gtd',strict:true}, `${verb} ${kind}`);
    }
    assert.deepEqual(routeCommand(`${verb} gtd`), {kind:'local',scope:'all',provider:'all',query:'gtd'}, verb);
  }
  assert.deepEqual(routeCommand('look for gtd in claude chats'), {kind:'local',scope:'chat',provider:'claude',query:'gtd',strict:true});
});

test('an instruction no verb claims is told apart from a search', () => {
  for (const text of ['calculate 5x5 in calculator', 'Orbiter, calculate 5x5 in calculator', 'Roadmap Helper']) {
    assert.equal(saysOnlyAName(text), true, text);
  }
  for (const text of ['find calculator', 'look for gtd in chats', 'show me pricing']) assert.equal(saysOnlyAName(text), false, text);
  assert.match(nothingNamed('calculate 5x5 in calculator'), /Nothing saved matches “calculate 5x5 in calculator”.*app, say open and its name.*Drive/);
});

test('no refusal says that Orbiter cannot use apps, or lists only the saved-chat verbs', () => {
  for (const line of [NOT_A_COMMAND, nothingNamed('add a cube in Blender')]) {
    assert.doesNotMatch(line, /can't run other apps|find, open, ask or new chat/);
    assert.match(line, /\bapp\b.*Drive/);
  }
});

test('a request for an app goes to Rust, which knows the installed ones, unless Drive is open', () => {
  for (const text of ['switch to Slack', 'launch Blender', 'Orbiter, please launch Notepad and type hello',
    'open Blender then press R', 'start Notepad then type hello']) {
    assert.deepEqual(routeCommand(text), {kind:'run'}, text);
    assert.equal(routeCommand(text, false, true).kind, 'drive', text);
  }
  for (const text of ['open Blender to add a cube', 'open Notepad and type hello']) assert.deepEqual(routeCommand(text), {kind:'run'}, text);
  assert.equal(routeCommand('focus group notes').kind, 'local');
});

test('open, ask and new chat go to Rust, which has the index', () => {
  for (const text of ['open my GTM chat', 'open project Apollo', 'open dot projects in ChatGPT.', 'hey orbit, open .inbox',
    'open Notepad', 'ask Roadmap Helper to plan', 'new chat in Claude',
    'open my GTM chat in Chrome', 'open my GTM chat in Firefox', 'open project Apollo using Edge']) {
    assert.deepEqual(routeCommand(text), {kind:'run'}, text);
  }
});

test('only escalate on explicit request or repeated ambiguity', () => {
  assert.equal(routeCommand('').kind, 'idle');
  assert.equal(routeCommand('Orbiter').kind, 'idle');
  assert.equal(routeCommand('find chat').kind, 'clarify');
  assert.equal(routeCommand('find chat', true).kind, 'guide');
  assert.equal(routeCommand('guide me').kind, 'guide');
  assert.equal(routeCommand('drive').kind, 'drive');
  assert.equal(routeCommand('open Claude in Chrome').kind, 'drive');
});

test('commands that act on the screen need Drive open', () => {
  for (const text of ['export CSV','send a message','click OK','delete this','pay Alice','orbit, type hello','find chat GTM then export']) {
    assert.deepEqual(routeCommand(text), {kind:'blocked', message:SCREEN_CONTROL_OFF}, text);
    assert.equal(routeCommand(text, false, true).kind, 'drive', text);
  }
});

test('a literal dot or a kind in the title is tried after the usual reading', () => {
  assert.deepEqual(findSpellings('GTM', 'all'), [{query:'GTM', scope:'all'}]);
  assert.deepEqual(findSpellings('.matrix', 'project'), [
    {query:'.matrix', scope:'project'}, {query:'dot matrix', scope:'project'}, {query:'.matrix project', scope:'all'},
  ]);
});

test('a kind said after "in" is not retried in the others, and a bare kind is', () => {
  const tries = said => {
    const { query, scope, strict } = routeCommand(said);
    return findSpellings(query, scope, strict);
  };
  assert.deepEqual(tries('look for Apollo in projects'), [{query:'Apollo', scope:'project'}]);
  assert.deepEqual(tries('look for Apollo project'), [{query:'Apollo', scope:'project'}, {query:'Apollo project', scope:'all'}]);
  assert.deepEqual(tries('look for dot matrix in projects'), [{query:'.matrix', scope:'project'}, {query:'dot matrix', scope:'project'}]);
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.ok(app.includes('findSpellings(words,target,strict)'), 'the window drops the strict kind');
});

test('All tools without a default requires a provider choice before Chrome review', async t => {
  const { createServer } = await import('vite');
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const server = await createServer({
    configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }, esbuild: { jsx: 'automatic' },
  });
  t.after(() => server.close());
  const { ChromeReview } = await server.ssrLoadModule('/src/VoiceDrawer.tsx');
  const render = provider => renderToStaticMarkup(createElement(ChromeReview, { provider }));
  const request = drawerRequest('Do it in Chrome', { query: 'Gemini migration', filter: 'all', preferred: '' });
  const picker = render(request.provider);
  assert.match(picker, /Choose a provider/);
  for (const name of ['Claude','ChatGPT','Grok','Gemini','Copilot']) assert.ok(picker.includes(name));
  assert.doesNotMatch(picker, /Review opening/);
  assert.match(render('chatgpt'), /Review opening ChatGPT in Chrome/);
});

test('search text cannot override the chosen provider or browser', () => {
  const context = { query: 'Gemini migration to Firefox', filter: 'claude', preferred: 'grok' };
  assert.deepEqual(drawerRequest('do it in Chrome', context), {
    browser: 'Chrome', provider: 'claude', text: 'Gemini migration to Firefox · do it in Chrome',
  });
  assert.equal(drawerRequest('Do it in Chrome', {...context, filter:'all'}).provider, 'grok');
  assert.equal(drawerRequest('open ChatGPT in Chrome', context).provider, 'chatgpt');
});

test('only a request for a provider page is handed to Chrome', () => {
  for (const text of ['open Claude in Chrome', 'Do it in Chrome', 'do it in Google Chrome.', 'open my GTM chat in Chrome', 'please open ChatGPT in chrome, please']) {
    assert.equal(chromeHandoff(text), true, text);
  }
  for (const text of ['open Chrome', 'launch Google Chrome', 'switch to Chrome', 'focus Chrome', 'open Chrome and type hello', 'open Gmail in Chrome', 'open Claude in Chrome and type hello', 'open Claude in Firefox', '']) {
    assert.equal(chromeHandoff(text), false, text);
  }
});

test('a pending clarification accepts a scope and name, otherwise the name stays literal', () => {
  for (const scope of ['chat', 'project', 'bot']) {
    assert.deepEqual(routeCommand(scope + ' Apollo', true), {kind:'local', scope, query:'Apollo', provider:'all'});
  }
  assert.deepEqual(routeCommand('project Apollo'), {kind:'local', scope:'all', query:'project Apollo', provider:'all'});
});

test('growth preserves horizontal coordinates, raises the drawer, and flips near the top', () => {
  for (const expanded of [false,true]) {
    const frame = (top,extra) => place({
      area:{left:0,right:1500,top:0,bottom:1200},anchor:{cx:500,top},stage:126,expanded,preferAbove:true,
      ...voiceFrame(expanded ? {width:620,height:540} : {width:318,height:205},extra,1200),
    });
    const idle=frame(800,0), live=frame(800,drawerHeight(true,true));
    assert.equal(live.x,idle.x);
    assert.equal(live.y,idle.y-32);
    assert.equal(live.height,idle.height+32);
    assert.equal(frame(5,32).above,false);
    // Only the robot's window grows, and only for the drawer.
    assert.deepEqual([drawerHeight(true,false),drawerHeight(false,true),drawerHeight(false,false)],[0,0,0]);
  }
});

const chrome = ['chromium-headless-shell','chromium','google-chrome'].find(name => !spawnSync('which',[name]).status);
const barsMarkup = phase => `<span class="voice-bars" aria-hidden="true" data-voice="${phase}">${[0.62,0.86,1,0.8,0.58].map((w,i)=>`<i style="--w:${w};--i:${i}"><span></span></i>`).join('')}</span>`;
const rowMarkup = (phase, text) => `<div class="voice-row"><b>In Orbiter</b>${phase?barsMarkup(phase):''}<div role="status">${text}</div><button aria-label="Expand Voice">↗</button><button>Stop</button></div>`;

test('318×205 consent and pill controls fit at rest and while capturing', {skip:!chrome}, () => {
  const dir=mkdtempSync(join(tmpdir(),'voice-layout-'));
  const file=join(dir,'layout.html');
  const css=['voice-ui','styles'].map(name=>readFileSync(new URL('../src/'+name+'.css',import.meta.url),'utf8').replace(/\r\n/g, '\n')).join('\n');
  const fixture=`<!doctype html><meta charset="utf-8"><style>${css}</style>
    <div class="app native compact"><main class="companion collapsed above">
    <nav class="pill" style="--row-height:0px">${['Voice','New chat','Find','Projects'].map(name=>'<button><svg height="17"></svg><span>'+name+'</span></button>').join('')}</nav></main>
    <section class="voice-consent"><h2>${CONSENT_TITLE}</h2><p>${CONSENT_BODY}</p>
      <div class="voice-consent-actions"><button class="outline-button">${CONSENT_DENY}</button><button class="primary-button">${CONSENT_ALLOW}</button></div>
    </section></div><script>
    const rect = el=>el.getBoundingClientRect();
    const pill=document.querySelector('.pill');
    const companion=document.querySelector('.companion');
    const fits=el=>rect(el).left>=0&&rect(el).right<=318&&rect(el).top>=0&&rect(el).bottom<=205&&rect(el).height>0&&el.scrollWidth<=el.clientWidth+1&&el.scrollHeight<=el.clientHeight+1;
    const inside=[...document.querySelectorAll('h2,p,button,.pill span')].every(fits);
    const buttons=()=>[...pill.querySelectorAll(':scope > button')];
    const positions=()=>buttons().map(el=>rect(el).left);
    const before=positions(), box=rect(pill);
    pill.style.setProperty('--row-height','52px');
    companion.dataset.voice='listening';
    document.documentElement.style.setProperty('--voice-level','0.7');
    ['--voice-bar-0','--voice-bar-1','--voice-bar-2','--voice-bar-3','--voice-bar-4'].forEach((name,i)=>document.documentElement.style.setProperty(name, String(0.35+i*0.1)));
    pill.insertAdjacentHTML('beforeend', ${JSON.stringify(rowMarkup('listening', 'Listening…'))});
    const after=rect(pill);
    const row=pill.querySelector('.voice-row');
    const bars=row.querySelector('.voice-bars');
    const rowFits=rect(row).left>=rect(pill).left&&rect(row).right<=rect(pill).right&&rect(row).height===52&&row.scrollWidth<=row.clientWidth+1;
    const barsFit=!!bars&&bars.getAttribute('aria-hidden')==='true'&&bars.querySelectorAll('i').length===5&&rect(bars).width<=24&&rect(bars).height<=18;
    parent.document.body.dataset.result=JSON.stringify([innerWidth,innerHeight,inside,after.width===box.width,after.height-box.height,JSON.stringify(before)===JSON.stringify(positions()),rowFits,barsFit,after.width<=300]);
    </script>`;
  // Fix the inner viewport even when the browser enforces a larger outer minimum.
  writeFileSync(file,`<!doctype html><iframe width="318" height="205"></iframe>
    <script>const doc=document.querySelector('iframe').contentDocument;
    doc.open();doc.write(${JSON.stringify(fixture).replaceAll('<','\\u003c')});doc.close();</script>`);
  const run=spawnSync(chrome,['--headless','--no-sandbox','--disable-gpu','--disable-dev-shm-usage','--no-first-run','--user-data-dir='+dir+'/profile','--window-size=800,600','--dump-dom','file://'+file],{encoding:'utf8',timeout:90000});
  assert.equal(run.status,0,run.stderr);
  assert.match(run.stdout.match(/data-result="[^"]+"/)?.[0] || '',/data-result="\[318,205,true,true,52,true,true,true,true\]"/);
});

test('voice-row sound bars show while listening and transcribing, and stay hidden when idle', {skip:!chrome}, () => {
  const dir=mkdtempSync(join(tmpdir(),'voice-bars-'));
  const file=join(dir,'bars.html');
  const css=['voice-ui','styles'].map(name=>readFileSync(new URL('../src/'+name+'.css',import.meta.url),'utf8').replace(/\r\n/g, '\n')).join('\n');
  const pill = (phase, row) => `<main class="companion collapsed"${phase?` data-voice="${phase}"`:''}><nav class="pill" style="--row-height:${row?52:0}px">${['Voice','New chat','Find','Projects'].map(name=>'<button><svg height="17"></svg><span>'+name+'</span></button>').join('')}${row||''}</nav></main>`;
  const fixture=`<!doctype html><meta charset="utf-8"><style>${css}</style>
    <div class="app native compact" id="idle">${pill('', '')}</div>
    <div class="app native compact" id="listening">${pill('listening', rowMarkup('listening', 'Listening…'))}</div>
    <div class="app native compact" id="transcribing">${pill('transcribing', rowMarkup('transcribing', 'Transcribing…'))}</div>
    <script>
    const rect = el=>el.getBoundingClientRect();
    const idle=document.querySelector('#idle .voice-bars');
    const live=document.querySelector('#listening .voice-bars');
    const busy=document.querySelector('#transcribing .voice-bars');
    document.documentElement.style.setProperty('--voice-level','0');
    ['--voice-bar-0','--voice-bar-1','--voice-bar-2','--voice-bar-3','--voice-bar-4'].forEach(name=>document.documentElement.style.setProperty(name,'0.2'));
    const quiet=rect(live.querySelector('i:nth-child(3) span')).height;
    ['--voice-bar-0','--voice-bar-1','--voice-bar-2','--voice-bar-3','--voice-bar-4'].forEach(name=>document.documentElement.style.setProperty(name,'0.92'));
    const loud=rect(live.querySelector('i:nth-child(3) span')).height;
    const liveRow=document.querySelector('#listening .voice-row');
    const busyRow=document.querySelector('#transcribing .voice-row');
    parent.document.body.dataset.result=JSON.stringify([
      idle===null,
      live.getAttribute('aria-hidden')==='true' && live.querySelectorAll('i').length===5,
      busy.getAttribute('aria-hidden')==='true' && busy.dataset.voice==='transcribing' && busy.querySelectorAll('i').length===5,
      quiet>1 && loud>quiet+2,
      liveRow.scrollWidth<=liveRow.clientWidth+1 && busyRow.scrollWidth<=busyRow.clientWidth+1,
      document.querySelector('#listening .voice-row [role=status]').textContent==='Listening…'
    ]);
    </script>`;
  writeFileSync(file,`<!doctype html><iframe width="318" height="240"></iframe>
    <script>const doc=document.querySelector('iframe').contentDocument;
    doc.open();doc.write(${JSON.stringify(fixture).replaceAll('<','\\u003c')});doc.close();</script>`);
  const run=spawnSync(chrome,['--headless','--no-sandbox','--disable-gpu','--disable-dev-shm-usage','--no-first-run','--user-data-dir='+dir+'/profile','--window-size=800,600','--dump-dom','file://'+file],{encoding:'utf8',timeout:90000});
  assert.equal(run.status,0,run.stderr);
  assert.match(run.stdout.match(/data-result="[^"]+"/)?.[0] || '',/data-result="\[true,true,true,true,true,true\]"/);
});

test('Drive starts from an explicit button and shows risk only while a step waits', async t => {
  const { createServer } = await import('vite');
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const server = await createServer({
    configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }, esbuild: { jsx: 'automatic' },
  });
  t.after(() => server.close());
  const { DriveStart } = await server.ssrLoadModule('/src/VoiceDrawer.tsx');
  const { DriveLog } = await server.ssrLoadModule('/src/DriveLog.tsx');
  const start = text => renderToStaticMarkup(createElement(DriveStart, { text, change() {}, start() {} }));
  assert.match(start('  '), /type="submit"[^>]*disabled/);
  assert.doesNotMatch(start('open Notepad'), /disabled/);
  assert.match(start('open Notepad'), /open Notepad<\/textarea>/);
  const log = phase => renderToStaticMarkup(createElement(DriveLog, { log: [{
    id: 1, session_id: 1, phase, step: 2, total: 0, countdown_ms: null, description: 'click 1 2', risk: 'This may send something.',
  }] }));
  assert.match(log('pending'), /This may send something\..*Step 2 · pending.*Deny.*Approve/s);
  assert.doesNotMatch(log('executing'), /This may send|Approve/);
  // Escape outside Orbiter is promised only where something is listening for it.
  assert.doesNotMatch(log('pending'), /Esc twice to stop/);
  assert.match(log('pending'), /Cancel stops Drive/);
  assert.match(renderToStaticMarkup(createElement(DriveLog, { log: [{
    id: 1, session_id: 1, phase: 'pending', countdown_ms: null, description: 'open Notepad', escape: true,
  }] })), /Esc twice to stop/);
});
