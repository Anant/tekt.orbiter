// Decides whether `./manage sync` may write a GitHub issue. The file is the source of truth
// only when GitHub still holds what we last synced. A GitHub-only edit is pulled back; both
// sides changing is a stop, because a blind `gh issue edit` would erase the GitHub side.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export function normalize(text) {
  return String(text ?? '').replace(/\r\n/g, '\n').trim();
}

/** The footer `manage sync` appends so a GitHub issue can be read on its own. */
export function stripFooter(body) {
  const text = String(body ?? '').replace(/\r\n/g, '\n');
  const marker = '\n---\n\nKept in the repository at `';
  const at = text.lastIndexOf(marker);
  if (at === -1) return normalize(text);
  const tail = text.slice(at);
  if (tail.includes('which is the source of truth') && tail.includes('./manage sync')) {
    return normalize(text.slice(0, at));
  }
  return normalize(text);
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
  return front.replace(/^title:.*$/m, `title: ${title}`);
}

export function renderFile(front, body) {
  const matter = front.endsWith('\n') ? front : `${front}\n`;
  return `${matter}\n${normalize(body)}\n`;
}

/**
 * `last` is `{ title, body }` where `body` is the sha256 of the body last pushed or pulled.
 * Missing `last` plus any difference is a conflict: there is no baseline, so neither side wins.
 */
export function planSync({ localTitle, localBody, remoteTitle, remoteBody, last }) {
  const local = normalize(localBody);
  const remote = stripFooter(remoteBody);
  if (local === remote && localTitle === remoteTitle) return { action: 'same' };
  const known = last && typeof last.body === 'string' && typeof last.title === 'string';
  if (!known) {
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

export function remember(state, number, title, body) {
  return { ...state, [String(number)]: { title, body: digest(body) } };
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
  return `${normalize(body)}\n\n---\n\nKept in the repository at \`.manage/${fileName}\`, which is the source of truth — edit it there and run \`./manage sync ${number}\`.\n`;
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
  writeFileSync(path, `${JSON.stringify(state, null, 2)}\n`);
}

function arg(name) {
  const index = process.argv.indexOf(name);
  if (index === -1 || !process.argv[index + 1]) {
    throw new Error(`missing ${name}`);
  }
  return process.argv[index + 1];
}

function remoteOf(path) {
  const parsed = JSON.parse(readFileSync(path, 'utf8'));
  return {
    title: typeof parsed.title === 'string' ? parsed.title : '',
    body: typeof parsed.body === 'string' ? parsed.body : '',
  };
}

function main() {
  const command = process.argv[2];
  if (command === 'plan') {
    const filePath = arg('--file');
    const issue = readIssueFile(readFileSync(filePath, 'utf8'));
    const remote = remoteOf(arg('--remote'));
    const state = readState(arg('--state'));
    const number = arg('--number');
    const decision = planSync({
      localTitle: issue.title,
      localBody: issue.body,
      remoteTitle: remote.title,
      remoteBody: remote.body,
      last: state[String(number)] ?? null,
    });
    if (decision.action === 'conflict') {
      process.stderr.write(`${decision.reason}\n`);
      process.stderr.write(unifiedDiff(issue.body, remote.body, filePath));
    }
    process.stdout.write(decision.action);
    return;
  }
  if (command === 'body') {
    const filePath = arg('--file');
    const issue = readIssueFile(readFileSync(filePath, 'utf8'));
    const number = arg('--number');
    process.stdout.write(issueBody(filePath.split('/').pop(), number, issue.body));
    return;
  }
  if (command === 'record') {
    const filePath = arg('--file');
    const issue = readIssueFile(readFileSync(filePath, 'utf8'));
    const statePath = arg('--state');
    const number = arg('--number');
    writeState(statePath, remember(readState(statePath), number, issue.title, issue.body));
    return;
  }
  if (command === 'pull') {
    const filePath = arg('--file');
    const current = readFileSync(filePath, 'utf8');
    const remote = remoteOf(arg('--remote'));
    const { front } = splitFrontMatter(current);
    if (!front) throw new Error(`${filePath} has no front matter`);
    writeFileSync(filePath, renderFile(setFrontTitle(front, remote.title), stripFooter(remote.body)));
    const issue = readIssueFile(readFileSync(filePath, 'utf8'));
    const statePath = arg('--state');
    const number = arg('--number');
    writeState(statePath, remember(readState(statePath), number, issue.title, issue.body));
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
