# Review 004 — UI-0 review-003 fixes

Reviewer: independent re-reviewer (did not write the code).
Range: `403e1d4..4279029` (HEAD `4279029`), clean tree. Only this review file was written.
Read: `review-003-ui0-and-flatten.md`, `DESIGN.md`, `docs/research/ui0-build.md`, and the
committed `loop/ui/src` changes (`shell.rs`, `theme.rs`, `viewport.rs`, `command_line.rs`,
`commands.rs`, `core_link.rs`, `main.rs`, `model.rs`, tests).

**Verdict: CHANGES REQUESTED.** All three review-003 P1s are substantially fixed with real tests,
and every P2 has a concrete fix. One new data-safety regression on the boot path (P1-4) and one
unmet P1-3 sub-criterion (actions not blocked while the confirm strip is up) remain; both are
small, local fixes.

## Run vs inspected

- **Run**: detached worktree `scarpa-review-004` at HEAD (removed after), `cargo test --offline
  --manifest-path loop\ui\Cargo.toml` with `SCARPA_LOOP_EXE` pointing at the repo's
  `build/scarpa-loop.exe` → **52 passed, 0 failed, 23.5 s** (44 pure + 8 `#[gpui::test]`).
  Blood untouched (no Blood files in commit), not re-run.
- **Run (independent)**: Python recomputation of WCAG ratios for all new tokens/surfaces.
- **Inspected only**: all source/test diffs above, gpui 0.3.0 `on_window_should_close` and Windows
  `WM_CLOSE` handler, `DESIGN.md` diff, report claims. Did not run the desktop window; did not
  visually inspect screenshots.

## Review-003 findings

### P1-1 Failed OPEN preserves state; later SAVE valid — FIXED (except boot, see P1-4)

`open_plan_path` (`shell.rs:873-939`) stages into `open-candidate-<n>.scarpa`, validates all three
ways (`export-json` → `PlanModel::from_json` → `report`, `:795-800`), removes the candidate, and
only then `swap_working` + adopts state; every failure path leaves plan, working bytes, doc path,
dirty, undo/redo, selection and current layer untouched. `new_blank` validates the same way.
Test `failed_open_keeps_current_plan_and_later_save_never_writes_bad_bytes` (`:6679-6777`) covers
missing/malformed/truncated candidates while dirty and checks the saved file with a fresh
`export-json` (272 entities). Verified passing.

### P1-2 Atomic SAVE / working copy / PLOT — FIXED

`atomic_write_bytes` (`shell.rs:414-438`): unique `create_new` sibling, `write_all` + `sync_all`,
Windows `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)` (`:385-405`), POSIX `rename`; old
destination never deleted; failures remove the temp and leave destination bytes intact. Used by
`save_to` (`:1525-1540`), `swap_working` (`:810-815`, every edit/undo/redo/candidate), and PLOT
(`:1559-1588`, render to unique sibling `.svg` then atomic replace). Undo/redo now use in-memory
`working_bytes`, no `unwrap_or_default()` re-read. Tests (`:6631-6830`) replace twice, directory,
missing parent, Windows read-only target, shell-level failure keeps dirty/doc_path/clean
baseline/working copy, retry succeeds, no lingering temps; all passed.

### P1-3 Unsaved NEW/OPEN/QUIT confirmation — MOSTLY FIXED (blocking gap P2-1)

Gates on `dirty` for typed NEW/OPEN, QAT New, Ctrl+N, QAT/Ctrl+O (dialog result calls
`request_open`), and window close (`main.rs:150-158` → `allow_close`, `shell.rs:1017-1025`; gpui's
Windows `WM_CLOSE` handler honours `false`). Esc/N/Cancel preserve state; explicit Y/button
discards; undo/redo clear only after confirmed NEW/OPEN; `Save, then continue` saves then
continues when `doc_path` exists; smoke bypass is explicit (`smoke_mode`, `:1017-1018`). Test
`dirty_new_open_quit_require_confirmation_and_clean_plans_do_not_prompt` (`:6832-6938`) passes.

However the claim "other commands and viewport clicks are blocked while the prompt is open" is
only true for the typed command line (`on_submit`, `:1274-1307`) and viewport mouse-down
(`:3804-3807`, `:3887-3889`). `on_ui` (`:3527`) and the key actions (`:4219-4273`) have no pending
guard, so QAT Undo/Redo/New, ribbon tools/modify commands, Accept proposed, layer toggles, Plot,
Save As, Ctrl+Z/Y/P/… all execute while the strip is up. No silent data loss (Y/button is still
required to discard), but the criterion "blocks other actions while pending" is not met.

### P2 findings

1. **Dark-paper contrast — FIXED.** `layer_display_color` on paper maps any layer <3:1 against the
   sheet to fixed `PAPER_INK #1B222A` (`theme.rs:15,201-207`); on-paper selection/hover use
   `paper_select`/`paper_hover` (`viewport.rs:515-517`). Test ratios: PAPER_INK 14.9–15.4:1. New
   regression for PROPOSED on paper: see P2-3.
2. **Grip cap — FIXED.** `viewport.rs:602` paints `display_grips(e)` (≤24, `model.rs:963-971`) and
   skips hidden layers (`:600`); test `dense_entity_grips_are_capped_for_display` passes.
3. **Palette-header focus ring — FIXED.** `palette_section` (`shell.rs:5273-5295`) reads
   `KB_FOCUS_ID`, draws tint + focus colour + `focus_ring` shadow + `aria_expanded`; test
   `focus_order_reaches_palettes_inbox_rows_and_command_line` (`:6991-7052`) passes. Minor: border
   bottom switches 1→2 px (`:5286`), a 1 px layout shift on focus (P2-5).
4. **Accessibility — FIXED (best effort, caveats disclosed).** Viewport `Role::Canvas` + label
   (`:5019-5023`); command-line wrapper `Role::TextInput` + prompt/value/placeholder
   (`command_line.rs:664-675`); inbox row inner `Role::Button`, label, `tab_stop` (`:5722-5733`);
   cycling rows `Role::Button` + label + `tab_stop` (`:5878-5887`); `ui_btn` `Button`,
   `aria_label`, `aria_toggled`, `tab_stop(enabled)`, "— unavailable" (`:4333-4447`); 2 px focus
   ring as stacked shadows at 2 px offset (`:4307-4324`, no layout shift on buttons). OS focus
   staying on the command line is disclosed in the deferred list.
5. **Contrast tokens — FIXED; density deferred honestly.** `ink_muted` light `#5C5F77` / dark
   `#9099B2`, focus light `#4E5FD6` / dark `#7AA2F7`, screen `proposed_ink` light `#7C3AED` /
   dark `#A78BFA`, print `#7C3AED` (`theme.rs:93-125`); `DESIGN.md:41-52` updated to match. My
   ratios: muted 4.73–6.01; focus 4.04–6.79 on all surfaces; proposed 4.31–6.28; paper select/hover
   5.33–5.57. Test `contrast_tokens_clear_wcag_aa_floors` (`:249-292`) passes. 9–10.5 px labels /
   17–24 px rows remain deferred (`ui0-build.md:467-470`), honest vs DESIGN.
6. **Promised surfaces — FIXED/DISCLOSED.** Full register chip (`core_link.rs:36-45`,
   `shell.rs:4514,5990`), `View 1:n` (`:6032`), Properties `Not claimed` (`:5497`), deferred list
   names right-click sheets, palette dock, per-field DECLARED/rule ids, `Paper` vocabulary.
7. **Undo layer + dirty baseline — FIXED.** `Snapshot` includes `current_layer` (`:154-161`),
   restored and validated (`:1448-1457`, `:1459-1523`); dirty = `working_bytes != clean_bytes` in
   `swap_working` (`:810-815`); test `undo_restores_current_layer_and_dirty_baseline`
   (`:6940-6989`) passes.
8. **Curves — FIXED.** `ui0-curves.scarpa` (12 entities: 2 bulged polylines, 1 full + 1 partial
   ellipse, 1 open + 1 closed spline, 6 labels), `ui0-dark-curves.png`, test
   `curves_fixture_exercises_ellipse_spline_and_bulge_paths` (`:7060-7118`) passes. Adaptive
   display tolerance 0.2 px sagitta clamped 0.002–0.05 mm (`viewport.rs:115-117`), model/picking
   tolerance 0.02 mm (`model.rs:525-545`); ellipse steps analytic (bound holds), spline recursive
   flatness (tested vs dense reference on 6-control curves; 1024-control case checks adaptation
   and endpoints only — heuristic, see residual risks).
9. **Test-gate binary dependency — unchanged, disclosed** (`ui0-build.md:475-478`); scripts
   untouched.
10. **Minor honesty cleanups — FIXED.** TEXT/SPLINE help (`commands.rs:21-22`), LAYER NEW rejects
    trailing tokens (`shell.rs:3146-3153`), PLOT stderr warning (`:1579-1581`), `status_word`
    warning (`core_link.rs:163-164`); Info severity deferred and disclosed.

**Skills / deferred list.** Skill-use evidence is now present (`ui0-build.md:8-26`: `impeccable`,
`emil-design-eng`; `animate`/`animation-performance` not loaded, reason given). Deferred list is
mostly honest but has stale claims (P2-4).

## New findings

### P1-4 (new regression, data safety) — Boot-time failed OPEN/NEW leaves a clean, unbacked empty working copy; SAVE writes 0 bytes

`Shell::new` starts with `working_bytes: Vec::new()`, `dirty: false` (`shell.rs:685-686`). If the
startup `open_path` fails validation, `boot` (`:778-782`) calls `open_plan_path`, which now
returns without creating a working copy (`:892-899`), and never falls back to `new_blank`. The
fallback plan is shown as clean. `save_to` (`:1525-1532`) now writes `self.working_bytes` with no
non-empty/validity check, so `SAVE <existing path>` atomically replaces an existing `.scarpa` file
with **0 bytes** and echoes success ("saved"). The old `save_to` read `work_plan` and failed with
"cannot read working plan" instead, so this is introduced by the fix. Same state results if a
blank NEW fails at boot. Fix: on boot failure fall back to `new_blank` (and on blank failure
refuse SAVE), and/or have `save_to` reject an empty/unvalidated working copy (e.g. validate or
require `!working_bytes.is_empty()`). Not covered by tests.

### P2-1 (P1-3 residual) — Toolbar/QAT/ribbon/palette actions and shortcuts run while the unsaved prompt is open

QAT Undo/Redo/New, ribbon tools/modify commands, Accept proposed, layer toggles, Save As, Plot,
and Ctrl+Z/Y/P/etc. are not gated by `pending_confirm` (`shell.rs:3527`, `:4219-4273`,
`:4536-4545`). Typed commands and viewport clicks are blocked, so no silent loss, but the report's
claim (`ui0-build.md:121-122`) is false and a pending strip can become stale (e.g. SAVE succeeds →
dirty=false, strip still says "Unsaved changes"). Add a pending guard in `on_ui`/key actions
(allow only Cancel/Save/SaveThenPending/ConfirmDiscard) and clear or re-evaluate the strip when
dirty becomes false.

### P2-2 — "Save, then continue" without a doc path does not continue; stale strip after SAVE

`save_then_pending` (`shell.rs:1002-1013`) calls `ui_save_as_dialog` when `doc_path` is None; the
async callback (`:3460-3476`) only calls `save_to`, never `confirm_pending`, so after Save As the
pending action is not applied and the strip remains on a now-clean plan. Typed `SAVE` while
pending behaves the same. (`ui0-build.md:458` mentions Save As but not the missing continuation.)

### P2-3 (new regression) — Dark-theme PROPOSED ghost on Paper is 2.53:1

`viewport.rs:542` draws `theme.proposed_ink` regardless of `on_paper`; dark `#A78BFA` on paper
`#F7F7F2` is **2.53:1** (was 5.30:1 with `#7C3AED`). The contrast test (`theme.rs:274-282`) omits
paper. Use `#7C3AED` (or a darker violet) on paper in dark theme and add the assertion.

### P2-4 — Report inaccuracies

`ui0-build.md:6` says only `loop/ui/` and the report changed (DESIGN.md also changed);
`:148-150`, `:406-409` say DESIGN.md is out of scope / still lists placeholders (it was updated in
this commit, `DESIGN.md:41-52`); `:121-122` overstates blocking; `:458` omits the Save As
non-continuation. Update the report.

### P2-5 — Minor focus/test/geometry defects

- Custom focus order includes disabled QAT Undo/Redo (`shell.rs:589-590`) but `ui_btn` draws no
  ring when disabled (`:4337`), so the ring vanishes on those entries.
- Confirm/cancel via Enter on strip buttons does not reset `kb_focus` (`confirm_pending`,
  `cancel_pending`, `:977-1000`); the ring jumps to a clamped unrelated item.
- Inbox row `tab_stop(true)` even when not clickable (`:5726`).
- Spline flatness uses 3 sample points (not a proved bound like ellipses) and the 1024-control
  test does not assert dense accuracy; fixture hit test asserts `is_some()`, not the exact id.
- Light-theme selected geometry on model canvas still uses `#7287FD` at 2.81:1 (pre-existing;
  focus ring and paper selection were fixed).

## Residual risks

x86-64 desktop only; no real Narrator/UIA, IME, native dialogs or real-window run by this
reviewer; smoke mode intentionally bypasses the quit guard; `MoveFileExW` replace does not
preserve explicit destination ACLs/attributes (`ReplaceFileW` would) and crashed runs can leave
hidden `.tmp-<pid>-<n>` siblings; POSIX path lacks directory fsync and Windows was the only path
run; adaptive spline flattening per pointer move on pathological 1024-control curves can reach
the 4096-segment cap (cost unknown, not benchmarked); typography density remains below DESIGN.
