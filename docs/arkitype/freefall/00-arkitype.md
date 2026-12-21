# 00 — Freefall extract: identity, provenance, profile

A specification extracted from Freefall for Orbiter's W7 work (Skydive/Freefall in Orbiter). It is
**a spec, not a port**: no Freefall code is copied into Orbiter by this change. Code reuse happens
later, in #235 (W7-1.12b), under the attribution terms below. GitHub issue:
[Anant/tekt.orbiter#207](https://github.com/Anant/tekt.orbiter/issues/207).

The five files follow the Arkitype layering used in `.arkitype/`:

| File | Layer |
| --- | --- |
| [00-arkitype.md](00-arkitype.md) | Provenance, licence, attribution, the profile the other four consume |
| [01-infrastructure.md](01-infrastructure.md) | Runtime shape, crates reused, what is left behind (brain, Swift, WebSocket, 8765) |
| [02-database.md](02-database.md) | What Freefall keeps on disk and in memory, and what Orbiter keeps instead |
| [03-software.md](03-software.md) | Every safety, consent, disclosure and privacy rule, traced to source; the gate; the tests carried over |
| [04-interface.md](04-interface.md) | The protocol v1 vocabulary: modes, capabilities, client errors, confirm reply, what the user is shown |

## Provenance

```yaml
SOURCE:
  repository: https://github.com/walidboulanouar/freefall
  commit: 67d375713405aab12cea4bc5eadab121d822af71      # short: 67d3757
  commit_date: 2026-12-18T07:10:24Z
  commit_subject: "Background open tells the model the app stays behind; an everyday requests bench"
  licence: MIT
  copyright: "Copyright (c) 2026 Freefall contributors"   # LICENSE, blob 87ad63f884af
  workspace_version: 0.3.0                                 # clients/Cargo.toml [workspace.package]
  extracted: 2026-12-20
  extracted_by: Claude Code session, for Anant/tekt.orbiter#207
  verified: >
    Cloned at the commit; `cargo test --locked -p freefall-client-core -p freefall-gate
    -p freefall-lines -p freefall-protocol` run on Linux (results in 03, "Carried-over tests").
```

Files read, with their git blob ids at the commit, so a later reader can tell whether a citation
still points at the same text (`git rev-parse 67d3757:<path>`):

| Blob | Path | Used for |
| --- | --- | --- |
| `9b1f586bfc82` | `protocol/freefall-protocol.v1.json` | modes, capabilities, client errors, confirm, envelope (04) |
| `7d591181d8d2` | `protocol/README.md` | "Rules every client keeps" (03, 04) |
| `b674444e6a7a` | `clients/core/src/safety.rs` | kill switch, input arbiter, confirm policy, mode gate |
| `9b56a23a8c93` | `clients/core/src/consent.rs` | consent before the first frame |
| `804aecac947c` | `clients/core/src/disclosure.rs` | naming who receives screen, text, audio |
| `8ad8554c2613` | `clients/core/src/privacy.rs` | capture scope, frame guard, accessibility filter |
| `cd0b555eeb41` | `clients/core/src/backend.rs` | the OS seams (`Capture`, `Accessibility`, `Input`, `ProcessProbe`) |
| `145026c9d449` | `clients/core/src/fakes.rs` | fake backends for tests |
| `ac2216bd09b1` | `clients/core/src/session.rs` | where the rules are applied (confirm reply, mode gate call) |
| `5eabc9ef2f4f` | `clients/core/src/runner.rs` | the headless CLI: `--yes`, drive refusal |
| `6a1fe2622e31` | `clients/protocol/src/lib.rs` | `Mode`, `posts_nothing` |
| `db21ab983bfd` | `clients/brain/gate/src/rules.rs` | key-combination and text rule layer |
| `11a1b85aa81d` | `clients/brain/gate/src/deny.rs` | hard deny on typed text |
| `ffafb21e0bf6` | `clients/brain/gate/src/agent.rs` | typed commands that start another agent |
| `dfd750ba783e` | `clients/brain/gate/src/keys.rs` | held-key names |
| `377fb5456b91` | `clients/brain/gate/src/pypatterns.rs` | the deny patterns, generated from `src/freefall/safety/gate.py` |
| `95a1d1f6fac1` | `clients/brain/gate/tests/backtracking.rs` | adversarial-repeat tests |
| `b497fa80667d` | `clients/brain/gate/tests/parity.rs` | Rust-vs-Python parity tests |
| `d922f6689835` | `clients/brain/gate/tests/fixtures/decoys.json` | 93 decoy texts that must be denied |
| `7e2b248225b7` | `clients/brain/gate/tests/fixtures/backtracking.json` | adversarial prefixes and units |
| `ada778f9ba33` | `clients/brain/lines/src/lib.rs` | the command-line parser crate |
| `d45e110427d9` | `clients/brain/pycompat/src/lib.rs` | Python character tables + pattern translator (see 01) |
| `947d37808119` | `clients/core/tests/session_fake.rs` | session-level safety tests on fakes |

## Citation convention

`FF:path:line` means `https://github.com/walidboulanouar/freefall/blob/67d375713405aab12cea4bc5eadab121d822af71/path#Lline`.
Every rule in `03` carries one. A rule with no `FF:` citation is Orbiter's own and says so.

## Attribution

When #235 vendors `freefall-gate`, `freefall-lines` (and, as `01` explains, `freefall-pycompat`),
each vendored directory keeps its upstream `Cargo.toml` `license = "MIT"` and gets a `NOTICE` that
reads:

```text
Portions of this directory are from Freefall (https://github.com/walidboulanouar/freefall),
commit 67d375713405aab12cea4bc5eadab121d822af71, used under the MIT License.
Copyright (c) 2026 Freefall contributors.
<full MIT licence text from Freefall's LICENSE>
Modifications by the Orbiter contributors are listed in CHANGES.freefall.md in this directory.
```

and the repository `NOTICE` / `LICENSING.md` gain one line pointing at it. The MIT terms require the
copyright and permission notice in all copies or substantial portions; a spec that paraphrases rules
and quotes short test strings, like this one, is not a copy of the software, but it names the source
anyway because traceability is the point.

## Profile

The values `01`–`04` refer to.

```yaml
FREEFALL PROFILE:
  modes: [dry-run, background, drive, guide]
  default_mode: dry-run
  capabilities: [ax.query, ax.elements, live, voice.out, draw, draw.visible, routines]
  client_errors: [stale_target, no_frame_mapping, no_target_app, off_target_window,
                  off_target_element, element_disabled, background_focus, bad_command,
                  draw_limit, draw_secure_field, draw_paused]
  observed_via: [ax-press, ax-focus, ax-insert, ax-value, ax-confirm, pid-events, hid-events,
                 dry-run, noop, overlay]
  nack_scopes: [user-input, escape, permission]
  safety_outcomes: [allow, confirm, block]           # SafetyEvent.outcome on the wire
  gate_actions: [allow, confirm, deny]               # freefall_gate::Action
  event_tag: 0x05C7D1FE                              # marks agent-posted input
  kill_window_s: 1.0                                 # Esc twice within this
  takeover_moves: { count: 3, window_s: 0.25 }       # mouse moves that count as a takeover
  max_elements: 150
  dialog_text_limit: 200
  crop_padding_pt: 8.0
  type_cap_chars: 2000                               # the `type` length the gate is timed at
  backtrack_limit: 50000000
  consent_file: "~/.freefall/client-consent.json"
  brain_endpoint: "ws://127.0.0.1:8765/v1/session"   # left behind, see 01

ORBITER POLICY (stricter, applies over the Freefall profile):
  phase_1a: voice + search + dictation; zero screen-capture permission prompts   # locked decision 3
  capture_default: none in 1A; never full display by default                     # see 03 D1
  consent_bypass: none                                                           # see 03 D2
  confirmations_off: not offered                                                 # see 03 D3
  brain_process: none; in-process under Approach A                               # see 01, 03 D4
  listeners: the existing companion service only (127.0.0.1:41479-41483); no 8765
  model_calls_default: zero; opt-in only via the user's signed-in CLI, a local model, or the
                       user's own API key in the OS keychain; never a silent fallback from
                       subscription to API key                                   # locked decision 1
  opendive_code: not reused; AudioIn/Hotkey/local STT built fresh in src-tauri   # locked decision 2
  ideas_only_references: [sourabhsinha396/opendive, DeskDive, freefall-windows, opensky]
```

The ideas-only references are UX, consent and overlay patterns to look at. Nothing in this extract
is taken from them, and no rule here cites them.
