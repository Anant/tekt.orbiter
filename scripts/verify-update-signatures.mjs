// Confirms every platform in latest.json was signed by the public key in the app.
// The private key is not read. minisign must be on PATH.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const manifestPath = process.argv[2] ?? 'latest.json';
const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
const tauri = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));
const pubkey = tauri.plugins?.updater?.pubkey;
if (!pubkey) throw Error('tauri.conf.json has no updater public key.');
const dir = mkdtempSync(join(tmpdir(), 'orbit-verify-'));
const pubPath = join(dir, 'minisign.pub');
writeFileSync(pubPath, Buffer.from(pubkey, 'base64'));

const platforms = manifest.platforms ?? {};
if (!Object.keys(platforms).length) throw Error('latest.json has no platforms.');

for (const [platform, entry] of Object.entries(platforms)) {
  if (!entry.signature || !entry.url) throw Error(`${platform} is missing a signature or a url.`);
  const sig = Buffer.from(entry.signature, 'base64');
  const text = sig.toString('utf8');
  if (!text.includes('untrusted comment:')) throw Error(`${platform} signature is not a minisign signature.`);
  const sigPath = join(dir, `${platform}.sig`);
  const filePath = join(dir, platform);
  writeFileSync(sigPath, sig);
  try {
    execFileSync('curl', ['-fsSL', '--retry', '3', '-o', filePath, entry.url], { stdio: 'inherit' });
  } catch (error) {
    const status = error && typeof error === 'object' && 'status' in error ? error.status : '';
    throw Error(`${platform} updater asset was not on the release (curl ${status}): ${entry.url}`);
  }
  execFileSync('minisign', ['-V', '-p', pubPath, '-x', sigPath, '-m', filePath], { stdio: 'inherit' });
  if (!text.includes(`version:${manifest.version}`)) {
    throw Error(`${platform} verified, but its signed version is not ${manifest.version}.`);
  }
  console.log(`${platform} verified against the app public key for ${manifest.version}.`);
}
