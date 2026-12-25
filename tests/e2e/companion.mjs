// Starts the Orbiter companion the Chrome suite talks to. Prefers the real
// desktop binary. Falls back to a loopback stand-in that speaks the same
// /health, /pair, /search, /chats and /proof routes, including the #373 proof.
import { createHmac, randomBytes } from 'node:crypto';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const COMPANION_PORTS = [41479, 41480, 41481, 41482, 41483];
export const WORKSPACE_PORTS = [41489, 41490, 41491, 41492, 41493];

const hex = bytes => Buffer.from(bytes).toString('hex');
const token = () => hex(randomBytes(32));
const keyed = (pairing, message) => createHmac('sha256', pairing).update(message).digest('hex');

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function probe(port, path) {
  try {
    const response = await fetch(`http://127.0.0.1:${port}${path}`, { signal: AbortSignal.timeout(400) });
    if (!response.ok) return null;
    return await response.json();
  } catch {
    return null;
  }
}

export async function findCompanion() {
  for (const port of COMPANION_PORTS) {
    const body = await probe(port, '/health');
    if (body?.orbit === true) return port;
  }
  return null;
}

export async function findWorkspace() {
  for (const port of WORKSPACE_PORTS) {
    const body = await probe(port, '/health');
    if (body?.workspace === true) return port;
  }
  return null;
}

function cors(origin) {
  const headers = {
    'Content-Type': 'application/json; charset=utf-8',
    'Cache-Control': 'no-store',
  };
  if (origin && (origin.startsWith('chrome-extension://') || origin.startsWith('moz-extension://'))) {
    headers['Access-Control-Allow-Origin'] = origin;
    headers.Vary = 'Origin';
  }
  return headers;
}

function listen(server, port) {
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', () => resolve(server.address().port));
  });
}

async function bindFirst(ports, make) {
  let last;
  for (const port of ports) {
    try {
      const server = make();
      await listen(server, port);
      return { server, port };
    } catch (error) {
      last = error;
    }
  }
  throw last ?? Error('no free Orbiter port');
}

function readBody(request) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    request.on('data', chunk => chunks.push(chunk));
    request.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
    request.on('error', reject);
  });
}

/** Loopback stand-in used when the desktop binary cannot start. */
export async function startMockCompanion() {
  const pairing = token();
  const launch = token();
  const items = [];
  let pairUntil = Date.now() + 300_000;

  const companion = http.createServer(async (request, response) => {
    const origin = request.headers.origin;
    const url = new URL(request.url, 'http://127.0.0.1');
    const send = (status, body) => {
      response.writeHead(status, cors(origin));
      response.end(typeof body === 'string' ? body : JSON.stringify(body));
    };
    if (request.method === 'OPTIONS') {
      response.writeHead(204, {
        ...cors(origin),
        'Access-Control-Allow-Methods': 'GET, POST, OPTIONS',
        'Access-Control-Allow-Headers': 'Authorization, Content-Type, Accept, X-Orbiter-Nonce',
      });
      return response.end();
    }
    if (url.pathname === '/health') return send(200, { orbit: true, version: 'e2e-mock' });
    if (url.pathname === '/pair') {
      if (origin && !origin.startsWith('chrome-extension://') && !origin.startsWith('moz-extension://')) {
        return send(403, { error: 'A web page cannot pair with Orbiter.' });
      }
      if (Date.now() > pairUntil) {
        return send(403, { error: 'Open Orbiter, go to Preferences and choose Pair a browser, then try again.' });
      }
      return send(200, { token: pairing });
    }
    const auth = request.headers.authorization;
    if (auth !== `Bearer ${pairing}`) return send(401, { error: 'Pair this browser with Orbiter first.' });
    if (url.pathname === '/apps') {
      return send(200, {
        apps: { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true },
        defaultApp: '',
        insertDraft: false,
      });
    }
    if (url.pathname === '/renames') return send(200, { renames: [] });
    if (url.pathname === '/search') {
      const q = (url.searchParams.get('q') ?? '').toLowerCase();
      const provider = url.searchParams.get('provider') ?? 'all';
      const matches = items.filter(item => {
        if (provider !== 'all' && item.provider !== provider) return false;
        if (!q) return true;
        return item.title.toLowerCase().includes(q) || item.url.toLowerCase().includes(q);
      });
      return send(200, { matches, total: items.length });
    }
    if (url.pathname === '/chats' && request.method === 'POST') {
      const body = JSON.parse((await readBody(request)) || '{}');
      const incoming = Array.isArray(body.items) ? body.items : [body];
      let added = 0;
      let skipped = 0;
      for (const raw of incoming) {
        if (!raw?.id || !raw?.url || !raw?.provider) continue;
        if (items.some(item => item.id === raw.id || item.url === raw.url)) {
          skipped += 1;
          continue;
        }
        items.push({
          id: raw.id,
          type: raw.type ?? 'chat',
          title: raw.title ?? 'Saved conversation',
          provider: raw.provider,
          url: raw.url,
          updated: raw.updated ?? Date.now(),
        });
        added += 1;
      }
      return send(200, { added, linked: 0, skipped, rejected: 0 });
    }
    send(404, { error: `no route ${url.pathname}` });
  });

  const workspace = http.createServer((request, response) => {
    const url = new URL(request.url, 'http://127.0.0.1');
    const send = (status, body) => {
      response.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' });
      response.end(JSON.stringify(body));
    };
    if (url.pathname === '/health') return send(200, { workspace: true });
    if (url.pathname === '/proof') {
      const nonce = url.searchParams.get('nonce') ?? '';
      if (!/^[0-9a-f]{64}$/.test(nonce)) return send(400, { error: 'Send a nonce of 32 random bytes in lowercase hex.' });
      const port = workspace.address().port;
      return send(200, {
        launch,
        proof: keyed(pairing, `orbiter-workspace-proof\n${port}\n${launch}\n${nonce}`),
      });
    }
    send(401, { error: 'workspace needs a token' });
  });

  const boundCompanion = await bindFirst(COMPANION_PORTS, () => companion);
  const boundWorkspace = await bindFirst(WORKSPACE_PORTS, () => workspace);
  return {
    kind: 'mock',
    pairing,
    companionPort: boundCompanion.port,
    workspacePort: boundWorkspace.port,
    async stop() {
      boundCompanion.server.close();
      boundWorkspace.server.close();
    },
  };
}

function binaryPath(root) {
  const names = process.platform === 'win32' ? ['orbit.exe'] : ['orbit'];
  for (const profile of ['debug', 'release']) {
    for (const name of names) {
      const path = join(root, 'src-tauri', 'target', profile, name);
      if (existsSync(path)) return path;
    }
  }
  return null;
}

export async function startRealCompanion(root) {
  const binary = process.env.ORBIT_BIN || binaryPath(root);
  if (!binary) {
    if (process.env.ORBITER_E2E_REQUIRE_BINARY === '1') {
      throw Error('ORBITER_E2E_REQUIRE_BINARY=1 but no orbit binary was found under src-tauri/target');
    }
    return null;
  }
  const data = mkdtempSync(join(tmpdir(), 'orbiter-e2e-data-'));
  const env = {
    ...process.env,
    ORBITER_E2E_PAIR: '1',
    ORBIT_DATA_DIR: data,
    XDG_DATA_HOME: data,
    APPDATA: data,
  };
  const child = spawn(binary, [], { env, stdio: ['ignore', 'pipe', 'pipe'] });
  let output = '';
  const take = chunk => {
    output += chunk;
    if (output.length > 8000) output = output.slice(-8000);
  };
  // Drain both pipes. A full stdout buffer stalls Tauri before /health binds.
  child.stdout.on('data', take);
  child.stderr.on('data', take);
  const started = Date.now();
  while (Date.now() - started < 90_000) {
    if (child.exitCode != null) {
      rmSync(data, { recursive: true, force: true });
      throw Error(`orbit exited ${child.exitCode} before /health answered: ${output.slice(-800)}`);
    }
    const companionPort = await findCompanion();
    const workspacePort = await findWorkspace();
    if (companionPort && workspacePort) {
      const pair = await fetch(`http://127.0.0.1:${companionPort}/pair`, {
        headers: { Origin: 'chrome-extension://e2eprobe' },
        signal: AbortSignal.timeout(2000),
      });
      const body = await pair.json().catch(() => ({}));
      if (!pair.ok || typeof body.token !== 'string') {
        child.kill('SIGTERM');
        rmSync(data, { recursive: true, force: true });
        throw Error(`real Orbiter opened /health but /pair answered ${pair.status}: ${body.error ?? ''} ${output.slice(-400)}`);
      }
      return {
        kind: 'real',
        pairing: body.token,
        companionPort,
        workspacePort,
        async stop() {
          child.kill('SIGTERM');
          await sleep(300);
          if (child.exitCode == null) child.kill('SIGKILL');
          rmSync(data, { recursive: true, force: true });
        },
      };
    }
    await sleep(200);
  }
  child.kill('SIGTERM');
  rmSync(data, { recursive: true, force: true });
  throw Error(`orbit did not open /health in time: ${output.slice(-800)}`);
}

export async function startCompanion(root) {
  if (process.env.ORBITER_E2E_MOCK === '1') return startMockCompanion();
  try {
    const real = await startRealCompanion(root);
    if (real) return real;
  } catch (error) {
    if (process.env.ORBITER_E2E_REQUIRE_BINARY === '1') throw error;
    console.error(`Real Orbiter did not start (${error.message}); using the loopback stand-in.`);
  }
  return startMockCompanion();
}

export async function proveWorkspace(workspacePort, pairing) {
  const nonce = token();
  const response = await fetch(`http://127.0.0.1:${workspacePort}/proof?nonce=${nonce}`, {
    signal: AbortSignal.timeout(2000),
  });
  if (!response.ok) throw Error(`/proof answered ${response.status}`);
  const answer = await response.json();
  const expected = keyed(pairing, `orbiter-workspace-proof\n${workspacePort}\n${answer.launch}\n${nonce}`);
  if (answer.proof !== expected) {
    throw Error('/proof did not match the pairing token (#373)');
  }
  return answer;
}
