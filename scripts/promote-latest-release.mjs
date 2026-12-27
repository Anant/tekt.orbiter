// Whether this tag may become GitHub Latest. Latest is the download page.
// An older tag that finishes after a newer one must not take the page back.
// The same version may: that is a rebuild of the release people are already downloading.
// The read is repeated immediately before the edit. Two tags can pass the first read
// together, and the one that lost the race has to notice the page moved.
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { compareSemver, isDevVersion, isVersion } from '../src/updates.mjs';

export function latestReleaseAction(candidateTag, currentTag) {
  const candidate = String(candidateTag ?? '').trim().replace(/^v/, '');
  if (!isVersion(candidate)) throw Error(`Not a version: ${candidateTag}`);
  if (isDevVersion(candidate)) return 'keep';
  if (currentTag == null || String(currentTag).trim() === '') return 'replace';
  const current = String(currentTag).trim().replace(/^v/, '');
  if (!isVersion(current)) return 'replace';
  if (compareSemver(candidate, current) < 0) return 'keep';
  return 'replace';
}

/**
 * `readLatest` returns the tag GitHub currently calls Latest, or '' when there is none.
 * `gh` runs one gh invocation. A keep does not edit: the release was opened with
 * make_latest false, and an edit here is how an older tag would take the page.
 */
export function promoteLatestRelease({ tag, gh, readLatest }) {
  if (!tag?.startsWith('v')) throw Error('Pass the release tag, for example v0.3.0-alpha.4.');
  const current = readLatest();
  if (latestReleaseAction(tag, current) === 'keep') {
    const why = isDevVersion(tag.replace(/^v/, '')) ? `${tag} is a dev build.` : `${tag} is older than ${current}.`;
    console.error(`Leaving Latest at ${current || 'empty'}. ${why}`);
    return 'keep';
  }
  const again = readLatest();
  if (latestReleaseAction(tag, again) === 'keep') {
    console.error(`Latest moved ahead to ${again}. Leaving it.`);
    return 'keep';
  }
  gh(['release', 'edit', tag, '--prerelease=false', '--latest']);
  console.error(`Marking ${tag} as Latest. It was ${again || 'empty'}.`);
  return 'replace';
}

function ghCli(args) {
  execFileSync('gh', args, { stdio: 'inherit' });
}

function readLatestTag() {
  try {
    return execFileSync('gh', ['api', 'repos/{owner}/{repo}/releases/latest', '--jq', '.tag_name'], {
      encoding: 'utf8',
    }).trim().replace(/^"|"$/g, '');
  } catch (error) {
    const stderr = error && typeof error === 'object' && 'stderr' in error && error.stderr ? error.stderr.toString() : '';
    const message = `${error instanceof Error ? error.message : ''} ${stderr}`;
    if (/\b404\b|Not Found/.test(message)) return '';
    throw error;
  }
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  promoteLatestRelease({ tag: process.argv[2], gh: ghCli, readLatest: readLatestTag });
}
