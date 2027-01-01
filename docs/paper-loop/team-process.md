# Paper Loop — team process, gates, and the manager's checklist

The worktree is `C:\Users\ravip\River Pilot\scarpa-paper-loop` (branch `feature/paper-loop`).
(The earlier USB worktree on E: was disconnected on 2026-12-31; the branch commits live in the
C: repository. Caches via `scripts/env.ps1` live at `C:\Users\ravip\River Pilot\.scarpa-cache`:
`CARGO_TARGET_DIR`, Blood `--db`, temp. Delete/move caches back to E: only when E: returns.)

**Model routing for teammates (active from 2027-01-01):** OrcaRouter free DeepSeek
`orcarouter/deepseek/deepseek-v4.1-flash-1214-free` is confirmed working and is the default
model for all new teammates (research, implementation, test pod, reviews). Fallback order if a
lane errors: OpenCode free `opencode/deepseek/deepseek-v4.1-flash-free`, then the session default
model; note any fallback. Existing in-flight teammates finish on the model they started with.
Code-writing teammates are verified by the manager on the actual gate regardless of model.

## Team roles (always a team; a manager notices gaps)

| Role | Owns | Must not |
|---|---|---|
| **Manager / integrator** (principal session + a dedicated gap-auditor teammate) | keeps the board, integrates, enforces gates, runs the gap audit, owns final claims | let a known gap ship silently; accept "it compiles" as done |
| **Research pod** (AutoCAD operations/UI, rendering, exact geometry, testing, literature) | sourced capability lists, must-support checklist, algorithms and citations | edit product code |
| **Blood core — exact2d** | `loop/src/exact2d.blood`, tests | edit plan/svg/main or old repo oracle |
| **Blood core — plan/CLI/SVG** | `loop/src/plan.blood`, `svg.blood`, `main.blood`, tests | edit exact2d or old repo oracle |
| **Rust sensor** | `loop/sense/` (DXF, synthetic sheet, deterministic raster sensor) | touch Blood or old repo code |
| **Rust eval harness** | `loop/eval/` (scenario runner, assertions, timings, JSON report) | fake results or gate on flaky timings |
| **Graphics experiments** | `loop/experiments/render-proto/` + `docs/research/experiments-render.md` | set product rendering architecture by assumption; measure first |

## Test ownership (binding from the UI-0 slice onward)

- **Tests are written by an agent separate from the implementation.** A developer writes the
  feature and may run throwaway checks, but the committed tests for that feature — unit,
  property, scenario, integration — are authored by the independent test/property pod from the
  contract and acceptance criteria, never by the developer who wrote the code. The implementer
  fixes failures; the test author decides whether the contract is met. This strengthens the
  frozen-oracle rule (no test/golden change in the same diff as product code).
- **Property tests are part of every slice.** Each slice ships seeded randomized property loops
  (Blood: deterministic LCG loops in `loop/tests/property_tests.blood`; Rust: deterministic
  property tests in `*/tests/property_tests.rs`) covering invariants such as:
  orientation antisymmetry/translation invariance; intersection symmetry and point-on-segment;
  area/length invariance under translation/rotation (bulge/ellipse/spline); encode→decode→
  encode byte equality; validation refuse-invalid; preview/commit state equality; accept
  idempotence; batch == sequential; sensor schema round-trip; curve fit→check within tolerance.
  Failing properties are reported with the seed, the developer fixes the product (never the
  property), and the seed becomes a fixed regression case.
- Test pod agents do not edit product code; they write new test files and report failures
  honestly. The manager gates the slice on both the feature tests and the property suite.

## Routine code review (every slice)

- **Every slice gets an independent code review before it is called done.** The reviewer is a
  separate agent from the authors (test/QA/manager pod), reviews the committed slice diff, runs
  or inspects the gate, and writes a review record under `docs/paper-loop/reviews/review-NNN-
  <slice>.md` with a verdict (PASS / CHANGES REQUESTED), findings ranked P0 (must fix before
  done) / P1 (fix in this or next slice) / P2 (later), each with file/line evidence and a
  concrete fix. Reviewers do not edit product code; authors fix and request re-review.
- **Review scope:** contract conformance and drift; correctness and edge cases; honesty/register
  (PROPOSED never issued, nothing silently dropped/faked, calibration/residual semantics);
  security and robustness (parser bounds, atomic writes, no partial artifacts, FFI/child-process
  boundaries, no unbounded loops/memory); performance against measured budgets; test and
  property coverage vs the contract; docs accuracy; skills loaded for UI work; no oracle changes
  in product diffs; dependency/licence notes.
- Review records are part of the repo history; routine means each slice has one, not just when
  something looks wrong. The manager gates the slice on the review verdict and records it.

## Skills (required where they fit)

Teammates and the manager **load the matching skill with the `skill` tool before doing that
class of work** — not as a checkbox after the fact. The relevant mappings for this product:

| Work | Skill(s) to load first |
|---|---|
| UI/UX design, critique, redesign, design system, interface polish, layout/typography/colour/accessibility, responsive behaviour | `impeccable` (primary UI design skill) |
| Component interaction polish, hover/press/focus states, popover/tooltip timing, transitions | `emil-design-eng` |
| Animation/motion (feedback, proposals appearing, view transitions, command line popovers) | `animate`; `animation-performance` when tuning frame cost; `remove-animations` when trimming; `review-animations` when critiquing |
| React/Next.js web chrome (if the UI shell uses it) | `vercel-react-best-practices` |
| Gestures/drag/swipe/sheets, or mobile/phone companion/PWA | `gestures`, `mobile-native`; `animate-expo` for React Native/Expo |
| Long-form docs, proposals, READMEs for people | `doc-coauthoring`, `docs` |
| PDF output/reading | `pdf` |
| Spreadsheets (schedules, take-off exports) | `xlsx` |
| Slides/presentations | `pptx` |
| Swift/macOS/iOS native work | `write-swift` |
| OpenCode tooling/plugins/questions about the harness | `opencode` |

A worker that designs a screen, panel, control, form, empty state, error state, or the Error Inbox
without loading `impeccable` first is not done. A worker that adds motion loads `animate`. A worker
who only changes geometry/tests/CLI may say `skills: not applicable` in its report. The manager
checks this in the gap audit, alongside performance and AutoCAD-convention fidelity.

## Agentic workflow (proven, fast)

1. **Contract first.** `docs/paper-loop/v0-contract.md` fixes the cross-language JSON/CLI/API
   boundary. A change to it is a reviewed change, not a silent drift.
2. **Test-first / tests with the slice.** Every teammate ships new tests in the same change;
   the Blood and Rust test loops are the primary feedback (`scripts/loop-test.ps1`).
3. **Frozen oracle.** Do not change, delete, loosen, or re-pin an existing check, golden,
   budget or tolerance in the same diff as product code (repo `AGENTS.md`). New checks are
   additions and welcome. Loosening a threshold to pass is forbidden. New product work lives in
   new files (`loop/`, `docs/paper-loop/`, `docs/research/`) so no old oracle is touched.
4. **No Python in the new loop.** Build, tests, eval harness and sensor are Blood + Rust.
5. **Small vertical slice, end-to-end.** Sense → import → report → accept → move → render must
   run on a real synthetic sheet and a DXF before breadth is added.
6. **Determinism by construction.** No wall clock, randomness (except fixed-seed synthetic
   noise), locale, or network in product paths. Re-running an output is byte-identical.
7. **Manager gap audit before "done".** The manager (a teammate separate from the author)
   checks: contract drift, missing error paths, missing tests, register honesty, performance
   budgets, usability conventions, docs claims vs evidence, and kills scope creep.
8. **Experiments are logged.** When an approach is uncertain (sensor algorithm, renderer,
   data layout), try at least two, measure, record in `docs/research/experiments-*.md`, keep the
   simplest one that meets the budget. Never "we'll see".

## Performance budgets (v0 targets, measured on this host)

| Path | Budget | Gate |
|---|---|---|
| Blood unit tests (`loop/tests`) | < 5 s | `scripts/loop-test.ps1` |
| Rust crate tests (`sense`, `eval`) | < 30 s debug/unit | `cargo test` |
| Rust eval harness (all scenarios) | < 30 s warm | `scarpaeval` exit 0 + report |
| `scarpa-loop` CLI startup + report on 100 entities | < 50 ms | eval report timing (sanity ceiling only) |
| `scarpa-loop render` SVG 500 entities | < 100 ms | reported; optimize if over |
| `scarpa-sense image` on 1200 px sheet | < 2 s | reported; ceiling 20 s |
| Native 2D viewport frame (later) | 16.7 ms @ 1600×1000 | not claimed in v0 |
| Disk writes | atomic only; no partial artifact on failure | tests |

Performance gates are sanity ceilings in v0, reported not hidden; tightening them is a separate
reviewed change once measurements are stable.

## Usability budgets (v0; AutoCAD conventions to copy)

- Register line always printed: `FACTS k / DERIVED n / ESTIMATES e / PROPOSED p / not claimed:`.
- `PROPOSED` is visibly distinct (dashed `#7C3AED` ghost) and never styled as issued.
- Errors are typed: `scarpa-<tool> for <path>: <reason>` on stderr, exit 1; usage errors exit 2;
  no output file on failure.
- Coordinate entry is integer micrometres at the boundary; mm at the human CLI where stated.
- AutoCAD vocabulary in outputs and docs: plan, layer, line, polyline, arc, circle, text,
  model space, paper space, plot, lwpolyline; do not call material build-ups "layers".
- Everything the user sees has a deterministic basis: no clock, no unstated defaults.

## Gap-audit checklist (the manager asks these every time)

- Does the slice actually run end-to-end from the built binaries, not just unit tests?
- Are all contract JSON keys present and decoded strictly? What happens on unknown/missing keys?
- Are failure paths typed and leave no partial file? Bad args, missing file, bad JSON, unknown id,
  unknown layer, invalid geometry (zero-length line, negative radius, out-of-paper coordinates)?
- Are `PROPOSED` objects never counted as issued geometry / DERIVED? Does `accept` change only state?
- Do `move`/`add-line` recompute intersections and consequences? Is the "how lines move and
  intersect" claim backed by a test?
- Does the sensor report calibration honestly (`known` vs `unclaimed`) and per-entity residual?
- Are performance numbers measured (not asserted)? Is the slow path or USB-write cost visible?
- Does the UI/CLI vocabulary follow AutoCAD? Are there stale naming collisions (e.g. building
  "layer" vs drawing layer)?
- Did anyone modify an existing oracle? (Run `python scripts/oracle-guard.py --base origin/main
  --head HEAD` before pushing; additions only pass.)
- Are docs claims about "works" backed by a test/measurement in this worktree?
