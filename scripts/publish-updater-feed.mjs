// Uploads a verified latest.json. The versioned release always gets it. The standing
// `updater` feed is what installed apps poll, so an older tag must not replace a newer one.
// That release is never marked Latest: it hosts the feed, and Latest is the download page.
// The feed is read again immediately before that upload: a concurrency group would cancel
// a queued manifest job, and that job would never upload the versioned release.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { updaterFeedAction } from './updater-feed.mjs';

export const UPDATER_TITLE = 'Orbiter update manifest';
export const UPDATER_NOTES = 'Stable address for Orbiter\'s update check. Replaced on every release, including prereleases. This is not an installer.';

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
  const dir = mkdtempSync(join(tmpdir(), 'orbit-feed-'));
  gh(['release', 'download', 'updater', '--dir', dir, '--pattern', 'latest.json']);
  const version = JSON.parse(readFileSync(join(dir, 'latest.json'), 'utf8')).version;
  if (!version) throw Error('The updater feed has no version.');
  return version;
}

/**
 * `gh` runs one gh invocation and returns its status, or throws. A missing `updater`
 * release is a status from `release view`, not a thrown error.
 */
export function publishUpdaterFeed({ tag, manifestPath, gh }) {
  if (!tag?.startsWith('v')) throw Error('Pass the release tag, for example v0.3.0-alpha.4.');
  const candidate = JSON.parse(readFileSync(manifestPath, 'utf8')).version;
  gh(['release', 'upload', tag, manifestPath, '--clobber']);
  if (statusOf(gh, ['release', 'view', 'updater']) !== 0) {
    gh(['release', 'create', 'updater', manifestPath, '--prerelease', '--latest=false', '--title', UPDATER_TITLE, '--notes', UPDATER_NOTES]);
    console.error(`Publishing ${candidate} as the updater feed.`);
    return 'create';
  }
  // Created earlier as "Orbit update manifest". A later publish only replaced latest.json,
  // so the standing release kept the old title. Set it every time, including a keep.
  // --latest=false on every edit: a title refresh must not make this release the download page.
  gh(['release', 'edit', 'updater', '--latest=false', '--title', UPDATER_TITLE, '--notes', UPDATER_NOTES]);
  const current = feedVersion(gh);
  if (updaterFeedAction(candidate, current) === 'keep') {
    console.error(`Leaving the updater feed at ${current}. ${candidate} is older.`);
    return 'keep';
  }
  const latest = feedVersion(gh);
  if (updaterFeedAction(candidate, latest) === 'keep') {
    console.error(`The updater feed moved ahead to ${latest}. Leaving it.`);
    return 'keep';
  }
  gh(['release', 'upload', 'updater', manifestPath, '--clobber']);
  console.error(`Replacing the updater feed ${latest} with ${candidate}.`);
  return 'replace';
}

function ghCli(args) {
  execFileSync('gh', args, { stdio: 'inherit' });
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  publishUpdaterFeed({ tag: process.argv[2], manifestPath: process.argv[3] ?? 'latest.json', gh: ghCli });
}
