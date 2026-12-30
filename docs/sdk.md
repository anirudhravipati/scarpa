# Public action SDK (`scarpa.sdk`)

`src/sdk.blood` is the first version of Scarpa's public Blood query/command
surface. Future CLI paths, UI actions and agents read and change the model
through this thin typed layer instead of reaching into internals. It is **not a
second model**: queries read the existing `Building` tables, shared evaluated
geometry/patches, quantity reports and the core Scene/render path; commands are
candidate-building transactions over the same types and validation.

Everything is a Blood value. Building operations take the current building by
borrow and return a new validated building; the caller's original value is
never mutated in place, so a failed command is atomic by construction.

## Capabilities and budgets

Phase 0 has a coarse, evolving capability contract — not a full permission
system, no per-entity ACLs:

```blood
@derive(std.Eq, Copy)
pub enum Capability { ReadOnly, Commit }

@derive(std.Eq, Copy)
pub struct Capabilities {
    pub can_read: bool,
    pub can_commit: bool,
    pub budget: scarpa.analysis.ResourceBudget,
}
```
How to construct sessions:

- `Capabilities.read_only()` — `can_read = true`, `can_commit = false`,
  default `ResourceBudget`. Queries and preview are allowed; commit is denied.
- `Capabilities.committing(budget)` — `can_read = true`, `can_commit = true`,
  with an explicit candidate-size budget. Commit is allowed.
- `Capabilities { can_read: false, can_commit: false, budget: ... }` — a
  no-capability session; every query and command is denied.

Rules:

- `query` and `preview` require `can_read`; `commit` requires both
  `can_commit` and `can_read`.
- `preview`/`commit` enforce `caps.budget` on the candidate building after
  model validation: `max_entities` (entity count), `max_component_records`
  (entities + component/relation records) and `max_recipe_nodes` (per geometry
  recipe tree). Exceeding a limit fails with `SdkError.BudgetExceeded`; the
  original building is unchanged.
- Denials are typed: `SdkError.Forbidden { operation, capability }`.

These capabilities and budget checks are deliberately minimal and expected to
evolve; they do not replace `Building.validate()` or `ResourceBudget` checks
already performed by the model.

## Typed errors

```blood
@derive(std.Eq, std.Show)
pub enum SdkError {
    Forbidden { operation: str, capability: str },
    BudgetExceeded { resource: str, limit: u64, actual: u64 },
    InvalidCommand { command: str, detail: str },
    Model { error: scarpa.model.ModelError },
}
```
`SdkError.describe(error) -> str` renders a human-readable description; model
failures keep their original typed `scarpa.model.ModelError` inside
`SdkError.Model` so callers that need the model error (the agent journal layer,
the render CLI diagnostic) can unwrap it exactly.

## Queries

`query(building, caps, request) -> QueryResult fails { SdkError }`.

| `Query` | `QueryResult` variant | Notes |
| --- | --- | --- |
| `Building` | `Building { summary }` | `BuildingSummary`: id, name, schema version (current 6), design hash, entity/material/scenario counts |
| `ListEntities` | `Entities { entities }` | typed `Entity` list in declared order |
| `GetEntity { entity_id }` | `Entity { entity }` | unknown id → `SdkError.Model(UnknownId { kind: "entity", id })` |
| `GetGeometry { entity_id }` | `Geometry { entity_id, component }` | unknown id → `SdkError.Model(UnknownId { kind: "entity", id })`; existing entity without geometry → `None` |
| `GetMaterialStack { entity_id }` | `MaterialStack { entity_id, stack }` | unknown id → `SdkError.Model(UnknownId { kind: "entity", id })`; existing entity without a stack → `None` |
| `ListOpenings` | `Openings { openings }` | typed `OpeningView` list |
| `OpeningsForHost { host_id }` | `Openings { openings }` | unknown `host_id` → `SdkError.Model(UnknownId { kind: "entity", id })`; existing entity hosting none → empty list |
| `GetAssembly { entity_id }` | `Assembly { entity_id, assembly }` | unknown id → `SdkError.Model(UnknownId { kind: "entity", id })`; existing entity without an assembly → `None` |
| `ListAssemblies` | `Assemblies { assemblies }` | `AssemblyView { entity_id, assembly }` |
| `EvaluatedGeometry { entity_id }` | `EvaluatedGeometry { entity_id, evaluated }` | unknown id → `SdkError.Model(UnknownId { kind: "entity", id })`; existing entity without geometry → `UnknownId { kind: "geometry component" }`; unsupported geometry stays a typed `Unsupported` model error |
| `MaterialPatches { entity_id }` | `MaterialPatches { entity_id, patches }` | unknown id → `SdkError.Model(UnknownId { kind: "entity", id })`; existing entity without geometry/stack → empty list; otherwise shared `quantities.evaluated_material_patches()` |
| `QuantityReport { boundary_id, scenario_id }` | `QuantityReport { report }` | unknown `boundary_id` → `SdkError.Model(UnknownId { kind: "entity", id })`; `scenario_id: Option<str>`; `None` uses the single declared scenario (`quantity_report`), `Some(id)` uses `quantity_report_for_scenario` |
| `Scene` | `Scene { scene }` | view-neutral core Scene (`scarpa.scene.build_scene`) |
| `Render { view }` | `Render { summary }` | Scene-backed SVG render (`scarpa.render.render_building`); `View.Elevation` (direction -Y) and `View.ElevationFrom { side }` (the four cardinal elevations: `-x`, `+x`, `-y`, `+y`); `View.PlanCut { level_id, cut_height_um }` and `View.SectionCut { axis, position_um, look }` are real cut views; bare `View.Plan`/`View.Section` fail as typed `Unsupported` model errors |
| `DesignHash` | `DesignHash { design_hash }` | equals `Building.design_hash()` |
| `ListLevels` | `Levels { levels }` | declared storey levels in building order (possibly empty) |
| `ListGrids` | `Grids { grids }` | declared structural grid families (possibly empty) |
| `ElementReport { entity_id }` | `ElementReport { report }` | derived geometry report (`scarpa.quantities.element_report`): exact net/gross/removed volume, exact exposed boundary surface, exact projected footprint, openings and holes, arcs and sagitta bound, material ids and geometry hashes (unknown or unsupported geometry keeps its typed model error), and since Phase 7 `mass_kg: Option<f64>` from declared material density (absent — `None` — when any layer's material declares no density or the stack is non-uniform); unknown entity → `SdkError.Model(UnknownId { kind: "entity", id })` |
| `ElementReports` | `ElementReports { reports }` | derived reports for every entity owning a geometry component, in declared component order |
| `SpaceReport { space_id }` | `SpaceReport { report }` | declared-space report (`scarpa.spaces.space_report`): floor area and perimeter only from the space's authored footprint profile, `None` for a boundary-list-only space; unknown entity → `SdkError.Model(UnknownId { kind: "entity", id })`; existing non-space entity → `UnknownId { kind: "space component", id }`; a missing/unsupported boundary or a footprint outside its declared boundary bounds keeps its typed model error |
| `SpaceSchedule` | `SpaceSchedule { schedule }` | declared spaces with declared-footprint floor areas (`scarpa.schedules.space_schedule`) |
| `OpeningSchedule` | `OpeningSchedule { schedule }` | declared door/window openings with host, size, area and sill/head (`scarpa.schedules.opening_schedule`) |
| `TakeoffSchedule` | `TakeoffSchedule { schedule }` | per-element gross/net elevation takeoff and per-level totals (`scarpa.schedules.takeoff_schedule`) |
| `Sheet { spec }` | `Sheet { summary }` | composed documentation sheet SVG (`scarpa.sheet.render_sheet`): exact-scale view panels, embedded schedules, titleblock and register line; unknown level / unsupported scale / panel-count / fit failures keep their typed model errors |
| `TypeSchedule` | `TypeSchedule { schedule }` | declared element types in declaration order with instance counts and closed-form total area/volume over their resolved instances (`scarpa.families.type_schedule`); an empty declaration list returns an empty schedule |
| `InstancesByType { type_id }` | `InstancesByType { type_id, instances }` | instances of one declared type in declaration order (`scarpa.families.instances_by_type`, `InstanceView` rows with origin/yaw/host/overrides and per-instance area/volume); an unknown type id fails `SdkError.Model(UnknownId { kind: "type", id })` |

Entity-id rule: every query whose input names an entity id validates that the
entity exists first. An unknown id fails with
`SdkError.Model(UnknownId { kind: "entity", id })`; an existing entity with an
absent component is not an error and returns `None` (or an empty list), so
callers can tell "no such entity" apart from "nothing attached".

Example:

```blood
let caps = scarpa.sdk.Capabilities.read_only()
let entities = match scarpa.sdk.query(building, caps, .ListEntities)? {
    .Entities { entities } => entities,
    _ => [],
}
let hash = match scarpa.sdk.query(building, caps, .DesignHash)? {
    .DesignHash { design_hash } => design_hash,
    _ => "",
}
```

## Commands

Commands are typed, named and versioned:

| Command | Name | Version | Input | Change record |
| --- | --- | --- | --- | --- |
| `Command.EditAssembly { edit }` | `edit-assembly` | `1` | `EditAssembly { entity_id, nodes: Vec<NodeFormula>, layer_index, target, formula }` | `ChangeDetail.EditAssembly { entity_id, mesh_hash, volume_hash, policy, node_ids, layer_index, target, formula }` |
| `Command.RenameBuilding { edit }` | `rename-building` | `1` | `RenameBuilding { new_name }` | `ChangeDetail.RenameBuilding { before_name, after_name }` |
| `Command.EditType { edit }` | `edit-type` | `1` | `EditType { type_id, parameter: scarpa.families.TypeParameter, value_um }` | `ChangeDetail.EditType { type_id, parameter, before_value_um, after_value_um, affected_instances }` |
| `Command.EditLayer { edit }` | `edit-layer` | `1` | `EditLayer { Thickness { target_id, layer_index, thickness_um } \| Material { target_id, layer_index, material_id } }` | `ChangeDetail.EditLayer { target_id, target_kind, layer_index, before, after, affected_instances }` |

`Command.name(command)` and `Command.version(command)` return these constants.
`ChangeSummary` carries `command`, `command_version`, `target_id`,
`before_design_hash`, `after_design_hash`, `design_hash_changed`, the typed
`detail` and `affected_ids` — the exact element ids the command changed,
sorted ascending (empty when the design hash is unchanged).

### `edit-assembly` v1

Equivalent to the scripted inspector's `EditAssembly` transaction:

1. requires at least one `NodeFormula`; the target entity's geometry recipe
   must be program version 1; duplicate node ids reject;
2. clones the building into a candidate and applies each geometry formula to
   its existing tree node (`Store.set_geometry_node` — for example the outer
   prism formula and aperture cutter formulas);
3. applies the material formula to the declared layer and target
   (`Store.set_material_formula`, e.g. layer 1 `.Thickness`);
4. validates the whole candidate (`Building.validate`);
5. evaluates the target entity (an opening resolves to its host for hashing)
   and records the evaluated `mesh_hash` and `volume_hash` plus the assembly
   `policy`.

Validation order and messages match `scarpa.agent.ProgramEdit.assembly`, so the
existing journal v2 `EditAssembly` events and replay outputs are unchanged.
An instance-derived element (marked `Entity.family_instance_id`) is not
editable directly: the command fails typed `Unsupported { feature: "edit on
an instance-derived element" }` — edit its family type through `edit-type`
instead.

### `edit-type` v1

Edits one numeric parameter of one declared element type and re-resolves every
instance, through `scarpa.families.set_type_parameter`:

1. `type_id` must name a declared type (`UnknownId { kind: "type", id }`
   otherwise); `parameter` is one of `length | width | depth | height | sill`
   (`scarpa.families.TypeParameter`) and must be a parameter of that type kind
   (`Unsupported { feature: "type parameter" }` otherwise — thickness is not
   editable in v6 because the declared material stack sums to it);
2. clones the building into a candidate, applies the edit, re-validates the
   type record and re-resolves every instance (`scarpa.families.resolve`);
3. validates the whole candidate and records `before_value_um`,
   `after_value_um` and `affected_instances` (the number of declared instances
   of that type) plus the before/after design hashes. One edit propagates
   deterministically to every instance, report, schedule, sheet and render.

### `edit-layer` v1

Edits one layer of a coupled build-up and validates the candidate, through
`scarpa.assemblies.set_layer_thickness` / `set_layer_material` (Phase 7, see
[docs/phase7-assemblies.md](phase7-assemblies.md) §4):

1. `target_id` resolves to a **type target** (a declared wall/column/slab type
id — every instance re-resolves) or an **element target** (an authored
`EnvelopeCoupled` Boundary with datum NegativeY, Inward growth, the identity
local frame, a uniform constant stack and declared through-depth prism opening
cuts). An id naming both a type and an entity is refused typed `InvalidModel`
"ambiguous"; an id naming neither fails `UnknownId { kind: "target" }`; an
instance-derived element fails typed `Unsupported { feature: "layer edit" }`
(edit its type instead); a FixedEnvelope/projected stack, profile or curved
element, rotated frame, non-tiling stack, opening/room type or a dimension
beyond 1e15 µm fails typed `Unsupported { feature: "layer edit" }`; an
out-of-range layer index, a nonpositive thickness or a tampered stack that
disagrees with its depth fails typed `InvalidModel`; an undeclared material fails `UnknownId {
kind: "material" }`;
2. reads the before value, clones the building into a candidate and applies
the edit: for a type target the layer changes, the type thickness becomes the
layer sum and `scarpa.families.resolve` re-derives every instance; for an
element target the outer prism depth and every declared opening cut move by
the stack delta on the inward side (the datum face stays fixed), and the
stack layer changes (a material swap updates both the stack and its assembly
layer reference);
3. validates the whole candidate and records `target_kind` (`"type"` or
`"element"`), `layer_index`, `before`/`after` (the layer thickness in integer
micrometres as decimal text for a thickness edit, or the material id for a
material edit) and `affected_instances` (declared instances re-resolved for a
type target — 14 for `external-wall` — and 0 for an authored element target),
plus the before/after design hashes on the `ChangeSummary`.

### `rename-building` v1

Requires a nonempty, non-whitespace-only `new_name` (empty or whitespace-only
names are rejected as `SdkError.InvalidCommand` in both preview and commit),
sets the candidate name, validates the candidate and records before/after
names and design hashes.

### Preview and commit

```blood
let caps = scarpa.sdk.Capabilities.committing(building.budget)
let command = scarpa.sdk.Command.RenameBuilding { edit: scarpa.sdk.RenameBuilding { new_name: "Benchmark wall" } }

let previewed = scarpa.sdk.preview(caps, building, command)?
// previewed.candidate is the validated new building; previewed.summary is the
// typed change record. `building` is unchanged.

let committed = scarpa.sdk.commit(caps, building, command)?
// committed.building is the validated new building; committed.record equals
// previewed.summary. `building` is still unchanged.
```

Transaction semantics:

- **Preview** validates a cloned candidate and returns `Preview { candidate,
  summary }`. The original value is untouched. Preview requires `can_read`,
  runs the same command preflight/validation/hashing as commit and enforces the
  capability budget.
- **Commit** requires `can_commit` and `can_read`, delegates to the same
  preview path and returns `CommitResult { building, record }`. For the same
  inputs, `record` is exactly the preview summary.
- **Atomic failure**: every rejection (capability, command preflight, budget,
  model validation/evaluation) returns a typed `SdkError`; no candidate is
  returned and the caller's building value is unchanged. There is no partial
  state or mutation of inputs.

## Real paths on the SDK

No dead API: the SDK is on real execution paths.

- The scripted inspector's `ProgramEdit.assembly` in `src/agent.blood` now
  builds an `EditAssembly` command with a commit capability bounded by the
  building budget and calls `scarpa.sdk.commit`. The resulting building, the
  journal schema v2 `EditAssembly` event and replay output are byte-identical
  to the previous direct implementation.
- `scarpa.cli.render_diagnostic` in `src/main.blood` renders through
  `scarpa.sdk.query(.Render { view })` with `Capabilities.read_only()`, keeping
  the existing CLI diagnostics and exit codes.

## Versioning and extension rules

- A command is identified by its string name and numeric version. Changing
  the meaning or inputs of an existing command requires a new version; v1
  semantics stay stable so journal/replay and recorded records remain
  understandable.
- Adding a command means adding a `Command` variant, a typed input struct, a
  `ChangeDetail` variant and constants/names; add a `docs/sdk.md` entry and
  preview/commit tests. Existing command records are not reinterpreted.
- Adding a query means adding a `Query` variant and a typed `QueryResult`
  variant carrying model/core types (never an untyped string blob). It must
  follow the entity-id rule: validate any named entity id first (unknown id →
  typed `UnknownId { kind: "entity", id }`), and return `None`/an empty list
  for an existing entity whose component is absent.
- Capabilities and budgets are an evolving contract: Phase 0 offers only
  read/commit booleans plus one `ResourceBudget`; later phases may add scoped
  capabilities, per-entity permissions and additional budget dimensions without
  changing the transaction shape (`preview` / `commit`).
- There is no privileged backdoor: the SDK composes the same public functions
  as every other caller and adds no hidden table writes.

## Phase 2–7 limits

- Commands: `edit-assembly`, `rename-building`, `edit-type` (Phase 6) and
  `edit-layer` (Phase 7). Phase 1 added read queries (levels, grids, element
  reports) and cut-view render requests; Phase 2 adds read-only declared-space,
  schedule and sheet queries (`SpaceReport`, `SpaceSchedule`,
  `OpeningSchedule`, `TakeoffSchedule`, `Sheet`); Phase 6 adds `TypeSchedule`,
  `InstancesByType` and the `edit-type` command; Phase 7 adds the `edit-layer`
  command (declared material density/classification ride on the existing
  model values and the `ElementReport`/schedule queries — no new query
  variant). No commands yet for spaces, footprints, schedules, sheets,
  annotations, openings, scenarios, solver runs or material properties
  (`set_material_property` is not in Phase 7), and there is no command that
  creates or deletes a type or an instance (edit the declarations and call
  `scarpa.families.resolve`).
- A sheet is a query result (an SVG value plus typed summary), never a
  persisted document and never part of `design_hash`; the same holds for
  schedules and space reports. They recompute from the building each call.
- Commands are limited to existing geometry tree nodes/layers/material formula
  targets; they do not create or delete entities, add profiles or add levels.
- No JSON serialisation of commands, previews or commit records yet; they are
  in-memory Blood values. Journals remain the replay format for agent effects.
- Named-edit undo/redo is in memory only: `scarpa.spine.Session` (below) undoes
  and redoes `edit-type`, `move-instance`, `edit-layer` and `rename-building`
  by applying the named inverse command through this same commit path; no
  history is persisted across processes, and journal/replay remains the replay
  format for agent effects. No async/streaming; single-threaded synchronous
  execution.
- Capabilities are coarse (read/commit) with one shared budget; no identity,
  authentication, audit log or per-entity restriction.
- Queries are read-only snapshots; the only incremental caches are the
  Session-owned dependency graph / fingerprint cache (`scarpa.edit_graph`) and
  the view cache (`scarpa.edit_views`) described below — every query function
  itself recomputes from the building on each call.

## M-spine: incremental family edits, change record and undo by named edit

`scarpa.spine` sits over `scarpa.sdk` and adds two things without changing the
command contract:

- **Change record (RQ-023).** `scarpa.spine.ChangeRecord` is
  `{command, args, base_hash, result_hash, affected_ids}`; `change_record`
  builds it from a committed `CommitResult` and `error_record` builds a
  deterministic record for a typed failure (`result_hash` is the blake3 of the
  typed error text, never a design hash; `affected_ids` empty). `args` is
  canonical text (fixed field order, decimal integers). `affected_ids` is
  carried by `ChangeSummary.affected_ids`, produced at the edit and never by
  comparing the two buildings: the incremental re-derive returns it for
  `edit-type` and `move-instance`, a type-target `edit-layer` compares the
  derived instance rows, an authored-element edit names its own element id,
  a rename names none and an unchanged design lists none. The ids are the
  exact declared instance ids whose derived rows changed, sorted ascending
  (an opening lists itself and the host wall whose cut tree moved; an override
  that shields an instance keeps it off the list).
- **Undo and redo by named edit (RQ-007).** `Session.open(caps, building)`
  caches the design hash; `apply(name, command)` commits through the SDK and
  records the command, its named inverse and its change record; `undo(name)`
  applies the inverse and accepts it only when the result hash equals the
  edit's recorded `base_hash`; `redo(name)` re-applies and accepts only the
  recorded `result_hash`. Only the most recently applied edit can be undone
  (an intervening edit, an already-undone edit, an unknown name, an edit with
  no named inverse such as `edit-assembly`, or a divergent hash is a typed
  `SdkError.UndoConflict` and leaves the session exactly as it was). A new
  edit after an undo drops the redo tail. History lives in the session value
  only. `edit-type` and `move-instance` inverses and re-applications route
  through the dependency graph like `apply` does; `edit-layer` and
  `rename-building` inverses stay on the stateless `scarpa.sdk.commit` path.
- **Incremental evaluation (RQ-083).** `edit-type` and `move-instance` re-derive
  only the instances whose derived rows changed and validate only what can
  have changed, without scanning the instance declaration list or re-hashing
  the whole model; the stateless `scarpa.sdk.commit` path is unchanged. Some
  O(n) work remains inside the per-edit record validation (the measured
  validate-records line, 0.6–1.5 ms across the quiet runs):
  `validate_instances_at_indexed` reads the store entities table once (10,000
  rows on `spine-10k`) to rebuild the set of authored ids; every edit-type
  clones the types table (`type_edit_types`, 39 rows) and every move-instance
  clones the whole instance declaration list (`validate_move_records` →
  `move_edit_instances`, 10,000 declarations). None of that is the affected-set
  scan — the affected set is derived from the graph — but it is not O(affected)
  either.
  - **Session-owned dependency graph** (`scarpa.edit_graph`, additive
    `Session.graph` field with the empty default): type nodes, instance nodes
    (declaration index), host-group nodes (an opening shares its host wall's
    group), type→instance and group↔member edges, and the row slots of the
    seven derived tables. The affected set is **derived from the graph**, not
    scanned: on `spine-10k` an edit-type visits 9,542 instances (19,084
    dependency reads) and a move visits 1 host group (2 reads).
  - **Memoised design hash**: the design-fingerprint JSON is cached as per-row
    string pieces plus the assembled byte buffer and digest; after an edit only
    the changed rows are re-encoded, the buffer is patched in place when every
    piece keeps its byte length (else spliced), and one `blake3` gives the
    digest — identical to `Building.design_hash()`.
  - **Delta validation**: the edited types table whole + the affected instance
    records + the changed rows with the legacy rules + the host budget, in
    place of the whole-model `validate_building_after_family_edit`; an edit
    whose delta rules cannot be proven (a Room type or Room instance, pinned
    solver runs or source facts, a row-count change, a changed row outside
    geometry/openings, a changed node count, a building with declared agents,
    ports or relations — their checks (`Store.validate_agent_position` over
    the evaluated geometry, the port frame check, `relations.validate`) read
    the changed geometry rows, so such a building takes the stateless
    validated path — or an unresolved-shaped store) falls back to the
    stateless SDK path and drops the graph. An
    envelope-coupled affected assembly is not a fallback condition: the
    affected assemblies are the derived rows from `assembly_from_layers`
    (`src/families.blood` 715 in the merged tree), always `.FixedEnvelope`, so
    the condition cannot arise; `check_assembly_row` refuses such a row typed
    `.Unsupported` instead — a typed refusal of a row the derive cannot
    produce, not a fallback.
  - **Affected views** (`scarpa.edit_views`): `ViewCache` materialises the
    seven building-level views — `instance_views`, `instance_list`,
    `type_schedule`, `takeoff_schedule`, `materials_schedule`,
    `opening_schedule`, `space_schedule` — and `ViewCache.update(cache,
    building, digest, affected_ids)` recomputes only the affected rows, using
    lean closed-form element facts (single-node rectangular extrusions) with
    `quantities.element_report` as the fallback, and re-sums every total in
    the from-scratch order so each view equals the from-scratch function bit
    for bit. A cache built for another building, an empty digest, or a
    non-empty affected list at the digest the cache already matches fails
    typed ("view cache stale"); a declaration-count change needs a fresh
    `ViewCache.build`. `ViewCache.update` identifies a cache by building id,
    ten table counts and the caller-supplied digest (the building is never
    re-hashed there), so the caller must pass the session's digest
    (`Session.design_hash()`; the session's cached digest is never re-derived
    either). Not in this leg: `quantities.element_report(s)` on the
    changed rows (per-row geometry hash), `scene.build_scene` and
    `render.render_building`. The spine-10k full view-equality test (added at
    `382e1c9` with the views leg, one test; a worktree experiment that split it
    into two tests still measured 22.9 s and 24.4 s at CPU load 1 % in the dev
    test build and was not committed) was removed from the native suite at
    `43592c4` because the dev-build cost (ViewCache.build 10.4–11.4 s + one
    views_equal 10.8 s) exceeds the default
    30 s test timeout on a shared host; spine-10k view equality is proven by
    `bench … views` on the release exe
    (`examples/spine/rq083-views-merged-2026-12-30.txt`,
    `examples/spine/rq083-sweep-2026-12-30.txt`: facts gate + all seven views
    =yes after the last edit-type and last move-instance), and the suite keeps
    view equality on office-archetype-families (build, edit-type ribbon width,
    partition move, room move, controls, rebuild) plus the spine-10k
    `element_facts` equality over all 9,881 rows. The dev-build timings are a
    worktree clock probe (not committed as code); raw output in
    `examples/spine/rq083-views-devbld-probe-2026-12-30.txt`.
  - **Bench verbs** (`scarpa bench BUILDING WORKLOAD`): `open`, `edit-type`,
    `move-instance`, `breakdown`, `breakdown-session TYPE_ID PARAMETER
    VALUE_UM` (per-phase split of one edit-type and one move-instance through
    the graph), `graphinfo` (graph nodes, edges, slots, pieces, cached
    digest), `views` (the same 20-edit sequence with `ViewCache.update` after
    each edit, per-kind p50/p95, facts and view equality gates), `views-breakdown`
    (per-phase split of one edit-type views update), `undo`, `edits`.
  - **Measured** at 10,000 instances (`examples/spine/spine-10k.scarpa`),
    unified tree `7535473` (merge `6d1bca3` of `feature/rq083-graph`
    `8d1ac00`), quiet runs on a shared host — evidence in
    `examples/spine/rq083-edits-20.txt` (follow-up section),
    `rq083-graph-2026-12-30.txt`, `rq083-views-merged-2026-12-30.txt`,
    `rq083-sweep-2026-12-30.txt`: over 20 consecutive edits (10 `edit-type`,
    each changing 9,542 instances, and 10 `move-instance`, each changing one
    instance) per-edit mixed p95 **33.8–44.0 ms** (p50 12.3–18.4) against the
    ≤ 100 ms p95 target — **met** (the main exe before the change read p95
    216.1 / 222.1 ms in the same sweep; the graph branch's pass-4 clean runs on
    the same code read mixed p95 37.8–41.6 ms). Per kind: edit-type p95 **34.8–49.9
    ms** (p50 31.3–39.5; the worst run sits at the ≤ 50 ms line), move-instance
    p95 **12.3–18.4 ms** (p50 10.1–11.5; ≤ 20 ms). One edit-type through the
    graph is 37.1–37.5 ms p50 (9,542-row encode 12.8–14.6 ms, blake3 7.0–8.9
    ms, install 3.5–6.7 ms, derive 4.3–6.5 ms, records + delta validation
    3.4–3.5 ms on the unified tree).
    Affected views: update p95 **13.6–16.1 ms** for an edit-type (9,542 rows;
    p50 10.5–12.5) and p95 **1.2–2.7 ms** for a move (p50 0.6–0.8) against the
    ≤ 20 ms leg — met; all seven views equal the from-scratch functions and
    the lean facts equal `element_report` on all 9,881 geometry rows (9,832
    lean + 49 fallback). One-time costs, not in the leg: `Session.open` 56–79
    ms, `ViewCache.build` 1.30–1.45 s. **Not met**: the 20 ms CPU budget for
    the 10k-instance update itself (edit-type total p50 31.3–39.5 ms). The
    remaining edit-type cost is the row encode, the blake3 over the 15.8 MB
    fingerprint image, the row install and the derive. The element record
    `src/record.blood` stays unwired; schema 7, the file format and the 13
    design digests are unchanged.

## Phase 8 IFC-imported models

Read-only IFC import (`scarpa import-ifc`, `scarpa.ifc.import_ifc`) emits an
ordinary validated current-schema (schema 7 since the M-spine rebuild)
`scarpa.model.Building`, so every existing SDK
read query applies to it unchanged: `GeometryReport`, `QuantityReport`,
`SpaceReport` (declared footprints read from IFC FootPrint curves or
horizontal SweptSolid profiles), `OpeningSchedule`/`TakeoffSchedule`,
`Scene`/render and the schedules/sheets. There is **no IFC import command in
`scarpa.sdk.Command`** and no IFC export command; the import is a CLI/module
boundary outside the preview/commit transaction model. `import_source
{ file, sha256, schema, exporter }` is provenance metadata excluded from
`design_hash`, exactly like other optional metadata.
