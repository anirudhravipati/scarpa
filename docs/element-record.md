# Element record — a closed prototype, not the model yet

`src/record.blood` (module `scarpa.record`) is the M-spine step 3 prototype: an
aspect-composed element record, data-driven element kinds and a declarative
exact-integer formula AST. **It is a closed prototype and is not wired into
the model.**

## What is true today

- No source module imports `scarpa.record`. `Building.types` is still the
  closed `scarpa.families.ElementType` enum and evaluation still matches on
  its variants.
- The module's public surface is its 15 public types (`ElementRecord`,
  `KindDef`, `KindRecord`, `TypeRecord`, `Formula`, `Aspect`, `AspectTag`,
  `AspectSlot`, `AspectSlotDecl`, `AspectRef`, `AspectRecord`,
  `ParameterDef`, `ParameterFormula`, `NamedValue`, `RecordError` and its
  helper enums). Every function in the module — `kind_table`, `validate_record`,
  `from_element_type`, `to_element_type`, `evaluate`, `record_hash` and the
  rest — is private. Nothing outside the module can call it.
- Only `tests/record_tests.blood` reaches the module (8 tests): the five
  kinds' records round-trip losslessly through `from_element_type` /
  `to_element_type` and the 13 pinned design digests are unchanged; the kind
  table is data (no evaluation path branches on a per-kind enum variant);
  malformed records fail typed; kind projections match the families
  vocabulary; the formula AST evaluates checked exact i64 micrometres and
  fails typed `Overflow` / `DivisionByZero` / `NonExactDivision`; every
  migrated fixture type's parameter formulas evaluate to its declared
  dimensions; `record_hash` is stable and changes when an aspect changes.
- The module header states the same contract (`src/record.blood`).

## What is not built: the cutover

The cutover — making the record the model — is remaining work and has its own
step. It is not part of the M-spine steps done so far. It needs:

1. Making `Building.types` the record (`TypeRecord` / `ElementRecord`), not
   the closed `ElementType` enum, and carrying the design hash over unchanged
   (the 13 pinned digests are the contract).
2. Replacing every per-kind variant match in evaluation, validation,
   schedules and the SDK with lookups over `kind_table()` and the record's
   aspects.
3. Exposing the module functions the cutover needs (kind lookup, record
   validation, the lossless adapters, parameter evaluation, `record_hash`),
   which are private today.
4. Re-running the gates: 13/13 design digests, the native test suite, the
   design evaluation suite, and the RQ-083 bench.

Until that step lands, the brief reports step 3 as **a prototype not wired
in**, and the model is the Phase 6 family model
(`scarpa.families.ElementType`).
