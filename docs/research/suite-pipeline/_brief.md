# Shared brief — unified Scarpa suite, relay window, phone camera/chat, speech-anchored video

Date: 2027-01-01 (design round; no product code changes in this round unless the principal later
approves a slice). Repo: `C:\Users\ravip\River Pilot\scarpa-paper-loop` (branch `main`).

## Principal's request (verbatim intent)

1. Make the pipeline from the relay to Scarpa **real and smoother**; today it is separate.
   - The installer should install Scarpa's **whole suite** (not just the app with relay as a
     separate afterthought). "the relay can't be a separate thing."
   - Scarpa should have a **relay window inside Scarpa**, which can be **detached as a separate
     window**.
2. Phone side is **too complicated** (text, camera, tabs, everything). Desired:
   - By default **open the camera**.
   - Simplify tabs to **Camera** and **Chat** only.
   - Chat tab should be minimal — take inspiration from **OpenCode's interface** for the mobile
     app. The current phone page iteration is not good.
   - Use the **impeccable** skill (and mobile/gesture skills where relevant).
3. "Camera to just talk" and "relay to just talk out": voice is the primary interface while
   pointing the camera at paper.
4. Video architecture: do **not** continuously feed the agent video. **What is said highlights
   the moments in which images from a video have to be extracted.** Consider a rolling buffer
   (e.g. a few hundred MB holding the past 20–30 minutes of video) so important frames can be
   marked/scraped from the feed. Evaluate whether this makes sense or whether there is a better
   approach.
5. Run a comprehensive team: architect, ML engineer, and every specialist role needed to design
   this (media/streaming, vision/ML systems, speech/agent context, phone UX, desktop UX,
   installer/platform, security/privacy/honesty, reliability/test/oracle, field workflow).

## Current facts to verify and build on (design round starts 2027-01-01)

- **Product philosophy / constraints:** see `AGENTS.md`, `docs/north-star.md`,
  `docs/paper-loop/README.md`, `PRODUCT.md`, `DESIGN.md`.
  - Blood is the plan authority (`loop/src/*.blood`); Rust owns OS/pixels/sensors/agents/speech/
    relay/bridge/update/install/eval.
  - The sensor measures, the kernel computes, the agent names. No LLM/VLM may supply coordinates,
    lengths, intersections, diffs or any number the kernel can compute. Measured values carry
    calibration/residual provenance.
  - Agent proposes, architect confirms (`PROPOSED` until accepted; preview != commit).
  - Honesty register binding: `FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed`; never fake
    or silently drop; typed refusals open the Error Inbox.
  - Local-first, no cloud by default, no telemetry, no silent model downloads; open-source /
    AGPL-compatible dependencies; no paid SDKs. No Python in the product loop; phone page is one
    embedded HTML/JS asset, no npm build.
  - Formats versioned independently; root `VERSION` is product version.
- **Relay today** (`loop/relay`, `scarpa-relay`): standalone Rust CLI/server. Pairing token + QR,
  TLS self-signed, WS `/ws` roles camera/mic/view + `/ws/phone` interface. Camera streams JPEG
  frames over WS (`SCF1`, default 1280×720 @ 12 fps); audio `SCA1` (PCM16 16 kHz or WebM/Opus);
  TTS `SCV1` relayed to phone. Bounded latest-N frame ring in memory; `--out` saves snapshots;
  **no rolling video buffer / no video recording by default**. Control API on loopback/token:
  `/api/interface/state`, `/api/interface/events`, `/api/interface/audio`, `/api/interface/say`,
  `/api/status`, `/api/snapshot`. Embedded page
  `loop/relay/assets/index.html` (~136 KB) has four tabs **Talk · Review · Camera · View**,
  push-to-talk, proposal cards, register chip, error inbox, camera relay controls. Camera tab
  opens a second camera-role WS (two device slots for one phone). See
  `docs/paper-loop/relay.md`, `docs/paper-loop/phone-interface.md`,
  `docs/research/relay-phone-build.md`, `loop/relay/screenshots/`.
- **Bridge today** (`loop/bridge`, `scarpa-bridge`): standalone Rust CLI (`run`/`once`) that polls
  relay HTTP APIs, publishes `scarpa.phone/1` state, consumes intents, calls agent + speech
  (ASR/TTS), executes accepted proposals on the desktop. Tests use a real relay server and mock
  agent/speech/TTS. **Not wired into `scarpa-ui`** — the UI does not start relay or bridge or
  publish state (see `docs/research/phase2-bridge-build.md` and the tail of
  `docs/research/relay-phone-build.md`).
- **UI today** (`loop/ui`, `scarpa-ui`): gpui single-window drafting app. Preferences has honest
  placeholders: "Agent workspaces and phone relay devices are later slices — no controls".
  No relay window/panel, no relay/bridge process supervision, no phone pairing surface in the UI.
  UI has `cx.open_window(...)` usage in Preferences code paths (read `loop/ui/src/shell.rs`,
  `prefs.rs`, `main.rs` to understand what multi-window support exists in gpui 0.3.0).
- **Installer/packaging today** (`loop/install`, `tools/xtask`, `packaging/`):
  `tools/xtask/src/main.rs` `SHIPPED_BINS` = `scarpa-ui`, `scarpa-loop`, `scarpa-speech`,
  `scarpa-bridge`, `scarpa-relay`, `scarpa-agent`, `scarpa-update` (7). `stage_payload` copies
  each built binary, but **warns and omits a missing binary unless `SCARPA_REQUIRE_ALL_SHIPPED=1`**
  (verify current code). Installer layout validation requires only `scarpa-ui` + `scarpa-loop`.
  Installer installs files, shell integration, uninstaller, registry/desktop entries — it does
  **not** start/register services, and there is no "suite launcher"/single instance/relay
  lifecycle. Updater swaps whole `bin/` or `Scarpa.app` (all 7 binaries move together). See
  `docs/paper-loop/installer.md`, `docs/paper-loop/install-update.md`,
  `docs/research/installer-build.md`, `docs/research/install-build.md`.
- **Speech today:** `loop/speech` (`scarpa-speech`) has ASR/TTS providers, model catalog/download
  manager; bridge uses `TranscribeCppAsr`, `WindowsTts`/`SystemTts`, cleanup styles, `SCV1`
  chunking. See `docs/paper-loop/speech.md`, `docs/research/speech.md`.
- **Phone page current visual:** `loop/relay/screenshots/talk.png` (cluttered: status banner,
  transcript, quick chips, hold-to-talk + text input + send, Interrupt + Cancel run, 4 tabs).

## Binding constraints for every memo

- Do not edit product code, contracts, tests, or existing docs in this round. Write only your
  own memo file `docs/research/suite-pipeline/<your-role>.md`.
- Ground claims in read files/code; cite repo paths (and line numbers where useful). Clearly
  separate **measured/proven** vs **estimated** vs **proposed**; do not invent numbers as facts.
- Solve the principal's actual request. Where you disagree (e.g. rolling buffer vs better
  approach), argue with evidence and offer a concrete alternative.
- Keep local-first, honesty register, security/privacy, and testability (deterministic, offline
  default tests, no real phone/models required) in every design.
- Include: recommendation, alternatives considered, concrete interfaces/data flows, failure
  modes, phasing, open questions for the principal, and what must be measured before claiming.
