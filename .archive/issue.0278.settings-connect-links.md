---
issue: 278
title: "[Settings] Rename Connect headers & add Chrome/Firefox extension download links near Pair a browser"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/278
owner: github
arkitype: [01, 04]
prerequisites: []
---

# Connect headers that say what they connect, and the extension one click from Pair a browser

## What

- Setup → `Connect` is now **Connect / Pair Browser**; `Connection` is **Connect with Agent / MCP**.
  The titles live in `src/preference-groups.mjs`, so the test holds them without rendering.
- The pairing section has a **Download Orbiter Link** row: Chrome / Edge (.zip) and Firefox (.xpi),
  with a one-line install hint (Load unpacked; Load Temporary Add-on).

## How the links resolve

`src/extension-downloads.mjs` reads the GitHub releases API for this install's channel
(`releaseChannel`): `releases/tags/dev-latest` for dev, `releases/latest` for stable.

```yaml
chrome:  orbiter-link-chrome-v*.zip, else Orbiter-Link-*.zip
firefox: Orbiter-Link-*.xpi,         else Orbiter-Link-*.zip
before_the_lookup_answers: both links open https://github.com/Anant/tekt.orbiter/releases
offline_timeout_ratelimit_non2xx_badjson: same fallback, with a note naming why
release_answers_without_a_package: same fallback, and the note names the tag and the browser
only_links: browser_download_url on https://github.com/
```

The webview CSP gains `https://api.github.com` in `connect-src`; downloads open in the browser.

## Ruled out

- **Building URLs from `BUNDLED_EXTENSION_VERSION`.** A release can carry a newer Link than this
  build, and a guessed name 404s silently when the asset naming moves. The API names what is there.
- **A silent fallback.** When a release answers with no matching package, the note says so: the
  naming changed and someone has to look.
- **Linking the edge store zip separately.** The Chrome store zip loads unpacked in Edge too, and
  the issue asked for one Chrome (and Edge) link.

## Done when

The headers read as above, both download buttons open the channel's packages when GitHub answers
and the releases page when it does not, and `tests/extension-downloads.test.mjs` passes.
