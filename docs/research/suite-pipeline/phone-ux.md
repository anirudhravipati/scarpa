# Phone UX — Camera + Chat (two tabs), an architecture-intern in your pocket

Date: 2027-01-01 · Role: phone UX designer · **Design-only**: no product code, assets, contracts
or tests were changed. Target: the single embedded page `loop/relay/assets/index.html`.
Skills loaded: `impeccable` (+ `new-work`, `operate`; context launcher run), `mobile-native`,
`gestures`. The launcher's `PRODUCT.md` Platform-field warning (value not recognised; treated as
`web`) is noted, not fixed (out of scope).

## Recommendation (read this first)

Replace the four-tab page (Talk · Review · Camera · View) with **two tabs, Camera and Chat, with
Camera as the default after join**. The phone is two things only: **a camera that talks** (full-bleed
viewfinder, one dominant talk control, one honest status line, one caption peek) and **a quiet chat
with the desktop agent** (a general multi-turn architecture intern — any request, questions back,
explanations, checks, plan edits as inline proposal cards). Review, View, quick-action chips,
the permanent Interrupt/Cancel row, the sensor stat card and the relay settings card are removed
from the main flow; their safety content folds into inline cards, one 48 px header and bottom
sheets. Follow-me is **not** a mode the UI hard-codes: it is one possible `active mode` label on a
generic conversation/run state; every question, proposal, correction and undo uses the same
generic cards. Pointing is talking ("look at this here"): A/V sync stays invisible, answers that
used frames carry a small provenance chip ("Looked at frame · 14:03:12"), and unclear moments are
admitted rather than filled with a later frame (§4b).

The strongest single decision: **the Camera tab is an optical surface (dark viewfinder in both
themes) and the Chat tab is a paper surface (Catppuccin light / Tokyonight dark)**. That contrast
tells you where you are without a label, and it kills the current dashboard-of-cards look.

## Evidence base (proven vs read vs inferred)

- **Read**: `PRODUCT.md`, `DESIGN.md`, `docs/north-star.md`, `_brief.md`,
  `_addendum-agent-follow-me.md` (incl. "follow me is illustrative"), `phone-interface.md`,
  `relay.md`, `docs/research/relay-phone-build.md`.
- **Current page** (`loop/relay/assets/index.html`, 136 854 B): four panels Talk/Review/Camera/View
  (L714–879), default tab `talk` (`TABS` L2574; demo default L2675–2677). Talk = banner, transcript,
  quick chips, PTT+typed+send, permanent Interrupt/Cancel row (L717–753); Review = register strip,
  proposal cards, history, Error Inbox (L757–783); Camera = illustration, sensor stat card, relay
  card with selects + start/stop (L786–852); View = placeholder (L855–878). Pairing = token /
  6-digit code / device + QR `fp` SHA-256 (L669–699, L924–947, L1123). Camera tab opens a second
  camera-role WS `/ws?role=camera` (L2407–2410); interface WS is `/ws/phone` (L1031–1036). Talk is
  already **tap-to-latch / hold-to-talk** (L1911–1952) with barge-in TTS stop + `interrupt`
  (L1839–1841). **Tab switching does not stop the camera WS** (`selectTab` L2575–2593).
  `visibilitychange`/`pagehide`/`beforeunload` tear down capture and TTS (L1879–1894, L2697–2716).
  `scarpa.phone/1` state: plan; agent {id,name,status idle|listening|thinking|proposing|speaking};
  transcript; proposals; register; error counts; camera {sensing, calibration known|unclaimed,
  device, last_frame_ms}; tts (`loop/relay/src/interface.rs` L89–265). 9 screenshots (390×844) and
  CDP scripts `loop/relay/scripts/phone_shot.mjs`, `phone_e2e.mjs` (26/26 checks previously, fake
  media, loopback `--no-tls`).
- **OpenCode mobile — verified from sources** (`opencode.ai/mobile`; `anomalyco/opencode-mobile`
  README, `ios/docs/transcript.md`, `composer.md`, `voice.md`, `drawer-and-settings.md`; DeepWiki
  "Chat Regions & Composer"): persistent bottom composer **swaps its shell by semantic state**
  (Prompt / Permission / Question) at identical width/shape/inset; permission requests become a
  self-contained card with a plain-language title and two equal buttons (Deny / Allow); transcript
  = user bubbles on a neutral surface, agent prose on the canvas, a **centred empty state between
  header and composer**, follow/browse with **"Jump to latest"**, header title over workspace on a
  legibility wash; trailing control: idle = dimmed Send beside dictation, typing lights Send in
  place, during a run = mic + **Stop in Send's place**; model/agent controls in sheets, not
  permanent chips; **calling is a global action, never a composer control**; voice messages keep
  the normal user bubble with a small waveform badge; Stop only stops on tap.
- **Inferred / not measured**: OpenCode's exact pixels (colours, sizes, screenshots) were not
  inspected — we borrow structure and behaviour; tokens stay Scarpa's `DESIGN.md`. Nothing here
  ran on a real phone; §9 lists what needs hardware.

## What is removed, and where it goes

| Removed from main flow | Where it goes |
|---|---|
| Talk / Review / View tabs | Gone. Camera + Chat only; View overlay (phase 4) lives **on** the Camera viewfinder, not as a tab. |
| Quick-action chip row | Gone. Empty-state copy teaches the two example asks in words; normal composer suffices. |
| Permanent Interrupt + Cancel run row | Interrupt = the talk button while speaking/thinking (tap = barge-in). Cancel run = transient text action in status strip / Chat activity row only while a run is active. |
| Status banner card | One-line status strip over the Camera bottom scrim and a single quiet activity row in Chat. |
| Register strip (5 cells always on) | Register **delta** stays on every proposal card; full counts live in the Session sheet (tap header). |
| "Desktop sensor" stat card, resolution/fps selects, start/stop relay card, stats | Camera sheet (tap the "Camera on" chip). Defaults automatic (1280 long side / 12 fps default per relay); advanced controls only there. |
| View placeholder tab | Gone until paper-pose overlay exists. |
| "Audio is never stored" permanent hint | Join primer + Camera sheet + Session sheet. |
| Error Inbox expandable row in Review | Header inbox button → Error Inbox sheet (counts + honest note that full rows stay on desktop). |
| Notice bar stacking | At most one dismissible inline strip for local errors; protocol errors render in the card/composer/sheet where they occurred. |

## 1. Shell: two tabs, Camera is the app

- **Tab bar** (persistent, bottom): height 56 px + `env(safe-area-inset-bottom)`; two equal tabs:
  `Camera` (camera icon) and `Chat` (chat icon). 44 px minimum target (full half-width × 56).
  Selected tab = primary-text colour + 3 px top indicator inside the bar (not colour alone: icon
  fill/weight + `aria-selected`). **Camera tab live dot** (accent) while local capture is active.
  **Chat tab badge** = count of pending proposals only (accent pill, 18 px), not errors.
- **Camera opens by default** after join + first-run permission primer. `?tab=` may still deep-link
  but defaults to `camera`. Chat is one tap away; back from Chat returns to a live Camera.
- **Camera keeps streaming while on Chat — decision: yes, by default** (it is the sensor; walking to
  the paper and glancing at chat must not drop the stream — and today's code already leaves the
  camera WS running across `selectTab`). Conditions: (a) the **"Camera on" / "Mic on" privacy chips
  remain visible in the Chat header** (local truth, not desktop state); (b) tapping the chip returns
  to Camera; (c) stopping is one tap in the Camera sheet; (d) backgrounding the page/tab **stops all
  capture** (existing teardown) and returning requires an explicit "Resume camera" tap — no silent
  restart; (e) on Chat the Chat tab's live dot and header chip are the only added chrome.
- **Top chrome**: one 48 px header row inside `env(safe-area-inset-top)`:
  - Left: plan name + active space (single line, ellipsis; "Scarpa" / "No plan yet" when absent).
  - Right: privacy chip ("Camera on" with camera glyph; "Mic on" while listening — accent ring),
    connection pill (dot + word: Live · Reconnecting… · Offline · Demo — synthetic), inbox button
    (severity glyph + count when >0; accessible name "Error Inbox, 2 warnings, 1 info").
  - On **Camera**, header overlays the viewfinder on a top scrim and uses `--vf-ink`; chips are
    dark translucent capsules (`rgba(16,17,26,.62)` + 1 px `rgba(255,255,255,.18)`). On **Chat**,
    header sits on `--chrome` with `--ink` and a 1 px keyline. Header does not scroll away.
- **Why not a header model/agent picker**: Scarpa has one desktop and one agent per session;
  agent name/status, register counts, plan/sheets, stream stats and versions live in the **Session
  sheet** (tap the header title).

## 2. Camera tab — "the camera just talks"

### First open sequence (join → primer → preview)

1. **Join sheet** (unpaired): title "Join this desktop"; one line "Same WiFi as your desktop.
   Nothing leaves your network."; fields token (from QR, hidden if present) or 6-digit code
   (`inputmode=numeric`, 16 px), device name optional; **certificate fingerprint** block
   ("Match this on the desktop — SHA-256 …", monospace, expandable full colon form) when `fp` is
   in the QR/URL — if it is absent, say "Fingerprint not in this link — compare in the browser
   certificate panel."; primary **Join** (48 px). No camera request before Join succeeds.
2. **Connecting**: Join button becomes "Joining…" (static text, disabled); honest failure lines
   ("Code didn't match. Check the 6 digits shown on the desktop.", "This pairing link was revoked
   or expired — scan the new QR on the desktop.").
3. **Permission primer** (first time, after join): a bottom sheet over the Camera tab:
   "Turn on the camera?" — "Live frames go to your desktop over this WiFi for sensing. The mic is
   on only while you talk. Nothing is recorded by default." — **Turn on camera** (primary) /
   **Not now** (→ Chat with a muted camera-off strip on Camera). Tap is a user gesture (helps iOS
   autoplay/capture rules). After permission was granted once and capture is allowed, opening the
   page starts the camera directly on the default tab (visible indicator + Stop always present).
4. **Live**: viewfinder fills everything between safe-top and tab bar (`object-fit: cover`),
   rear camera previewed locally; the relay camera WS streams SCF1 frames as today.

### Portrait wireframe — Camera (390 × 844, safe tops omitted)

```
┌──────────────────────────────────────────────┐ y=0
│ ░ top scrim ░                               │
│ Hana House · Ground…   [● Camera on] [Live] [⚠2] │ 48  header overlay
│                                              │
│                                              │
│              LIVE VIEWFINDER                 │  (video, cover,
│           (paper / drawing)                  │   full-bleed;
│                                              │   dark in both themes)
│                                              │
│   [● Follow me · Stop]   ← only if a mode active (mode pill)   │
│                                              │
│ ░ bottom scrim (180 px, black .0→.78) ░      │
│ ◉ Sensing · calibration known     ⚡ 12 fps   │ 24  status strip (one line)
│ “Extend partition p-2 by 1.20 m…”            │ 20+20 caption peek (2 lines, tap → Chat)
│        Thinking…  Cancel run                 │ 20  transient run row (only while busy)
│                                              │
│   [⛶ mark]          ( ● ) talk          [⟲]  │ 88  thumb row: mark 56 | talk 88 | flip 48
│                     Tap to talk              │ 16  label under talk (state copy)
│                                              │
├──────────────────────────────────────────────┤
│   [ ⛶ Camera ]   ●        [ ▤ Chat  ② ]     │ 56 + safe-bottom tab bar
└──────────────────────────────────────────────┘
```

- **Viewfinder**: `--viewfinder` `#151722` (light) / `#10111a` (dark); never light-themed. Chrome
  floats on functional scrims only (legibility gradients over video — not decoration).
- **Thumb row** (bottom, above tab bar; 12 px bottom padding + safe area): **Talk** 72 px visual /
  88 px hit, bottom-centre (primary action, dominant mass); **Mark frame** 56 px circle, left of
  talk (gap 28); **Flip camera** 48 px round, right of talk; torch is a second 48 px round that
  appears above flip **only when `track.getCapabilities().torch` exists** (never a dead button).
- **Top overlay**: header row as §1; a **mode pill** (e.g. "● Follow me · active · Stop") sits
  under the header on the left when the desktop publishes an active agent mode (§4); 44 px tall,
  containing a 44 px Stop target.
- **Status strip** (single line, 13 px, `--vf-ink` at 92% + icon): resolved by **one priority
  function** so two states never contradict:
  1. local error / camera unavailable → warning/error glyph + word ("Camera unavailable");
  2. local voice active → "Listening…" (accent dot + mic glyph);
  3. pending agent question → "Question waiting · Answer" (tappable → Chat question card; or
     answer inline on Camera, §4);
  4. pending proposals → "2 proposals · Open Chat" (tappable → Chat);
  5. TTS playing / agent speaking → "Speaking…" (speaker glyph);
  6. agent thinking/proposing → "Thinking…";
  7. sensing (desktop) → "Sensing · calibration known" / "Sensing · calibration unclaimed"
     (warning glyph + word) / "Camera on · not sensing yet";
  8. connected, idle → "Ready — point at the drawing and talk";
  9. no state yet → "Waiting for the desktop…".
  Calibration is **desktop** state (`camera.calibration`); "Camera on" is **local** truth. Never
  show "Sensing" from the local camera alone, and never show "calibration known" unless the
  desktop published `known`.
- **Caption peek** (2 lines max, 15 px/1.35, under status): shows the live partial or latest
  transcript text relevant to the current voice turn — your partial while listening, the agent's
  latest reply while thinking/speaking, otherwise the last turn. Tap opens Chat at that turn.
  **Honest fallback**: when no partial transcript exists (no ASR yet), show "Listening… speech goes
  to the desktop" rather than fake words. **Lower-line priority (one message at a time)**:
  transient refusal/error (2.5 s) → sensor fix hint / steadiness cue (§4c) → moment marker (2.5 s)
  → default caption text. Sensor hints are one short line, neutral wording, desktop-published
  only, and clear when the condition clears or at the next Talk-down.
- **Transient run row** (only while `agent.status` is thinking/proposing and a run is active):
  "Thinking… · Cancel run" where **Cancel run** is a 44 px text button that sends `cancel_run` and
  disappears on idle. This is where the old permanent Cancel button lives now.
- **Mark frame** (manual keyframe marker): the 56 px shutter sends a capability-gated intent
  (`keyframe_mark` — name owned by the protocol/media memo) with the current capture moment, so
  the desktop can pin/extract it from the rolling buffer. Inline feedback replaces the caption's
  second line for 2.5 s: **"Frame marked · 14:03:12"** (on ack, phone capture wall-clock time,
  mono tabular), "Not sent — offline" or "Markers not supported by this desktop" (typed refusal).
  **If the published state does not advertise marker support, the button is not rendered** (no
  dead affordance). A 44 px success press feedback + slight ring; no sound.
- **"Look at this here" — pointing is talking, sync is invisible** (full contract in §4b): there
  is **no pointing button or deictic mode**. While listening, pointing/pencilling and saying
  "look at this / here / that corner" makes the spoken moment the frame anchor; the phone pins
  pre-roll at Talk-down and stamps frames/audio as it already does (SCF1/SCA1 `timestamp_us`).
  Clocks, offset, drift and session-timeline numbers never appear in the UI. The user sees only:
  an optional transient moment line ("Moment pinned · 14:03:12") when the utterance ends, a
  provenance chip under the agent's answer in Chat, and the honest unclear state below.
- **Camera steadiness cue** (only while the mic is live or within 1.5 s of Talk-down): when local
  motion/blur is poor — a cheap on-device downscaled frame-difference/sharpness proxy or a
  desktop-published hint, never an LLM — the caption strip swaps its lower line to **"Hold steady
  for a clear frame"** with a steady-hand glyph, and a thin steady ring sits around Talk (functional
  state, not decoration). It fades 130 ms when steady and is absent when idle/camera off; it
  never blocks listening, never repeats as a toast, and no "steady now" success message is shown.
  If no local or published signal exists, the cue is not shown (no fake steadiness).
- **Flip camera**: `facingMode` toggle; restarts the track; while restarting show
  "Switching camera…" in the status strip; mirrored preview only for front camera (label
  "Front camera" in Camera sheet; transmission is never mirrored — frames go as captured).
- **Torch**: capability-gated; off when switching away/backgrounding; no fake on state.
- **Camera sheet** (tap "Camera on" chip, or long-press nowhere — explicit only): bottom sheet
  with: Camera on/off switch (44 px row, **Stop camera** stops track + camera WS and flips all
  indicators off); resolution / fps selects (existing values, defaults 1280 / 12); device + last
  frame age; measured stream facts (see below); "Frames go to your desktop over local WiFi;
  nothing is recorded by default. Mic is used only while you talk. Frames around the moments you
  talk about are chosen automatically for Scarpa to look at."; "Calibration: known / unclaimed —
  set on the desktop". No stats or sync numbers leak into the main view.
- **Connection and streaming quality** — honest and measured only:
  - Header pill word from interface WS: "Live" (open), "Reconnecting…" (retrying, with attempt
    count in sheet), "Offline" (failed while foreground, tap to retry), "Demo — synthetic".
  - Quality lives in the Camera sheet and as a 3-bar glyph next to "Live" **only when local stream
    stats exist**: `Good` = ≥90% of target fps sent and relay acks advancing over the last 5 s;
    `Weak` = 50–90% sent or skipped share 5–25% or socket buffered >1 MiB (existing threshold);
    `Stalled` = no frame ack/advance for >3 s. Raw line beside it: "11 of 12 fps sent · 0 skipped ·
    relay acked 120 / dropped 0 · last frame 0.4 s ago". If the relay does not ack, say
    "relay acks not reported" — never invent a quality word.
- **Privacy indicators**: "Camera on" chip is shown **iff** a local camera track is live;
  "Mic on" accent chip and the talk button's accent style are shown **iff** the mic track is live.
  Desktop sensing and calibration are worded as desktop facts. Indicators are never hidden by
  scroll, sheet or tab. Backgrounding stops tracks and clears both chips.
- **One-handed / landscape**: portrait is primary; all controls sit in the bottom 22% (thumb arc).
  Landscape (844×390): the viewfinder stays full-bleed; header compresses to one 44 px row; the
  talk/mark/flip cluster moves to a right-side rail (talk 64 px visual, 80 px hit, vertically
  centred above the tab bar; mark and flip 44 px beneath); status + caption peek sit left-bottom
  above the tab bar; tab bar 48 px + safe-left/right. No horizontal scroll; test at 844×390 and
  667×375.

## 3. Chat tab — minimal, OpenCode-inspired, a general intern thread

**Not follow-me-only**: Chat is the complete conversation with the desktop agent for any request —
questions about the drawing (sizes, areas, layers, sheets, what changed, consistency), plan edits
(draw/move/copy/rotate/trim/offset/layer/sheet/text), checks, explanations, options, imports from
sensed paper, small talk about the plan, and honest refusals. Questions back, proposals, modes and
undo are generic card types used by every flow; "follow me" is only one possible active-mode label.

**Borrowed from OpenCode (verified structure, translated to Scarpa)**: persistent bottom composer
with a state-swapped shell (Prompt / Listening / Run) that never changes position or width; user
turns as tinted bubbles, agent turns as prose on the canvas; centred empty state; follow/browse
with "Jump to latest"; one active activity row; questions/proposals as self-contained cards with
plain-language titles and at most two/three equal actions; settings and context in a sheet; Stop
in Send's slot during a run and typing lighting Send in place; voice turns keep the normal user
bubble with a small mic badge.

### Portrait wireframe — Chat (390 × 844)

```
┌──────────────────────────────────────────────┐
│ Hana House · Ground…      [Camera on][Live][⚠2] │ 48 + safe-top header (chrome bg)
├──────────────────────────────────────────────┤
│  ▸ Follow me · active since 10:42    Stop    │ 36  pinned mode strip (only if mode active)
│                                              │
│  ⚒ Scarpa Agent                              │      agent turn: no bubble, prose 16/1.5
│  Selected: wall w-12 (south wall, 4.20 m)    │
│  and living-room opening o-3. Partition p-2  │
│  stops 1.20 m short of the wall.             │
│                                              │
│                    ┌────────────────────────┐│      user turn: tinted bubble (radius 18,
│                    │ 🎙 Voice               ││      user-bg), max 82%, 16 px
│                    │ Make the partition…    ││
│                    └────────────────────────┘│
│                                              │
│  ⚒ Scarpa Agent                              │
│  Two proposals are ready. I have not changed │
│  the plan: accepting is your call.           │
│  ┌──────────────────────────────────────────┐│
│  │ ┃ PROPOSED · Pending      Scarpa Agent   ││      proposal card (radius 14, 1 px line,
│  │ ┃ Extend partition p-2 by 1.20 m to meet ││      dashed ghost left rule 3 px)
│  │ ┃ south wall w-12; adds 2.52 m²…         ││
│  │ ┃ p-2  w-12  sp-study                    ││      affected ids: mono pills 11 px
│  │ ┃ DERIVED +3 · ESTIMATES +1              ││      register delta 11.5 px muted
│  │ ┃ Not applied until you accept.          ││
│  │ ┃ [ Accept ]  [ Reject ]  [ Edit ]       ││      44 px buttons
│  └──────────────────────────────────────────┘│
│  ┌──────────────────────────────────────────┐│      question card (docked when newest
│  │ QUESTION · 1 of 2        What scale?     ││      pending question; same geometry)
│  │ Used to read paper measurements. Not     ││
│  │ guessed.                                 ││
│  │ ( 1:50 ) ( 1:100 ) ( 1:200 ) ( Other… )  ││      answer chips 44 px, wrap/scroll
│  │ or tap talk to answer                    ││      12 px muted
│  └──────────────────────────────────────────┘│
│                    ( Jump to latest ↓ )      │      only when browsing up
├──────────────────────────────────────────────┤
│ ┌────────────────────────────┐ (🎤) (➤)      │ 8–10 px inset; input 50 px radius 25;
│ │ Message Scarpa             │ 48   48       │ two 48 px round buttons, gap 8
│ └────────────────────────────┘              │ (+ edit/answer context strip above when set)
├──────────────────────────────────────────────┤
│   [ Camera   ● ]   [ ▤ Chat  ② ]             │ 56 + safe-bottom tab bar
└──────────────────────────────────────────────┘
```

- **Header**: as §1 but on `--chrome`; tapping the title opens the **Session sheet** (agent name/id,
  plan and sheets, register counts FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed with the
  same fixed ghost/warning colours, calibration, stream facts, "Audio is never stored on the
  phone", relay version). No model picker (single desktop agent). Inbox button opens the **Error
  Inbox sheet**: counts by severity with icon + word, full rows stay on the desktop note, empty
  copy "No errors or skipped items reported." Relay/desktop fatal errors never hide here only —
  they change the state (§5).
- **Transcript rows** (padding 16 px sides, 16 px body, 1.5 line-height; max width 560):
  - **Agent turn**: no bubble, on canvas; leading 16 px agent glyph + "Scarpa Agent" 12 px muted
    caption; prose selectable. Long replies (over ~12 lines) fold to 8 lines + "Show more" inside
    the turn (OpenCode folds long user bubbles; we apply it to agent prose too).
  - **User turn**: right-aligned bubble, `--user-bg`, 1 px `--user-border`, radius 18 px, max 82%
    width; voice-originated turns add a 16 px mic glyph + "Voice" micro-label above the text
    (never a separate voice object). Pending partial transcript may show as the same bubble at
    60% opacity labelled "Listening…" only when state provides partial text.
  - **System notice**: centred single muted line, 12.5 px ("Sensing sheet A101 · calibration
    known."), max one per event; never a card.
  - **Activity row** (only while working): at the transcript tail, 13 px muted "● Thinking…" /
    "Reading the drawing…" / "Reading the frame at 14:03:12…" / "Proposing…" with a trailing
    44 px **Cancel run** text button.
  - **Frame provenance chip** (under any agent turn that used camera frames; 28 px inline row,
    13 px muted, mono time, not a card): `▣ Looked at frame · 14:03:12` or
    `▣ Looked at 2 frames · 14:03:11–14:03:13`. Tap expands in place to two lines: "Phone rear
    camera · calibration unclaimed (desktop) · frames from the moment you said 'look at this'.
    Frames are what the agent looked at; lengths and geometry come from the sensor and kernel."
    **Unclear variant** (warning glyph + word): `Frame at 14:03:10 — couldn't get a clear frame`
    plus the agent's honest reply ("Try again — hold the camera steady for a second and say
    'look at this' again."). **Ambiguous variant**: the agent asks a normal **question card** with
    the candidate times as choices ("Which one? 14:03:11 / 14:03:14") — no new card type. The
    agent's turn never silently uses a later frame; evicted/unbuffered/blurry moments say so.
    No clock offsets, drift or sync jargon appear here.
  - **Proposal card** (inline, anchored at the agent turn that announced it or at its
    `created_seq` position; pending cards in creation order). Geometry: radius 14, 1 px `--line`,
    `--card`, 12 px padding, **3 px dashed ghost-purple left rule** (the fixed PROPOSED language;
    `--ghost` `#7c3aed` light / `#a78bfa` dark; never on issued/decided styles). Rows: kicker
    "PROPOSED · Pending" + agent name; summary 15 px (clamped 5 lines + "More" expanding in
    place); affected ids as mono pills; register delta 11.5 px muted; pending line "Not applied
    until you accept."; actions **Accept** (primary) · **Reject** · **Edit** (44 px, equal
    height; wrap to 2 rows only under 320 px). Accept/Reject **never render optimistically**:
    tap disables the row and shows "Sent to desktop — waiting for confirmation"; the card stays
    Pending until the desktop publishes `state:"accepted"|"rejected"` or `proposal_update`.
    Refusals render inline: "Already decided on another device", "Not sent — offline", plus a
    44 px Retry when the action is still pending. Decided cards collapse in place to one 44 px
    row: ✓/✗ + word + short summary + id (tap expands). **Edit** sets the composer context strip
    ("Editing p-101 · Extend partition p-2…" + ×) and focuses the input — the user's message is
    the edit instruction.
  - **Question card**: same geometry as a proposal card but warning-neutral accent (no ghost
    rule): kicker "QUESTION" + "What scale is this drawing?" (17 px semibold) + optional help
    line 13 px muted ("Used to read paper measurements. Not guessed."); answer controls per
    kind: `choice` → up to 4 suggested **answer chips** (44 px pills, wrap; labels are the
    short answers, e.g. "1:50", "1:100", "1:200") + "Other…" (focuses composer with context);
    `confirm` → two equal buttons ("Yes, add dimensions" / "No"); `text` → "Answer" focuses the
    composer; every kind keeps **"or tap talk to answer"** and the mic live. Tapping a chip sends
    `question_answer {id, value}` once (same pending pattern: chip marked selected, card says
    "Sent — waiting for desktop"; buttons disabled; desktop resolves it). Answered cards
    collapse to "Answered · 1:100" and stay in place. Only the **newest open question** is
    docked at the transcript tail above the composer with a scroll-to view ("1 of 2"); earlier
    open questions stay in place. This is the OpenCode permission-card dock pattern, kept
    non-modal so voice stays available.
- **Composer** (persistent above tab bar, `--chrome` wash is removed — same canvas bg with a
  1 px top hairline only when content scrolls under it; 8 px inner padding):
  - Row: input capsule (flex 1, min-height 50, radius 25, `--card`, 1 px `--line`, 16 px font,
    `enterkeyhint="send"`, placeholder "Message Scarpa") + **Talk** round 48 px (primary filled
    when idle/listening; mic glyph) + **Send/Stop** round 48 px (ghost, icon dimmed at 48% when
    input empty and no run; lights to primary arrow when text is typed; becomes a square **Stop**
    when the agent is running with empty input). 366 px content width → input 254 px at 390.
  - **Shell swap by state** (same position/width, per OpenCode):
    | State | Field | Talk | Send/Stop |
    |---|---|---|---|
    | Idle, empty | "Message Scarpa" | mic, primary (tap = latch listen; hold = PTT) | arrow, dimmed |
    | Typing | text + caret | mic, ghost 48 px (still available) | arrow, primary lit |
    | Listening | live row: pulsing dot + "Listening…" (+ partial text if any) | stop-square, accent | dimmed |
    | Agent running, empty | "Message Scarpa" | mic, ghost (tap = barge-in) | stop-square, 44 px visible |
    | Agent running, typing | text | mic, ghost | arrow, primary (send as steering) |
  - Listening field copy: "Listening…" with the partial transcript replacing it when available;
    without ASR: "Listening… speech goes to the desktop". Stop by tapping Talk (or Stop).
  - Context strips above the row (one at a time, 44 px, dismissible ×): edit proposal, answer
    question ("Answering: What scale is this drawing?"), correction. The talk button then sends
    the utterance as that answer/edit instruction; the desktop remains the authority.
- **Empty / help state** (centred between header and composer, fits above keyboard):
  - Title 18 px semibold: "Ask Scarpa about your drawing."
  - Body 14 px muted, 34ch max: "Point the camera at the paper, tap talk, and say what you
    need — or type below. Scarpa proposes; nothing changes until you accept."
  - No chips, no illustration, no onboarding carousel. If no plan published: title "Connected —
    waiting for a plan from the desktop." If camera off: one muted line "Camera is off. Turn it
    on in Camera." (tap goes to Camera).
- **Following and browsing**: new content follows only when the reader is at the bottom; scrolling
  up stops following and shows a 36 px "Jump to latest ↓" pill above the composer; a send returns
  to the bottom. New rows fade in 130 ms; arrival never yanks a reading user. (`OpenCode
  transcript.md` follow/browse rule.)
- **What is NOT in Chat**: no quick-action chips, no permanent Interrupt/Cancel row, no big
  status banner, no Review tab, no register strip, no model picker, no attachment/photo picker
  (the phone camera is the sensor), no toasts. Errors appear in the card/composer that caused
  them; protocol/relay errors as one inline system line or the state in §5.

## 4. Addendum — agent questions, modes ("follow me"), status, corrections, undo

- **General, not follow-me-shaped**: the UI knows only generic state: `transcript[]` (turns,
  optional partial/pending), `questions[]` (the question card schema above), `proposals[]`,
  `agent.status`, and an optional `mode/run` descriptor published by the desktop
  (`{id, label, active, can_stop}` — or equivalent; names owned by the architecture/speech
  memos). Any long-running or live mode ("Scarpa, follow me…", "check every sheet", "keep
  reading as I draw", "draft options") renders with the same **active-mode strip** and Stop
  action. No follow-me button, tab, script or hard-coded copy beyond the label the desktop
  publishes and the honest line "Active: <label>" / "Ended: <label>". If no mode is published,
  no strip.
- **Follow-me (or any mode) start/stop**: started by voice/typed request in Chat (or on Camera via
  talk) — never a dedicated control. While active: on **Camera**, a compact mode pill under the
  header ("● Follow me · active" + 44 px **Stop**); on **Chat**, the 36 px pinned mode strip above
  the transcript ("▸ Follow me · active since 10:42" + **Stop**); the Chat tab shows the live dot.
  Stop sends `cancel_run`/`stop_mode` (per protocol) and asks the desktop to end it; while waiting
  the pill reads "Stopping…"; confirmation is only the desktop's published state ("Follow me
  ended"). Mode state is desktop truth; the phone never claims it is "following" on its own.
  Starting follow-me shows no fake progress: while the desktop reads frames the Chat activity
  row says "Reading the drawing…" (label from state when available); the Camera status strip
  shows "Thinking…" or "Listening…" truthfully.
- **Voice-first Q&A flow** (scale, material, annotation/dimension, orientation, room name, yes/no,
  open): the agent asks → question card appears in Chat and a one-line "Question waiting ·
  Answer" (or the question title, clamped 1 line, when only one) in the Camera status strip;
  tapping it docks the question card above the Camera talk button with up to 3 answer chips
  (same card component, compact variant) so the architect can tap a chip or tap Talk and answer
  without leaving the viewfinder. Voice answers: Talk shows "Answering: <question>" context; the
  recognised words appear as the normal user bubble (partial while listening, committed on
  end-of-utterance); tapping a chip sends immediately. Consequential constrained answers (scale,
  material, yes/no) commit as a normal user turn — visible, editable by asking again — and the
  agent must only treat the desktop-resolved state as fact; if speech is ambiguous the agent
  re-asks (question card stays open, with "Didn't catch that — try again or tap an answer" as
  the card's error line). Materials are chosen from options or "Other…" typed/voice; no invented
  materials. The help line on every question states what the answer is used for and that it is
  not guessed ("Used to read paper measurements. Not guessed."). Questions are never modals and
  never block typing or talking; at most one card is docked.
- **Thinking / proposing status**: Camera status strip priority (§2) + transient "Thinking… ·
  Cancel run" row; Chat activity row at transcript tail plus inline pending proposal cards and
  the tab badge. `proposing` never auto-opens Chat or steals the viewfinder; the strip "2
  proposals · Open Chat" + Chat badge is the invitation. No banner, no confetti, no sound.
- **Inline proposal confirmation & voice safety**: proposals always confirm by **explicit tap**
  on Accept/Reject/Edit in the card. A spoken "accept"/"ok" does **not** accept: the phone may
  surface/scroll the card ("Proposal p-101 is pending — review and tap Accept"), and the
  speech/agent layer must never map an ASR "yes" directly to `proposal_accept`. No "approve all"
  or auto-accept switch exists on the phone; if the desktop ever publishes a standing consent
  (e.g. follow-me scope), it appears only as the visible active-mode pill with its label +
  Stop and the desktop's scope text in the Session sheet — never as a hidden phone setting.
  Accept still executes on the desktop as a human-approved, audited action; the phone shows
  Pending until desktop state changes.
- **Corrections and undo**: corrections are ordinary turns — say/type "change the scale to
  1:50", "make that wall 200 mm", "undo the last change" — which produce an updated question
  card, a new proposal, or an undo proposal. A decided proposal card shows a 44 px text action
  **Undo** only when the desktop publishes that edit as undoable (capability-gated
  `undo {proposal_id}` intent, audited like accept); otherwise the card shows the edit id and
  the user asks in Chat. Nothing on the phone reverses an edit locally. Wrong chip answer: the
  answered question card offers "Change answer" only while the desktop publishes the question as
  still changeable; otherwise ask in Chat (the agent raises a corrected question or proposal).
  Every applied edit is expected to be one undoable named edit on the desktop (DESIGN.md); the
  phone copy after acceptance is "Accepted · applied on desktop" only when the published state
  says so, else "Accepted — waiting for desktop".

## 4b. Addendum 3 — "look at this here": deictic frames without clutter

**Principle**: the architect points and talks; the phone never asks them to manage time. A/V sync
(phone capture clocks, phone↔desktop offset/drift, canonical session timeline, jitter/latency
compensation, word-level ASR timing, pre/post-roll) is **infrastructure and invisible** in the
phone UI. The phone does three visible things only: a transient moment marker at capture, a
provenance chip on answers, and an honest failure state. Sync protocol, frame ranking, rolling
buffer, `frame_request`/`look_at` and provenance fields are owned by the media/streaming,
vision-events and speech/agent memos; the names below are UX requirements, not schema claims.

- **Automatic deictic moment** (general — any request, not follow-me-only): while the architect
  points/pencils and says "look at this / here / there / that corner / this wall", the words at
  that moment anchor the frames. Contract with the rest of the system: (1) pin candidate frames
  at **Talk-down** (`voice_start`), not at transcript commit, so pre-roll exists; (2) SCF1/SCA1
  `timestamp_us` must be **capture time** — today's page stamps `Date.now()` at send
  (`index.html` L2292); fixing that is the sync slice's job, the phone UX just assumes it;
  (3) no "sync" indicator, calibration step or timestamp entry is ever asked of the user;
  (4) audio is not stored, replayed or visualised on the phone beyond the live listening state.
  No pointing button or deictic mode: **pointing is talking**; Mark frame is the optional
  manual shutter for "this exact instant".
- **Moment marker (optional, transient, 2.5 s)**: when an utterance commits (or a Mark-frame tap
  is acked) the caption strip's lower line shows "Moment pinned · 14:03:12" / "Frame marked ·
  14:03:12" — the **phone capture wall-clock time** in 12 px mono, so the architect recognises
  the moment; never frame indices, offsets or sync numbers.
- **Provenance on answers** (Chat): every agent turn that looked at frames carries the provenance
  chip (§3) — `▣ Looked at frame · 14:03:12`. On Camera, if the agent's reply is about a frame,
  the caption peek may show "Looked at frame · 14:03:12 · open Chat" as its lower line for one
  turn; tap opens Chat at that turn. Provenance is a claim about what was used, so it renders
  from desktop-published data only — never inferred by the phone.
- **Honest failures** (no silent substitution of a later frame):

  | Situation | Phone shows |
  |---|---|
  | Moment too blurry / moved off the paper | Chat: `Frame at 14:03:10 — couldn't get a clear frame` + agent asks to retry; Camera caption hint "Couldn't get a clear frame — hold steady and try again" (clears at next Talk-down) |
  | Moment evicted / not buffered / camera was off | Chat provenance line: "Frame at 14:03:10 — not available (outside the buffered window)" or "Camera was off at 14:03:10"; the agent says so in words; no frame used |
  | Two or more candidate moments/regions, ambiguous | Agent asks a normal **question card** (`choice`) with the candidate times/labels ("Which one? 14:03:11 · 14:03:14") — answered by chip or voice like any question; never a silent pick |
  | Capability absent (relay/desktop cannot resolve frames) | No provenance chip, no moment marker; Mark frame hidden; the agent answers from text/sensed data only and says it did not look at a frame when relevant |
  | Offline while a moment was pinned | "Not sent — offline"; nothing pretends the frame was seen |

- **Steadiness cue honesty**: a hint, not a verdict — keyed to a measured local proxy (downscaled
  frame-difference/sharpness) or a desktop-published signal, never an LLM; it only ever says
  "Hold steady for a clear frame", never "clear"/"sharp". No signal → no cue.
- **Inspection, kept minimal**: tapping a provenance chip expands it; the Session sheet adds one
  diagnostic line "Frame moments: automatic (phone capture time)". Numeric offsets/drift stay in
  desktop logs and sync tests, not in the normal UI.
- **Needed from the protocol (capability-gated, names TBD elsewhere)**: per-turn frame provenance
  (frames used: capture-time label, source device, calibration, state used/unclear/ambiguous/
  unavailable + reason); optional "moment pinned" hint; optional steadiness/quality hint; capture
  time in SCF1/SCA1 `timestamp_us`; utterance/word timing from ASR. Until present: no provenance
  chips, markers or steadiness cue; Mark frame stays hidden.

## 4c. Addendum 4 — sensor fix prompts and "that's not what I drew"

**Fix prompts are one-line hints, not statuses, cards or toasts.** Quality/diagnostic sensors
(sharpness/motion, glare/exposure, paper-quad, occlusion, resolution, orientation — measured on
the desktop; local proxy only for motion/blur) publish a suggested fix; the phone never invents
one and never shows raw scores, percentages or a verdict.

- **On Camera**: the hint replaces the caption strip's lower line (same slot and priority as the
  steadiness cue, §2): "Hold steady for a clear frame" · "Move closer to the drawing" · "Glare —
  angle the paper away from the light" · "Shadow across the drawing — move the light or the
  sheet" · "Hand over the drawing — move it aside" · "Turn the phone to landscape for a wider
  sheet". One hint at a time (highest-priority fix published by the desktop), 13–15 px, neutral
  wording (never "bad image"), max 2 lines; auto-clears when the sensor reports the condition
  resolved or at the next Talk-down; never blocks Talk, never stacks, absent when no diagnostic
  state exists. No "clear now" confirmation.
- **On Chat / after a request**: the agent says it in prose ("The sheet is too far away — move
  closer and say 'look at this' again.") and, if the condition is still measured, the same
  one-line hint appears under that agent turn in muted 13 px with a small sensor glyph — no
  button row; the composer's Talk is the retry. "Trying a closer crop…" / "Enhancing the frame…"
  / "Retrying with a clearer frame…" appear in the existing activity row while the agent retries
  (bounded by the run; Cancel run stays).
- **"That's not what I drew" — correction without a feedback widget**: no stars, thumbs or forms.
  The correction is an ordinary voice/typed turn anchored to the result it is about. On agent
  turns that present a paper reading (turns carrying the frame provenance chip, §3/§4b), the chip
  row gains one trailing 44 px muted text action **"Not right?"**: tapping it only sets the
  composer context strip to "Tell Scarpa what's off — show me the correction" (×) and focuses
  typing/Talk; the next turn — spoken or typed, e.g. "that's not what I drew, the wall stops at
  the corner" — is sent with the result anchor (result id + frame provenance; names
  protocol-owned). Saying "that's not what I drew" directly works identically and attaches to the
  latest result. No modal, no required explanation, no rating scale.
- **What comes back**: the agent's self-diagnosis renders as prose, with at most one labelled
  register line under the turn — `ESTIMATE · the pencil line is faint in this frame; retrying
  with a closer crop` (warning-tone kicker + 13 px muted text; a diagnosis is an estimate, never
  a fact). Outcomes reuse existing patterns: retried sensor path → new provenance chip + answer;
  missing information → normal question card; sensor/tool gap or model limit → honest refusal
  line ("Current sensors can't separate the pencil line from the shadow here — try even light or
  a closer frame."); proposed fix → normal proposal card. Sensor-wishlist/diagnostic records live
  in the desktop Error Inbox/diagnostics (phone Error Inbox sheet shows counts only); the phone
  adds no wishlist UI.

## 5. Complete state matrix (honest copy; no fake state)

| State / trigger | Camera tab | Chat tab | Chrome, tabs, actions |
|---|---|---|---|
| **Unpaired / pairing** (opened `/` without token; QR `/join?token=…&fp=…` or manual code) | Join sheet on `--canvas`; viewfinder not shown; no permission prompt | not reachable | Header hidden; Join 48 px; fingerprint block (from `fp`) or "not in this link" note; error line under form; 6-digit `inputmode=numeric`, token hidden if in URL |
| **Connecting / Joining** | Join disabled "Joining…"; no camera request | — | Interface WS connecting; if TLS/cert error: "Couldn't reach the desktop. Accept the certificate warning or check the same WiFi." |
| **Ready — default Camera, first run** | Permission primer sheet over dark viewfinder; "Not now" allowed | available | Both tabs visible after join; camera not requested until Tap "Turn on camera" |
| **Ready — default Camera, permission already granted** | Preview starts immediately; indicators "Camera on"; status strip from state | available | Default tab after any fresh open; Stop always in Camera sheet |
| **Permission denied (camera or mic)** | Viewfinder shows dark panel with camera glyph + "Camera permission is off for this site." + "Open browser settings" guidance text + "Try again" (44 px); no fake feed; mic-denied variant: talk button disabled-looking but pressable → inline "Mic permission is off. Type in Chat or enable it in browser settings." | Chat fully usable typed; talk button shows same inline message | Never re-prompt in a loop; status strip "Camera off — permission denied" |
| **Camera unavailable** (no camera, in use by another app, insecure context) | Same dark panel: "No camera available" / "Camera is in use by another app" / "Camera needs https on the local network" (typed, from error) | typed chat usable | Mark/flip/torch hidden; never claim camera on |
| **Streaming / sensing** | Live preview; "Camera on"; status "Sensing · calibration known" or "Sensing · calibration unclaimed" (warning glyph + word) or "Camera on · not sensing yet"; stream quality in sheet | header chip "Camera on" + live dot on Camera tab; stream continues | Stop camera in Camera sheet; calibration set only by desktop |
| **Listening** (local voice active) | Talk = accent stop-square "Listening · tap to stop"; status "Listening…"; caption peek partial or honest fallback; "Mic on" chip | composer swaps to listening field; same Talk semantics; camera stream unaffected | Barge-in first stops TTS + sends interrupt; tap stop → `voice_stop`; teardown on hide |
| **Speaking** (TTS playing / state speaking) | Status "Speaking…"; Talk = "Interrupt" (stop glyph, tap = stop audio + start listening = barge-in); caption peek = agent reply text; if audio blocked: inline row "Tap to enable sound" (44 px) | activity/status "Speaking…"; Talk = Interrupt | If `tts.speaking=false` arrives, gate closes immediately (existing logic); never show Speaking without TTS/state evidence |
| **Thinking** (agent working, incl. reading frames / follow-me) | Status "Thinking…"; transient "Thinking… · Cancel run"; mode pill if a mode is active; Talk = "Interrupt" (interrupt + listen) | activity row "Thinking… · Cancel run"; proposals appear inline as published; tab badge = pending count | Cancel run only while busy; no spinner over viewfinder |
| **Deictic moment unresolved / ambiguous** (after "look at this": blurry, evicted/buffered-away, camera off, or 2+ candidates) | Status/caption hint "Couldn't get a clear frame — hold steady and try again" (clears at next Talk-down); Talk stays live for retry; steadiness cue appears if motion is poor | Provenance chip "Frame at 14:03:10 — couldn't get a clear frame" / "not available (outside the buffered window)" / "Camera was off at 14:03:10"; or a normal question card "Which one? 14:03:11 · 14:03:14" | Never claims a frame was seen; agent asks/retries honestly; no silent substitution; typed refusals when markers/frames unsupported |
| **Disconnected / reconnecting** (interface WS closed; relay restarting) | Capture stops locally (existing teardown); viewfinder shows last frame dimmed with honest overlay "Reconnecting… camera and mic are off"; chips cleared; status strip "Reconnecting… attempt 2" | transcript still readable, marked "Last known — reconnecting"; composer disabled placeholder "Reconnecting…"; Send/Talk disabled with same message | Header pill warning "Reconnecting…"; exponential backoff; tap pill = retry now; no queueing claims ("Your message was not sent") |
| **Degraded network** (interface WS open; camera WS drops/frames skipped or socket buffered) | Preview continues locally; status "Camera stream weak — frames skipped" or "Camera stream interrupted — retrying" (measured); Talk still works; sheet shows raw fps/skipped/ack numbers + "relay acks not reported" when absent | Chat usable; send shows normal pending; if intent send fails: inline "Not sent — reconnecting" on the turn/card with Retry | Quality glyph only from measured stats; never "Live" quality without acks; typed fallback always available |
| **Backgrounded → returned** (visibilitychange / pageshow) | Capture + TTS stopped while hidden; on return viewfinder panel "Camera stopped while you were away" + **Resume camera** (44 px); no silent restart; state re-synced | same; transcript refreshed from latest state; composer usable after reconnect | Indicators cleared while hidden; pageshow reconnects interface WS; stale state marked until new seq |
| **Fatal: revoked / device revoked / server shutdown** (`error.code` token_revoked, device_revoked, server_shutdown) | Full-screen terminal panel (no viewfinder, no tabs): "Disconnected by the desktop" / "The desktop relay is shutting down"; body explains next step ("Scan the new QR code on the desktop to pair again." / "Start the relay on the desktop, then pair again."); buttons: "Pair again" (→ Join) only for revoked; no auto-reconnect | same terminal panel; transcript not shown | Capture, TTS, sockets torn down; retry timer stopped; no dark pattern dismiss |
| **Sensor fix needed / correction loop** (desktop diagnostic hint: closer, glare, shadow, occlusion, steady, orientation; user says "that's not what I drew") | Caption strip lower line shows one fix hint, auto-clears when resolved/next Talk-down; Talk never blocked; metrics stay in Camera sheet | Hint line under the agent turn; "Not right?" on frame-provenance chip → context strip; agent diagnosis as prose + `ESTIMATE` line; retry in activity row; refusal/question/proposal reuse existing rows | No raw quality scores, no rating widget; phone shows desktop diagnosis as a hint/estimate, never as fact |
| **Demo — synthetic** (`?demo=…`, never real capture/intents) | Viewfinder illustration + "Demo — synthetic" pill; no track; primers/markers disabled with honest note "Demo — nothing is sent" | synthetic transcript/cards; actions show disabled + "Demo state — nothing was sent." | Pill styled primary outline; never claims Live/Sensing; screenshots labelled |

## 6. Visual direction contract

- **THESIS** — "A camera that talks, and a quiet chat that asks before it changes anything."
  Refuses the current dashboard-of-cards phone page (stat cards, chip rows, four tabs, permanent
  action bar) and a chat-app-with-gadgets. The viewfinder is the hero in the field; the thread is
  the hero at the desk's edge; chrome is reduced to a top halo, a thumb cluster and a two-tab plinth.
- **OWN-WORLD** — **Optical dark viewfinder in both themes** (`#151722` light / `#10111a` dark,
  overlay ink `#eef0f8`, functional black scrims) framed by **Catppuccin Latte light**
  (`#eff1f5` canvas, `#e6e9ef` chrome, `#4c4f69` ink, `#4e5fd6` action, focus `#4e5fd6`) or
  **Tokyonight dark** (`#1a1b26`, `#1e2030`, `#c0caf5`, `#7aa2f7`) exactly per `DESIGN.md`.
  One accent (`#d20f39` / `#ff9e64`) **only** for live listening/mic and pending-attention dots;
  success for live/sensing; warning for uncalibrated/reconnecting; `PROPOSED` ghost purple
  (`#7c3aed` / `#a78bfa`, dashed) only on pending proposal language, `#5B21B6` on paper. One
  authored 24-viewBox stroke icon family (1.8 px, round caps; extend the existing sprite: stop,
  flip-camera, torch, inbox, sliders; no emoji, no icon font). System UI + system mono only (no
  external fonts). Chat is paper-quiet: no agent bubbles, tinted user bubbles, capsule composer,
  hairline keylines.
- **STORY** — Open → Camera. Trust/pair (fingerprint) → one-tap primer → point and talk. The
  status line always says who is listening, thinking, speaking or sensing, and calibration is
  stated as desktop truth. A caption peek answers "did it hear me?". Chat holds the whole
  conversation with an intern who asks when a fact is missing; questions dock as answer cards;
  proposals appear inline, stay `PROPOSED` until the desktop confirms, and are accepted only by
  an explicit tap. Errors open a sheet; nothing is faked.
- **FIRST VIEWPORT (390×844)** — Full-bleed dark viewfinder from y=0 to the 56 px tab bar; 48 px
  translucent header top; 180 px scrim at the bottom carrying a one-line status, a two-line
  caption peek and an 88 px Talk button centred 16 px above the tab bar, flanked by 56 px Mark
  and 48 px Flip. Chat first viewport: 48 px header, 16 px-padded thread, 16 px prose, a tinted
  user bubble right-aligned, an inline proposal card with dashed ghost rule, a capsule composer
  with two 48 px buttons, the 56 px tab bar.
- **FORM** — Operate. Ordered list: (1) full-bleed optical viewfinder + thumb cluster +
  paper-quiet thread on a two-tab shell — **chosen**; (2) split-screen preview over chat —
  rejected (halves both, awkward with keyboard); (3) chat-first card feed — rejected (the
  principal's clutter). `seed: none (design memo; no concept-seed run)`.
- **FINISH** — unreviewed and undocumented is unfinished; this build ends with the finish review,
  the verdict, DESIGN.md, and every shipping raster carrying its provenance.

**Tokens to add (phone-scoped, derived from existing values, not new hues)**: `--vf` `#151722` /
`#10111a`, `--vf-ink` `#eef0f8`, `--vf-scrim: rgba(8,9,14,…)`; `--vf-chip: rgba(16,17,26,.62)`;
`--sheet-backdrop: rgba(10,11,18,.48)`; radii: bubble 18, card 14, control 10, composer 25;
existing `--dur 180ms`, `--dur-fast 130ms`, `--ease-out cubic-bezier(.23,1,.32,1)`, sheet curve
`cubic-bezier(.32,.72,0,1)` 280 ms. Semantic hues keep fixed identity; `--ghost` never used on
issued/decided styles.

**Typography**: fixed px, system stacks (UI: `system-ui, -apple-system, "Segoe UI", Roboto`;
mono: `ui-monospace, "Cascadia Mono", Consolas`). 11 px uppercase labels (+0.06em, 700);
12.5 px meta/captions; 15 px controls/buttons (650); 16 px/1.5 transcript body; 17 px semibold
question title; 18 px semibold empty-state title; 12 px mono ids/stats/fingerprint, tabular
numerals; inputs **16 px minimum**. No fluid clamp type.

**Icons**: one stroke family in the existing `<svg>` sprite; 20–22 px glyphs, 16 px inline
(agent, mic, warn), 13 px inside chips; always paired with a word or accessible name; never colour
alone (icon + word + pattern: dashed ghost rule, ○/● status glyphs).

**Motion**: state changes only — talk state cross-fade/scale 130–180 ms `--ease-out`; caption
strip fade 130 ms; proposal/question card decide-collapse 180 ms (height+opacity); sheet enter/exit
280 ms `cubic-bezier(.32,.72,0,1)` with backdrop opacity linked to drag; listening level meter is
functional (opacity/scale transform only, no layout, stops when not listening); no page-load
choreography, no keyframes on anything a finger can catch, no decorative loops. Reduced motion
(`prefers-reduced-motion: reduce`): no transform/animation, ≤100 ms cross-fades, static listening
indicator, sheet fades.

**Touch & safe areas (mobile-native floor)**: `<meta name="viewport" content="width=device-width,
initial-scale=1, viewport-fit=cover, interactive-widget=resizes-content">`; `theme-color` per
scheme (`#e6e9ef` light / `#1e2030` dark) **updated on tab change** to the viewfinder top
(`#151722` / `#10111a`) on Camera; app shell `height: 100dvh` (100vh fallback);
`env(safe-area-inset-top/right/bottom/left)` inside header, composer, tab bar, sheets, landscape
rail; targets ≥44 px (Talk 88 px hit, visual 72; Mark 56; chips 44); `-webkit-tap-highlight-color:
transparent`; press feedback on `:active`/`pointerdown` (scale .97, 100–160 ms) not on click;
hover rules only inside `@media (hover: hover) and (pointer: fine)`; `overscroll-behavior: none`
on root, `contain` on scroll containers; `touch-action: manipulation` on controls; `user-select:
none` on controls only (transcript, messages, errors stay selectable/copyable);
`user-scalable=no` never; no `touchmove` preventDefault; no custom scrollbars.

**Gestures**: (1) **Talk** — tap toggles listening latch; press-and-hold (release stops when held
≥350 ms) is push-to-talk; while speaking/thinking a tap interrupts and starts listening. Existing
pointer logic (L1911–1952) is the contract; keep pointer capture, cancel on `pointercancel`.
(2) **Sheets** — drag down on the handle/header only, 1:1 tracking (`transform` written directly,
no spring while tracking), dismiss past 40% height or release velocity >500 px/s, otherwise
spring back fast; interactive children marked no-drag; fatal screen is not a sheet. (3) **No
swipe-to-accept/reject** on cards (accidental commits); no swipe tab switching (fights video
pinch and OS edge gestures); no hidden double-tap gestures. (4) Chat scroll follows/browses per
OpenCode; "Jump to latest" is a tap. (5) Long-press transcript text = native selection/copy.
(6) No haptics assumptions (web Vibration API absent on iOS); press feedback is visual.

**Accessibility**: semantic `<button>`s, tablist/tab/tabpanel with ArrowLeft/Right; `aria-live=
polite` only on the status strip and activity row (not the whole viewfinder); Talk button
`aria-pressed` + stateful label ("Talk", "Listening, tap to stop", "Interrupt"); all icon-only
buttons named; focus-visible 2 px `--focus` ring at 2 px offset (on dark: `#7aa2f7`); contrast:
`--ink-muted` ≥4.5:1 on panels, viewfinder text pure `--vf-ink` on scrim ≥0.55 opacity (measure
over brightest scene; add text-shadow 0 1px 2px rgba(0,0,0,.5)); 200% text zoom without clipped
copy (cards grow, no fixed heights on text); no colour-only state; dialog sheets focus-trapped,
Escape/backdrop tap closes, focus returns to trigger; keyboard: Space/Enter on Talk toggles.

## 7. Copy deck (short, honest)

- Join: "Join this desktop" · "Same WiFi as your desktop. Nothing leaves your network." ·
  "Certificate fingerprint — compare with the desktop." · "Fingerprint not in this link — compare
  in the browser certificate panel." · "Join" / "Joining…" · "Code didn't match. Check the 6
  digits shown on the desktop." · "This pairing link was revoked or expired — scan the new QR on
  the desktop."
- Primer: "Turn on the camera?" · "Live frames go to your desktop over this WiFi for sensing.
  The mic is on only while you talk. Nothing is recorded by default." · "Turn on camera" / "Not now"
- Camera status: "Ready — point at the drawing and talk" · "Listening…" · "Thinking…" ·
  "Speaking…" · "Sensing · calibration known" · "Sensing · calibration unclaimed" · "Camera on ·
  not sensing yet" · "Waiting for the desktop…" · "Question waiting · Answer" · "2 proposals ·
  Open Chat" · "Listening… speech goes to the desktop"
- Talk button: "Tap to talk" · "Listening · tap to stop" · "Interrupt" (aria: "Interrupt and talk")
- Camera panel: "Camera permission is off for this site." · "No camera available" · "Camera is in
  use by another app" · "Camera stopped while you were away" · "Resume camera" · "Switching
  camera…" · "Frame marked" · "Not sent — offline" · "Markers not supported by this desktop"
- Quality: "Live" · "Reconnecting…" · "Offline" · "Demo — synthetic" · "11 of 12 fps sent · 0
  skipped · relay acked 120 / dropped 0" · "relay acks not reported"
- Chat: "Message Scarpa" · "Ask Scarpa about your drawing." · "Point the camera at the paper, tap
  talk, and say what you need — or type below. Scarpa proposes; nothing changes until you accept."
  · "Connected — waiting for a plan from the desktop." · "Camera is off. Turn it on in Camera." ·
  "Jump to latest ↓" · "Thinking…" · "Reading the drawing…" · "Proposing…" · "Cancel run"
- Proposal card: "PROPOSED · Pending" · "Not applied until you accept." · "Accept" / "Reject" /
  "Edit" · "Sent to desktop — waiting for confirmation" · "Already decided on another device" ·
  "Not sent — offline" · "Accepted · applied on desktop" · "Accepted — waiting for desktop" ·
  "Rejected" · "Undo"
- Question card: "QUESTION" · "Used to read paper measurements. Not guessed." · "Other…" · "or
  tap talk to answer" · "Sent — waiting for desktop" · "Answered · 1:100" · "Didn't catch that —
  try again or tap an answer." · "Answering: What scale is this drawing?" · "Change answer"
- Frames & moments: "Moment pinned · 14:03:12" · "Frame marked · 14:03:12" · "Hold steady for a
  clear frame" · "▣ Looked at frame · 14:03:12" · "▣ Looked at 2 frames · 14:03:11–14:03:13" ·
  "Frame at 14:03:10 — couldn't get a clear frame" · "Frame at 14:03:10 — not available (outside
  the buffered window)" · "Camera was off at 14:03:10" · "Try again — hold the camera steady for a
  second and say 'look at this' again." · "Which one? 14:03:11 · 14:03:14" · "Reading the frame at
  14:03:12…" · "Frame moments: automatic (phone capture time)"
- Sensor fixes & correction: "Move closer to the drawing" · "Glare — angle the paper away from
  the light" · "Shadow across the drawing — move the light or the sheet" · "Hand over the drawing
  — move it aside" · "Turn the phone to landscape for a wider sheet" · "Trying a closer crop…" ·
  "Enhancing the frame…" · "Not right?" · "Tell Scarpa what's off — show me the correction" ·
  "ESTIMATE · the pencil line is faint in this frame; retrying with a closer crop" · "Current
  sensors can't separate the pencil line from the shadow here — try even light or a closer frame."
- Modes: "● Follow me · active" · "Stop" · "Stopping…" · "Follow me ended" · "Active: <label>"
- Fatal/reconnect: "Disconnected by the desktop" · "This phone was disconnected from the relay.
  Scan the new QR code on the desktop to pair again." · "The desktop relay is shutting down." ·
  "Reconnecting… camera and mic are off" · "Last known — reconnecting" · "Not sent — reconnecting"
- Demo: "Demo — synthetic" · "Demo state — nothing was sent." · "Demo — camera capture is off."
- Error Inbox sheet: "Error Inbox" · "No errors or skipped items reported." · "Full rows stay on
  the desktop for selection, copy and export."

## 8. Mapping onto the single HTML/JS asset (no framework, no npm, no external resources)

- **One file** `loop/relay/assets/index.html` (inline CSS, JS IIFE, inline SVG sprite, system
  fonts only; no network requests). Current size 136 854 B; removing Review/View/quick-row/sensor
  card offsets the new Chat/sheet/question code — target ≤ today (~137 KB), measure and report;
  no build step. Keep existing helpers/idioms (`$`, `el`, `icon`, `clear`, `show`, `sendIntent`,
  `applyState`, `sig`, `S` store).
- **DOM**: `#pairView` (join / primer / fatal variants), `#app` → `header.topbar` (shared; dual
  skin via `.on-camera` class), `main` → `#panel-camera` (video, placeholder, scrims, header
  overlay, mode pill, status strip, caption peek, run row, thumb row) and `#panel-chat` (mode
  strip, `#transcript` role=log, jump pill, question dock, composer with field + Talk + Send/Stop,
  context strip), `nav.tabbar` with exactly two buttons `data-tab="camera"|"chat"`, plus three
  non-modal sheets (`#sheetCamera`, `#sheetSession`, `#sheetInbox`) built on one reusable
  sheet helper (backdrop, handle, focus trap, Escape). Delete `#panel-talk`, `#panel-review`,
  `#panel-view`, `#statusBanner`, `.quick-row`, `.talk-actions`, register strip, sensor-card,
  cam-card markup; keep/reuse CSS tokens (extend `:root` and dark block only).
- **JS state**: `TABS = ['camera','chat']`; `S.tab` defaults `'camera'`; `selectTab` also updates
  `theme-color` and hides/shows header skin. Add `S.ui = {sheet, primer, listen, browse, demo}`.
  One `resolveStatus()` returns `{key, icon, word, sub, action}` consumed by Camera status strip,
  Chat activity row and tab dot (priority in §2) — no component derives status ad hoc. Keep
  `applyState` seq/idempotency, `proposal_update` guard, TTS queue/unlock/epoch stop gate, voice
  PTT pointer logic + barge-in, camera WS/frame loop/stats, visibility/pagehide teardown and
  pageshow reconnect (all existing behavior; the redesign is mostly chrome, layout and state
  routing). **Camera streaming across tab switch already holds** (`selectTab` does not touch
  `cam`); add only the persistent Chat header chip + live dot and camera-sheet Stop.
  Proposal/question actions use the existing pending-ack pattern (`proposalAck`); add
  `questionAnswerAck`; never mutate `state.proposals` optimistically. Returned-camera: track
  stopped on hidden; `Resume camera` calls the existing `camStart()` path.
- **Protocol dependencies (coordinate; names owned elsewhere — do not hard-code here)**:
  existing `scarpa.phone/1` covers most of this. Needed additions, all capability-gated and
  additive: `transcript[].partial` (or equivalent) for real captions; `questions[]` generic
  question objects (§4); optional `agent.mode`/run descriptor + stop; proposal `undoable`/applied
  state; camera marker capability + ack; per-turn frame provenance (frames + capture-time label +
  state used/unclear/ambiguous/unavailable + reason, §4b); optional "moment pinned" and
  steadiness hints; desktop-published sensor fix-hint codes (closer, glare, shadow, occlusion,
  orientation; §4c); correction-turn anchor (result id + frame provenance) and agent
  diagnosis/estimate rows; capture-time `timestamp_us` on SCF1/SCA1 and ASR word timing (sync
  slice); relay frames-per-second ack already exists via camera role status. Until each exists: captions
  show the honest no-ASR line, question cards never appear, Mark/Undo/provenance chips/steadiness
  cue are hidden. `proposal_edit` → composer context; `cancel_run` → run row.
- **Demo/screenshot hooks**: `?demo=state&screen=<camera|chat|empty|listening|thinking|speaking|
  question|follow|degraded|reconnecting|fatal|denied>&scheme=…` renders authored synthetic states
  through the same `applyState`/render path, always labelled "Demo — synthetic", never opening
  capture or sending intents. Keep `?demo_status=` and `?tab=` working as aliases for old links.

## 9. Verification plan at 390×844 light/dark, and what still needs a phone

- **Tooling on hand**: `loop/relay/scripts/phone_shot.mjs` (CDP device-metrics 390×844, scheme
  override, file:// demo URL) and `loop/relay/scripts/phone_e2e.mjs` (loopback `scarpa-relay
  --no-tls`, headless Chrome/Edge with fake media devices, `&debug=1` hook, 26/26 checks
  previously). Extend both; no npm.
- **Screenshots to regenerate** in `loop/relay/screenshots/` (replacing the 9 old files; 390×844
  light+dark unless noted): `camera-ready` (demo synthetic viewfinder + scrim chrome + Talk),
  `camera-listening`, `camera-thinking`, `camera-speaking`, `camera-question`, `camera-denied`,
  `camera-reconnecting`, `chat` (transcript + user bubble + agent prose), `chat-proposals`,
  `chat-question`, `chat-empty`, `chat-mode` (follow-me label active), `chat-provenance` (agent
  turn + "▣ Looked at frame · 14:03:12" chip, one expanded), `chat-frame-unclear` ("couldn't get
  a clear frame"), `camera-steady` (steadiness cue + "Moment pinned · 14:03:12"), `camera-fix`
  ("Glare — angle the paper away from the light"), `chat-correction` (hint line + `ESTIMATE`
  diagnosis + provenance chip with "Not right?"), `join` (+ fingerprint), `primer`,
  `sheet-camera`, `sheet-inbox`, `fatal`; landscape
  `camera-landscape`, `chat-landscape` (844×390). Filenames/bytes recorded in the build report; demo captures labelled
  synthetic; preview frame in demo is an illustration labelled as such (use the fake-media E2E
  for a real video track, not committed as a "live" screenshot).
- **E2E checks to add** (deterministic, offline loopback, fake camera/mic): default tab is Camera
  after join; primer shown before getUserMedia; "Not now" → Chat with camera off; Join via URL
  token and via 6-digit code; invalid code error; fingerprint block rendered when `fp` present;
  fake camera start → preview live, "Camera on" chip, SCF1 frames reach relay; **switch to Chat →
  camera WS still open and frames still increment**, chip persists, Chat tab dot; back to Camera
  → preview live; talk tap latch → `voice_start` + 3 audio chunks + `voice_stop` on tap; hold
  PTT ≥350 ms stops on release; barge-in while TTS → `interrupt` queued and playback stops;
  proposal Accept in Chat → buttons disabled, "waiting", exactly one `proposal_accept`, card
  remains Pending until state seq changes to accepted; `already_decided` / offline refusal inline
  with Retry; question chip tap → one `question_answer`; answered card collapse on state;
  follow-mode strip + Stop → stop intent and strip only clears on state; Mark frame tap → one
  `keyframe_mark` and "Frame marked · 14:03:12" only on ack; provenance chip renders only from
  published frame provenance and expands its two-line detail; unclear / evicted / ambiguous
  provenance renders the honest chip or question card and never a used-frame chip; steadiness cue
  appears only with a local motion proxy or published hint and never says "clear"; no
  offset/drift/sync numbers anywhere in visible DOM and no stored/replayed audio UI; sensor fix
  hint renders only from published diagnostics, respects caption lower-line priority, clears on
  resolved/next Talk-down and blocks nothing; "Not right?" visible only on frame-provenance turns,
  sets the correction context strip and the next turn carries the anchor; diagnosis shows the
  `ESTIMATE` kicker; no rating widget or raw quality scores; `device_revoked` →
  terminal screen, capture stopped, no reconnect timer; socket close → "Reconnecting…", capture
  stopped, readable last-known transcript; camera WS close with interface open → degraded copy
  and recovery; `visibilitychange` hidden stops tracks/TTS, return shows Resume and does not
  auto-start; 390×844 and 844×390 and 320×568 no horizontal overflow; 200% text zoom no clipped
  controls; reduced-motion emulation removes transforms; computed input font-size ≥16 px; focus
  order/aria labels; zero uncaught exceptions; `node --check` on extracted script; no external
  requests observed. Add as new/updated test files only — follow the frozen-oracle procedure in
  `AGENTS.md` (do not edit existing oracle checks in the product diff).
- **Real-device checks still required (not provable in headless Chrome)**: iOS Safari + Android
  Chrome on real WiFi; self-signed certificate warning + fingerprint comparison; camera/mic
  permission grant, deny, re-prompt and OS "use by another app"; rear/front switch and torch
  capability/behavior; audio autoplay unlock for TTS and echo/barge-in feel; PCM/WebM mic
  encoding; safe areas/notch/home indicator; `100dvh` with URL bar and OS keyboard resize/scroll;
  backgrounding/lock-screen capture teardown and resume; WiFi latency/throughput, frame drops and
  thermal/battery over 10+ min; rotation mid-stream; 120 Hz touch feel; VoiceOver/TalkBack;
  real relay/bridge/agent with ASR/TTS and rolling-buffer markers end to end.

## 10. Phasing (design-compatible)

- **P0 — two-tab redesign (this memo)**: shell, Camera default, join/primer, status resolver,
  caption peek (honest fallback), talk/barge-in/mark (capability-gated), Camera sheet, Chat
  transcript + composer + inline proposals + error sheet + empty state, demo states, screenshots
  and E2E over the existing `scarpa.phone/1` protocol.
- **P1 — agent-in-the-loop**: protocol additions (questions, partial transcript, modes, undoable
  edits, marker capability, frame provenance, momentary/steadiness + sensor fix hints,
  correction-turn anchor, capture-time timestamps + word timing), voice-first Q&A on
  Camera/Chat, follow-me/any-mode strip, ASR/TTS wired, deictic "look at this here" frames with
  provenance chips and unclear/moment states, sensor-driven recapture hints and the "that's not
  what I drew" diagnosis loop.
- **P2 — former View**: aligned plan/proposal overlay on the Camera viewfinder once paper pose
  exists (still no tab), optional installed-PWA/native polish.

## 11. Open questions for the principal (with recommended defaults)

1. **Where does the agent's voice come out** — phone speaker, desktop, or both? Default
   recommended: phone speaker while this phone is the active interface; desktop speaks too
   unless its relay window is muted (needs one owner to avoid double audio/echo).
2. **Camera streaming while on Chat**: keep streaming (recommended, persistent chip + one-tap
   stop) or stop on leaving Camera to save battery/for privacy? If stop, Chat's header chip
   becomes "Camera off" and return needs Resume.
3. **Voice acceptance of proposals**: confirm that a spoken "accept/ok" must never accept by
   itself (recommended: tap-only Accept; voice may scroll/focus the card). If you want
   hands-free confirmation, specify a deliberate hold-to-confirm and its copy.
4. **Question card answers**: are up to 4 suggested chips + "Other…" always right for scale/
   material/annotation questions, and should a singular pending question dock on Camera (kept
   minimal) or only live in Chat?
5. **Keyframe marker & deictic frames**: is a manual shutter the primary highlight, or should
   speech alone ("look at this here", "mark this") drive extraction? Recommend speech-first with
   the capability-gated shutter for explicit moments; every answer that used frames shows the
   provenance chip "Looked at frame · 14:03:12". Should the provenance chip stay metadata-only
   first, or tap-open a thumbnail of the frame the agent saw (requires a desktop-published
   thumbnail)? Recommend metadata-only first.
6. **After an edit is accepted**, do you want a one-tap Undo on the accepted card when the
   desktop marks the edit undoable (new audited intent), or corrections only via chat/voice?
   Recommend the one-tap Undo behind the capability gate.
7. **Auto-start camera on later opens** once permission is granted (recommended yes, default
   Camera with always-visible indicators) — or show the primer every time?
8. **Pairing**: keep 6-digit code + token fallback alongside QR (recommended yes), and should
   the Join screen show the full SHA-256 fingerprint by default or only on "Show fingerprint"?
9. **"Not right?" feedback affordance**: show it only on turns that used camera frames / paper
   readings (recommended: quiet, contextual, anchored) or on every agent answer (more
   discoverable, more clutter)? Plain "that's not what I drew" works in both cases.

## North-star and limits

North-star: consulted — every visible state claims only what is measured/published (local
"Camera on"/"Mic on" vs desktop "Sensing"/calibration; no fabricated captions; proposals stay
Pending until desktop state; capability-gated Mark/Undo; typed refusals for missing camera/
markers; frames-used provenance is rendered only from desktop-published data and an unclear or
evicted moment is admitted, never replaced silently; sensor fix prompts are surfaced only as
hints from desktop diagnostics and the agent's self-diagnosis is labelled `ESTIMATE`, never a
fact) (what an output claims / defaults that could overstate knowledge / what an interface
offers). Estimated/proposed vs proven: layout px, copy and state rules are proposals grounded
in the read code; OpenCode findings are verified from its docs/site (not screenshots); no real
device run was performed in this design round.
