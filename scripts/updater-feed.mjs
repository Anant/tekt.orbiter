// Whether this manifest may replace the standing `updater` feed.
// Installed apps poll that one file. An older tag must not hide a newer one.
// The same version may replace it: that is how a repaired manifest is published.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { compareSemver, isDevVersion } from '../src/updates.mjs';

/**
 * Whether this manifest may replace the standing feed.
 * A dev build follows the latest tag; it must not publish over it.
 * A real tag replaces a dev version that was left on the feed, and any older tag.
 */
export function updaterFeedAction(candidateVersion, currentVersion) {
  if (!candidateVersion) throw Error('The candidate manifest has no version.');
  if (isDevVersion(candidateVersion)) return 'keep';
  if (currentVersion == null || currentVersion === '') return 'replace';
  if (isDevVersion(currentVersion)) return 'replace';
  if (compareSemver(String(candidateVersion), String(currentVersion)) < 0) return 'keep';
  return 'replace';
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const candidate = JSON.parse(readFileSync(process.argv[2], 'utf8')).version;
  const current = process.argv[3] ? JSON.parse(readFileSync(process.argv[3], 'utf8')).version : '';
  const action = updaterFeedAction(candidate, current);
  if (action === 'keep') {
    const why = isDevVersion(candidate) ? `${candidate} is a dev build and follows the feed.` : `${candidate} is older.`;
    console.error(`Leaving the updater feed at ${current || 'empty'}. ${why}`);
  } else if (current) {
    console.error(`Replacing the updater feed ${current} with ${candidate}.`);
  } else {
    console.error(`Publishing ${candidate} as the updater feed.`);
  }
  console.log(action);
}
