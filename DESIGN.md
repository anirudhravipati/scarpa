# Design — Scarpa paper-loop drafting shell

Mode: **Operate** (professional tool; familiarity is the feature; the drawing is the hero).
Impeccable context loaded; PRODUCT.md is at repo root. This file records the visual world and
tokens chosen from the principal's directives.

## Colour themes (OpenCode themes, one per mode)

The principal asked for colour schemes more interesting than AutoCAD's default grey dark/light,
chosen from OpenCode's built-in themes — **one for each mode**:

- **Dark: Tokyonight** (`https://github.com/anomalyco/opencode/blob/dev/packages/ui/src/theme/themes/tokyonight.json`)
- **Light: Catppuccin** (`https://github.com/anomalyco/opencode/blob/dev/packages/ui/src/theme/themes/catppuccin.json`)

Base palettes (OpenCode desktop theme JSON, verbatim):

| token | Tokyonight dark | Catppuccin light |
|---|---|---|
| neutral | `#1a1b26` | `#eff1f5` |
| ink | `#c0caf5` | `#4c4f69` |
| primary | `#7aa2f7` | `#7287fd` |
| accent | `#ff9e64` | `#d20f39` |
| success | `#9ece6a` | `#40a02b` |
| warning | `#e0af68` | `#df8e1d` |
| error | `#f7768e` | `#d20f39` |
| info | `#7dcfff` | `#04a5e5` |

Derived surface tokens (same families; Tokyonight steps from OpenCode TUI theme
`darkStep1..#1a1b26`, `#1e2030`, `#222436`, `#292e42`, `#3b4261`, `#545c7e`, `#737aa2`, `#9099b2`,
`#828bb8`, `#c8d3f5`; Catppuccin Latte base/mantle/crust/surface/overlay/text):

| semantic token | dark (Tokyonight) | light (Catppuccin) |
|---|---|---|
| canvas (model space) | `#1a1b26` | `#eff1f5` |
| canvas grid | `#292e42` | `#ccd0da` |
| chrome (title/ribbon/status) | `#1e2030` | `#e6e9ef` |
| panel | `#222436` | `#e6e9ef` |
| panel raised | `#292e42` | `#dce0e8` |
| border/keyline | `#3b4261` | `#bcc0cc` |
| ink | `#c0caf5` | `#4c4f69` |
| ink muted (contrast-corrected ≥4.5:1) | `#9099b2` | `#5c5f77` |
| primary (actions/current selection) | `#7aa2f7` | `#7287fd` |
| accent (attention/agent) | `#ff9e64` | `#d20f39` |
| success | `#9ece6a` | `#40a02b` |
| warning | `#e0af68` | `#df8e1d` |
| error | `#f7768e` | `#d20f39` |
| info | `#7dcfff` | `#04a5e5` |
| paper sheet (layout/plot) | `#fb:faf7`-like white — use `#f7f7f2` sheet on dark | `#fbfaf7` |
| proposed ghost (model screen ≥3:1; print/SVG stays `#7C3AED`) | `#A78BFA` dashed | `#7C3AED` dashed |
| proposed ghost on paper sheet (both themes, ≥4.5:1) | `#5B21B6` dashed | `#5B21B6` dashed |
| focus ring / active underline (≥3:1) | `#7AA2F7` | `#4E5FD6` |
| paper-sheet ink (both themes, fixed) | `#1B222A` | `#1B222A` |
| on-paper selection / hover (both themes) | `#2F5FD0` / `#0B6E8A` | `#2F5FD0` / `#0B6E8A` |
| model-space selection / hover (light uses focus/hover for contrast) | primary `#7AA2F7` / accent | `#4E5FD6` / `#0B6E8A` |
| window marquee (select) | `#2F7FD1` solid | `#2e7de9` solid |
| crossing marquee | `#3f9d4a` dashed | `#40a02b` dashed |

Rules: semantic states keep a fixed hue identity across themes; never colour alone (icon/word);
focus ring uses primary at full strength with 2 px offset; selected geometry gets a tint plus an
outline; `PROPOSED` is always the fixed purple dashed ghost and never an issued style.

## Typography

- **Drawing + UI:** IBM Plex Sans 400 / 500 / 600 / 700 (OFL 1.1).
- **Command line / coordinates:** IBM Plex Mono 400 / 500 / 600.
- **Symbols fallback:** Noto Sans Math Regular; **CJK fallback:** Noto Sans CJK (lazy, by language).
- Licence files beside font binaries and in About → Licences. Fixed px scale (not fluid):
  chrome 11–13 px, panel titles 11 px semibold tracking +0.04em uppercase, drawing annotation
  by model/paper scale, command line 13 px mono, status bar 11 px sans tabular numerals.
- No display fonts in controls/data; body line length 65–75ch in Error Inbox details.

## Window shell (gpui, Rust)

Native Rust shell using **gpui** from Zed Industries (Apache-2.0, pre-1.0; Windows uses Win32 +
DirectWrite + GPU; AccessKit/UIA accessibility). A small gpui spike validates custom Canvas/
Element drawing of the plan viewport before UI-0. Layout: title bar + QAT; ribbon tabs
`Home · Insert · Annotate · View · Output`; drawing area with crosshair/pickbox, dynamic input,
snap markers, ghosts, `[Model][Layout1][+]`; right palettes Properties / Layers / Proposals /
Error Inbox; fixed bottom-left command line; status bar in AutoCAD order:
coordinates · Model/Paper · Grid · Snap · Ortho · Polar · OSNAP · OTracking · Dynamic Input ·
Lineweight · Selection Cycling · scale · Isolate Proposed · register chip · workspace · Clean Screen.

## Components and states

- Every control: default, hover, focus, active, disabled, loading (skeleton where content loads),
  error. One button shape; one form-control vocabulary; one icon family (Phosphor MIT + custom
  CAD glyphs); icons paired with words or accessible names.
- Command line: prompt, option list, bracketed default, history popup, inline echo. Dynamic input
  boxes use mono, 12 px, paper-mm 3 dp.
- Proposal card: actor chip, command summary, affected ids, register delta, ghost toggle,
  Accept (primary) / Reject / Edit. Accept = one undoable named edit.
- Error Inbox row: severity icon + word, source, plain message, status word, affected id, time/
  sequence; click highlights; filter by source/severity; copy/export; acknowledge. Not a toast.
- Empty states teach (Start tab: New / Open / Recent / Templates; empty Error Inbox: "No errors
  or skipped items in this plan"). Loading uses skeleton rows, never a centred spinner in content.

## Motion

150–200 ms state transitions only (panel reveal, command line suggestion, proposal ghost fade,
selection tint); no page-load choreography; reduced-motion honoured; motion conveys state, never
decoration. Load `animate`/`animation-performance` skills when implementing motion.

## Anti-goals

No modal-first workflows; no ribbon of dead buttons; no chat-app replacement for the command
line; no decorative gradients or neon; no custom scrollbars; no colour-only selection; no dark/
light default AutoCAD grey — the chosen themes carry identity while keeping the drawing dominant.
