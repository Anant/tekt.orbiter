import { signedOutFromImport } from '../../browser-extension/background/link-state.js';
import test from 'node:test';
import assert from 'node:assert/strict';
import { asker as makeAsker, batchEnvelope, geminiPage, newContext, notesOf, isIncomplete, markIncomplete, projectSweep } from '../../browser-extension/providers.js';
import { importOne, scanner, nothing, GEMINI_PROMPT, GEMINI_CHAT, GEMINI_GEM, geminiRoutes, geminiBody } from './_helpers.mjs';

test('Gemini gems are bots, preset catalog is not requested, and the prompt is not stored', async () => {
  const ask = geminiRoutes({
    CNgdBe: (_url, headers, posted) => {
      assert.equal(headers['x-goog-ext-73010989-jspb'], '[0]');
      assert.equal(headers['X-Same-Domain'], '1');
      const { at, rpc, payload } = geminiBody(posted);
      assert.equal(at, 'session-token');
      assert.equal(rpc, 'CNgdBe');
      assert.notEqual(payload[0], 3);
      const retired = ['Gone', '', GEMINI_PROMPT];
      retired[16] = [3];
      const rows = payload[0] === 2
        ? [
          [GEMINI_GEM, ['Field guide', 'a blurb', GEMINI_PROMPT]],
          ['retiredgem', retired],
          ['not a valid id', ['Skipped']],
        ]
        : [['gem-coding-partner', ['Coding partner', 'preset-like', GEMINI_PROMPT]]];
      return { body: [null, '', rows] };
    },
  });
  const context = newContext();
  const found = await scanner('gemini-gems').scan(ask, nothing, context);
  assert.deepEqual(found.map(item => [item.id, item.title, item.url, item.tags, item.type]), [
    [`gemini-gem-${GEMINI_GEM}`, 'Field guide', `https://gemini.google.com/gem/${GEMINI_GEM}`, ['bot'], 'project'],
    ['gemini-gem-gem-coding-partner', 'Coding partner', 'https://gemini.google.com/gem/gem-coding-partner', ['bot'], 'project'],
  ]);
  assert.equal(JSON.stringify(found).includes(GEMINI_PROMPT), false);
  assert.equal(context.geminiGems.has(GEMINI_GEM), true);
  assert.equal(context.geminiGemsIncomplete, true);
  assert.match(notesOf(found).join(' '), /cannot store/);
  assert.equal(scanner('gemini-gems').sweeps, undefined);
  assert.equal(projectSweep(scanner('gemini-gems').sweeps, found), null);
  const kinds = ask.seen.filter(url => url.includes('rpcids=CNgdBe'));
  assert.equal(kinds.length, 2);
});

test('a bare Gemini gem list of three rows keeps every gem', async () => {
  const ask = geminiRoutes({
    CNgdBe: (_url, _headers, posted) => {
      const kind = geminiBody(posted).payload[0];
      if (kind !== 2) return { body: [null, '', []] };
      return { body: [['gem-one', ['First']], ['gem-two', ['Second']], ['gem-three', ['Third']]] };
    },
  });
  const found = await scanner('gemini-gems').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['First', 'Second', 'Third']);
});

test('Gemini chats keep the real URL, file under a gem, and do not store a message', async () => {
  const context = newContext();
  context.geminiGems.add(GEMINI_GEM);
  const ask = geminiRoutes({
    MaZiqc: () => ({
      body: [null, '', [[
        GEMINI_CHAT,
        'Orbit notes',
        'message body that must not be stored',
        null,
        null,
        [1760000000, 0],
        null,
        GEMINI_GEM,
      ]]],
    }),
  });
  const found = await scanner('gemini-chats').scan(ask, nothing, context);
  assert.equal(found.length, 1);
  assert.equal(found[0].id, 'gemini-c-aaaabbbbccccdddd');
  assert.equal(found[0].url, 'https://gemini.google.com/app/aaaabbbbccccdddd');
  assert.equal(found[0].id, 'gemini-c-aaaabbbbccccdddd');
  assert.equal(found[0].projectId, `gemini-gem-${GEMINI_GEM}`);
  assert.equal(found[0].updated, 1760000000000);
  assert.equal(JSON.stringify(found).includes('message body'), false);
  assert.equal(found[0].id.length <= 64 && /^[A-Za-z0-9-]+$/.test(found[0].id), true);
  assert.equal(isIncomplete(found), false);
});

test('a bare Gemini chat list of three rows keeps every chat', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const category = geminiBody(posted).payload[2];
      if (Array.isArray(category) && category[0] === 1) return { body: [null, '', []] };
      return { body: [['c_aa', 'A'], ['c_bb', 'B'], ['c_cc', 'C']] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['A', 'B', 'C']);
});

test('a Gemini rate limit is recorded so the rest of the import can stop', async () => {
  const context = newContext();
  const ask = geminiRoutes({
    CNgdBe: () => { throw Error('that service asked us to slow down. Try again in a minute.'); },
  });
  await assert.rejects(() => scanner('gemini-gems').scan(ask, nothing, context), /slow down/);
  assert.equal(context.rateLimited, true);
});

test('Gemini imports pinned chats that are not in the regular list', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const category = geminiBody(posted).payload[2];
      const pinned = Array.isArray(category) && category[0] === 1;
      const row = pinned ? ['c_pinnedonly', 'Pinned'] : ['c_regularonly', 'Regular'];
      return { body: [null, '', [row]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.title, item.url]), [
    ['Regular', 'https://gemini.google.com/app/regularonly'],
    ['Pinned', 'https://gemini.google.com/app/pinnedonly'],
  ]);
  assert.equal(isIncomplete(found), false);
});

test('a failed pinned Gemini list keeps the regular chats already read', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const category = geminiBody(posted).payload[2];
      if (Array.isArray(category) && category[0] === 1) throw Error('that request came back as 500.');
      return { body: [null, '', [['c_kept', 'Kept']]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.equal(found[0].title, 'Kept');
  assert.equal(found[0].url, 'https://gemini.google.com/app/kept');
  assert.equal(isIncomplete(found), true);
  assert.match(notesOf(found).join(' '), /500/);
  assert.doesNotMatch(notesOf(found).join(' '), /another page/);
});

test('Gemini follows a chat cursor, stops on a repeat, and a rate limit stops the walk', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const parsed = geminiBody(posted);
      const category = parsed.payload[2];
      if (Array.isArray(category) && category[0] === 1) return { body: [null, '', []] };
      const cursor = parsed.payload[1];
      if (cursor == null) return { body: [null, 'cursor-1', [['c_pageone', 'First']]] };
      if (cursor === 'cursor-1') return { body: [null, 'cursor-1', [['c_pagetwo', 'Second']]] };
      return { body: [null, 'cursor-2', [['c_pagethree', 'Third']]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['First', 'Second']);
  assert.equal(isIncomplete(found), true);
  assert.match(notesOf(found).join(' '), /another page/);

  let calls = 0;
  const slow = geminiRoutes({
    MaZiqc: () => {
      calls += 1;
      if (calls === 1) return { body: [null, 'next', [['c_kept', 'Kept']]] };
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
  });
  const partial = await scanner('gemini-chats').scan(slow, nothing);
  assert.equal(partial[0].title, 'Kept');
  assert.equal(calls, 2);
  assert.equal(isIncomplete(partial), true);
  assert.match(notesOf(partial).join(' '), /slow down/);
});

test('a full Gemini page with no cursor stays unfinished, and a short page ends', async () => {
  const full = geminiRoutes({
    MaZiqc: () => ({ body: [null, '', Array.from({ length: 20 }, (_, index) => [`c_row${index}`, 'Row'])] }),
  });
  const many = await scanner('gemini-chats').scan(full, nothing);
  assert.equal(many.length, 20);
  assert.equal(isIncomplete(many), true);

  const short = geminiRoutes({
    MaZiqc: () => ({ body: [null, null, [['c_only', 'Only']]] }),
  });
  const one = await scanner('gemini-chats').scan(short, nothing);
  assert.equal(one.length, 1);
  assert.equal(isIncomplete(one), false);
});

test('the Gemini import report redacts the session and does not record a title or token', async () => {
  const token = 'SECRET-AT-TOKEN';
  const sid = 'SECRET-SID';
  const title = 'SECRET TITLE';
  const inner = [null, '', [['c_visibleid', title]]];
  const frame = JSON.stringify([['wrb.fr', 'MaZiqc', JSON.stringify(inner)]]);
  const text = `)]}'\n${frame.length}\n${frame}`;
  const trace = [];
  const transport = async url => {
    if (new URL(url).pathname === '/app') {
      return { status: 200, text: `<html>"SNlM0e":"${token}","cfb2h":"boq_test","FdrFJe":"${sid}"</html>` };
    }
    return { status: 200, text };
  };
  const ask = makeAsker(transport, trace, 'Open gemini.google.com, sign in, and try again.');
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.equal(found[0].title, title);
  assert.equal(found[0].url, 'https://gemini.google.com/app/visibleid');
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /SECRET/);
  assert.doesNotMatch(copied, /visibleid/);
  assert.match(copied, /f\.sid=redacted/);
  assert.match(copied, /rpcids=MaZiqc/);
  const session = geminiPage(`"SNlM0e":"${token}","cfb2h":"boq_test","FdrFJe":"${sid}","S06Grb":"1234567890","oPEP7c":"owner@example.com"`);
  assert.equal(session.at, token);
  assert.equal(session.gaiaId, '1234567890');
  assert.equal(JSON.stringify(session).includes('owner@example.com'), false);
  assert.equal(batchEnvelope(text).batch.MaZiqc[2][0][1], title);
});

test('Gemini says when the list is not a list, and a missing page token is not a silent success', async () => {
  const ask = geminiRoutes({
    MaZiqc: () => ({ body: { detail: 'nope' } }),
    CNgdBe: () => ({ body: { detail: 'nope' } }),
  });
  await assert.rejects(() => scanner('gemini-chats').scan(ask, nothing), /could not find a list/);
  await assert.rejects(() => scanner('gemini-gems').scan(geminiRoutes({
    CNgdBe: () => ({ body: { detail: 'nope' } }),
  }), nothing), /could not find a list/);
});

test('an empty classic Gemini page is not the end when the sidebar list has chats', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      const sidebar = payload[0] === 29;
      const pinned = Array.isArray(payload[2]) && payload[2][0] === 1;
      if (pinned) return { body: [null, '', []] };
      if (!sidebar) return { body: [null, '', []] };
      return {
        body: [null, '', [[
          GEMINI_CHAT,
          'From the sidebar',
          'message body that must not be stored',
          null,
          null,
          [1760000000, 0],
          null,
          GEMINI_GEM,
        ]]],
      };
    },
  });
  const context = newContext();
  context.geminiGems.add(GEMINI_GEM);
  const found = await scanner('gemini-chats').scan(ask, nothing, context);
  assert.equal(found.length, 1);
  assert.equal(found[0].title, 'From the sidebar');
  assert.equal(found[0].url, 'https://gemini.google.com/app/aaaabbbbccccdddd');
  assert.equal(found[0].projectId, `gemini-gem-${GEMINI_GEM}`);
  assert.equal(JSON.stringify(found).includes('message body'), false);
  assert.equal(isIncomplete(found), false);
});

test('a Gemini chat list that is not a list tries the sidebar before giving up', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      if (payload[0] !== 29) return { body: { detail: 'retired shape' } };
      return { body: [null, '', [['c_side', 'Sidebar only']]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Sidebar only']);
  assert.equal(found[0].url, 'https://gemini.google.com/app/side');
});

test('a bare Gemini page hands its cursor to the classic list', async () => {
  const payloads = [];
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      payloads.push(payload);
      const pinned = Array.isArray(payload[2]) && payload[2][0] === 1;
      if (pinned) return { body: [null, '', []] };
      if (payload[0] === 20 && payload[1] == null) return { body: { detail: 'retired shape' } };
      if (payload[0] === 29) return { body: { detail: 'retired shape' } };
      if (payload[0] === 200) return { body: [null, 'next-1', [['c_tripplan', 'Trip plan']]] };
      if (payload[0] === 20 && payload[1] === 'next-1') return { body: [null, '', [['c_tripbudget', 'Trip budget']]] };
      return { body: [null, '', []] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Trip plan', 'Trip budget']);
  assert.equal(isIncomplete(found), false);
  assert.deepEqual(payloads.filter(payload => !Array.isArray(payload[2]) || payload[2][0] !== 1), [
    [20, null, [0, null, 1]],
    [29, null, [null, null, 1, null, null, null, null, null, null, 1]],
    [200],
    [20, 'next-1', [0, null, 1]],
  ]);
});

test('an empty Gemini sidebar still tries the bare list when the classic page was not a list', async () => {
  const payloads = [];
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      payloads.push(payload[0]);
      const pinned = Array.isArray(payload[2]) && payload[2][0] === 1;
      if (pinned) return { body: [null, '', []] };
      if (payload[0] === 20) return { body: { detail: 'retired shape' } };
      if (payload[0] === 29) return { body: [null, '', []] };
      if (payload[0] === 200) return { body: [null, '', [['c_tripplan', 'Trip plan']]] };
      return { body: [null, '', []] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.title, item.url]), [
    ['Trip plan', 'https://gemini.google.com/app/tripplan'],
  ]);
  assert.equal(isIncomplete(found), false);
  assert.deepEqual(payloads, [20, 29, 200, 20]);

  let calls = 0;
  const slow = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      calls += 1;
      const { payload } = geminiBody(posted);
      if (payload[0] === 20) return { body: { detail: 'retired shape' } };
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
  });
  await assert.rejects(() => scanner('gemini-chats').scan(slow, nothing), /slow down/);
  assert.equal(calls, 2);
});

test('a Gemini rate limit does not switch shapes or sweep the gems already refused', async () => {
  let calls = 0;
  const ask = geminiRoutes({
    MaZiqc: () => {
      calls += 1;
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
  });
  const context = newContext();
  await assert.rejects(() => scanner('gemini-chats').scan(ask, nothing, context), /slow down/);
  assert.equal(calls, 1);
  assert.equal(context.rateLimited, true);
  const gems = [];
  markIncomplete(gems);
  assert.equal(projectSweep(scanner('gemini-gems').sweeps, gems), null);
  assert.equal(projectSweep(scanner('gemini-chats').sweeps, gems), null);
});

test('a failed Gemini gem list keeps the gems it already read and does not sweep', async () => {
  const ask = geminiRoutes({
    CNgdBe: (_url, _headers, posted) => {
      const kind = geminiBody(posted).payload[0];
      if (kind === 2) return { body: [null, '', [[GEMINI_GEM, ['Kept gem']]]] };
      throw Error('that request came back as 500.');
    },
  });
  const context = newContext();
  const found = await scanner('gemini-gems').scan(ask, nothing, context);
  assert.equal(found[0].title, 'Kept gem');
  assert.deepEqual(found[0].tags, ['bot']);
  assert.equal(isIncomplete(found), true);
  assert.equal(context.geminiGemsIncomplete, true);
  assert.equal(projectSweep(scanner('gemini-gems').sweeps, found), null);
  assert.equal(JSON.stringify(found).includes(GEMINI_PROMPT), false);
});

const TITLES = ['Image Generation Prompt — AI Capabilities', 'Résumé für São Paulo', 'Launch 🚀 plan 👩‍💻', 'Brackets ]] [["wrb.fr", "quoted"]] \\ and \n breaks'];
const CHATS = [null, 'next-page', TITLES.map((title, index) => [`c_id${index}`, title])];
/** What a signed-in session sends: the list, then the trailer frames that carry no list. */
const PARTS = [
  [['wrb.fr', 'MaZiqc', JSON.stringify(CHATS), null, null, null, 'generic']],
  [['di', 59], ['af.httprm', 58, '-1234567890', 12]],
  [['wrb.fr', 'CNgdBe', JSON.stringify([null, null, [['gem1', ['Café ☕']]]]), null, null, null, 'generic']],
  [['e', 4, null, null, 4242]],
].map(frame => JSON.stringify(frame));
const utf8 = text => new TextEncoder().encode(text).length;

test('a multi-frame Gemini body with dashes, accents and emoji parses under every length it could carry', () => {
  const framings = {
    'UTF-8 bytes': json => `${utf8(json)}\n${json}\n`,
    'UTF-8 bytes with the newlines': json => `${utf8(json) + 2}\n${json}\n`,
    'UTF-16 units': json => `${json.length}\n${json}\n`,
    'UTF-16 units with the newlines': json => `${json.length + 2}\n${json}\n`,
    'a wrong length': json => `7\n${json}\n`,
    'no length': json => `${json}\n`,
  };
  for (const [name, frame] of Object.entries(framings)) {
    const parsed = batchEnvelope(`)]}'\n\n${PARTS.map(frame).join('')}`);
    assert.deepEqual(parsed?.batch.MaZiqc, CHATS, name);
    assert.equal(parsed.batch.CNgdBe[2][0][1][0], 'Café ☕', name);
  }
});

test('a Gemini body keeps the frames around one whose length is wrong, and more than twenty of them', () => {
  const filler = Array.from({ length: 30 }, () => '[["di",1]]');
  const body = [...filler, ...PARTS].map((json, index) => `${index === 30 ? 5 : utf8(json)}\n${json}\n`).join('');
  const parsed = batchEnvelope(`)]}'\n${body}`);
  assert.deepEqual(parsed.batch.MaZiqc, CHATS);
  assert.ok(parsed.batch.CNgdBe);
  // Cut off mid-answer: the list that did not finish is not made up, and the one before it is kept.
  assert.deepEqual(Object.keys(batchEnvelope(`${PARTS[0]}\n${PARTS[2].slice(0, -20)}`).batch), ['MaZiqc']);
  assert.equal(batchEnvelope('<html>wrb.fr</html>'), null);
});

test('Gemini chats with non-ASCII titles import from the raw response', async () => {
  const inner = JSON.stringify([null, '', CHATS[2]]);
  const json = JSON.stringify([['wrb.fr', 'MaZiqc', inner, null, null, null, 'generic']]);
  const ask = makeAsker(async url => ({
    status: 200,
    text: new URL(url).pathname === '/app'
      ? '<html>"SNlM0e":"token","cfb2h":"boq","FdrFJe":"1"</html>'
      : `)]}'\n\n${utf8(json)}\n${json}\n${utf8(PARTS[3])}\n${PARTS[3]}\n`,
  }), [], 'sign in');
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), TITLES);
  assert.equal(isIncomplete(found), false);
});

test('a Gemini guest page is signed out, and a signed-in page without its token is not', async () => {
  const SIGN_IN = 'Open gemini.google.com, sign in, and try again.';
  const trace = [];
  const guest = makeAsker(async () => ({ status: 200, text: '<html>"cfb2h":"boq","SNlM0e":""</html>' }), trace, SIGN_IN);
  for (const id of ['gemini-gems', 'gemini-chats']) {
    await assert.rejects(() => scanner(id).scan(guest, nothing), error => error.signedOut === true && error.message === SIGN_IN);
  }
  assert.deepEqual(trace.map(row => row.held), ['a signed-out page', 'a signed-out page']);
  const moved = makeAsker(async () => ({ status: 200, text: '<html>"S06Grb":"1234567890"</html>' }), [], SIGN_IN);
  await assert.rejects(() => scanner('gemini-chats').scan(moved, nothing), /no session token \(SNlM0e\)/);
});

test('a signed-in Gemini tab with no token replaces the worker\'s sign-in prompt, and a guest tab does not', async () => {
  const guest = { body: '<html>"cfb2h":"boq"</html>' };
  const moved = await importOne('gemini', { worker: () => guest, inTab: () => ({ body: '<html>"S06Grb":"1234567890"</html>' }) });
  for (const label of ['Gemini gems', 'Gemini chats']) {
    const line = moved.state.problems.find(problem => problem.startsWith(label));
    assert.match(line, /no session token \(SNlM0e\)/);
    assert.doesNotMatch(line, /sign in/i);
  }
  assert.equal(signedOutFromImport(moved.state), null);

  const out = await importOne('gemini', { worker: () => guest, inTab: () => guest });
  assert.equal(signedOutFromImport(out.state)?.id, 'gemini');
});
