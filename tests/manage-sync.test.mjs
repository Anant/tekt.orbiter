import test from 'node:test';
import assert from 'node:assert/strict';
import { execFile, execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, chmodSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';
import { digest, issueBody, planSync, setFrontTitle, stripFooter } from '../scripts/manage-sync.mjs';

const run = promisify(execFile);
// Windows finds System32ash.exe (WSL) before PATH, and WSL cannot read this checkout's path or
// run the stub `gh`. Git for Windows ships the bash `manage` is written for.
const bash = process.platform === 'win32'
  ? join(execFileSync('git', ['--exec-path'], { encoding: 'utf8' }).trim(), '..', '..', '..', 'bin', 'bash.exe')
  : 'bash';
const repo = fileURLToPath(new URL('..', import.meta.url));
const manage = join(repo, '.manage', 'manage');
const footer = (body, name = 'issue.0010.sample.md') => issueBody(name, '10', body);

const sample = (body, title = 'Sample') => `---
issue: 10
title: ${title}
state: open
opened: 2026-12-08
closed:
github: https://github.com/Anant/tekt.orbiter/issues/10
owner: file
arkitype: []
prerequisites: []
---

${body}
`;

function layout(body, remoteBody, title = 'Sample', remoteTitle = title) {
  const root = mkdtempSync(join(tmpdir(), 'orbit-sync-'));
  const bin = join(root, 'bin');
  mkdirSync(join(root, '.manage'), { recursive: true });
  mkdirSync(bin);
  const file = join(root, '.manage', 'issue.0010.sample.md');
  writeFileSync(file, sample(body, title));
  const view = join(root, 'view.json');
  writeFileSync(view, JSON.stringify({ title: remoteTitle, body: remoteBody }));
  const log = join(root, 'gh.log');
  writeFileSync(log, '');
  writeFileSync(join(bin, 'gh'), `#!/bin/sh
printf '%s\\n' "$*" >> "$GH_LOG"
if [ "$1" = issue ] && [ "$2" = view ]; then
  cat "$GH_VIEW"
  exit 0
fi
if [ "$1" = issue ] && [ "$2" = edit ]; then
  title=""
  file=""
  shift 2
  while [ $# -gt 0 ]; do
    case "$1" in
      -t) title="$2"; shift 2 ;;
      -F) file="$2"; shift 2 ;;
      *) shift ;;
    esac
  done
  if [ -n "$GH_ON_EDIT" ]; then
    "$GH_ON_EDIT"
  fi
  GH_TITLE="$title" GH_BODY_FILE="$file" node -e "const fs=require('fs'); const body=fs.readFileSync(process.env.GH_BODY_FILE,'utf8'); fs.writeFileSync(process.env.GH_VIEW, JSON.stringify({title:process.env.GH_TITLE, body}));"
  exit 0
fi
echo "unexpected: $*" >&2
exit 1
`);
  chmodSync(join(bin, 'gh'), 0o755);
  const env = {
    ...process.env,
    MANAGE_ROOT: root,
    GH_LOG: log,
    GH_VIEW: view,
    PATH: `${bin}${delimiter}${process.env.PATH}`,
  };
  return { root, file, view, log, env };
}

function calls(log) {
  return readFileSync(log, 'utf8').split('\n').filter(Boolean);
}

async function sync(env, args = []) {
  return run(bash, [manage, 'sync', ...args], { env, cwd: repo });
}

test('sync resolves a relative management root from another directory even with CDPATH set', async () => {
  const fixture = layout('Hello', footer('Hello'));
  try {
    const env = { ...fixture.env, MANAGE_ROOT: 'bin/..', CDPATH: '.' };
    const result = await run(bash, [manage, 'sync', '10', '--dry-run'], { env, cwd: fixture.root });
    assert.match(result.stdout, /already match/);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('the footer manage adds is not part of the compared body', () => {
  const current = footer('# Sample\n\nHello');
  assert.ok(current.includes('`.manage/manage sync 10`'));
  assert.equal(stripFooter(current), '# Sample\n\nHello');
  assert.equal(stripFooter(current.replace('.manage/manage', './manage')), '# Sample\n\nHello');
  assert.equal(stripFooter('# Sample\n\nHello'), '# Sample\n\nHello');
});

test('a note appended after the footer stays in the body', () => {
  const appended = `${footer('# Sample\n\nHello')}\nNew requirement`;
  assert.equal(stripFooter(appended), '# Sample\n\nHello\nNew requirement');
  const last = { title: 'Sample', body: digest('# Sample\n\nHello'), branch: '' };
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nHello',
    remoteTitle: 'Sample',
    remoteBody: appended,
    last,
  }).action, 'pull');
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nFile edit',
    remoteTitle: 'Sample',
    remoteBody: appended,
    last,
  }).action, 'conflict');
});

test('a title is copied literally, including replacement tokens', () => {
  const front = '---\ntitle: Old\n---\n';
  assert.equal(setFrontTitle(front, 'Use $& $$ $\''), '---\ntitle: Use $& $$ $\'\n---\n');
});

test('a baseline recorded on another branch is not a local edit', () => {
  const last = { title: 'Sample', body: digest('# Sample\n\nHello'), branch: 'work' };
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nOlder',
    remoteTitle: 'Sample',
    remoteBody: footer('# Sample\n\nHello'),
    last,
    branch: 'main',
  }).action, 'conflict');
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nOlder',
    remoteTitle: 'Sample',
    remoteBody: footer('# Sample\n\nHello'),
    last,
    branch: 'work',
  }).action, 'push');
});

test('a GitHub-only edit is a pull, a file-only edit is a push, and both is a stop', () => {
  const last = { title: 'Sample', body: digest('# Sample\n\nHello'), branch: '' };
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nHello',
    remoteTitle: 'Sample',
    remoteBody: footer('# Sample\n\nHello'),
    last,
  }).action, 'same');
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nHello from the file',
    remoteTitle: 'Sample',
    remoteBody: footer('# Sample\n\nHello'),
    last,
  }).action, 'push');
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nHello',
    remoteTitle: 'From GitHub',
    remoteBody: footer('# Sample\n\nHello from GitHub'),
    last,
  }).action, 'pull');
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nFile edit',
    remoteTitle: 'Sample',
    remoteBody: footer('# Sample\n\nGitHub edit'),
    last,
  }).action, 'conflict');
  assert.equal(planSync({
    localTitle: 'Sample',
    localBody: '# Sample\n\nFile edit',
    remoteTitle: 'Sample',
    remoteBody: footer('# Sample\n\nGitHub edit'),
    last: null,
  }).action, 'conflict');
});

test('sync pushes a file-only edit, pulls a GitHub-only edit, and stops when both changed', async () => {
  const body = '# Sample\n\nHello';
  const fixture = layout(body, footer(body));
  try {
    const matched = await sync(fixture.env);
    assert.match(matched.stdout, /already matches/);
    assert.equal(calls(fixture.log).some(line => line.includes('edit')), false);

    writeFileSync(fixture.file, sample('# Sample\n\nHello from the file'));
    writeFileSync(fixture.log, '');
    const pushed = await sync(fixture.env);
    assert.match(pushed.stdout, /synced/);
    assert.equal(calls(fixture.log).some(line => line.startsWith('issue edit')), true);
    assert.match(readFileSync(fixture.file, 'utf8'), /Hello from the file/);

    writeFileSync(fixture.view, JSON.stringify({
      title: 'From GitHub',
      body: footer('# Sample\n\nHello from GitHub'),
    }));
    writeFileSync(fixture.log, '');
    const pulled = await sync(fixture.env);
    assert.match(pulled.stdout, /pulled/);
    assert.equal(calls(fixture.log).some(line => line.includes('edit')), false);
    const pulledFile = readFileSync(fixture.file, 'utf8');
    assert.match(pulledFile, /title: From GitHub/);
    assert.match(pulledFile, /Hello from GitHub/);
    assert.doesNotMatch(pulledFile, /Hello from the file/);

    writeFileSync(fixture.file, sample('# Sample\n\nBoth file', 'From GitHub'));
    writeFileSync(fixture.view, JSON.stringify({
      title: 'From GitHub',
      body: footer('# Sample\n\nBoth GitHub'),
    }));
    writeFileSync(fixture.log, '');
    await assert.rejects(() => sync(fixture.env), error => {
      assert.equal(error.code, 1);
      assert.match(error.stderr, /both changed|not synced/);
      assert.match(error.stderr, /Both file/);
      assert.match(error.stderr, /Both GitHub/);
      return true;
    });
    assert.match(readFileSync(fixture.file, 'utf8'), /Both file/);
    assert.equal(calls(fixture.log).some(line => line.includes('edit')), false);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('dry-run prints a push and does not edit GitHub or the file', async () => {
  const body = '# Sample\n\nHello';
  const fixture = layout(body, footer(body));
  try {
    await sync(fixture.env);
    const before = readFileSync(fixture.file, 'utf8');
    writeFileSync(fixture.file, sample('# Sample\n\nEdited'));
    writeFileSync(fixture.log, '');
    const dry = await sync(fixture.env, ['--dry-run']);
    assert.match(dry.stdout, /would push/);
    assert.equal(calls(fixture.log).some(line => line.includes('edit')), false);
    assert.match(readFileSync(fixture.file, 'utf8'), /Edited/);
    assert.notEqual(readFileSync(fixture.file, 'utf8'), before);
    const state = readFileSync(join(fixture.root, '.manage', '.sync-state.json'), 'utf8');
    assert.equal(JSON.parse(state)['10'].body, digest(body));
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('an edit saved during the push is not recorded as what GitHub received', async () => {
  const body = '# Sample\n\nHello';
  const fixture = layout(body, footer(body));
  try {
    await sync(fixture.env);
    writeFileSync(fixture.file, sample('# Sample\n\nB'));
    const hook = join(fixture.root, 'during-edit.sh');
    writeFileSync(hook, `#!/bin/sh\ncat > '${fixture.file}' <<'END'\n${sample('# Sample\n\nC')}END`);
    chmodSync(hook, 0o755);
    writeFileSync(fixture.log, '');
    const pushed = await sync({ ...fixture.env, GH_ON_EDIT: hook });
    assert.match(pushed.stdout, /synced/);
    assert.match(readFileSync(fixture.file, 'utf8'), /\nC\n/);
    const state = JSON.parse(readFileSync(join(fixture.root, '.manage', '.sync-state.json'), 'utf8'));
    assert.equal(state['10'].body, digest('# Sample\n\nB'));
    writeFileSync(fixture.log, '');
    const again = await sync(fixture.env);
    assert.match(again.stdout, /synced/);
    assert.equal(calls(fixture.log).some(line => line.startsWith('issue edit')), true);
    assert.match(readFileSync(fixture.file, 'utf8'), /\nC\n/);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

test('pull leaves a file that changed after the plan', async () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-sync-'));
  const file = join(root, 'issue.0010.sample.md');
  const remote = join(root, 'remote.json');
  const snap = join(root, 'snap.json');
  const state = join(root, 'state.json');
  writeFileSync(file, sample('# Sample\n\nNewer local'));
  writeFileSync(remote, JSON.stringify({ title: 'From GitHub', body: footer('# Sample\n\nFrom GitHub') }));
  writeFileSync(snap, JSON.stringify({
    title: 'Sample',
    body: '# Sample\n\nHello',
    fileName: 'issue.0010.sample.md',
  }));
  try {
    await assert.rejects(() => run('node', [
      join(repo, 'scripts/manage-sync.mjs'), 'pull',
      '--file', file,
      '--remote', remote,
      '--state', state,
      '--number', '10',
      '--snapshot', snap,
      '--branch', 'main',
    ]), error => {
      assert.match(error.stderr, /nothing was written/);
      return true;
    });
    assert.match(readFileSync(file, 'utf8'), /Newer local/);
    assert.throws(() => readFileSync(state, 'utf8'));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('a note after the footer is pulled, and a conflict names both titles', async () => {
  const body = '# Sample\n\nHello';
  const fixture = layout(body, footer(body));
  try {
    await sync(fixture.env);
    writeFileSync(fixture.view, JSON.stringify({ title: 'Use $&', body: `${footer(body)}\nNew requirement` }));
    const pulled = await sync(fixture.env);
    assert.match(pulled.stdout, /pulled/);
    const pulledFile = readFileSync(fixture.file, 'utf8');
    assert.match(pulledFile, /title: Use \$&$/m);
    assert.match(pulledFile, /New requirement/);
    assert.doesNotMatch(pulledFile, /source of truth/);

    writeFileSync(fixture.file, sample('# Sample\n\nFile edit', 'Use $&'));
    writeFileSync(fixture.view, JSON.stringify({
      title: 'GitHub title',
      body: `${footer('# Sample\n\nHello\nNew requirement')}\nAnother note`,
    }));
    writeFileSync(fixture.log, '');
    await assert.rejects(() => sync(fixture.env), error => {
      assert.equal(error.code, 1);
      assert.match(error.stderr, /file title: Use \$&/);
      assert.match(error.stderr, /GitHub title: GitHub title/);
      assert.match(error.stderr, /Another note/);
      assert.doesNotMatch(error.stderr, /source of truth/);
      return true;
    });
    assert.match(readFileSync(fixture.file, 'utf8'), /File edit/);
    assert.equal(calls(fixture.log).some(line => line.includes('edit')), false);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});

async function git(root, args) {
  await run('git', ['-C', root, '-c', 'user.email=orbit@example.com', '-c', 'user.name=Orbit', ...args]);
}

test('checking out another branch does not push its older file over a pulled edit', async () => {
  const body = '# Sample\n\nHello';
  const fixture = layout(body, footer(body));
  try {
    await git(fixture.root, ['init', '-b', 'work']);
    await git(fixture.root, ['add', '.manage/issue.0010.sample.md']);
    await git(fixture.root, ['commit', '-m', 'base']);
    await sync(fixture.env);
    writeFileSync(fixture.view, JSON.stringify({ title: 'Sample', body: footer('# Sample\n\nFrom GitHub') }));
    await sync(fixture.env);
    await git(fixture.root, ['add', '.manage/issue.0010.sample.md']);
    await git(fixture.root, ['commit', '-m', 'pulled']);
    await git(fixture.root, ['checkout', '-b', 'main', 'HEAD~1']);
    writeFileSync(fixture.log, '');
    await assert.rejects(() => sync(fixture.env), error => {
      assert.equal(error.code, 1);
      assert.match(error.stderr, /no record of the last sync/);
      return true;
    });
    const file = readFileSync(fixture.file, 'utf8');
    assert.match(file, /Hello/);
    assert.doesNotMatch(file, /From GitHub/);
    assert.equal(calls(fixture.log).some(line => line.includes('edit')), false);
  } finally {
    rmSync(fixture.root, { recursive: true, force: true });
  }
});
