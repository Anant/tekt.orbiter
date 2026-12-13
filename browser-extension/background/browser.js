// Which browser this copy of Orbiter Link is running in.
//
// The report Link sends is `{ name }` and nothing else. `name` is one of the
// desktop's canonical browser names (Chrome, Edge, Brave, Arc, Firefox, …).
// There is no profile and no version: Link cannot see the profile, and a blank
// one would look like "the current profile" to a later launch. L11's default
// browser setting reads `paired.kind`, which the desktop sets from `name`.
//
// Brands come first (`navigator.userAgentData`, then `fullVersionList` when the
// browser will give it). Grease brands are ignored. A fork named in the list
// wins over Chromium and over Google Chrome. Brave copies Chrome's brands and
// its user agent, so `navigator.brave.isBrave()` is the Brave signal when both
// of those say Chrome. Anything still unnamed falls back to the user agent.
// Nothing recognised is not a guess: the field is omitted and the desktop keeps
// the coarse label it already had.

const BRAND_NAMES = new Map([
  ['microsoft edge', 'Edge'],
  ['edge', 'Edge'],
  ['opera gx', 'Opera'],
  ['opera', 'Opera'],
  ['vivaldi', 'Vivaldi'],
  ['brave', 'Brave'],
  ['arc', 'Arc'],
  ['librewolf', 'LibreWolf'],
  ['waterfox', 'Waterfox'],
  ['google chrome', 'Chrome'],
  ['chrome', 'Chrome'],
  ['chromium', 'Chromium'],
  ['firefox', 'Firefox'],
]);

// The first hit wins when a browser lists more than one real brand.
const SPECIFICITY = ['Edge', 'Opera', 'Vivaldi', 'Brave', 'Arc', 'LibreWolf', 'Waterfox', 'Firefox', 'Chrome', 'Chromium'];

const UA_RULES = [
  [/Edg(?:e|A|iOS)?\//, 'Edge'],
  [/OPR\/|Opera\//, 'Opera'],
  [/Vivaldi\//, 'Vivaldi'],
  [/Brave\//, 'Brave'],
  [/Arc\//, 'Arc'],
  [/LibreWolf\//, 'LibreWolf'],
  [/Waterfox\//, 'Waterfox'],
  [/Firefox\//, 'Firefox'],
  [/Chromium\//, 'Chromium'],
  [/Chrome\//, 'Chrome'],
];

let cached;
let loading;
let navigatorOverride;

function currentNavigator() {
  return navigatorOverride === undefined ? globalThis.navigator : navigatorOverride;
}

/** Tests supply a navigator. Production leaves this unset. */
export function resetLinkBrowser(nav) {
  cached = undefined;
  loading = null;
  navigatorOverride = nav;
}

function extensionApi() {
  return globalThis.browser ?? globalThis.chrome;
}

function inServiceWorker() {
  return typeof ServiceWorkerGlobalScope === 'function'
    && globalThis instanceof ServiceWorkerGlobalScope;
}

function isGrease(brand) {
  return /^not.?a.?brand$/i.test(String(brand).replace(/\s+/g, ''));
}

function fromBrands(brands) {
  const names = new Set();
  for (const entry of Array.isArray(brands) ? brands : []) {
    const brand = String(entry?.brand ?? '').trim();
    if (!brand || isGrease(brand)) continue;
    const mapped = BRAND_NAMES.get(brand.toLowerCase());
    if (mapped) names.add(mapped);
  }
  return names;
}

function fromUserAgent(userAgent) {
  const agent = String(userAgent ?? '');
  for (const [pattern, name] of UA_RULES) {
    if (pattern.test(agent)) return name;
  }
  return '';
}

/**
 * @param {{ brands?: { brand?: string }[], userAgent?: string, brave?: boolean }} hints
 * @returns {{ name: string } | null}
 */
export function browserFromClientHints({ brands, userAgent, brave } = {}) {
  const names = fromBrands(brands);
  const specific = SPECIFICITY.find(name => names.has(name) && name !== 'Chrome' && name !== 'Chromium');
  if (specific) return { name: specific };
  // Brave's brand list and user agent are Chrome's. The Brave API is the signal.
  if (brave === true) return { name: 'Brave' };
  const ua = fromUserAgent(userAgent);
  // Opera, Vivaldi, Edge, and the other forks often send only "Chromium" in the
  // brand list and put their own name in the user agent. A generic brand must
  // not hide that. Chrome/ is the token Chromium itself sends, so it does not
  // override a Chromium-only brand list.
  if (ua && ua !== 'Chrome' && ua !== 'Chromium') return { name: ua };
  if (names.has('Chromium') && !names.has('Chrome')) return { name: 'Chromium' };
  if (names.has('Chrome')) return { name: 'Chrome' };
  if (ua) return { name: ua };
  return null;
}

/**
 * A service worker in Brave often has Chrome's brands and no `navigator.brave`.
 * Announcing Chrome from there would record Brave as Chrome. A page checks the
 * Brave API; that answer is stored and reused. Until then a worker stays quiet
 * rather than guessing Chrome. Edge, Firefox, and the other named brands do
 * not have this problem and are sent from either context.
 *
 * @param {{ detected: { name: string } | null, stored: { name: string } | null, braveApi: boolean, worker: boolean }} hints
 * @returns {{ name: string } | null}
 */
export function reportForContext({ detected, stored, braveApi, worker }) {
  const saved = stored?.name ? stored : null;
  if (detected?.name === 'Chrome' && !braveApi) {
    if (saved) return saved;
    if (worker) return null;
  }
  if (!detected && saved) return saved;
  return detected ?? null;
}

async function readStored() {
  const api = extensionApi();
  if (typeof api?.storage?.local?.get !== 'function') return null;
  try {
    const stored = await api.storage.local.get('linkBrowser');
    const name = stored?.linkBrowser?.name;
    if (typeof name !== 'string' || !name) return null;
    return { name };
  } catch {
    return null;
  }
}

async function writeStored(report) {
  const api = extensionApi();
  if (typeof api?.storage?.local?.set !== 'function') return;
  try {
    await api.storage.local.set({ linkBrowser: { name: report.name } });
  } catch {
    // This call can still carry the report. The next one detects again.
  }
}

async function readBrowser(nav) {
  const brands = [];
  const data = nav?.userAgentData;
  if (Array.isArray(data?.brands)) brands.push(...data.brands);
  if (typeof data?.getHighEntropyValues === 'function') {
    try {
      const high = await data.getHighEntropyValues(['fullVersionList']);
      if (Array.isArray(high?.fullVersionList)) brands.push(...high.fullVersionList);
    } catch {
      // A refusal leaves the low-entropy brands. It is not "unknown".
    }
  }
  const braveApi = typeof nav?.brave?.isBrave === 'function';
  let brave = false;
  if (braveApi) {
    try {
      brave = await nav.brave.isBrave() === true;
    } catch {
      brave = false;
    }
  }
  const detected = browserFromClientHints({ brands, userAgent: nav?.userAgent || '', brave });
  const stored = await readStored();
  const report = reportForContext({
    detected,
    stored,
    braveApi,
    worker: inServiceWorker(),
  });
  if (report?.name && report.name !== stored?.name) await writeStored(report);
  return report;
}

/** The report for this process. `null` means Link could not name the browser. */
export function loadLinkBrowser() {
  if (cached !== undefined) return Promise.resolve(cached);
  loading ??= readBrowser(currentNavigator()).then(report => {
    cached = report;
    return report;
  }).catch(error => {
    loading = null;
    throw error;
  });
  return loading;
}

/** @param {{ name: string } | null | undefined} report */
export function linkBrowserParam(report) {
  if (!report || typeof report.name !== 'string' || !report.name) return '';
  return `browser=${encodeURIComponent(JSON.stringify({ name: report.name }))}`;
}

/** @param {string} path @param {{ name: string } | null | undefined} report */
export function withLinkBrowser(path, report) {
  const extra = linkBrowserParam(report);
  if (!extra) return path;
  return `${path}${path.includes('?') ? '&' : '?'}${extra}`;
}

export function registerBrowser() {
  // The first save should not be the first time brands are read. A failure
  // leaves the field off; the desktop keeps its coarse label.
  void loadLinkBrowser().catch(() => {});
}
