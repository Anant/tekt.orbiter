# 01 — Infrastructure: runtime shape, reused crates, what is left behind

## Freefall's shape at 67d3757

Three programs and a wire between them:

- **The brain**, Python (`src/freefall/`), a separate process that holds the model keys, plans,
  runs the safety gate (`src/freefall/safety/gate.py`) and listens on
  `ws://127.0.0.1:8765/v1/session` (`FF:protocol/freefall-protocol.v1.json:7`). Loopback only
  unless the user opts into a remote brain over `wss://` (`FF:protocol/README.md:62`).
- **The macOS app**, Swift (`app/`), and **the Windows and Linux clients**, Rust (`clients/`,
  a Cargo workspace, edition 2024, `rust-version = "1.85"`, every dependency pinned `=x.y.z` and
  built `--locked`, `FF:clients/Cargo.toml`).
- **The protocol**: one WebSocket per session, JSON envelopes `{type, id, session, ts, data}` plus
  binary media frames with a 13-byte `>BdI` header (`FF:protocol/freefall-protocol.v1.json:12`).
  A launcher-issued owner token proves, by HMAC over a per-session nonce, that the brain on the port
  is the one this launch started (`FF:clients/core/src/session.rs:261`, `owner.rs`).

The Rust workspace already rebuilds parts of the brain in Rust, one crate at a time
(`clients/brain/`): `freefall-gate` (phase 1, the rule layer of the safety gate),
`freefall-lines` (phase 2a, the command-line grammar) and `freefall-pycompat` (how Python's `str`
and `re` read characters). The Python gate stays the reference; parity tests require verdict-for-
verdict agreement (`FF:clients/brain/gate/src/lib.rs:1`).

## Orbiter's shape (Approach A)

Hybrid into `tekt.orbiter`: the Freefall pieces that are pure rules run **in-process** inside the
Tauri app (`src-tauri/`). There is no brain process, no WebSocket and no second listener.

```yaml
runtime:
  process: the Orbiter Tauri app; nothing else is started
  listeners: the existing companion service only, 127.0.0.1, first free of 41479-41483
             (.arkitype/00-arkitype.md SITE PROFILE.service). No 8765, no ws://, no wss://.
  protocol_v1: used as an in-process message vocabulary (04), never serialized to a socket
  owner_proof: not needed — there is no port another program could hold
  model: none by default (00 ORBITER POLICY.model_calls_default)
```

## Gate deny rules: decision

**Reuse the MIT Rust crates `freefall-gate` (safety gate) and `freefall-lines` (command parser),
pinned to 67d3757, with attribution (00).** This settles the regex/gate question:

- **No native re-expression.** Rewriting the deny patterns in Orbiter's own regex dialect would fork
  ~2,100 lines of deny logic (`FF:clients/brain/gate/src/deny.rs`) away from the 11 MB parity
  fixture that proves them, and lose every later upstream fix.
- **No Python dependency.** Nothing in Orbiter runs Python or calls the Python gate; the crates are
  pure Rust over `regex` and `fancy-regex`.
- **No `regex`-only rewrite.** Several patterns need look-around and possessive groups
  (`FF:clients/brain/gate/src/pypatterns.rs:4`), which the `regex` crate does not do.

### Finding: the crates bring `freefall-pycompat` with them

The issue text says "no Python-regex compatibility dependency". At 67d3757 that is not literally
true of the crates as published: both depend on a third workspace crate, `freefall-pycompat`
(`FF:clients/brain/gate/Cargo.toml`, `FF:clients/brain/lines/Cargo.toml`). It is **Rust**, MIT,
in the same workspace — generated tables of how Python's `str`/`re` classify characters
(whitespace, word characters, digits of other scripts, case folding) and a translator that turns
the Python pattern strings into `fancy-regex` syntax at first use
(`FF:clients/brain/pycompat/src/lib.rs:1`, `FF:clients/brain/gate/src/deny.rs:44`). The gate's
verdicts depend on it: `\s` and `\w` must match what Python's `re` matched, or text that Python
denies could pass.

So the reuse is **three crates, not two**, and no Python runtime. Read "no Python-regex
compatibility dependency" as "no dependency on Python or on a Python-regex library"; vendoring
`freefall-pycompat` alongside is required, not optional. Removing it would be a re-expression,
which the decision above rules out.

```yaml
vendored (by #235, not by this change):
  freefall-gate:     clients/brain/gate      deps: freefall-lines, freefall-pycompat, regex, fancy-regex
  freefall-lines:    clients/brain/lines     deps: freefall-pycompat, serde_json
  freefall-pycompat: clients/brain/pycompat  deps: fancy-regex
pins (FF:clients/Cargo.toml):
  regex: "=1.13.2"   (default-features = false, features = [std, unicode, perf])
  fancy-regex: "=0.20.2"  (same features)
  serde_json: "=1.0.157"
build_profile: >
  Upstream sets opt-level 3 for fancy-regex, regex-automata and regex-syntax in dev builds because
  the parity test runs the patterns about a million times. Carry that into src-tauri/Cargo.toml
  if the parity test is carried.
fail_closed: >
  fancy-regex stops at BACKTRACK_LIMIT = 50_000_000 per search (FF:clients/brain/gate/src/deny.rs:35);
  hitting it, or any engine error, denies. Orbiter keeps that.
```

Not vendored: `freefall-client-core` and `freefall-protocol`. Orbiter takes their *rules* (03) and
*vocabulary* (04) as spec and writes its own in `src-tauri`, because the crate is built around the
WebSocket session it is leaving behind (`FF:clients/core/src/lib.rs`, `session.rs`, `transport.rs`).

## Left behind

| What | Where at 67d3757 | Why it does not come |
| --- | --- | --- |
| Python brain | `src/freefall/`, `pyproject.toml` | A separate brain process is a mandatory runtime component in Freefall; Orbiter has none (03 D4). Its rule layer is already in Rust (`freefall-gate`). |
| Swift app | `app/` | macOS client; Orbiter's shell is Tauri. Patterns may be read as ideas only. |
| WebSocket transport | `clients/core/src/transport.rs` | No socket under Approach A. |
| Owner proof | `clients/core/src/owner.rs` | Exists to prove which process holds port 8765; nothing listens. |
| Runner / headless CLI | `clients/core/src/runner.rs` | Carries `--yes` and the headless confirm path Orbiter does not inherit (03 D2). |
| Session over the wire | `clients/core/src/session.rs` | Rules are re-specified in 03; the wire loop is not reused. |
| Port 8765 | `FF:protocol/freefall-protocol.v1.json:7` | No second listener. Orbiter's one service stays on 41479-41483 (principle 4, `.knowledge/orbit.principles.md`). |
| Brain binary media header | `x-media` | Nothing crosses a process boundary. Phase 1A sends no frames at all. |
| Platform clients | `clients/windows`, `clients/linux` | Phase 1B capture/AX/input primitives are a separate, later extract with their own attribution; not part of this spec. |

## open_decisions

- Vendor location in this repository (`src-tauri/vendor/freefall/…` or a workspace member) — #235.
- Whether the 11 MB `gate_cases.json` parity fixture is vendored (it proves Rust = Python at
  67d3757) or the parity test is run only upstream and recorded by commit. 03 lists both ways.
- Tracking upstream: a pinned commit with a recorded diff per bump, or a fork. Until decided, the pin
  is 67d3757 and any change to vendored code is listed in `CHANGES.freefall.md`.
