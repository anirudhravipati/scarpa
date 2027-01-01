# Review 009b — Review 008b fixes + independent pod results

Reviewer: independent re-reviewer (did not write this code). Scope: `aec8549..83ed6fa` in
`loop/relay`, `loop/ui`, the speech contract tests, and the relay/UI build reports. Only this
review file was written; worktree clean at `83ed6fa`.

**Verdict: PASS.** All Review 008b P1/P2 defects are fixed and covered by real tests (including
backpressure, teardown and E2E). The independent relay (23 tests) and speech CLI (7 tests) pods
add meaningful, passing coverage. Remaining items are P2 follow-ups (stale docs, a stale Inbox
warning after removing the selected model, and a narrow queued-byte accounting race), not
blockers.

## Run vs inspected

**Run** in a detached temp worktree at `83ed6fa` (removed afterwards):

- `loop/relay`: `cargo test --offline` → **140 passed, 0 failed** (cli 5, files 10, http 12,
  **independent_tests 23**, interface 25, invariant 6, property 4, protocol 15, ring 8, tls 5,
  token 12, ws 15).
- `loop/relay/scripts/phone_e2e.mjs` against the worktree debug binary (real headless Chrome,
  fake media, 390×844) → **53/53 checks passed**.
- `loop/ui`: `cargo test --offline --manifest-path loop\ui\Cargo.toml` with `SCARPA_LOOP_EXE`
  pointing at the worktree's `build/scarpa-loop.exe` → **90 passed, 0 failed** (29 unused-code
  warnings in unrelated modules).
- `loop/speech`: `cargo test --offline --no-fail-fast` → **189 passed, 0 failed** when re-run
  without the gpui suite competing for CPU; `independent_models_tests` 7/7,
  `independent_property_tests` 11/11, `independent_tests` 14/14. (A concurrent run with the UI
  suite had two timing-sensitive `download_tests` cancel tests fail; the full `download_tests`
  target then passed 29/29 alone.)
- `python scripts/oracle-guard.py --base aec8549 --head HEAD` → **CLEAN** (0 oracle files).
- Inspected all diffs for the scoped paths, relay page HTML/JS, UI `prefs.rs`/`shell.rs` changes
  and tests, independent test files, and the three build reports. Did **not** run the desktop
  window smoke, real phones/WiFi/TLS trust, real `scarpa-speech.exe`, or camera hardware.

## Per-item verification

- **TTS stop/interrupt under backpressure — fixed.** Control/proposal updates and TTS stop use
  coalescing watches (`loop/relay/src/interface.rs:760,768`), `interface_tts_stop` writes the
  stop watch and clears active state (`interface.rs:1162-1186`), and interface tasks use a
  `biased` select with stop before audio (`loop/relay/src/server.rs:1050-1160`), dropping queued
  frames with `epoch <= stopped_epoch` (`server.rs:1140`) and tagging frames with an epoch /
  `tts_begin` (`interface.rs:1073-1101`, `server.rs:1144-1160`). Page gate starts closed,
  opens only on `tts_begin`, closes on `tts_stop`, state `tts.speaking:false` (false→false too),
  interrupt/cancel, disconnect and page exit, and discards SCV1 while closed
  (`loop/relay/assets/index.html:1537-1570,1606,1229,1522-1529,1064`). `cancel_run` also stops
  TTS (`server.rs:1274-1277`). Covered by independent full-queue, real-socket-backpressure,
  interrupt/cancel/state tests and E2E gate checks.
- **Atomic `--out` snapshots + acks — fixed.** `write_snapshot_atomic`/`atomic_write_in_dir`
  write a unique hidden temp sibling with `create_new`, flush + `sync_all`, then atomically
  replace (`MoveFileExW(REPLACE_EXISTING|WRITE_THROUGH)` on Windows), removing the temp on any
  failure (`loop/relay/src/files.rs:120-217`). On persist failure the frame is rejected before
  ring push/accept and ack is `accepted:false,saved:false` with a typed error
  (`loop/relay/src/server.rs:1460-1525`); accepted `--out` frames ack `saved:true`
  (`server.rs:1544`); no `saved` without `--out` (`protocol.rs:592-598`). Failure consumes an
  ingest seq (documented); no partial `frame-*` remains. Covered by files/ws/independent tests.
- **Phone capture teardown — fixed.** `haltLocalCapture` tears down voice and camera tracks,
  recorders, WebAudio nodes, timers and camera WS (`index.html:1865-1880,1849-1860,2450-2471`);
  invoked on interface close/error/fatal (`:1063,1076,1191`), camera close/error
  (`:2430,2442`), visibility hidden (`:2683-2687`), `pagehide`/`beforeunload`
  (`:2671-2679,2698-2699`); `pageshow` reconnects (`:2700-2707`); Start paths pre-clean leftovers
  and pending `getUserMedia` resolutions honour cancellation (`:1800-1826,2492-2519`). E2E
  verifies hidden/pagehide cleanup, voice_stop, pageshow reconnect with zero leaked tracks and
  revoke while listening.
- **`proposal_update` ordering / prototype keys — fixed.** State snapshot + derived updates
  travel together in one watch value (`interface.rs:760`, `server.rs:1095-1120`); page applies
  updates only when `seq === stateSeq` and accepts only known states (`index.html:1234-1254`);
  `proposalAck` is a `Map` (`:936`, `:2041,2072`); proposal ids with control characters are
  refused (`interface.rs:319-323`). Unit, independent and E2E checks pass (including
  `__proto__`/`constructor`).
- **QR/cert fingerprint — fixed.** `qr_payload_url` appends `&fp=<64 lowercase hex>` only for
  valid fingerprints (`token.rs:131-139`), used for the QR in `main.rs:414`; page validates and
  displays it via DOM text (`index.html:940-963`); CLI test asserts the exact scan URL and SVG,
  independent TLS test independently hashes cert DER.
- **`--no-tls` LAN policy — fixed.** `ServerConfig::validate` refuses non-loopback `no_tls`
  without `allow_insecure_lan` (`state.rs:141-147`); CLI flag/help updated (`main.rs:39-44,179`);
  loopback `127.0.0.1`/`::1` allowed, 0.0.0.0/LAN/`::` refused unless `--allow-insecure-lan`.
  Covered at library and CLI level.
- **Pairing code single-use + per-source lockout — fixed.** `redeem_code` is single-use and
  typed `code_used` (`token.rs:273-295`), per-IP `CodeLimiter` with 5/60 s, bounded FIFO buckets
  and idle prune (`token.rs:306-420`), wired through `exchange_code_from(peer.ip())` for
  `/api/pair` and WS `code=` (`state.rs:347-362`, `server.rs:205-225,293-315`). Page shows the
  typed error message on `/api/pair` failure (`index.html:1143-1151`). Covered by token/http/
  independent tests. Minor nuance: status `pairing.code_locked` is now true if *any* source is
  locked (`state.rs:588-616`, `CodeLimiter::any_locked`), not whether the caller's source is
  locked; documented in the build report, not used by the page.
- **TTS byte budgets / touch target — fixed.** Per-phone 2 MiB, aggregate 8 MiB with atomic
  reserve/rollback/drop accounting and unregister release (`interface.rs:44-45,1104-1136,839-851`),
  task decrements on dequeue (`server.rs:1130-1137`); page bounds 32 chunks / 8 MiB with
  oldest-drop (`index.html:1537-1538,1633-1643`); edit-context cancel 40→44 px (`:323`).
  Independent budget tests match the math.
- **Relay serve timeout — fixed.** `RelayServer::wait` no longer has the 10 s timeout
  (`server.rs:1892-1904`); tests wrap their own timeouts; E2E runs >10 s cleanly.
- **UI Preferences — fixed.** Active state requires usable + selected + CLI agreement; missing/
  size-mismatched selections are `SelectedUnavailable` warnings, never green (`prefs.rs:434,
  1217-1376`; `shell.rs:8299-8335`); `row_is_active` gates the ACTIVE chip while a different
  usable CLI-active row is "CLI ACTIVE" (`shell.rs:7821-7832`); remove-selected clears the
  selection with no fallback (`shell.rs:4647-4655`). Cancel is asynchronous (job marked
  cancelling, worker runs `models cancel` + grace + kill; UI never blocks on mutex/subprocess;
  token-guarded completion) (`prefs.rs:1044-1076,1139-1152`; `shell.rs:4465-4562`); busy locks
  are rendered disabled and enforced in handlers (`shell.rs:4280-4294,4565-4573,4619-4630`);
  active download survives catalog `Error`/`Missing` with a Cancel block (`shell.rs:7768-7797,
  8415-8424`); `file_present:false` is unavailable everywhere, Set active refused with repair
  Download allowed (`prefs.rs:1425-1435`; `shell.rs:4593-4603,8000-8053`); status failure keeps
  list rows, pushes one typed deduped SPEECH Error and warns instead of green (`shell.rs:4234-
  4268,8243-8271,8299-8308`); settings caps 64 KiB/8,192 chars/1,024 chars + BOM tolerance
  (`prefs.rs:23-25,253-286,389-399`); layout min_w/overflow fixes present. UI tests and 90/90 run
  confirm.
- **Independent pod.** `independent_tests.rs` is genuinely contract-derived (real sockets,
  independent SHA-256 cert check, LCG seeded loops, budget/stop/epoch/replay assertions) and
  caught/fixed real issues (e.g. speech `models status` aborting on a missing active file now
  passes `models_status_json_reports_missing_active_file_without_failing`; UI `file_present` /
  status-error honesty and independent agent tests align with fixes in `83ed6fa`). No relay
  product code entered in the pod commit; `83ed6fa` bundles implementer product fixes with pod
  tests under one committer, so separate-seat authorship is asserted by docs, not provable from
  git. Existing relay token tests were reworked for the changed single-use/per-source API without
  loosening (still assert 5-wrong lockout/expiry/rotation); oracle-guard reports CLEAN. The speech
  independent property oracle at HEAD already requires frame alignment (`independent_property_tests.rs:296`)
  and passes 11/11, resolving the earlier conflict in code (docs are stale — see P2-1). UI prefs
  internal limitation is acknowledged in `independent_models_tests.rs:4-9` (bin-only crate, CLI
  contract only); settings round-trip/parse has no independent/seeded property loop.

## New findings (non-blocking)

- **P2-1 Stale reports.** `docs/research/relay-phone-build.md:31,503-516` and
  `loop/relay/README.md:41,513,526,563` still say 117 tests and call the independent pod
  pending, while HEAD has 140 passing tests including 23 independent. `docs/research/speech.md:
  71-76,756-763,786,827-845` claims `independent_property_tests` is 10/11 failing on a stale
  WAV oracle, but the committed test at line 296 is frame-aligned and passes 11/11 (189 total).
  Update the reports or they misstate HEAD.
- **P2-2 Stale Inbox warning after removing the selected model.** `pref_remove` calls
  `refresh_speech` while `settings.speech.model_id` still names the removed model
  (`shell.rs:4644`), which pushes `selected_model_problem` as a SPEECH Warning
  (`shell.rs:4252-4254`), and only then clears the selection (`shell.rs:4647-4652`). The
  selection is correctly cleared with no fallback, but the Inbox keeps a warning that the old
  selected model is missing/uninstalled. Clear the setting first or refresh after clearing;
  extend test 22 to assert no such stale row.
- **P2-3 TTS queued-byte accounting race at interface disconnect.** `interface_out_unregister`
  swaps a device counter to 0 and subtracts it from the aggregate (`interface.rs:839-851`),
  while a concurrent `interface_say` holding a cloned sink (`interface.rs:1104-1136`) can
  reserve/send after the swap because the receiver drops only at the end of the task after
  unregister (`server.rs:1212`). That can leak one frame's bytes permanently in the aggregate
  counter (or double-subtract on a failed send). Low probability, bounded per race; worth a
  lock/generation or drain-before-release fix.
- **P2-4 Report vs page on hidden visibility.** The build report says hidden visibility stops
  TTS locally, but `visibilitychange` only calls `haltLocalCapture` (`index.html:2683-2687`);
  `stopTtsLocal` is called for connection loss, page exit, state false, stops and interrupts,
  not hidden. Either stop TTS on hidden or correct the report/E2E claim (capture teardown itself
  is correct).

## Residual risks and test gaps

- Real phone/WiFi/TLS/camera/background behavior, real `scarpa-speech.exe` and Windows
  child-kill semantics remain unverified (headless fake devices only). E2E does not exercise
  TLS, browser backpressure or camera audio.
- UI prefs internals still have no independent test crate (`prefs.rs`/`shell.rs` bin-only);
  tests 22-25 live in `shell.rs`. No seeded settings parse/round-trip property loop exists;
  `pref_remove` stale-warning scenario is untested.
- Speech timing tests (`download_tests::cancel_*`) are sensitive to heavy concurrent CPU load;
  they pass 29/29 in isolation and on clean rerun.
- Pre-existing accepted limits remain (per-source-only code guessing, token in URL/QR, unbounded
  `--out` growth, crash leaving hidden `.frame-*.tmp`, loopback control API trust, open WS until
  token expiry, TTS live-only/Opus not decoded, synchronous catalog/status refresh on the UI
  thread).
