# Orbiter Link store packages

Prepare only. This page is the listing pack for
[#100](https://github.com/Anant/tekt.orbiter/issues/100) (Chrome Web Store),
[#101](https://github.com/Anant/tekt.orbiter/issues/101) (Microsoft Edge Add-ons), and
[#114](https://github.com/Anant/tekt.orbiter/issues/114) (Firefox Add-ons). Nothing in the
repository submits a package. Upload waits on Rahul's go-ahead and on the publisher accounts.

## Packages

| File | Who it is for | Manifest |
| --- | --- | --- |
| `Orbiter-Link-<version>.zip` | Load unpacked, in any browser | Full manifest. Firefox id `orbit@anant.us`. `background.scripts` and `background.service_worker` both name `background.js`. The docked panel is named twice, as `side_panel` and `sidebar_action`. |
| `Orbiter-Link-<version>.xpi` | Firefox Add-ons | The same, without `side_panel` and the `sidePanel` permission, which Firefox warns about. |
| `orbiter-link-chrome-v<version>.zip` | Chrome Web Store | Firefox id, `sidebar_action` and `background.scripts` removed. Service worker and `side_panel` kept. |
| `orbiter-link-edge-v<version>.zip` | Edge Add-ons | Same bytes as the Chrome zip. There is no second extension tree. |

`<version>` is `browser-extension/manifest.json` `version` (currently 0.3.4), so the Chrome file
is `orbiter-link-chrome-v0.3.4.zip`.

Build them from a checkout:

```sh
pnpm package:extension
```

That writes `dist-extension/`. The Release workflow runs the same script and attaches all four
files. Each archive has the extension at the root, plus `LICENSE` and `NOTICE`, and no dotfiles.
The source `manifest.json` is not rewritten.

Chrome and Edge reject `browser_specific_settings` and `background.scripts`. Those keys stay in
the Firefox archive because Add-ons needs the id, and Firefox still runs the event-page scripts.
Stripping happens when the zip is built.

## Manifest audit

`scripts/package-extension.mjs` refuses to zip when any of these move:

- Name is Orbiter Link.
- Description is 1–132 characters (the Chrome Web Store limit on `description`).
- Permissions are `activeTab`, `scripting`, `sidePanel`, and `storage`. No `<all_urls>`, no `*://*/*`.
- Optional hosts are exactly loopback and the official provider origins listed below.
- Firefox id is `orbit@anant.us`.
- Icons are `icons/16.png`, `icons/32.png`, `icons/48.png`, and `icons/128.png`.
- `side_panel` and `sidebar_action` both open `panel.html`, the popup is still named, and the
  toolbar shortcut is there.
- Manifest V3, no `update_url`.

The extension sources are plain scripts. They are not minified or bundled, so a Firefox source
upload can be the Firefox zip.

## Permission justifications

| Permission | Why it is there |
| --- | --- |
| `activeTab` | **Save this chat** reads the open tab's title and URL when the person clicks the button. |
| `scripting` | **Import existing chats** runs the provider's own list request in a tab on that site. |
| `sidePanel` | The toolbar icon opens Orbiter Link docked beside the page. Chrome and Edge only. It gives no access to the page. |
| `storage` | The pairing token, the companion port, and the rename queue stay in extension storage on this computer. |

| Optional host | Why it is there |
| --- | --- |
| `http://127.0.0.1/*` | The Orbiter desktop app listens on loopback, ports 41479–41483. The browser asks before the extension may call it. |
| `https://claude.ai/*` | Import reads Claude project and chat titles and links. |
| `https://chatgpt.com/*` | Import reads ChatGPT project and chat titles and links. |
| `https://grok.com/*` and `wss://grok.com/*` | Import reads Grok chat, project, and bot titles and links. The bot roster is a websocket on that host. |
| `https://gemini.google.com/*` | Import reads Gemini chat and gem titles and links. |
| `https://copilot.microsoft.com/*` | Import reads Copilot chat and agent titles and links on the retired consumer host, which now redirects to `copilot.com`. |
| `https://copilot.com/*` | Import reads the current consumer Copilot history (`GetConversationPageHistoryList`) and agent list. Titles and links only (#170). |
| `https://m365.cloud.microsoft/*` | Import reads Microsoft 365 Copilot chat and agent titles and links. Pages, notebooks, and message streams are not requested (#170, #171). |

Message bodies are not requested. A new host has to be added here, with a reason, before the
packager will accept it.

## Privacy disclosure

Orbiter Link reads conversation and project titles, ids, links, and dates from the sites above,
in the browser the person is already signed into. It stores that index in the Orbiter app on
this computer. It does not read message content, does not take an API key, and does not send
the index to a server of ours. There is no account and no telemetry. Principle 2 in
`.knowledge/orbit.principles.md`.

A public privacy page on the Anant Corporation site is still required before submission. This
paragraph is the text that page should carry.

## Listing copy

**Name:** Orbiter Link

**Short description** (132 characters; this is also `manifest.json` `description`):

> Pairs this browser with the Orbiter desktop app and catalogs chat titles and links. No message content. Stays on this computer.

**Long description:**

> Orbiter Link is the browser extension for the Orbiter desktop app. It pairs this browser with Orbiter on this computer and catalogs chat and project titles and links from Claude, ChatGPT, Grok, Gemini, and Copilot. Save this chat sends the open tab's title and URL. Import existing chats reads those sites' own lists. Message content is not read. The index stays in the Orbiter app on this computer. The robot and preferences stay in the desktop app.

**Icons:** `browser-extension/icons/128.png` is the 128×128 store icon. Smaller sizes are in the
same folder.

**Screenshots:** 1280×800 store screenshots are not in the repo yet. Take them after the extension
icon is distinct from the desktop robot ([#97](https://github.com/Anant/tekt.orbiter/issues/97)).
Do not submit without them.

## Before anyone uploads

- [ ] Chrome Web Store developer account, trader status, and the one-time fee, on Anant's account.
- [ ] Microsoft Partner Center account for Edge Add-ons.
- [ ] Mozilla Add-ons account. Unlisted signing can come before the public listing.
- [ ] Store API credentials saved as repository secrets. Never paste them into a commit or a chat.
- [ ] Privacy policy URL published, using the disclosure above.
- [ ] 1280×800 screenshots under the Orbiter Link name.
- [ ] Rahul's explicit go-ahead. The release workflow attaches the zips. It does not upload them.
