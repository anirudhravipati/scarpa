# App start state (no plan open) and built-in examples

Status: normative contract (2027-01-01, owner request). In tandem with installation/updates,
the app must open in a proper default state with **no files open**, offering the examples we
already have as plans the user can open.

## Default state

- Launching `scarpa-ui` with **no plan path** opens the **Start state** — no plan buffer, no
  working-copy temp file, no silently created blank plan. (Current behaviour creates a blank
  A3 plan; that changes.)
- Launching `scarpa-ui plan.scarpa` (or `OPEN path` on the command line) still opens that plan
  directly, with all existing flags (`--theme`, `--tab`, `--sheet`, `--preferences`, `--demo`,
  `--smoke`, ...) unchanged. `--home` forces the Start state even if a path was given (used by
  capture/smoke).
- Shell chrome stays (ribbon, command line, status row, Error Inbox) but plan-dependent
  controls are disabled and honest: no plan name, no entity counts, no viewport model. Plan
  commands typed on the command line are refused typed: "no plan open — run NEW, OPEN <path>,
  or pick an example." (Exact wording up to implementer; must name the missing plan and the
  ways out.)
- Command line in Start state accepts at least `NEW` (create the blank A3 plan as the old
  default did), `OPEN <path>` (open a plan), and `HOME` (return to Start state when a plan is
  open? optional; if implemented must not discard unsaved edits — confirm flow like Open/New).

## What the Start state shows

1. Title **Scarpa** and one honest line: no plan open — start a new plan, open a plan, or pick
   an example.
2. Primary actions:
   - **New plan** — same blank A3 model+sheet starter as the previous default.
   - **Open…** — in-app path entry (OS native file dialog remains deferred): text field for a
     `.scarpa` path + Open button; missing/invalid/corrupt path shows a typed error in the
     Error Inbox and stays in Start state; unsupported content opens via the existing Error
     Inbox behaviour.
   - **Recent plans** — list from settings (see below), most recent first (max 8 stored, show
     up to 5); a missing recent file is marked unavailable and clicking reports a typed error
     instead of crashing; `Clear recent` clears the list and persists.
3. **Examples** gallery — cards for the built-in example plans, each with title, subtitle,
   short description and badge (see manifest). Clicking a card opens that plan.

## Built-in examples and discovery

- Source of truth: repo-root `examples/gallery.json` (schema `scarpa.gallery/1`) with entries:

```json
{
  "schema": "scarpa.gallery/1",
  "examples": [
    {
      "file": "kahn-served-servant-square.scarpa",
      "source_path": "examples/architects/kahn-served-servant-square.scarpa",
      "title": "Kahn — Served / Servant Square",
      "subtitle": "Louis Kahn study",
      "description": "Thick-wall square plan with four corner servant towers, deep circular openings, central piers and inlay, reflecting pool.",
      "badge": "Architect study"
    }
  ]
}
```

- The nine shipped examples: `examples/architects/*.scarpa` (six architect studies, titles
  and blurbs derived from `examples/architects/README.md`, with the honesty note preserved —
  original authored geometry, not surveys/architects' drawings) and `loop/ui/examples/*.scarpa`
  (three UI-0 examples: curves, model+sheet, tabs overflow, badges like `UI-0 example`).
- Discovery order:
  1. Installed bundle: beside the executable: `<exe dir>/examples/gallery.json` + files, or
     macOS `Scarpa.app/Contents/Resources/examples/` (`../Resources/examples` from
     `Contents/MacOS`).
  2. Dev fallback: repo checkout — `examples/gallery.json` resolved against repo root (cwd /
     exe ancestors / `CARGO_MANIFEST_DIR`), with `source_path` relative to repo root.
  3. If `gallery.json` is missing or unreadable: fall back to listing `*.scarpa` found in the
     examples directory (title = file stem) and report a typed warning; never crash, never
     hide the raw examples because the manifest is broken.
  4. Missing or corrupt example file on click: typed Error Inbox row, stay in Start state.
- **Opening an example never edits the shipped example file**: open the example through the
  existing open flow but drop the document path so the shell holds an unsaved working copy
  (title names the example; `SAVE` takes the Save-As path, never silently overwrites the
  example). Saving where the user chooses behaves normally.
- Packaging (`tools/xtask package`) copies the nine `.scarpa` files flattened into
  `<install>/examples/` with a generated `gallery.json` whose `file` matches the basenames
  (`source_path` omitted or equal to `file`); macOS inside `Scarpa.app/Contents/Resources/examples/`.

## Recent plans in settings

- Add optional `recent_plans: [string]` to `scarpa.settings/1` (default `[]`; missing field in
  existing settings is fine, no schema bump). Bounded: max 8 entries, each path capped to 1,024
  chars (settings caps respected), deduplicated by exact path, newest first.
- Record on successful open/save (paths through the existing open and save flows; not example
  working copies until saved). Ignore invalid/overlong entries on load honestly (typed warning
  row, no crash). Changing Recent settings persists atomically like other settings.

## Tests (required)

- Pure logic: gallery parse/resolution/fallback, example open target has no document path
  (Save requires Save As), recent-plans dedupe/order/cap/truncation/persistence.
- gpui tests: no-argument launch starts in Start state with no working temp plan; examples
  listed; opening an example loads model/sheets and Save prompts Save-As without touching the
  source file; corrupt/missing example yields typed Error Inbox row and stays in Start state;
  New plan creates the blank A3 starter (old default); Open path works and adds recent; plan
  command refused in Start state with honest message; recent missing file honest; `--home`
  flag.
- Existing tests that relied on the implicit blank plan must open a plan explicitly or call
  New first; update them deliberately (label the commit `Oracle-change:` with the reason).
- Screenshots: add `home-dark.png` / `home-light.png` (Start state with examples gallery) and
  keep existing screenshots working; release `--smoke` works from the Start state (no plan).

## Deferred

- OS native file dialogs (still deferred; path entry + recent + examples only).
- Drag-and-drop open, double-click `.scarpa` association beyond the installer hook.
- Thumbnails/preview rendering of examples in the gallery (cards are text/meta only initially;
  a rendered SVG thumbnail is a later polish).
- Updates Preferences surface (`docs/paper-loop/install-update.md` follow-up slice).
