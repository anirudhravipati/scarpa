# Phase 1 fixture: authored ordinary house (synthetic)

**Status:** authored synthetic example, not a real named building and not a
survey. It exists to exercise Phase 1 geometry end to end (profiles, arcs,
holes, arbitrary yaw, levels, grids, profile extrusions, openings, derived
reports and cut-plane Plan/Section views) with honest provenance.

- Generator: `scarpa.examples.ordinary_house()` (`src/examples.blood`),
  emitted by `scarpa example ordinary-house examples/ordinary-house.scarpa.json`.
- Committed model: [`examples/ordinary-house.scarpa.json`](../examples/ordinary-house.scarpa.json),
  schema version 3.
- Committed renders (deterministic SVG, byte-checked against regeneration by
  `tests/phase1_tests.blood`):
  [`ordinary-house-axonometric.svg`](renders/ordinary-house-axonometric.svg),
  [`ordinary-house-top.svg`](renders/ordinary-house-top.svg),
  [`ordinary-house-elevation.svg`](renders/ordinary-house-elevation.svg),
  [`ordinary-house-plan-ground.svg`](renders/ordinary-house-plan-ground.svg)
  (`plan:ground:1200`), and
  [`ordinary-house-section-x6m.svg`](renders/ordinary-house-section-x6m.svg)
  (`section:x:6000:-x`).

## Provenance register

`FACTS 0 / DERIVED all computed quantities below / ESTIMATES 0; authored
synthetic example — not a real named building, not a surveyed building` (matching the caption register
`Model representation: nominal — not a surveyed building`). Every dimension is
a round design choice; no real building's dimensions, names, places or
architect's name are claimed.

- **FACTS:** none. No real-building measurement is asserted.
- **DERIVED (computed from this authored geometry, checked by tests):**
  levels (ground 0.000 m, upper +3.000 m, roof +5.700 m), grids A–D (lines
  parallel to Y, x = 0, 4, 8, 12 m) and 1–3 (lines parallel to X, y = 0, 3.5,
  7 m), element volumes/areas/opening areas in
  `scarpa.quantities.element_report`: south wall gross 17.01 m³, removed
  1.87425 m³, net 15.13575 m³, projected footprint 3.15 m², exposed boundary
  surface 128.9175 m² (the ground-floor door reaches the wall bottom edge, so
  that edge strip is removed and has no bottom reveal); north wall exposed
  boundary 134.86 m² with an interior window (box − 2·opening + reveal
  perimeter·thickness); upper slab net (11.5 × 6.4875 − π·0.8²) × 0.3 m³;
  curved screen quarter-annulus π/4·(1.4² − 1.25²)·2.7 m³; circular columns
  π·0.12²·2.4 m³; porch beam 0.3 × 0.3 × 5.2 m³ with projected footprint
  5.2 × 0.3 = 1.56 m²; rotated garden slab 4 × 3 × 0.15 m³ at origin
  (14.2, 1.5) m, disjoint from the main block (gap ≥ 0.4 m).
- **ESTIMATES:** none beyond the authored inputs themselves.

## What it contains

| Element | Geometry / representation |
| --- | --- |
| Levels / grids | 3 ordered levels, 2 grid families (A–D, 1–3); 18 level refs, 6 grid refs |
| `south-wall` | EnvelopeCoupled brick/insulation/gypsum wall (datum −Y, inward +Y) with 3 declared openings: door 1.0 × 2.1 m, two windows 1.8 × 1.4 m; each opening has a 24 mm `clear-glass` pane assembly flush at the declared host datum (windows are `Glazing layer`, the door is `Door infill layer`) |
| `north-wall`, `east-wall`, `west-wall` | FixedEnvelope projected-field stacks (EnvelopeCoupled is a −Y-datum rectangular-host contract only); north wall hosts one window |
| `partition-ground`, `partition-upper` | FixedEnvelope partitions; ground partition hosts a door |
| `slab-ground` | Rectangular extrusion slab (concrete), Plan datum +Z |
| `slab-upper` | Rectangular `Extrusion` minus a full-height circular `ProfileExtrusion` cut leaf — one evaluated rectangle profile with a circular hole (arcs) |
| `slab-roof` | Overhang rectangle profile extrusion (projected-field layers) |
| `curved-screen` | Quarter-annulus plan profile: two circular arcs (90°) and two radial lines, extruded vertically |
| `column-b`, `column-c` | Circular arc profiles extruded vertically |
| `porch-beam` | (y, z) rectangle profile extruded along `HorizontalX` |
| garden room (`garden-wall-*`, `garden-slab`) | Rectangular walls/slab placed in a 30° rotated frame at (14.2, 1.5) m, separated from the main block so all solids are disjoint (exact rectangular profile regions in the rotated frame; declared 1 µm rotation rounding) |

Declared spaces (`ground-interior`, `upper-interior`, `garden-interior`) are
boundary-id lists only. No rooms, thermal zones, sunlit areas or other
emergent regions are detected or inferred, and no room areas are claimed.

## Honest limits exercised

- The projected 1D thermal `quantity_report` refuses profile-extruded hosts
  with a typed `Unsupported`; geometry reports come from `ElementReport`.
- Profile extrusions carry no `EnvelopeCoupled` build-up; faces use the first
  declared stack material or the neutral poche role colour.
- Arc tessellation for drawing/cut clipping uses chords with sagitta at most
  500 µm (+1 µm rounding); areas, perimeters and volumes stay closed-form.
- The plan cut is at `ground.elevation_um + 1200 mm` and the section at
  x = 6 m looking toward −X; oblique section planes are typed `Unsupported`.
