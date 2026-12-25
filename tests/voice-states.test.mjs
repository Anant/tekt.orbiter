import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { blendHex, chestLamp, LAMP_OPEN, LAMP_REST, ROBOT_CYAN, voiceLamp, voiceTint } from '../src/glance.mjs';
import {
  BREATHE_BELOW,
  DEFAULT_TALK_HINT,
  DEFAULT_TOGGLE_HINT,
  DENIED_LINE,
  ERROR_HOLD_MS,
  ERROR_LINE,
  ERROR_SHAKE_MS,
  ESC_ESC_WINDOW_MS,
  freshVoice,
  levelOf,
  plainError,
  READY_HOLD_MS,
  READY_RIPPLE_MS,
  reduceVoice,
  smoothLevel,
  TAP_LOCK_MS,
  talkHint,
  VOICE_BAR_FLOOR,
  VOICE_BAR_VARS,
  VOICE_BAR_WEIGHTS,
  VOICE_COLORS,
  paintVoiceBars,
  voiceAttrs,
  voiceBarScales,
  voiceBarsVisible,
  voiceView,
} from '../src/voice-ui.mjs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const listening = (session, extra = {}) => ({ consent: 'granted', phase: 'listening', listening: true, session, error: null, ...extra });
const working = (session) => ({ consent: 'granted', phase: 'working', session, error: null });
const ended = (session, last_stop, extra = {}) => ({ consent: 'granted', phase: null, session, last_stop, error: null, ...extra });

function run(events) {
  return events.reduce((state, event) => reduceVoice(state, event), freshVoice());
}

test('the locked v3 colours, with red kept for errors only', () => {
  assert.deepEqual({ ...VOICE_COLORS }, {
    arming: '#22D3EE',
    listening: '#22D3EE',
    listeningTo: '#9be6d5',
    transcribing: '#A78BFA',
    ready: '#34D399',
    error: '#F87171',
    denied: '#BDD0D1',
    stopped: '#6B7280',
  });
  for (const file of ['../src/voice-ui.css', '../src/voice-ui.mjs', '../src/VoiceChrome.tsx', '../src/App.tsx']) {
    assert.equal(read(file).toLowerCase().includes('#e36b5a'), false, `${file} still uses the retired open-mic red`);
  }
  const css = read('../src/voice-ui.css').replace(/\/\*[\s\S]*?\*\//g, '');
  for (const rule of css.split('}')) {
    if (!/F87171/i.test(rule)) continue;
    assert.match(rule.split('{')[0], /error/, `red outside an error rule: ${rule.trim()}`);
  }
});

test('timings match the spec', () => {
  assert.equal(TAP_LOCK_MS, 250);
  assert.equal(ESC_ESC_WINDOW_MS, 400);
  assert.equal(READY_RIPPLE_MS, 450);
  assert.equal(READY_HOLD_MS, 900);
  assert.equal(ERROR_SHAKE_MS, 320);
  assert.equal(ERROR_HOLD_MS, 2400);
  assert.equal(BREATHE_BELOW, 0.12);
  const css = read('../src/voice-ui.css');
  assert.match(css, /voice-ripple 450ms/);
  assert.match(css, /voice-shake 320ms/);
  assert.equal(read('../src-tauri/src/ptt.rs').includes('pub const TAP_LOCK_MS: u64 = 250;'), true);
});

test('arming, listening, transcribing, ready, then idle', () => {
  let s = reduceVoice(freshVoice(), { type: 'arm', at: 0 });
  assert.equal(s.phase, 'arming');
  s = reduceVoice(s, { type: 'status', status: listening(4), at: 30 });
  assert.equal(s.phase, 'listening');
  assert.equal(s.session, 4);
  s = reduceVoice(s, { type: 'status', status: working(4), at: 900 });
  assert.equal(s.phase, 'transcribing');
  s = reduceVoice(s, { type: 'status', status: ended(4, 'finished', { transcript: 'open the robot project' }), at: 1500 });
  assert.equal(s.phase, 'ready');
  assert.equal(s.transcript, 'open the robot project');
  assert.equal(s.until, 1500 + READY_HOLD_MS);
  assert.equal(reduceVoice(s, { type: 'tick', at: 1500 + READY_HOLD_MS - 1 }).phase, 'ready');
  const idle = reduceVoice(s, { type: 'tick', at: 1500 + READY_HOLD_MS });
  assert.equal(idle.phase, 'idle');
  assert.equal(idle.transcript, '');
});

test('a late event from a finished session cannot repaint it', () => {
  let s = run([
    { type: 'arm', at: 0 },
    { type: 'status', status: listening(7), at: 10 },
    { type: 'status', status: ended(7, 'finished'), at: 500 },
  ]);
  assert.equal(s.phase, 'ready');
  const late = reduceVoice(s, { type: 'status', status: listening(7), at: 600 });
  assert.equal(late, s);
  const lateWork = reduceVoice(s, { type: 'status', status: working(7), at: 610 });
  assert.equal(lateWork, s);
  const next = reduceVoice(s, { type: 'status', status: listening(8), at: 700 });
  assert.equal(next.phase, 'listening');
  assert.equal(next.session, 8);
});

test('Esc-Esc stops gray, then idle, and the stop status does not turn it into an error', () => {
  let s = run([{ type: 'arm', at: 0 }, { type: 'status', status: listening(2), at: 10 }]);
  s = reduceVoice(s, { type: 'stop', at: 100 });
  assert.equal(s.phase, 'stopped');
  s = reduceVoice(s, { type: 'status', status: ended(2, 'indicator'), at: 120 });
  assert.equal(s.phase, 'stopped');
  assert.equal(reduceVoice(s, { type: 'tick', at: 100 + 10_000 }).phase, 'idle');
  assert.equal(reduceVoice(freshVoice(), { type: 'stop', at: 0 }).phase, 'idle');
});

test('errors hold red for 2.4 s with a plain sentence and keep the reason in the tooltip', () => {
  const s = run([
    { type: 'arm', at: 0 },
    { type: 'status', status: ended(3, { failed: 'microphone: Backend("x")' }, { error: 'microphone: Backend("x")' }), at: 20, settled: true },
  ]);
  assert.equal(s.phase, 'error');
  assert.equal(s.until, 20 + ERROR_HOLD_MS);
  const copied = 'Focus moved, so the dictation was copied. Paste it with Ctrl+V.';
  assert.ok(run([{ type: 'status', status: ended(3, 'focus_moved', { error: copied }), at: 0, settled: true }]).until >= 3500);
  const view = voiceView(s);
  assert.equal(view.color, '#F87171');
  assert.equal(view.line, 'The microphone did not open. Check that one is connected.');
  assert.match(view.title, /Backend/);
  assert.equal(plainError('no speech was heard'), ERROR_LINE);
  assert.equal(ERROR_LINE, "Didn't catch that. Hold the key and try again.");
  assert.equal(plainError('transcribing took longer than 8 s'), 'That took too long. Hold the key and try again.');
  assert.equal(plainError('speech recognition: speech recognition is not installed yet'), 'Speech recognition is not installed yet.');
  const failedStt = run([
    { type: 'status', status: listening(5), at: 0 },
    { type: 'status', status: working(5), at: 10 },
    { type: 'status', status: ended(5, { failed: 'Missing' }, { error: 'speech recognition failed: x' }), at: 20 },
  ]);
  assert.equal(failedStt.phase, 'error');
});

test('a refusal written as a sentence is shown, and an adapter failure is not', () => {
  for (const line of ["'yahoo' is not a known service.", "'Audio busy consent' has no saved link.",
    'Say find and then what to look for.', 'Voice is turned off. Turn it on in Preferences to use the microphone.',
    'AI intent routing is on, but the model client is not available.', 'Orbiter could not open its index: disk I/O error',
    'Focus moved, so the dictation was copied. Paste it with Ctrl+V.']) {
    assert.equal(plainError(line), line);
    assert.equal(voiceView({ phase: 'error', error: line }).title, line);
  }
  for (const raw of ['Stuck', 'capture worker: x', 'failed', '']) assert.equal(plainError(raw), ERROR_LINE, raw);
  assert.equal(plainError('The microphone is off. Allow it in Preferences to use voice.'), 'Microphone is off. Click to allow it.');
  assert.equal(plainError('Orbiter needs your consent before it uses the microphone.'), 'Microphone is off. Click to allow it.');
});

test('an arm the native side ignored settles back to idle', () => {
  const s = run([{ type: 'arm', at: 0 }, { type: 'status', status: { consent: 'granted', phase: null, error: null }, at: 10, settled: true }]);
  assert.equal(s.phase, 'idle');
});

test('denied consent is neutral and still, with no pill ring, and asks again on click', () => {
  const s = reduceVoice(freshVoice(), { type: 'status', status: { consent: 'denied', phase: null }, at: 0 });
  assert.equal(s.phase, 'denied');
  const view = voiceView(s, { consent: 'denied' });
  assert.equal(view.color, '#BDD0D1');
  assert.equal(view.pillRing, false);
  assert.equal(view.reverb, false);
  assert.equal(view.micOutlined, false);
  assert.equal(view.asksConsent, true);
  assert.equal(view.line, DENIED_LINE);
  assert.equal(DENIED_LINE, 'Microphone is off. Click to allow it.');
  assert.equal(reduceVoice(s, { type: 'arm', at: 1 }), s);
  assert.equal(reduceVoice(s, { type: 'status', status: { consent: 'granted', phase: null }, at: 2 }).phase, 'idle');
});

test('surface bindings: ring, outline, lock, reverberation and breathing', () => {
  const arming = voiceView({ phase: 'arming' });
  assert.equal(arming.ringOpacity, 0.6);
  assert.equal(arming.reverb, false);
  assert.equal(arming.micOutlined, true);
  const live = voiceView({ phase: 'listening', locked: true }, { level: 0.5 });
  assert.equal(live.locked, true);
  assert.equal(live.reverb, true);
  assert.equal(live.breathe, false);
  assert.equal(live.color, '#22D3EE');
  assert.equal(live.colorTo, '#9be6d5');
  assert.match(live.line, /Enter/);
  assert.equal(voiceView({ phase: 'listening' }, { level: 0.05 }).breathe, true);
  const busy = voiceView({ phase: 'transcribing', locked: true });
  assert.equal(busy.locked, false);
  assert.equal(busy.micOutlined, false);
  assert.equal(busy.color, '#A78BFA');
  const idle = voiceView(freshVoice());
  assert.equal(idle.pillRing, false);
  assert.equal(idle.color, null);
  assert.equal(idle.line, '');
  const attrs = voiceAttrs(live, 'companion');
  assert.equal(attrs['data-voice'], 'listening');
  assert.equal(attrs['data-locked'], 'true');
  assert.equal(attrs.style['--voice'], '#22D3EE');
  assert.equal(attrs.style['--voice-ring'], '1');
  assert.equal(voiceAttrs(idle, 'companion').style, undefined);
  assert.equal(voiceView({ phase: 'ready', transcript: 'hi' }).line, '✓ hi');
  assert.equal(voiceView({ phase: 'stopped' }).color, '#6B7280');
  assert.equal(voiceView({ phase: 'listening' }, { native: false }).canTalk, false);
});

test('the level maps -50..-10 dBFS, rises fast and falls slowly', () => {
  assert.equal(levelOf(-80), 0);
  assert.equal(levelOf(-50), 0);
  assert.equal(levelOf(-30), 0.5);
  assert.equal(levelOf(-10), 1);
  assert.equal(levelOf(0), 1);
  assert.equal(levelOf(NaN), 0);
  const rise = smoothLevel(0, 1, 1 / 30);
  const fall = 1 - smoothLevel(1, 0, 1 / 30);
  assert.ok(rise > 0.5, `rise ${rise}`);
  assert.ok(fall < 0.15, `fall ${fall}`);
  assert.equal(smoothLevel(0.4, 0.9, 0), 0.4);
});

test('sound bars follow the live level, stay off the floor and the ceiling, and hide when idle', () => {
  assert.deepEqual([...VOICE_BAR_WEIGHTS], [0.62, 0.86, 1, 0.8, 0.58]);
  assert.equal(VOICE_BAR_FLOOR, 0.2);
  assert.deepEqual([...VOICE_BAR_VARS], ['--voice-bar-0', '--voice-bar-1', '--voice-bar-2', '--voice-bar-3', '--voice-bar-4']);
  assert.equal(voiceBarsVisible('arming'), true);
  assert.equal(voiceBarsVisible('listening'), true);
  assert.equal(voiceBarsVisible('transcribing'), true);
  for (const phase of ['idle', 'ready', 'error', 'denied', 'stopped']) assert.equal(voiceBarsVisible(phase), false, phase);
  const quiet = voiceBarScales(0, 0, [0, 0, 0, 0, 0]);
  assert.equal(quiet.length, 5);
  for (const scale of quiet) assert.equal(scale, VOICE_BAR_FLOOR);
  const loud = voiceBarScales(1, 180, [0.9, 0.7, 1, 0.8, 0.6]);
  assert.ok(loud[2] > loud[0] && loud[2] > loud[4], `centre ${loud[2]} sides ${loud[0]} ${loud[4]}`);
  for (const scale of loud) {
    assert.ok(scale > VOICE_BAR_FLOOR, `stuck low ${scale}`);
    assert.ok(scale <= 1, `over max ${scale}`);
  }
  const later = voiceBarScales(1, 420, [0.9, 0.7, 1, 0.8, 0.6]);
  assert.notDeepEqual(loud, later);
  const still = voiceBarScales(0.5, 0, [1, 1, 1, 1, 1], false);
  const stillLater = voiceBarScales(0.5, 900, [0, 0, 0, 0, 0], false);
  assert.deepEqual(still, stillLater);
  assert.ok(still[2] > still[0]);
  const painted = {};
  paintVoiceBars({ setProperty: (name, value) => { painted[name] = value; } }, quiet);
  assert.equal(painted['--voice-bar-0'], '0.200');
  const chrome = read('../src/VoiceChrome.tsx');
  const app = read('../src/App.tsx');
  const css = read('../src/voice-ui.css');
  assert.match(chrome, /requestAnimationFrame\(step\)/);
  assert.match(chrome, /setProperty\('--voice-level'/);
  assert.match(chrome, /paintVoiceBars\(root, voiceBarScales/);
  assert.equal(chrome.includes('useState(0)'), false);
  assert.match(chrome, /aria-hidden="true"/);
  assert.match(app, /<VoiceBars phase=\{voice\.view\.phase\}\/>/);
  assert.match(css, /\.voice-bars/);
  assert.match(css, /--voice-bar-2/);
  assert.match(css, /voice-bar-work/);
  const reduced = css.slice(css.indexOf('@media (prefers-reduced-motion: reduce)'));
  assert.match(reduced, /\.voice-bars i > span/);
  assert.match(reduced, /--voice-level/);
});

test('the tooltip reads the saved chord and the effective mode', () => {
  assert.equal(talkHint('Ctrl + Alt + Space'), 'Hold Ctrl Alt Space to talk · tap to lock');
  assert.equal(talkHint('Ctrl + Alt + Space', 'hold'), 'Hold Ctrl Alt Space to talk · tap to lock');
  assert.equal(talkHint('Ctrl + Alt + Space', 'toggle'), 'Press Ctrl Alt Space to talk · press again to send');
  assert.equal(talkHint('Ctrl + Shift + KeyV'), 'Hold Ctrl Shift V to talk · tap to lock');
  assert.equal(talkHint('Ctrl + Shift + KeyV', 'toggle'), 'Press Ctrl Shift V to talk · press again to send');
  assert.equal(talkHint(undefined), DEFAULT_TALK_HINT);
  assert.equal(talkHint(undefined, 'toggle'), DEFAULT_TOGGLE_HINT);
  assert.equal(DEFAULT_TALK_HINT, 'Hold Ctrl Alt Space to talk · tap to lock');
  assert.equal(DEFAULT_TOGGLE_HINT, 'Press Ctrl Alt Space to talk · press again to send');
});

test('voice feedback stays visible on a collapsed pill, and reduced motion stops pill pseudos', () => {
  const css = read('../src/voice-ui.css');
  const live = css.slice(css.indexOf('.companion.voice-live .pill,'), css.indexOf('/* The ring around the whole pill'));
  assert.match(live, /\.native \.companion\.collapsed\.voice-live \.pill/);
  assert.match(live, /\.native \.companion\.collapsed\.voice-live\.pill-hidden:hover \.pill/);
  assert.match(live, /opacity:\s*1/);
  assert.match(live, /pointer-events:\s*auto/);
  assert.match(live, /\.companion\.voice-live \.pill \.voice-line \{ opacity: 1; \}/);
  const reduced = css.slice(css.indexOf('@media (prefers-reduced-motion: reduce)'));
  assert.match(reduced, /\.companion \.pill::before/);
  assert.match(reduced, /\.companion \.pill::after/);
  assert.match(reduced, /animation:\s*none\s*!important/);
  assert.match(reduced, /transition:\s*none\s*!important/);
});

test('the chest lamp rides the level inside its shipped range and takes the state colour', () => {
  assert.deepEqual(chestLamp(false), { ...LAMP_REST });
  assert.deepEqual(chestLamp(true), { ...LAMP_OPEN });
  assert.equal(LAMP_REST.emissive, 1.15);
  assert.equal(LAMP_OPEN.emissive, 5.5);
  assert.deepEqual(voiceLamp(false, { phase: 'listening', level: 0 }, 0, false), { ...LAMP_REST });
  assert.deepEqual(voiceLamp(false, { phase: 'listening', level: 1 }, 0, false), { ...LAMP_OPEN });
  const half = voiceLamp(false, { phase: 'listening', level: 0.5 }, 0, false);
  assert.ok(Math.abs(half.emissive - (1.15 + 5.5) / 2) < 1e-9);
  assert.deepEqual(voiceLamp(false, { phase: 'listening', level: 9 }, 0, false), { ...LAMP_OPEN });
  for (let t = 0; t < 3; t += 0.1) {
    const lamp = voiceLamp(false, { phase: 'transcribing' }, t, false);
    assert.ok(lamp.emissive >= 1.15 && lamp.emissive <= 5.5);
  }
  assert.deepEqual(voiceLamp(false, { phase: 'transcribing' }, 0.3, true), voiceLamp(false, { phase: 'transcribing' }, 7, true));
  assert.deepEqual(voiceLamp(true, { phase: 'idle' }, 0, false), chestLamp(true));
  assert.deepEqual(voiceLamp(true, undefined, 0, false), chestLamp(true));
  assert.equal(voiceTint(undefined), ROBOT_CYAN);
  assert.equal(voiceTint({ phase: 'listening', level: 0 }), '#22d3ee');
  assert.equal(voiceTint({ phase: 'listening', level: 1 }), '#9be6d5');
  assert.equal(voiceTint({ phase: 'transcribing', color: '#A78BFA' }), '#A78BFA');
  assert.equal(blendHex('#000000', '#ffffff', 0.5), '#808080');
});

test('the pill carries the mic as the first button, and the overlay is folded into it', () => {
  const app = read('../src/App.tsx');
  const chrome = read('../src/VoiceChrome.tsx');
  assert.match(app, /\{voice\.mic\}\s*\{\(\[\['new','New chat',Plus\],\['find','Find',Search\],\['projects','Projects',Folder\]\]/);
  assert.match(app, /<VoiceBars phase=\{voice\.view\.phase\}\/>/);
  assert.match(app, /<Robot active=\{expanded\} voice=\{voice\.view\} level=\{voice\.level\}\/>/);
  assert.match(app, /data-surface=\{data\.settings\.robot\?'robot':'circle'\}/);
  assert.equal(chrome.includes('voice-overlay'), false);
  assert.equal(read('../src/voice-ui.css').includes('.voice-overlay'), false);
  // Esc-Esc stays observed in the window, never registered as a global shortcut (#219).
  assert.equal(chrome.includes('register('), false);
  assert.match(chrome, /observeEscape\(/);
  assert.match(chrome, /'voice_send'/);
  assert.match(read('../src-tauri/src/main.rs'), /voice_host::voice_send/);
});
