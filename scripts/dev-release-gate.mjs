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
  // The workflow captures this process's stdout as the single word publish or skip.
  // `gh release view` and `gh release download` both write to stdout, so inherit
  // would make $action something other than those words and silently skip the matrix.
  // Tests point ORBIT_DEV_RELEASE_GH at a Node fake: Windows execFileSync('gh')
  // looks for gh.exe and would otherwise miss a PATH shim.
  const fake = process.env.ORBIT_DEV_RELEASE_GH;
  const output = fake
    ? execFileSync(process.execPath, [fake, ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })
    : execFileSync('gh', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
  if (args.includes('--json')) return output;
  if (output) process.stderr.write(output);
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
