import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const { env, platform } = process;
const chrome = platform === 'win32'
  ? [env.ProgramFiles, env['ProgramFiles(x86)'], env.LOCALAPPDATA].filter(Boolean)
    .map(root => join(root, 'Google', 'Chrome', 'Application', 'chrome.exe')).find(existsSync)
  : platform === 'darwin'
    ? ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'].find(existsSync)
    : ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser'].find(name => spawnSync('which', [name]).status === 0);

/** Skipping is for a developer without Chrome. On CI it would pass a platform nobody tested. */
export const skip = !chrome && !env.CI;

/** Builds the real App, runs `play` in its page before it loads, and returns what the page posts to /seen. */
export async function playInApp(t, play, { hash = '', size = '620,540' } = {}) {
  assert.ok(chrome, 'Google Chrome is not where this test looks for it on ' + platform);
  const { build, preview } = await import('vite');
  const temp = mkdtempSync(join(tmpdir(), 'orbiter-app-'));
  let report, page;
  const seen = new Promise(done => { report = done; });
  const config = {
    configFile: false, logLevel: 'error', esbuild: { jsx: 'automatic' },
    build: { outDir: join(temp, 'app'), emptyOutDir: true },
    preview: { host: '127.0.0.1' },
    plugins: [{
      name: 'play-in-app',
      load: id => /\/src\/Robot\.tsx$/.test(id) ? 'export default () => null;' : null,
      configurePreviewServer: ({ middlewares }) => { middlewares.use('/seen', (request, response) => {
        let body = '';
        request.on('data', part => { body += part; });
        request.on('end', () => { response.end(); report(JSON.parse(body)); });
      }); },
      transformIndexHtml: () => [{ tag: 'script', injectTo: 'head-prepend', children: `(${play})()` }],
    }],
  };
  await build(config);
  const server = await preview(config);
  t.after(async () => {
    if (page?.pid && page.exitCode === null) { page.kill(); await new Promise(done => page.once('exit', done)); }
    await server.close();
    // Chrome's helpers can hold the profile open for a moment after it exits.
    try { rmSync(temp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); } catch { /* the system clears its temp folder */ }
  });
  const failed = new Promise((_, fail) => {
    page = spawn(chrome, ['--headless', '--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage', '--no-first-run', '--no-proxy-server',
      '--use-mock-keychain', '--password-store=basic', '--user-data-dir=' + join(temp, 'profile'), '--window-size=' + size, server.resolvedUrls.local[0] + hash], { stdio: 'ignore' });
    page.once('error', fail);
    setTimeout(fail, 90_000, new Error('the page never reported')).unref();
  });
  return Promise.race([seen, failed]);
}
