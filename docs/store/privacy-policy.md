# Orbiter Link privacy policy

**Effective:** 24 December 2026 · **Disclosure version:** 1 · **Publisher:** Anant Corporation

Orbiter Link is a browser extension. It pairs your browser with the Orbiter desktop app on the same
computer, so you can find your AI chats by title. It does nothing useful without that app.

In short: Orbiter Link reads the titles and links of your chats and passes them to the Orbiter app
on your own computer. Anant Corporation does not receive them. There is no account, no telemetry,
no advertising, and nothing is sold.

## Before your first import

Orbiter Link shows this before the first import, and imports nothing until you choose
**Agree and import**.

- **What is read.** Import reads your lists of chats, projects and bots on the chat sites you allow: Claude, ChatGPT, Grok, Gemini and Copilot. It uses the session you are already signed in to.
- **What is kept.** It keeps titles, links, ids and dates, which project or bot a chat belongs to, the id of the account it came from, and the name of this browser.
- **What is not kept.** It does not ask for the messages in your chats. If a site includes message text in a list, that text is ignored and not kept.
- **Where it goes.** Orbiter Link sends the list to the Orbiter desktop app on this computer. It does not send it to Anant Corporation or anyone else.
- **After an update.** Orbiter Link may read your Grok lists again by itself after it is updated.
- **Your choice.** If you choose Not now, nothing is imported and the rest of Orbiter Link still works. You can turn import off later in its settings.

If this text changes what is read, kept or sent, Orbiter Link asks you again.

## Everything Orbiter Link handles

| What | When | Where it goes |
| --- | --- | --- |
| Titles, links, ids and dates of chats, projects and bots, and which project or bot a chat belongs to | You import, an update reads Grok again, or you turned on automatic import and a chat site is open in a tab | The Orbiter app on this computer |
| The id of the chat-site account a chat came from. It is an opaque id. Email addresses are refused | Import | The Orbiter app on this computer |
| The title and link of the open tab | The title is shown in the popup or side panel when the tab is a chat. It is saved when you click **Save current tab** | The Orbiter app on this computer |
| What you type to search your saved chats | You search | The Orbiter app on this computer |
| A prompt or dictated text you ask Orbiter to place in a chat | You choose to place it | The message box of the chat page you chose. Orbiter Link never sends the message. The site may keep what is typed on its page under its own terms |
| The name of your browser | Each request to the Orbiter app | The Orbiter app on this computer, so a chat can open in the browser it came from |
| The browser's number for a tab, and whether the edge handle shows in it. Not the address, title or content | You turn on **Edge handle on chat sites** | The Orbiter app on this computer, so only one handle shows. It is not saved |
| Your signed-in session on a chat site | Import | Only back to that same site. Orbiter Link does not store it or pass it to the Orbiter app |

A few details of import:

- When Claude has no title for a chat, its own short summary of that chat is used as the title.
- Some lists arrive with more than Orbiter Link keeps, such as an account email or a Gemini gem's
  instructions. Those are dropped.
- To read more than one Claude organization, Orbiter Link switches the active organization in your
  claude.ai cookie and puts it back when it is done.

## Automatic import

This is off until you turn on **Import new chats automatically** in Orbiter Link's settings, and it does
nothing before you have agreed to import. While a chat site is open in a tab, it reads the newest page of
that site's lists about every 15 minutes, and goes further only while it finds something new. It reads
and keeps the same things as an import and sends them to the same place. It does not open tabs, switch
your Claude organization, read private windows, or remove anything from Orbiter.

## What stays in the extension

Orbiter Link keeps these in the browser's own extension storage on this computer:

- the pairing token and the port of the Orbiter app;
- chats you saved while Orbiter was closed, until they are sent;
- the most recent chats list, so the popup opens at once;
- the last import report, which can name your Claude organizations. It is copied only when you
  click **Copy import report**;
- whether automatic import is on, and for each site when it last ran, what it counted and when it may
  run again;
- your answer to the disclosure, the name of your browser, and small display settings. If you
  move or hide the edge handle on a site, that includes the site's address and where the handle is.

They stay until they are replaced or you remove the extension, which deletes them.

## What the Orbiter app does with it

The Orbiter app keeps the index on this computer until you delete an entry there or delete its
data. The app has optional features that use other services, such as a model you choose. Those are
off until you turn them on, and the app names the recipient first. This policy covers the browser
extension.

The connection between the extension and the app uses `127.0.0.1`, which does not leave your
computer. The app accepts it only from a browser you have paired.

## Sharing and use

Orbiter Link does not send your data to Anant Corporation, and no one at Anant Corporation can read
it. It is not sold, not used for advertising or credit decisions, and not shared with third parties.
It is used only to list, search and open your chats. Orbiter Link's use of the data complies with the
Chrome Web Store User Data Policy, including the Limited Use requirements.

## Your controls

- **Say no.** Choose **Not now** and nothing is imported.
- **Turn import off.** In Orbiter Link, open settings, choose **What import reads, and turning it
  off**, then **Turn import off**. A running import makes no further request to a chat site and sends
  nothing more to the Orbiter app, even if you agree again straight away. What the app had already
  saved stays there. If Claude's active organization was switched, it is still put back.
- **Turn automatic import off.** Clear **Import new chats automatically**. Turning import off does this
  too, and agreeing to import again does not turn it back on.
- **Limit the sites.** Each chat site is a separate permission you can remove in the browser's
  extension settings.
- **See and delete.** Everything imported is visible in the Orbiter app, and you can delete it there.
- **Remove everything the extension holds** by removing the extension.

## Changes and questions

Changes are made in this file, and its
[history](https://github.com/Anant/tekt.orbiter/commits/main/docs/store/privacy-policy.md) is public.
Ask a question at [github.com/Anant/tekt.orbiter/issues](https://github.com/Anant/tekt.orbiter/issues).
Issues are public, so do not include anything private.
