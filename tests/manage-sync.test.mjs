import test from 'node:test';
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, chmodSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';
import { digest, issueBody, planSync, stripFooter } from '../scripts/manage-sync.mjs';

const run = promisify(execFile);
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
    PATH: `${bin}:${process.env.PATH}`,
  };
  return { root, file, view, log, env };
}

function calls(log) {
  return readFileSync(log, 'utf8').split('\n').filter(Boolean);
}

async function sync(env, args = []) {
  return run('bash', [manage, 'sync', ...args], { env, cwd: repo });
}

test('the footer manage adds is not part of the compared body', () => {
  assert.equal(stripFooter(`${footer('# Sample\n\nHello')}`), '# Sample\n\nHello');
  assert.equal(stripFooter('# Sample\n\nHello'), '# Sample\n\nHello');
});

test('a GitHub-only edit is a pull, a file-only edit is a push, and both is a stop', () => {
  const last = { title: 'Sample', body: digest('# Sample\n\nHello') };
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
