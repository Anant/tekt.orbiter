// Downstream Dev jobs must not treat a Mac job result as proof that a DMG or
// updater fragment was uploaded. Job-level continue-on-error reports success
// after a failed Mac build, and a cancelled runner never writes these flags.
import { readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export function macArtifactUploaded(flag) {
  return flag === 'true';
}

function walk(dir, found = []) {
  let names;
  try {
    names = readdirSync(dir);
  } catch {
    return found;
  }
  for (const name of names) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, found);
    else found.push(path);
  }
  return found;
}

export function bundleHasDmg(dir) {
  return walk(dir).some(path => path.endsWith('.dmg'));
}

export function fragmentPresent(path) {
  try {
    return statSync(path).isFile();
  } catch {
    return false;
  }
}

/** Fatal only when the Mac job recorded a successful upload and the file is gone. */
export function macBundleCheck({ uploaded, present }) {
  if (macArtifactUploaded(uploaded) && !present) {
    return { ok: false, include: false, message: 'macOS Apple Silicon recorded a DMG upload, but no DMG was downloaded.' };
  }
  if (present) return { ok: true, include: true, message: 'macOS Apple Silicon artifacts are included in this stamp.' };
  return {
    ok: true,
    include: false,
    message: 'macOS Apple Silicon was omitted from this Dev prerelease. Linux x64 and Windows x64 still publish.',
  };
}

export function macFragmentCheck({ uploaded, present }) {
  if (macArtifactUploaded(uploaded) && !present) {
    return { ok: false, include: false, message: 'macOS Apple Silicon recorded an updater fragment upload, but the fragment was not downloaded.' };
  }
  if (present) return { ok: true, include: true, message: 'macOS Apple Silicon updater fragment is included in this stamp.' };
  return {
    ok: true,
    include: false,
    message: 'macOS Apple Silicon was omitted from this Dev prerelease. Publishing latest.json for the platforms that signed.',
  };
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const kind = process.argv[2];
  const uploaded = process.argv[3] ?? '';
  const target = process.argv[4] ?? '';
  if (kind !== 'bundle' && kind !== 'fragment') {
    throw Error('Pass bundle or fragment, the upload flag, and the path to inspect.');
  }
  const result = kind === 'bundle'
    ? macBundleCheck({ uploaded, present: bundleHasDmg(target) })
    : macFragmentCheck({ uploaded, present: fragmentPresent(target) });
  if (!result.ok) {
    console.error(result.message);
    process.exit(1);
  }
  if (!result.include) console.log(`::warning::${result.message}`);
  else console.log(result.message);
}
