// Windows OS operations E2E. Interactive launch/UIA/WGC/Drive needs
// ORBITER_E2E_OS=1 and a real desktop. Without that flag this still runs the
// deterministic cargo checks.
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');

export function runOsE2e({ interactive = process.env.ORBITER_E2E_OS === '1' } = {}) {
  if (process.platform !== 'win32') {
    console.log('Windows OS E2E runs on Windows. This machine is', process.platform, '— running the cargo gate target only.');
  }
  const env = { ...process.env };
  if (interactive) env.ORBITER_E2E_OS = '1';
  else delete env.ORBITER_E2E_OS;
  const args = ['test', '--manifest-path', 'src-tauri/Cargo.toml', '--test', 'os_operations', '--', '--nocapture'];
  const gate = spawnSync('cargo', args, { cwd: root, env, stdio: 'inherit' });
  if (gate.status !== 0) process.exit(gate.status ?? 1);
  if (process.platform === 'win32') {
    const crate = spawnSync(
      'cargo',
      ['test', '--manifest-path', 'src-tauri/Cargo.toml', 'windows_os_adapters_answer_without_opening_an_app', '--', '--nocapture'],
      { cwd: root, env, stdio: 'inherit' },
    );
    if (crate.status !== 0) process.exit(crate.status ?? 1);
    if (interactive) {
      const live = spawnSync(
        'cargo',
        ['test', '--manifest-path', 'src-tauri/Cargo.toml', 'interactive_', '--', '--nocapture', '--test-threads=1'],
        { cwd: root, env, stdio: 'inherit' },
      );
      if (live.status !== 0) process.exit(live.status ?? 1);
    } else {
      console.log('Set ORBITER_E2E_OS=1 to launch Notepad and Calculator and drive them.');
    }
  }
}

const invoked = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (invoked) runOsE2e();
