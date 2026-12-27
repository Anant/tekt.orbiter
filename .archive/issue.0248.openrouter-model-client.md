---
issue: 248
title: "[W7-1.11b] Add OpenRouter as explicit fixed-host own-API-key model client provider"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/248
owner: github
arkitype: [03]
prerequisites: [224]
---

# OpenRouter as a fixed-host own-key provider

Our reading of #248. Extends `src-tauri/src/model_clients.rs` (#224) with OpenRouter as a third
`own_key` vendor, beside Anthropic and OpenAI. No UI yet; #234 still adds the opt-in sheet.

## What

`KeyVendor::Openrouter` posts to the fixed URL
`https://openrouter.ai/api/v1/chat/completions`. The user's key is stored in the OS keychain
under service `orbiter.model-key`, account `openrouter`, the same convention as `anthropic` and
`openai`. The call reads that key at request time and never from the environment, a file, or
the workspace.

`model_recipient` names the destination `openrouter.ai -> <provider/model>` so the user sees
both the host that receives the text and the upstream slug they chose (for example
`openrouter.ai -> anthropic/claude-3.5-sonnet`). Changing the slug changes the recipient id, so
consent does not carry over.

The request is OpenAI-compatible chat completions, text only: no tools, functions or MCP keys
in the body; a reply that reports a tool call is refused. Timeout and cancellation reuse the
same `bounded` race as the other HTTP paths. The only extra header is `X-Title: Tekt Orbiter`.

## Why it matters

Principle 1 allows a model call on the user's own key only when that path is chosen explicitly.
OpenRouter is a distinct recipient and a distinct bill from Anthropic, OpenAI, a local model
and a signed-in CLI. Principle 8 requires that recipient to be shown before the first call.
A user-supplied base URL would let a key and the utterance leave for an unnamed host, which
#224 already ruled out for the other vendors.

## Ruled out

- A base-URL override, including `OPENROUTER_BASE_URL`. The host is fixed so SSRF and recipient
  disclosure stay honest.
- Reading `OPENROUTER_API_KEY` from the environment, or writing the key anywhere but the
  keychain.
- Silent fallback from OpenRouter to Anthropic, OpenAI, a local model or the CLI, and the
  reverse.
- `HTTP-Referer`. OpenRouter uses that header to create a public app listing. Orbiter has no
  public site URL, and a GitHub or localhost Referer would either list the app or leak a local
  address. `X-Title` alone does not create a listing.
- Tool, shell, file, MCP or agent execution on this path.
- OpenRouter `:online` model variants, including `:free:online`. That suffix turns on paid
  web search even when the request body names no tools.

## Done when

The acceptance list in #248 is met with tests, and the PR merges to `dev`.
