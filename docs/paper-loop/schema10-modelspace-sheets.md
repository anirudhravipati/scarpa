# Schema 10 — true-size model space and scaled sheets/viewports

Principal decision 9: the first version separates true-size model space from scaled sheets.
Plan file schema bumps **9 → 10** (schema 8 and 9 files still load and migrate; writes always 10).
Commands, report, SVG render and the UI model/paper tabs move to the two-space model.

## Document model

- `Plan` root keeps: `schema`, `name`, `paper` (default sheet page size), `layers` (shared),
  `entities` = **model space** (true building size, µm; may exceed the page; bounded ±1e15),
  `sheets: Vec<Sheet>` (at least 1; declaration order = tab order), `next_id`.
- `Sheet` (all tokens: id ≤64 `[A-Za-z0-9_.#-]`, name token ≤64):
  - `id`, `name`
  - `paper: { width_um, height_um }` (positive, bounded)
  - `entities: Vec<Entity>` — **paper-space entities** of this sheet (titleblock, notes,
    paper-space annotations), same flat entity shape/ids/layers/state/provenance/validation as
    model entities; coordinates are sheet paper µm.
  - `viewports: Vec<Viewport>`
- `Viewport`: `id` (token unique within the sheet), `center_um` [x,y] (paper-space centre of
  the window), `width_um`, `height_um` (>0; window size on paper), `model_center_um` [x,y]
  (model point shown at the window centre), `scale_denominator` i64 (>0; 1:N — N=100 means
  1 model metre shows as 10 mm on paper), `rotation_mdeg` (default 0, |rot| ≤ 360000; rotates
  the model about `model_center_um` CCW in paper), `locked` bool (default false).
  - Unlocked viewport: window transform maps model p to paper:
    `paper = center + R(rotation) · ((p − model_center) / N)` (µm throughout; R CCW).
  - The viewport **clips** model geometry to its paper rectangle; viewport rectangles and
    frames are not plotted on the SVG sheet (only the clipped model + paper entities).
- Validation: sheet ids unique/nonempty; viewport ids unique within a sheet; viewport rect
  inside the sheet paper (center ± width/2, height/2 within 0..paper); widths/heights >0;
  scale_denominator >0 and bounded (≤ 1e9); rotate bounded; entity ids unique across model and
  all sheets; layers shared; existing entity validation unchanged. Paper entities may use the
  same layers; visibility/locked rules apply.
- **Migration:** schema 8 and 9 plans decode with `entities` unchanged (now model space) and a
  default sheet: `id: "layout1"`, `name: "Layout1"`, `paper: old paper`, `entities: []`,
  `viewports: [ { id: "vp1", center: page centre, width: old paper width, height: old paper
  height, model_center: page centre, scale_denominator: 1, rotation_mdeg: 0, locked: false } ]`.
  A full-page 1:1 viewport reproduces the old paper-space drawing exactly; old reports
  (lengths/areas/intersections over all entities) and renders (geometry positions) stay the
  same. Encoding always writes schema 10; header section_count becomes **8** (new section 8
  `sheets`, appended after next_id; ids 1..7 unchanged).
- SCMB section 8 `sheets`: Vec<Sheet> — for each: id str, name str, paper w i64, h i64,
  entities Vec<Entity> (same encoding as section 6), viewports Vec<Viewport> (id str, center
  x/y i64, width i64, height i64, model_center x/y i64, scale_denominator i64, rotation_mdeg
  i64, locked bool). Canonical rules unchanged; schema >10 Unsupported; schema 8/9 migrate;
  schema 8 already migrates via the existing v8 shape.
- JSON debug `scarpa.plan/1` gains top-level `sheets: [...]` with `entities` and `viewports`
  using the same flat entity fields/keys; old entities have new fields defaults as today.
- New plans/sensed import: `import-sensed` creates the same default sheet `layout1`/`vp1`
  full-page 1:1 (so the current loop/example/worker flow renders identically). `exec` on a
  newly migrated plan has that sheet; no empty-sheets plans are representable (validation
  requires ≥1 sheet).

## Commands (`scarpa.command/1`)

- Existing `drawing.*.create` gain optional `sheet_id` (absent/""/null = model space; present =
  create a paper entity on that sheet). Geometry/validation use the target space's coordinates
  (bounded ±1e15; for sheet entities must fit inside sheet paper? paper entities should lie
  within the sheet page — validate inside page for sheet entities; model entities anywhere).
  `drawing.copy/rotate/move/erase/accept/trim` find entities by id across model + all sheets
  (unique ids); geometry transforms in the entity's own space; trim stays line-line.
- `sheet.create` {id, name? (default id), width_um? (default plan.paper.width), height_um?}
  → adds empty sheet (no viewports; entities []); duplicate id typed.
- `sheet.viewport.create` {sheet_id, id, center_um, width_um, height_um, model_center_um,
  scale_denominator, rotation_mdeg? (0), locked? (false)} → validates rect inside sheet,
  id unique in sheet; returns viewport id.
- `sheet.viewport.set` {sheet_id, viewport_id, optional center_um/width_um/height_um/
  model_center_um/scale_denominator/rotation_mdeg/locked} — at least one field; revalidate.
- `sheet.viewport.delete` {sheet_id, viewport_id}.
- Catalog updates (27 → 32 entries: parallelogram..., sheet.create, sheet.viewport.create/set/
  delete; drawing.*.create arg `sheet_id` optional). Aliases: sheet.create alias `SHEET`? keep
  unique; avoid clashing existing.
- Render: `scarpa-loop render PLAN.scarpa OUT.svg [--sheet ID] [--paper WxH]`; default sheet =
  first sheet; `--sheet` selects by id (typed unknown). Compose: viewports first (each model
  entity transformed + clipped to viewport rect; transform handles rotation; layer visibility
  applies; PROPOSED ghost style; viewport rects not plotted), then sheet paper entities on top,
  then title/register block, deterministic. Legacy `--paper WxH` override: override the
  rendered sheet's page size but validate that all sheet paper entities and viewport rects fit
  in the override page (typed `geometry outside paper` otherwise); no output on failure.
  Existing 1:1 migrated plans render same geometry (clipPath wrapper allowed; bytes may change
  and will be re-pinned in new tests).
- Report: keep existing aggregate `entities total=... confirmed=... proposed=... lines=...`
  counting **all** entities (model + sheets; migrated plans unchanged); add after `paper` line:
  `sheets <n>` and for each sheet `sheet <id> entities=<n> viewports=<n> paper=<w> <h>`;
  lengths/areas/intersections: lengths/areas over all entities (ids unique), intersections
  computed separately within model space and within each sheet's paper entities (not across
  spaces; migrated plans = model only, unchanged). DERIVED unchanged rule.
- `export-json` includes sheets/viewports/paper entities. Existing `.scarpa` fixtures:
  schema 7 Building files still refused (not a plan); schema 9 plan fixture migrates to 10.

## UI (UI-0 follow-up)

- Parse schema-10 export-json: model entities + sheets/viewports/paper entities.
- `[Model][Layout1]…` tabs become real: Model tab shows model entities fit/zoom/pan; each
  sheet tab shows the composed sheet (viewport transforms/clipping + paper entities) at page
  view, with zoom/pan; switching tab preserves plan, updates status (View scale 1:N of active
  viewport if any, Model/Paper mode), drawing tools act in model space on the Model tab; on a
  sheet tab, drawing commands target that sheet's paper space (via `sheet_id`) for Text/polyline
  etc. where feasible; select/pan/zoom work in both. Opening schema-9 examples migrates via
  `scarpa-loop` export-json (default sheet shown; model tab shows the same drawing at 1:1).
- Status bar Model/Paper reflects active tab; `[+]`/sheet creation command optional via command
  line (`SHEET` / `sheet.create` recommended but not a blocker for UI-0.1); old plans display
  unchanged. Tests updated + new tests for sheet tab composition/viewport transform/clip.

## Tests (separate test/property pod) and eval

- Save a schema-9 fixture before changes: `loop/tests/fixtures/plan-schema9.scarpa` (current
  binary can generate one: sensed import with line/polyline/arc/circle/ellipse/spline/text +
  accept). Keep schema-8 fixture. Migration tests decode both → schema 10 → default sheet/viewport
  and re-encode bytes deterministically; reports/renders equivalent geometry.
- Schema-10 round-trip/re-encode/validation/invalid errors; sheet/viewport commands; viewport
  transform math (scale/rotation/clip), paper-entity creation with sheet_id, move/erase/accept
  across spaces; render sheet composition deterministic + clipping + rotation; report new lines;
  UI parsing/tabs; property suite: random sheets/viewports/entities round-trip, viewport
  transform invariants (scale 1:1 identity, translation, rotation), migration determinism.
- Eval: update existing scenarios for schema 10 header/schema-10 fixtures (their plans migrate);
  new `sheets_loop` scenario: create sheet, viewport at 1:100, model entities at true size + paper
  text/titleblock on sheet, render `--sheet`, report new lines + intersections, invalid sheet/
  viewport/scale/rotation/outside-page errors, migration of committed schema-9 fixture, catalog.
- Property tests updated/extended independently; routine Review 006 gates the slice.
