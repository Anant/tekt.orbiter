import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { emptyData, sanitizeData } from '../src/storage.ts';
import {
  CONSENT_ALLOW,
  CONSENT_DENY,
  CONSENT_UNSET,
  firstPress,
  freshEscapeState,
  keptConsent,
  microphoneOn,
  observeEscape,
  overlayModel,
  PREVIEW_MIC,
  talkKey,
} from '../src/voice-ui.mjs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('the microphone is off until consent is granted', () => {
  assert.equal(emptyData.settings.microphoneConsent, CONSENT_UNSET);
  assert.equal(sanitizeData({}).settings.microphoneConsent, CONSENT_UNSET);
  assert.equal(sanitizeData({ settings: {} }).settings.microphoneConsent, CONSENT_UNSET);
  assert.equal(sanitizeData({ settings: { microphoneConsent: true } }).settings.microphoneConsent, CONSENT_UNSET);
  assert.equal(sanitizeData({ settings: { microphoneConsent: 'granted' } }).settings.microphoneConsent, 'granted');
  assert.equal(microphoneOn(emptyData.settings), false);
  assert.equal(keptConsent('yes'), CONSENT_UNSET);
});

test('the microphone is asked for at the first press, in the words the native side refuses with', () => {
  const consent = read('../src-tauri/src/voice/consent.rs');
  const refusal = consent.match(/MicConsent::Unset => \{\s*Some\("([^"]+)"\)/)[1];
  assert.equal(firstPress({ consent: 'unset', error: refusal }), true);
  assert.equal(firstPress({ consent: 'unset', error: null }), false);
  assert.equal(firstPress({ consent: 'denied', error: refusal }), false);
  assert.equal(firstPress({ consent: 'granted', error: refusal }), false);
  assert.equal(firstPress(undefined), false);
  assert.match(read('../src-tauri/Info.plist'), /<key>NSMicrophoneUsageDescription<\/key>\s*<string>[^<]+<\/string>/);
});

test('the overlay shows consent first, then a live indicator only while listening', () => {
  const first = overlayModel({ consent: 'unset' });
  assert.equal(first.showConsent, true);
  assert.equal(first.showIndicator, false);
  assert.equal(first.canTalk, false);
  const listening = overlayModel({ consent: 'granted', listening: true, phase: 'listening' });
  assert.equal(listening.showConsent, false);
  assert.equal(listening.showIndicator, true);
  assert.equal(listening.line, 'Listening');
  const working = overlayModel({ consent: 'granted', phase: 'working' });
  assert.equal(working.showIndicator, false);
  assert.equal(working.showOverlay, true);
  assert.equal(working.line, 'Working');
  const preview = overlayModel({ consent: 'granted', listening: true, phase: 'listening', native: false });
  assert.equal(preview.listening, false);
  assert.equal(preview.showIndicator, false);
  assert.equal(preview.canTalk, false);
  assert.equal(preview.line, PREVIEW_MIC);
});

test('Space and Enter hold the talk button, and a repeat is ignored', () => {
  assert.equal(talkKey({ key: ' ', type: 'keydown' }), 'press');
  assert.equal(talkKey({ key: 'Enter', type: 'keyup' }), 'release');
  assert.equal(talkKey({ key: ' ', type: 'keydown', repeat: true }), null);
  assert.equal(talkKey({ key: 'a', type: 'keydown' }), null);
});

test('Esc Esc trips once and a single Esc does not', () => {
  let state = freshEscapeState();
  const step = (key, type, at, repeat = false) => {
    const result = observeEscape(state, { key, type, at, repeat });
    state = result.state;
    return result.trip;
  };
  assert.equal(step('Escape', 'keydown', 0), false);
  assert.equal(step('Escape', 'keyup', 40), false);
  assert.equal(step('Escape', 'keydown', 200), true);
  assert.equal(step('Escape', 'keyup', 240), false);
  state = freshEscapeState();
  assert.equal(step('Escape', 'keydown', 0), false);
  assert.equal(step('Escape', 'keydown', 20, true), false);
  assert.equal(step('Escape', 'keyup', 40), false);
});

test('the consent screen names both answers and does not ask for the screen', () => {
  const chrome = read('../src/VoiceChrome.tsx');
  const app = read('../src/App.tsx');
  const plist = read('../src-tauri/Info.plist');
  const tauri = read('../src-tauri/tauri.conf.json');
  assert.equal(chrome.includes('CONSENT_ALLOW'), true);
  assert.equal(chrome.includes('CONSENT_DENY'), true);
  assert.equal(read('../src/voice-ui.mjs').includes(CONSENT_ALLOW), true);
  assert.equal(read('../src/voice-ui.mjs').includes(CONSENT_DENY), true);
  assert.equal(chrome.includes('autoFocus'), false);
  assert.equal(app.includes('VoiceChrome'), true);
  assert.equal(chrome.includes('getDisplayMedia'), false);
  assert.equal(app.includes('getDisplayMedia'), false);
  assert.equal(plist.includes('NSScreenCapture'), false);
  assert.equal(tauri.includes('screen-capture'), false);
  assert.equal(chrome.includes('onKeyDown={micKey}'), true);
  assert.equal(chrome.includes('onKeyUp={micKey}'), true);
  assert.equal(chrome.includes('listening: pressed'), false);
  const main = read('../src-tauri/src/main.rs');
  assert.equal(main.includes('consent()'), true);
  assert.match(main, /allows_mic\(\)[\s\S]*arm_kill_switch/);
});

test('Phase 1A native code does not request screen capture', () => {
  const files = [
    '../src-tauri/src/main.rs',
    '../src-tauri/src/workspace_api.rs',
    '../src-tauri/src/voice_host.rs',
    '../src-tauri/src/voice/mod.rs',
    '../src-tauri/src/os/windows/kill.rs',
    '../src-tauri/Info.plist',
  ];
  for (const file of files) {
    const text = read(file);
    for (const bad of ['CGRequestScreenCaptureAccess', 'getDisplayMedia', 'NSScreenCaptureUsageDescription', 'ScreenCaptureKit']) {
      assert.equal(text.includes(bad), false, `${file} mentions ${bad}`);
    }
  }
});
