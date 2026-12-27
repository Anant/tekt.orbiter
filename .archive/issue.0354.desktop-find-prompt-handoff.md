---
issue: 354
title: Desktop Find widget dead-ends on '> prompt' instead of opening the chat in browser
state: done
opened: 2026-12-23
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/354
owner: github
arkitype: [03, 04]
prerequisites: []
---

# A prompt typed in desktop Find reaches the chat

The GitHub issue is the report. This file is the reading used while building it.

## What

With **Type into an open chat** on, `<query> > <prompt>` in the desktop Find box opened nothing. A
notice asked the person to run the same search again in Orbiter Link. The same stop was on New chat
for ChatGPT, Grok, and Gemini.

```yaml
queue:  the window gives the prompt to the companion service, which holds it in memory for a minute
open:   the chat opens in the browser Settings chose, with `#orbiter-prime=<one-time id>` on the link
claim:  tabs.onUpdated wakes Orbiter Link, which trades the id for the prompt at POST /primes/claim
type:   the same primeComposer as a prompt from Orbiter Link. One selector, no draft overwritten
report: POST /primes/result, shown in the window. After 45 seconds with no answer, that is shown
```

## Why it matters

The person has already said which chat and what to type. Asking for both again is the one thing
principle 6 rules out: it says what failed and leaves them nowhere useful.

## Ruled out

- **Submitting.** Principle 5. The handoff ends with the text in the composer.
- **The prompt in the link.** It would be in browser history, and in a query it would reach the
  provider. ChatGPT and Grok can send `?q=` on load. The id is random, works once, and a fragment is
  not sent to a server.
- **Orbiter Link polling for work.** A Manifest V3 worker sleeps, so a poll would miss the prompt.
  The tab opening is what wakes it.
- **Matching the claim by chat link.** Two tabs can be on one chat, and every page load on a
  provider would have to ask the desktop. Only a marked link does.
- **Saving the prompt.** It is not in the workspace or the database. No route lists what is waiting.
- **Typing after a redirect, or after a switch of chat.** A sign-in page or another chat gets
  nothing. The address is read again right before the write, in the page: these sites change chats
  without a reload, and a check made before the wait for the composer is out of date by the end. The project prefix
  ChatGPT adds, and Gemini's account prefix, are still the same chat.
- **Choosing the paired browser over the one in Settings.** The person's choice opens. If it is not
  the paired one, the notice says the prompt was not picked up.

## Done when

- Enter, or a click, on a Find result with `> prompt` opens the chat, and the prompt is in its
  composer, unsent.
- Unpaired, service stopped, an older Orbiter Link, no site permission, signed out, or a draft
  already there: the chat still opens, and a notice says the prompt was not placed.

The path is unit-tested on both sides. A live pass on each provider is still to be done: whether each
site leaves an unknown fragment alone while it loads can only be seen in a signed-in browser.
