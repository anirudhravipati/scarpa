# Desktop UX — the relay window inside Scarpa, detachable, and the agent's desktop home

Role: desktop UX designer. Date: 2027-01-01. Design-only (no product code touched). Status: proposal. Evidence labels: **proven** (read in code) · **estimated** · **proposed**.

Read: `_brief.md`, `_addendum-agent-follow-me.md`, `_addendum-av-sync.md`, `_addendum-visual-sensors.md`, `PRODUCT.md`, `DESIGN.md`, `docs/north-star.md`, `ui-plan.md`, `phone-interface.md`, `relay.md`, `phase2-bridge.md`, `relay-phone-build.md`, `loop/ui/src/{main,shell,window_chrome,theme,prefs,commands}.rs`, `loop/ui/screenshots/*.png`, `loop/relay/src/{state,registry}.rs`, gpui 0.3.0 source (`C:\Users\ravip\.cargo\registry\src\…\gpui-0.3.0\src`). Impeccable context ran (no surface brief; PRODUCT.md platform field warning is pre-existing, not edited). As a subagent with no question tool, the brief settled open choices; questions are listed at the end. Mode: **Operate**.

## 1. Recommendation (short)

1. **Default home: a right-hand Relay rail docked beside the drawing** (`[drawing | RELAY 336 px | palettes 288 px]`), openable/collapsible (`34 px` strip), hidden by Clean Screen, with a persistent **`RELAY` chip in the status bar** as the entry point. Not a fifth entry in the scrolling palette column (too narrow, scrolls away, no room for the paper feed).
2. **Detach is an explicit verb, not drag-tear-off**: `Detach` in the rail header / `RELAY DETACH` opens one ordinary native gpui window (default 420×640, min 360×480) that renders the **same shared `RelaySession` entity**; `Dock` / `RELAY DOCK` / the detached window's X returns it to the rail. Window chrome, relay service and session are independent: closing windows never stops the relay; only `RELAY STOP` or quitting Scarpa does.
3. **Content: vital signs first, detail on demand.** Header state chip → agent banner (word + one-line activity) → paper feed (latest frame, sensing, calibration, fps) → mic level + turn state → the one active question → **frames the agent looked at** (thumbnail + timestamp/utterance chip + sync honesty) → last 2 transcript turns + inline answer → proposal/error counts (jump to main) → retention line. Pairing QR collapses to one row once a phone is paired; devices/transcript/pairing expand in the detached window. Honest empty/degraded/error states everywhere; no dead buttons.
4. **The relay surface is also the desktop home of the general agent conversation** (addendum): status banner, question card, conversation, composer — one shared projection also shown on the phone and in the main app (question card in Proposals palette, `/` intent in the command line). **No follow-me-specific UI or script**: any agent activity uses generic `activity` text, any session label is shown verbatim.
5. **Providers live in Preferences → Agent** (new sections, replacing the honest "later slices" placeholder only when real): connections, auth/token status (never the secret), model choice with honest capability chips, test connection, and a plain-language cloud-pixel disclosure.
6. **Plan view stays quiet**: paper-derived work is ordinary `PROPOSED` ghosts + batched proposal cards; the viewport gains at most one thin `LIVE paper → plan · n proposed` chip; no new overlays.

## 2. Proven platform facts (gpui 0.3.0) and what they force

- `App::open_window(WindowOptions, |window, cx| Entity<V>) -> Task<anyhow::Result<WindowHandle<V>>>` exists and is async (`app.rs:1768`); failure must be handled (typed echo + Error Inbox row, rail stays open). `WindowOptions` (`platform.rs:2829`) supports `window_bounds` (`Windowed` / `Maximized` / `Fullscreen`), `titlebar`, `focus`, `show`, `kind` (`Normal`, `PopUp`, `AnchoredPopup`, `Floating`, `WaylandLayer`), `is_resizable`, `is_minimizable`, `display_id`, `window_min_size`, `window_decorations`, `app_id`, `tabbing_identifier`. **No** `skip_taskbar`, owner/tool-window mode or always-on-top: a detached relay is a normal taskbar window (flag).
- Window identity/state: `cx.windows()`, `cx.window_stack()`, `cx.active_window()`, `cx.displays()`, `cx.primary_display()` (`app.rs:1714,1850`), `App::on_window_closed(|cx, id|)` (`app.rs:3132`); `WindowHandle::{update, read, read_with, entity, is_active}` and `AnyWindowHandle::downcast` (`window.rs:8417+`). Window methods used: `bounds()`, `viewport_size()`, `display(cx)`, `activate_window()`, `request_attention()`, `minimize_window()`, `remove_window()`, `on_window_should_close(cx, f)`, `set_window_title()`, `observe_window_visibility/display`, `cx.observe_window_bounds` (signatures at `window.rs:2965,3039,3530,3737,7660,7905`).
- **Displays**: `PlatformDisplay` exposes `id()`, `uuid()` (stable across restarts), `bounds()`, `visible_bounds()` (excludes taskbar/dock) (`platform.rs:681–716`). Geometry restore can therefore persist `uuid` + bounds and validate against `cx.displays()`.
- **Limits that shape the design**: (a) gpui has no docking or drag-tear-off system — the rail is hand-built flex like the palettes (`shell.rs:8506`), so detach/reattach is an explicit state change; (b) no API found to reposition an existing window (only initial `window_bounds` and `resize`), so a monitor unplug while detached is handled by close-and-reopen at clamped bounds; (c) `QuitMode::LastWindowClosed` (`main.rs:162`) means closing the main window while the detached window exists would leave Scarpa alive — the main window's close path must close the relay window and quit (unsaved-changes guard unchanged); (d) per-window native chrome is available — `window_chrome::apply_native_chrome(window, native_chrome(&theme))` operates on `&Window` (`window_chrome.rs:48`) and must be called from the relay window's first render and on theme change.
- **Images**: `Image::from_bytes(ImageFormat, Vec<u8>)` (`platform.rs:3682`) and `img(Arc<Image>)` (`elements/img.rs:118,212`) can render the phone's latest JPEG frame and a QR bitmap; the relay already owns QR generation (`qrcode 0.15`, `loop/relay/Cargo.toml:28`, `token::qr_payload_url` with `&fp=<cert sha>`). Do not re-implement QR in the UI; add a PNG/matrix accessor in the relay if `Image::from_bytes` needs PNG (currently only the `svg` feature is enabled — **proven**).
- **Current shell**: right palettes column 288 px, hand-built sections (`shell.rs:8506`); Preferences is a non-modal 580 px right-anchored overlay leaving the command dock visible (`shell.rs:9168+`, 9700–9740); status bar order ends `… Isolate · register · Theme · Preferences · Clean Screen` (`shell.rs:9743+`); shell is text-led — `loop/ui/assets/` holds fonts only, no SVG icon set; "Agent & relay" in Preferences is an honest placeholder with no controls (`shell.rs:9670–9681`).
- **Current relay/bridge**: `/api/status` exposes `pairing{token,code,ttl_ms,expires_in_ms,revoked, generation,code_locked,code_used}`, `urls`, `tls`, `sensing`, `devices[{id,name,role,connected, streaming,fps,resolution,format,last_frame_age_ms,frames_*,dropped_frames,audio_*}], frames{ring_count,ring_capacity,ring_bytes,ring_max_bytes,…}, config{fps,fps_cap,max_width,max_devices}`, `bind`, `port` (`state.rs:743–870`, `registry.rs:198`). **No battery, no rolling video buffer** (`relay.md:50`, ring is latest-N frames in memory). Phone page streams JPEG `SCF1` + `SCA1` audio; bridge publishes `scarpa.phone/1` (`agent{status}`, transcript, proposals, register, errors, camera, tts) but **is not wired into `scarpa-ui`** (phase2-bridge.md; no UI relay/bridge control).
- **Settings**: `scarpa.settings/1` parser reads known keys strictly and ignores unknown top-level keys (`prefs.rs:258–420`); settings must never hold API keys (`shell.rs:9678`). Window geometry is UI state — do **not** grow `scarpa.settings/1`; use a small shell-owned `scarpa.ui.windows/1` (proposed) in the app data dir.

## 3. Relay window: placement, detach, behaviour

### 3.1 Placement

- **Docked rail** inserted left of the 288 px palettes column, right of the drawing area: default width **336 px** (resizable 288–420 by a 4 px drag handle, persisted), header 24 px like palette headers (`RELAY` 10.5 px semibold + state chip + `Detach` + `–`), body 6 px gutters, scrolls vertically inside. Palettes keep the far-right edge (muscle memory preserved). Collapsed = 34 px strip showing a vertical `RELAY` label + state dot/word + agent state letter, click to expand. Clean Screen hides the rail; the status-bar chip remains so state is never hidden.
- **Status bar chip** placed after `Isolate Proposed`, before the register chip: `RELAY Off` / `RELAY Starting…` / `RELAY Ready · 0 dev` / `RELAY Live · 2 dev` / `RELAY Degraded` / `RELAY Error`; icon/word, never colour alone. Click toggles the rail (or activates the detached window if detached); aria: "Phone relay: Live, 2 devices. Click to open the relay panel (RELAY)." A second chip `Agent Off/Idle/Working/Asking 1/Proposing 2` sits next to it (addendum §4).
- **Ribbon**: no new ribbon buttons (no dead buttons; View/Output tabs unchanged). Command line and status chip are the entry points.

### 3.2 Detach / reattach state machine

`RelaySession` (new gpui `Entity`, owned at app/shell level, not by a view) holds relay status, pairing, devices, latest frame bitmap, mic level, buffer state, agent status/activity, question, transcript, counts, theme, plan name. Both views observe it; only one is rendered at a time.

| State | Trigger | Effect |
|---|---|---|
| `Docked{collapsed,width}` | default; `RELAY DOCK`; detached window X | Rail rendered; no relay window handle |
| `Detached` | `Detach` button in rail header; `RELAY DETACH` | Persist rail state; compute bounds; `cx.open_window` root `RelayWindow`; rail hidden; handle stored; focus relay window |
| `Detached` → open failed | `open_window` error | Stay docked; echo `RELAY: could not open relay window — <reason>`; add Error Inbox entry (source `relay`) |
| `Detached` → monitor lost | display uuid absent from `cx.displays()` | Close detached window, reopen at clamped bounds on active/primary display's `visible_bounds()` (session preserved) |
| Main close with detached open | main `on_window_should_close` + quit confirm | Close relay window (`remove_window`), then quit; relay stops with process (LastWindowClosed handled) |
| Quit / `RELAY STOP` | command or confirmed "Stop relay…" | Stop service; windows stay (docked/window shows `Off` state) |

- **Initial detached bounds**: 420×640 (min 360×480) at the right edge of the main window's display `visible_bounds()` minus 16 px gap, or the saved `relay_window` rect if its display `uuid` is still present and the rect intersects that display's `visible_bounds()`. Persist on close/reattach and debounced via `cx.observe_window_bounds`. Clamp is a pure function → unit-testable.
- **Title/chrome**: native titlebar, `TitlebarOptions{title: Some("Scarpa — Relay")}`, Server decorations, `app_id: Some("scarpa-ui")`, `window_min_size: 360×480`, `is_resizable: true`, `focus: true`. DWM caption follows theme via `apply_native_chrome`. On Linux CSD fallback, render the existing 32 px CSD bar (`render_csd_titlebar`) inside the relay window too. Stable title (no animated state in OS chrome; state lives in the header).
- **Close button semantics**: detached X = **re-dock** (via `on_window_should_close` returning true after setting dock state / closing), relay keeps running; never hides an orphan window. Minimise behaves natively. Open question Q2 asks whether the principal prefers hide-in-place.
- **While detached**: plan/theme changes propagate through `RelaySession` (both windows re-render; relay window re-applies native chrome; plan line and proposal/error counts switch to the new plan). Agent session binding to a plan is architecture's call; UI shows `Session bound to <plan>` when the session's plan differs from the open plan. Main-window `Review in Scarpa →` calls `activate_window()` on the main handle and selects the palette.
- **Geometry persistence** (`scarpa.ui.windows/1` proposed): `{schema, relay:{mode:"docked"|"detached", collapsed, dock_width, window:{x,y,w,h,display_uuid}}}`; corrupt/missing → defaults, one warning in Error Inbox; never in settings, never secrets.

### 3.3 Content and hierarchy

Compact "vital signs" (always in the rail): header chip · agent banner (word + activity) · paper feed with overlays · mic meter + turn state · active question card (when any) · counts row. Expandable/detached detail: pairing card (when not paired or disclosed) · device rows · conversation (last 2 docked / scrollable detached) · retention row · stop relay. The detached window adds no new information types, only room and history.

Wireframes (marks like `● ? ▮` are annotation only; implement with authored SVG/rects, not font glyphs, and text labels beside colour):

```
A. Main window (dark, docked, live)          [drawing | RELAY 336 | palettes 288 unchanged]
┌ native title: Scarpa — hana-house.scarpa ───────────────────────────────────────────────────────┐
│ QAT · ribbon (unchanged)                                                                        │
├─────────────────────────────────────────┬──────────────────────────────┬───────────────────────┤
│                                         │ RELAY [● Live] 2 dev  [Detach] [–]                   │
│  DRAWING (ghosts dashed purple)         │ hana-house.scarpa · TLS self-signed · LAN only       │
│                                         │ ┌ ◉ Listening — "Holding for your answer" ─────────┐│
│  [LIVE paper → plan · 12 proposed]◂     │ └───────────────────────────────────────────────────┘│ status banner
│                                         │ ┌──────────── paper feed 320×180 ──────────────────┐ │
│                                         │ │ [● SENSING]                     1280×720 · 12 fps │ │
│                                         │ │            (latest JPEG frame)                    │ │
│                                         │ │ Calibration: unclaimed                 0.3 s ago  │ │
│                                         │ └───────────────────────────────────────────────────┘ │
│                                         │ Mic ▮▮▮▮▮▮▯▯▯▯ listening · phone-back        [Mute]  │
│                                         │ ? What scale is this sketch?   [frame 00:12:04]      │
│                                         │   [1:100] [1:50] [1:20] [Other…]            [Skip]   │
│                                         │ Agent  I can trace walls A–D; scale first.           │
│                                         │ You · phone  Make this plan as I draw.               │
│                                         │ [ Ask or answer…                                ]⏎  │
│                                         │ Proposals 12 pending · Errors 0 err · 1 warn         │
│                                         │ Video: latest frames only (ring 8 · 1.2 MB)          │
├─────────────────────────────────────────┴──────────────────────────────┴───────────────────────┤
│ Command: RELAY ▸ …                                                                              │
├ 360.000, 43.500 mm · Model · … · REG … · [RELAY Live · 2 dev] [Agent Asking] · Theme · Prefs · Clean ┤
└─────────────────────────────────────────────────────────────────────────────────────────────────┘

B. Detached window 420×640 (native title "Scarpa — Relay" + DWM chrome)
┌────────────────────────────────────────────────────────────────────┐
│ [● Live] 2 devices · hana-house.scarpa            [Dock] [Stop relay…] │
│ ┌ ◉ Listening — "Holding for your answer" ───────────────────────┐ │
│ └─────────────────────────────────────────────────────────────────┘ │
│ ┌──────────────── paper feed (width-driven 16:9) ────────────────┐ │
│ │ [● SENSING]                       1280×720 · 12 fps · 0 drops  │ │
│ │ Calibration: unclaimed                               0.3 s ago │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│ Mic ▮▮▮▮▮▮▯▯▯▯ listening · phone-back (camera, mic, interface) [Mute] │
│ ? What scale is this sketch? [frame 00:12:04] [1:100] [1:50] [Other…]│
│ ── Conversation (scroll) ─────────────────────────────────────────  │
│ You · phone   Make this plan as I draw.                             │
│ Agent         I can trace walls A–D. What scale is this sketch?     │
│ Agent         Proposal p-12 · 4 walls · pending   [Review in Scarpa]│
│ ── Looked at ──────────────────────────────────────────────────────  │
│ [thumb 00:12:04] "look at this here" · looking → frame 00:12:04.2   │
│ Sync ±120 ms (est.) · 1 utterance · audio discarded after transcript │
│ [ Ask, answer, or request a change…                          ] [Send]│
│ [Stop run]                                                          │
│ Pairing ▸   Devices ▸   Video: latest frames only · ring 8 · 1.2 MB │
└────────────────────────────────────────────────────────────────────┘

C. Collapsed rail (34 px): vertical "RELAY" · state word rotated/stacked · agent glyph; click expands.
```

### 3.4 States and honesty rules

| State | Where shown | Exact honest content |
|---|---|---|
| Off | chip + rail body | `Relay off — no listening socket. [Start relay]`; no QR, no fake URL |
| Starting | chip + body | `Starting relay…` (text row, skeleton rows for devices; no centred spinner) |
| Ready, no phone | pairing card foreground | QR + code + abbreviated URL + fingerprint + 3 steps; devices `No phone connected` |
| Phone connected | device rows + feed | roles/fps/res/last-frame age from `/api/status`; `Battery: not reported` only in device detail/aria — no gauge |
| Streaming | feed overlay | `SENSING` (success dot + word) when `sensing` true; `NOT SENSING` otherwise; calibration word `known` / `unclaimed` / `not claimed` |
| Mic active / listening | banner + meter | solid accent banner `Listening`; meter from real audio level; `Mic muted` when desktop mute on; no level if no audio |
| Agent thinking/speaking | banner | `Thinking` info tile / `Speaking` solid primary; from published `agent.status`, never inferred |
| Degraded | banner/device row | `Frames stale — 6.1 s since last frame`; `12 dropped frames`; warning colour + word |
| Revoked / rotated | body notice | `Pairing rotated — 1 phone disconnected. Scan the new QR.`; revoked device gone from list |
| Error | body error card | typed relay error text (`scarpa-relay for <path>: <reason>` or bind/TLS message), `Copy error`, `Retry`; mirrored to Error Inbox |
| Agent not connected | banner | `Agent: no session — relay only. Start an agent session to talk to it.` |
| Buffer | retention row | Today **proven** only ring memory: `Video: latest frames only — not recorded (ring 8 · 1.2 MB)`, `Clear` only if ring exists. Rolling buffer copy only when state reports it: `Past 20 min buffered locally · ~312 MB (estimate)`; never claim minutes otherwise |
| A/V sync | look-at strip meta line | `Sync ±120 ms (estimate)` only when the host publishes an estimate; else `Sync: not measured`; never "synced" without a number from the host. Moment evicted/absent: `Frame at 00:12:04 not available — moment not buffered` (no silent later-frame substitution) |
| Looked-at frame | thumb + chip | Latest frame the agent actually pulled via `frames.resolve`: 64×36 thumb (detached) / 48×27 (rail), mono chip `frame 00:12:04 · "look at this here"`, turn/utterance ref; multiple → up to 3 thumbs + `+n`; clicking opens the contact sheet / focuses main if a linked proposal exists |

### 3.4a Deictic "look at this here": provenance, sync and ambiguity (addendum 3)

- The relay surface never guesses which moment mattered; it **renders the host's frame provenance**: every agent `look_at` / `frames.resolve` result names `{frame_id(s), session_t_ms, utterance text + word anchor (if any), pre/post-roll, capture_ts_us}`; the UI shows the selected frame(s) as thumbnails on the look-at strip and inside the transcript turn that used them (`looked at frame 00:12:04.2 · "this corner"`). No frame shown as "looked at" that the host did not record.
- **Sync/stream status is shown, not implied**: the look-at strip meta line carries the host's sync estimate (`±120 ms (estimate)`) or `not measured`; the paper feed overlay shows frame age and fps as today. Audio is not stored in the UI: the strip says `audio discarded after transcript` only when the host says so; nothing in the desktop UI keeps audio.
- **Ambiguity is asked, not resolved silently**: when `frames.resolve` returns multiple candidates, the host publishes a `question` with `options: [{label, frame{thumb, session_t_ms, utterance}}]` and `kind:"which_frame"`. The shared `QuestionCard` renders a **candidate frame picker** — 2–4 thumbnails, each with a mono timestamp and the triggering phrase, selectable by click or number key (`1`–`4`), plus `None of these — describe it` and `Skip`. Answer sends the chosen frame id; the picker renders only from published candidates; if none/evicted, copy says so.
- **Rail vs detached**: rail look-at strip is one line + latest thumb (or `Looking…` while a resolve is pending); detached window shows the strip with up to 3 thumbs, the candidate picker is inline in the question card on both surfaces and on the phone (phone-ux owns its layout).

### 3.4b Sensor diagnostics, derived views and agent sensor-gap requests (addendum 4)

- **One quality line, detail on demand.** Under the paper feed a single 10 px mono line appears only when a sensor metric is degraded (`Quality: glare 62% · suggested: tilt paper away from window` — words, warning colour); clean state shows nothing. Clicking it (or `Sensor ▸` in the detached window) opens a plain diagnostics list: sharpness/motion blur, exposure/glare, occlusion (hand/pencil), paper-quad confidence, effective dpi, calibration (`known`/`unclaimed`), drift — each with value, `estimated` label where applicable, and the deterministic suggested fix. All local Rust sensor output from the host; the UI never computes or invents a metric.
- **Looked-at derived views carry provenance.** When the agent looked through a sensor tool (crop/zoom, rectify, filter/enhance, OCR, line detection), the look-at strip and transcript show a `Derived view` chip beside the frame chip — e.g. `frame 00:12:04 · crop ×2 + contrast` — and expanding the thumb toggles **Original / Looked-at view** with a mono provenance line `scarpa-sense crop/contrast · source frame 00:12:04.2 · derived view for the model, not a measurement`. OCR text shown in a detail is labelled `OCR observation (estimate) — not a measurement`; overlays never replace the frame. If a derivation fails or is refused, show the typed refusal, never the raw frame presented as the crop.
- **Agent sensor-gap requests and self-diagnosis stay in existing surfaces, not new chrome.** (a) "Tools the agent wished for" (`sensor_request`: tool, task, why, frame ref, `unavailable`/`coverage`/`quality`, model capability missed) and (b) diagnosis records after user feedback ("not up to the mark") are host records labelled **estimate**, stored locally/audited, and surfaced as **Error Inbox rows** with source `agent · sensor request` or `agent · diagnosis`, status word `not claimed` / `unsupported`, affected frame ref, plus a `wishlist` count — filterable like any inbox row, never toasts. In the relay surface they appear only as a compact `Diagnosis` row under the look-at strip when a diagnosis is fresh: likely cause word (`image quality` / `sensor coverage` / `calibration or scale` / `ambiguity` / `model limitation`, marked `estimate`) + one suggested action button that the host actually supports (`Retry with crop` · `Retry with contrast` · `Re-capture: glare` · `Ask: scale` · `Dismiss`), otherwise `Copy report`. Never a second notification system.
- **Local-only, honest, no telemetry.** Diagnostics, wishlist and diagnosis records live in local files/audit; Preferences → Agent shows a one-line `Sensor requests & diagnostics: N local records · never sent` with `Open Error Inbox` and `Copy report` (no upload control; nothing automatic). Cloud disclosure gains "derived views (crops, filters, rectified frames) are built on this PC; only views the agent selects are sent under the same frames consent".

### 3.5 Visual system

- **Tokens** (`theme.rs`): rail bg `panel`, header `panel_raised`/`chrome`, keylines `border`; banner states — idle neutral `panel_raised` + ink; thinking `info` tinted tile + ink; listening **solid `accent`** with contrast-correct label (dark: `#1a1b26` on `#ff9e64`; light: white on `#d20f39` — phone build uses the same pairing, `relay-phone-build.md:142`); speaking solid `primary` using the action-safe label (light: `#4e5fd6` + white; dark: `#1a1b26` on `#7aa2f7`); proposing/asking `warning` tile; error `error`; sensing `success` dot + word. Reuse `ui_btn`/`BtnKind` (`shell.rs:6233–6282`), `prefs_section`, `small_note`, `panel_title`, and `focus_ring` — no new button shape.
- **Type**: IBM Plex Sans 400/500/600 (11–12 px body, 10.5 px semibold panel title, 15 px question text); IBM Plex Mono 400/600 for code, URL, fingerprint, fps/res, timers, seqs, tabular numerals (pairing code 22 px semibold, grouped `482 913`). No display fonts.
- **Icons**: the shipped shell is text-led (no SVG assets **proven**). Keep relay text-first; add a tiny authored SVG set (24 viewBox, 1.8 px stroke, round caps) in `loop/ui/assets/icons/` for: `relay` (signal arcs), `camera`, `mic`, `mic-off`, `phone`, `detach` (pop-out), `dock`, `question`, `buffer`, `rotate`, `copy`, `warn`. No emoji, no exotic Unicode glyphs.
- **QR**: fixed dark modules `#1B222A` on white `#FBFAF7` card, 16 px quiet zone, ~120 px in rail / 160 px detached, 2 px border; never tinted/inverted by theme. `aria_label`: "Pairing QR code — scan with the phone camera on the same Wi-Fi."
- **Paper feed**: 16:9, bg `canvas`, 1 px `border`, radius 4 px; overlays are 18 px chips with translucent `#1B222A` (fixed, because over arbitrary video) + white text, never colour-only. Empty plate: authored sheet-outline glyph on `paper_sheet`, copy "No camera frames yet — open the camera on the phone" and "Join to see the paper feed".
- **Motion**: 150–180 ms colour/banner transitions only; no pulsing live dot, no page-load motion; reduced motion → instant (`DESIGN.md` motion rules).
- **Accessibility**: rail participates in `kb_focus` order when docked (after palette headers, before command line); detached window has its own focus order starting on the primary action (Start / question options / composer). Roles: rail `Group` aria "Relay"; buttons `Button` with full labels; meter exposes "Microphone input level, N percent" or "muted"; question card `Group` with question text and options as buttons; live status changes update aria labels (no reliance on colour); contrast verified for every new solid pairing (unit test like `theme.rs:259`).

### 3.6 Commands (keyboard-first parity; register in `commands.rs` + same handler as buttons)

| Command | Alias | Action |
|---|---|---|
| `RELAY` | `RLY` | Toggle rail; if detached, activate relay window |
| `RELAY START` / `RELAY STOP` | | Start / stop relay service (`STOP` confirms if devices connected) |
| `RELAY DETACH` / `RELAY DOCK` | `RELAY WINDOW` / `RELAY PANEL` | Move surface between rail and window |
| `RELAY PAIR` | | Focus/expand pairing card |
| `RELAY PAIR NEW` | | Rotate token + code (confirms if devices connected); revokes old links |
| `RELAY REVOKE <id\|all>` | | Revoke device(s) |
| `RELAY MIC MUTE` / `UNMUTE` | | Only present once relay supports desktop mute |
| `RELAY BUFFER CLEAR` | | Only present once a buffer exists |
| `AGENT` / `ASK` | | Focus conversation (relay rail reply / detached composer); `/` in command line stays the request mode |

Optional shortcuts (proposed, verify keymap): `Ctrl+Alt+R` relay panel, `Ctrl+Alt+D` detach. Errors typed (`RELAY: …`) echoed inline and, where persistent, added to Error Inbox (source `relay`).

### 3.7 First-run flow and Preferences

- **No auto-start at launch by default** (`proposed`): no listening socket without a user action. Shell launches as today (`main.rs:170–214`); status bar shows `RELAY Off`. Clicking the chip opens the rail with one primary `Start relay`; `RELAY START` does the same. On start: `Starting relay…` → pairing card with QR/code/URL/fingerprint and three steps: "1 Scan with your phone camera (same Wi‑Fi). 2 Accept the local certificate once — it is self-signed for this computer. 3 Allow camera and microphone." No modal; no downloads; no phone PII pre-filled.
- **Safe display**: QR payload is the relay's `https://<lan-ip>:<port>/join?token=…&fp=<sha256>`; URL row is abbreviated `https://192.168.1.24:47653/join?token=••••` with `Copy link` (copies full URL; inline "Copied" for 2 s, no toast); pairing code shown large; fingerprint shown truncated `3f9a c1d2 8e4b … 7b1e` with `Show full` (two mono lines) and `Copy fingerprint` (64 lowercase hex); token never placed in the OS title, echo history or Error Inbox. Controls exist only from loopback-sourced status data (relay hides secrets from non-loopback; `server.rs:68`).
- **Preferences** (`Ctrl+,` overlay): replace the placeholder with two real sections once wired — **Relay & phone** (status line, `Open relay panel`, "Start relay when Scarpa opens" toggle default off, "Relay panel: Docked right / Detached window" default docked) and **Agent** (§4.3). Until a backend capability exists the control is absent, not greyed (`ui-plan.md:29`). Relay panel itself remains the primary control surface (no duplicate stop/pair buttons in Preferences).
- **Installer/launch feel** (coordinate with installer memo, no process internals): one `Scarpa` entry, one process family, relay shipped inside the suite and surfaced as "Phone relay — part of Scarpa" in Preferences/About; no separate relay app, tray icon or Start-menu entry.

## 4. Addendum — general agent intern, questions, live paper→plan, providers

**Scope rule (binding):** the UI hosts a *general* architecture-intern agent — questions, checks, explanations, options, clarifications, plan edits, imports. "Follow me" is one long-running stress case, not a mode or script. No follow-me strings, buttons or hard-coded state machine; if the host publishes a session label it is displayed verbatim as data.

### 4.1 Conversation and questions (one projection, three surfaces)

- **Shared projection** (from bridge/agent host, `proposed` schema additions): `agent{id,name, status: idle|listening|thinking|working|asking|proposing|speaking|error, activity?: short text}`; `question{id, text, options:[{id,label}], allow_free_text, blocking, context:{kind:"frame"|"proposal"|"selection"|"plan", label, ref}, created_seq}` (oldest blocking shown; count of others); `transcript[]` turns with `{role, source:"desktop"|"phone"|"system", text, streaming?:bool, refs[]}`.
- **Relay rail (docked)**: banner + the active **question card** + last 2 turns + inline `Ask or answer…` field (placeholder becomes `Answer the agent…` while a question is active). Pressing an option chip or Enter sends the typed answer for that question id.
- **Detached relay window**: full conversation (scroll, mono seq/time, `via phone` source chip), option chips, frame/proposal/selection ref chips that call `activate_window()` on the main window and focus the referenced object when it exists (else plain text, no fake link), `Stop run` / `Stop speaking`, and proposal chips (`Proposal p-12 · 4 walls · pending  [Review in Scarpa →]`).
- **Main app**: the command line remains the spine (`/ request` or `ASK`; replies echo there and open the rail on `AGENT`). A blocking question adds a **single non-modal card at the top of the Proposals palette** (same component) with options, inline answer and `Skip`; it never floats over the drawing or steals focus from typing. Proposal accept/reject stays where the ghost is visible (Proposals palette) and on the phone; the relay window only jumps there. First decision wins via proposal id; desktop remains authority.
- **Question card anatomy**: agent name (10 px) + `Question` label; question text (15 px, ≤ 3 lines); context chip (mono, e.g. `frame 00:12:04`, `sketch`, `e129`); option buttons (existing Small button shape) when structured; for `kind:"which_frame"` the options are thumbnail choices with timestamp + triggering phrase (§3.4a); `Other…` reveals the inline field; `Skip` defers (counted, agent status stops saying "Waiting for your answer" only when host says so). Answered questions collapse to a one-line transcript turn. While a deictic resolve is pending the agent banner shows `Looking at the paper…` (host activity), never a guessed region.
- **No clutter**: at most one question card per surface at a time; one status chip for relay and one for agent; no toasts; errors go to Error Inbox with a count chip; transcript is 2 lines docked; pairing collapses after the first device; no agent panel added to the drawing shell.

### 4.2 Live paper → plan in the plan view

- Paper-derived geometry enters as **ordinary `PROPOSED` entities** — fixed purple dashed ghost (`proposed_ink` `#A78BFA` dark / `#7C3AED` light; `#5B21B6` on paper sheets), counted in the register chip, never issued until accepted; existing `Isolate Proposed` inspects them.
- Long-running or incremental paper work (the follow-me stress case) is presented as a **proposal batch** published by the host (e.g. `p-12 · 12 proposed · 3 waiting`), not one card per stroke: Proposals palette shows one batch card with expandable child rows, each accept an undoable named edit; accept-all disabled until items are confirmed. The UI does not accumulate local ghost state outside published proposals.
- **Viewport indicator**: one thin chip in the top-right of the drawing area (inside the viewport overlay layer, never covering geometry): `● LIVE paper → plan · 12 proposed` (accent left keyline, 11 px) only while a live paper session is active; clicking opens the relay rail / Proposals. When no live session: absent. Status chip mirrors the state. No crosshair changes, no overlay panels, no auto-zoom.
- **Agent activity** shown as word + host-provided `activity` (e.g. "Reviewing Ground floor", "Drafting 4 walls from paper frame 00:12:04", "Waiting for your answer"); if host has none, show the status word only — never invent narration.

### 4.3 Preferences → Agent (providers, token status, model, cloud disclosure)

Replace the "Agent & relay" placeholder with real controls as each capability lands (absent until real). Layout inside the existing Preferences overlay (580 px, `prefs_section` rows):

```
Agent
  Connection  [Vercel AI Gateway ▾]  https://ai-gateway.vercel.sh/v1     [Edit] [Remove] [+ Add]
  Auth        env AI_GATEWAY_API_KEY · present                          [Recheck]
              (or) OIDC VERCEL_OIDC_TOKEN · expires in 42 min           [Recheck]
              never shows the key value · "Set it in your environment; Scarpa reads it per request."
  Model       [anthropic/claude-… ▾] or typed id [____________]  Tools ✓  Vision ✓  Streaming ✓
              Context 200k  ·  chips only when reported; unknown = "not checked"
  Cloud       Requests leave this PC to ai-gateway.vercel.sh: your messages, plan context (names,
              layers, selection, register) and paper frames the agent selects. Audio is not sent
              unless voice-to-cloud is enabled. [Frames: ask each session ▾]  (off · ask · always)
  [Test connection]  Connected · 210 ms · model responded      (typed failure row, no secret)
[ ] Offer local-only mode (agent off; no cloud requests)
```

- **Connections**: profile rows for OpenAI-compatible, Anthropic, OpenRouter, Fireworks, Vercel AI Gateway and custom base URL; each = label, kind, base URL host (mono), model, auth method (`env` key, OIDC bearer, BYOK/token pass). Secrets never displayed, never written to `scarpa.settings/1`, agent specs or logs (existing rule `provider.rs:5`); only the env var name, presence and expiry are shown. Vercel wording: principal said "versal token pass" — treat as **Vercel AI Gateway** (API-key env, `VERCEL_OIDC_TOKEN` OIDC bearer, request-scoped BYOK); flag ambiguity, do not print "versal".
- **Token status copy**: `present` / `missing — set <ENV> in your environment` / `expired 3 min ago` / `expires in 42 min` (OIDC) / `not checked`. No "Connected" claim without a real test call.
- **Model choice**: picker from discovery when available, typed id fallback; capability chips drive honest warnings: no `Vision` → "This model reports no image input — paper frames will not be sent"; no `Tools` → "This model reports no tool calls — it can answer but cannot propose plan edits". Never fake capabilities; architecture supplies detection results.
- **Cloud disclosure**: plain sentence naming host and exactly what leaves the machine (text, plan context, selected frames as images; audio only if enabled); frames consent (`off|ask|always`) shown as state; local-only option always visible. The relay/agent banner shows a small `Cloud · <host>` tag whenever a cloud provider is active so the room always knows.
- **Test connection**: typed inline result row (latency, model responded) or typed error (host, HTTP status, no key material); bounded, cancellable; mirrored to Error Inbox on failure.

### 4.4 Data the UI needs from architecture (no process internals)

Relay: status JSON as-is + optional `muted` and buffer state `{enabled, window_min, bytes, max_bytes}` + QR PNG/matrix accessor. Sensor/agent host: frame quality metrics `{sharpness, blur, glare, occlusion, quad_confidence, dpi, calibration, drift, suggested_fix}` (all optional, labelled estimated by the host), derived-view provenance `{tool, params, source_frame_id, source_t_ms, derived:true, ocr?:[{text, confidence}]}`, `sensor_request`/`diagnosis` records `{id, kind, tool, cause, estimate:true, frame_ref, suggested_actions[], model_capability_missed?, created_seq}`, and retry actions the host executes (crop/contrast/re-capture/ask). Bridge/agent host: extended `agent.status` + `activity`, `question` object (incl. `kind:"which_frame"` options with frame thumbs/timestamps), transcript `source/streaming/refs`, `look_at` provenance `{frames[{frame_id, session_t_ms, capture_ts_us, thumb_ref, utterance}], anchor, pre/post_roll_ms, candidates, evicted:bool}`, sync state `{estimate_ms?, measured:bool, audio_retained:false}`, proposal batches, session–plan binding, provider status `{profile, base_url_host, auth{kind, env_name, present, expires_at_ms}, model, capabilities{tools, vision, streaming, context}, cloud{host}, last_check}`, and a supervisor handle so the UI can start/stop/query relay and bridge with typed errors. All UI state above must be renderable from fixture JSON for offline goldens.

## 5. Direction contract

- **THESIS**: the relay is Scarpa's instrument panel, not a sidecar — a right-hand rail of live vital signs (paper feed, voice, agent state, one question) that tears off into its own window without losing state, and never claims a frame, a voice, a model or a buffer before it is real.
- **OWN-WORLD**: Tokyonight dark / Catppuccin light tokens, IBM Plex Sans/Mono, keyline cards radius 4 px, 10.5 px semibold panel titles, one loud state banner (listening accent, speaking primary, asking warning), fixed purple dashed PROPOSED ghost, register chip, fixed black-on-white QR card, text-led controls with a small authored stroke-icon set.
- **STORY**: start relay from the status bar → pair with QR → see paper feed, mic level, what the agent is doing and answer its question in a line → detach to a second monitor while drafting → agent proposals stay ghosts in the plan; cloud only with explicit disclosure.
- **FIRST VIEWPORT** (docked, off → ready): `RELAY` header with `Start relay`; pairing card (QR, code, abbreviated URL, fingerprint, 3 steps); empty paper plate; `Agent: no session`.
- **FORM**: Operate; text-led; keyboard-first with command parity; vital signs pinned, detail collapsible or in the detached window; no chat-app chrome, no modal-first flow, no decorative motion.
- **FINISH**: deterministic goldens dark/light for every state + detached window + Preferences Agent; measured contrasts; focus-path and window-lifecycle gpui tests; detector run on changed targets.

## 6. Component inventory (new, gpui)

`RelaySession` (shared entity) · `RelayRail` (docked panel, resize, collapse) · `RelayWindow` (root view) · `RelayHeader`/`RelayStateChip` · `AgentStatusBanner` (reused in rail, window, plans) · `CameraPreview` (frame image/empty plate + overlay chips) · `MicLevelMeter` · `PairingCard` (QR, code, URL, fingerprint, TTL, rotate, lock/used states) · `DeviceList`/`DeviceRow` · `RetentionRow` · `QuestionCard` (shared with Proposals palette) · `FrameThumbChip` / `LookedAtStrip` (frame provenance + sync line) · `DerivedViewToggle` (original/looked-at + provenance line) · `QualityLine` / `SensorDiagnosticsList` · `DiagnosisRow` (estimate word + one host-supported action) · `CandidateFramePicker` (inside `QuestionCard`) · `ConversationList`/`TurnRow` · `Composer` · `CountsRow` · `ViewportLiveChip` · `AgentChip` · Preferences: `AgentSection`, `ConnectionRow`, `AuthStatusRow`, `ModelChoice`, `CapabilityChips`, `CloudDisclosure`, `TestConnectionRow`, `RelaySection`. Reuse: `ui_btn`, `prefs_section`, `small_note`, `palette_section` header, `focus_ring`, `render_csd_titlebar`, `apply_native_chrome`.

## 7. Copy deck (selected, binding tone)

- Chips: `RELAY Off` · `RELAY Starting…` · `RELAY Ready · 0 dev` · `RELAY Live · 2 dev` · `RELAY Degraded` · `RELAY Error`; `Agent Idle` · `Agent Working` · `Agent Asking 1` · `Agent Proposing 2` · `Agent Off`.
- Empty: `Relay off — no listening socket.` / `No phone connected — scan the QR with your phone camera on the same Wi‑Fi, or copy the link. Local only; nothing leaves this network.` / `No camera frames yet — open the camera on the phone.` / `Agent: no session — relay only.`
- States: `Listening` · `Thinking` · `Working` · `Asking` · `Proposing` · `Speaking` · `Idle`; `SENSING` / `NOT SENSING`; `Calibration: known / unclaimed / not claimed`; `Frames stale — 6.1 s since last frame`; `Pairing rotated — 1 phone disconnected. Scan the new QR.` `Code used — scan the QR or create a new pairing.` `Locked after wrong attempts — try again later.` `Battery: not reported by the phone.`
- Prompts: `What scale is this sketch?` · `Other…` · `Skip` · `Answer the agent…` · `Ask, answer, or request a change…` · `Review in Scarpa →` · `Stop run` · `Stop speaking`.
- Retention: `Video: latest frames only — not recorded (ring 8 · 1.2 MB)`; (only when real) `Past 20 min buffered locally · ~312 MB (estimate) · Clear`.
- Look-at / sync / deixis: `Looked at` · `frame 00:12:04 · "look at this here"` · `Sync ±120 ms (estimate)` / `Sync: not measured` · `audio discarded after transcript` · `Frame at 00:12:04 not available — moment not buffered` · `Which one did you mean?` · `None of these — describe it` · `Looking at the paper…`.
- Sensors / diagnostics: `Quality: glare 62% · suggested: tilt paper away from window` · `Derived view` · `frame 00:12:04 · crop ×2 + contrast` · `derived view for the model, not a measurement` · `OCR observation (estimate) — not a measurement` · `Diagnosis (estimate): image quality — glare?` · `Retry with crop` · `Re-capture: glare` · `Sensor requests & diagnostics: 3 local records · never sent`.
- Disclosure: `Requests leave this PC to <host>: your messages, plan context and paper frames the agent selects. Audio is not sent unless voice-to-cloud is enabled.` · `Local only — agent off.`
- Errors: typed, with source: `RELAY: could not bind port 47653 — already in use.` · `RELAY: could not open relay window — <reason>.` · `AGENT: <ENV> is not set — no request was sent.`

## 8. Capture and test plan

- **Goldens** (extend `loop/ui/capture/screenshot.ps1` with a `--demo-relay <fixture>`/`--relay-window` flag fed by fixture JSON; no real phone/network/model): dark + light for (1) relay off, (2) ready / no phone with QR, (3) live: streaming camera, mic active, listening banner, preview frame fixture, (4) live with agent question + last turns, (5) degraded stale frames, (6) revoked + relay error, (7) collapsed rail, (8) detached window 420×640, (9) Preferences Agent section connected + missing key + no-vision warning, (10) viewport LIVE chip with proposed batch, (11) look-at strip with thumbnail + utterance chip + `Sync: not measured`, (12) `which_frame` candidate picker (3 thumbs) and an evicted-moment notice, (13) quality line + expanded sensor diagnostics, (14) derived-view chip with Original/Looked-at toggle + OCR-estimate notice, (15) fresh diagnosis row + Error Inbox rows for a sensor request and a diagnosis. QR fixture must encode a real test URL + `fp` so a decoder test can verify it; frame fixtures are tiny deterministic images with known timestamps.
- **gpui tests**: detach opens a second window (`cx.windows().len() == 2`) with shared entity and state changes propagate to both; dock closes relay window and restores rail; X on detached re-docks; main close closes relay and quits (LastWindowClosed); bounds clamp pure-function tests (off-screen, missing display uuid, min size); focus order includes rail controls/relay window order; command parity (`RELAY DETACH` == button action); every rendered control has an action (no dead buttons); contrast tests for new solid banner pairings; settings/window-state corrupt fallback; look-at strip shows only host-published frames and never substitutes an evicted moment; `which_frame` picker answers with the chosen frame id (number keys 1–4, click, aria labels name timestamp + phrase); derived views always show provenance and an original/view toggle, OCR text never renders without the `observation (estimate) — not a measurement` label, diagnosis/wishlist rows appear in Error Inbox (no toast) and are never uploaded; diagnosis actions are absent unless the host supports that retry; no outbound network in default tests.
- **Measure before claiming**: QR scanned from the actual gpui-rendered window on a real phone; JPEG-frame render cost and memory at 12 fps in gpui (decode/cache/eviction); real phone Wi‑Fi + self-signed certificate acceptance; multi-monitor DPI and unplug behaviour on Windows; detached taskbar behaviour; screen-reader reading of live status and question card; provider auth statuses from real endpoints (never mock "Connected" shipped as real).

## 9. Phasing, failure modes, alternatives

- **Phases**: P0 rail + detach window + real relay status/pairing/devices/camera + commands + geometry state + fixtures; P1 agent banner, question card, transcript/composer, proposal batches, viewport LIVE chip (needs schema additions); P2 Preferences Agent/provider sections + frames consent + retention row when rolling buffer exists; P3 drag-out detach (optional), a11y audit, real-hardware verification.
- **Failure modes**: relay binary missing / port busy / TLS error → typed error card + Inbox, Retry; phone drops → devices empty, last frame ages out to `NOT SENSING`; token rotated → notice + new QR; bridge/agent down → `Agent: no session`; provider auth missing/expired → typed row, no request sent; cloud unreachable → typed error + Error Inbox, local-only still works; question unanswered → agent state stays `Asking`/`Waiting`, never auto-answered; `open_window` failure → stay docked + echo; monitor unplug → reopen clamped; window-state file corrupt → defaults + warning.
- **Alternatives rejected**: fifth palette in the 288 px column (cramped preview, scrolls away); bottom dock (steals drawing height, collides with command dock); separate relay app/process window (violates "not a separate thing"); detached-by-default (splits attention, extra taskbar entry at launch); modal pairing dialog (no modal-first); chat panel bolted into the drawing shell (DESIGN.md anti-goal; command line + relay rail/window instead).

## 10. Open questions for the principal

1. Rail default: open on first start only (recommended) or always open; auto-start relay at launch (recommended off) or remember last state?
2. Detached window X: re-dock (recommended) or hide-in-place keeping detached state?
3. Is the relay surface the right desktop home for the full agent conversation (recommended), or do you want a separate `Agent` window in addition?
4. Rolling buffer window/size to display once architecture decides; and whether the retention row should be hidden entirely until it exists.
5. "versal token pass" — confirm Vercel AI Gateway and which auth methods ship first (env key, OIDC, BYOK/token pass); where keys may live (env only vs OS keychain).
6. Detached window is a normal taskbar window (gpui 0.3.0 has no skip-taskbar/always-on-top) — acceptable?
7. Agent session ↔ plan binding when a different plan opens while detached (follow the plan, bind a new session, or show `Session bound to <old plan>` and ask)?

## 11. What must be measured before claiming

Everything in §8 "Measure before claiming", plus: real relay+bridge wire-up (not fixtures) driving the rail; real provider profiles across OpenAI-compatible/Anthropic-style/Gateway auth; 12 fps preview stability over 10 minutes; detached window drag/resize/relaunch geometry round-trip on Windows multi-monitor; screen-reader pass; and honest disclosure copy reviewed against the actual bytes each provider request sends.
