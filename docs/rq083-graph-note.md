# RQ-083 working note: the edit dependency graph and fragment cache

Branch `feature/rq083-graph` (graph core engineer). This note records what the
graph path is, why it is equivalent to the stateless SDK path, and the measured
numbers. The captain folds the final wording into `docs/performance.md`.

## What was built

- `src/edit_graph.blood` (`scarpa.edit_graph`): `EditGraph` — the dependency
  graph of one resolved building plus the design-fingerprint fragment cache.
  - Nodes/edges: a node per declared type (`type_map`, `type_instances` type id
    -> declaration indices), a node per declared instance (`instance_index` id ->
    declaration index), the host-group partition (`group_of`,
    `group_members`: an opening shares its host wall's group, every other
    instance is its own group), and the row slots of every instance-derived
    table (`slots`: `entities`, `geometry`, `material_stacks`, `assemblies`,
    `openings`, `spaces`, `level_refs`; authored prefix + per-declaration row
    start/count from one pointer walk per table in declaration order).
  - Fingerprint fragment cache: the exact `DesignFingerprint` JSON image as an
    ordered piece list (`pieces`) and the piece index of every row of the
    tables an edit can change (`geometry_at`, `openings_at`, `entities_at`,
    `material_stacks_at`, `spaces_at`, `assemblies_at`, `level_refs_at`,
    `type_at`, `instance_at`, `materials_at`, `levels_at`). `digest` is
    blake3 of the assembled pieces as lowercase hex — the `canonical_hash`
    algorithm. `EditGraph.build` proves it equals `building.design_hash()` on
    every committed fixture (`tests/edit_graph_tests.blood`).
  - `prepare_type_edit` / `prepare_move_edit` validate what the SDK path
    validates, in the same order with the same typed errors: the edited types
    table (`validate_types`), the affected instance records
    (`scarpa.families.validate_instances_at_indexed`: `check_instance_record`'s
    rules with the opening host looked up in a map instead of the linear scan —
    additive, `validate_instances_at` unchanged), the derived fragment
    (`derive_instances`), the delta validation (`validate_delta`, below), the
    row diff against the slots (`Eq` compare: only differing rows become row
    writes; unchanged rows stay off `affected_ids`), the re-encoded replacement
    pieces and the new digest (assemble cached pieces with replacements + one
    blake3). Nothing is mutated.
  - `install_edit` writes the differing rows in place at their slots, updates
    the declared type row (edit-type) or declared instance row (move),
    substitutes the re-encoded pieces and adopts the new digest.
  - `enforce_budget` reproduces `scarpa.sdk.enforce_budget` on the candidate
    (entities, component records, first recipe-node overrun in table order).
  - Fallback to the stateless path when the delta rules cannot be proven: a
    Room type edit or Room instance in the affected set, pinned solver runs or
    source facts, a row-count change, a changed row outside geometry/openings,
    a changed geometry node count, an envelope-coupled affected assembly, or a
    building whose derived tables are not the resolved shape (`valid = false`).
- `src/families.blood`: additive `validate_instances_at_indexed` (the
  `check_instance_record` rules with `host_lookup: Map<str, u64>` instead of
  the linear host scan); `check_instance_record` now calls the shared
  `check_instance_record_located` with the scan. Behaviour and error texts are
  unchanged.
- `src/spine.blood`: `Session` owns `graph: EditGraph = EditGraph.empty()`
  (additive default so literal `Session { ... }` values still compile).
  `Session.open` builds the graph and caches its digest. `Session.apply`
  routes `edit-type` / `move-instance` through the graph (stale check against
  the cached digest before anything is installed; failures leave the session
  unchanged); `edit-layer` / `edit-assembly` / `rename-building` keep the
  stateless `scarpa.sdk.commit` path and drop the graph, so the next
  graph-path edit pays the one-time rebuild. `undo` / `redo` route the
  `edit-type` / `move-instance` inverses and re-applications through the graph
  with the existing conflict checks and messages. The history tail is now
  `entries.truncate(applied)` + push instead of cloning every previous entry.
  `Session.apply_phased` (`needs { std.sys.Clock }`) is the breakdown
  instrument; `Session.apply` itself needs no clock service.
- `src/main.blood` (bench section only): `bench <fixture> graphinfo`,
  `bench <fixture> breakdown-session TYPE_ID PARAMETER VALUE_UM`; `bench ...
  edits` unchanged in format.

## Delta validation (why it is equivalent to the legacy validator)

See the long comment above `validate_delta` in `src/edit_graph.blood`: on a
valid input building, unchanged tables are the ones already validated; the
changed rows are checked with the legacy rules (geometry per-row metadata,
datum/surface, profile evaluate, plan-host openings; openings loop + pairwise
overlap + `validate_aperture_host` + the surface-patch coverage check; assembly
datum/layer rules against the new substrate geometry row; `Store.require`
kernel requirements for the affected entities; recipe-node metadata limit).
Buildings where any of that is not provable take the legacy path.

## Numbers

(filled from `examples/spine/rq083-graph-2026-12-30.txt`)
