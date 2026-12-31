# Principal decisions — round 1 (from `docs/research/autocad/00-master-checklist.md` §4)

Status: recorded 2026-12-31 from the principal's answers.

| # | Question (plain) | Decision | Status |
|---:|---|---|---|
| 1 | DWG path: fund licensed ODA/RealDWG sidecar or stay DXF-first open-source? | **Stay open-source; no licensed DWG sidecar now.** DXF is the exchange format; DWG read/write deferred until an open-source, licence-compatible path exists (do not link GPL into a permissive build). | Decided |
| 2 | First usable version scope: full 14-area eclipse v0.1 slice, or smaller core first? | **Small core first** (draw lines/polylines/arcs/circles/text; select/move/copy/rotate/erase; undo/redo; layers; open/save; command line; plot), then dimensions, hatches, blocks, xrefs and layouts in the next version. | Decided |
| 3 | Xrefs and underlays: skip or support in v1? | **Support in v1**: attach/reload xrefs; attach/trace/clip image and PDF underlays. | Decided |
| 4 | Sheets/layouts in the plan file or separate files? How do schema additions version? | **Sheets live inside the same `.scarpa` plan file.** Additive fields bump the plan schema version (next number, e.g. 9) with migration; debug JSON name is not the file schema. | Decided |
| 5 | Drafting aids priority: Dynamic Input, Polar tracking, Object Snap Tracking, selection cycling in first release? | **All four in the first version**: dynamic input, straight-line lock and snapping, plus polar tracking, object-snap tracking and selection cycling. | Decided |
| 6 | Which AutoCAD shorthand aliases to copy; does `PL` stay PLINE? | **Copy AutoCAD names/meanings** (`L`, `A`, `C`, `REC`, `PL`, `M`, `CO`, `RO`, `TR`, `EX`, `O`, `F`, `E`, `U`, `LA`, `PR`, `Z`, `P`, `PLOT`/Ctrl+P); `PL` = polyline; `P` = pan only. | Decided |
| 7 | Conics / unevenly scaled blocks; imported DXF dimensions? | **Imported DXF dimensions enter as `PROPOSED`** and are recomputed after confirmation. Non-uniform block scaling turning arcs/circles into ellipses is refused typed for now (honest no-fake); elliptical arcs later. | Decided |
| 8 | Fonts: which bundled TrueType set, who owns SHX→TTF substitution and licence? | **Open-source/free font set chosen by research, not first pick.** Research → `docs/research/fonts.md`; manager owns substitution table and licence register. | In progress |
| 9 | Model space at scale: separate true drawing size from sheet scale in first release, or stay 1:1 on sheet until layouts/viewports? | **True size plus sheets now**: first version must separate true-size model space from scaled sheets/viewports (with layouts and viewports). Plan schema/architecture must carry the dual coordinate record. | Decided |
| 10 | Unsupported content (dynamic blocks, plot styles, annotative, fields, proxies): open with honest `not claimed`/skipped report, or refuse file? | **Open the file and show what we can; log every error/skip/approximation in an Error Inbox the user can view** (not a transient toast, not a silent drop). Fixed status words (`FACTS`, `DERIVED`, `ESTIMATES`, `PROPOSED`, `not claimed`, `skipped`) owned by the product team. | Decided |

## Plain-language explanations sent to the principal

- **Q2:** the research listed everything needed to match AutoCAD for small building plans. The
  question is whether to build the whole list before showing anyone, or ship a smaller first
  version (draw lines/arcs/circles/text; select/move/copy/erase; undo; layers; open/save; command
  line; print a sheet) and add dimensions, hatches, blocks and multi-sheet layouts in the second
  version. Recommended: smaller core first.
- **Q5:** dynamic input = boxes next to the cursor to type length/angle while drawing; polar
  tracking = dashed guides at set angles; object snap tracking = dotted alignment guides from
  points on existing objects; selection cycling = list to pick among overlapping objects at a
  click. Recommended: dynamic input/ortho/basic osnaps first, other three next.
- **Q6:** AutoCAD short command names; recommended copying AutoCAD meanings exactly, `PL` =
  polyline, `PLOT`/Ctrl+P for plot, `P` = pan only.
- **Q9:** AutoCAD draws a 12 m wall at true size in model space and shows it through a 1:100
  window on a sheet; our prototype keeps everything at sheet millimetres (1:1). Recommended: stay
  1:1 until layouts/viewports.
- **Q10:** when a file uses features not fully built, open it, show what we can, list the rest as
  `not claimed`/`skipped`; never silently drop or pretend exact. Product team owns the shared
  status words (`FACTS`, `DERIVED`, `ESTIMATES`, `PROPOSED`, `not claimed`, `skipped`).
