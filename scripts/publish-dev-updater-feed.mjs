// Uploads a verified latest.json for the rolling `dev` prerelease. The standing
// `updater-dev` feed is what Dev-channel installs poll. This script never writes
// the stable `updater` release, never marks Latest, and never uploads to a version tag.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compareSemver } from '../src/updates.mjs';

export const DEV_RELEASE_TAG = 'dev-latest';
export const DEV_FEED_TAG = 'updater-dev';
export const DEV_FEED_TITLE = 'Orbiter dev update manifest';
export const DEV_FEED_NOTES =
  'Stable address for Orbiter\'s Dev-channel update check. Replaced on every merge to dev. This is not an installer, and it is not the Latest download.';

function statusOf(gh, args) {
  try {
    const code = gh(args);
    return typeof code === 'number' ? code : 0;
  } catch (error) {
    const status = error && typeof error === 'object' ? error.status : undefined;
    if (status) return status;
    throw error;
  }
}

function capture(gh, args) {
  const output = gh(args);
  return typeof output === 'string' ? output : '';
}

function releaseAssets(gh) {
  const raw = capture(gh, ['release', 'view', DEV_FEED_TAG, '--json', 'assets']);
  if (!raw) throw Error('Could not read the updater-dev release assets.');
  let parsed;
  try {
    parsed = JSON.parse(raw);
  } catch (error) {
    throw Error(`updater-dev assets are not JSON: ${error.message}`);
  }
  return Array.isArray(parsed?.assets) ? parsed.assets : [];
}

/**
 * Reads the live Dev feed version.
 * A confirmed missing latest.json is empty, so a cancelled clobber can recover.
 * A network failure or malformed manifest still throws.
 */
export function readDevFeedVersion({ gh, missing = 'empty' } = {}) {
  if (statusOf(gh, ['release', 'view', DEV_FEED_TAG]) !== 0) {
    return missing === 'empty' ? '' : null;
  }
  const assets = releaseAssets(gh);
  if (!assets.some(asset => asset && asset.name === 'latest.json')) {
    if (missing === 'empty') return '';
    throw Error('updater-dev has no latest.json asset.');
  }
  const dir = mkdtempSync(join(tmpdir(), 'orbit-dev-feed-'));
  gh(['release', 'download', DEV_FEED_TAG, '--dir', dir, '--pattern', 'latest.json']);
  let manifest;
  try {
    manifest = JSON.parse(readFileSync(join(dir, 'latest.json'), 'utf8'));
  } catch (error) {
    throw Error(`updater-dev latest.json is not JSON: ${error.message}`);
  }
  if (!manifest?.version) throw Error('The dev updater feed has no version.');
  return manifest.version;
}

/** Newer or equal replaces. An older rolling build must not hide a newer one. */
export function devUpdaterFeedAction(candidateVersion, currentVersion) {
  if (!candidateVersion) throw Error('The candidate manifest has no version.');
  if (currentVersion == null || currentVersion === '') return 'replace';
  if (compareSemver(String(candidateVersion), String(currentVersion)) < 0) return 'keep';
  return 'replace';
}

export function publishDevUpdaterFeed({ tag = DEV_RELEASE_TAG, manifestPath, gh }) {
  if (tag !== DEV_RELEASE_TAG) {
    throw Error(`The dev updater feed is published from ${DEV_RELEASE_TAG}, not ${tag}.`);
  }
  const candidate = JSON.parse(readFileSync(manifestPath, 'utf8')).version;
  gh(['release', 'upload', DEV_RELEASE_TAG, manifestPath, '--clobber']);
  if (statusOf(gh, ['release', 'view', DEV_FEED_TAG]) !== 0) {
    gh([
      'release', 'create', DEV_FEED_TAG, manifestPath,
      '--prerelease', '--latest=false',
      '--title', DEV_FEED_TITLE, '--notes', DEV_FEED_NOTES,
    ]);
    console.error(`Publishing ${candidate} as the dev updater feed.`);
    return 'create';
  }
  gh(['release', 'edit', DEV_FEED_TAG, '--prerelease', '--latest=false', '--title', DEV_FEED_TITLE, '--notes', DEV_FEED_NOTES]);
  const current = readDevFeedVersion({ gh, missing: 'empty' });
  if (!current) {
    gh(['release', 'upload', DEV_FEED_TAG, manifestPath, '--clobber']);
    console.error(`Restoring the missing dev updater feed with ${candidate}.`);
    return 'restore';
  }
  if (devUpdaterFeedAction(candidate, current) === 'keep') {
    console.error(`Leaving the dev updater feed at ${current}. ${candidate} is older.`);
    return 'keep';
  }
  const latest = readDevFeedVersion({ gh, missing: 'empty' });
  if (latest && devUpdaterFeedAction(candidate, latest) === 'keep') {
    console.error(`The dev updater feed moved ahead to ${latest}. Leaving it.`);
    return 'keep';
  }
  gh(['release', 'upload', DEV_FEED_TAG, manifestPath, '--clobber']);
  console.error(`Replacing the dev updater feed ${latest || current} with ${candidate}.`);
  return 'replace';
}

function ghCli(args) {
  if (args.includes('--json')) {
    return execFileSync('gh', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
  }
  execFileSync('gh', args, { stdio: 'inherit' });
  return '';
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  publishDevUpdaterFeed({ tag: process.argv[2] ?? DEV_RELEASE_TAG, manifestPath: process.argv[3] ?? 'latest.json', gh: ghCli });
}
