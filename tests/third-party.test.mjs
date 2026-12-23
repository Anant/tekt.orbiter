import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';
import { ABOUT_LINES, BUILD_FRESH_NOTE, MODEL_WEIGHTS_NOTE, ORBITER_LICENSE, THIRD_PARTY_CREDITS } from '../src/third-party.mjs';

const notice = readFileSync(new URL('../NOTICE', import.meta.url), 'utf8');
const license = readFileSync(new URL('../LICENSE', import.meta.url), 'utf8');
const deny = readFileSync(new URL('../deny.toml', import.meta.url), 'utf8');
const ci = readFileSync(new URL('../.github/workflows/ci.yml', import.meta.url), 'utf8');
const panel = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
const licenses = readdirSync(new URL('../THIRD_PARTY_LICENSES', import.meta.url));
const tauri = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));

test('Orbiter stays BSL 1.1 and NOTICE keeps the Anant attribution', () => {
  assert.match(license, /Business Source License 1.1/);
  assert.match(license, /Licensor:\s+Anant Corporation/);
  assert.match(notice, /Tekt Orbiter/);
  assert.match(notice, /Business Source License 1.1/);
  assert.match(notice, /Based on Tekt Orbiter by Anant Corporation/);
  assert.equal(ORBITER_LICENSE, 'Business Source License 1.1');
});

test('NOTICE records the build-fresh rule and does not attribute unused opendive code', () => {
  assert.match(notice, /No code is copied from sourabhsinha396\/opendive/);
  assert.match(notice, /No opendive attribution is/);
  assert.equal(notice.includes('Copyright (c) 2026 Sourabh Sinha'), false);
  assert.equal(/skydive/i.test(notice), false);
  assert.equal(/skydive/i.test(panel), false);
});

test('every file adapted from Freefall carries its MIT copyright and is named in NOTICE', () => {
  for (const path of ['src-tauri/src/os/windows/wgc.rs', 'src-tauri/src/os/windows/capture.rs']) {
    const text = readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
    const header = text.split('\nuse ')[0];
    assert.match(header, /Copyright \(c\) 2026 Freefall contributors/, path);
    assert.match(header, /MIT License/, path);
    assert.match(header, /THIRD_PARTY_LICENSES\/freefall-MIT\.txt/, path);
    assert.match(header, /67d3757/, path);
    assert.equal(notice.includes(path), true, `NOTICE names ${path}`);
  }
});

test('THIRD_PARTY_LICENSES carries Freefall MIT texts and model-weight rules', () => {
  for (const name of ['freefall-MIT.txt', 'freefall-gate-MIT.txt', 'freefall-lines-MIT.txt', 'freefall-pycompat-MIT.txt', 'MPL-2.0.txt', 'LGPL-2.1.txt', 'SQLite-public-domain.txt', 'model-weights.md', 'react-MIT.txt', 'three-MIT.txt', 'lucide-ISC.txt', 'DM-Sans-OFL.txt', 'Manrope-OFL.txt', 'onnxruntime-MIT.txt']) {
    assert.equal(licenses.includes(name), true, name);
    assert.equal(existsSync(new URL(`../THIRD_PARTY_LICENSES/${name}`, import.meta.url)), true, name);
  }
  const freefall = readFileSync(new URL('../THIRD_PARTY_LICENSES/freefall-MIT.txt', import.meta.url), 'utf8');
  assert.match(freefall, /Copyright \(c\) 2026 Freefall contributors/);
  assert.match(freefall, /MIT License/);
  assert.match(notice, /freefall-gate/);
  assert.match(notice, /freefall-lines/);
  assert.match(notice, /67d3757/);
  const weights = readFileSync(new URL('../THIRD_PARTY_LICENSES/model-weights.md', import.meta.url), 'utf8');
  assert.match(weights, /No STT engine is chosen yet/);
  assert.match(notice, /WebKitGTK/);
  assert.match(notice, /SQLite/);
});

test('NOTICE matches bundled fonts, cross-platform cpal, sherpa-onnx and Orbiter naming', () => {
  assert.match(notice, /Orbiter Link/);
  assert.equal(notice.includes('Orbit Link'), false);
  assert.match(notice, /DM Sans and Manrope/);
  assert.match(notice, /bundle the latin variable fonts/);
  assert.equal(notice.includes('Those font files are not bundled'), false);
  assert.match(notice, /SIL Open Font License 1.1/);
  assert.equal(licenses.includes('DM-Sans-OFL.txt'), true);
  assert.equal(licenses.includes('Manrope-OFL.txt'), true);
  assert.match(notice, /cpal 0\.18 \(microphone capture on Windows, macOS and Linux\)/);
  assert.equal(notice.includes('Windows builds only'), false);
  assert.match(notice, /sherpa-onnx 2\.0\.4/);
  assert.match(notice, /freefall-gate/);
  assert.match(notice, /Copyright \(c\) 2026 Freefall contributors/);
  const dm = readFileSync(new URL('../THIRD_PARTY_LICENSES/DM-Sans-OFL.txt', import.meta.url), 'utf8');
  const manrope = readFileSync(new URL('../THIRD_PARTY_LICENSES/Manrope-OFL.txt', import.meta.url), 'utf8');
  assert.match(dm, /SIL OPEN FONT LICENSE Version 1.1/);
  assert.match(manrope, /SIL OPEN FONT LICENSE Version 1.1/);
});

test('cargo-deny is configured and CI runs it', () => {
  assert.match(deny, /\[licenses\]/);
  assert.match(deny, /"MIT"/);
  assert.match(deny, /"MPL-2.0"/);
  assert.match(deny, /ignore = true/);
  assert.match(ci, /cargo deny --manifest-path src-tauri\/Cargo.toml check/);
  assert.match(ci, /cargo-deny/);
  assert.match(ci, /macOS Apple Silicon retry/);
  assert.match(ci, /needs\.build-macos\.result == 'cancelled'/);
  assert.match(ci, /needs\.build-macos\.result == 'abandoned'/);
  assert.match(ci, /needs\.build\.result \}\}" != "success"/);
  assert.match(ci, /runner_name/);
  assert.match(ci, /github\.event_name == 'pull_request' && github\.base_ref == 'main'/);
  assert.match(ci, /github\.event_name == 'push' \|\| github\.event_name == 'workflow_dispatch'/);
  assert.match(ci, /github\.ref == 'refs\/heads\/main'/);
  assert.match(ci, /macOS Apple Silicon is skipped off main/);
  assert.match(ci, /needs\.build-macos\.result \}\}" != "skipped"/);
  assert.doesNotMatch(ci, /target: x86_64-apple-darwin/);
  const release = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  const devRelease = readFileSync(new URL('../.github/workflows/dev-release.yml', import.meta.url), 'utf8');
  assert.match(release, /target: x86_64-apple-darwin/);
  assert.doesNotMatch(devRelease, /target: x86_64-apple-darwin/);
});

test('native desktop installers bundle LICENSE, NOTICE, and THIRD_PARTY_LICENSES', () => {
  const resources = tauri.bundle?.resources;
  assert.equal(resources && typeof resources === 'object' && !Array.isArray(resources), true);
  assert.equal(resources['../LICENSE'], 'LICENSE');
  assert.equal(resources['../NOTICE'], 'NOTICE');
  const licenseDir = resources['../THIRD_PARTY_LICENSES/']
    ?? resources['../THIRD_PARTY_LICENSES']
    ?? resources['../THIRD_PARTY_LICENSES/*']
    ?? resources['../THIRD_PARTY_LICENSES/**/*'];
  assert.equal(typeof licenseDir, 'string');
  assert.match(licenseDir, /^THIRD_PARTY_LICENSES\/?$/);
  assert.equal(existsSync(new URL('../LICENSE', import.meta.url)), true);
  assert.equal(existsSync(new URL('../NOTICE', import.meta.url)), true);
  assert.equal(existsSync(new URL('../THIRD_PARTY_LICENSES', import.meta.url)), true);
  for (const dest of Object.values(resources)) {
    assert.equal(String(dest).includes('_up_'), false, dest);
    assert.equal(String(dest).startsWith('../'), false, dest);
  }
});

test('NOTICE names the bundled JavaScript libraries and CI runs that check', () => {
  const pkg = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
  for (const name of Object.keys(pkg.dependencies)) {
    const token = name.replace('@tauri-apps/', '').replace('lucide-react', 'lucide');
    assert.equal(notice.toLowerCase().includes(token.toLowerCase()) || notice.includes(name), true, name);
  }
  assert.match(notice, /DM Sans/);
  assert.match(notice, /Manrope/);
  assert.match(ci, /pnpm test/);
});

test('About shows third-party attribution', () => {
  assert.equal(panel.includes('THIRD_PARTY_CREDITS'), true);
  assert.equal(panel.includes('Third-party attribution'), true);
  assert.equal(ABOUT_LINES.some(line => line.includes('Business Source License 1.1')), true);
  assert.equal(THIRD_PARTY_CREDITS.some(entry => entry.name.includes('Freefall')), true);
  assert.match(MODEL_WEIGHTS_NOTE, /model weights/);
  assert.match(BUILD_FRESH_NOTE, /built in this repository/);
});
