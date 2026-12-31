// Decides whether `.manage/manage sync` may write a GitHub issue. The file is the source of truth
// only when GitHub still holds what we last synced. A GitHub-only edit is pulled back; both
// sides changing is a stop, because a blind `gh issue edit` would erase the GitHub side.
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, renameSync, unlinkSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { pathToFileURL } from 'node:url';

export function normalize(text) {
  return String(text ?? '').replace(/\r\n/g, '\n').trim();
}

// The block `issueBody` appends. Only this block is removed, so a note written after it on
// GitHub stays part of the body and can still conflict with a file edit.
const FOOTER_BLOCK =
  /\n\n---\n\nKept in the repository at `[^`\n]+`, which is the source of truth — edit it there and run `\.(?:manage)?\/manage sync [0-9]+`\.\n?/g;

/** Drop the generated sync footer, and keep any note someone wrote after it. */
export function stripFooter(body) {
  const text = String(body ?? '').replace(/\r\n/g, '\n');
  const matches = [...text.matchAll(FOOTER_BLOCK)];
  if (matches.length === 0) return normalize(text);
  const last = matches[matches.length - 1];
  let after = text.slice(last.index + last[0].length);
  if (after && !after.startsWith('\n')) after = `\n${after}`;
  return normalize(text.slice(0, last.index) + after);
}

export function digest(text) {
  return createHash('sha256').update(normalize(text), 'utf8').digest('hex');
}

export function splitFrontMatter(text) {
  const normalized = String(text ?? '').replace(/\r\n/g, '\n');
  if (!normalized.startsWith('---\n')) return { front: '', body: normalize(normalized) };
  const end = normalized.indexOf('\n---\n', 4);
  if (end === -1) return { front: '', body: normalize(normalized) };
  return {
    front: normalized.slice(0, end + 5),
    body: normalize(normalized.slice(end + 5).replace(/^\n/, '')),
  };
}

export function readIssueFile(text) {
  const { front, body } = splitFrontMatter(text);
  const title = /^title:[ \t]*(.*)$/m.exec(front)?.[1] ?? '';
  const issue = /^issue:[ \t]*(.*)$/m.exec(front)?.[1]?.trim() ?? '';
  const owner = /^owner:[ \t]*(.*)$/m.exec(front)?.[1]?.trim() ?? '';
  return { front, body, title, issue, owner };
}

export function setFrontTitle(front, title) {
  if (/[\r\n]/.test(title)) throw new Error('a title cannot contain a newline');
  if (!/^title:.*$/m.test(front)) throw new Error('front matter has no title');
  // A replacement string would treat `$&` and `$$` in a GitHub title as patterns.
  return front.replace(/^title:.*$/m, () => `title: ${title}`);
}

export function renderFile(front, body) {
  const matter = front.endsWith('\n') ? front : `${front}\n`;
  return `${matter}\n${normalize(body)}\n`;
}

/**
 * A baseline is `{ title, body, branch }` where `body` is the sha256 of the body last pushed
 * or pulled, and `branch` is the checkout that wrote it. Another branch's baseline does not
 * apply: checking out an older file must not look like a new local edit. Missing baseline
 * plus any difference is a conflict, so neither side wins.
 */
export function baselineApplies(last, branch) {
  if (!last || typeof last.body !== 'string' || typeof last.title !== 'string') return false;
  // No branch (a record written before baselines were scoped) does not apply. A match still
  // records the current checkout; a difference stops instead of being pushed.
  return last.branch === branch;
}

export function planSync({ localTitle, localBody, remoteTitle, remoteBody, last, branch = '' }) {
  const local = normalize(localBody);
  const remote = stripFooter(remoteBody);
  if (local === remote && localTitle === remoteTitle) return { action: 'same' };
  if (!baselineApplies(last, branch)) {
    return {
      action: 'conflict',
      reason: 'no record of the last sync, and the file and the GitHub issue differ',
    };
  }
  const localChanged = digest(local) !== last.body || localTitle !== last.title;
  const remoteChanged = digest(remote) !== last.body || remoteTitle !== last.title;
  if (remoteChanged && !localChanged) return { action: 'pull' };
  if (localChanged && !remoteChanged) return { action: 'push' };
  if (!localChanged && !remoteChanged) return { action: 'same' };
  return {
    action: 'conflict',
    reason: 'the file and the GitHub issue both changed since the last sync',
  };
}

export function remember(state, number, title, body, branch = '') {
  return { ...state, [String(number)]: { title, body: digest(body), branch } };
}

export function unifiedDiff(fileBody, githubBody, fileName) {
  const dir = mkdtempSync(join(tmpdir(), 'orbit-sync-'));
  const left = join(dir, 'file.md');
  const right = join(dir, 'github.md');
  const paint = text => (text.endsWith('\n') ? text : `${text}\n`);
  writeFileSync(left, paint(normalize(fileBody)));
  writeFileSync(right, paint(stripFooter(githubBody)));
  const result = spawnSync('diff', ['-u', '--label', fileName, '--label', 'github', left, right], {
    encoding: 'utf8',
  });
  return result.stdout || '';
}

export function issueBody(fileName, number, body) {
  return `${normalize(body)}\n\n---\n\nKept in the repository at \`.manage/${fileName}\`, which is the source of truth — edit it there and run \`.manage/manage sync ${number}\`.\n`;
}

function readState(path) {
  try {
    return JSON.parse(readFileSync(path, 'utf8'));
  } catch (error) {
    if (error && error.code === 'ENOENT') return {};
    throw error;
  }
}

function writeState(path, state) {
  // A crash mid-write must not leave partial JSON, or every later sync dies parsing it.
  const temporary = `${path}.${process.pid}.tmp`;
  writeFileSync(temporary, `${JSON.stringify(state, null, 2)}\n`);
  try {
    renameSync(temporary, path);
  } catch (error) {
    try {
      unlinkSync(temporary);
    } catch {
      // The rename error is the one to report.
    }
    throw error;
  }
}

function arg(name) {
  const index = process.argv.indexOf(name);
  if (index === -1 || process.argv[index + 1] === undefined || process.argv[index + 1] === '') {
    throw new Error(`missing ${name}`);
  }
  return process.argv[index + 1];
}

function optionalArg(name) {
  const index = process.argv.indexOf(name);
  if (index === -1) return '';
  const value = process.argv[index + 1];
  if (value === undefined || value.startsWith('--')) return '';
  return value;
}

function remoteOf(path) {
  const parsed = JSON.parse(readFileSync(path, 'utf8'));
  return {
    title: typeof parsed.title === 'string' ? parsed.title : '',
    body: typeof parsed.body === 'string' ? parsed.body : '',
  };
}

function writeSnapshot(path, issue, filePath) {
  writeFileSync(path, `${JSON.stringify({
    title: issue.title,
    body: issue.body,
    fileName: basename(filePath),
  })}\n`);
}

function readSnapshot(path) {
  const parsed = JSON.parse(readFileSync(path, 'utf8'));
  if (typeof parsed.title !== 'string' || typeof parsed.body !== 'string' || typeof parsed.fileName !== 'string') {
    throw new Error(`${path} is not a sync snapshot`);
  }
  return parsed;
}

function main() {
  const command = process.argv[2];
  if (command === 'plan') {
    const filePath = arg('--file');
    const issue = readIssueFile(readFileSync(filePath, 'utf8'));
    const remote = remoteOf(arg('--remote'));
    const state = readState(arg('--state'));
    const number = arg('--number');
    const branch = optionalArg('--branch');
    // The snapshot is the title and body this decision compared. Later steps use it instead
    // of reading the file again, which may have been saved while GitHub was in flight.
    writeSnapshot(arg('--snapshot'), issue, filePath);
    const decision = planSync({
      localTitle: issue.title,
      localBody: issue.body,
      remoteTitle: remote.title,
      remoteBody: remote.body,
      last: state[String(number)] ?? null,
      branch,
    });
    if (decision.action === 'conflict') {
      process.stderr.write(`${decision.reason}\n`);
      process.stderr.write(`file title: ${issue.title}\n`);
      process.stderr.write(`GitHub title: ${remote.title}\n`);
      process.stderr.write(unifiedDiff(issue.body, remote.body, filePath));
    }
    process.stdout.write(decision.action);
    return;
  }
  if (command === 'title') {
    process.stdout.write(readSnapshot(arg('--snapshot')).title);
    return;
  }
  if (command === 'body') {
    const snapshot = readSnapshot(arg('--snapshot'));
    const number = arg('--number');
    process.stdout.write(issueBody(snapshot.fileName, number, snapshot.body));
    return;
  }
  if (command === 'record') {
    const snapshot = readSnapshot(arg('--snapshot'));
    const statePath = arg('--state');
    const number = arg('--number');
    writeState(statePath, remember(
      readState(statePath),
      number,
      snapshot.title,
      snapshot.body,
      optionalArg('--branch'),
    ));
    return;
  }
  if (command === 'pull') {
    const filePath = arg('--file');
    const snapshot = readSnapshot(arg('--snapshot'));
    const current = readIssueFile(readFileSync(filePath, 'utf8'));
    if (!current.front) throw new Error(`${filePath} has no front matter`);
    if (current.title !== snapshot.title || normalize(current.body) !== normalize(snapshot.body)) {
      throw new Error('the file changed while sync was reading GitHub; nothing was written');
    }
    const remote = remoteOf(arg('--remote'));
    const body = stripFooter(remote.body);
    writeFileSync(filePath, renderFile(setFrontTitle(current.front, remote.title), body));
    const statePath = arg('--state');
    const number = arg('--number');
    writeState(statePath, remember(readState(statePath), number, remote.title, body, optionalArg('--branch')));
    return;
  }
  throw new Error(`unknown command ${command}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exit(1);
  }
}
