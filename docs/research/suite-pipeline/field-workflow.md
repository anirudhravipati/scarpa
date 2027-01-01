# Field workflow — how the voice-first, camera-default phone companion must behave on paper

Role: field-workflow / domain specialist. Design round 2027-01-01.
Inputs read: `docs/research/suite-pipeline/_brief.md`, `docs/north-star.md`, `docs/paper-loop/README.md`,
`PRODUCT.md`, `DESIGN.md` (skim), `docs/paper-loop/phone-interface.md`, `relay.md`, `speech.md` (grep),
`decisions.md` (grep), `examples-architects.md`, `loop/relay/screenshots/talk.png` and `camera.png`,
and the principal addenda (`_addendum-agent-follow-me.md`, `_addendum-av-sync.md`,
`_addendum-visual-sensors.md`).

**Stance.** I am not the principal (an architect). Everything below is a field-informed proposal
grounded in the repo's stated loop and the current phone page; statements marked *assumption* need the
principal's confirmation. Numbers marked *estimate* are arithmetic, not measurements.

---

## 1. The work this has to fit into

The architect is not at a desktop when the phone matters. Four recurring postures:

- **Drafting table, alone, morning.** Tracing paper over a print, scale rule in one hand, pencil in
  the other, phone propped against a book at the sheet's edge. Hands are dirty; the pencil is down.
- **On site, standing.** A folded A3 set in one hand, phone in the other, bright sun or a dark plant
  room, gloves or a phone in a pocket most of the time. "Measure this room" is said while pointing at
  a wall junction, not typed.
- **Redline review, meeting table.** Colleagues and a client present, several sheets fanned out,
  laptop on the table running Scarpa (the relay window visible). Confidential client drawings; other
  people's voices in the room; the architect must not have the phone blurt plan data aloud or start
  transcribing the client.
- **Flipping between two sheets.** A plan and a section, or a ground floor and a first floor, compared
  by eye; "no, the other one" is said more often than any sheet name.

What is constant: **paper stays the design surface; the plan lives on the desktop; the phone is the
senses and the remote control** (`phone-interface.md` lines 3–7). What breaks first in the field:
bad light, skew, spotty WiFi, hands full, and other people in the room.

---

## 2. Job stories

| # | Setting | Architect says / does | Expects to hear | Expects the agent to do | Fails if |
|---|---|---|---|---|---|
| S1 | Table, pencil in hand, phone propped | Taps talk once, says "move this partition 100 that way", taps the partition on the paper | "Move partition p-2 by 100 mm east — proposed, not applied. Accept?" | Resolve the pointed/stated element to an exact id; create a `PROPOSED` move with exact consequence; card on phone + desktop | Guesses which partition; commits; reads a length as fact |
| S2 | Table, glare on the lower half | "What's the dimension on the south wall?" | "I can read w-12 (south wall) as 4.20 m derived from the 14:02:11 frame; the lower-left corner is washed out — tilt the phone or shade it" | Use the last usable capture; name its age, calibration and sheet; refuse the unreadable part typed into Error Inbox | Reads a number from glare as fact; silently uses a stale frame |
| S3 | Table, comparing two sheets | Lays sheet A101 over A102, "no, the other one — what did I say about the south wall?" | "On A101 at 14:05 you said the south wall stays; A102 is on the camera now" | Replay the sentence; show the frame that was current *then*; say which sheet is current now | Answers from the current sheet while quoting the old remark, or vice versa |
| S4 | Site, measuring a room | Points at the floor/wall junction, "measure this room" | "I can't measure from a photo alone. Point the camera at the room corners one at a time, or enter the dimension; nothing is claimed yet" | Offer the honest bounded method; never invent metres; open an Error Inbox row if a method was attempted and refused | Emits a VLM-estimated area as `DERIVED` |
| S5 | Meeting, client present | Holds phone face-down on the table; taps talk to ask quietly; reads replies on screen | Silent visual reply, with "speak aloud" on an explicit tap | Keep TTS private by default (earpiece/headset or on-screen text); no auto-speak in a room | Phone speaker announces "proposal to move wall w-12"; mic opens by itself |
| S6 | Meeting, reviewing redlines | "Accept the two that are on screen after the meeting" | "Nothing accepted. Two proposals are still pending on the desktop; accept them there or confirm one at a time here" | Refuse bulk/deferred approval; keep voice accept two-step (§3.4) | Treats "after the meeting" or silence as consent |
| S7 | Table, paper changes mid-conversation | Slides a new sheet in while the agent is "thinking" | "The sheet changed since you asked — I answered about the frame from 14:08:02. Do you mean the new sheet?" | Bind each turn to the capture at utterance end; never re-aim "this corner" at the new paper | Applies an instruction about the old corner to the new sheet |
| S8 | Anywhere, bad WiFi | Talks; phone shows "desktop not reachable — held, not sent" | "Held until the desktop is back" or "not sent" plainly | Queue nothing silently past a cap; never imply the agent heard; drop stale audio honestly | Spinner forever; half a sentence executed |
| S9 | Table, hands full, "look again" | Taps the viewfinder, or says "look again" | A fresh thumbnail with time and "same sheet, calibrated" or "different sheet — A102" | Re-grab one frame, re-identify sheet, re-check calibration | Reuses the old frame without saying so |

---

## 3. Critique of "camera just talks / relay just talks out"

### 3.1 What is automatic, what is explicit

- **Automatic (no speech, no upload):** opening the page opens the camera *preview* on the phone.
  Preview is not streaming. The relay connects and the phone shows "connected to <desktop>".
  Sheet/pose detection may run **on the phone or on the desktop over a low-rate thumbnail** to label
  "sheet A101 in view" — but the architect is told that detection is running and can stop it.
- **Explicit by default: streaming full frames and sending audio.** Audio is captured only inside an
  armed turn. Video frames leave the phone only when a moment is marked (speech turn end, pointing,
  paper change, "look again"), i.e. the brief's "what is said highlights the moments" principle.
- **Explicit always: speaking aloud.** TTS is generated only as the reply to a turn the architect
  started. It plays on the phone only if the phone is in "handset/earpiece/headphones" or the
  architect has turned "Speak aloud" on. Otherwise the reply is text on screen with a one-tap play.
  Reason: in S5 a speaker is a confidentiality and embarrassment failure, and the current page has
  no notion of an audience. *(assumption: the principal usually works alone or with headphones; if
  the principal wants hands-free voice in a shared room, the default still should start private and
  be one tap to switch.)*
- **Never automatic:** starting a run that changes the plan, accepting a proposal, reading plan
  content aloud, retaining any clip past its stated lifetime, or listening to room speech not
  addressed to Scarpa.

### 3.2 A turn is the unit

Proposed model, simple enough to implement in one page:

1. **Arm** — tap the talk control (or hold it for a short command). Arming is visible on the phone
   *and* in the desktop relay window: "Mic on — sending to this desktop". No wake word (consistent
   with `phone-interface.md` line 26).
2. **Speak** — the mic streams only while armed. A hard cap (e.g. 30 s, *estimate for discussion*)
   closes the turn; the page never stays hot after an ASR failure, a disconnect, backgrounding, or
   screen lock.
3. **Release** — either hold-release, or in tap-to-arm mode a VAD end-of-speech closes the turn.
   Silence for the whole turn = cancel, no transcript.
4. **Turn closes with a capture reference** — the frame that was current at the moment of release
   (and, for deictic words, a window around them, §4).
5. **Reply** — text card on the phone (default) or TTS; any agent statement that answers about the
   plan carries its register and its capture time.

Two arm modes exist because the field needs both: **hold** for "one short command with a pencil in
the hand", **tap-to-arm** for a 15-second explanation while both hands hold the paper. The page
should show which mode is active, and there must be exactly one control to arm and one to stop
everything ("Stop" also cancels the run and clears audio).

### 3.3 False triggers and room speech

- Threaded/tap-to-arm mic still hears the client's sentence if the architect is slow to release.
  Mitigations: (a) the armed indicator is loud on both screens; (b) an explicit "that wasn't for
  Scarpa — forget that" that discards the turn and its audio, audited as a discard; (c) when a turn
  is ambiguous (no addressee, no deictic, low ASR confidence) the agent asks a one-line question and
  creates no proposal; (d) a "meeting hold": one tap suspends all listening and camera sends until
  the architect resumes, mirrored in the relay window. The phone must never listen for a wake word.
- A false trigger is cheaper when its worst outcome is "a question on screen", not "a change" or "a
  spoken reply". That is the real safety property of "propose, never commit" in the field.

### 3.4 Voice-only approvals

**Not safe as the default.** "Accept" is one phoneme from "except" and one intonation from "yeah,
reject"; accepting moves `PROPOSED` entities to `confirmed`, which changes counts, digests and what
can print. The field has background speech and bad ASR. Recommendation:

- Voice may **create, describe, reject or withdraw** proposals freely ("drop the rename").
- Voice **accept** requires the phone screen to be showing that proposal card and a distinct
  two-step confirmation: agent reads back *id, summary, affected ids and register delta* ("Accept
  p-2 move, 1 proposed entity to confirmed — say 'confirm accept' or tap Accept"), the card stays
  visible, and the second utterance must contain the confirm word plus the proposal id or short
  name. A timeout is not consent. Anything else — batch, deferred ("after the meeting"), ambiguous,
  low-confidence, or while the phone is face-down — is refused with the desktop Accept as the
  alternative. Desktop and phone share the same proposal id and audit actor (`phone-interface.md`
  lines 66–71); voice confirm is just another human action on that id.
- This keeps the principal's "just talk" for the 90% of speech that is thinking, querying and
  proposing, and keeps the irreversible-feeling 10% deliberate.

### 3.5 Silence, interruption, and the two stops

- **Barge-in:** touching the talk control while the agent speaks stops TTS immediately and opens a
  turn; whether it also cancels the run is the architect's choice on the card (as today: Interrupt
  vs Cancel run). Keep them distinct: *stop talking* ≠ *stop working*.
- **Silence is information:** long silence while armed cancels; the agent's thinking beyond a few
  seconds should change the phone's visible status and permit "never mind"; the agent must not fill
  silence with speech in a shared room.
- After any stop, the phone returns to the camera preview, not to a log.

### 3.6 Pointing vs describing, and naming

- **Describing** ("the partition p-2", "the south wall") is resolvable over exact ids and the plan
  model when the active sheet and calibration are known.
- **Pointing** ("this corner", a pencil tip, a finger on the print) is *not* self-resolving from one
  frame. The honest path: the deictic word marks the moment and the frame; the agent resolves only
  if the sheet is identified and calibrated and exactly one candidate fits; otherwise it **shows
  what it thinks was pointed at** — the captured frame with numbered candidates — and asks one
  question. It never picks silently. Pointing without any words is not a command except where the
  screen offers an explicit "mark this" (a deliberate capture for the buffer/notes).
- **Naming:** use the drawing's words — sheet name/number from the titleblock, room names from plan
  labels, "south" only if north is declared (`north-star.md` item 4). The phone offers the active
  and recently-seen sheets as two or three chips near the viewfinder, because "the other one" is the
  most common reference and the phone already knows what the camera just saw. An unknown name gets a
  short list of open sheets rather than a guess.
- **Look again:** a tap on the viewfinder (or "look again") takes one fresh frame and reports what
  changed: same sheet / different sheet / calibration known or unclaimed / glare or blur refusal.
  The current capture is always visible as a dated thumbnail ("seen 12 s ago") so the architect knows
  what the agent is looking at — that single element prevents most "it's looking at the wrong thing"
  failures.

### 3.7 Multi-turn when the paper changes between utterances

Every turn and every answer is stamped with the capture it used (sheet, frame sequence, capture
time, calibration). If the paper changes before the reply ships, the agent's reply must say which
capture it answered from, and any instruction whose meaning depends on "this/here" must be
re-anchored explicitly — "the sheet changed since you asked; still about the old view?" — or turned
into a question. Proposals carry the sheet id they were derived from, so a card shown over a
different sheet cannot be accepted by voice without the mismatch being named.

---

## 4. Pointing, deixis and A/V sync — "look at this here"

The principal is right that this is the mechanism that makes "camera just talks" work
(`_addendum-av-sync.md`). In the field almost every useful sentence carries a *this*: "look at this
here", "that corner", "right there", "this wall", "these two". The words name a **moment**, not a
thing. The agent has to find the frame where the pencil/finger and the paper were what the architect
meant — and say so when it cannot. This applies to every request type in §6, not only follow-me.

### 4.1 One deixis, frame by frame (what the architect actually does)

14:07:02.1 — pencil circles the junction of w-12 and p-2. 14:07:02.6 — "wait, look at this here,
this corner's not closed", pencil tip still on the junction. 14:07:03.4 — two taps. 14:07:04.0 —
hand lifts. The right frames are the ones around **the deictic word** (and the taps), not the frame
when speech ended (ascending hand occludes the corner) and certainly not the "latest" frame when ASR
text arrives 0.5–1.5 s later (the hand is gone; the sheet may already have been turned).

Variants the field produces:

- **Propped phone, pointing at a detail.** Finger, pencil tip, pen cap or scale rule covers part of
  the sheet at the anchor moment. The best frame is often a pre-roll frame a fraction of a second
  *before* "this", when the approach of the pencil still shows the target; at-anchor frames show the
  occlusion.
- **"Here" while drawing.** The pencil is at the line end; the referent is what was just drawn. The
  hand hides the tip, so the answer combines the pre-anchor frame with the sensed ink novelty since
  the last capture.
- **"That corner", "right there", "this wall", "these two".** Singular and plural; a plural needs
  two anchors or one frame showing both, and the agent names two ids or asks which two.
- **Self-correction with a second point:** "this one — no, that one" is one turn with two anchors.
  The second point wins; the first is kept only so "no, the other one" can go back to it.
- **Deictic with no visible gesture:** paper still, phone on the table, "look at this". The anchor
  is simply what the camera saw then; valid if the sheet is identified, calibrated and the words
  leave one candidate, otherwise a question.
- **Anaphora to an earlier moment:** "look at the sheet I showed you before" is not the frame at
  speech time at all — it is a reference to a previous turn's capture (§7 rewind).
- **Phone in hand, moving, or follow-me running.** Frames near the anchor are blurred, skewed, or
  the drawing is mid-change; timestamp accuracy helps less than seeing the pencil and the paper.

What the architect expects: Scarpa looked at the paper *as it was when they said it*, says what it
saw in their words, and maps it to the exact element if it honestly can.

### 4.2 Timing and pre-roll expectations

- **Sync target (proposed; to be measured):** the chosen frame should be within the video frame
  period plus word-timing error of the spoken anchor — of the order of ±100–150 ms as a design goal
  at 12 fps (one frame ≈ 83 ms). The real tolerance is *what is visible*: with the paper still and
  the phone propped, ±300 ms changes nothing; with the phone moving or the pencil travelling, it is
  the difference between the right corner and its neighbour.
- **Pre-roll first, not post-roll.** Hands arrive before the word and leave after it. Keep roughly
  1.5–2.5 s before the anchor and 0.5 s after (estimates for discussion); the after-window catches
  taps and "no, this one" corrections. Follow-me and drawing strokes need a longer before-window
  because the referent may be the line drawn seconds earlier.
- **Pin at `voice_start`, resolve at commit.** ASR finishes after the speech ends — by then the
  frames around "this" may be seconds old and about to leave a 60–90 s ring. The relay must pin
  candidate frames from the moment the mic arms (before any words exist), hold them through
  utterance commit, resolve after ASR, and keep the selected frames until the reply is shown or
  the turn discarded. Audio stays only as long as the active utterance + ASR; what is retained is
  word timings, transcript and pinned frames — no continuous raw-audio ring (per the addendum).
- **What the field tolerates:** a named frame time in the reply ("as seen at 14:07:02.6"), not
  sub-frame precision. What it does not tolerate: the latest frame passed off as the pointed one,
  or silence when the anchor frame was occluded.

### 4.3 What Scarpa should look at, say and do

1. **Resolve the anchor window** from word timing (or, where ASR gives only utterance bounds, from
   the relative position of the deictic phrase in the transcript — an estimate, and labelled so).
2. **Select frames deterministically:** candidates across anchor ± pre/post-roll, ranked by
   temporal proximity plus visible quality — sharpness, paper quad in frame, no glare over the
   region, phone stability, ink novelty, calibration state. One best frame, or a contact sheet of at
   most three.
3. **Map to the plan, not just the picture:** if sheet identified and calibrated and exactly one
   element sits where the pencil is, name it — "you're on the corner where w-12 meets p-2, frame
   14:07:02.6; those two are 40 mm apart, derived". Vision may say *approximately* where the pencil
   points ("lower-left junction, pencil on the paper"); ids, coordinates, lengths and relations come
   from sensed geometry and the kernel.
4. **Ask only if ambiguous:** show the captured frame with numbered candidates and one question —
   "three corners are near your pencil — which one?" or "your hand is over the left side; lift it
   or say 'the one by the entry'". One question, no proposal until answered.
5. **Act:** answer, create a `PROPOSED` change against the resolved ids, or mark the moment. The
   reply names the frame time and whether calibration was known; if the paper changed since the
   previous turn, it says which sheet it looked at.
6. **If no hand is visible, do not invent a point.** A deictic with no gesture is resolved from the
   words and active sheet or becomes a question. "This wall" among four walls and no pencil is a
   question, not the nearest wall.

### 4.4 Ambiguity and correction

- Sources: occlusion, motion blur, glare, several candidates, plural "these two", gesture after the
  word, gesture without a deictic word, an ASR filler that swallows "this", and a second point.
  The rule is always the same: **one question with the image, never a silent guess**; the chosen
  candidate is recorded in the proposal so a later reviewer can see which frame it rested on.
- "No, the other one": re-anchor to the next candidate, or to the second point in the same turn.
  "I meant the one on the section": re-open the resolve against the named sheet. The rejected
  candidate is discarded — never accumulated as a second instruction.
- If the anchor frames are unusable (blur, hand fully covering, glare): say which problem and what
  to do ("hold still a second", "lift the pencil", "shade the lower left"), offer the nearest good
  frame with its time, and refuse the affected part typed into the Error Inbox.
- If the anchor moment is not held (evicted, paused, buffer off): say so — "my buffer shows the
  last 90 s; you said that about four minutes ago" — and never substitute a later frame as if it
  were the pointed one.
- "Look at it again" / "the same corner, now on the section": bind to the named earlier candidate
  or id; after the paper moves or rotates, re-identify sheet and calibration before claiming it is
  the same corner.

### 4.5 Acceptance scenarios — deixis and A/V sync (architect's voice)

1. Pencil on the w-12/p-2 junction, "look at this here, this corner's not closed" → Scarpa names
   that junction, the frame time, and what the kernel derives; the frame used is the one at the
   spoken moment, not the one after the hand lifted.
2. Pencil covers the corner exactly at "this" → Scarpa uses the pre-roll frame where the pencil
   approaches the corner and says which frame; if every candidate is occluded, it asks to lift the
   pencil.
3. Tap, "that corner — no, that one" (second tap) → resolves to the second point; the readback
   names it; only one proposal exists.
4. "Look at this" with no pointing and four walls on the sheet → one question with numbered
   candidates; no proposal, no guessed wall.
5. "These two" while pointing at two junctions → two ids named, or one question naming the two
   Scarpa sees.
6. Glare, skew or blur over the pointed region → that region is refused typed; Scarpa says what to
   fix; it does not read a number from it.
7. "Look at this" just before flipping sheets; ASR finishes after the flip → answers about the old
   sheet's anchor frame, says so, and asks before acting on the new sheet.
8. Pencil points, "this wall replaces the dashed one" during follow-me → the existing proposal is
   revised, anchored to the frame at the spoken moment, not to the last thing drawn.
9. "Look at the sheet I showed you before" → goes back to that earlier turn's capture and frame
   time, not the current view.
10. Moment no longer held → "not kept; my buffer holds the last 90 s", nearest kept turn offered,
    no later frame passed off as the pointed one.
11. Phone handheld and moving; anchor frames motion-blurred → Scarpa says the frame was too blurred
    to locate the point and asks to hold still or lay the phone down, rather than answering from it.
12. "Look at it again — the same corner, on the section" → says whether that element exists on that
    sheet and is calibrated; if not, says so instead of guessing.

### 4.6 Requirements for the team (field view)

- **Speech/agent:** turns carry a deictic anchor — word/phrase timestamps where the ASR provides
  them (the speech owner verifies transcribe.cpp/Whisper word timing), and a deterministic fallback
  (deictic phrase position in the transcript, labelled an estimate) where it does not; the commit
  carries the anchor window and pinned frame sequences, not just "the latest frame"; a correction
  phrase detection for "no, that one" / "the other one". The agent pulls frames by reference
  (utterance, phrase, time, moment, "latest") through one tool and gets back frames, times and
  provenance; it never receives a frame it did not ask for and is never handed a substituted one.
- **Relay/media:** canonical session timeline with per-frame and per-chunk capture, ingest and
  session times; phone↔desktop offset and drift estimation, jitter compensation, and pinning from
  `voice_start`; audio retained only through ASR, then discarded while timings and frames stay.
- **Vision/events:** deterministic candidate selection and ranking as in §4.3; contact sheet with
  provenance; VLM restricted to approximate region descriptions; occluded/glared/blurred anchors
  flagged before any answer.
- **Phone/relay window UX:** the reply chip shows which moment was used ("seen 14:07:02") with a
  one-tap "not that one — the one I pointed at"; tucked-away frame strip on demand so the architect
  can see the 2–3 frames the agent looked at. No extra control on the viewfinder.
- **Honest register:** every deictic answer states the frame time, whether the point was seen or
  inferred from words, the sheet and calibration; "not claimed" for occluded, blurred or evicted
  anchors.

---

## 5. Real paper, real light — the sensor toolbox and "that's not what I drew"

The principal's fourth addendum (`_addendum-visual-sensors.md`). Field paper is never the synthetic
sheet: glare, shadow, pencil over print, cramped annotations and skewed phone views are the normal
case, and the first proposal will sometimes be wrong. The field needs the agent to *look closer*,
say honestly what it could and could not read, and take a correction without arguing or guessing
again.

### 5.1 Conditions the architect is actually in

- **Light:** window behind the table washes half the sheet white while auto-exposure darkens the
  rest; a warm lamp at night throws the phone's and the hand's shadow across the detail being
  discussed; glossy check prints mirror the ceiling light.
- **Media:** faint graphite pencil and eraser smudges, dark pen, blue/black ballpoint, red-pen
  redlines, yellow highlighter, thin printed dimension strings, construction/guide lines that look
  exactly like walls, tracing paper over a print (two layers of lines), a folded site set with
  creases.
- **Handwriting:** the architect's own shorthand — "CLG", arrows, tick marks, rotated notes, two
  digits squeezed between hatch lines; a colleague's or a client's handwriting on a markup.
- **Crowded plans:** at 1:100 in 30 mm of paper, a junction carries walls, dimensions, a door swing,
  a room label and a hatch; whether "2400" belongs to the corridor or the room is only visible in a
  crop.
- **Geometry:** phone propped at 30–45° on a table, held in one hand on site, sheet curled at the
  corner, half the sheet out of frame, mixed scales on one sheet.

### 5.2 What the architect expects in these conditions

| Ask or situation | Expected behaviour |
|---|---|
| "What does that note say?" / "what's that dimension?" | Crop the region, read it (printed or handwritten OCR with confidence), show the crop; OCR text is an *observation* with confidence, **never a measurement**; a number read by OCR is confirmed by the architect before it becomes a parameter |
| "Look at the small print by the stair" | Zoom/crop the region, enhance enough to read it (flatten shadow, contrast, ink channel), show what was used and the sensor overlay |
| "What's this arrow pointing at?" | Crop + overlay of detected lines/leader; names its best reading as an estimate, or asks which of two labels it attaches to |
| "That's not what I drew" | Diagnosis and correction loop (§5.4): inspect the capture, give one actionable reason, fix or ask — never redraw blindly from the same frame |
| "Show me what you saw" | Overlay of detected lines, junctions, paper quad and OCR boxes on the crop, on phone and relay window |
| Sensor cannot read it (faint pencil in shadow, handwriting) | Says what is unreadable and what would help, records a local sensor request — does not invent words |

### 5.3 The toolbox the field actually needs (priority order)

1. **Quality diagnostics first, per region** — sharpness/motion blur, glare/exposure, paper-quad
   confidence, hand/pencil occlusion, effective dpi at the region of interest, calibration state.
   Whole-frame "good" is not enough: "the corner is sharp; the dimension string is 30 px tall —
   come closer". Every answer about the paper starts here.
2. **Crop / zoom (with upscale)** — the single most useful tool: crowded plans, notes, titleblock
   and sheet name ("which sheet is this?"), dimension strings.
3. **Rectify / deskew / rotate** — a flat paper view the model can read like the architect does,
   and a common frame so crops and diffs compare across captures.
4. **Enhancement views for the model** — grayscale and ink-channel selection (pencil vs blue vs
   red vs print), contrast/gamma, adaptive binarisation, shadow/glare flattening, denoise/sharpen.
   These are **views**, with provenance, never replacements for measurement: numbers come from the
   raw calibrated frame and sensed geometry/kernel, not from an enhanced picture.
5. **OCR** — printed and handwritten text, with boxes, confidence and printed/handwritten type;
   legibility flag. Feeds sheet identification, room labels, notes and redline text. Honest limits:
   handwriting is frequently unreadable; the answer is "I can't read that reliably — closer?" not a
   guessed word.
6. **Line/sketch overlay** — what the sensor traced (strokes, fitted lines, junctions, paper quad,
   ink novelty since the last capture) drawn over the crop. It is how the architect sees *why* the
   agent thought a line was a wall, and separates pencil from print where channels allow — and
   says "pencil and shadow aren't separable here" where they do not.
7. **Diff between captures** — what appeared, moved or was erased; needed for corrections, for
   "that wasn't a wall, it was a guide", and for follow-me revisions.
8. **Sensor wishlist / diagnosis log** — when nothing suffices, the agent records what it wished
   it had ("handwritten OCR for blue ink", "pencil vs shadow separation") locally and audited,
   surfaced in the Error Inbox/diagnostics; no telemetry.

### 5.4 The "that's not what I drew" correction loop

This is the moment trust is won or lost. The first proposal will sometimes be wrong: a guide line
taken as a wall, a smudge as a partition, "2.7 m" read as "2.1 m", a wall half-length because the
hand covered the end, every length off by the same factor because the scale was assumed. The
architect says: "That's not what I drew — the wall stops at the door, not the corridor."

1. **Do not apologise and re-trace from the same frame.** Re-open the capture(s) the proposal
   rested on next to the current view, and offer the overlay of what the sensor saw.
2. **Diagnose sensorially, in one actionable line** and label it an estimate — quality (glare,
   blur, too small), tool/coverage (pencil vs printed line not separated, OCR unreadable),
   calibration (scale unknown/wrong — lengths off proportionally), ambiguity (two lines at that
   junction, guide vs wall), or model limitation (the vision/language model described or labelled
   it wrongly; record which capability was missing; another model may see it).
3. **Fix or ask, once.** If the architect's words already fix it ("stop the wall at the door"),
   propose the revision directly. If not, one crisp question ("stop at the door frame or the
   corridor edge?") beats a guessing cycle.
4. **Retry with a different sensor path, bounded** (crop → rectify → ink channel/enhance → fresh
   capture → ask), at most one or two retries, and say which path was tried and what it yielded.
5. **Revise, don't stack.** Withdraw the wrong proposal and issue the corrected one as a revision,
   keeping the link to the capture and the diagnosis so "show me what changed" works; nothing is
   confirmed by the correction.
6. **Remember the cause for the session.** If pencil guide lines are read as walls three times, say
   it once — "I keep reading your guide lines as walls; tell me which are guides, or switch
   'guides' on for this session" — and stop nagging.
7. **Honest end:** if the current sensors or model genuinely cannot tell, say so, name what would
   (better light, closer frame, darker pen, a model with vision), and leave the proposal pending or
   withdrawn — not guessed again. The diagnosis and wishlist entry are recorded.

Never argue with the correction and never accept a vague "fix it" by silently changing something
else: name what will change before changing it.

### 5.5 Capture-fix prompts (what Scarpa says to get a usable capture)

One line, camera words, one action at a time, on the camera strip (spoken only when speak-aloud is
on), then re-check and confirm "that's readable now":

- "Glare on the lower half — turn away from the window or shade it."
- "Too small to read that dimension — move closer to the corner (or tap to zoom)."
- "The sheet is cut off at the top-left — step back until all four corners show."
- "A little blurred — hold still a second, or rest the phone on the table."
- "Your hand is over the entry — lift it for a moment."
- "I can't tell pencil from printed line here — tell me which lines are new, or use a darker pencil."
- "The fold makes the scale unreliable — flatten the sheet, or show a known dimension."
- "That's the back of the sheet / a different sheet (A102) — is that the one you mean?"

Each prompt names the problem in the architect's terms (never "homography" or "low Laplacian
variance") and the smallest physical fix.

### 5.6 Acceptance scenarios — real paper, sensors and corrections (architect's voice)

1. Glare over half the sheet, "what's the dimension on the south wall?" → readable region read,
   glare region `not claimed`, fix prompt shown; after shading, re-reads and says "readable now".
2. Printed "2400" between two walls → crop + OCR returns "2400", high confidence, printed → reply
   says it is an OCR reading, asks whether it is that wall/dimension; it is not a measured fact and
   no geometry is created until the architect confirms or calibrates.
3. Handwritten note in blue ink → channel/enhanced crop read if legible; if not, says so plainly,
   offers a close-up, records the sensor wish, never guesses words.
4. A guide line traced as a wall → "that's a guide line" → agent tries pencil/print separation,
   withdraws the wrong wall, gives the diagnosis, remembers guides for the session after recurring.
5. "That's not what I drew — the wall stops at the door" → revised `PROPOSED` wall ending at the
   door frame; wrong proposal withdrawn; "show me what changed" shows both and the capture.
6. Several lengths off by the same factor → diagnosis names calibration ("the scale looks wrong —
   lengths are all off by the same factor"); asks for one known dimension; re-derives and updates
   proposals from that anchor.
7. Crowded junction, "look at the note by the stair" → zoom crop with overlay; reply names the
   crop and frame time; ambiguous leader becomes one question.
8. Folded site set, phone at an angle → rectified flat view used; says calibration is unclaimed
   unless a known dimension is shown.
9. "Show me what you saw" → overlay of detected lines/junctions/OCR boxes on phone and relay
   window, with crop provenance.
10. Repeated misread (three times) → surfaced once with a session-level offer ("guides on for this
    session"), not asked again line by line.
11. Faint pencil in deep shadow → says the sensors cannot separate it, names what would help,
    logs the wishlist item, creates no proposal.
12. The selected model has no image input or performs poorly → says so / records the missing
    capability, does not pretend it saw the paper; suggests another configured model or a
    person-check.

### 5.7 Requirements for the team (field view)

- **Sensors/vision-events:** the toolbox is deterministic local Rust, exposed to the agent as
  tools (`frame.crop`, `frame.rectify`, `frame.enhance(view)`, `ocr.region`, `sense.lines`,
  `quality.diagnose`, `diff.captures`), each returning a derived image with provenance (source
  frame, region, transform, sensor version) or a typed refusal; bounded retries; overlays labelled
  as views; OCR output is observation/`ESTIMATES` with confidence and type, never a measurement;
  numbers stay with calibrated sensed geometry and the kernel.
- **Agent contract:** tool results carry the derived image, provenance and confidence; "show me
  what you saw" is always one call; a correction attaches a sensor diagnosis (labelled estimate)
  and any wishlist entry to the audit; the diagnosis distinguishes quality, tool coverage,
  calibration, ambiguity and model limitation, and records which model/provider was used.
- **Phone/relay UX:** the capture-fix prompt is one line on the camera strip and re-checks itself;
  the overlay/enhanced view and OCR boxes open from the reply or chat ("show me what you saw"),
  never cluttering the viewfinder; crop/overlay is mirrored in the relay window for the room.
- **Honest register:** OCR text is an observation with confidence; an OCR-read printed dimension is
  not a measurement; enhanced images are views; a diagnosis is an estimate; wrong scale is named
  with its consequence; unreadable or unseparated content is `not claimed`, never guessed.

---

## 6. The real bar: an intern in the phone's ear — and "Scarpa follow me" as the stress case

Per the principal's clarification (`_addendum-agent-follow-me.md` lines 43–60), follow-me is
*illustrative of complexity and smoothness*, not the scope or a fixed script. The field ask is the
breadth of what an architect would reasonably ask a competent architecture intern standing at the
table, with the plan open on the desktop and the paper in front of both. Follow-me is one stress
case of that loop, not a separate pipeline.

### 6.1 What the architect actually asks an intern (breadth)

| Ask | What the intern does | What Scarpa must require |
|---|---|---|
| "How big is the living room?", "what's this wall thickness?", "do these two walls meet?", "what's on the plumbing layer?", "what changed since yesterday?" | Looks it up and answers | Plan questions answered from the plan model by kernel/compute with its register; camera not needed; "I don't know" is a valid answer |
| "Does this stair meet egress?", "is the door swing clear of the landing?", "check the plan against the notes" | Checks against known rules/notes or says it cannot | Separate a check Scarpa can compute from general advice; advice is marked a suggestion, code compliance stays `not claimed` (`examples-architects.md` line 22) |
| "Try the entry on the other side", "what if the kitchen were here — show me two options?" | Drafts options for comparison | Options are named `PROPOSED` sets; "keep B, drop A" works; confirmed geometry untouched |
| "Offset this wall 50", "trim that to the opening", "put a door here" | Maps words to drafting commands | Architect's words map to the command catalog; ambiguity (which side, what width) gets one question; unsupported = typed refusal naming what Scarpa can do |
| Redlines on paper: "mark this — move the window 300 left and note 'check head height'" | Transcribes the markup onto the right elements | Distinguish what is *already written on the sheet* from what the architect is *instructing*; unreadable handwriting is flagged |
| "Import this sketch", "follow me", "update from this printed sheet" | Sensed import, all proposed | Scale/calibration unknown is asked, never assumed; proposals trace to a capture |
| "Like the other house", "what did we decide about the bath?", "use last week's notes" | Recalls project notes | Memory is visible, citable and correctable; nothing is "remembered" that was not stored |
| "What can you do?", "why did you refuse?", "explain last change" | Honest capability and history | Capability list, Error Inbox rows, undo/readback in the architect's words |

Implication: phone and speech cannot be shaped around follow-me alone. One general loop must
carry every ask: request → context (plan, open sheets, recent captures, project notes, permissions)
→ tools (plan queries, sensors, commands, frame lookup, `ask_user`) → answer/proposal → audit.
Follow-me is simply where this loop runs continuously and in real time.

### 6.2 "Scarpa, follow me" as the flagship field stress case

Setting: drafting table, pencil sketch on paper, phone propped, Scarpa open on the desktop.
"Scarpa, follow me — make this plan in the app as I keep drawing." Then 20–40 minutes of drawing:
walls added, a door moved, a wall erased and redrawn, dimensions and notes written beside it.

- **Standing consent covers capture and proposing, not confirming.** Follow-me means "watch my
  paper and keep the plan in step as `PROPOSED`". Nothing becomes confirmed inside follow-me.
  Stopping follow-me stops capture and questions at once and says what is pending.
- **Incremental, without re-asking.** A drawn wall appears as a proposal within seconds; redrawing
  a line revises the same proposal instead of duplicating it; erasing on paper withdraws the
  *proposal*; if a confirmed entity would be removed, it asks first.
- **Calibration first.** A good intern's first question is "what is this scale?" or "show a known
  dimension". Until it is known, geometry is `unclaimed` — no lengths or areas claimed. A written
  dimension can calibrate, with its residual reported by the sensor; the agent names it, the
  kernel computes it. A wrong scale is the worst failure in the loop because every number turns
  confidently wrong.
- **One question at a time while the pencil is down.** Silence while drawing is not an answer;
  "not sure yet" becomes a named temporary assumption in the proposal, not a fact.

### 6.3 Question cadence and annoyance (scale, material, annotation)

- **(a) Ask before proposing anything that depends on it:** scale/calibration, which sheet, is
  this a new wall or a replacement. **(b) Ask once, bundle later:** partition material, whether an
  annotation/dimension is needed on the sheet, door swing direction, room name. **(c) Never ask:**
  what the camera can already read, permission for a `PROPOSED` item that is one tap to drop, or
  "should I keep following?".
- **Timing:** questions come at natural pauses (pencil stops, hand lifts), never mid-stroke. If
  "speak aloud" is off or headphones are not in, a question is one line at the bottom of the
  camera view with two or three answer chips ("Timber · Plaster · Not sure yet"); saying "timber"
  or tapping is one action. Non-blocking questions can wait until the end of a drawing burst with
  a small "2 questions waiting" count; "ask me later" is respected.
- **The intern test:** would a good intern stop the principal mid-line to ask this? If not, it
  waits. Repeated asking is how follow-me becomes nagging and gets switched off.
- **Remember the answer once:** a material given for one partition applies to the next similar
  partition without re-asking, until the architect says otherwise.

### 6.4 Corrections and undo

- Spoken correction is first-class: "no, that wall is 100 further left", "undo the last thing",
  "forget the kitchen I just drew", "that wasn't a wall, it was a guide". Undo targets the last
  follow-me proposal or action; undo of an accepted change is ordinary undo with its consequence
  shown. Confirmed geometry is never silently rewound.
- **Revisions, not additions:** paper changes (moved/erased/redrawn lines) revise the matching
  proposal through sensing diff. When identity is ambiguous — "is this the dashed wall, replacing
  it?" — it asks rather than stacking two overlapping proposals.
- **Contradictions are named:** if the architect now says "concrete" after earlier "timber", the
  earlier assumption is marked superseded and the readback says what changed.

### 6.5 Trust in what is written

- Every follow-me proposal is traceable to the paper: selecting it shows the frame/moment it came
  from, when, and the sensor residual. A proposal with no capture behind it cannot exist as
  geometry.
- Register under follow-me: sensed entities are `PROPOSED` with residual and calibration; lengths
  become `DERIVED` only once calibrated; material and room names are facts only when the architect
  gave them; checks/advice are marked as suggestions.
- The plan reads as a draft in progress: ghosted proposals, a header "Following — 14 proposed
  additions, 0 confirmed", and the phone's "seen 12 s ago" thumbnail stays visible so the
  architect catches a wrong look before it becomes a wrong wall.

### 6.6 Voice-only confirmation risks under follow-me

Long-running follow-me accumulates proposals, so "yes, all good" becomes the natural thing to say
— and the most dangerous. Rules: follow-me never accepts; voice accept stays two-step and
per-proposal (§3.4); "accept everything" is refused (review on desktop or accept one at a time);
"stop following" leaves proposals pending and says how many. Ending the session offers "keep
pending" or "discard", and is never implied by silence, closing the page, or walking away.

### 6.7 Acceptance scenarios — intern breadth and follow-me (architect's voice)

1. "How big is the living room?" → answered from the plan model with register; no camera needed;
   uncalibrated paper parts are `not claimed`.
2. "Does this stair meet egress width?" → runs only checks Scarpa has; computed check and general
   advice are distinct; code compliance is not claimed.
3. "What if the kitchen were here — two options" → two named `PROPOSED` options; "keep B" keeps B
   proposed and drops A; nothing confirmed.
4. "Scarpa, follow me…" → follow-me indicator on phone and relay window; asks scale or uses a
   written dimension with residual; walls appear as proposals within seconds; all `PROPOSED`.
5. Unknown material → asked once at a pause, by voice or chip; "not sure yet" recorded as a named
   assumption; the next similar partition does not re-ask.
6. A minute of uninterrupted drawing → only scale-blocking questions interrupt; others wait with a
   count; "ask me later" silences them.
7. Erase and redraw a wall → the same proposal is revised, no duplicate; if a confirmed wall were
   affected, the agent asks first.
8. "Undo the last thing" → the last follow-me proposal is withdrawn; confirmed geometry untouched;
   the readback names what was undone.
9. "Accept all" → refused; proposals stay pending; the count is read back.
10. "Stop following" → follow-me capture and questions stop; pending proposals are listed.
11. Paper shifts so calibration breaks → agent says calibration is no longer valid, pauses geometry
    proposals, asks to re-show the sheet; nothing is claimed from the uncalibrated view.
12. Tap any follow-me proposal → shows the frame and time it came from; a length claimed from
    uncalibrated paper reads `not claimed`.

### 6.8 Requirements derived from the breadth

- The agent runtime must expose plan queries, command catalog, sensors, frame lookup, project
  notes/memory and `ask_user` as tools. Speech/phone turns carry active sheet, calibration,
  follow-me state, pending questions and recent captures (§8.2 extended).
- Question budget, deferral and "remember the answer" live in the agent/`ask_user` contract, not
  only in the phone UI; a question is one id, answerable by voice, chip or desktop, shown in both.
- Follow-me is an explicit named session (start, hold, end) with its proposals grouped under it;
  ending reports counts and location; no auto-accept at end. Any other long-running ask (redline
  review, sheet import) uses the same session shape.
- Capability boundaries are spoken in the architect's words and logged to the Error Inbox;
  paper-to-plan changes always pass through sense → diff → kernel, with the LLM choosing where to
  look and what to ask, never the geometry.

---

## 7. Rolling buffer (past 20–30 min video) from the field

The brief asks whether a few-hundred-MB buffer of the past 20–30 min is the right approach. From the
field it is half right: **the useful rewind is mostly audio and moments, not continuous video.**

**What the architect actually asks to go back to** (from S3 and the meeting): "what did I say about
the south wall?", "what did the client say when we looked at the entry?", "show me the frame when I
pointed at that threshold". The index is speech and pointing, not a video timeline. The archive of
record is the plan, the transcript of turns actually made, and the extracted stills.

**What the current relay delivers** (measured in repo terms): JPEG frames at 1280×720, 12 fps
default (`relay.md` lines 45–47), with no rolling video and no recording by default. Keeping that
continuous for 20–30 min would be gigabytes, not a few hundred MB (*estimate*: even 100 KB/frame ×
12 fps is ≈ 1.2 MB/s ≈ 2.2 GB for 30 min). Fitting a few hundred MB would mean either heavy
downsampling or keeping only keyframes. Either way, storage is not the main cost — battery, heat,
and the privacy weight of "always recording video" are.

**Proposed tiers (minimum that feels magical):**

1. **Utterances, not a raw-audio ring.** Per the A/V-sync addendum, audio is held only within the
   active utterance until ASR commits, then discarded; what persists is the transcript with word
   timings, which is enough to answer most rewind questions ("you said at 14:05: 'the south wall
   stays'") and to locate the frame that was current then. Replaying the architect's *voice*
   requires an explicit "keep my voice this session" (in memory, cleared on stop) — useful for a
   redline review, never the default.
2. **Thumbnail ring, last 2–3 min** at low resolution, a handful of frames per second, plus
   change-triggered keyframes when the paper or a hand enters. Small, bounded, in memory.
3. **Moments at full quality, around events only:** on a deictic word, a pointing gesture + pause,
   a paper change, or an explicit "mark this", keep a short window (≈ 5 s before, 2 s after —
   *estimate*) at capture resolution, already what the agent is allowed to see. These are the
   *stills* that can be attached to a proposal or replayed later in the session.
4. **Spoken queries are the index.** "What did I say about the south wall?" searches turn transcripts
   with word timings (already published in state, `phone-interface.md` line 56), quotes the sentence
   with its time, and shows the capture current at that time (replaying the voice only if voice was
   explicitly kept).

**Cost/latency:** tier 1–3 live entirely in RAM and are encoded only at event time, so steady-state
CPU stays near today's relay, and the latency cost is on "look again" (one fresh frame) not on
talking. Continuous full-rate transcoding for a 30-min video ring is the version that hurts battery
and heat.

**Creepiness and consent:** a buffer the architect forgets about is the failure. The phone shows a
small persistent chip when any buffer is on: "Kept: 3 min thumbnails + pinned moments; voice not
kept — this session only". The desktop relay window shows the same line and a Forget button. Buffer is cleared on Stop,
on page close, on pairing end, and on screen lock/backgrounding; nothing survives the session unless
the architect explicitly saves a moment to the plan's notes. No hidden "archive" setting.

**When the requested moment is not in the buffer:** say so plainly and specifically — "not kept: my
buffer holds the last 90 seconds; you said that about six minutes ago" — offer the nearest turn that
*is* in the transcript if one mentions the same sheet or element, and offer to pin moments from now
on. Never reconstruct what the architect said from the plan or from a summary and present it as the
quote.

---

## 8. Requirements for the rest of the team

### 8.1 Phone UX — Camera default, Chat minimal (critique of `talk.png` / `camera.png`)

The current page shows the problem: in `camera.png` the viewfinder is dead ("NOT SENSING", "CAMERA
OFF") under five relay-settings controls, and in `talk.png` a status banner, transcript, chips,
hold-to-talk, text box, send, Interrupt, Cancel run and four tabs compete. In the field the first
screenful must answer one question: *what does Scarpa see and hear right now, and how do I talk to
it?*

- **Opening the page arms the camera preview** (permission requested with the camera, not on a role
  picker). Preview fills the screen; a single status strip says: sheet label if known, calibration
  (`known`/`unclaimed`), capture age, and one sent/stored line.
- **Two tabs: Camera and Chat.** Camera is the default and holds the talk control (thumb zone, large
  target, works with one hand and a pencil in the other). Chat is a minimal thread of turns and
  proposal cards (OpenCode-like: sparse, text-first, no chrome); it is where typed fallback and
  history live, not a second control panel.
- **One capture thumbnail + "seen 12 s ago"** and a tap-to-look-again gesture on the preview.
- **Proposal arrivals surface on the Camera screen as a slim card** ("1 proposed change — review")
  without leaving the viewfinder; opening it shows the existing card with Accept / Reject / Edit and
  the register delta.
- **Settings collapse** to one sheet: resolution/fps presets ("Balanced", "Sharp", "Battery"),
  mic on/off, speak aloud on/off, buffer on/off. Defaults chosen; no developer numbers on the first
  screen.
- Honest connection states on the strip: "connected — nothing sending", "mic on — sending to
  desktop", "desktop unreachable — held, not sent".
- **Follow-me and questions share the strip, not the screen:** a "Following — 14 proposed, 0
  confirmed" indicator with a Stop, and at most one pending question as a one-line chip with answer
  chips; the viewfinder stays the hero; anything deferred shows as a count ("2 questions waiting").

### 8.2 Speech and agent contract

- A **turn** carries: turn id, final transcript, ASR confidence/alternatives for any numbers, audio
  time span, and a **capture reference** (sheet id if identified, frame seq, capture time,
  calibration, age). Deictic utterances also carry the marked moment's frame window.
- **Spoken numbers are intent, not measurement.** "Move it 100" proposes a 100 mm move as
  `PROPOSED` and is read back before anything is confirmed; a spoken dimension never becomes a
  measured `FACT`. Measurement stays with the sensor/kernel (`README.md` lines 16–18).
- **Readbacks** for any action proposal: what, which ids, what changes in the register, and "not
  applied". Short sentences, numbers in mono where shown.
- **Interrupt/barge-in** stops TTS at once; Stop also cancels the run and forgets the turn's audio.
- **Discard** intent for "that wasn't for Scarpa" removes the turn, its audio and its derived
  frames from state, and says so.

### 8.3 Vision / event selection

- The agent never receives continuous video. Frames are extracted at: turn close (always), deictic
  words (window before/after), pointing/hand-at-paper + pause, paper change (sheet identity or pose
  jump), explicit look-again/mark. Each extraction records why it happened.
- **Quality gates before any claim:** sheet identified?, calibration known?, corners in frame?,
  glare/blur/motion? If not, the reply names the problem in camera terms ("glare lower left",
  "sheet not fully in frame") and refuses rather than guesses; typed refusal rows go to the Error
  Inbox.
- **Vision may name and locate candidates; it may not produce coordinates, lengths, intersections
  or diffs** — those come from Blood/Rust over exact ids. A "pointed at" candidate is a question
  over numbered markers, not a silent selection.
- The relay window must be able to show exactly which frames were extracted, with their reason and
  time, so the architect and a reviewer can audit what the agent saw.

### 8.4 Relay window (desktop companion during the session)

- Detachable window inside Scarpa showing: paired phone, live camera preview (mirrored or
  selectable), mic/speaking indicator, turn transcript as it commits, the buffer chip and Forget,
  extracted moments with reasons, TTS text log, and Stop mic / Stop all. It is the room-visible
  answer to "is this thing on?" — if the client can see the laptop, the laptop shows the truth.
- It owns nothing the phone already owns: same state and ids, one authority (`phone-interface.md`).
- During a meeting, "hold listening" and "forget last turn" must be reachable from the desktop too.

### 8.5 Honest register in the field

The current demo page says "Demo — nothing is sent". Once real voice runs, replace it with exact,
per-state statements, never a blanket reassurance:

- **Captured:** "mic on, 4 s"; "camera preview only, no frames sent".
- **Sent:** "2 frames sent to the agent on this desktop; nothing left this machine"; if a cloud
  provider is ever opted in, it must say so on the same line.
- **Stored:** "last 90 s kept in memory, cleared on stop"; "3 moments saved to this plan's notes".
- **Answers:** every plan answer says whether it came from the current frame, an earlier frame
  ("as of 14:02:11"), or the plan model; unreadable or out-of-buffer parts are `not claimed`.
- **Not claimed:** what the camera cannot support — measured lengths from a photo, room areas,
  code compliance, semantic labels.

---

## 9. Top usability risks

1. **Phone talks or listens in a meeting** — privacy embarrassment, client-confidential speech or
   plan data spoken aloud. Mitigation: private TTS default, armed-only mic, meeting hold, mirrored
   relay window.
2. **Wrong deictic target** — "this corner" resolved to the wrong element or the wrong sheet; worst
   when paper changed between utterance and reply.
3. **Stale or swapped frame** — the agent answers about a sheet the architect already moved or a
   view from a minute ago, without saying so.
4. **Glare / skew / low light read as geometry** — an unreadable area silently guessed; or the agent
   whines "cannot read" without telling the architect how to fix it (shade, tilt, come closer).
5. **Voice accept misfire** — homophones, background "yeah, accept", deferred or batch approvals.
6. **Silent recording feeling** — buffer running with no visible sign; battery drain from continuous
   video; phone hot in the hand.
7. **Spotty WiFi mid-turn** — half a sentence executed, or the page implying the agent heard when it
   did not; reconnect losing the armed state.
8. **Too many controls again** — settings, tabs and status text crowding the viewfinder; the talk
   control unreachable one-handed.
9. **Naming friction** — "the other one", "the kitchen sheet", unknown sheet names, compass words
   without a declared north.
10. **Silence confusion** — did it hear me? Is it thinking? Is it still listening? No audible/visible
    heartbeat and no clean "never mind".
11. **Follow-me nagging** — the agent asks about material, annotation and swing every few
    seconds; the architect switches it off and never uses it again. Or the opposite: it assumes a
    material or a scale silently and the draft plan is confidently wrong.
12. **Follow-me drift** — redrawing on paper duplicates proposals instead of revising them;
    "accept all" at the end turns an afternoon of drafts into confirmed geometry in one word.
13. **Deictic miss** — "this" resolved to the frame after the hand lifted, the wrong corner, or
    the latest frame after a sheet flip, because audio and video clocks drifted or the anchor
    frames aged out before ASR finished. The agent answers confidently about the wrong thing.
14. **Occluded point** — the architect's pencil covers exactly the detail they mean; a silent
    guess from the visible neighbour is worse than "lift the pencil a moment".
15. **False confidence in OCR or an enhanced view** — a handwritten "2.7" read as "2.1", or a
    shadow flattened into a line that is then proposed as a wall. Enhanced images are views;
    unreadable is a valid answer.
16. **Correction fatigue** — "that's not what I drew" answered with an apology and the same wrong
    result again, or with a technical diagnosis the architect cannot act on; or the agent accepts
    "fix it" by silently changing the wrong thing.

---

## 10. Acceptance scenarios (from the architect's point of view)

1. **Opens the page** → camera preview is live within one action; no role picker; status strip says
   connected and that no frames are being sent. Only Camera and Chat exist.
2. **Talks with a pencil in hand** → tap once (or hold) to arm; armed state is visible on phone and
   desktop relay window; command produces a `PROPOSED` card, never an applied change; reply is
   silent on screen unless speak-aloud is on.
3. **Room goes quiet with mic armed** → turn cancels with no transcript and mic is off.
4. **Client speaks while the architect is armed** → "that wasn't for Scarpa" discards the turn, its
   audio and frames; nothing appears as a proposal; the discard is visible.
5. **Says "accept" once** → agent reads back the proposal and waits for a distinct confirmation with
   the card on screen; "accept both" or "accept after the meeting" is refused with the desktop
   Accept named.
6. **Points and says "this corner"** → agent either names exactly one calibrated element or shows
   the captured frame with numbered candidates and asks; it never silently picks.
7. **Slides a different sheet under the camera mid-turn** → reply names the capture it answered from
   and asks before re-anchoring "this/here" to the new sheet.
8. **Glare or sheet out of frame** → agent names the camera problem and returns `not claimed` for the
   affected part; no number is read from the unreadable region.
9. **Asks "what did I say about the south wall?" within the buffer** → hears the actual sentence
   quoted with its time (replayed only if voice keeping was explicitly on) and sees the frame that
   was current then, with the sheet named.
10. **Asks for a moment older than the buffer** → plain "not kept, holds the last 90 s", nearest
    matching kept turn offered, no invented quote.
11. **Taps the viewfinder / says "look again"** → fresh thumbnail with time and whether the sheet or
    calibration changed.
12. **WiFi drops while speaking** → phone says "not sent" (or "held") and does not imply the agent
    heard; on reconnect the mic is off and the camera preview returns.
13. **Closes the page / locks the phone** → mic and camera off, in-memory buffer gone, relay window
    shows disconnected; nothing persisted.

---

## 11. Open questions for the principal (the architect)

1. In a meeting, do you want the phone to reply aloud at all by default, or screen-first with an
   explicit "speak" — and do you wear a headset/earbuds on site?
2. Is tap-to-arm with end-of-speech detection acceptable for long explanations, with hold-to-talk
   still available; and what turn length cap feels right (10 s? 30 s? a minute)?
3. Should voice ever be able to accept a proposal if the card is on screen and read back twice, or
   should accept stay tap/desktop-only?
4. When you point at a corner with no usable sheet identification, is a numbered-candidate question
   on the phone acceptable, or would you rather it just capture and wait for you to name it?
5. Rewind: is "last 90 s of audio + last 2–3 min of thumbnails + moments" enough, or do you want a
   deliberate "record this review" mode (with consent notice) for long redline sessions?
6. Do moments/stills that back an accepted proposal become part of the plan's audit record, or stay
   session-only?
7. On site, is a phone-only "measure later" capture (corners photographed, measured at the desk) in
   scope, or is measurement always desk-side?
8. How do you name sheets and rooms out loud in practice — titleblock number, nickname, room label?
   This decides the chips and the vocabulary.
9. In follow-me, what may the agent ask without breaking your flow — scale and sheet only, or also
   material and annotation at pauses? Would you rather answer questions by voice, by chips, or see
   them queued for after a drawing burst?
10. When following, should unrecognised material/room names be left blank (`not claimed`) or filled
    with a clearly-marked temporary assumption you can change later?
11. What is the natural end of a follow-me session for you — a spoken "stop", lifting the phone,
    or starting a meeting hold — and should the proposals survive closing Scarpa?
12. For intern-level breadth: which of these do you actually want first — questions about the
    drawing, checks, layout options, drafting commands, redline capture, or paper import? Which
    would you not trust an agent with even as proposals?
13. When you say "look at this here", what does the pointing — pencil tip, index finger, whole
    hand, or the scale rule — and which hand holds the phone? Is the phone usually propped or in
    hand? This decides how much of the sheet stays visible at the anchor moment.
14. Would you rather Scarpa name what it thinks you pointed at straight away (and let you correct
    it), or show you the captured frame with numbered candidates and ask first? Does that change
    when you are alone at the table versus in a meeting?
15. Should Scarpa say aloud "you're pointing at the corner by the entry" when speak-aloud is on,
    or keep that on screen only?
16. Do you draw final lines in pen over pencil guides, or sketch in pencil throughout? Should the
    phone have a one-tap "guides" mark so a guide line is excluded for the session?
17. When OCR reads a printed dimension like "2400", do you want it filled straight into the
    proposal for you to accept, or always read back for a yes first?
18. Which providers/models with vision do you actually intend to use on the cloud side, if any?
    That decides when "the model cannot see the paper well enough" is an honest answer and when
    a local model should be preferred.

## 12. Assumptions and what must be measured

- *Assumptions:* the principal often works alone or with headphones; a phone battery cannot sustain
  continuous 720p@12 fps streaming for hours; the desktop is within arm's reach or on the same table
  during redline reviews; ASR will mishear some numbers and homophones.
- *Must be measured before claiming:* real-phone-on-WiFi turn latency (arm → transcript → first
  reply) and reconnect behaviour; ASR word/number error on plan vocabulary and room speech; battery
  and phone temperature for preview-only vs capture-on-event vs continuous streaming; frame quality
  and sheet identification under glare, skew, low light; whether the audio+thumbnail ring fits the
  chosen memory bound; whether the architect can tell, without asking, what is being sent, kept and
  seen. For the intern breadth and follow-me specifically: time from pencil stroke to a visible
  proposal; how often incremental sensing produces duplicates or misses on a real sketch; how many
  questions per 10 minutes an architect tolerates before follow-me is switched off; calibration
  error when a written dimension is used versus a scale rule; whether agent answers and checks quote
  the kernel's numbers and register without drift. For deixis: real-phone A/V offset and drift
  over a 30–40 min session, word-timing error from the chosen ASR engine, and end-to-end anchor
  error (spoken "this" time vs the time of the frame actually used); how often the best candidate
  is pre-anchor vs at-anchor; how often occlusion forces a question; whether "not that one"
  corrections converge in one step. For sensors: OCR character/word accuracy on the principal's
  real handwritten notes and printed dimension strings at phone-camera resolution; how often
  glare, shadow or fold make a region unreadable in real offices/sites; whether pencil/print
  separation via channel/enhancement works on the principal's media; and how many correction
  steps "that's not what I drew" takes to reach the right proposal. None of these has been run on
  a real phone, real sketch or real pointing in this repo yet (`PRODUCT.md` line 49; `relay.md`
  line 91).
