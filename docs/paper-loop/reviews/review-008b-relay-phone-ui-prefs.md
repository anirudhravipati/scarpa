# Review 008b — Relay, phone interface, UI Preferences

Reviewer: independent (did not write this code). Code range is `e27cbc0` (the three prior commits
are contract-only). Only this review file was written. Worktree clean at `e27cbc0`.

**Verdict: CHANGES REQUESTED.** No P0 found. The normal paths are unusually well covered, the
headless E2E is a real WebSocket run, and the DOM avoids HTML injection. Three correctness/privacy
defects and one binding process gap block a clean pass; the preferences slice is close, with
honesty and concurrency follow-ups.

## Run vs inspected

**Run** in a detached temp worktree at `e27cbc0` (removed afterwards):

- `loop/relay`: `cargo test --offline` → **99 passed, 0 failed** across cli 4, files 6, http 11,
  interface 19, invariant 6, protocol 15, ring 8, tls 5, token 11, ws 14.
- `loop/ui`: `cargo test --offline --manifest-path loop\ui\Cargo.toml` with `SCARPA_LOOP_EXE`
  pointing at the worktree's `build/scarpa-loop.exe` → **82 passed, 0 failed** (27 unused-code
  warnings in other modules; none in `prefs.rs`).
- `loop/relay/scripts/phone_e2e.mjs` against the freshly built debug binary, real headless
  Chrome/CDP at 390×844 with fake media devices → **26/26 checks passed**. This exercises the live
  `/ws/phone` path, state, proposal accept intent, SCV1 forwarding, camera tab and PTT audio.
- Inspected all `loop/relay/src/*`, `tests/*`, `assets/index.html` (CSS + JS), scripts, README and
  build reports; all `loop/ui/src/prefs.rs`; preference code/render/tests and `main.rs` deltas in
  `shell.rs`; mock speech CLI; key screenshots (phone talk/review, Preferences speech/progress).
- Did **not** run the desktop window smoke, the real `scarpa-speech.exe`, real-phone/WiFi checks,
  or a browser XSS/penetration run. E2E does not cover TLS, backpressure, stop/disconnect, camera
  start or malicious state content.

## Verified green

- **Pairing/auth core:** 128-bit CSPRNG token, rejection-sampled 6-digit code, constant-time
  compare, TTL, revocation closing sockets, rotation invalidating old joins, 5-wrong/60 s lockout;
  loopback/token control auth; remote status hides token/code/URLs.
- **TLS:** ephemeral ECDSA P-256 identity, SHA-256 fingerprint = cert DER, key absent from
  `Debug`/logs, loopback-only status client; HTTPS + WSS + unauthorized WSS tested.
- **Wire protocol and bounds:** strict SCF1/SCA1/SCV1 header sizes and exact lengths; caps checked
  before allocation; malformed/declared-oversized frames refused typed with socket survival;
  transport-oversize closes only that socket; role isolation (interface refuses SCF1, accepts
  SCA1); RGB/PCM length rules; seeded LCG mutation test for binary decoders.
- **Snapshot path confinement:** relay-generated names, canonical `--out`, refusals for traversal,
  separators/colon/control chars, reserved names, trailing dot/space, existing symlink and
  directory; no audio writes; exact file-list assertions without `--out`.
- **Bridge state/events/proposals:** state schema + field bounds + 256 KiB cap; monotonic seq,
  identical duplicate idempotent, stale/equal-different 409; latest state delivered to late
  joiners; 256-entry event ring with non-consuming `after`/`limit`; intent validation with socket
  survival; first action wins, 512-entry FIFO, duplicate `already_decided`, desktop-decided
  refusal; TTS SCV1 caps, PCM/Opus validation, no persistence/live-only.
- **Phone page:** one self-contained asset, no external resources/storage/eval; state text reaches
  DOM via `textContent`/DOM nodes only (no `innerHTML`); token/device URL-encoded; demo isolated
  and labelled; explicit permission requests on Start/PTT; permissions/HTTP(S) errors explained;
  theme tokens, safe-area insets, most 44 px targets, reduced-motion transform removal, disabled
  controls, focus-visible, semantic tabs/aria; Opus and View honestly unsupported; E2E is not
  faked.
- **UI Preferences:** `scarpa.settings/1` schema/path override/atomic save, missing + corrupt/
  invalid fallback rows in Inbox, no secrets; saved theme applied on first frame and `--theme`
  override kept out of settings; honest missing-speech state with no fake rows; contract and real
  CLI catalog/status/info shapes parsed; selected-missing warning without silent fallback;
  one-download-at-a-time, token-keyed job completion, cancel marker + grace + kill/reap, no
  auto-activation; read-only voice status and explicit "not wired" text; storage disk usage/open
  folder/copy path; Confirm/discard P1 guards still block Preferences actions and shortcuts.
- **Skills evidence:** reports state `impeccable`/`mobile-native`/`gestures`/`animate` for the
  phone page and `impeccable`/`emil-design-eng` for Preferences, with disclosed deviations (no
  `.impeccable` artifacts/fresh finish review). Not independently verifiable, but plausible.

## Findings

### P1-1 — TTS stop/interrupt can be silently dropped and the phone keeps playing

Evidence: per-phone outbound queue is 64 messages (`loop/relay/src/interface.rs:40`).
`broadcast_control` uses `try_send` and silently ignores a full queue (`interface.rs:792-801`);
TTS frames use that same queue and fill it (`interface.rs:1027-1033`); `interface_tts_stop` is
only that broadcast (`interface.rs:1052-1060`), used by `DELETE /api/interface/say`
(`server.rs:745-748`) and `interrupt` (`server.rs:1180-1183`). On the page, `applyState` stops
audio only on a `prev.tts.speaking === true` → false transition (`assets/index.html:1173-1185`),
while every incoming SCV1 is accepted regardless of a stop (`index.html:1519-1543`) and there is no
stop epoch.

Failure: queue TTS on a slow/backgrounded phone until the 64-slot channel fills, then press
Interrupt / DELETE / publish `tts.speaking=false`. The stop message is dropped; queued TTS frames
keep arriving and play. Once `tts_active` is cleared, a later false state sends no stop either,
and the page's false→false transition will not stop it. Tests cover stops only on an empty queue
(`tests/interface_tests.rs:1307-1420`).

Fix: make stop a reliable, ordered signal (e.g. a `watch` stop-generation merged into the
interface task, or clear that device's queued TTS entries when stopping); have the page ignore
SCV1 unless its state/epoch permits playback, and reset that gate on `tts_stop`/state false. Add a
test that fills the outbound queue, stops via DELETE and interrupt, and asserts no TTS arrives
after the stop.

### P1-2 — `--out` snapshots are non-atomic and accepted frames can follow a failed save

Evidence: ingest writes directly to the final `frame-<seq>.<ext>` with `tokio::fs::write`
(`loop/relay/src/server.rs:1370`). A write failure leaves a possibly truncated final-named file
(no temp sibling, cleanup or rename; `server.rs:1377-1393`). The frame is then still pushed to
the ring, recorded as accepted, and acked `accepted: true` (`server.rs:1407-1439`), with no
saved/not-saved field in the ack. This contradicts the repo's "atomic only; no partial artifact
on failure" disk-write rule and makes `--out` snapshots unsafe for downstream test/sensor input.
The same-directory symlink TOCTOU is disclosed and is separate.

Fix: write to a unique temp sibling, `sync_all`, then atomically replace; remove the temp on
failure. On snapshot failure, either reject the frame (or ack accepted with `saved:false`) and
never leave a final-named partial. Add a failing-write test asserting no `frame-*.jpg` remains and
the ack makes no false save claim.

### P1-3 — Phone microphone/camera capture continues after disconnect or page hide

Evidence: interface socket `onclose` only marks refused/reconnecting and schedules a reconnect
(`index.html:1022-1035`); it never calls `stopVoice()`/`stopVoiceAudio()`. The visibility handler
only reconnects and pings (`index.html:2528-2537`), and there is no `pagehide` handler. Voice
tracks/MediaRecorder/WebAudio nodes are only torn down by explicit `stopVoice`; camera tracks are
only stopped by `camStopInternal` (camera socket close or Stop). Thus a WiFi drop or tab
backgrounding leaves the mic live (and camera capture live in the background) with no local stop
path; after LAN loss `sendVoiceChunk` returns early, so the red "Listening" banner can stay on
while nothing is transmitted. The build report's earlier "stops on page hide" claim does not hold
for this page.

Fix: stop local voice capture on interface socket close/fatal and when the page becomes hidden or
`pagehide` fires; stop camera tracks/recorders on hide/pagehide too (or clearly pause only when
policy permits). Keep a visible local-capture indicator in all cases. Add E2E checks for
disconnect-while-listening and visibility-hidden cleanup.

### P1-4 — Binding test-ownership/property-test process was not followed

`docs/paper-loop/team-process.md:26-44` requires committed feature tests to be authored by an
independent test pod (never the implementer) and seeded property tests for every slice. This
commit adds the relay bridge, phone page and Preferences together with their tests in the same
diff; `loop/ui/src/prefs.rs:1009-1364` embeds tests in product code, and the new relay tests are
in the same commit. No new seeded randomized property suite exists for relay state/queue/
idempotency or settings parsing (the protocol LCG fuzz and fixed cases are not slice property
tests). An existing UI test (`pending_confirm_blocks_ui_actions_shortcuts_and_stray_commands`)
was also edited in the product diff (`shell.rs:9890-10000`; fields/actions added, not loosened,
but still an existing-check change). Reports name no independent test author. Fix: move test
authorship to the test seat and add seeded property loops (state seq rules, event ring/after,
proposal first-wins/bounds, settings round-trip/parse, TTS stop/backpressure); isolate/justify
any existing-check edit under the oracle rule.

### P2-1 — `proposal_update` can reorder against newer state

`publish_interface_state` sends state through a coalescing `watch` (`interface.rs:873-875`) and
`proposal_update` through the per-phone mpsc after the lock (`:877-886`); the task
`select!`s both (`server.rs:1054-1072`), so order is not guaranteed. The page mutates
`S.state.proposals` in `applyProposalUpdate` without checking `msg.seq` (`index.html:1190-1201`).
A late seq-N update can overwrite a newer seq-M state. Fix: ignore updates with `seq <
stateSeq`, or only apply when `msg.seq === S.stateSeq` (or send updates on the same ordered
stream); test both delivery orders.

### P2-2 — UI shows a green "Active model" even when the selected model is missing

`render_preferences` derives "Active model" from `prefs::active_model(models)` and colours it
success whenever any CLI-active model exists (`shell.rs:7845-7865`); `active_model` returns an
active model even if it is not installed (`prefs.rs:991-993`). With `settings.speech.model_id`
pointing at a missing/uninstalled model while another model is CLI-active, the panel shows green
"Active model: X" and a warning that the selected model is unavailable. Contract says active =
installed + selected and no silent fallback. Fix: derive the active/selected display from
`settings.model_id` + installed state first, show a neutral/warning "selected model unavailable"
state when `selected_model_problem` is `Some`, and test that scenario.

### P2-3 — Cancellation can block the UI thread on the child mutex; download controls vanish on refresh error

`pref_cancel` removes the job, then runs `scarpa-speech models cancel` and
`wait_or_kill_download_child` synchronously on the UI thread (`shell.rs:4381-4417`, blocking up
to 600 ms plus a subprocess). The reader thread holds the child mutex across a blocking
`ch.wait()` (`prefs.rs:895-904`); if stdout closes before the child exits, the mutex is held and
cancel's `try_wait`/kill path blocks indefinitely. Also a failed Refresh replaces `SpeechState`
with `Error`, hiding the only Cancel control while the job keeps running (`shell.rs:7805-7843`).
Fix: never hold the child mutex across blocking `wait`; make cancel/kill asynchronous or use
`try_wait` polling, and render active jobs independent of catalog load success.

### P2-4 — QR does not carry the certificate fingerprint (contract drift)

The QR encodes only the pairing URL (`main.rs:398-403`); the fingerprint is printed in the log
only (`main.rs:371-375`). `relay.md:31` says the fingerprint is shown in QR/log, and the page
only tells users to compare it with the desktop log. Add the fingerprint to the QR payload or
display beside it (or amend the contract via review). Include a test that the QR/join path exposes
the fingerprint.

### P2-5 — `--no-tls` is allowed on LAN bindings with only a warning

`--no-tls` can combine with `--bind 0.0.0.0` or a LAN IP (`main.rs:172`, `:377-378`); the contract
calls it localhost tests/dev only (`relay.md:60-61`). Warning text is honest, but plaintext
token/audio on WiFi is one typo away. Refuse `no_tls` with a non-loopback bind unless an explicit
override flag is given (or tighten the contract); test loopback allowed / LAN refused.

### P2-6 — Unauthenticated pairing code can be locked out globally; code is reusable

`POST /api/pair` (and `?code=`) has no per-source throttling (`server.rs:293-313`); five wrong
guesses lock the single code globally for 60 s (`token.rs:260-281`), so any LAN client can keep
the code locked indefinitely (token URL still works). The code is also unlimited-use within its
TTL, while `relay.md:75` mentions single-use semantics. Add per-source attempt buckets/backoff
(or don't re-lock on every cycle) and decide/document whether successful exchange consumes the
code.

### P2-7 — TTS aggregate memory budget and small client hardening

A 64-slot channel of up to 1 MiB SCV1 frames has an upper bound of ~64 MiB queued TTS per phone
(~512 MiB with 8 slow phones holding different epochs; worse at `--max-devices 64`), far above
the documented 2 MiB request cap
(`interface.rs:40,976-1048`); the page can queue 64 decoded Float32 chunks (`index.html:1546-1552`).
Add a per-device TTS byte budget and drop/reset oldest speech rather than only per-request caps.
Also: the edit-context cancel button is 40 px tall (`index.html:323`, below the 44 px requirement),
and `S.proposalAck` is a plain object keyed by server-provided proposal ids
(`index.html:926,1913,1944-1949`); an id like `constructor`/`__proto__` makes cards permanently
disabled/corrupts the map. Use a `Map`/`Object.create(null)` and reject control characters in
state proposal ids as intent ids already do.

## Residual risks and missing tests

- Real phone/browser, TLS trust UI, camera capture/encoding, MediaRecorder fallback, background
  behavior and WiFi throughput are unverified (honestly disclosed). Real `scarpa-speech.exe` was
  not run here; mock tests do not prove Windows child-kill semantics or real progress cadence.
- No test for TTS full-queue stop, stale `proposal_update` ordering, page disconnect/hide cleanup,
  snapshot write failure/atomicity, malicious state/URL/prototype-key content, QR fingerprint,
  `--no-tls` bind policy, or cancel-vs-quick-completion/new-job race. No seeded property tests.
- Pre-existing risks still stand: loopback control API is fully trusted; pairing code lockout DoS;
  unbounded TLS-handshake/HTTP tasks (slowloris-ish resource use); device-revoke/registration race;
  open WS survives token expiry; loopback status client trusts any cert (loopback only); snapshot
  symlink TOCTOU; unbounded `--out` disk growth; TTS Opus is forwarded but undecoded.
- UI: `refresh_speech` and `cancel_model` run synchronous subprocesses on the UI thread (no
  timeout); settings parsing ignores unknown keys and does not cap file/note size; remove-active
  auto-reverts to a CLI-reported active model (announced, but is a fallback choice); voice/pipeline
  preferences are persisted only, not consumed yet (stated in UI).
