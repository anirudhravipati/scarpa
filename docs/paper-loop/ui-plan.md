# UI plan — AutoCAD-convention drafting shell for the paper loop

Status: plan (shape). Before any UI code, run the Impeccable context step (`PRODUCT.md`,
`DESIGN.md`, surface brief) and read `craft-floor.md`. Mode: **Operate** — a professional tool;
familiarity is the feature; the drawing is the hero and the chrome recedes. The interface copies
AutoCAD's conventions wherever the requirements do not force a difference, and adds only the
agent/proposal/register surfaces the paper loop needs.

## North star for the interface

- **Drawing first.** The drawing area owns the window. Panels dock and auto-hide; Clean Screen
  (Ctrl+0) leaves only the drawing, command line and status bar.
- **Command line is the spine.** Everything is a command (typed name + alias) with the AutoCAD
  prompt grammar; the same command registry is the agent's tool schema
  (`agent-command-parity.md`). The agent surfaces as intents in the same command line and as
  proposals in a palette — not a separate chat app.
- **Nothing hidden, nothing faked.** `PROPOSED` is a ghost; the register chip is always
  visible; every error, skip or approximation lands in a visible **Error Inbox**.

## Window anatomy (top to bottom)

1. **Title bar / Quick Access Toolbar** — `New · Open · Save · Plot │ Undo ▾ · Redo ▾`, then
   drawing name + state chip (`saved` / `modified`) and the register chip. File tabs only when
   more than one document is open.
2. **Ribbon** — `Home · Insert · Annotate · View · Output` tabs (v0.1: Home, View, Output; one
   tab row, one panel row; collapsible to tab names). Home: Draw (Line, Polyline, Arc, Circle,
   Rectangle, Text), Modify (Move, Copy, Rotate, Trim, Extend, Offset, Erase), Layers, Properties.
   View: Zoom, Pan, Model/Paper, drafting toggles. Output: Plot/Print, Export PDF, Export DXF.
   Only working buttons are shown; disabled tools are absent, not greyed placeholders.
3. **Drawing area** — crosshair + pickbox, pre-selection highlight, hover readout, grips, model
   space (dark field) or paper sheet (white page with shadow), `PROPOSED` ghosts in dashed
   `#7C3AED`, dynamic-input boxes at the cursor, snap markers (square endpoint, triangle
   midpoint, circle centre, X intersection, ⟂ perpendicular) with names. Bottom-left of the
   drawing area: `[Model][Layout1][+]` tabs (true-size model space + scaled sheets/viewports per
   decision 9). Bottom-right: scale readout + layout controls.
4. **Docked palettes (right, modeless, dock/auto-hide/close)** — **Properties** (selected
   entity/fields; `DECLARED` / `DERIVED` with rule id / `not claimed`), **Layers** (current
   layer, on/off, lock, colour, linetype, lineweight; make-current; layer 0 rules),
   **Proposals** (agent/pending changes: what, affected ids, diff card, Accept / Reject / Edit),
   **Error Inbox** (see below). Palette headers collapse to a strip; Clean Screen hides them.
5. **Command line** — fixed, docked bottom-left above the status bar (not cursor-anchored).
   Prompt with AutoCAD option keywords (`OFFSET ▸ Distance [240] ▸ …`), bracketed defaults,
   autocomplete/option list, command history (F2), Up/Down recall, Enter/Space repeat, Esc cancel
   with nothing left, aliases (`L A C REC PL M CO RO TR EX O F E U LA PR Z P PLOT`; `PL` =
   polyline, `P` = pan). Natural-language agent intent shares the line with an explicit mode
   (e.g. leading `/` or "ask"), so one place accepts both exact commands and requests; the agent
   turns requests into the same typed commands.
6. **Status bar** — left → right: coordinates (`paper mm, 3 decimals` or `not claimed`),
   `Model/Paper`, Grid (F7), Snap (F9), Ortho (F8), Polar (F10), Object Snap (F3), Object Snap
   Tracking (F11), Dynamic Input (F12), Lineweight, Selection Cycling, Annotation/Plot scale,
   `Isolate Proposed`, register chip (click → breakdown + Error Inbox counts), workspace gear,
   Clean Screen (Ctrl+0). Right-click a toggle opens its settings. Only present when working.
   Narrow windows keep the same order and wrap to a second row rather than hiding toggles.

## Agent and honesty surfaces

- **Proposals palette** — every agent or preview change is a card: command summary, actor,
  affected ids, before/after summary, ghost preview in the drawing, register delta; actions
  Accept / Reject / Edit. Accept is one undoable named edit. Ctrl+Z/Esc behaviour matches
  AutoCAD (Esc cancels command then clears selection; it never closes the app).
- **Error Inbox** — a persistent list (not a toast) of every typed error, skipped or
  approximated item from import, sensor, command or agent: time/sequence, severity
  (error/warning/info), source, plain-language message, status word (`not claimed`, `skipped`,
  `unsupported`), affected entity/ids, and a click to zoom/highlight. Filter by source/severity;
  copy/export report; acknowledge/clear once reviewed. Same list is queryable by the agent
  (`app.errors.list`). Imports never block on unsupported content; they open and log.
- **Register chip** — `FACTS k · DERIVED n · ESTIMATES e · PROPOSED p · not claimed: …` always
  visible; click opens the counts + not-claimed list. `PROPOSED` objects are dashed ghosts,
  count only in `PROPOSED`, never printed as issued. `Isolate Proposed` toggles everything else
  ghosted.
- **Agent parity** — every UI affordance dispatches a registry command with the same schema the
  agent uses (`scarpa.command/1`); the human never has a capability the agent lacks, or vice
  versa. Actor is recorded on every change; the agent cannot widen its own permissions.

## Interaction, selection, drafting aids

- **Selection**: click pick (pickbox), window (drag left→right, blue solid, encloses),
  crossing (drag right→left, green dashed, touches), Shift-click add/remove, select all, typed
  `select kind:<…>`, isolate/ghost non-selected, Esc unwinds isolate → selection → command.
- **Grips**: square handles on selected geometry; cycle Stretch → Move → Rotate → Scale →
  Mirror with Space/Enter; copy modifier. Grips are handles on typed commands, never free model
  edits.
- **Drafting aids (all four in the first version, per decisions):** dynamic input at the cursor;
  Ortho (F8, Shift override); running osnaps endpoint/midpoint/intersection/centre/perpendicular
  (F3); polar tracking at 15/30/45/90° presets (F10) with dashed guide; object-snap tracking
  (F11) with dotted alignment paths; selection cycling list when clicks hit overlaps.
- **Feedback rhythm**: previews render instantly; commands echo one inline line ("Line:
  240 mm — Enter to confirm · Esc to cancel"); no modal dialogs for ordinary work; one kept
  dialog only when a decision has a wide blast radius (e.g. quit with unsaved changes).

## Visual system (Operate mode, restrained; themes chosen from OpenCode)

- **Dark theme: Tokyonight** (OpenCode theme `tokyonight`): neutral `#1a1b26`, ink `#c0caf5`,
  primary `#7aa2f7`, accent `#ff9e64`, success `#9ece6a`, warning `#e0af68`, error `#f7768e`,
  info `#7dcfff`; surfaces from the Tokyonight steps (`#1e2030`, `#222436`, `#292e42`,
  `#3b4261`); model-space canvas `#1a1b26`, grid `#292e42`.
- **Light theme: Catppuccin** (OpenCode theme `catppuccin`): neutral `#eff1f5`, ink `#4c4f69`,
  primary `#7287fd`, accent `#d20f39`, success `#40a02b`, warning `#df8e1d`, error `#d20f39`,
  info `#04a5e5`; surfaces from Latte (`#e6e9ef`, `#dce0e8`, `#ccd0da`, `#bcc0cc`); paper sheet
  `#fbfaf7`.
- Fixed semantic identities across themes: `PROPOSED` = dashed `#7C3AED` ghost (never issued
  style); window marquee blue solid (`#2F7FD1` dark / `#2e7de9` light); crossing marquee green
  dashed; selection uses primary tint + outline; focus ring primary. Full token table in
  `DESIGN.md`.
- **Type**: IBM Plex Sans 400/500/600/700 for drawing annotation and UI; IBM Plex Mono
  400/500/600 for command line/coordinates; Noto Sans Math and lazy Noto Sans CJK fallback; all
  OFL 1.1, licence texts beside the font files. Fixed rem scale, 11–13 px chrome text,
  tabular numerals in readouts.
- **Density**: compact panels, 24–32 px rows, one icon style (Phosphor MIT + custom CAD glyphs
  per the prototype notices), icons always paired with words or accessible names; never colour
  alone. Visible focus rings; full keyboard paths; reduced-motion respected; 150–200 ms state
  transitions only.

## Technology

- **Blood** owns the document model, exact geometry, command registry/envelope, register,
  persistence (`.scarpa` binary), render-to-SVG/PDF/DXF and the eval harness.
- **Rust, gpui (Zed Industries)** owns the application shell: native desktop window, ribbon,
  command line/text input (DirectWrite/IME/clipboard/shortcuts on Windows), palettes, Error
  Inbox, menus, Accessibility via AccessKit/UI Automation, and the 2D plan viewport as a custom
  gpui `Element`/canvas (retained tiled display list, analytic-coverage AA lines from the render
  experiment). gpui is pre-1.0 (active, Apache-2.0, separate `zed-industries/gpui` repo; Windows
  uses Win32 + DirectWrite + GPU; runs macOS/Windows/Linux/FreeBSD/web). A short gpui spike
  (`docs/research/gpui.md`, `loop/experiments/gpui-spike`) validates a custom-drawn 2D canvas,
  pointer/keyboard input, text field and frame time before UI-0 is committed to it. No web/JS
  stack: Blood + Rust only.
- The shell speaks to Blood through the typed command envelope (`scarpa.command/1`) and change
  records; long-lived session keeps history/undo in memory; files stay `.scarpa`.
- Model space at true size + sheets/viewports (decision 9) is a schema/architecture step before
  its UI: model-space geometry in real-world mm/µm, paper sheets with viewports referencing a
  model view at a scale, annotation scale. The plan schema bumps (9+) with migration.

## Phases

- **UI-0 — shell, viewport, command line, drawing tools (first usable slice; drawing tools
  included per principal).** gpui shell with window anatomy, ribbon Home/View/Output, drawing
  area (2D plan viewport) with pan/zoom/cursor readout; command line with AutoCAD aliases/
  prompts/history/autocomplete; status bar with working toggles; Properties/Layers panels;
  open/save; plot to SVG/PDF; Error Inbox shell; Proposals panel shell; register chip; **and the
  drawing tools**: Line/Polyline/Arc/Circle/Rectangle/Text with dynamic input, ghost preview and
  snaps; Move/Copy/Rotate/Trim/Extend/Offset/Erase with grips and selection
  (window/crossing/Shift-add, selection cycling); undo/redo named edits; layer create/edit;
  polar tracking + object snap tracking. Commands via `scarpa.command/1`; agent can call
  everything the shell calls.
- **UI-1 — true-size model space + sheets, agent proposals.** Model-space at true size + Layout
  tabs/viewports at scale (decision 9, schema bump), Error Inbox full behaviour, agent
  proposal accept/reject/edit with ghost geometry, block/attribute scaffolding, annotation
  scale, first-run/Start tab.
- **UI-2 — documentation depth.** Dimensions (linear/aligned/angular/radial, associative),
  leaders, text/mtext styles with the chosen fonts, hatches with boundary edit, blocks/
  attributes, xrefs (attach/reload) and image/PDF underlays with clipping/tracing, multi-sheet
  layouts, plot styles, export PDF/DXF, sheet sets.
- **UI-3 — scale, polish, accessibility.** 1M-entity viewport budgets, LOD/culling, command
  palette, workspace save, light theme, accessibility audit (WCAG 2.2 AA), keyboard-only flows,
  localization-ready strings, usability tests.

## Principal's UI choices (decided)

1. **Colour schemes:** not default AutoCAD grey; chosen from OpenCode themes — dark =
   **Tokyonight**, light = **Catppuccin** (see `DESIGN.md`).
2. **Shell technology:** native Rust **gpui** from Zed Industries (with a short spike first).
3. **First UI slice:** includes the **drawing tools** (not shell-only).
4. **Examples:** six authored nominal plan studies in the manner of Carlo Scarpa, Frank Lloyd
   Wright, Louis Kahn, Le Corbusier, Alvar Aalto and Jørn Utzon, shipped in the app as examples
   (original studies — not reproductions of copyrighted drawings, labelled nominal/not a survey).

## Example plans — architect studies

`examples/architects/` will hold six original, authored **nominal plan studies** (one per
architect) in the `.scarpa` plan format plus rendered SVGs and a README with register lines:
*"nominal study in the manner of <name> — original authored geometry, not a survey, not the
architect's drawing, not the real building."* No copyrighted plan is copied or traced; each
study demonstrates that architect's plan logic with our own dimensions and a short "what the
plan does" note (e.g. Scarpa's jointed threshold and water court; Wright's cruciform hearth and
textile-block grid; Kahn's served/servant thick-wall square; Le Corbusier's free plan on
pilotis with ramp and roof terrace; Aalto's fan/courtyard and curved hall; Utzon's additive
courtyard/houses or shell lobes). They serve as ready test drawings and as the visual fixture
for the first UI slice.

## Before writing UI code (Impeccable protocol)

Write `PRODUCT.md` (job, user, mode Operate, truth) and `DESIGN.md` (tokens, type, components,
states) from this plan + the principal's confirmations; run one short shape round only for
material open decisions; read `craft-floor.md`; then build UI-0 and verify with screenshots at
shipping sizes. Design skills required: `impeccable` (primary), `emil-design-eng` (interaction
polish), `animate` (motion), `vercel-react-best-practices` only if web chrome is ever chosen.
