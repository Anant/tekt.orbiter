import assert from 'node:assert/strict';
import test from 'node:test';
import { microphoneChoices, pickMicrophone } from '../src/settings/microphones.ts';
import { createVoiceContractMock, sanitizeVoiceSettings } from '../src/settings/voice-contract.ts';
import { emptyData, sanitizeData } from '../src/storage.ts';
import { freshVoice, reduceVoice, voiceView } from '../src/voice-ui.mjs';

const usb = { id: 'usb', name: 'USB microphone' };
const headset = { id: 'bt', name: 'Headset' };
const labels = ({ options }) => options.map(option => option.label);

test('the system default is first and chosen until another microphone is picked', () => {
  assert.equal(emptyData.settings.voice.microphone, null);
  const fresh = microphoneChoices([usb, headset], null);
  assert.equal(fresh.value, '');
  assert.deepEqual(labels(fresh), ['System default', 'USB microphone', 'Headset']);
  assert.equal(fresh.note, '');
  assert.deepEqual(labels(microphoneChoices([], null)), ['System default']);
  assert.equal(microphoneChoices([usb, headset], headset).value, 'bt');
});

test('a picked microphone that is gone stays picked, and the picker says what is used instead', () => {
  const gone = microphoneChoices([headset], usb);
  assert.equal(gone.value, 'usb');
  assert.deepEqual(labels(gone), ['System default', 'Headset', 'USB microphone (not connected)']);
  assert.equal(gone.note, 'USB microphone is not connected. Orbiter uses the system default until it is back.');
  // Before the list answers, nothing is known to be missing.
  const waiting = microphoneChoices(null, usb);
  assert.equal(waiting.note, '');
  assert.deepEqual(labels(waiting), ['System default', 'USB microphone']);
});

test('a pick keeps the id and the name, and the system default is no pick', () => {
  const listed = [{ ...usb, is_default: true }];
  assert.deepEqual(pickMicrophone(listed, null, 'usb'), usb);
  assert.equal(pickMicrophone(listed, usb, ''), null);
  assert.deepEqual(pickMicrophone([], usb, 'usb'), usb);
  assert.equal(pickMicrophone(listed, null, 'other'), null);
});

test('the pick survives the workspace save and every other voice change', async () => {
  assert.deepEqual(sanitizeData({ settings: { voice: { microphone: usb } } }).settings.voice.microphone, usb);
  for (const bad of ['usb', {}, { id: ' ' }, 7, null]) assert.equal(sanitizeVoiceSettings({ microphone: bad }).microphone, null);
  const mock = createVoiceContractMock({ voice: { microphone: usb } });
  await mock.invoke('voice_consent_set', { granted: true });
  await mock.invoke('voice_consent_set', { granted: false });
  assert.deepEqual(mock.voice.microphone, usb);
});

test('a capture on the system default says which microphone is missing', () => {
  const notice = 'USB microphone is not connected. Using the system default.';
  const listening = reduceVoice(freshVoice(), { type: 'status', at: 1, status: { consent: 'granted', phase: 'listening', session: 1, notice } });
  assert.equal(voiceView(listening).line, notice);
  const next = reduceVoice(listening, { type: 'status', at: 2, status: { consent: 'granted', phase: 'listening', session: 2 } });
  assert.match(voiceView(next).line, /^Listening/);
});
