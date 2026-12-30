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

`<version>` is `browser-extension/manifest.json` `version` (currently 0.3.5), so the Chrome file
is `orbiter-link-chrome-v0.3.5.zip`.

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
- Permissions are `activeTab`, `alarms`, `scripting`, `sidePanel`, and `storage`. No `<all_urls>`, no `*://*/*`.
- Optional hosts are exactly loopback and the official provider origins listed below.
- Firefox id is `orbit@anant.us`, `strict_min_version` is 140 or later, and
  `data_collection_permissions` is exactly the list under [Firefox Add-ons](#firefox-add-ons).
- Icons are `icons/16.png`, `icons/32.png`, `icons/48.png`, and `icons/128.png`.
- `side_panel` and `sidebar_action` both open `panel.html`, the popup is still named, and the
  toolbar shortcut is there.
- Manifest V3, no `update_url`.
- `chrome_url_overrides.newtab` is `search.html`. Chrome, Edge and Firefox all honour that key in Manifest V3. Installing Orbiter Link replaces the browser new tab with this page. The browser home page is not overridden.

The extension sources are plain scripts. They are not minified or bundled, so a Firefox source
upload can be the Firefox zip.

## Permission justifications

| Permission | Why it is there |
| --- | --- |
| `activeTab` | **Save this chat** reads the open tab's title and URL when the person clicks the button. |
| `alarms` | **Import new chats automatically** waits 15 minutes or more between reads. It is off until the person turns it on. The permission gives no access to any site. |
| `scripting` | **Import existing chats** and the automatic import run the provider's own list request in a tab on that site. **Edge handle on chat sites**, off by default, draws a small button at the side of the pages of sites already allowed. It does not read the page. |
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

## Privacy policy

The policy is [privacy-policy.md](privacy-policy.md). Every store listing uses this URL:

<https://github.com/Anant/tekt.orbiter/blob/main/docs/store/privacy-policy.md>

Releases are cut from `main`, so that URL is the policy for the build a store hands out. It answers
once `dev` is promoted to `main`. If the policy moves to the Anant Corporation site, change
`PRIVACY_POLICY_URL` in `browser-extension/background/disclosure.js` and the URLs on this page
together. A test fails when they differ.

## Disclosure before the first import

Chrome wants the disclosure and an affirmative answer inside the product, not only in a policy.
**Import existing chats and projects** opens it, and nothing is read until the person chooses
**Agree and import**. The text is `DISCLOSURE` in `browser-extension/background/disclosure.js`. The
same lines are in the policy, and a test compares them word for word.

The background worker checks the answer as well, so the Grok catch-up after an update does not run
for someone who has not agreed, and neither does the automatic import. That one also has its own
switch, which is off by default. A release that turns it on by default has to say so in the
disclosure. When a change alters what is read, kept or sent, change both texts
and raise `DISCLOSURE_VERSION`, and everyone is asked again.

## Listing copy

**Name:** Orbiter Link

**Short description** (132 characters; this is also `manifest.json` `description`):

> Pairs this browser with the Orbiter desktop app and catalogs chat titles and links. No message content. Stays on this computer.

**Long description:**

> Orbiter Link is the browser extension for the Orbiter desktop app. It pairs this browser with Orbiter on this computer and catalogs chat and project titles and links from Claude, ChatGPT, Grok, Gemini, and Copilot. Save this chat sends the open tab's title and URL. Import existing chats reads those sites' own lists. Message content is not read. The index stays in the Orbiter app on this computer. The robot and preferences stay in the desktop app. Installing Orbiter Link replaces this browser's new tab with the search home. The browser home page is unchanged. Remove the extension to get the browser new tab back.

This copy is for the Chrome Web Store and Firefox Add-ons. Edge has its own, below.

**Icons:** `browser-extension/icons/128.png` is the 128×128 store icon. Smaller sizes are in the
same folder.

**Screenshots:** 1280×800 store screenshots are not in the repo yet. Take them after the extension
icon is distinct from the desktop robot ([#97](https://github.com/Anant/tekt.orbiter/issues/97)).
Do not submit without them.

## Per-store fields

### Chrome Web Store

- **Privacy policy URL:** <https://github.com/Anant/tekt.orbiter/blob/main/docs/store/privacy-policy.md>
- **Data usage answers:** personally identifiable information (the account id), web history (chat
  links and titles), and website content (titles in the chat lists). Certify the three limited-use
  statements.

### Microsoft Edge Add-ons

- **Privacy policy URL:** <https://github.com/Anant/tekt.orbiter/blob/main/docs/store/privacy-policy.md>
- **Desktop app dependency.** Edge policy 1.2.3 allows an extension to depend on other software only
  when the description says so. The Edge description starts with it:

> **Requires the Orbiter desktop app.** Orbiter Link does not work on its own. Install the free Orbiter app for Windows, macOS or Linux on the same computer first, from https://github.com/Anant/tekt.orbiter/releases/latest, and keep it running while you import or search.
>
> Orbiter Link pairs this browser with Orbiter and catalogs chat and project titles and links from Claude, ChatGPT, Grok, Gemini, and Copilot. Save current tab sends the open chat's title and link. Import existing chats and projects reads those sites' own lists, after it shows you what it reads and you agree. Message content is not kept. The index stays in the Orbiter app on this computer. Installing Orbiter Link replaces this browser's new tab with the search home. The browser home page is unchanged.

- **Notes for certification:**

> This extension depends on the Orbiter desktop app (https://github.com/Anant/tekt.orbiter/releases/latest). To test it: 1) install and open Orbiter; 2) in Orbiter, open Preferences and choose Pair a browser; 3) in Orbiter Link, choose Allow Orbiter access, then Pair this browser; 4) open settings in Orbiter Link and choose Import existing chats and projects. Import needs a signed-in account on at least one of the supported chat sites. Without the desktop app, the extension says Orbiter isn't running.

### Firefox Add-ons

- **Privacy policy URL:** <https://github.com/Anant/tekt.orbiter/blob/main/docs/store/privacy-policy.md>
- **Data collection.** `browser_specific_settings.gecko.data_collection_permissions` is in the
  manifest. Mozilla counts data
  [handled outside the add-on or the local browser](https://extensionworkshop.com/documentation/publish/add-on-policies/),
  and applies that to native apps, so data that only reaches the Orbiter app still has to be
  declared. `none` would be false.

| Required data type | Why it is declared |
| --- | --- |
| `browsingActivity` | The links of the chats that are saved or imported. |
| `personallyIdentifyingInfo` | The id of the chat-site account a chat came from. Mozilla's examples include ID numbers. |
| `searchTerms` | What the person types to search their saved chats goes to the Orbiter app. |
| `websiteContent` | Titles, project names and dates read from the chat sites. |

- **Not declared:** `personalCommunications`, because messages are not kept or sent to the app, and
  `authenticationInfo`, because a site's session only goes back to that site.
- **Open question: `technicalAndInteraction`.** Orbiter Link also sends the browser's name, so a
  chat opens in the browser it came from. Firefox may class that as technical data, which can only
  be optional, and a temporary add-on starts with it off. Declaring it means not sending the name
  when it is off, and then a Firefox chat no longer records its browser. The name is in the policy
  and the disclosure. Decide this before the Firefox submission.
- **Firefox 140 or later.** `strict_min_version` was 128. Firefox shows the declaration at install
  only from 140. An older one would need a separate consent screen right after install.

## Before anyone uploads

- [ ] Chrome Web Store developer account, trader status, and the one-time fee, on Anant's account.
- [ ] Microsoft Partner Center account for Edge Add-ons.
- [ ] Mozilla Add-ons account. Unlisted signing can come before the public listing.
- [ ] Store API credentials saved as repository secrets. Never paste them into a commit or a chat.
- [ ] The privacy policy URL opens without signing in. It needs `docs/store/privacy-policy.md` on
      `main`.
- [ ] The `technicalAndInteraction` question under Firefox Add-ons is decided.
- [ ] 1280×800 screenshots under the Orbiter Link name.
- [ ] Rahul's explicit go-ahead. The release workflow attaches the zips. It does not upload them.
