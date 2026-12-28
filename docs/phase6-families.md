# Phase 6 — types, instances and parametric families (schema v6)

**Status:** Phase 6, one bounded milestone on `main`
`617374c7dd1afeb119d1ce563f985843af619a82` (Phase 5), branch
`feature/scarpa-phase6-types-instances`. Schema is **v6**; every pre-v6 design
digest is unchanged and every pre-v6 render artifact is byte-identical.

This milestone lifts **D2 (elements, hosts, types, instances, families)** by
adding authored parametric families — a typed element template (`Type`) and
placed references to it (`Instance`) — **without breaking any existing model,
digest or artifact**. It adds no new solver, no formula language and no
inference: a type is a named, bounded parameter record, an instance places it
on a declared level at an origin + yaw frame with a small documented nullable
override set, and resolution materialises every instance into the ordinary
typed store tables every existing consumer already evaluates.

| Item | What landed | Where |
| --- | --- | --- |
| 1 | Typed `ElementType` records: wall, column, slab, opening, room with named bounded parameters (no expressions) | `src/families.blood` |
| 2 | `FamilyInstance { type_id, level_id, frame (origin + yaw), host_id, overrides }` with a fixed per-kind override policy | `src/families.blood` |
| 3 | Deterministic resolution into ordinary store entries (`Entity.family_instance_id`), reusing the existing `Component`/stack/assembly/opening/space evaluation path; one type edit propagates to every instance, schedule, sheet and render | `src/families.blood`, `src/model.blood` |
| 4 | Type schedule (`type -> instances -> total area / volume`), instance list by type, SDK queries (`TypeSchedule`, `InstancesByType`), CLI schedule kinds `types`/`instances` and `scarpa edit-type`; the SDK `edit-type` v1 command | `src/families.blood`, `src/schedules.blood`, `src/sheet.blood`, `src/sdk.blood`, `src/main.blood` |
| 5 | Schema **v6** with explicit `migrate_v5_to_v6` and the full v1..v6 chain; pre-v6 JSON keeps its design digest and byte-identical artifacts | `src/model.blood` |
| 6 | GP-03 re-expression fixture `examples/office-archetype-families.scarpa.json` (39 types, 479 instances) reproducing the authored office schedules **row-for-row** | `src/examples.blood`, `docs/fixtures/office-archetype-families.md` |
| 7 | D7 ride-along: edit→recompute→render timing and the 1k/10k/100k scale curve | [docs/performance.md](performance.md) § Phase 6 |

---

## 1. Schema v6: additive declarations, explicit migration, unchanged digests

`Building` gains two optional declaration lists, both omitted from JSON when
empty:

| Declaration | Location | JSON |
| --- | --- | --- |
| `types: Vec<scarpa.families.ElementType>` | `Building` | `"types": [...]` when non-empty |
| `instances: Vec<scarpa.families.FamilyInstance>` | `Building` | `"instances": [...]` when non-empty |

`CURRENT_SCHEMA_VERSION` is **6**. The migration chain is explicit:

`v1 → current` (legacy `into_current`), `v2 → v3 → v4 → v5 → v6`,
`v3 → v4 → v5 → v6`, `v4 → v5 → v6`, `v5 → v6`, `v6 → decode`.
`migrate_v5_to_v6` requires a schema-5 input (a schema-6 input fails
`InvalidModel` "v5 to v6 migration requires schema_version 5 input"), adds
nothing (empty `types`/`instances`), reindexes, and validates the schema-6
building. `migrate_v4_to_v5` now returns schema **5** (it previously assigned
the current version; `from_json` applies `migrate_v5_to_v6` after it). The
version dispatch has no arm for a future schema: a pre-v6 binary refuses a
schema-6 model typed with `InvalidModel` "unsupported building schema_version
6" (never silently, never as a partial parse).

Resolution of an empty declaration list is the identity, so every pre-v6 model
is byte-identical in its design fingerprint:

- `Entity.family_instance_id` is an `Option<str>` omitted from JSON when
  absent, so every authored entity encodes exactly as before;
- `DesignFingerprint` carries `types` and `instances` with `omit_empty`, so
  empty declarations encode no bytes;
- `schema_version` is not part of the fingerprint.

Committed digests are unchanged by Phase 6 (the GP-03 office and families
values shown are the ones re-pinned by the later Phase 8b N1 datum correction
— see [docs/phase8b-n1-datum-fix.md](phase8b-n1-datum-fix.md); Phase 6 changed
no digest):
`insulated-wall 6b222819a37c`, `wave-field 7577213a4a30`,
`layered-wall 12c091dbb8d0`, `highrise eb6bdb1c8aa1`,
`ordinary-house 13be9e55ca69`, `HAPCo 5edc9313d1a6`,
`school 4f44c95cbe1a`, `office 5fe6c2ea5e38`. The new parallel fixture has its
own digest, `office-archetype-families a968fd79f198`.

**What changed in committed artifacts (and why).** Exactly the schema leaf:

- the five regenerated examples changed one line each (`"schema_version": 5`
  → `6`);
- the 24 committed schedules (text + SVG) and 8 sheets changed one line each:
  their model line reads `Model: schema v6 | design <unchanged digest>` (the
  same leaf change Phase 3 made on its v4→v5 bump);
- every committed diagnostic render (wall, wave-field, ordinary house plans /
  sections / elevations, school, office, HAPCo) is **byte-identical** —
  renders print the design digest, not the schema version.

## 2. Types: named, bounded parameter records — no formulas

`scarpa.families.ElementType` is one of five typed records. Every numeric
value is a finite integer in bounded micrometres; nothing is clamped and an
invalid value fails typed.

| Type kind | Parameters | Resolution |
| --- | --- | --- |
| `Wall { value: WallType }` | `id`, boundary `kind` (`Wall` or `Partition`), `length_um`, `thickness_um`, `height_um`, ordered `layers` (`material_id`, `thickness_um`), `datum` (`LevelBase` / `LevelTop`), optional `environment` | one rectangular vertical `Boundary` element (extrusion) with its constant material stack and `FixedEnvelope` assembly |
| `Column { value: ColumnType }` | `id`, square section `thickness_um`, `height_um`, `layers`, `datum`, optional `environment` | one square `Boundary { kind: Column }` element centred on the placement origin |
| `Slab { value: SlabType }` | `id`, boundary `kind` (`Slab` or `Roof`), `thickness_um`, plan `width_um` × `depth_um`, `layers`, `datum`, optional `environment` | one horizontal `Boundary` element (`Plan` surface, `+Z` datum) |
| `Opening { value: OpeningType }` | `id`, `kind` (`Door` / `Window`), `width_um`, `height_um`, `sill_um`, `infill` stack | one `Opening` entity cut into its host wall's subtract chain plus its infill pane geometry |
| `Room { value: RoomType }` | `id`, footprint `width_um` × `depth_um`, declared room `height_um`, default `name`, optional authored local polygon `profile` | one **declared space** (`Space` with an authored footprint profile and level binding) — never an inferred room |

Rules checked by `scarpa.families.validate_types` (inside `Building.validate`):

- type ids are nonempty and unique across all kinds;
- wall length / thickness / height, column section / height, slab thickness /
  width / depth, opening width / height, room width / depth / height are
  positive and at most `1e15` µm (`InvalidModel` when non-positive,
  `Unsupported` "type dimensions outside bounded micrometres" beyond the
  bound); sill is nonnegative;
- a wall, column or slab type's declared material stack must **sum to its
  thickness** (`InvalidModel` "material stack thickness … disagrees with its
  declared thickness …"); a stack layer's material must exist in the building
  (`UnknownId { kind: "material" }`);
- a wall type's boundary kind is `Wall` or `Partition`; a slab type's is
  `Slab` or `Roof`;
- a room type's `name` is nonempty; when a `profile` polygon is declared it
  must be a valid profile (the same closed-2D-profile validator spaces use)
  whose bounds are exactly `(0,0)..(width,depth)` (`InvalidModel`).

`height_um` on a room type is the **declared room envelope height** used only
for the type schedule's volume column (floor area × declared height). No
ceiling, suspended ceiling or room volume solid is modelled; the column's
basis string says so on every output.

## 3. Instances and the documented override policy

```blood
pub struct FamilyInstance {
    pub id: str,
    pub type_id: str,
    pub level_id: str,
    pub frame: PlacementFrame,          // origin_um (x, y; z offset from the level datum) + yaw_millidegrees
    pub host_id: Option<str>,           // opening instances only: the host wall instance id
    pub overrides: Option<InstanceOverrides>,
}
```

**The instance id is the resolved element's entity id.** In v6 every type
kind resolves to exactly one element, so `col-a-ground` resolves to the
column entity `col-a-ground`, `win-band-sw` to the opening entity
`win-band-sw` (plus its cut in the host and its infill pane), and
`ground-meet-1` to the declared space `ground-meet-1`. Instance ids must be
nonempty, unique and must not collide with an authored entity id
(`InvalidModel`).

**Frame.** `origin_um` is in world XY with `z_um` an offset from the declared
level elevation. Quarter-turn yaws (`yaw_millidegrees % 90000 == 0`, including
0 and 270°) are baked into exact integer world rectangles with the identity
local frame — the same representation authored elements use, which keeps
door-swing and window-reveal rules exact. Any other yaw keeps the type's local
template with an `instance:<id>` placement frame (the declared 1 µm rotation
rounding applies); such an element is a valid rotated solid.

**Opening hosts: identity (0) or half-turn (180°) placements only.** An
opening instance's cut is derived across the host's thickness with its `u`
coordinate along the host's length in world X. That is exact for a wall
placed at yaw 0 (identity) or 180 (half turn, whose length still runs along
world X); a wall placed at a quarter turn (90° / 270°) or an oblique yaw
runs along world Y or off-axis, where the same cut would slice across the
wall's length — so an opening instance hosted on any wall placement whose
yaw is not 0 or 180 (mod 360°) fails typed `Unsupported { feature: "opening
on rotated host" }`, naming the opening, the host and the normalized yaw.
Quarter-turn walls remain valid rotated solids (they just cannot host opening
instances; a rotated wall with no opening reports its own gross face
correctly). Rotated room footprints fail typed `Unsupported { feature:
"rotated room footprint" }` (§8).

**Datum.** `LevelBase`: the element base sits at `level.elevation_um + frame.z`
and grows up by its height (walls, columns; slab thickness if declared
`LevelBase`). `LevelTop`: the element top sits there and hangs down by its
thickness/height (the office slabs: top at the level elevation).

**Overrides — nullable per-instance fields, inherit the type value otherwise.**

| Override field | Wall | Column | Slab | Opening | Room |
| --- | :-: | :-: | :-: | :-: | :-: |
| `length_um` | ✓ | — | — | — | — |
| `width_um` | — | — | ✓ | ✓ | ✓ |
| `depth_um` | — | — | ✓ | — | ✓ |
| `height_um` | ✓ | ✓ | — | ✓ | ✓ |
| `thickness_um` | — | — | — | — | — |
| `sill_um` | — | — | — | ✓ | — |
| `name` | — | — | — | — | ✓ |
| `boundary_ids` | — | — | — | — | ✓ |

- A populated override the type kind does not accept fails typed
  `Unsupported { feature: "instance override" }` — never silently ignored.
- Override values are checked: positive bounded dimensions, nonnegative
  bounded sill, nonempty name, nonempty boundary list (`InvalidModel` /
  `Unsupported` as above).
- A room instance **requires** `boundary_ids` (`InvalidModel`): declared space
  boundaries are never inferred.

**References and ordering.**

- `type_id` must name a declared type (`UnknownId { kind: "type" }`);
  `level_id` must name a declared level (`UnknownId { kind: "level" }`).
- An opening instance must declare `host_id` naming a **wall-family
  instance** that appears earlier in the instance list (`InvalidModel`
  otherwise; a missing host is `UnknownId { kind: "opening host" }`; hosting on
  an authored element is `Unsupported { feature: "opening instance host" }`);
  its yaw must be a full turn (0) and its `y_um` must be 0
  (`Unsupported` / `InvalidModel`); the host's placement yaw must be 0 or 180
  (mod 360°) (`Unsupported { feature: "opening on rotated host" }`); the
  opening rectangle must lie inside the host's outer prism (`InvalidModel`
  "exceeds its declared outer host prism"); the derived host frame must be
  the identity local frame — exactly the existing aperture-host contract.
- Non-opening instances must not declare `host_id` (`Unsupported`).

## 4. Resolution, marking and propagation

`scarpa.families.resolve(building)` rebuilds the derived store from the
declarations:

1. validates the type and instance declarations (§2, §3);
2. strips every entity carrying `Entity.family_instance_id` and its component
   entries (the **declared** store stays untouched);
3. derives every instance in declaration order into fresh store entries —
   `Entity` (+ `family_instance_id: Some(instance_id)`), `Component`
   geometry, constant `MaterialStack`, `FixedEnvelope` `Assembly` (with the
   type's declared environment), `Opening` record and cut nodes appended to
   the host wall's subtract chain, opening infill pane geometry/stack/assembly,
   `level_refs` entry, and a declared `Space` for rooms;
4. merges declared + derived tables and reindexes.

A `Building` value in memory is always resolved. `Building.validate()` runs
`scarpa.families.validate_families`, which recomputes the derived tables from
the declarations and compares them **bit for bit** with the marked entries
already present: a type or instance edited without re-resolving (or a
tampered derived element) fails typed `InvalidModel` "instance-derived
elements are stale: … rebuild with `scarpa.families.resolve` after editing a
type or instance". Nothing is ever reported with stale numbers.

**Propagation is ordinary evaluation.** Because resolution lands in the
normal store tables, every existing consumer already reads instance-derived
elements exactly like authored ones: `element_report`/`element_reports`,
quantity reports, `space_report`, the spaces/openings/takeoff schedules, the
Scene (door swings, window reveals, space tags, dimensions, grids), the
renderer, panels and sheets. A type edit therefore changes the derived
elements and *everything downstream*; there is no second evaluation path.

**Design hash.** The fingerprint includes the resolved store (so the derived
geometry and materials) and the `types`/`instances` declarations, so a type
edit changes the design hash deterministically. Pre-v6 models have no
declarations and no marked entries, so their fingerprint bytes are unchanged.

**Declared projection on save.** `Building.to_json` writes the declared
projection: authored entities plus `types` and `instances`, never the
instance-derived entries (they are re-derived on load). `from_json` resolves
after decoding and refuses a declared JSON that carries a
`family_instance_id` marker (`InvalidModel` "declared model JSON carries the
instance-derived marker …").

**Edit surface.** `scarpa.families.set_type_parameter(building, type_id,
parameter, value_um)` edits one numeric type parameter (`length | width |
depth | height | sill`, fixed per kind), validates the type record, and
re-resolves every instance; the input building is not mutated. A parameter the
kind does not have fails typed `Unsupported { feature: "type parameter" }`.
The same edit is the SDK command `edit-type` v1 (§6) and the CLI `scarpa
edit-type` (§7).

## 5. Type schedule and instance list

`scarpa.families.type_schedule(building)` returns every declared type in
declaration order — `TypeScheduleRow { type_id, kind, instance_count,
total_area_m2, total_volume_m3, area_basis, volume_basis }` — plus
`type_count` and `instance_count`. Types with no instances appear with count 0
and zero totals. The closed-form numbers come from the existing evaluation
paths, and each row states its basis because bases differ by kind:

| Kind | Area (per instance) | Volume (per instance) |
| --- | --- | --- |
| wall | gross elevation area of the outer face (`length × height`, the takeoff gross face) | net evaluated element volume after openings (`ElementReport`) |
| column | evaluated plan area | net evaluated element volume |
| slab | evaluated plan area | net evaluated element volume |
| opening | declared opening area (`width × height`) | removed host volume of the cut opening |
| room | declared floor area (closed-form footprint) | declared room envelope volume (floor area × declared type height) |

Bases are never summed across kinds: the totals line prints the type and
instance counts only.

`scarpa.families.instances_by_type(building, type_id)` returns the instances
of one declared type in declaration order as `InstanceView { instance_id,
type_id, type_kind, level_id, origin_um, yaw_millidegrees, host_id, overrides,
override_fields, resolved_entity_ids, area_m2, volume_m3 }` (`UnknownId { kind:
"type" }` for an undeclared type id). `instance_list(building)` returns every
instance grouped by declared type order; its per-instance area/volume values
sum exactly into the type schedule rows.

## 6. SDK: two read queries and the `edit-type` v1 command

- `Query.TypeSchedule` → `QueryResult.TypeSchedule { schedule }`
- `Query.InstancesByType { type_id }` → `QueryResult.InstancesByType { type_id,
  instances }`; an unknown type id fails `SdkError.Model(UnknownId { kind:
  "type", id })`; a model with no declared types returns an empty
  `TypeSchedule` and `UnknownId` for any type id (never a silent success).
- `Command.EditType { edit: EditType { type_id, parameter, value_um } }`, name
  `edit-type`, version `1` → `ChangeDetail.EditType { type_id, parameter,
  before_value_um, after_value_um, affected_instances }`. `preview`/`commit`
  clone, apply `set_type_parameter`, validate, enforce the capability budget
  and record before/after design hashes; the input building is unchanged.
- `edit-assembly` now refuses an instance-derived target typed `Unsupported {
  feature: "edit on an instance-derived element" }`: a family element is
  edited through its type, never directly. (The journal path routes through
  the same SDK commit, so replay cannot bypass it.)

## 7. CLI facing paths

- `scarpa schedule BUILDING.json OUTPUT.(txt|svg) spaces|openings|takeoff|types|instances`
  — the two new kinds render the type schedule and the instance list through
  the same deterministic table machinery and carry the same register line
  (`FACTS 0 / DERIVED n / ESTIMATES 0` on nominal models). Phase 7 adds a
  sixth kind, `materials` (declared-material takeoff) — see
  [docs/phase7-assemblies.md](phase7-assemblies.md) §3.
- `scarpa sheet ...` accepts `schedule:types` and `schedule:instances` panels;
  a table that does not fit its panel fails typed `Unsupported` ("sheet
  schedule fit") exactly like the existing kinds.
- `scarpa edit-type BUILDING.json TYPE_ID PARAMETER VALUE_UM SAVED.json` —
  edits one type parameter through the SDK `edit-type` command
  (`PARAMETER` ∈ `length|width|depth|height|sill`, integer micrometres),
  re-resolves every instance, validates and writes the declared projection of
  the candidate to `SAVED.json`. It prints one line naming the type, the
  parameter change, the affected instance count and the before/after design
  digest; a typed failure prints `scarpa edit-type for <path>: …` and writes
  no file. Unknown parameter or non-integer value is usage error 2.
- `scarpa example office-archetype-families SAVED.json` generates the new
  fixture.

## 8. What families do **not** do in v6 (honest limits, typed refusals)

- **No formulas and no expressions.** A type parameter is a declared value;
  no parameter is computed from another (no `length = 2 × thickness`, no
  parametric functions). No expression or formula record exists in a type.
- **No constraints.** Instances and types are not linked by constraints: a
  meeting-room width edit moves the 21 declared room footprints and nothing
  else — it does not resize the meeting-room partitions (see the propagation
  test: 6.0 → 6.5 m leaves the 4.7 m partitions where they were). What moves
  is exactly what the type owns.
- **No nested families.** A type resolves to one element class only; a type
  cannot embed another type or instance, and an instance resolves to one
  entity (plus an opening's host cut and infill pane, which are part of the
  opening).
- **No expressions driving parameters, schedules or geometry quants.** No
  type-driven derived quantity is an input to another parameter.
- **Thickness and material stacks are authored together.** A wall/column/slab
  type's stack must sum to its thickness; thickness is not an editable
  parameter in v6 because no formula restacks the layers with it
  (`parse_type_parameter("thickness")` is none; the edit surface refuses).
  Phase 7 adds the separate coupled layer-edit surface (`scarpa edit-layer`,
  `scarpa.assemblies.set_layer_thickness`): it edits a *layer* (its thickness
  or material), sets the type thickness to the layer sum and re-resolves every
  instance — `edit-type` still refuses `thickness` (see
  [docs/phase7-assemblies.md](phase7-assemblies.md) §4).
- **Opening instances host only on wall-family instances**, declared earlier;
  an opening on an authored host stays an authored opening (typed
  `Unsupported { feature: "opening instance host" }`).
- **Opening instances host only on identity or half-turn wall instances;
  room footprints are identity/quarter-turn only.** An opening instance whose
  host placement yaw is not 0 or 180 (mod 360°) — including a quarter-turn
  (90° / 270°) wall — fails typed `Unsupported { feature: "opening on rotated
  host" }`: the opening cut is derived across the host thickness with `u`
  along the host length in world X, so a rotated host would cut across the
  wall's length; a quarter-turn wall with no opening is a valid rotated solid
  and reports its own gross face correctly. A rotated (non-quarter-turn) room
  footprint fails typed `Unsupported { feature: "rotated room footprint" }`.
- **A room type's polygon is an authored local profile**, not a computed
  outline: it must fit exactly `(0,0)..(width, depth)` and is placed by exact
  quarter-turn transforms only.
- **No family deletion/merge UI, no type inheritance, no parameter
  constraints, no shared "family" grouping beyond the type id**, no PDF/SVG
  export of a type list beyond the schedule outputs.
- **Instance-derived elements are not directly editable** through the
  assembly-edit / journal path (typed `Unsupported`); edit the type and
  re-resolve.

## 9. GP-03 re-expression fixture

`scarpa example office-archetype-families` emits
[`examples/office-archetype-families.scarpa.json`](../examples/office-archetype-families.scarpa.json):
the authored GP-03 mid-rise office archetype re-expressed as **39 element
types and 479 family instances** (every element is instance-derived; the
declared store is empty). It is a **new parallel fixture**: at Phase 6 GP-03's
model, digest and committed artifacts were untouched; both fixtures were
re-pinned together by the Phase 8b N1 datum correction (office `5fe6c2ea5e38`,
families `a968fd79f198`; only the declared N/E envelope stack order / frames
and the model lines changed, quantities unchanged).

- **Columns:** `interior-column` × **56** (8 grid columns × 7 storeys).
- **Meeting rooms:** `meeting-room` × **21** (3 per storey × 7 storeys).
- **Ribbon windows:** `ribbon-window` × **15** (13 inherit 34 m; the 2
  ground bands override `width_um` to 12 m).
- **Doors:** 5 door types × **106** (`door-900` 49, `door-1000` 28,
  `door-1500` 21, `door-1200` 7, `door-entrance` 1).
- **Everything else regular:** 15 wall/partition types (175 instances),
  3 slab types (8 instances), 14 room types (119 declared space instances;
  two authored local polygons for the L-shaped south zone and the T-shaped
  core circulation).
- **Reproduced exactly:** 119 declared spaces, 121 openings, 9510.323 m²
  declared floor area, GIA 9791.320 m², NIA 8671.7225 m², NIA:GIA 88.57 %;
  every spaces/ openings/ takeoff schedule struct is **equal** to the
  committed authored office fixture (row, field and order), and each
  element's `ElementReport` is equal to the authored element's report. (After
  the Phase 8b N1 correction the one declared difference is the `material_ids`
  order of the 14 north/east envelope stacks: authored lining-first at the −Y
  datum, families cladding-first at the placed exterior datum; every other
  report field is identical.) The
  families fixture's own schedules' rows are byte-identical to the committed
  office schedules from the `Columns:` line onward (only the building header
  and design digest differ).
- **Fixture digest:** `a968fd79f198`; nominal register
  (`FACTS 0 / DERIVED n / ESTIMATES 0`) on every output; its own committed
  renders, sheets and schedules under `docs/renders/office-archetype-families-*`
  and `docs/schedules/office-archetype-families-*` (byte-checked by tests).
  See [docs/fixtures/office-archetype-families.md](fixtures/office-archetype-families.md).

**D2 evidence.** On the re-expressed fixture the family/type/instance
relationship is preserved end to end (39 types → 479 instances → 479 marked
entities; the type schedule lists every type with its instance count and
totals), one type-parameter edit updates every instance, query, schedule, tag
and render, and no element is silently omitted (the authored schedules agree
row-for-row). D2 moves to **3 (complete and verified on the authored fixture)**:
all in-scope categories handled, counts/schedules/values match the independent
authored oracle exactly, and the limits above are typed. No other D dimension
drops: D1/D3/D4/D5 stay as they were (the resolved elements are ordinary
entities on the unchanged evaluation paths), D9 stays clean (every refusal in
§8 is typed, stale tables fail closed, no silent approximation).

## 10. Validation

Native gates (see `BUILD.md` for exact commands):

- `blood pkg fetch` → 2 verified dependencies;
- `blood check --all-errors` → ok;
- `blood lint src tests` → 0 findings;
- `blood build -o build\scarpa-phase6.exe` → ok;
- `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout 300`
  → **208 of 208 passed** (197 pre-existing + 11 Phase 6 tests; no pre-existing
  test weakened — only schema-version assertions moved from 5 to 6, the
  migration-chain test gained the v5→v6 step, and the CLI example usage
  message gained the new example name).

The eleven Phase 6 tests cover: unchanged pre-v6 digests and the explicit
v5→v6 migration (plus the version-dispatch fallback refusing a future
schema typed); the re-expressed fixture's row-for-row schedule equality
(schedules, space reports, element reports) and exact GIA/NIA/NIA:GIA values;
the exact counts (56 columns, 21 meeting rooms, 15 windows, 106 doors) and
type schedule rows and instance list; one-edit propagation (meeting-room width
and ribbon-window width) with changed schedules/sheets/renders, determinism
(byte-identical repeat), the SDK `edit-type` preview/commit record and the
stale-table refusal; typed refusals for bounded parameters, `UnknownId`
references, unsupported overrides, opening-host rules (including
quarter-turn and oblique host yaws refused as `opening on rotated host`), rotated openings and
rooms, tampered derived tables, declared JSON markers and the SDK
edit-assembly guard; opening-instance frame honesty (identity and half-turn
hosts exact — host gross face, removed volume, net volume, sill/head, type
schedule and reveal graphics — versus quarter-turn/oblique hosts refused,
a quarter-turn wall without an opening still correct, and the same refusal
through the JSON load path); sheet family-panel register counts
(`schedule:instances` panel DERIVED = 2N+1 with a `schedule:types` 3N+2
control, and the unchanged standalone 6N+1 instance count); the
declared-projection JSON round trip (committed JSON
equals the generator, reloads equal, no markers, no expressions); committed
artifact byte-identity for the families renders, sheets and schedules plus the
committed row-for-row equality with the authored office schedules; the SDK
queries and CLI schedule kinds / `edit-type` (usage errors, typed failures
writing no file, sheet panel fit); and a 300-instance wall family resolving,
editing and reporting deterministically with a removal propagation check.

## 11. Rides folded in

- **D7 ride-along:** [docs/performance.md](performance.md) gains the Phase 6
  section — edit→recompute→render p50/p95/p99 on the re-expressed office
  fixture, the authored-office comparison on the same host, and the
  1k / 10k / 100k instance scale sweep (load+report, type schedule,
  edit+recompute+save, and the largest practical render), recorded honestly as
  one host's measurement via `scripts/performance-families.ps1`, not a
  benchmark claim.
- **Docs:** [docs/sdk.md](sdk.md), [docs/render.md](render.md),
  [docs/scene.md](scene.md), [docs/core-design-v2.md](core-design-v2.md),
  [BUILD.md](../BUILD.md) and [docs/state-of-affairs.md](state-of-affairs.md)
  updated; every existing claim kept true.
