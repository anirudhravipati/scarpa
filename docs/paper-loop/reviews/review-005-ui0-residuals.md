# Review 005 — UI-0 review-004 residuals

Reviewer: independent re-reviewer (did not write the code).
Range: `9c98187..d8c0935` (HEAD `d8c0935`), clean tree. Only this review file was written.
Read: `review-004-ui0-fixes.md`, `git show HEAD`, `loop/ui/src/{shell,theme,viewport,model}.rs`,
`DESIGN.md`, `docs/research/ui0-build.md`.

**Verdict: PASS.** All five review-004 residuals are closed in code with real regression tests
that pass; no new P0/P1 and no functional P2. Remaining findings are minor P2 documentation
inaccuracies, one focus-ring reindex nit, and one diagnostic-loss nit; none affect data safety or
the stated criteria. Recommend fixing the P2 doc nits in the next touch.

## Run vs inspected

- **Run**: detached worktree `C:\Users\ravip\AppData\Local\Temp\scarpa-review-005` at HEAD
  (removed after), `SCARPA_LOOP_EXE=<repo>\build\scarpa-loop.exe`, `cargo test --offline
  --manifest-path loop\ui\Cargo.toml` → **56 passed, 0 failed, 24.75 s** (44 pure + 12
  `#[gpui::test]`). Cold compile; binary not rebuilt.
- **Inspected only**: all source/test diffs above, boot/save/confirm/key/pointer/render paths,
  `DESIGN.md` diff, report claims. Did not run the desktop window, native dialogs, or visually
  inspect the updated screenshots. Blood untouched (no Blood files in commit).

## Review-004 findings

### P1-4 Boot fallback + SAVE guard — FIXED

`boot` (`shell.rs:778-823`) checks `has_valid_working()` (`:849-853`: `SCMB` magic + on-disk
working file length matches) after startup OPEN; on failure it keeps the startup inbox (incl. the
`OPEN` error), calls `new_blank`, restores the combined inbox, and if blank creation also fails
marks `dirty=true` and logs a `startup` error. `new_blank` stages/validates a blank candidate and
only swaps via `swap_working` (`:864-912`). `save_to` (`:1597-1643`) refuses empty/non-SCMB bytes
before touching the destination, writes the exact bytes to a unique `save-validate-<n>.scarpa`
candidate and runs `export-json` → `PlanModel::from_json` → `report` (`validate_plan_at`
`:832-837`), removes the candidate, and only then calls `atomic_write_bytes`; any failure leaves
the destination and dirty/doc state untouched. Tests:
`startup_open_failure_falls_back_to_valid_blank_and_save_is_safe` (`:7290-7344`, missing +
malformed startup → validated blank with matching working file/bytes, OPEN row retained, `SAVE`
over junk yields a valid non-empty plan accepted by a fresh core `export-json`) and
`save_to_refuses_empty_or_invalid_working_plan_and_preserves_destination` (`:7346-7405`, empty +
SCMB-magic garbage refused, destination preserved, candidate cleaned, valid retry replaces and
validates). Verified passing. See P2-4 for a minor error-row loss on the double-failure branch.

### P2-1 Pending strip blocks all non-confirm actions — FIXED

`on_ui` (`shell.rs:3662-3670`) rejects everything except `ConfirmDiscard` / `CancelPending` /
`SaveThenPending`. `ui_toggle` (`:3518-3521`), `do_undo`/`do_redo` (`:1525-1528`, `:1561-1564`),
all `act_*` shortcuts (`:4396-4446`: Ctrl+S routes to save-then-continue, every other `act_*`
calls `pending_blocks`; F2 `CommandEvent::ToggleHistory` guarded at `:676-682`), typed commands
(`on_submit` `:1340-1373`, only Y/N/Esc and `SAVE` allowed), and viewport input (move `:3908-3912`,
left/middle down `:3951-3954`/`:4034-4036`, scroll `:4130-4133`) are blocked. `request_pending`
clears marquee/pan/tool so the unguarded `on_mouse_up` is a no-op while pending. Test
`pending_confirm_blocks_ui_actions_shortcuts_and_stray_commands` (`:7407-7526`) drives 38 `on_ui`
actions, F/Ctrl shortcuts, and stray typed commands and asserts an identical state snapshot; then
Cancel and ConfirmDiscard work and reset `kb_focus`. Viewport handlers are not driven by the test
(report discloses this at `ui0-build.md:455-456`); code inspection confirms the guards. Caveats
(not failures): typing any text while the focus ring is up clears `kb_focus` before refusal
(`:1334-1337`), and QAT Save is deliberately blocked while strip Save / Ctrl+S / typed `SAVE` work.

### P2-2 Save-then-continue without doc path — FIXED

Strip always offers `Save As, then continue` when `doc_path` is `None` (`render_confirm_strip`
`:5027-5060`; `focus_items` `:565-571`). `save_then_pending` (`:1054-1064`) opens
`ui_save_as_dialog_then(cx, true)`; on a chosen path (`:3584-3590`) `save_to` runs and
`confirm_pending` applies the pending action only if `!dirty` (i.e. save validated and replaced).
Cancel (`:3592-3601`) and save failure leave the strip pending and the plan dirty; typed
`SAVE path` while pending also continues after success (`cmd` SAVE, `:2650-2666`). Test
`save_then_continue_without_doc_path_uses_save_as_and_continues` (`:7528-7603`) covers button Save
As → NEW, typed SAVE no-path → NEW, Ctrl+S with doc path, and cancelled Save As keeping the prompt
truthful + N cancelling. Save-failure-while-pending is not explicitly driven with the simulated
dialog (code inspected only) — report overstates this slightly (P2-2 docs).

### P2-3 Paper PROPOSED `#5B21B6` — FIXED

`PROPOSED_PAPER` (`theme.rs:18`, placed in both themes `:109`, `:138`) is used only in the
on-paper branch of the proposed ghost (`viewport.rs:543-545`); model canvas keeps dark `#A78BFA` /
light `#7C3AED`, print keeps `#7C3AED`, dark model selection/hover (`focus == primary`; `info`)
are unchanged. Measured ratios on my recomputation: `#5B21B6` on `#F7F7F2` = **8.36:1**, on
`#FBFAF7` = **8.61:1** (≥4.5:1). `theme.rs:287-292` asserts ≥4.5:1 and guards that dark
`#A78BFA` on paper is <3:1. `DESIGN.md:50` records the token. Nits: `DESIGN.md:54` misstates the
dark model hover token (P2-1); `theme.rs:16,75` comments say “≥3:1 on both sheets” while the
actual floor/test is ≥4.5:1.

### P2-5 Minor items — FIXED (one residual nit)

- Disabled QAT Undo/Redo omitted from `focus_items` (`shell.rs:589-595`), matching `ui_btn`
  `enabled`/`tab_stop(enabled)` (`:4509-4510`, `:4608`), but see P2-3.
- Error Inbox rows: `clickable = !affected_existing.is_empty()` (`:5875-5899`) drives inner
  `Role::Button` vs `Role::Group`, `tab_stop(clickable)`, hover and click handler; `focus_items`
  uses the same criterion (`:628-634`). Ack remains a normal button.
- Palette header always reserves the 2 px bottom rule (`:5440-5462`), no focus layout shift.
- 1024-control spline now gets a dense reference accuracy assertion
  (`model.rs:1418-1424`, ≤1.25× tol); passes deterministically.
- Fixture hit test asserts the exact curve id (`shell.rs:7265-7267`); passes.
- Light model selection/hover now use `theme.focus #4E5FD6` / `paper_hover #0B6E8A`
  (`viewport.rs:517-518`); my ratios on light canvas `#EFF1F5`: **4.72:1** and **5.14:1** (≥3:1).
  No contrast test asserts model-canvas hover (theme test checks focus on canvas and paper_hover
  on paper sheet only).

## New findings (all P2, none blocking)

### P2-1 (docs, new) `DESIGN.md:54` records the wrong dark model hover token

The new row says dark model-space selection / hover = `primary #7AA2F7 / accent`; `viewport.rs:518`
uses `theme.info` (`#7DCFFF` dark) for model hover, not `accent` (`#FF9E64`). Fix the table cell.

### P2-2 (docs, stale/overstated) `ui0-build.md` inaccuracies

- `:8-9` says this follow-up “changed only `loop/ui/` and this report”; the commit also changed
  `DESIGN.md` (and three screenshots).
- `:189-192` and `:475-480` still say the `proposed_paper` row “can be added to DESIGN.md” /
  “optional follow-up”; `DESIGN.md:50` already records it. (Repeat of review-004 P2-4 class.)
- `:139` claims a “wheel/plot side-effect check”; the test simulates no wheel/mouse event (only
  Ctrl+P no-SVG side effect), while `:455-456` correctly discloses this.
- `:453` says “39 `on_ui` actions”; the list has 38.
- `:538-539` says a failed save while pending is tested with the simulated path prompt; only the
  cancel path is tested.
- `:251-252` says dense sampling is within 1.05× tolerance without noting the 1024-control case
  uses 1.25× (stated elsewhere at `:418`).

### P2-3 (minor code, focus) Activating a focus item that changes the focus list can move the ring

Now that Undo/Redo are omitted when their stacks are empty (`shell.rs:590-595`),
`kb_focus_activate` (`:1309-1326`) leaves `kb_focus = Some(i)`, and `refresh` only clamps by list
length (`:1257-1261`). Enter on the last enabled Undo removes that item and leaves index `i`
pointing at the next control (Theme switch when both stacks empty). Same class as review-004
P2-5's confirm/cancel jump (those were fixed at `:992`, `:1024`, `:1036`). Fix: clear `kb_focus`
after activation (or key focus by id). Minor a11y polish.

### P2-4 (minor code, diagnostics) Boot double-failure drops the `NEW` error row

In `boot` (`shell.rs:795-805`), if startup OPEN failed and `new_blank` also fails, the `else`
branch sets `self.inbox = startup_errors`, discarding the `NEW` error `new_blank` just reported;
only the generic `startup` row remains (`:814-818`). State is still safe (`dirty=true`, SAVE
guarded, tests pass); the specific cause is lost.

## Residual risks

Same as review-004: x86-64 desktop only; no real Narrator/UIA, IME, native dialogs, or real-window
run here; smoke mode bypasses the quit guard; `MoveFileExW` does not preserve explicit destination
ACLs/attributes and hard crashes can leave `.tmp-<pid>-<n>` siblings; POSIX path lacks dir fsync
and was not run; pending viewport freeze is code-inspected only (no automated mouse/wheel test
while pending); `save_to` now runs `export-json` + `report` via the core on every save (two extra
subprocesses, latency not benchmarked); core-unavailable boot path is tested only at the
empty-working-bytes guard level, not with a broken core binary; adaptive spline flattening on
pathological curves remains a heuristic; typography density remains below DESIGN.
