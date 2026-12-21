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
    return code ?? 0;
  } catch (error) {
    const status = error && typeof error === 'object' ? error.status : undefined;
    if (status) return status;
    throw error;
  }
}

function feedVersion(gh) {
  const dir = mkdtempSync(join(tmpdir(), 'orbit-dev-feed-'));
  gh(['release', 'download', DEV_FEED_TAG, '--dir', dir, '--pattern', 'latest.json']);
  const version = JSON.parse(readFileSync(join(dir, 'latest.json'), 'utf8')).version;
  if (!version) throw Error('The dev updater feed has no version.');
  return version;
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
  const current = feedVersion(gh);
  if (devUpdaterFeedAction(candidate, current) === 'keep') {
    console.error(`Leaving the dev updater feed at ${current}. ${candidate} is older.`);
    return 'keep';
  }
  const latest = feedVersion(gh);
  if (devUpdaterFeedAction(candidate, latest) === 'keep') {
    console.error(`The dev updater feed moved ahead to ${latest}. Leaving it.`);
    return 'keep';
  }
  gh(['release', 'upload', DEV_FEED_TAG, manifestPath, '--clobber']);
  console.error(`Replacing the dev updater feed ${latest} with ${candidate}.`);
  return 'replace';
}

function ghCli(args) {
  execFileSync('gh', args, { stdio: 'inherit' });
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  publishDevUpdaterFeed({ tag: process.argv[2] ?? DEV_RELEASE_TAG, manifestPath: process.argv[3] ?? 'latest.json', gh: ghCli });
}
