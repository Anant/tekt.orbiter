# 03 — Software: the rules, traced to source

Every rule here cites `FF:path:line` at 67d3757 (00, "Citation convention"). The **Orbiter** column
says what Orbiter does with it:

- **adopt** — Orbiter keeps the rule as written.
- **stricter** — Orbiter keeps it and narrows it; the narrowing is under "Freefall defaults not
  inherited" below.
- **n/a 1A** — the rule guards screen capture or posted input, which Phase 1A does not have; it is
  adopted as written when Phase 1B brings that surface.
- **left** — tied to something left behind (01).

## Modes and the mode gate

| ID | Rule | Source | Orbiter |
| --- | --- | --- | --- |
| S1 | Four modes. **dry-run is the default**: plan every event, post nothing. | `FF:protocol/freefall-protocol.v1.json:24-25`, `FF:clients/protocol/src/lib.rs:104`, `FF:protocol/README.md:46` | adopt |
| S2 | dry-run and guide post nothing (`Mode::posts_nothing`); an input backend that receives either is a bug, and the fake asserts it. | `FF:clients/protocol/src/lib.rs:136`, `FF:clients/core/src/fakes.rs:123` | adopt |
| S3 | A command whose own `mode` differs from the session's is refused: `bad_command: mode M in a S session`. | `FF:clients/core/src/safety.rs:140-147` | adopt |
| S4 | **Guide never acts**, even bound and consented; the client refuses every acting line itself, whatever the brain sends: `bad_command: guide mode never acts`. | `FF:clients/core/src/safety.rs:151-153`, `FF:protocol/README.md:47` | adopt |
| S5 | Background acts only on a bound target app; unbound → `no_target_app`. | `FF:clients/core/src/safety.rs:154` | n/a 1A |
| S6 | Drive needs explicit drive consent; without it → `bad_command: drive needs consent`. | `FF:clients/core/src/safety.rs:156` | stricter (D2) |
| S7 | The headless runner refuses drive outright, and refuses background without `--private APP`. | `FF:clients/core/src/runner.rs:71-78` | adopt (Orbiter has no headless runner at all) |

## Stop, takeover, and agent input

| ID | Rule | Source | Orbiter |
| --- | --- | --- | --- |
| S8 | Every input event the agent posts carries `EVENT_TAG = 0x05C7D1FE`; the monitor ignores tagged events so the agent never interrupts itself. | `FF:clients/core/src/safety.rs:9`, `:97` | n/a 1A |
| S9 | **Esc twice within 1.0 s stops everything** (`KillAll`): NACK with scope `escape`, end Live, release every held key and button. A slower second Esc starts the count again. Once stopped, the reason latches until `reset`. | `FF:clients/core/src/safety.rs:19-49`, `:100-103`, `FF:protocol/README.md:58` | adopt — also in 1A: Esc twice ends dictation/voice capture |
| S10 | A single Esc while the agent is busy interrupts; while idle it is ignored. | `FF:clients/core/src/safety.rs:104-108` | adopt |
| S11 | While the agent is busy, a user key-down, mouse-down or scroll interrupts at once; **3 mouse moves within 0.25 s** interrupt; key-up and mouse-up never do. While idle, nothing but Esc counts. | `FF:clients/core/src/safety.rs:110-125` | n/a 1A |
| S12 | On any stop (Esc twice, takeover, a failed post, `release all`, exit) the input backend lets go of everything the agent holds; a held mouse button first returns to where it went down so the drop target does not fire. | `FF:clients/core/src/backend.rs:67-83` | n/a 1A |
| S13 | A stopped session answers every later command `ok: false` and captures nothing more. | `FF:clients/core/tests/session_fake.rs:337` | adopt |

## Confirmations

| ID | Rule | Source | Orbiter |
| --- | --- | --- | --- |
| S14 | `ConfirmPolicy` defaults to **Deny**. A client without UI denies every `confirm.request`. | `FF:clients/core/src/safety.rs:130-135`, `FF:protocol/README.md:61` | adopt |
| S15 | A confirmation **timeout is a denial**. | `FF:protocol/freefall-protocol.v1.json:448` (`ConfirmRequest.description`) | adopt |
| S16 | The client replies `approved = (policy == Approve) && !stopped` — a stopped session never approves. | `FF:clients/core/src/session.rs:429-438` | stricter (D2: no `Approve` policy exists) |
| S17 | `session.create.confirmations = false`: every gate `confirm` runs as `allow`, **except** quit/close shortcuts, which still ask. Deny rules still apply. | `FF:protocol/freefall-protocol.v1.json:133` (`SessionCreate.description`), `FF:clients/brain/gate/src/rules.rs:433-446` | **not inherited** (D3) |

## Consent before the first frame

| ID | Rule | Source | Orbiter |
| --- | --- | --- | --- |
| C1 | No frame of a real run is captured before the user says yes to the named recipients. | `FF:clients/core/src/consent.rs:1-7`, `:80-83` | adopt |
| C2 | Consent is kept **per recipient set**: a set accepted before (or a subset of it) goes ahead; a new name asks again and says which name is new. | `FF:clients/core/src/consent.rs:84-110` | stricter (D2: keyed by scope and mode too) |
| C3 | **Everything staying on this computer still needs the first yes.** With no hosted recipient the question names "the brain on this computer". | `FF:clients/core/src/consent.rs:94-96`, test `:267` | adopt |
| C4 | No answer (no terminal, end of input) is a refusal, and nothing is remembered. | `FF:clients/core/src/consent.rs:121-129`, `:176-190` | adopt |
| C5 | A corrupt or unreadable consent file is no yes: ask again, then replace it. | test `FF:clients/core/src/consent.rs:297` | adopt |
| C6 | What is shared and how to stop is printed **after** the yes, never before the question. | `FF:clients/core/src/consent.rs:52-57`, test `:314` | adopt |
| C7 | An empty answer (Enter) accepts; `y`/`yes` accept; anything else refuses. | `FF:clients/core/src/consent.rs:117-120` | **not inherited** (D3: no default-yes) |
| C8 | `--yes` on the command line accepts without asking, and the acceptance is stored for later runs. | `FF:clients/core/src/consent.rs:28`, `:99-100`, `FF:clients/core/src/runner.rs:58` | **not inherited** (D2) |
| C9 | `--fake` runs send the fixture frame, never the screen, and do not ask. | `FF:clients/core/src/consent.rs:9-10` | adopt for tests only; no user-reachable fake path |
| C10 | The consent directory is created `0700`. | `FF:clients/core/src/consent.rs:161-174` | adopt for whatever Orbiter stores (02) |

## Disclosure: who receives what

| ID | Rule | Source | Orbiter |
| --- | --- | --- | --- |
| X1 | At the start of every run, one line names each hosted service the brain sends screen, text or audio to, with the jobs that send to it, in the order planner, safety check, speech-to-text. | `FF:clients/core/src/disclosure.rs:149-205` | adopt |
| X2 | Offline specs send nothing and are not named: `local heuristic none fake off whisper-local parakeet canary whisper`. | `FF:clients/core/src/disclosure.rs:19-29` | adopt |
| X3 | A self-hosted server (Ollama, LM Studio, vLLM, Nemotron, OpenAI-compatible) is named only when its address is not loopback; `openai-compatible` with no known address is named as "the server set in the config". | `FF:clients/core/src/disclosure.rs:68-121` | adopt |
| X4 | A vendor the table does not know is **named by its own id**, never left out. | `FF:clients/core/src/disclosure.rs:123-125` | adopt |
| X5 | A routed model names both: "OpenRouter (Google model)". | `FF:clients/core/src/disclosure.rs:48-66`, `:126-129` | adopt |
| X6 | A job the brain did not report is named "an unknown service" — assumed to leave the computer. | `FF:clients/core/src/disclosure.rs:155-171` | adopt |
| X7 | A brain on another machine is itself a recipient: "the brain at HOST". | `FF:clients/core/src/disclosure.rs:134-137` | left (no brain); the rule survives as: any non-loopback endpoint is named |
| X8 | Disclosure recipients are exactly the consent recipients. | `FF:clients/core/src/disclosure.rs:186-191` | adopt |
| X9 | A brain may use a company because its key happens to be in the shell it was started from; the disclosure line is where the user finds out. | `FF:clients/core/src/disclosure.rs:3-5`, `:141-147` | **not inherited** (D5) |

## Privacy: what may be captured and read

| ID | Rule | Source | Orbiter |
| --- | --- | --- | --- |
| P1 | Two scopes: full screen (**the default**) or Private, bound to one app instance = pid + process start time. | `FF:clients/core/src/privacy.rs:3-7`, `:16-34`, `FF:protocol/README.md:52` | **not inherited** as default (D1) |
| P2 | Private fails closed: frames hold only the target's on-screen windows (outside them blacked out, crop padded 8 pt); no window → no frame, never a fallback to the full display. | `FF:clients/core/src/privacy.rs:108-146` | n/a 1A, then adopt |
| P3 | Frame guard: in Private mode the first frame from another process, or any frame after the target exited or its pid was reused, **latches** — capture stops for the rest of the session. An unknown owner trips it too. | `FF:clients/core/src/privacy.rs:153-191` | n/a 1A, then adopt |
| P4 | Accessibility reads only the bound target; element tables never hold another process's elements. | `FF:clients/core/src/privacy.rs:9-12`, `:276-279` | n/a 1A, then adopt |
| P5 | Secure (password) fields and **everything under them** are never read or listed. | `FF:clients/core/src/privacy.rs:205-206`, `:277`, `:240` | adopt — also for dictation: never insert into, or read, a secure field |
| P6 | Element table: enabled controls, then disabled, then text and images, in reading order; at most 150, `truncated` past that; nodes centred outside the frame dropped. | `FF:clients/core/src/privacy.rs:260-324` | n/a 1A |
| P7 | A dialog's title and text (bounded walk of 80 nodes, 200 chars, never under a secure field or into another process) become each inner element's `dialog`, so the gate reads "OK" under "Delete Report 12?" as a delete. | `FF:clients/core/src/privacy.rs:209-258` | n/a 1A |
| P8 | Another app's name never reaches the brain: `frontmost_app` is the target's name or null. | `FF:clients/core/src/privacy.rs:326-333`, `FF:protocol/freefall-protocol.v1.json:282` | adopt |
| P9 | With no bound target, an `ax.query` answers an empty table and reads no app. | `FF:clients/core/src/session.rs:440-443`, test `FF:clients/core/tests/session_fake.rs:190` | adopt |
| P10 | While a password field cannot be hidden, or Accessibility access is missing, the client holds every frame and says why (`frames_held`); nothing acts until it clears. | `FF:protocol/freefall-protocol.v1.json:282` (`ClientState.frames_held`) | n/a 1A, then adopt |

## Backend seams and fakes

The OS is reached only through four traits, so the rules above run and are tested on any machine.

```yaml
seams (FF:clients/core/src/backend.rs):
  Capture:        refresh(), displays(), display_bounds(display), windows(), grab(display, plan) -> Frame{jpeg,width,height,owner}
  Accessibility:  tree(target, region, frame) -> [AxNode]; act(target, element, Press|Focus|Insert(text)) -> observed.via
  Input:          name(), post(events, mode, target) -> observed.via, held(), release_all(), let_go()
  ProcessProbe:   start_time(pid) -> Option<u64>          # FF:clients/core/src/privacy.rs:149
  Backends:       { capture, ax, input, probe }, boxed    # :86-92
fakes (FF:clients/core/src/fakes.rs):
  FakeCapture:       1280x800 fixture JPEG, never the real screen; Private frames report the owner the test set
  FakeAccessibility: scripted tree; records reads (which target) and actions
  FakeInput:         records (mode, event); asserts it never sees dry-run/guide; fail_after cuts a post short and then releases, as a real backend must
  FakeProbe:         a pid -> start_time map the test edits (pid reuse = change the start time)
  backends(target):  all four wired, target alive with one window
```

| ID | Rule | Source | Orbiter |
| --- | --- | --- | --- |
| B1 | The session is OS-neutral; every OS call goes through the four seams. | `FF:clients/core/src/backend.rs:86-92` | adopt — Orbiter's `src-tauri` traits mirror these names so 1B primitives slot in |
| B2 | Fakes never touch the real screen, pointer or keyboard. | `FF:clients/core/src/fakes.rs:1-3` | adopt |
| B3 | A backend whose post fails part way releases what it holds before returning the error. | `FF:clients/core/src/backend.rs:70-73`, `FF:clients/core/src/fakes.rs:132-135` | n/a 1A |

Phase 1A captures nothing and posts no agent input, so at most the text-insertion path that
dictation needs touches these seams. They are written down now so that 1A code does not invent a
second shape for it.

## The gate: hard deny and always-confirm rules on typed text and keys

Reused as code (01). Verdicts are `allow | confirm | deny` with a reason
(`FF:clients/brain/gate/src/rules.rs:66-95`). Rules run in this order inside `rule_check`
(`:366-402`):

| ID | Rule | Source | Reason string |
| --- | --- | --- | --- |
| G1 | **Deny dangerous shell text** on every platform: `rm -rf`/`-fr`, `sudo`, `mkfs`, `dd if=`, the fork bomb, `curl`/`wget` piped or process-substituted into any shell or interpreter (by name, path, glob, `$SHELL`, `source /dev/stdin`, env/exec/nohup/xargs/… wrappers), `eval`/`source`/`.` of a substituted fetch, `diskutil erase`, `csrutil disable`. | `FF:clients/brain/gate/src/pypatterns.rs:4`, `FF:clients/brain/gate/src/deny.rs:434` | `dangerous shell text` |
| G2 | The deny check reads the text **normalized** the way a shell would (quotes, backslashes, `${IFS}`, ANSI-C `$'\x73'` escapes, heredocs, backticks, arithmetic) and also the text joined across backslash-newline continuations (`su\` Return `do ls` = `sudo ls`). | `FF:clients/brain/gate/src/deny.rs:1211`, `FF:clients/brain/gate/src/agent.rs:78`, `FF:clients/brain/gate/src/rules.rs:330-344` | `dangerous shell text` |
| G3 | On a **Windows** client also deny Windows shell commands (`del`, `rd`, `format`, `diskpart`, `bcdedit`, `vssadmin`, `Remove-Item`, `Stop-Computer`, `iex`, encoded PowerShell, `Start-Process`/`start` launches, `%comspec%`…), read on the raw text because backslashes are paths there, with invisible marks stripped. | `FF:clients/brain/gate/src/pypatterns.rs:7`, `:74`, `:103`, `FF:clients/brain/gate/src/deny.rs:475` | `dangerous shell text` |
| G4 | **Any engine error or the backtrack limit denies** (fail closed). | `FF:clients/brain/gate/src/deny.rs:9-11`, `:35`, `FF:clients/brain/gate/src/rules.rs:331-334` | `dangerous shell text` |
| G5 | Typed text that starts another Freefall agent with its checks off (`--yes-live`, `--no-confirm`, prefixes, `--confirmations off`, `--confirm yes`) at a shell command position is denied; one that starts an acting agent otherwise asks. | `FF:clients/brain/gate/src/agent.rs:6-11`, `FF:clients/brain/gate/src/rules.rs:345-363` | `starts another Freefall agent with its checks off` / `starts another Freefall agent` |
| G6 | Windows: changing Microsoft Defender (`Set-MpPreference`, `sc stop WinDefend`, registry) asks. | `FF:clients/brain/gate/src/pypatterns.rs:27`, `FF:clients/brain/gate/src/rules.rs:353-355` | `changes Microsoft Defender's protection` |
| G7 | A `$'…'` escape that spells a letter or digit asks, whatever the quoting. | `FF:clients/brain/gate/src/deny.rs:1131`, `:1203` | `types text spelled in escape codes` |
| G8 | Text containing a line break (LF, CR, U+0003, VT, FF, FS/GS/RS, NEL, U+2028/9) asks: typing it presses Return in whatever has focus. | `FF:clients/brain/gate/src/rules.rs:176-186`, `:372-375` | `multiline text presses Return` |
| G9 | Under a held Cmd/Control/Option every typed character is a chord and is checked as one. | `FF:clients/brain/gate/src/rules.rs:377-388` | (the combo's reason) |
| G10 | Delete combos ask: `cmd+delete`, `cmd+shift+delete`, `cmd+option+delete`; on Windows/Linux also `shift+forwarddelete`. | `FF:clients/brain/gate/src/rules.rs:98-104` | `deletes: <combo>` |
| G11 | **Quit/close combos always ask**, at any risk score and with confirmations off: `cmd+q`, `cmd+w`; Windows/Linux `alt+f4`, `ctrl+f4`, `ctrl+w`, `ctrl+q`. A chord containing one asks. | `FF:clients/brain/gate/src/rules.rs:105-117`, `:398-431` | `quits or closes: <combo>` |
| G12 | Send combos ask: `cmd+return`, `cmd+shift+d`; Windows/Linux `ctrl+return`, `alt+s`. | `FF:clients/brain/gate/src/rules.rs:118-121` | `sends: <combo>` |
| G13 | Windows only: `win+r` (Run box) and `win+l` (lock) ask. | `FF:clients/brain/gate/src/rules.rs:122-125` | `opens Run or locks the PC: <combo>` |
| G14 | Which lines get a risk check: click, double, drag, type, press, el_press, el_type, open; a mouse hold/release; `release all` while the mouse is held; Return/Space (focus keys); a non-modifier, non-navigation key hold. A press of only navigation keys, or of a listed safe combo (copy, find, new tab, zoom, tab-switch…), does not. Risk mode `off` skips risk checks; **deny rules stay**. | `FF:clients/brain/gate/src/rules.rs:126-175`, `:448-477`, `:243` | — |

The risk score itself (a model, "the decider") is **not** in the crate at 67d3757
(`FF:clients/brain/gate/src/rules.rs:9-10`) and Orbiter does not add one: with zero model calls by
default, every line G14 marks for a risk check is a **confirm** unless a later, opt-in decider is
configured (open decision below).

The planner that feeds lines to the gate is #235 (W7-1.12b). Orbiter's use in 1A: dictated or
voice-routed text that would be typed into another app passes `Rules::text_rules` first.

## Freefall defaults not inherited

Freefall's defaults are reasonable for a tool whose user started a brain on purpose. Orbiter is a
companion that is already running; it holds itself to a stricter line. Each row says what it rules
out, so nobody helpfully puts it back.

| # | Freefall default | Source | Orbiter | Rules out |
| --- | --- | --- | --- | --- |
| D1 | **Full-display capture by default**; Private is opt-in. | `FF:clients/core/src/privacy.rs:3`, `FF:clients/core/src/session.rs:5`, `:46`, `FF:protocol/README.md:52` | Phase 1A captures nothing and shows **zero** screen-capture permission prompts (locked decision 3). In 1B the full display is **never** the default; the default scope is the bound app (P2/P3 fail-closed). | A 1A feature that "only needs one screenshot"; a `capture: screen` default; asking for the OS screen-recording permission at install or first run. |
| D2 | **Headless consent overrides**: `--yes` accepts recipients without a question and persists it (C8); `ConfirmPolicy::Approve` approves every confirmation (S16); `--fake` skips consent (C9). | `FF:clients/core/src/runner.rs:58`, `FF:clients/core/src/consent.rs:99`, `FF:clients/core/src/safety.rs:134`, `FF:clients/core/src/runner.rs:490` | **No bypass exists.** Consent and confirmations are granted only by the user in the Orbiter window. No CLI flag, env var, config key, MCP tool or companion-service endpoint can grant, pre-grant or auto-approve either. Consent is keyed by recipients **and** scope **and** highest mode (02), so widening any of them asks again. Drive consent (S6) is a per-session window action, never stored. | A `--yes` for Orbiter; an "always allow" setting; the extension or the local MCP approving a confirm; a test-only fake path reachable in a release build. |
| D3 | **Less restrictive confirmation**: `confirmations: false` turns every confirm into allow except quit/close (S17); an empty Enter accepts consent (C7). | `FF:clients/brain/gate/src/rules.rs:433-446`, `FF:clients/core/src/consent.rs:117-120` | Confirmations cannot be turned off. `without_confirmations` is never called. Consent and confirmations need an explicit affirmative action; there is no default-yes, and focus landing on "Allow" is not an answer. | A "don't ask me again" for confirm-class lines; reusing `confirmations` from `session.create`; Return-to-accept. |
| D4 | **A separate brain process is a mandatory runtime component** (planner, gate, keys; WebSocket on 8765; owner-token handshake). | `FF:protocol/freefall-protocol.v1.json:7`, `FF:clients/core/src/session.rs:261-275` | No brain process. The gate runs in-process (01); no listener but the existing service. | Shipping or spawning the Python brain; a sidecar; opening 8765 "just on loopback". |
| D5 | **Hosted models by ambient key**: the brain uses whatever vendor key is in its shell, and disclosure is how the user learns of it (X9). | `FF:clients/core/src/disclosure.rs:3-5` | Zero model calls by default. Opt-in only, through the user's signed-in CLI, a local model, or the user's own key **from the OS keychain** — never from the environment. Never a silent fallback from subscription to API key (locked decision 1). Disclosure (X1-X8) still runs for whatever was opted into. | Reading `*_API_KEY` from the environment; falling back to a key when the CLI is signed out. |

Orbiter principle 1 (`.knowledge/orbit.principles.md`, "never calls a model API") predates locked
decision 1. This extract does not edit the principles; reconciling them belongs to the issue that
first adds an opt-in model path.

## Carried-over upstream safety tests

Run at 67d3757 on Linux (rustc/cargo 1.97.0), debug unless noted:

```text
cargo test --locked -p freefall-client-core -p freefall-gate -p freefall-lines -p freefall-protocol
freefall-client-core  lib 61 passed · brain_e2e 10 · session_fake 25 · spec 4
freefall-gate         lib 35 passed · backtracking 1 passed, 1 ignored (timing, release-only) · parity 13
freefall-lines        lib 10 · act_parity 7 · parity 6
freefall-protocol     lib 3 · spec 5
all: ok, exit 0

cargo test --locked --release -p freefall-gate --test backtracking -- --include-ignored
backtracking 2 passed (incl. every_deny_pattern_stays_linear_on_adversarial_repeats), exit 0
```

Pass/fail is recorded; timings are not, because they belong to a machine.

**How they carry over.** The gate tests come **as code** with the vendored crates (#235): their
unit tests, `tests/backtracking.rs` with `fixtures/backtracking.json`, and `decoys.json`, under the
NOTICE in 00. The core tests come **as cases**: Orbiter writes its own `src-tauri` implementation of
S/C/X/P/B, so the cases below are the acceptance tests it must pass, with the same inputs and the
same expected outputs. A case that Orbiter's stricter policy changes says so.

### As code, with the vendored crates

| Test | Source | Proves |
| --- | --- | --- |
| `denies_what_the_python_docstring_names` | `FF:clients/brain/gate/src/deny.rs:1275` | G1-G3 core set; prose like `please format the report` and `curl x \| shasum` pass |
| 19 further `deny.rs` unit tests (Windows variants, interpreter spellings, ANSI-C reading, NUL cut, round-three spellings…) | `FF:clients/brain/gate/src/deny.rs:1316-2082` | G1-G4, G7 |
| `a_decoy_quote_before_case_esac_or_dollar_paren_paren_hides_no_command` (93 rows) | `FF:clients/brain/gate/src/deny.rs:2003`, `tests/fixtures/decoys.json` | G2 |
| `combos_on_each_platform`, `quit_and_close_keys_always_ask`, `closes_reads_held_keys_and_typed_chords` | `FF:clients/brain/gate/src/rules.rs:506`, `:531`, `:565` | G9-G13 |
| `confirmations_off_still_asks_before_closing` | `FF:clients/brain/gate/src/rules.rs:614` | the crate's behaviour of S17 — kept as a crate test, never called by Orbiter (D3) |
| `held_keys_make_chords_and_note_ran_tracks_them`, `reported_held_names_are_gate_names` | `FF:clients/brain/gate/src/rules.rs:659`, `:640` | G9 |
| `text_rules_join_continuations_and_gate_agent_commands` | `FF:clients/brain/gate/src/rules.rs:691` | G2, G5 |
| `changes_to_microsoft_defender_ask_on_windows_only`, `ansi_c_strings_in_substitutions_never_run_unseen` | `FF:clients/brain/gate/src/rules.rs:732`, `:798` | G6, G7 |
| 5 `agent.rs` tests (incl. `stays_fast_at_the_type_cap`) | `FF:clients/brain/gate/src/agent.rs:232-313` | G5 |
| `no_adversarial_repeat_reaches_the_backtrack_limit` | `FF:clients/brain/gate/tests/backtracking.rs:140` | G4 is never reached by the known adversarial inputs at the 2,000-char cap |
| `every_deny_pattern_stays_linear_on_adversarial_repeats` (release only) | `FF:clients/brain/gate/tests/backtracking.rs:76` | no super-linear search |
| `tests/parity.rs` (13) | `FF:clients/brain/gate/tests/parity.rs` | Rust = Python on every recorded case; needs the 11 MB fixture (01 open decision) |

### As cases, for Orbiter's own implementation

| Case | Upstream test | Expected |
| --- | --- | --- |
| Esc at 0.0 (idle), Esc at 1.5 (idle), Esc at 2.2 (busy) | `escape_twice_within_a_second_kills`, `FF:clients/core/src/safety.rs:174` | Ignore, Ignore, **KillAll**; stopped |
| Tagged mouse-down while busy; untagged mouse-down while busy; key-down while idle; moves at 1.0/1.1/1.2 while busy | `agent_input_is_ignored_and_user_input_interrupts`, `:183` | Ignore, Interrupt, Ignore, Ignore/Ignore/Interrupt |
| Mode gate table | `modes_gate_commands`, `:214` | dry-run/dry-run ok; dry-run/drive err; background unbound `no_target_app`; drive without consent err; drive with consent ok; guide err even bound+consented; `ConfirmPolicy::default() == Deny` |
| `confirm.request` to a default session | `confirmations_are_denied_and_queries_never_read_other_apps`, `FF:clients/core/tests/session_fake.rs:190` | `confirm.reply {approved: false}`; `ax.query` with no target → `{app: null, elements: []}`, no read |
| Full-screen dry-run batch: click, type, say, stale frame, drive-mode line, element line | `full_screen_dry_run_plans_and_posts_nothing`, `:156` | planned not posted; `noop`; `no_frame_mapping`; `bad_command: mode drive…`; `no_target_app`; nothing posted, nothing read. **Orbiter 1A:** no frame exists, so every frame-bound line is `no_frame_mapping` |
| Guide session receives click/press/type/element/focus/scroll/say | `guide_mode_refuses_every_acting_command_and_posts_nothing`, `:364` | first six `bad_command: guide mode never acts`; say → `noop`; nothing posted or acted |
| Esc twice in background | `escape_twice_nacks_and_stops_every_later_command`, `:337` | nack `{scope: escape, cmd_ids: [], released: []}`; later command `ok: false`; no capture |
| Escape mid-batch / takeover mid-batch / stop mid-drag / failed post | `:622`, `:649`, `:688`, `:719`, `:788` | release what is held; drag released where it went down; rest of batch never runs |
| Pid reused under Private | `private_capture_stops_for_good_when_the_pid_is_reused`, `:323` | capture false, stays false after the pid comes back, nothing sent |
| `client.state` with another app frontmost | `client_state_never_names_another_app`, `:830` | `frontmost_app: null` |
| Consent: accept once per set, new company asks again naming it, subset covered, dir 0700 | `enter_accepts_once_per_recipient_set_and_a_new_company_asks_again`, `FF:clients/core/src/consent.rs:222` | as upstream, **except** the accepting answer is an explicit window action, not Enter (D3) |
| Consent: no answer / `n` | `no_answer_or_a_no_sends_nothing_and_remembers_nothing`, `:254` | refused, nothing stored |
| Consent: everything local still asks once | `everything_local_still_needs_the_first_yes`, `:267` | asks, names local; second run silent |
| Consent: `--yes` | `yes_on_the_command_line_accepts_without_asking_and_is_kept`, `:282` | **inverted**: Orbiter has no such input; the test asserts no non-window path can grant (D2) |
| Consent: corrupt file | `a_corrupt_consent_file_asks_again_and_is_replaced`, `:297` | asks; replaced after yes |
| Consent: sharing line order | `the_sharing_line_comes_after_the_yes_only`, `:314` | nothing before the yes; the line after |
| Disclosure: 7 tests | `FF:clients/core/src/disclosure.rs:227-329` | strings exactly as upstream (04 quotes them); `brain_recipient` case becomes "any non-loopback endpoint is named" |
| Privacy: 7 tests | `FF:clients/core/src/privacy.rs:364-546` | as upstream; `full_screen_is_the_default_scope…` becomes **full screen is never the default** (D1) |

## open_decisions

- **Send combos and principle 5.** Freefall asks on send shortcuts (G12). Orbiter's principle 5 says
  it does not submit on the user's behalf in provider pages. Whether a send combo aimed at a provider
  page is upgraded from confirm to deny is for #235 to decide with the planner; this extract records
  the tension and does not resolve it.
- **Decider.** Whether an opt-in risk model ever downgrades a G14 confirm to allow. Until decided:
  no decider, every G14 line confirms.
- **Consent expiry and revocation** — 02.
