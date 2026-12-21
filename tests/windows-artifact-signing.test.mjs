import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  ACCOUNT_KEYS,
  LOGIN_KEYS,
  REQUIRED_KEYS,
  SIGNING_CONFIG,
  signCommand,
  signingPlan,
  writeSigningConfig,
} from '../scripts/windows-artifact-signing.mjs';

const filled = Object.fromEntries(REQUIRED_KEYS.map(key => [key, `set-${key}`]));

test('no Artifact Signing names means an unsigned Windows build', () => {
  const plan = signingPlan({});
  assert.equal(plan.mode, 'unsigned');
  assert.deepEqual(plan.missing, REQUIRED_KEYS);
});

test('a partial Artifact Signing set names every missing key', () => {
  const plan = signingPlan({ AZURE_CLIENT_ID: 'client' });
  assert.equal(plan.mode, 'incomplete');
  assert.equal(plan.missing.includes('AZURE_CLIENT_ID'), false);
  for (const key of REQUIRED_KEYS.filter(name => name !== 'AZURE_CLIENT_ID')) {
    assert.equal(plan.missing.includes(key), true, key);
  }
  assert.match(plan.message, /AZURE_TENANT_ID/);
});

test('all six names switch signing on', () => {
  const plan = signingPlan(filled);
  assert.equal(plan.mode, 'sign');
  assert.deepEqual(plan.missing, []);
});

test('blank strings count as absent', () => {
  const plan = signingPlan({ ...filled, AZURE_ARTIFACT_SIGNING_ACCOUNT: '   ' });
  assert.equal(plan.mode, 'incomplete');
  assert.deepEqual(plan.missing, ['AZURE_ARTIFACT_SIGNING_ACCOUNT']);
});

test('the generated Tauri config signs through the Windows script and invents no account', () => {
  const dir = mkdtempSync(join(tmpdir(), 'orbit-sign-'));
  const path = join(dir, 'tauri.windows-signing.conf.json');
  const script = '/tmp/Orbiter Sign/sign-windows.ps1';
  writeSigningConfig(path, script);
  const conf = JSON.parse(readFileSync(path, 'utf8'));
  assert.deepEqual(conf.bundle.windows.signCommand, signCommand(script));
  assert.equal(conf.bundle.windows.signCommand.cmd, 'pwsh');
  assert.deepEqual(conf.bundle.windows.signCommand.args, [
    '-NoProfile',
    '-ExecutionPolicy',
    'Bypass',
    '-File',
    script,
    '%1',
  ]);
  assert.equal(conf.bundle.windows.signCommand.args[4].includes('"'), false);
  const text = readFileSync(path, 'utf8');
  for (const key of [...LOGIN_KEYS, ...ACCOUNT_KEYS]) {
    assert.equal(text.includes(filled[key]), false, key);
  }
});

test('the committed Tauri config does not embed a Windows sign command or certificate', () => {
  const tauri = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
  assert.equal(tauri.bundle.windows.signCommand, undefined);
  assert.equal(tauri.bundle.windows.certificateThumbprint, undefined);
  assert.equal(tauri.plugins.updater.requireSignedVersion, true);
  assert.equal(tauri.bundle.createUpdaterArtifacts, true);
});

test('release signing is gated, uses OIDC, and keeps updater signing separate', () => {
  const release = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  assert.match(release, /node scripts\/windows-artifact-signing\.mjs configure/);
  assert.match(release, /azure\/login@v2/);
  assert.match(release, /id-token: write/);
  assert.match(release, /scripts\/verify-windows-authenticode\.ps1/);
  assert.match(release, /TAURI_SIGNING_PRIVATE_KEY/);
  assert.doesNotMatch(release, /AZURE_CLIENT_SECRET/);
  assert.doesNotMatch(release, /artifact-signing-cli/);
  const ci = readFileSync(new URL('../.github/workflows/ci.yml', import.meta.url), 'utf8');
  assert.doesNotMatch(ci, /AZURE_ARTIFACT_SIGNING/);
  assert.match(ci, /Build installer \(unsigned\)/);
});

test('the signed-installer workflow refuses to run unsigned', () => {
  const workflow = readFileSync(new URL('../.github/workflows/windows-signed-installer.yml', import.meta.url), 'utf8');
  assert.match(workflow, /workflow_dispatch/);
  assert.match(workflow, /steps\.windows_signing\.outputs\.mode != 'sign'/);
  assert.match(workflow, /TAURI_SIGNING_PRIVATE_KEY/);
  assert.doesNotMatch(workflow, /gh release/);
  assert.doesNotMatch(workflow, /AZURE_CLIENT_SECRET/);
});

test('the signing docs keep Artifact Signing and updater signing apart', () => {
  const docs = readFileSync(new URL('../docs/windows-artifact-signing.md', import.meta.url), 'utf8');
  assert.match(docs, /Confirm Anant qualifies for Artifact Signing/);
  assert.match(docs, /SignPath fallback/);
  assert.match(docs, /AZURE_CLIENT_ID/);
  assert.match(docs, /AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE/);
  assert.match(docs, /Windows signed installer/);
  assert.match(docs, /Updater signing verification checklist/);
  assert.match(docs, /verify-update-signatures\.mjs/);
  assert.match(docs, /does not cover it/);
  assert.match(docs, /Do not create `AZURE_CLIENT_SECRET`/);
});

test('the Windows sign script refuses a missing file and names the empty variable', () => {
  const script = readFileSync(new URL('../scripts/sign-windows.ps1', import.meta.url), 'utf8');
  assert.match(script, /because \$key is empty/);
  assert.match(script, /missing file/);
  assert.match(script, /Invoke-ArtifactSigning/);
  const verify = readFileSync(new URL('../scripts/verify-windows-authenticode.ps1', import.meta.url), 'utf8');
  assert.match(verify, /Authenticode status is/);
  assert.match(verify, /updater \.sig/);
  assert.match(verify, /bundle\/nsis/);
  assert.match(verify, /bundle\/msi/);
  assert.match(verify, /RequireMsi/);
  assert.match(verify, /if \(\$RequireMsi -and \$msi\.Count -eq 0\)/);
  assert.doesNotMatch(verify, /orbit\.exe/);
  assert.doesNotMatch(verify, /target\/release'/);
  const dev = readFileSync(new URL('../.github/workflows/dev-release.yml', import.meta.url), 'utf8');
  assert.match(dev, /verify-windows-authenticode\.ps1 -RequireMsi:\$false/);
});

test('configure writes GitHub output for the unsigned path', async () => {
  const { spawnSync } = await import('node:child_process');
  const dir = mkdtempSync(join(tmpdir(), 'orbit-sign-out-'));
  const output = join(dir, 'github-output');
  writeFileSync(output, '');
  const env = { ...process.env, GITHUB_OUTPUT: output };
  for (const key of REQUIRED_KEYS) delete env[key];
  const result = spawnSync(process.execPath, ['scripts/windows-artifact-signing.mjs', 'configure'], {
    cwd: fileURLToPath(new URL('..', import.meta.url)),
    env,
    encoding: 'utf8',
  });
  assert.equal(result.status, 0, result.stderr);
  const written = readFileSync(output, 'utf8');
  assert.match(written, /^mode=unsigned$/m);
  assert.match(written, /^config_arg=$/m);
});
