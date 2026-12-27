// Confirms every platform in latest.json was signed by the public key in the app, for the
// version the manifest announces. The private key is not read. minisign must be on PATH.
//
// Each failure names the platform and what moved. A bare "Command failed: minisign" in a release
// log says nothing about which of four uploads was signed with the wrong key.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { UpdateManifestError, validateUpdateManifest } from '../src/updates.mjs';
import { DEV_CORE_UPDATE_PLATFORMS, UPDATE_PLATFORMS } from './updater-manifest.mjs';

/** A signature that does not verify, or verifies for a different release. */
export class UpdateSignatureError extends Error {
  constructor(message) {
    super(message);
    this.name = 'UpdateSignatureError';
  }
}

/**
 * The version a Tauri signature was made for, read the way the updater plugin reads it: the
 * trusted comment's tab-separated `version:` field. A substring test would let alpha.1 pass as alpha.10.
 */
export function signedVersion(signatureText) {
  const line = String(signatureText).split(/\r?\n/).find(row => row.startsWith('trusted comment:'));
  if (!line) return '';
  const field = line.slice('trusted comment:'.length).trim().split('\t').find(part => part.startsWith('version:'));
  return field ? field.slice('version:'.length).trim() : '';
}

function decodeSignature(platform, signature) {
  const text = Buffer.from(signature, 'base64').toString('utf8');
  if (!text.includes('untrusted comment:')) {
    throw new UpdateSignatureError(`${platform} signature is not the base64 of a minisign .sig file.`);
  }
  return text;
}

function defaultDownload(url, path) {
  execFileSync('curl', ['-fsSL', '--retry', '3', '-o', path, url], { stdio: 'inherit' });
}

function defaultMinisign(args) {
  execFileSync('minisign', args, { stdio: 'inherit' });
}

/**
 * Throws UpdateManifestError for a manifest the updater could not read, and UpdateSignatureError
 * for a payload whose signature fails or names another version. Returns the platforms verified.
 */
export function verifyUpdateManifest(manifest, {
  pubkey,
  platforms = UPDATE_PLATFORMS,
  download = defaultDownload,
  minisign = defaultMinisign,
  dir = mkdtempSync(join(tmpdir(), 'orbit-verify-')),
  log = () => {},
} = {}) {
  if (!pubkey) throw new UpdateSignatureError('tauri.conf.json has no updater public key.');
  validateUpdateManifest(manifest, { platforms });
  const pubPath = join(dir, 'minisign.pub');
  writeFileSync(pubPath, Buffer.from(pubkey, 'base64'));
  const verified = [];
  for (const [platform, entry] of Object.entries(manifest.platforms)) {
    const text = decodeSignature(platform, entry.signature);
    // requireSignedVersion is on: a signature without a version is refused by the app, so here too.
    const version = signedVersion(text);
    if (!version) throw new UpdateSignatureError(`${platform} signature names no version. The app refuses it with requireSignedVersion.`);
    if (version.replace(/^v/, '') !== manifest.version.replace(/^v/, '')) {
      throw new UpdateSignatureError(`${platform} was signed for ${version}, but latest.json announces ${manifest.version}.`);
    }
    const sigPath = join(dir, `${platform}.sig`);
    const filePath = join(dir, platform);
    writeFileSync(sigPath, text);
    try {
      download(entry.url, filePath);
    } catch (error) {
      const status = error && typeof error === 'object' && 'status' in error ? error.status : '';
      throw new UpdateSignatureError(`${platform} updater asset was not on the release (curl ${status}): ${entry.url}`);
    }
    try {
      minisign(['-V', '-p', pubPath, '-x', sigPath, '-m', filePath]);
    } catch (error) {
      const status = error && typeof error === 'object' && 'status' in error ? ` (minisign ${error.status})` : '';
      throw new UpdateSignatureError(`${platform} signature does not verify against the app public key${status}: ${entry.url}`);
    }
    log(`${platform} verified against the app public key for ${manifest.version}.`);
    verified.push(platform);
  }
  return verified;
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const args = process.argv.slice(2);
  const dev = args.includes('--dev');
  const manifestPath = args.find(arg => arg !== '--dev') ?? 'latest.json';
  let manifest;
  try {
    manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
  } catch (error) {
    throw new UpdateManifestError(`${manifestPath} is not JSON: ${error.message}`);
  }
  const tauri = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));
  verifyUpdateManifest(manifest, {
    pubkey: tauri.plugins?.updater?.pubkey,
    platforms: dev ? DEV_CORE_UPDATE_PLATFORMS : UPDATE_PLATFORMS,
    log: line => console.log(line),
  });
}
