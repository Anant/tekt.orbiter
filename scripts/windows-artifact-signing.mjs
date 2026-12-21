// Gates Microsoft Artifact Signing for the Windows installer. The six names below
// are identifiers, not a certificate: nothing here invents a value, and an empty
// set means the release stays unsigned so CI can run before Azure exists.
import { appendFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export const LOGIN_KEYS = ['AZURE_CLIENT_ID', 'AZURE_TENANT_ID', 'AZURE_SUBSCRIPTION_ID'];
export const ACCOUNT_KEYS = [
  'AZURE_ARTIFACT_SIGNING_ENDPOINT',
  'AZURE_ARTIFACT_SIGNING_ACCOUNT',
  'AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE',
];
export const REQUIRED_KEYS = [...LOGIN_KEYS, ...ACCOUNT_KEYS];
export const SIGNING_CONFIG = 'src-tauri/tauri.windows-signing.conf.json';

export function present(value) {
  return typeof value === 'string' && value.trim() !== '';
}

export function signingPlan(env = process.env) {
  const missing = REQUIRED_KEYS.filter(key => !present(env[key]));
  const set = REQUIRED_KEYS.filter(key => present(env[key]));
  if (set.length === 0) {
    return {
      mode: 'unsigned',
      missing: [...REQUIRED_KEYS],
      message: 'No Azure Artifact Signing configuration; building an unsigned Windows installer.',
    };
  }
  if (missing.length) {
    return {
      mode: 'incomplete',
      missing,
      message: `Azure Artifact Signing is only partly configured. Missing: ${missing.join(', ')}.`,
    };
  }
  return {
    mode: 'sign',
    missing: [],
    message: 'Azure Artifact Signing is configured; the Windows installer will be Authenticode-signed during bundling.',
  };
}

// Tauri splits a string signCommand on spaces and does not strip quotes, so a
// quoted -File path arrives at PowerShell with the quote characters still in it.
// The object form keeps the script path as one argument, spaces included.
export function signCommand(scriptPath) {
  const path = String(scriptPath).replaceAll('\\', '/');
  return {
    cmd: 'pwsh',
    args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path, '%1'],
  };
}

export function writeSigningConfig(path, scriptPath) {
  writeFileSync(path, `${JSON.stringify({
    bundle: { windows: { signCommand: signCommand(scriptPath) } },
  }, null, 2)}\n`);
}

function writeOutput(key, value) {
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `${key}=${value}\n`);
}

function configure() {
  const plan = signingPlan();
  console.log(plan.message);
  if (plan.mode === 'incomplete') {
    console.error(plan.message);
    process.exit(1);
  }
  writeOutput('mode', plan.mode);
  if (plan.mode !== 'sign') {
    writeOutput('config_arg', '');
    return;
  }
  const script = resolve('scripts/sign-windows.ps1');
  writeSigningConfig(SIGNING_CONFIG, script);
  writeOutput('config_arg', ` --config ${SIGNING_CONFIG}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const command = process.argv[2] ?? 'plan';
  if (command === 'configure') configure();
  else if (command === 'plan') {
    const plan = signingPlan();
    console.log(JSON.stringify(plan));
    if (plan.mode === 'incomplete') process.exit(1);
  } else {
    console.error('Usage: node scripts/windows-artifact-signing.mjs plan|configure');
    process.exit(1);
  }
}
