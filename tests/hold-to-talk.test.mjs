import assert from 'node:assert/strict';
import test from 'node:test';
import { readSource } from './_source.mjs';

// #332: the adapter was asked for by its Windows name on every OS, which is `None` off Windows.
test('hold-to-talk asks each OS for its own adapter, and Wayland for none', () => {
  const main = readSource(new URL('../src-tauri/src/main.rs', import.meta.url));
  const pick = main.slice(main.indexOf('fn talk_hotkey('), main.indexOf('/// Whether Find on All is on screen'));
  assert.match(pick, /os::windows::plugin_hotkey\(app\)/);
  assert.match(pick, /os::macos::hotkey\(\)/);
  assert.match(pick, /Session::X11 => os::linux::hotkey\(os::linux::Session::X11\)/);
  assert.match(pick, /_ => None/);
  assert.equal(main.split('os::windows::plugin_hotkey').length, 2, 'only the picker names the Windows adapter');
  assert.match(main, /struct PushToTalkHotkey\(Mutex<Option<Box<dyn Hotkey>>>\)/);
  const settings = readSource(new URL('../src/Preferences.tsx', import.meta.url));
  assert.match(settings, /Wayland does not/);
  assert.doesNotMatch(settings, /Windows push-to-talk adapter is the one built/);
});

// #338: Stop has to be reachable while Orbiter is hidden or behind the app Drive is working in.
test('the tray can stop voice, Guide and Drive, the same way the window does', () => {
  const main = readSource(new URL('../src-tauri/src/main.rs', import.meta.url));
  const tray = main.slice(main.indexOf('fn build_tray('));
  assert.match(tray, /item\("stop", "Stop voice, Guide and Drive"\)/);
  assert.match(tray, /&stop,/);
  assert.match(tray, /"stop" => drop\(voice_host::stop_everything\(app\)\)/);
  const host = readSource(new URL('../src-tauri/src/voice_host.rs', import.meta.url));
  assert.match(host, /pub fn voice_stop\(app: AppHandle\) -> VoiceStatus \{\s*stop_everything\(&app\)/);
  // Before the first lookup, so Stop also reaches a request that has no session yet.
  const drive = readSource(new URL('../src-tauri/src/voice_host/drive.rs', import.meta.url));
  assert.match(drive, /handoff_starts\(\);\s*let result = from_panel\(window, &app, request\)\.await;/);
  assert.match(drive, /if host\.stopped_early\(\) \{\s*return Err\(Stop::Interrupted\.to_string\(\)\);\s*\}\s*let mut drive = Drive::begin/);
});
