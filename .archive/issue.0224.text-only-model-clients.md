---
issue: 224
title: "[W7-1.11] Phase 1A slim text-only model clients: signed-in CLI, local model, OS keychain key"
state: done
opened: 2026-12-21
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/224
owner: github
arkitype: [03]
prerequisites: [205]
---

# Text-only model clients

Our reading of #224. The layer that Phase 1A opt-in intent routing (#234) calls, and the only
way Orbiter may send anything to a model. Code: `src-tauri/src/model_clients.rs`.

## What

One call, `route_intent(selection, request, cancel)`, that sends one utterance and a list of
allowed intents to exactly one path the user chose, and returns `{ intent, query, confidence,
recipient }`:

| Path | Billing | Recipient | How |
| --- | --- | --- | --- |
| `signed_in_cli` (`claude-code`) | `subscription` | the user's Claude subscription | `claude --print`, answer-only flags below, text on stdin |
| `local_model` (Ollama or OpenAI-compatible) | `local` | a loopback address | HTTP POST, no credential |
| `own_key` (Anthropic or OpenAI) | `own_api_key` | `api.anthropic.com` / `api.openai.com`, fixed | HTTP POST, key read from the OS keychain at call time |

Tauri commands: `model_recipient`, `model_route_intent`, `model_cancel`, `model_key_set`,
`model_key_present`, `model_key_delete`. No UI yet; #234 adds the opt-in, the recipient sheet and
the indicator.

- **Recipient before the first call.** `model_recipient` names the destination, the model and the
  billing. The window stores the returned `id` as `confirmed_recipient` once the user accepts it.
  A call whose recipient id differs (another model, host, path or billing) is refused with
  `recipient_not_confirmed` and the new recipient, before anything is started or read.
- **No fallback.** Each path's failure returns. Path and billing must agree (`signed_in_cli` is
  only `subscription`, and so on). The CLI's documented status (`claude auth status`) must report a
  subscription; `api_key`, `api_key_helper`, `third_party`, signed-out or unreadable stops the call
  with `billing_mismatch` or `unavailable`. The child runs with every key variable in
  `clients::SCRUBBED_ENV` removed. Tests use counting fakes to prove a failed path reads no key,
  makes no HTTP request and starts no CLI.
- **Text only.** Claude Code runs with `--tools ""`, `--strict-mcp-config` (and no
  `--mcp-config`), `--safe-mode` (CLAUDE.md, skills, plugins, hooks, MCP servers off; auth
  unaffected), `--disable-slash-commands`, `--permission-mode dontAsk`,
  `--no-session-persistence`, a fixed system prompt, in an empty throwaway directory. The user's
  words go to stdin, never argv; model names are checked so they cannot carry a flag. A result
  with more than one turn or any permission denial is refused as a tool call. HTTP bodies are
  checked for tool, function and MCP keys before they leave; replies with `tool_use`,
  `server_tool_use`, `tool_calls` or `function_call` are refused, not read.
- **Structured.** The reply must be a JSON object whose `intent` is one of the caller's allowed
  intents or `none`. Anything else is `bad_response`.
- **Bounded.** 8 s default, clamped to 0.25–20 s. `model_cancel(call_id)` cancels; losing the race
  drops the future, which aborts the request or kills the child (`kill_on_drop`). Redirects are
  not followed, so neither text nor key can be handed to another host.
- **Keys.** Only in the OS keychain (`keyring`: macOS Keychain, Windows Credential Manager, Linux
  kernel keyutils), service `orbiter.model-key`, account `anthropic` or `openai`. Never returned to
  the window, never in the workspace, preferences, a file or the environment. Orbiter ships none.

## Why it matters

Principle 1 allows a model call only on these three paths and rules out silent fallback;
principle 8 requires the recipient to be shown first. `clients.rs` only checks CLI status and its
`run_client` takes arbitrary arguments, so it is not reused as a model transport; only its
discovery helpers and the scrub list are shared.

## Provider terms read

- **Claude Code**: `--print` with the user's own sign-in, started by the user's choice, from the
  user's machine. The flags above are those of Claude Code 2.1.x; an older CLI that lacks one
  fails on the unknown option, which is no call rather than an unsafe one. `--bare` is ruled out:
  it never reads OAuth and so would switch the user to API-key billing.
- **Codex**: refused (`unsupported`). `codex exec` always has a sandboxed shell; there is no
  non-interactive mode with shell and file access off. No integration is better than that one.

## Ruled out

- Codex as a model path, until it has a tool-free non-interactive mode.
- Any retry on another path or billing source; any "use my key if the CLI fails" option.
- A base-URL override for the key path, and local-model addresses off loopback.
- `--bare`, `--mcp-config`, `--allowedTools`, `--add-dir`, `--resume`/`--continue` on the CLI.
- Reusing `clients::run_client` for inference.
- Logging the utterance, the reply or the key.

## Known limits

- Linux keyutils storage does not survive a reboot or logout; Phase 1A is Windows first. Secret
  Service would need `libdbus` at build time and is left for a later issue.
- On Windows a `claude.cmd` npm shim is a `cmd.exe` parent: killing it may leave the `node` child.
  `find_executable` prefers `claude.exe` (the native installer) when both exist. A job object
  would close this.
- Nothing here has called a real model. Every path is exercised against fakes and a fake `claude`
  script.

## Done when

The acceptance list in #224 is met with tests, the PR merges to `dev`, and #234 consumes it.
