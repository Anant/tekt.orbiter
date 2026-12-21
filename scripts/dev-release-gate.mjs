// Whether this run may touch the rolling `dev-latest` release.
// A rerun keeps its original run number, so an older stamp must stop before the
// tag moves or any live asset is replaced.
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { compareSemver } from '../src/updates.mjs';
import { readDevFeedVersion } from './publish-dev-updater-feed.mjs';

export function devReleaseAction(candidateVersion, currentVersion) {
  if (!candidateVersion) throw Error('The candidate dev version is missing.');
  if (currentVersion == null || currentVersion === '') return 'publish';
  if (compareSemver(String(candidateVersion), String(currentVersion)) > 0) return 'publish';
  return 'skip';
}

function ghCli(args) {
  if (args.includes('--json')) {
    return execFileSync('gh', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  }
  // The workflow captures stdout; a release summary on stdout would hide publish/skip.
  execFileSync('gh', args, { stdio: ['ignore', 'ignore', 'inherit'] });
  return 0;
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const candidate = process.argv[2];
  const current = readDevFeedVersion({ gh: ghCli, missing: 'empty' });
  const action = devReleaseAction(candidate, current);
  if (action === 'skip') {
    console.error(`Leaving dev-latest as it is. ${candidate} is not newer than the live feed ${current}.`);
  } else {
    console.error(current ? `Publishing ${candidate} over ${current}.` : `Publishing ${candidate} as the first dev feed.`);
  }
  console.log(action);
}
