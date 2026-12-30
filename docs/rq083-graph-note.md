# RQ-083 working note: the edit dependency graph and fragment cache

This is a working note of the graph core engineer; it is **merged into
`feature/rq083-views` (the PR branch)**, not a separate deliverable. It
records what the graph path is, why it is equivalent to the stateless SDK
path, and the measured numbers. The captain folds the final wording into
`docs/performance.md` (§ M-spine D7, the RQ-083 follow-up subsection) and
`docs/sdk.md`.

## What was built

- `src/edit_graph.blood` (`scarpa.edit_graph`): `EditGraph` — the dependency
  graph of one resolved building plus the design-fingerprint fragment cache.
  - Nodes/edges: a node per declared type (`type_map`, `type_instances` type id
    -> declaration indices), a node per declared instance (`instance_index` id ->
    declaration index), the host-group partition (`group_of`,
    `group_members`: an opening shares its host wall's group, every other
    instance is its own group; `opening_hosts` records every instance id that
    hosts an opening), and the row slots of every instance-derived table
    (`slots`: `entities`, `geometry`, `material_stacks`, `assemblies`,
    `openings`, `spaces`, `level_refs`; authored prefix + per-declaration row
    start/count from one pointer walk per table in declaration order).
  - Fingerprint fragment cache: the exact `DesignFingerprint` JSON image as an
    ordered piece list (`pieces`), the piece index of every row of the tables
    an edit can change (`geometry_at`, `openings_at`, `entities_at`,
    `material_stacks_at`, `spaces_at`, `assemblies_at`, `level_refs_at`,
    `type_at`, `instance_at`, `materials_at`, `levels_at`), and the assembled
    byte image held as one `std.bytes.Bytes` buffer (`assembled`) with each
    piece's byte offset (`piece_off`). `digest` is blake3 of the assembled
    image as lowercase hex — the `canonical_hash` algorithm. `EditGraph.build`
    proves it equals `building.design_hash()` on every committed fixture
    (`tests/edit_graph_tests.blood`).
  - `prepare_type_edit` / `prepare_move_edit` validate what the SDK path
    validates, in the same order with the same typed errors: the edited types
    table (`validate_types`), the affected instance records
    (`scarpa.families.validate_instances_at_indexed`: `check_instance_record`'s
    rules with the opening host looked up in a map instead of the linear scan —
    additive, `validate_instances_at` unchanged), the derived fragment, the
    delta validation (`validate_delta`, below), the row diff against the slots,
    the re-encoded replacement pieces and the new digest. The digest comes
    from the cached assembled fingerprint buffer in one of two ways:
    - **same byte lengths** (every replacement piece has exactly the length
      of the piece it replaces — the common numeric edit such as
      4900000 -> 4800000, or a move that keeps the digit count): the cached
      buffer is patched in place at the pieces' byte offsets, one
      `std.hash.blake3` runs over it, and the old bytes are restored before
      return (the graph stays untouched until `install_edit`, which applies
      the same patch);
    - **any length change** (e.g. 4800000 -> 12000000, z 0 -> 300000): a new
      buffer is spliced from the cached pieces and hashed; the plan carries it
      for `install_edit` to adopt.
    Nothing on the graph or the building is mutated by `prepare_*`. The
    replacement pairs are ordered by ascending piece index (`sort_replacements`)
    before the splice or patch, because a full-derive edit can change rows in
    both geometry and openings, which are separate table sections.
  - Two derive/diff modes:
    - **Geometry-only** (Wall / Column / Slab numeric parameter edit, every
      affected instance of those kinds, none hosting an opening):
      `scarpa.families.derive_geometry_rows` calls the same row builders
      `derive_wall` / `derive_column` / `derive_slab` use (extracted into
      `wall_geometry` / `column_geometry` / `slab_geometry`), so the rows are
      bit-for-bit the full derive's geometry rows; the diff is the effective
      value rule (a row changes iff the instance has no override for the edited
      parameter and the type's value changed), and delta validation is the
      per-row geometry check. The other derived rows (entity, stack, assembly,
      space, level_ref) are unchanged functions of the type/instance records —
      the invariants are documented at the diff and at `type_edit_head`.
    - **Full derive** (Opening edits, any edit touching a wall that hosts
      openings, move-instance): `scarpa.families.derive_instances` of the
      affected host groups; the new geometry and openings rows are each
      encoded once and the encoded piece string is compared with the cached
      piece (the piece is the row's canonical JSON encoding, so a row differs
      exactly when its piece differs: changed ids stay identical to
      `changed_instance_ids`, with no field-by-field struct compare), and the
      other derived tables are checked by row count under the same
      invariants. The encoded string is kept as the replacement piece.
  - `install_edit` moves the differing rows into place (`std.mem.replace`,
    fragment consumed with `move`), updates the declared type row (edit-type)
    or declared instance row (move), substitutes the re-encoded pieces,
    patches the cached buffer in place (same-length edits) or adopts the
    spliced buffer (recomputing piece offsets when a replacement changed a
    piece's byte length), and stores the new digest. Rows and records are
    moved, never cloned.
  - `enforce_budget` reproduces `scarpa.sdk.enforce_budget` on the candidate
    (entities, component records, first recipe-node overrun in table order).
  - Fallback to the stateless path when the delta rules cannot be proven: a
    Room type edit or Room instance in the affected set, pinned solver runs or
    source facts, a row-count change, a changed row outside geometry/openings
    in the full-derive mode, a changed geometry node count, a building with
    declared agents, ports or relations — their checks
    (`Store.validate_agent_position` over the evaluated geometry, the port
    frame check, `relations.validate`) read the changed geometry rows, so such
    a building takes the stateless validated path — or a building whose derived
    tables are not the resolved shape (`valid = false`). An
    envelope-coupled affected assembly is not a fallback condition: the
    affected assemblies are the derived rows from `assembly_from_layers`
    (`src/families.blood` 715 in the merged tree), always `.FixedEnvelope`, so
    the condition cannot arise; `check_assembly_row` refuses such a row typed
    `.Unsupported` — a typed refusal of a row the derive cannot produce, not a
    fallback.
- `src/families.blood`: additive `validate_instances_at_indexed` (the
  `check_instance_record` rules with `host_lookup: Map<str, u64>` instead of
  the linear host scan; `check_instance_record` now calls the shared
  `check_instance_record_located` with the scan — behaviour and error texts
  unchanged) and additive `derive_geometry_rows` (see above).
- `src/spine.blood`: `Session` owns `graph: EditGraph = EditGraph.empty()`
  (additive default so literal `Session { ... }` values still compile).
  `Session.open` builds the graph and caches its digest. `Session.apply`
  routes `edit-type` / `move-instance` through the graph (stale check against
  the cached digest before anything is installed; failures leave the session
  unchanged); `edit-layer` / `edit-assembly` / `rename-building` keep the
  stateless `scarpa.sdk.commit` path and drop the graph, so the next
  graph-path edit pays the one-time rebuild. `undo` / `redo` route the
  `edit-type` / `move-instance` inverses and re-applications through the graph
  with the existing conflict checks and messages. The history tail is
  `entries.truncate(applied)` + push instead of cloning every previous entry.
  `Session.apply_phased` (`needs { std.sys.Clock }`) is the breakdown
  instrument; `Session.apply` itself needs no clock service.
- `src/main.blood` (bench section only): `bench <fixture> graphinfo`,
  `bench <fixture> breakdown-session TYPE_ID PARAMETER VALUE_UM`; `bench ...
  edits` unchanged in format.

## Delta validation (why it is equivalent to the legacy validator)

See the comments above `validate_delta` and `check_derived_geometry_metadata`
in `src/edit_graph.blood`. On a valid input building, unchanged tables are the
ones already validated; the changed rows are checked with the legacy rules
(geometry per-row metadata — fast path for the one-node Extrusion rows the
derived kinds produce, same error values/texts, generic call otherwise;
datum/surface; profile evaluate; plan-host openings; openings loop + pairwise
overlap + `validate_aperture_host` + the surface-patch coverage check; assembly
datum/layer rules against the new substrate geometry row via
`check_assembly_row`; kernel requirements via index lookups). Geometry-only
fragments reduce to the geometry per-row checks (assembly, stack, opening and
kernel rows are unchanged from the valid input). Buildings where any of that
is not provable take the legacy path.

## Numbers

Raw evidence: `examples/spine/rq083-graph-2026-12-30.txt` (pass 1 at base
20f575e; pass 2 in a working tree, partly load-limited; pass 3 at commit
89446b6 on a quiet host; pass 3 addendum two more edits runs on a quiet host;
pass 4 at 8d1ac00: one quiet breakdown-session run, then a clean retry block).
`gpu_use.ps1` said GPU QUIET before and after every block; the CPU-load
column is recorded beside each block. A block whose recorded load is ≥ 50 %
is load-limited and is reported as such, not as a claim.

### `bench … graphinfo` (spine-10k)

```
graphinfo nodes type=39 instance=10000 host_group=9879 type_instance_edges=10000 group_member_edges=10000 authored_ids=0
graphinfo slots entities=10000/10000 geometry=9881/9881 material_stacks=9881/9881 assemblies=9881/9881 openings=121/121 spaces=119/119 level_refs=9881/9881
graphinfo fingerprint pieces=119701 cached_digest12=357939064cd4 valid=yes cached_digest_equals_design_hash=yes
```
(121 opening instances share their host wall's group: 10,000 − 121 = 9,879
groups. The graphinfo run overlapped the eval harness, so its one-time build
time 132 ms is load-limited and is not a claim; the counts are structural.)

### `bench … breakdown-session meet-partition length 4800000` (pass 3, quiet)

| phase (ms) | run 1 | run 2 |
|---|---:|---:|
| Session.open (one-time: graph + piece cache + clone) | ~95 | ~98 |
| dependents-derived (9,542 visited, 19,084 dependency reads) | 1.3 | 1.6 |
| validate-records (types table + 9,542 records) | 1.0 | 1.5 |
| derive-instances (geometry-only) | 10.1 | 7.4 |
| diff-encode (change rule + 9,542 geometry rows encoded) | 19.5 | 16.4 |
| validate-delta | 2.9 | 1.6 |
| hash-after (splice cached buffer + blake3) | 11.7 | 13.0 |
| budget + stale check | 0.0 | 0.0 |
| install (9,542 rows moved into place, pieces updated) | 4.5 | 6.9 |
| session bookkeeping | 0.2 | 0.2 |
| **edit-type total** | **51.6** | **49.1** |
| move-instance: hash-after / install / total (1 instance) | 11.9 / 0.9 / **14.3** | 11.5 / 3.0 / **18.2** |

### Pass 4 at 8d1ac00 (in-place fingerprint patch + encode-first diff)

`breakdown-session meet-partition length 4800000`, quiet run (cpu_load 6 %
before, 3 % after; GPU QUIET before and after):

| phase (ms) | pass 3 (run 1 / run 2) | pass 4 quiet run |
|---|---:|---:|
| Session.open (one-time) | ~95 / ~98 | 64.7 |
| dependents-derived | 1.3 / 1.6 | 0.9 |
| validate-records | 1.0 / 1.5 | 0.9 |
| derive-instances (geometry-only) | 10.1 / 7.4 | 5.3 |
| diff-encode (9,542 geometry rows encoded once, compared as piece strings) | 19.5 / 16.4 | 12.8 |
| validate-delta | 2.9 / 1.6 | 1.3 |
| hash-after | 11.7 / 13.0 | **8.9** (patched the cached buffer in place + one blake3) |
| budget + stale check | 0.0 / 0.0 | 0.0 |
| install | 4.5 / 6.9 | 6.7 |
| session bookkeeping | 0.2 / 0.2 | 0.2 |
| **edit-type total** | **51.6 / 49.1** | **37.5** |
| move-instance: hash-after / install / total | 11.9 / 0.9 / 14.3 — 11.5 / 3.0 / 18.2 | 9.3 (spliced: z 0 -> 300000 changes digit count) / 1.2 / **11.7** |

The other pass-4 breakdown-session run and all three pass-4 `edits` runs in
that block ran with another worker's process at 53–100 % CPU load
(cpu_load_pct 100 / 100 / 53 before) and are load-limited: edit-type p95
68–110 ms, move p95 19–49 ms, control p50 244–416 ms; they are recorded in
the evidence file and not claimed. The pass-4 clean retry block (after the
host was released) is the claim:

Clean retry block on the host released by the captain (head 8d1ac00, GPU
QUIET before and after every run, `gpu_use.ps1` exit 0):

- clean run 1 (cpu_load 0 % before, 1 % after; one unrelated `blood test`
  process from the views worker exited during the run): mixed p50 **13.7** /
  p95 **39.4** ms; edit-type p50 **34.0** / p95 **40.1**; move-instance p50
  **11.3** / p95 **13.7**; full-rebuild control p50 233.1 ms.
- clean run 2 (cpu_load 3 % before, 14 % after): mixed p50 **12.5** / p95
  **37.8** ms; edit-type p50 **33.6** / p95 **41.8**; move-instance p50 **10.3**
  / p95 **12.5**; control p50 228.6 ms.
- clean run 3 (cpu_load 1 % before, 1 % after): mixed p50 **13.4** / p95
  **41.6** ms; edit-type p50 **33.7** / p95 **43.6**; move-instance p50 **11.7**
  / p95 **13.4**; control p50 235.9 ms.

On the `blood_or_cohort_processes=1` counter in this block: it is the views
worker's own targeted `blood test` finishing (recorded as 1 after runs 2 and 3
and before run 1); no bench or harness ran concurrently with these runs, the
counter never entered the measured process, and the GPU was QUIET before and
after every run.

Pass 4 against the RQ-083 targets: edit-type p95 40–44 ms (target ≤ 50 ms,
comfortably under; p50 33–34 ms), move-instance p95 12–14 ms (target ≤ 20 ms),
20-edit mixed p95 38–42 ms (target ≤ 100 ms; margin target ≤ 85 ms met by
about 2×). Equality unchanged: `edits-20 design 35b6dcd368a4 (equals full
rebuild: yes); first edit-type affected instances 9542; first move-instance
affected instances 1; applied 20`. A first quiet-watcher attempt at 17:28
recorded `SKIPPED` (host at 57–100 % from other workers' tests); no timing
was taken there. For the record, the captain's separate sweep of the unified
PR tree (same code merged) measured mixed p95 44.0 / 41.6 ms, edit-type p95
49.9 / 43.5, move p95 18.4 / 13.6.

`affected 9542; changed ids 9542; new design 35b6dcd368a4` (edit-type);
`affected 1; changed ids 1; new design 134e8923659b` (move-instance).

### `bench … edits` 20 edits (10 edit-type + 10 move-instance)

Pass 3, quiet host (cpu_load 0–2 % before/after, GPU quiet):
- addendum run 1: mixed p50 **16.1** / p95 **45.5** ms; edit-type p50 **42.4** / p95 **50.4**;
  move-instance p50 **12.6** / p95 **16.1**; full-rebuild control p50 291.7 ms.
- addendum run 2: mixed p50 **17.3** / p95 **51.5** ms; edit-type p50 **40.4** / p95 **52.5**;
  move-instance p50 **12.8** / p95 **17.3**; control p50 290.1 ms.
- pass 3 run 3 (quiet after, cpu_load 65 % before): mixed p50 17.3 / p95 54.1;
  edit-type p50 47.3 / p95 54.1; move p50 14.7 / p95 17.3; control p50 307.7.
- pass 3 run 1 and run 2 are load-limited (the host load rose to 80–100 %
  mid-run: edit-type p95 131.9 and 94.2 ms, control p50 398 / 548 ms).
  Pass 2 (working tree, partly loaded): mixed p95 60.5 / 64.3 / 74.9 ms.

Every run: `edits-20 design 35b6dcd368a4 (equals full rebuild: yes); first
edit-type affected instances 9542; first move-instance affected instances 1;
applied 20`.

Pass 1 (base + graph, before the A–E levers, quiet host): edit-type apply
95.7 / 96.5 ms; move 19.4 / 21.2 ms; edits-20 mixed p95 102.1 / 95.6 / 91.3;
edit-type p95 105.8 / 109.9 / 92.6; move p95 21.4 / 20.3 / 22.7; control p50
310.0 / 336.0 / 302.5.

Against the RQ-083 record's targets on a quiet host: edit-type ≈ 49–52 ms
(target ≤ 50 ms, at the target; p50 40–42 ms, p95 50–53 ms), move-instance
p95 ≤ 17 ms (target ≤ 20 ms), 20-edit mixed p95 45–52 ms (target ≤ 100 ms,
margin target ≤ 85 ms met).

## Tests (`tests/edit_graph_tests.blood`, 12 tests) and what they prove

- Digest equality: `EditGraph.build`'s digest equals `Building.design_hash()`
  on ten committed fixtures (spine-10k, office-archetype-families,
  office-archetype, ordinary-house, insulated-wall, school-archetype,
  hapco-house-26-4, archdetail-detail, wave-field-roof,
  office-archetype-families-materials).
- Graph structure: node/edge/slot counts, `meet-partition` 9,542 instances, a
  type edit visits 9,542 affected (19,084 dependency reads), a move visits 1
  host group (2 reads), a wall with 3 hosted openings is a group of 4, opening
  and Room edits, geometry-only eligibility and `derive_geometry_rows` equal to
  the full derive's geometry rows.
- Equality: every edit kind on spine-10k (wall length/height, move) and the
  families example (wall length, column height, slab width, opening width and
  sill, move of an opening and of a host wall, Room edit through the fallback)
  equals `sdk.commit` and the full rebuild field for field; digest equals
  `design_hash`; `affected_ids` equals `changed_instance_ids` sorted; an
  override-shielded opening stays off affected_ids.
- Geometry-only diff: a wall instance with its own `length_um` override stays
  off `affected_ids`, and an edit to the current value changes nothing.
- In-place patch vs splice (pass 4): an equal-length edit (4900000 -> 4800000)
  and an equal-length move (dy 100000 on scale-part-000001) take the in-place
  patch path (`patched_in_place`, no new buffer) and their digest equals the
  full rebuild; a length-changing edit (4800000 -> 12000000) and move
  (dz 300000) take the splice path and equal the full rebuild; `prepare_*`
  leaves the graph unchanged (digest and 15,817,347-byte buffer intact) after
  each; a session chain of equal / length-changing edits and moves (and back)
  equals the full rebuild at every step with `session.graph.digest ==
  design_hash`.
- Error parity: 12 invalid edits on spine-10k, 12 on the families example and
  2 on ordinary-house fail through `Session.apply` and `sdk.commit` with the
  identical typed error text; a no-op edit leaves the digest unchanged, lists
  no affected id and chains a record.
- Controls: literal stale sessions (both edit kinds) refuse typed "stale";
  rename (legacy path) then move (graph path) equals the full rebuild;
  undo/redo through the graph path restore the byte-identical SCMB building;
  the diverged-undo control still fails "expected"; budget parity on three
  tight budgets; `apply_phased` equals `apply` and reports every phase; 20
  mixed edits end at `35b6dcd368a4` and equal the full rebuild.

Existing `tests/spine_edit_tests.blood` (4 tests) pass unchanged — the literal
`Session { ... }` constructors, stale/diverged controls included.

## Gates

`blood check --all-errors` ok; `blood lint src tests` 0 findings;
`blood build -o build\scarpa-spine.exe` ok; targeted tests green (12/12
tests/edit_graph_tests.blood at 8d1ac00, 4/4 tests/spine_edit_tests.blood
unchanged). At the final head `43592c4`: `edit_graph` 13/13 (the 12 above plus
the A1 fallback test for a building that declares agents, ports or relations),
`edit_views` 5/5 (the spine-10k full view-equality test, added at `382e1c9`,
was removed at `43592c4`, see `docs/rq083-views-note.md` and
`docs/performance.md`), `spine_edit` 4/4.

## Not done / deferred

- `edit-layer`, `edit-assembly`, `rename-building` remain on the stateless SDK
  path (the graph is dropped and rebuilt on the next graph-path edit).
- Remaining irreducible parts of the edit-type path on spine-10k (quiet
  pass-4 breakdown, total 37.5 ms): deriving the 9,542 new geometry rows with
  the same builders the full derive uses (~5–10 ms); encoding the 9,542
  changed rows to canonical JSON, 4.8 MB (~13–16 ms); blake3 over the
  15.8 MB fingerprint buffer (~7.8 ms, plus ~1 ms to patch the buffer in
  place); install, i.e. swapping 9,542 rows into the tables and 9,542 piece
  strings in the cache (~5–7 ms); records/types validation, delta validation
  and budget (~3–4 ms). The row encoding and the blake3 over the whole image
  are fixed by the fingerprint format (row skipping would need a different
  hashed format); the rest is row moves.
- Affected *views* (≤ 20 ms) are the views worker's branch, not this one.
