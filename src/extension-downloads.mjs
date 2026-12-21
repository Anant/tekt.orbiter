// Where Settings sends a person to download Orbiter Link, next to Pair a browser.
//
// The release that matches this install's channel is read from the GitHub API: `dev-latest` for
// dev, the Latest release for stable. Asset names carry the version, so they are matched by
// pattern. When the API is unreachable or rate-limited, the links fall back to the releases page.
// A release that answers without a package is said out loud: the asset naming moved.

export const RELEASES_PAGE = 'https://github.com/Anant/tekt.orbiter/releases';

const API = 'https://api.github.com/repos/Anant/tekt.orbiter/releases';

/** How long Settings waits on the release lookup before it keeps the fallback links. */
export const DOWNLOADS_CHECK_MS = 8000;

/** Store packages first: they drop the Firefox-only manifest keys. Orbiter-Link-*.zip loads in both. */
const PATTERNS = {
  chrome: [/^orbiter-link-chrome-v[^/]+\.zip$/i, /^Orbiter-Link-[^/]+\.zip$/],
  firefox: [/^Orbiter-Link-[^/]+\.xpi$/, /^Orbiter-Link-[^/]+\.zip$/],
};

export const EXTENSION_INSTALL_HINT =
  'Chrome or Edge: unzip, open chrome://extensions, turn on Developer mode, then Load unpacked. Firefox: open about:debugging, This Firefox, Load Temporary Add-on, and choose the .xpi.';

export function releaseApiUrl(channel) {
  return channel === 'dev' ? `${API}/tags/dev-latest` : `${API}/latest`;
}

export function releaseLabel(channel) {
  return channel === 'dev' ? 'dev-latest' : 'the latest release';
}

/** Both links on the releases page. `reason` says why, or is '' before a lookup has answered. */
export function fallbackDownloads(channel, reason = '') {
  return { channel, resolved: false, chrome: { url: RELEASES_PAGE, name: '' }, firefox: { url: RELEASES_PAGE, name: '' }, reason };
}

function matchAsset(assets, patterns) {
  for (const pattern of patterns) {
    const found = assets.find(asset => asset && typeof asset.name === 'string' && pattern.test(asset.name)
      && typeof asset.browser_download_url === 'string' && asset.browser_download_url.startsWith('https://github.com/'));
    if (found) return { url: found.browser_download_url, name: found.name };
  }
  return null;
}

/** The package links a release names. A browser with no package keeps the releases page, and the reason names it. */
export function pickExtensionDownloads(release, channel) {
  const assets = Array.isArray(release?.assets) ? release.assets : null;
  if (!assets) return fallbackDownloads(channel, `${releaseLabel(channel)} has no asset list. Download from the releases page.`);
  const chrome = matchAsset(assets, PATTERNS.chrome);
  const firefox = matchAsset(assets, PATTERNS.firefox);
  const missing = [!chrome && 'Chrome', !firefox && 'Firefox'].filter(Boolean);
  const where = release?.tag_name ? `${releaseLabel(channel)} (${release.tag_name})` : releaseLabel(channel);
  return {
    channel,
    resolved: !missing.length,
    chrome: chrome ?? { url: RELEASES_PAGE, name: '' },
    firefox: firefox ?? { url: RELEASES_PAGE, name: '' },
    reason: missing.length ? `${where} has no ${missing.join(' or ')} package by the expected name. Download from the releases page.` : '',
  };
}

/** Never throws. Offline, a timeout, or a rate limit leaves both links on the releases page. */
export async function resolveExtensionDownloads(channel, { fetchImpl = globalThis.fetch, timeoutMs = DOWNLOADS_CHECK_MS } = {}) {
  const url = releaseApiUrl(channel);
  let response;
  try {
    response = await fetchImpl(url, { headers: { Accept: 'application/vnd.github+json' }, signal: AbortSignal.timeout(timeoutMs) });
  } catch {
    return fallbackDownloads(channel, 'GitHub could not be reached. The links open the releases page.');
  }
  if (!response || !response.ok) {
    const status = response?.status ?? 0;
    const limited = status === 403 || status === 429;
    return fallbackDownloads(channel, limited
      ? 'GitHub is rate-limiting release lookups. The links open the releases page.'
      : `GitHub returned HTTP ${status} for ${releaseLabel(channel)}. The links open the releases page.`);
  }
  let release;
  try { release = await response.json(); }
  catch { return fallbackDownloads(channel, `${releaseLabel(channel)} did not return JSON. The links open the releases page.`); }
  return pickExtensionDownloads(release, channel);
}
