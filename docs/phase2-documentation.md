# Phase 2 documentation: declared spaces, takeoff, schedules and sheets

**Status:** the Phase 2 documentation minimum over the authored synthetic
ordinary-house example — not a real named building and not a survey. It adds
declared floor areas (from authored footprints only), element takeoff,
schedules as deterministic queries, and sheets with titleblock and register
line. Schema version 4 introduced the space footprint and level binding;
the current schema is **version 5** (Phase 3 adds the optional provenance
ledger and the documented-reconstruction representation; every pre-v5 design
hash is unchanged). Nominal and as-built wording recorded below is unchanged
in Phase 3; the documented-reconstruction branch and the four principal
elevations are described in [docs/phase3-p1-exit.md](phase3-p1-exit.md).

## 1. Declared spaces and floor areas (no emergence)

`Space` stays a *declared* boundary list and never becomes an inferred room.
Schema v4 adds two optional, declared-only fields to `Space`
([`src/contracts.blood`](../src/contracts.blood)):

- `footprint: Option<Profile2D>` — an authored closed 2D floor footprint in
  world XY (integer micrometres; counterclockwise outer ring, clockwise
  holes; straight lines and circular arcs);
- `level_id: Option<str>` — a declared level binding for schedules.

Both are omitted from JSON when absent, so a migrated v1/v2/v3 building
persists without them and keeps its design hash (wall `6b222819a37c`, wave
`7577213a4a30`, layered `12c091dbb8d0`, highrise `eb6bdb1c8aa1`).

`scarpa.spaces` ([`src/spaces.blood`](../src/spaces.blood)) evaluates one
declared space (`space_report`, `space_reports`):

- **Area and perimeter come only from the authored footprint profile.** They
  are closed-form in the arc geometry (`Profile2D.area_m2`,
  `Profile2D.perimeter_um`), arc-exact and independent of chord tessellation.
  The report carries the honesty vocabulary `declared space, not an inferred
  room` and the basis `declared footprint profile (closed form, arc-exact)`.
- **A boundary list alone claims nothing.** Without a footprint the report has
  `floor_area_m2 = None`, `floor_perimeter_m = None` and the basis
  `no declared footprint: boundary list only (no floor area claimed)`.
- **Containment sanity check, not room detection.** When a footprint is
  declared, every listed boundary's geometry is evaluated and the footprint's
  tessellated bounds must lie inside their combined world XY bounds. This
  catches a footprint authored away from its boundaries; it never derives a
  boundary loop from walls, never flood-fills, never traces wall faces and
  never auto-detects a room.

Typed failures (all fail-closed — no partial report):

| Condition | Error |
| --- | --- |
| boundary id names no entity | `UnknownId { kind: "entity", id }` |
| `level_id` names no declared level | `UnknownId { kind: "level", id }` |
| footprint with an empty boundary list | `InvalidModel` (declared space `<id>` footprint requires at least one declared boundary reference) |
| open / incomplete ring, wrong ring orientation, self-intersecting ring, crossing / nested / stray holes | `InvalidModel` prefixed `declared space <id> footprint: …` |
| arc chord budget exceeded, coordinates outside the bounded domain | `Unsupported` prefixed `declared space <id> footprint: …` |
| footprint outside the evaluated XY bounds of its declared boundaries | `InvalidModel` (named bounds in the detail) |
| none of the declared boundaries carries evaluable geometry | `Unsupported` (feature `space boundary geometry`) |
| unsupported boundary geometry (e.g. a preserved mesh source) | the geometry's own typed `Unsupported` |

Schema migrations are explicit steps, never inference:
`migrate_v2_to_v3` returns a schema-3 building (validated against the content
contract), `migrate_v3_to_v4` returns schema 4 and validates it;
`Building.from_json` migrates v1 → current, v2 → v3 → v4 and v3 → v4. A
migrated space gains no footprint, no level and no area.

## 2. Element takeoff (`scarpa.schedules.takeoff_schedule`)

One row per evaluated boundary element that owns a geometry component (the
declared door/window infill panes are not element rows; they appear in the
opening schedule as infill layers), in declared geometry order:

| Field | Meaning |
| --- | --- |
| `entity_id`, `element_kind`, `level_id` | element identity; `element_kind` is the `ElementReport` label (`boundary:wall`, `boundary:slab`, …); `level_id` is the declared level ref (`""` = unassigned) |
| `gross_elevation_area_m2` | vertical outer-face area of a rectangular vertical outer leaf, walls and partitions only: a rectangular prism outer leaf or a four-line rectangular profile outer leaf (`max(side, side) × length`; opposite sides equal integer vectors and adjacent dot product zero at a declared 1e-9 relative tolerance). **Without declared openings** it is the largest vertical outer face (`max(dx, dy) × height`). **When the element hosts declared openings** it is the outer face the openings are cut in — the host-frame X extent × height (`dx × height`), because the supported aperture-host contract cuts declared openings on the faces normal to local Y of a transform-free host — so a deduction is never taken from a different face than the one the openings cut. `None` for every other element — never a guessed face |
| `opening_area_m2` | sum of declared door/window opening rectangles on this host (exact `width × height`) |
| `profile_cut_area_m2` | authored profile holes and declared full-height profile subtract cuts (exact closed-form) |
| `net_elevation_area_m2` | `gross − opening − profile cut` (clamped at 0 only for f64 noise); `None` exactly when gross is `None` |
| `gross_volume_m3`, `net_volume_m3`, `removed_volume_m3`, `plan_area_m2` | exact `ElementReport` values for the evaluated element |
| `basis`, `note` | short table category (`rectangular elevation outer leaf`, `non-rectangular profile`, `non-wall element`) and full sentence |

Declared openings on profile-extruded hosts are already rejected typed at
load by the aperture-host contract (`Unsupported`), so the takeoff never has
to claim an opening deduction against a profile host; curved and
non-rectangular profiles report `None` elevation with the explicit `basis`.
Per-level totals (`level_totals`) sum each declared level in declared level
order, then an unassigned `""` bucket when any row has no declared level;
each total carries `element_count`, `elevation_element_count`, gross/opening/
net elevation areas, net volume and plan area. Level totals are computed
from the unrounded row values, so they equal the row sums exactly
unrounded; printed rows and printed totals can differ by rounding (for
example the ordinary-house ground-level gross prints 266.355 m² while the
printed row values sum to 266.356 m²).

## 3. Schedules as queries (`scarpa.schedules`)

Typed records computed from the evaluated model — never hard-coded values:

- `space_schedule(building) -> SpaceSchedule` — rows, count with/without a
  declared footprint and the total declared floor area;
- `opening_schedule(building) -> OpeningSchedule` — rows with `opening_id`,
  `kind` (`door`/`window`), `host_id`, `host_kind`, `host_level_id`,
  `width_m`, `height_m`, `area_m2`, `sill_above_host_base_m`,
  `head_above_host_base_m` (from the host's evaluated world base z; `None`
  when the host has no evaluated bounds), `cut_attributed` (the declared cut
  node is active in the host subtract chain), `infill_layer_count`,
  `infill_materials`; plus door/window counts and total opening area;
- `takeoff_schedule(building) -> TakeoffSchedule` — section 2.

Phase 6 added `scarpa.families.type_schedule` and `instance_list` (schedule
kinds `types` / `instances`) and Phase 7 adds `materials_schedule` (kind
`materials`, the declared-material takeoff with declared conductivity and
density, closed-form volume, mass, cost and embodied carbon and `not claimed`
for missing declared values) — see [docs/phase6-families.md](phase6-families.md)
and [docs/phase7-assemblies.md](phase7-assemblies.md) §3. The Phase 2 kinds
above and their register counts are unchanged.

`render_schedule_text` writes a deterministic plain-text table
(`|`-separated columns with a header listing the column names) and
`render_schedule_svg` a deterministic SVG table. The SVG column widths are
**measured from the actual content** (header text at 11.5 px bold, cell text
at 10.5 px regular, plus a fixed 12 px pad) with the conservative em-width
estimate `scarpa.scene.text_width_em`, so headers never collide with each
other or with cell values; the table spans a 1064 px table width (slack goes
to the last column) and the canvas widens deterministically when the
measured columns need more room (`width = table + 2 × 28 px`; the takeoff
table is 1165 px wide). Header, register, basis and footer text wrap to the
canvas width; content that would need more than the deterministic 2600 px
table budget fails typed (`Unsupported`, feature `schedule table width`)
rather than overlapping. Both start with the schedule title, building id and
name, `Model: schema v<n> | design <12-hex digest> | units: m, m2, m3 | values
printed to 0.001` (v4 in the Phase 2 files; current models print v5), the register line and the basis/notes, then the table and
totals. `host_level` in the opening schedule is the host element's declared
level (the store does not model a separate opening storey, so an upper-storey
window hosted in a ground-storey wall prints the host's level, e.g.
`south-window-upper` → `ground`). No wall clock, date, randomness or external
asset: the same building always produces byte-identical output.

### Register rule

Every output prints `FACTS 0 / DERIVED n / ESTIMATES 0; derived from the
declared nominal model — not a survey and not the real building` (an
as-built representation keeps `FACTS 0` with an explicit note that surveyed
facts are not counted by this milestone). Phase 3 adds the
**documented-reconstruction** branch: `FACTS k / DERIVED n / ESTIMATES e;
reconstruction from published dimensions — not a survey; not the real
building`, where `k` and `e` are the model's declared ledger counts (see
[phase3-p1-exit.md](phase3-p1-exit.md)). For nominal and as-built models `n`
is unchanged: the number of numeric model-derived values printed **on that
output**:

| Schedule | `n` counts |
| --- | --- |
| spaces | per row: `boundary_count`; plus `floor_area_m2` and `floor_perimeter_m` when a footprint is declared; plus 4 totals (rows, with-area, without-area, total area) |
| openings | per row: width, height, area and infill layer count; plus sill and head when evaluated; plus 3 totals (doors, windows, total opening area) |
| takeoff | per row: opening area, profile-cut area, gross/net/removed volume and plan area; plus gross and net elevation area when present; plus 7 per-level total values (element count, elevation element count, gross/opening/net elevation area, net volume, plan area) |
| types (Phase 6) | per row: instance count, total area, total volume; plus 2 totals (type count, instance count) |
| instances (Phase 6) | per instance: 3 origin coordinates, yaw, area, volume; plus 1 total (instance count) |
| materials (Phase 7) | per row: conductivity; plus density, total volume, mass, cost and embodied carbon when claimed; plus the declared material count and each claimed total (volume, mass, cost, carbon) — `not claimed` values are not counted and never summed |

Values are printed rounded to `0.001` (mm, 0.001 m², 0.001 m³), half away
from zero, locale-free.

## 4. Sheets with titleblock and register line (`scarpa.sheet`)

`render_sheet(building, SheetSpec)` composes a deterministic SVG sheet:
A2 landscape 594 × 420 mm (`viewBox 0 0 594 420`, 1 unit = 1 mm), 1–6 panels
in a deterministic grid, and a 128 mm titleblock column.

**Panels:**

- `SheetPanel.View { view, scale_denominator }` — a view from the same core
  Scene as the diagnostic renderer, drawn at **exact** scale 1:N
  (`scarpa.render.render_view_panel`: 1 m on the model = 1000/N mm on the
  sheet, centred in its panel with millimetre stroke widths, dashed declared
  datum/grid annotations and an exact-scale bar with the scale label). A
  view that does not fit its panel fails typed `Unsupported` (feature
  `sheet view scale`) — it is never rescaled, clipped or distorted. (Phase 3
  successor: `render_view_panel` had been subtracting `min_u` twice — once in
  the `Projector`, which every projection path already reads, and again in
  `ox` — so panels whose projected u had a negative minimum were shifted
  right; `ox` is now `rect_x + (rect_w - need_w) * 0.5` and every panel is
  centred. See [phase3-p1-exit.md](phase3-p1-exit.md).)
- `SheetPanel.Schedule { kind }` — a compact table of the spaces, openings
  or takeoff schedule computed from the model; a schedule with too many rows
  for its panel fails typed `Unsupported` (feature `sheet schedule fit`)
  rather than truncating.

**Titleblock** (top to bottom): `SCARPA` mark; sheet id (font 9.0 mm, must
fit one line) and wrapped title; project/building (`id — name`); model
(`schema v<n> | design <digest> | units: m, m2, m3 | nominal source, not a
surveyed building` for a nominal model (v4 in the Phase 2 file, v5 now), or `… | includes as-built survey
representation; surveyed facts not counted` when any geometry source
declares an as-built representation — the same branch the register line
uses); exact scales (`1:N means 1 m on the model = 1000/N mm on the sheet`);
declared level datums (`Ground floor +0.000 m; …`); panel list; the register
line; notes (`Deterministic SVG: no date, wall clock, timestamps or external
assets. Flat colours are diagnostic evaluated-material colours, not a
photoreal rendering; cut poche is a flat cut-plane fill.`); and a material
colour key listing the materials actually drawn across the view panels (plus
the neutral / cut poche role when used). Every titleblock value wraps by
measured width inside the 120 mm column (long unbroken tokens are
hard-wrapped at code-point boundaries); the sheet id, title lines, label
values and material ids are checked against the column width with
`scarpa.scene.text_width_em` and fail typed `Unsupported` (feature
`sheet titleblock fit`) if a line cannot fit — text is never drawn across
the page. The column's vertical extent is checked the same way.

**Register line:** `FACTS 0 / DERIVED n / ESTIMATES 0; model-derived drawing
from the declared nominal model — not a surveyed drawing` (an as-built
representation reads `model includes as-built survey representation;
model-derived drawing, surveyed facts not counted`; a documented
reconstruction reads `FACTS k / DERIVED n / ESTIMATES e; reconstruction from
published dimensions — not a survey; not the real building` — the titleblock
Model line says `documented reconstruction from published dimensions — not a
survey; not the real building` instead of `nominal source, not a surveyed
building`), where `n` = one
per view panel plus the numeric cells printed in embedded schedule tables
and their totals. Embedded schedule panels print the same numeric cells as
the standalone schedules except that the spaces panel has no
`boundary_count` column: its numeric values are 2 per footnoted row (area,
perimeter when declared) plus **4 totals** (declared-space count, with-area
count, without-area count, total floor area). Examples for the ordinary
house: the A101 sheet (2 views + 5 opening rows × 5 numeric cells + 3 totals)
= 30; a spaces-panel-only sheet = 14; an openings-panel-only sheet = 28; a
takeoff-panel-only sheet = 77; the A102 sheet (spaces + takeoff + one
axonometric view) = 14 + 77 + 1 = 92.

**Typed sheet failures:** empty sheet id/title or no panels → `InvalidModel`;
more than 6 panels (`Unsupported`, feature `sheet panel count`); zero scale
denominator (`InvalidModel`); unknown plan level (`UnknownId { kind: "level" }`);
view too large (`Unsupported`, `sheet view scale`); schedule too tall
(`Unsupported`, `sheet schedule fit`); a panel caption wider than its cell
(`Unsupported`, `sheet panel caption fit`); a schedule table cell wider than
its measured column, including wrapped note lines (`Unsupported`, `sheet
table cell fit`); any titleblock text (sheet id at font 9.0, title lines,
label values, material key) wider than the 120 mm column or a titleblock
that does not fit vertically (`Unsupported`, `sheet titleblock fit`). Nothing
is written to the output path before the whole sheet is computed. A sheet
with no view panels (schedule-only) builds no Scene and therefore also works
for a building with no evaluable geometry; a sheet with view panels needs
an evaluable Scene (unsupported geometry keeps its typed error). On panels
with datum labels, section/elevation datum labels are right-aligned just
before the datum line's left end when the panel margin allows (outside the
section geometry, in the left panel margin); the standalone diagnostic render
reserves a left gutter for the same purpose. **Phase 4 successor:** a panel
whose centred placement would put a horizontal level datum label box over
drawn geometry (long plants that fill the panel leave no left margin) now
reserves a left gutter instead — the panel geometry shifts right by the least
amount that keeps every horizontal level label clear of the polygon boxes
(right-aligned before the line start when it fits, else flush at the left clip
edge), and a gutter that cannot fit fails typed `Unsupported` (`sheet view
scale`). Panels whose labels already sit clear are unchanged (zero shift), so
the Phase 2/3 sheets keep their exact bytes. Neither path draws a mask or
knockout rectangle over evaluated geometry (see [render.md](render.md)).

## 5. CLI

```powershell
# Schedules: text or SVG chosen by the output extension.
.\build\scarpa-phase2.exe schedule examples\ordinary-house.scarpa.json docs\schedules\ordinary-house-spaces.txt spaces
.\build\scarpa-phase2.exe schedule examples\ordinary-house.scarpa.json docs\schedules\ordinary-house-openings.svg openings
.\build\scarpa-phase2.exe schedule examples\ordinary-house.scarpa.json build\house-takeoff.txt takeoff

# Sheet: SHEET_ID, TITLE, then 1..6 panels; PANEL = VIEW[@<scale_denominator>] or schedule:<kind>.
.\build\scarpa-phase2.exe sheet examples\ordinary-house.scarpa.json docs\renders\ordinary-house-sheet-a101.svg A101 "General arrangement: plan, section and door/window schedule" plan:ground:1200@100 section:x:6000:-x@100 schedule:openings
```

`VIEW` uses the render view syntax (`axonometric`, `top`, `elevation`,
`plan:<level_id>[:<cut_height_mm>]`, `section:<x|y>:<offset_mm>:<+x|-x|+y|-y>`);
`@N` sets the scale denominator (default `100` = 1:100). Exit codes follow
the CLI contract: `0` success; `2` usage error (wrong argument count, wrong
schedule extension, unknown schedule kind, a sheet output path not ending
in `.svg`, unparseable panel or denominator);
`1` typed model/IO failure with a `scarpa schedule for <path>: …` or
`scarpa sheet for <path>: …` stderr diagnostic and **no output file**.

## 6. Ordinary-house example and committed artifacts

`examples/ordinary-house.scarpa.json` is persisted at schema v5 (Phase 2 wrote
it at schema v4; the Phase 3 schema bump changed only the `schema_version`
line in the model and the `Model: schema` line in the committed schedules and
the A101 sheet) with five declared spaces carrying authored footprints and the
phase-neutral building name “Two-storey house with garden room (authored
synthetic example, not a surveyed building)”. Geometry, levels, grids and
annotations are unchanged; the design identity changed twice: the declared
spaces (`5a7fb77380a2` → `d0e3ad6c57bc`), then the neutral name
(`d0e3ad6c57bc` → **`13be9e55ca69`**).
The five committed `ordinary-house-*.svg` diagnostic renders were regenerated
for the name and digest lines; the section and elevation renders were
then regenerated once more for the left datum-label gutter (see
[render.md](render.md)) — labels in the gutter clear of geometry and no
knockout rectangles. The sheet, plan, top and axonometric renders, and the
wall and wave-field SVGs, are byte-identical between the two steps. Phase 3
adds three more ordinary-house renders (the other three principal
elevations, `ordinary-house-elevation-{plus-y,plus-x,minus-x}.svg`) and
leaves every file listed here byte-unchanged except the schema-v5 model line
noted below.

| Declared space | Footprint | Closed-form area | Perimeter |
| --- | --- | --- | --- |
| `ground-south-interior` | 11.5 × 3.9375 m rectangle minus the curved-screen quarter-annulus hole (two arcs) | 45.28125 − π/4·(1.4² − 1.25²) = 44.969054 m² | 2(11.5 + 3.9375) + π/2·(1.4 + 1.25) + 0.30 = 35.3376 m |
| `ground-north-interior` | 11.5 × 2.4 m rectangle | 27.6 m² | 27.8 m |
| `upper-south-interior` | 11.5 × 3.9375 m rectangle minus the circular atrium hole (r = 0.8 m) | 45.28125 − π·0.64 = 43.270631 m² | 2(11.5 + 3.9375) + 2π·0.8 = 35.9015 m |
| `upper-north-interior` | 11.5 × 2.4 m rectangle | 27.6 m² | 27.8 m |
| `garden-interior` | 3.6 × 2.6 m rectangle in the 30° room frame, authored in world XY (1 µm rounding) | 9.36 m² | 12.4 m |

Total declared floor area 152.7997 m². The ground and upper floors are split
by their declared partitions into south and north rooms; the curved screen
and the atrium are deducted as authored holes. Nothing is inferred.

Committed Phase 2 artifacts (all byte-checked against regeneration by
`tests/phase2_tests.blood`):

- [`examples/ordinary-house.scarpa.json`](../examples/ordinary-house.scarpa.json)
  — schema v5 (only the schema line changed from the Phase 2 v4 file), five declared spaces; design digest `13be9e55ca69`;
- [`examples/wave-field-roof.scarpa.json`](../examples/wave-field-roof.scarpa.json)
  — schema line only (3 → 4 in Phase 2, 4 → 5 in Phase 3); geometry, digest
  (`7577213a4a30`) and renders unchanged;
- [`docs/schedules/ordinary-house-spaces.txt`](schedules/ordinary-house-spaces.txt)
  and [`.svg`](schedules/ordinary-house-spaces.svg) — `FACTS 0 / DERIVED 19 / ESTIMATES 0`;
- [`docs/schedules/ordinary-house-openings.txt`](schedules/ordinary-house-openings.txt)
  and [`.svg`](schedules/ordinary-house-openings.svg) — `FACTS 0 / DERIVED 33 / ESTIMATES 0`;
- [`docs/schedules/ordinary-house-takeoff.txt`](schedules/ordinary-house-takeoff.txt)
  and [`.svg`](schedules/ordinary-house-takeoff.svg) — `FACTS 0 / DERIVED 149 / ESTIMATES 0`;
  the takeoff SVG canvas is 1165 px wide (measured columns) and the table is
  wrapped to it;
- [`docs/renders/ordinary-house-sheet-a101.svg`](renders/ordinary-house-sheet-a101.svg)
  — sheet `A101` "General arrangement: plan, section and door/window
  schedule": plan cut `plan:ground:1200` at 1:100, section
  `section:x:6000:-x` at 1:100 and the door/window schedule;
  `FACTS 0 / DERIVED 30 / ESTIMATES 0`; the section datum labels sit in the
  left panel margin, right-aligned before the datum line start. (Phase 3
  successor re-centred the section panel: its polygon x range moved 9.00 mm
  left from 310.25..392.25 to 301.25..383.25 mm and the datum labels from
  x = 276.98 / 278.43 / 286.38 to 267.98 / 269.43 / 277.38 mm; the plan panel
  and every other artifact are unchanged.)

## 7. Provenance register

`FACTS 0 / DERIVED all computed quantities above / ESTIMATES 0; authored
synthetic example — not a real named building, not a surveyed building`.
Every declared space, takeoff row, schedule row and sheet value is derived
from this authored geometry; no surveyed measurement, real building name,
place or architect's name is claimed.

## 8. Honest limits (typed Unsupported / not claimed)

- **Diagnostic datum labels are bounded and fail closed.** A section or
  elevation in the standalone diagnostic reserves a left gutter for its level
  labels (bounded to 360 px of the 720 px fit width). A level label too wide
  for that budget (roughly 36 em, e.g. a 35-character all-capital level name)
  fails typed `Unsupported` (feature `datum label gutter width`) with no
  output file; the fit also refuses a non-positive scale (`non-positive view
  fit scale`). The sheet path fails earlier on `sheet panel caption fit` for
  the same labels.

- **No emergent rooms or area inference.** A room must be declared (space ids
  and boundary references plus an authored footprint). There is no wall-loop
  tracing, flood fill, adjacency, thermal zone or zone detection.
- **No surveyed-fact accounting for nominal or as-built models.** `FACTS` is
  always 0 and `ESTIMATES` is always 0 for nominal and as-built models in
  this milestone: nominal models assert no surveyed fact, and schedule values
  are computed rather than estimated. An as-built representation is reported
  honestly as not counted. (Phase 3 adds the declared ledger channel for
  documented reconstructions only; a nominal model that declares facts is
  rejected — see [phase3-p1-exit.md](phase3-p1-exit.md).)
- **Elevation takeoff only for flat rectangular outer leaves** (walls and
  partitions). Curved, annular or non-rectangular profiles (e.g. the curved
  screen) report no elevation area with an explicit basis; non-wall elements
  (slabs, roofs, columns, beams) report volumes and plan area only. A
  declared opening must lie on the face the aperture-host contract supports
  (normal to local Y on a transform-free rectangular host); an opening-hosted
  element therefore takes its gross elevation face from the host-frame X
  extent × height, while an element without declared openings uses its
  largest vertical outer face.
- **A building with preserved Mesh geometry cannot produce a takeoff
  schedule.** `element_report` evaluates the mesh source and returns its
  typed `Unsupported`, which fails the whole takeoff (exit 1, no output
  file) — fail-closed and consistent with the evaluator contract; a schedule
  is never partially computed or silently skipped.
- **No dimension strings, door leaf/swing or window sill/head graphics,
  section markers, grid bubbles, or general annotation authoring** beyond the
  declared dashed datum/grid lines, panel captions, scale bars and the
  titleblock.
- **Elevations as of Phase 2 were direction −Y only** (`DirectionalElevation`).
  Phase 3 adds the other three cardinal elevations (`elevation:+y`,
  `elevation:+x`, `elevation:-x`) and a sheet that composes all four; compass
  naming remains unimplemented because no interpreted site north exists (see
  [phase3-p1-exit.md](phase3-p1-exit.md)).
- **Sheets are fixed A2 landscape** with 1–6 panels; there is no paper-size
  selector, viewport zoom, or sheet template library, and a sheet is a query
  result, never a persisted document or part of `design_hash`.
- **No external assets, fonts, rasters, PDF export, viewer or CI.**
