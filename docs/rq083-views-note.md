# RQ-083 working note: the affected views (incremental view maintenance)

This is a working note of the views engineer; it is **merged into
`feature/rq083-views` (the PR branch)**, not a separate deliverable. The
branch is `feature/rq083-views`, merged with `feature/rq083-graph`
head `8d1ac00` (merge commit `6d1bca3`, no conflicts; the bench section of
`src/main.blood` keeps both the graph worker's verbs and the views verbs; the
graph worker's files `edit_graph.blood`, `spine.blood`, `families.blood`,
`edit_graph_tests.blood` are taken from the graph branch). The captain folds
the final wording into `docs/performance.md` (§ M-spine D7, the RQ-083
follow-up subsection) and `docs/sdk.md`. This note records which views are in
the leg, how the cache maintains them, why each maintained view equals its
from-scratch function bit for bit, what the controls are, and the measured
numbers.

## The views in the leg

1. `scarpa.families.instance_views(building)` — per-instance rows, declaration order.
2. `scarpa.families.instance_list(building)` — same rows grouped by declared type
   order, declaration order within each type.
3. `scarpa.families.type_schedule(building)` — declared types with counts and
   closed-form area/volume totals.
4. `scarpa.schedules.takeoff_schedule(building)` — per-element takeoff rows and
   per-level totals.
5. `scarpa.schedules.materials_schedule(building)` — declared materials with
   volume, mass, cost and embodied carbon.
6. `scarpa.schedules.opening_schedule(building)` — declared door/window openings
   with host, size, area, sill/head and infill layers.
7. `scarpa.schedules.space_schedule(building)` — declared spaces with declared
   footprint floor areas.

Not in this leg, stated plainly (the module header and the bench output say so
too): `scarpa.quantities.element_report(s)` on the changed rows (per-row
geometry mesh/volume hash; spike floor 0.025 ms/row × 9,542 rows ≈ 239 ms for
the changed rows of an edit-type; a single element 0.025 ms is fine as a
query), `scarpa.scene.build_scene` (spike floor ~1,065 ms) and
`scarpa.render.render_building` (spike floor ~13,657 ms on the loaded spike
host): the GPU/render side. Those floors are quoted, not improved. (The raw
`views` evidence files `rq083-views-2026-12-30.txt`, `rq083-views-merged-2026-12-30.txt`
and `rq083-sweep-2026-12-30.txt` were written by the exe before the bench text
fix and still show its old wording "about 248 ms"; the product is
0.025 × 9,542 ≈ 239 ms.)

## What was built

- `src/edit_views.blood` (`scarpa.edit_views`):
  - `ElementFacts` — every `ElementReport` field except the two geometry hashes
    (`geometry_mesh_hash`, `geometry_volume_hash`). `ElementFacts.equal_report`
    compares a facts record with the real report field by field with `==`.
  - `element_facts(building, entity_id)` — the lean facts. For a single-node
    `Extrusion` tree under a quarter-turn frame that hosts no declared openings
    (the wall/column/slab/opening-pane case) it computes the closed forms with
    the same formulas and f64 operation order as `element_report`:
    `Evaluation.volume_m3` for net, `Tree.outer_gross_volume_m3` for gross
    (source rectangle w x d x h, untransformed), `removed = gross - net` when
    positive, `boxes_exposed_surface_m2` for a single box (face sum, no shared
    face), `footprint_union_m2` for the single rectangle, and `stack_mass_kg`.
    Everything else — profile extrusions, height cells, subtract chains (hosts
    with opening cuts), multiple nodes, non-quarter-turn frames — falls back to
    the real `scarpa.quantities.element_report` and maps its fields. Same typed
    errors as `element_report` (`UnknownId` for a missing entity/geometry
    component, `InvalidModel` for the solids budget, the geometry's own
    `Unsupported`). `element_facts_lean` says which path a row takes.
  - `ViewCache` — the seven materialised views plus the per-geometry-row facts
    cache (`ViewFacts`: element kind, net/gross/removed volume, plan area, cut
    opening list; `MaterialRowFact`: active/uniform guard, net volume, per-layer
    material index + volume/cost/carbon deltas, unclaimed material indices),
    static index maps (type map, type -> instance declaration indices, instance
    -> type/geometry/opening/space/host-geometry rows, opening entry, hosted
    openings, space-boundary and resolved flags, geometry row -> takeoff row,
    row kind/stack/level/hosts-openings, list positions in the grouped order,
    material index, declared level refs), the takes level buckets (level ids in
    order plus the unassigned "" bucket, each with its ascending row indices),
    cached space-boundary world bounds and footprint bounds, and the building
    identity (id, table shape) + design digest the cache matches.
  - `ViewCache.build(building)` — one-time cold build: calls each from-scratch
    view once, builds the per-row facts cache (lean path or fallback), the
    statics and the cached boundary bounds. Not in the 20 ms leg.
  - `ViewCache.update(mut cache, building, digest, affected)` — incremental
    maintenance:
    1. Identity check: building id and 10 table counts must match the cached
       shape; `digest` must be non-empty; `digest == cached digest` with a
       non-empty affected list is refused typed (the cache already matches that
       design, so the list cannot describe a change from it). All stale failures
       are `ModelError.InvalidModel` with detail starting "view cache stale".
    2. `classify_affected`: each affected id is looked up as an instance (its
       type row, geometry row, opening entry, hosted opening entries, space
       entry, boundary flag, host geometry row), else as a geometry row, opening
       entry, opening host, space entry or space boundary. Lists are sorted and
       de-duplicated.
    3. Facts: the affected geometry rows are recomputed (`row_facts_at`: lean
       closed forms or the real `element_report`, plus the materials
       contribution). Affected space-boundary ids get their cached bounds
       refreshed.
    4. Spaces: a directly affected space entry is recomputed through
       `scarpa.spaces.space_report`; a space that declares a changed boundary
       only re-checks containment against the union of its boundaries' cached
       world bounds (its row values come from its declared footprint, so an
       unchanged footprint keeps its row; a failed check re-runs `space_report`
       for the typed failure or the refreshed row). Totals are re-summed over
       all rows in row order.
    5. Openings: affected opening entries (by id or hosted on an affected
       entity) are rebuilt with the same row computation as
       `opening_schedule` (checked rectangle, width/height/area, host world
       bounds via `evaluated_world_bounds` for the sill/head, cut attribution
       via `has_reachable_subtract`, infill layers/materials, kind label,
       declared host level, storey text); door/window counts and total area
       are re-summed in row order.
    6. instance_views / instance_list: affected instance rows are recomputed
       from the current declarations and the cached row facts and written in
       place (declaration order for `instance_views`, the grouped position
       from `list_pos` for `instance_list`).
    7. type_schedule: each affected type row is re-summed over all instances of
       the type in declaration order from the cached `instance_views` — the
       from-scratch accumulation order, never `+=` deltas.
    8. takeoff: affected geometry rows (not opening panes) rebuild their row
       via `takeoff_row_at` (opening area vs profile-cut area split,
       `gross_elevation_area_m2` replica — single-node fast path plus the
       general walk — net elevation and the basis/note strings, from the cached
       facts and row statics); level totals are re-summed over each bucket's
       rows in ascending row order.
    9. materials: the affected rows' material contributions are recomputed from
       the new net volume, then the whole schedule is re-summed over all
       geometry rows in geometry-row order with the from-scratch operations
       (per-layer deltas in layer order, uniform total, non-uniform unclaim),
       and the material rows, mass (`volume * density`) and claimed totals are
       built in material declaration order.
    10. `cache.digest = digest`.
  - `ViewCache.update_phased` — the same update with `std.sys.Clock.now()`
    around each phase, for `bench … views-breakdown`.
  - `ViewCache.views_equal(building)` -> `ViewEquality` — each of the seven
    maintained views compared with the from-scratch function by `==`;
    `ViewEquality.all` and `ViewEquality.line` for the bench.
- `src/main.blood` (bench section only): `bench <fixture> views` and
  `bench <fixture> views-breakdown`. Existing verbs untouched.
- `tests/edit_views_tests.blood` (6 tests at the merge; 5 from `43592c4` on — the
  spine-10k full view-equality test, added at `382e1c9`, was removed at
  `43592c4`, see Gates and the measurement in `docs/performance.md`; the 43592c4
  commit subject reads "split …" but its message and the file header record that
  the test was removed; no existing test changed).

## Equality: why the maintained views equal from-scratch

Every numeric field is either copied from the same closed-form computation
(same integer differences, same f64 multiplication/division order) or read
from the real `element_report`; every sum is re-accumulated in the exact order
of the from-scratch loop (declaration order for type rows, row order for
takeoff buckets and opening/space totals, geometry-row order then material
declaration order for materials). String fields are the schedule's own
constants; the two private helpers `scarpa.schedules` keeps to itself
(`storey_text`, `gross_elevation_area_m2`, `rectangular_profile_sides_um`) are
replicated in `edit_views` (the brief's preference: no edits to
`schedules.blood`; the files the graph worker owns are untouched).

## Controls (tests)

- No-op edit (zero-offset move): empty `affected_ids`, same digest; `update`
  leaves all seven views value-equal to their pre-update clones, digest
  unchanged, `views_equal` true.
- Different building (`spine-10k` against a cache built for
  `office-archetype-families`): typed `InvalidModel` "view cache stale"; cache
  untouched and still equal to its own building.
- Stale digest with a non-empty affected list (replaying the old digest after
  a real edit): refused typed, cache untouched.
- Empty digest: refused typed.
- Wrongly-maintained view control: after a real edit, `update` with the new
  digest and an empty affected list is accepted as a no-op (that is what the
  cache holds: the old views at the new digest); `views_equal` reports
  `instance_views=no`, `type_schedule=no`, `takeoff=no`, `materials=no`,
  `all=no`. A fresh cache updated with the real change set equals from-scratch.
- `element_facts` vs `element_report`: every geometry row of spine-10k (9,881:
  9,832 lean, 49 host fallbacks), office-archetype-families (360: 311 lean, 49
  fallbacks) and hapco-house-26-4 (profile rows: fallback, equal); a room
  instance fails typed `UnknownId { kind: "geometry component" }` like the
  report.
- Rebuild equals maintained: a second `ViewCache.build` on the edited building
  has the same seven views and digest as the maintained cache.

## Numbers (see `examples/spine/rq083-views-2026-12-30.txt`)

### Merged tree (final unified evidence: `examples/spine/rq083-views-merged-2026-12-30.txt`)

Merge commit `6d1bca3` (`feature/rq083-graph` at `8d1ac00` merged into
`feature/rq083-views`; no conflicts; `src/main.blood` keeps both the graph
worker's verbs and the views verbs). On the merged tree: `blood check
--all-errors` ok; `blood lint src tests` 0 findings (whole tree); `blood build
exe` ok; targeted tests at the merged tree `edit_views` 6/6, `edit_graph`
12/12, `spine_edit` 4/4; at the final head (`43592c4`) `edit_views` 5/5 (the
spine-10k full view-equality test removed, see Gates), `edit_graph` 13/13,
`spine_edit` 4/4.
All three evidence runs on the quiet host (GPU quiet before and after; CPU load
0–4 % before, 0–1 % after):

| line | `views` run 1 | `views` run 2 | `edits` run 1 |
|---|---:|---:|---:|
| Session.open (one-time) | 67.0 ms | 78.8 ms | — |
| ViewCache.build (one-time) | 1407.1 ms | 1345.3 ms | — |
| facts-equality (9,881 rows: 9,832 lean, 49 fallback) | yes | yes | — |
| views-20 edit-type p50 / p95 / max (9,542 affected) | 12.1 / 16.1 / 16.1 ms | 11.2 / 14.4 / 14.4 ms | — |
| views-20 move-instance p50 / p95 / max (1 affected) | 0.8 / 1.2 / 1.2 ms | 0.8 / 2.4 / 2.4 ms | — |
| views-20 mixed p50 / p95 | 1.2 / 13.3 ms | 2.4 / 14.1 ms | — |
| Session.apply in the views run: edit-type p50 / p95 | 36.2 / 45.8 ms | 36.5 / 42.3 ms | — |
| Session.apply in the views run: move p50 / p95 | 11.0 / 13.9 ms | 10.9 / 15.3 ms | — |
| views equality after last edit-type and last move-instance | yes | yes | — |
| `edits` mixed p50 / p95 | — | — | 12.3 / 33.8 ms |
| `edits` edit-type p50 / p95 | — | — | 31.3 / 34.8 ms |
| `edits` move-instance p50 / p95 | — | — | 10.9 / 12.3 ms |
| `edits` full-rebuild control p50 | — | — | 214.4 ms |

Design `35b6dcd368a4` in every run (`edits`: equals full rebuild yes; views:
cached digest matches session yes). The graph branch's pass-4 edit speed is
visible in the views run's Session.apply lines (edit-type p50 36 ms).
The captain's back-to-back sweep (`examples/spine/rq083-sweep-2026-12-30.txt`)
adds two more quiet `views` runs on the same tree: edit-type views update p50
12.5 / 10.5, p95 14.7 / 13.6 ms; move p50 0.7 / 0.6, p95 2.7 / 2.5 ms;
equality all=yes in both; `Session.open` 59.0 / 56.3 ms, `ViewCache.build`
1448.6 / 1357.6 ms.
On the merged tree the views leg stays at or under target: edit-type p95
14.4–16.1 ms (target ≤ 20 ms; one run slightly above the 15 ms ideal), move
p95 1.2–2.4 ms (target ≤ 5 ms).

### Views branch before the merge (`examples/spine/rq083-views-2026-12-30.txt`)

Raw evidence file records every attempt's command, `gpu_use.ps1` verdict before
and after, CPU load before and after, exit code and a quiet/load-limited
verdict. Host: AMD Ryzen 7 8845HS, shared with other workers (code head
`382e1c9`). Attempts 1–4 of `bench … views` saw CPU load 54–100 % (another
worker's load; no blood process of ours) and are labelled LOAD-LIMITED in the
file (edit-type p95 23.9–32.9 ms there). Attempts 5 and 6 and the
`views-breakdown` run were QUIET (CPU load 0–4 % before and after, GPU quiet
before and after) and are the quiet-host numbers:

### `bench examples\spine\spine-10k.scarpa views` (quiet runs 5 and 6)

| line | attempt 5 (cpu 4→0 %) | attempt 6 (cpu 0→4 %) |
|---|---:|---:|
| Session.open (one-time) | 58.3 ms | 58.1 ms |
| ViewCache.build (one-time, seven from-scratch views + facts cache + boundary bounds) | 1435.2 ms | 1296.2 ms |
| facts-equality gate (9,881 rows: 9,832 lean, 49 fallback; element_report side 184–203 ms one-time) | yes | yes |
| views-20 edit-type p50 / p95 / max (n=10; 9,542 affected) | 10.5 / 14.9 / 14.9 ms | 8.8 / 11.6 / 11.6 ms |
| views-20 move-instance p50 / p95 / max (n=10; 1 affected) | 0.9 / 2.3 / 2.3 ms | 0.8 / 1.8 / 1.8 ms |
| views-20 mixed p50 / p95 (n=20) | 2.3 / 12.4 ms | 1.8 / 10.6 ms |
| Session.apply (printed beside; not in the views leg) edit-type p50 / p95 | 74.8 / 123.5 ms | 70.5 / 83.1 ms |
| Session.apply move-instance p50 / p95 | 14.4 / 16.4 ms | 13.4 / 19.2 ms |
| equality after-edit-type and after-move-instance, all seven views (`==` from-scratch) | yes | yes |
| design / cached digest == session digest | `35b6dcd368a4` / yes | `35b6dcd368a4` / yes |

Against the leg's targets on a quiet host: edit-type views update p95 **11.6–14.9 ms**
(target ≤ 20 ms, ideal ≤ 15 ms — met), move-instance p95 **1.8–2.3 ms**
(target ≤ 5 ms — met). The lean facts cache is 9,881 rows built at build time;
the update recomputes 9,542 facts rows per edit-type.

### `bench examples\spine\spine-10k.scarpa views-breakdown` (quiet, cpu 3→0 %)

One `edit-type` (meet-partition length 4800000, 9,542 affected instances),
`ViewCache.update_phased` (ns read from `std.sys.Clock.now`):

| phase | ms |
|---|---:|
| classify (9,542 ids → 9,542 instances, 9,542 geometry rows, 1 type row, 21 boundary bounds) | 0.9 |
| facts (9,542 geometry rows: lean facts or `element_report` fallback; 21 boundary bounds) | 2.9 |
| spaces (0 rows recomputed, 21 containment checks, totals re-summed over 119 rows) | 0.0 |
| openings (0 rows) | 0.0 |
| instance-views-and-list (9,542 rows replaced in both outputs) | 1.7 |
| type-schedule (1 type row re-summed over its instances) | 0.0 |
| takeoff (9,542 rows replaced + level totals over 9,760 rows, 8 buckets) | 1.6 |
| materials (9,542 facts recomputed; schedule re-summed over 9,881 rows) | 1.4 |
| **total** | **8.8** |

One-time costs on the same quiet run: `Session.open` 74.4 ms, `ViewCache.build`
1476.1 ms (the seven from-scratch views once plus the facts cache and the
boundary bounds — not in the 20 ms leg). Lean fact cost: about 0.3 µs per row
(2.9 ms for 9,542 rows; target ≤ 1–1.5 µs).

A second evidence pass recorded earlier at 17:03 on the same host showed the
same picture when its first run started at CPU load 0–3 %: edit-type p50 12.2 /
p95 15.9 ms, move p50 0.8 / p95 3.8 ms, equality yes; runs that overlapped other
workers' load rose to edit-type p95 19.9–28.6 ms (that pass was overwritten by
the final file above).

## Controls and equality gate proven in the bench

- `bench views` fails typed if `element_facts` differs from `element_report` on
  any geometry row (facts-equality gate, run once before the timed edits) or if
  any of the seven views differs from its from-scratch function after the last
  edit-type or the last move-instance (printed as `views-20 equality: all views
  equal from-scratch: yes`).
- `bench views` prints the attached digest check: cached digest equals
  `Session.design_hash()` after the 20 edits.

## Gates

`blood check` ok; `blood lint` over the files of this leg
(`src/edit_views.blood`, `src/main.blood`, `tests/edit_views_tests.blood`)
0 findings (the whole tree at the final head reports 0 findings too; the
earlier views-branch-only run saw findings in the pre-merge graph files, which
the graph branch fixed before it merged);
`blood build -o build\scarpa-spine.exe` ok; `blood test
tests/edit_views_tests.blood --engine native --timeout 300 --slowest 8` 5/5
(slowest 6.4 s controls, 3.8 s office equality, 2.8 s element_facts spine-10k,
2.4 s rebuild, 0.3 s facts office/profile; GPU QUIET before and after, CPU
load 3 % → 1 %); no full `--all-reaching`
run here (the captain coordinates the one full run team-wide).

**The spine-10k full view-equality test (added at `382e1c9` with the views leg,
one test; removed at `43592c4`).** It called `cache.views_equal(building)` on
spine-10k four times and timed out at the 30 s default test timeout in the
full suite. The 43592c4 commit subject reads "split the spine-10k equality
test …", but the commit message and the file header record that the test was
removed: a worktree experiment that split it into two tests with one
`views_equal` each still measured 22.9 s and 24.4 s at CPU load 1 % in the
default dev test build and was not committed. The dev test build is ~10×
slower than the release exe: a worktree clock probe (not committed as code; raw
output in `examples/spine/rq083-views-devbld-probe-2026-12-30.txt`) gave load
0.33 s, `Session.open` 0.5 s, `ViewCache.build` 10.4–11.4 s, `Session.apply`
0.9 s, `update` 0.03 s, `views_equal` 10.8 s; single from-scratch views:
`type_schedule` 1.89 s, `takeoff_schedule` 2.27 s, `instance_views` 1.88 s,
`instance_list` 1.93 s, `materials_schedule` 1.80 s, `opening_schedule`
0.035 s, `space_schedule` 0.089 s. Any spine-10k ViewCache check therefore
costs `ViewCache.build` (10.4–11.4 s) + at least one from-scratch view
(1.8–2.3 s) = ≥ 12 s, which does not fit the ≤ 5 s budget. The test was
dropped: spine-10k view equality is proven by `bench … views` on the release
exe (facts gate + all seven views =yes after the last edit-type and last
move-instance, four quiet runs), the suite keeps view equality on
office-archetype-families (build, edit-type ribbon width, partition move,
room move, controls, rebuild), and the spine-10k `element_facts` equality
over all 9,881 rows stays in the suite (2.8 s dev).

## Not done / deferred

- `element_report(s)` per changed row (geometry mesh/volume hash), `build_scene`
  and `render_building` are not maintained here (floors quoted above).
- Table-shape changes (adding/removing types, instances, materials, levels,
  openings, spaces) are refused typed by the identity check; the cache is
  rebuilt with `ViewCache.build` instead.
- Same-shape edits to tables outside `Session`'s edit vocabulary (materials,
  levels, entity kinds) are not incremental here.
