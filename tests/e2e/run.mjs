import { runChromeE2e } from './chrome.mjs';
import { runOsE2e } from './os.mjs';

const suite = process.argv[2] ?? 'all';
if (suite === 'os' || suite === 'all') runOsE2e();
if (suite === 'chrome' || suite === 'all') await runChromeE2e();
if (!['os', 'chrome', 'all'].includes(suite)) {
  console.error('usage: node tests/e2e/run.mjs [os|chrome|all]');
  process.exit(1);
}
