// Real Chrome + Orbiter Link. Builds nothing itself: `pnpm test:e2e:chrome`
// builds the extension first. Loads build-extension into a throwaway profile.
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { chromium } from 'playwright';
import { proveWorkspace, startCompanion } from './companion.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');
const built = join(root, 'build-extension');

function chromePath() {
  // Branded Chrome 137+ ignores --load-extension. Prefer an explicit path, then
  // Playwright's Chromium / Chrome for Testing, then a system Chromium.
  if (process.env.CHROME_PATH) return process.env.CHROME_PATH;
  return undefined;
}

function prepareExtension() {
  if (!existsSync(join(built, 'manifest.json'))) {
    throw Error('build-extension/manifest.json is missing. Run pnpm build:extension first.');
  }
  const dir = mkdtempSync(join(tmpdir(), 'orbiter-e2e-ext-'));
  cpSync(built, dir, { recursive: true });
  const manifestPath = join(dir, 'manifest.json');
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8').replace(/\r\n/g, '\n'));
  // Unpacked CI Chrome cannot click the optional-permission bubble. The test
  // copy grants loopback only; provider sites stay optional.
  const loopback = 'http://127.0.0.1/*';
  manifest.host_permissions = [...new Set([...(manifest.host_permissions ?? []), loopback])];
  manifest.optional_host_permissions = (manifest.optional_host_permissions ?? []).filter(origin => origin !== loopback);
  writeFileSync(manifestPath, JSON.stringify(manifest, null, 2));
  return dir;
}

async function extensionId(context) {
  let [worker] = context.serviceWorkers();
  if (!worker) worker = await context.waitForEvent('serviceworker', { timeout: 15_000 });
  const errors = [];
  worker.on('console', message => {
    if (message.type() === 'error') errors.push(message.text());
  });
  return { id: new URL(worker.url()).host, worker, errors };
}

async function pairFromPanel(page) {
  // An unpaired panel opens Settings by itself, and the whole of setup is there (#394).
  await page.locator('#options').waitFor({ state: 'visible', timeout: 10_000 });
  const connect = page.locator('#set-connect');
  if (await connect.isVisible().catch(() => false)) await connect.click();
  const pair = page.locator('#set-pair');
  await pair.waitFor({ state: 'visible', timeout: 10_000 });
  await pair.click();
  await page.waitForFunction(() => {
    const status = document.querySelector('#status-text')?.textContent ?? '';
    const message = document.querySelector('#message')?.textContent ?? '';
    return /connected|paired/i.test(`${status} ${message}`);
  }, null, { timeout: 10_000 }).catch(async () => {
    const status = await page.locator('#status-text').innerText();
    const message = await page.locator('#message').innerText().catch(() => '');
    throw Error(`pairing did not complete: ${status} ${message}`);
  });
  // Settings opened for pairing, so it closes once that is done and the chats show.
  await page.locator('#options').waitFor({ state: 'hidden', timeout: 10_000 });
}

export async function runChromeE2e() {
  const executablePath = chromePath();
  const companion = await startCompanion(root);
  const extension = prepareExtension();
  const profile = mkdtempSync(join(tmpdir(), 'orbiter-e2e-chrome-'));
  const consoleErrors = [];
  let context;
  try {
    await proveWorkspace(companion.workspacePort, companion.pairing);

    const closed = await fetch(`http://127.0.0.1:${companion.companionPort}/pair`, {
      headers: { Origin: 'https://example.com' },
      signal: AbortSignal.timeout(2000),
    });
    if (closed.status !== 403) {
      throw Error(`a web page must not pair; /pair answered ${closed.status}`);
    }

    context = await chromium.launchPersistentContext(profile, {
      ...(executablePath ? { executablePath } : {}),
      headless: false,
      args: [
        `--disable-extensions-except=${extension}`,
        `--load-extension=${extension}`,
        '--disable-features=DisableLoadExtensionCommandLineSwitch',
        '--no-first-run',
        '--no-default-browser-check',
      ],
      ignoreDefaultArgs: ['--disable-extensions'],
    });
    context.on('page', page => {
      page.on('console', message => {
        if (message.type() === 'error') consoleErrors.push(message.text());
      });
      page.on('pageerror', error => consoleErrors.push(error.message));
    });

    const { id, errors } = await extensionId(context);
    const page = await context.newPage();
    page.on('console', message => {
      if (message.type() === 'error') consoleErrors.push(message.text());
    });
    page.on('pageerror', error => consoleErrors.push(error.message));
    await page.goto(`chrome-extension://${id}/panel.html`, { waitUntil: 'domcontentloaded' });
    await pairFromPanel(page);

    const stored = await page.evaluate(async () => chrome.storage.local.get(['token', 'port']));
    if (!stored.token) throw Error('panel paired but chrome.storage.local has no token');

    const chat = {
      id: 'e2e-claude-roundtrip',
      type: 'chat',
      title: 'Orbiter E2E round trip',
      provider: 'claude',
      url: 'https://claude.ai/chat/e2e-claude-roundtrip',
      updated: Date.now(),
    };
    const posted = await page.evaluate(async item => {
      const { token, port } = await chrome.storage.local.get(['token', 'port']);
      const response = await fetch(`http://127.0.0.1:${port}/chats`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
        body: JSON.stringify({ items: [item] }),
      });
      return { ok: response.ok, status: response.status, body: await response.json() };
    }, chat);
    if (!posted.ok) throw Error(`chat round-trip POST /chats failed: ${posted.status} ${JSON.stringify(posted.body)}`);

    await page.locator('#find').fill('Orbiter E2E round trip');
    await page.waitForTimeout(400);
    const results = page.locator('#results');
    await results.getByText('Orbiter E2E round trip').waitFor({ timeout: 8_000 });

    const chips = page.locator('#find-tools button');
    const chipCount = await chips.count();
    if (chipCount < 2) throw Error(`provider chips did not render; found ${chipCount}`);
    const claude = chips.filter({ hasText: 'Claude' }).first();
    if (await claude.count()) {
      await claude.click();
      await results.getByText('Orbiter E2E round trip').waitFor({ timeout: 8_000 });
    }
    await page.locator('#find').fill('no-such-orbiter-e2e-title');
    await page.waitForTimeout(400);
    if (await results.getByText('Orbiter E2E round trip').count()) {
      throw Error('search filter still showed the round-trip chat after the query changed');
    }

    const runtimeErrors = [...errors, ...consoleErrors].filter(text =>
      !/Download the React DevTools|net::ERR_FAILED|favicon/i.test(text),
    );
    if (runtimeErrors.length) {
      throw Error(`extension console errors:\n${runtimeErrors.join('\n')}`);
    }
    console.log(`Chrome E2E passed against ${companion.kind} Orbiter on ports ${companion.companionPort}/${companion.workspacePort}`);
  } finally {
    await context?.close().catch(() => {});
    await companion.stop();
    rmSync(profile, { recursive: true, force: true });
    rmSync(extension, { recursive: true, force: true });
  }
}

const invoked = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (invoked) {
  runChromeE2e().catch(error => {
    console.error(error);
    process.exit(1);
  });
}
