# 00 — Master checklist: what Scarpa must support to eclipse AutoCAD for 2D building plans

Synthesis of `01`–`05` in this folder against `docs/paper-loop/README.md`, `v0-contract.md` and
`agent-command-parity.md`. Facts trace to those files (§6); **(judgement)** marks product calls.

## 1. Executive summary

**What must be true.** All eight hold, and not before (05 §7.4): (1) **round trip is invisible** — a real
office DWG opens, edits, saves audit-clean (DXF today, DWG via licensed sidecar); (2) **the sheet is
right** — declared scale, lineweights, linetypes, fonts, title block, layers, to PDF/SVG; (3) **entities are
real** — lines, bulged polylines, arcs, circles, text, blocks, dimensions, hatches, sheets; (4) **the paper
loop works on real paper** — honest calibration, residual, visible PROPOSED; (5) **accepting beats
redrawing**; (6) **recovery is boring** — crash leaves confirmed work intact, output byte-identical;
(7) **fast enough to live in the loop**; (8) **it does not lie** —
register line everywhere, PROPOSED never issued, `not claimed` where uncomputed. It must also **read like
AutoCAD to an architect who already drafts in it** — same regions, command line, tabs, toggles, plot
vocabulary (04 §19). We do not compete on price (05 B4); we win as the bridge and owner of the agent's
automation layer (05 AR6).

**The 10 things that matter most** (order is judgement):

1. **One command registry in AutoCAD's vocabulary** — `Command:`, `[Options]`, `<defaults>`, Enter/Space,
   PGP aliases, `-` twins — shared by UI, CLI, scripts, agent (04 §16.3; 05 AR1).
2. **Exact kernel, honest scale** — µm integers, i128 predicates, declared units, no silent `1:100` or
   `INSUNITS=0` (05 K23–K25, UR1–UR4).
3. **Open interchange** — DXF read/write, R12 export, DWG 2018 via licensed sidecar later (05 K1–K3, §8).
4. **Real plan entities** — bulged LWPOLYLINE, ARC/CIRCLE/TEXT, then blocks + attributes, associative
   dimensions and hatches (01 §9; 03 §11; 05 K26–K29).
5. **Layers and properties surfaces** — dense layer table with inline toggles, Layer 0 / ByLayer /
   ByBlock, Properties showing source and value, MATCHPROP (03 PRI-01–04, PRI-18).
6. **Selection, grips and the 20-command modify set**, typed refusals, never silent deletes (02 §6).
7. **PLOT to PDF/SVG at declared scale** with AutoCAD's plot vocabulary, lineweights, register block and
   the PROPOSED gate in Blood (04 §12; 05 K4–K5).
8. **PROPOSED/confirmed state, register line, named-edit journal, deterministic diff** (05 K8, K40–K41).
9. **Crash-safe persistence** — atomic save, prior generation, autosave, recovery, no backup-for-speed knob
   (05 K7, K54, PR6).
10. **Performance** — open/sense/render/diff inside loop time, 60 fps pan/zoom, spatial index (05 PR1–PR8).

**What we deliberately do not copy, and why.**

|Not copied|Why|Instead|
|---|---|---|
|3D solids, point clouds, rendering, ViewCube/NavBar, dynamic UCS, 3D snaps|2D only; BIM/3D viewer withdrawn (README; 05 B35, K62)|Refuse/flag; static X/Y triad|
|Verticals (Architecture/Mechanical/Civil), AEC/proxy objects, Revit-style BIM|Flattened output only (05 B36–B37, F15–F16)|Consume flattened; proxies `not claimed`|
|AutoLISP/VLIDE/VLX/DCL, VBA/ActiveX, .NET, ObjectARX, JS, App Store, trusted paths|Code-execution surface; platform play unneeded (05 AR3, AR6, K42, K51)|Command names, `.scr`, typed API; sandboxed LISP P2 at most|
|CUIx, registry state|Hand-built, machine-bound, non-reproducible (05 VR1, V30–V32)|Settings are versioned plan objects; aliases are data|
|Dynamic-block authoring|Opaque parametrics outside the exact kernel (03 PRI-31)|Read evaluated geometry; flag `dynamic: not interpreted`|
|Live xrefs, refedit, session overrides; underlays/raster as AutoCAD objects|One authoritative document; paper-in is the sensor's job (03 PRI-35–36)|Flatten on import with `xref\|layer` provenance (§4 open)|
|CTB/STB plotted truth, "two-look" screen vs plot vs LWT, hidden sysvars|Appearance must be a derived, printed rule (03 anti-affordances)|Plot object/layer lineweight; flag dependency `not claimed`|
|Annotative auto-scaling that hides objects silently|Explanation must be visible (05 U15–U16)|Stored, unused in v1; paper-space 1:1 annotation|
|Fit to Paper on issued sheets, clock stamps, PROPOSED as a layer colour|Determinism and honesty (v0 contract; 04 §17)|Explicit n:n scale; register block; state on entity|
|Modal dialogs for routine edits, DesignCenter, MLINE walls, DATALINK, fields as facts, REGION booleans|Superseded by palettes, block palette, plain lines, derived schedules (03 §12)|Modeless palettes; schedules from model|
|Sheet sets `.dst`, DWF/DGN export, georeferencing, checkout/merge, cloud accounts and collaboration services, price competition|Later or never for a local-first single-plan core (05 CR1–CR5, K52, UR5)|Own XML index later; review bundle; local journal|

**How the loop exceeds AutoCAD** (05 B9–B20): paper becomes computable geometry with residuals and
calibration provenance (vs ML Markup Import guesses, Trace paint, PDFIMPORT approximation); every edit is a
named, replayable, consequence-computed journal entry (vs an undo stack); every output carries a register
line and a hashable entity-level diff (AutoCAD has no such vocabulary; DWGCOMPARE is a colour overlay);
checks run over confirmed geometry (vs CHECKSTANDARDS and AUDIT); exact integers and declared scale replace
doubles and `INSUNITS` traps; associative dimensions and hatches are matched and exceeded by recomputing
every dependent; interface, checks and diff are generated from a typed plan, not CUIx/PGP/LISP. **AutoCAD
still wins on** 40 years of edge cases, plotter fidelity, dynamic blocks, annotation-scale subtleties, the
LISP/.NET/ARX corpus, and incumbency (05 closing).

## 2. Master capability matrix

**Priority normalisation (judgement).** Notes grade against different baselines (01 v0-core; 02 first
modify release; 03 P0 = "must work in v1"; 04 P0 = "copy in the v0 UI"; 05 K-P0 = "cannot replace an LT
seat"). One tier per row: **P0** = required for **eclipse v0.1** (credible first release on a real small
plan); **P1** = required for **eclipse v1** (real-office round trip and sheet craft — 03/05's P0-for-v1
plus P1s); **P2** = later/selective; **SKIP** = not built, read/flag/refuse. Conflicts sit in Notes and §4.
Commands are `namespace.name` per `agent-command-parity.md`; the AutoCAD name is the alias. Blank Notes =
no extra rule.

### 2.1 Objects and drafting (01 §4–5, §7.1, §9)

|Capability (AutoCAD command)|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|LINE (`L`)|Independent segments; `C` close, `U` undo, Enter continues|P0|`drawing.line.create`|One entity per segment|
|PLINE (`PL`)|One LWPOLYLINE with arc segments; Arc/Width/Close|P0|`drawing.polyline.create`|Bulge per vertex is first extension|
|RECTANG (`REC`)|Closed rectangular LWPOLYLINE|P0|`drawing.rect.create`|Emits a polyline|
|ARC (`A`)|11 methods; CCW; Ctrl = CW; Enter = tangent|P0|`drawing.arc.create`|P0: 3-point, S-C-E, S-E-R, C-S-E, Continue|
|CIRCLE (`C`)|Centre-radius default; Diameter/2P/3P/TTR|P0|`drawing.circle.create`|Diameter/2P/3P P1; TTR P2|
|TEXT (`DT`)|One entity per line; Justify/Style|P0|`drawing.text.create`|Height, rotation|
|STYLE (`ST`)|Font, fixed height, width, oblique|P0|`drawing.textstyle.set`|Missing font → declared substitute|
|MTEXT (`T`/`MT`)|Paragraphs, wrap width, attachment|P1|`drawing.mtext.create`|01 P1, 03 P0-for-v1; codes flagged|
|XLINE (`XL`) / RAY|Infinite / semi-infinite construction lines|P1|`drawing.xline.create`|RAY P2|
|POINT (`PO`)|Point object; `NOD` snap|P1|`drawing.point.create`|Control-point carrier|
|REVCLOUD|Closed arc polyline; revision level|P1|`drawing.revcloud.create`|Markup, not geometry|
|HATCH (`H`/`BH`)|Internal pick or objects; solid/pattern|P1|`drawing.hatch.create`|Solid first; boundary provenance; stale flagged|
|BOUNDARY (`BO`)|Closed polyline from enclosed area|P1|`drawing.boundary.create`|Derived → PROPOSED|
|POLYGON (`POL`) / DONUT|Closed LWPOLYLINE by sides; wide arc pair|P2|`drawing.polygon.create`|Donut = data once bulge exists|
|MEASURE / DIVIDE|Points/blocks at interval or N divisions|P2|`drawing.measure.create`, `drawing.divide.create`|PROPOSED placements|
|ELLIPSE / SPLINE|Parametric conic; fit/CV B-spline|P2|`drawing.ellipse.create`, `drawing.spline.create`|Keep or refuse; declared flatten tolerance|
|MLINE, REGION, WIPEOUT, SOLID|Parallel lines; areas; mask; filled quad|P2|`drawing.region.create`|MLINE read/explode only|
|TABLE (`TB`)|Rows, columns, cells; table style|P2|`drawing.table.create`|01 P2, 03 P1; schedules from model P1|
|GROUP (`G`) / FIELD|Saved selection sets; live text tokens|P2|`drawing.group.create`|Preserve groups on read P1; fields never confirmed|
|MLEADER / MLEADERSTYLE|Arrow, leader, landing, MTEXT/block|P1|`drawing.mleader.create`|01 P2, 03 P1; legacy LEADER read only|
|3DPOLY, HELIX, GRADIENT, TOLERANCE|3D, decorative, GD&T|SKIP|—|GRADIENT degrades to solid, registered|
|Proxy / AEC / custom objects|Opaque `ACAD_PROXY_ENTITY`|SKIP|—|Raw kept as `not claimed`|

### 2.2 Coordinate entry, snaps, drafting aids (01 §2–3; 04 §6, §8, §16.2)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|Cartesian `X,Y` / `@dX,dY`|Absolute from origin; relative from last point|P0|prompt grammar|µm; WCS = paper frame|
|Relative polar `@dist<angle`|Distance and angle from previous point|P0|prompt grammar|mdeg internally|
|Direct distance entry|Cursor gives direction, typed number gives distance|P0|prompt grammar|CLI needs `@dist<angle`|
|Dynamic input (F12)|Prompt + length/angle fields at cursor; Tab locks|P0|`view.dyn.set`|01 P1, 04 P0; kernel numbers only|
|Absolute polar / WCS `*` / `#`|`dist<angle`; `*` WCS; `#` absolute|P2|prompt grammar|`#` override P1|
|UNITS|Linear/angular display formats|P2|`drawing.units.set`|Display only|
|UCS|Movable origin/axes; named|P2|— (metadata)|No command depends on it|
|DIST (`DI`)|Distance/angle between two picks|P1|`drawing.distance.measure`|DERIVED|
|Coordinate readout|Status bar, paper mm, 3 decimals|P0|`view.coords_readout.set`||
|ORTHO (F8)|H/V lock; Shift overrides|P0|`view.ortho.set`||
|POLAR (F10)|Alignment paths at angle increments|P1|`view.polar.set`|01 P1, 04 P0|
|Running OSNAP (F3)|Bitmask modes at every point prompt|P0|`view.osnap.set`|END 1, MID 2, CEN 4, INT 32, INS 64, PER 128; `NON` override|
|AutoSnap + override|Marker + name; one-pick typed or Shift+right-click|P1|`view.osnap.set`||
|OTRACK (F11)|Paths from acquired snap points|P1|`view.otrack.set`|01 P2, 04 P0|
|Snap modes `NOD QUA EXT NEA`|Node, quadrant, extension, nearest|P1|`view.osnap.set`||
|Snap modes `GCE TAN APP PAR`|Centre, tangent, apparent, parallel|P2|`view.osnap.set`||
|GRID (F7) / SNAP (F9)|Display grid; crosshair grid snap|P2|`view.grid.set`, `view.snap.set`|01 P2, 04 P1; grid never implies scale|
|LWT|Screen lineweights; plot true weight|P1|`view.lwt.set`|Default off|
|DSETTINGS (`DS`)|One dialog for all aids|P1|`view.drafting_settings.set`|Right-click toggle opens it|

### 2.3 Modify, selection, grips (02 §1–7; 04 §11)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|Pick + pickbox|Square aperture; `PICKBOX=3`; hover highlight|P0|`selection.pick`||
|Window (L→R)|Blue translucent; enclosed only|P0|`selection.window`|Crossing dashed; direction hard-coded|
|Crossing (R→L)|Green translucent; touched too|P0|`selection.crossing`||
|`W`/`C`/`BOX`, Fence|Typed window, crossing, box; open fence|P0|`selection.window`, `selection.crossing`, `selection.fence`|Fence P1|
|Lasso, click-move-click|Mode-cycling lasso; two-click rectangle|P1|`selection.lasso`|02 P1, 04 P2|
|All / Ctrl+A|Current space minus frozen and locked|P0|`selection.all`|Off-but-unlocked still selectable|
|Add / Remove / Shift|Shift-click or drag removes|P0|`selection.add`, `selection.remove`||
|Enter / Space / right-click|Finish selection; Esc cancels, again clears|P0|`selection.set`||
|Noun-verb, `PICKFIRST`, `PICKADD`, `PICKAUTO`|Preselect; additive picks; implied window/lasso|P0|`prefs.set`|One pipeline for both orders|
|WPolygon, CPolygon, Last, Previous, Single, Multiple|Misc selection options|P1|`selection.wpolygon`, `selection.previous`, `selection.last`|WPolygon/CPolygon, Last P2; Previous invalidated on deleting commit|
|SELECT, QSELECT, SELECTSIMILAR|Build set; type+property filter; same-layer/type|P1|`selection.select`, `selection.filter`, `selection.similar`|02 P0 for QSELECT/SELECTSIMILAR; 03 P1|
|By layer, SELECTCOUNT, FILTER|Layer filter; count; saved filters|P1|`selection.by_layer`, `selection.count`|SELECTCOUNT, FILTER P2; count DERIVED|
|Selection preview + cycling|Hover highlight; overlap badge + list; Shift+Space|P1|`selection.cycle`|01 SKIP, 02 P1, 04 P0; list shows id/state|
|Grips displayed|Squares; `GRIPS=2` polyline midpoints; none on locked layers|P0|`view.grips.set`|Colours 150/12, size 5 DIP|
|Grip modes|Stretch→Move→Rotate→Scale→Mirror; `C` copy; `B` base|P0|`drawing.grip.edit`|Mirror, Shift multi-grip, hover menu P1|
|MOVE (`M`)|Base → second point; Enter = displacement|P0|`drawing.move`|Record resolved vector|
|COPY (`CO`/`CP`)|Multiple copies; Array option|P0|`drawing.copy`||
|ROTATE (`RO`) / SCALE (`SC`)|Angle/Copy/Reference; factor/Copy/Reference|P0|`drawing.rotate`, `drawing.scale`||
|MIRROR (`MI`)|Two-point line; erase source N|P0|`drawing.mirror`|Text not reversed unless `MIRRTEXT`|
|STRETCH (`S`)|Crossing only; inside vertices move|P0|`drawing.stretch`|Vertex-bearing only|
|ERASE (`E`, Del)|Removes set; `OOPS` restores last erase|P0|`drawing.erase`||
|EXPLODE (`X`)|One level|P0|`drawing.explode`|Attributed block loses values → confirm/refuse|
|OFFSET (`O`)|Distance/Through, Erase, Layer, Multiple|P0|`drawing.offset`|May return multiple/trimmed or refuse|
|TRIM (`TR`) / EXTEND (`EX`)|Quick mode; Shift swaps; pick decides side|P0|`drawing.trim`, `drawing.extend`|Never silently delete; refuse zero-length|
|FILLET (`F`)|Radius 0 and >0, Trim, Multiple, Polyline|P0|`drawing.fillet`|Radius persists; layer rule; parallel → d/2|
|JOIN (`J`) / BREAK (`BR`)|Joins with gaps; gap, `@` split, circle → arc CCW|P0|`drawing.join`, `drawing.break`|Report "n joined, m ignored"|
|ARRAY (`AR`)|Rectangular, polar; associative default|P0|`drawing.array.create`|Path arrays P2|
|MATCHPROP (`MA`)|Source then destinations; Settings|P0|`drawing.matchprop`|02 P0, 03 P1; properties only|
|PROPERTIES (Ctrl+1)|Current / all / common only|P0|`drawing.properties.set`|Source + resolved value|
|TEXTEDIT, UNDO/U/REDO|In-place edit; Ctrl+Z/Y|P0|`drawing.text.edit`, `history.undo`, `history.redo`|Journal is the unit|
|CHAMFER, LENGTHEN, BREAKATPOINT|Bevel; delta/percent/total; split|P1|`drawing.chamfer`, `drawing.lengthen`, `drawing.break_at_point`|Refuse closed objects|
|ALIGN, OVERKILL, OOPS|Move+rotate(+scale); cleanup; restore last erase|P1|`drawing.align`, `drawing.overkill`, `history.oops`|OVERKILL previewable|
|PEDIT, ARRAYEDIT, MREDO, HATCHEDIT|Polyline edits; arrays; multi-redo; hatch properties|P1|`drawing.polyline.edit`, `drawing.array.edit`, `drawing.hatch.edit`|Full vertex editing P2; HATCHEDIT 02 P0|
|SCALETEXT, JUSTIFYTEXT, DIMEDIT, DIMTEDIT|Text and dimension edits|P1|`drawing.text.scale`, `drawing.dim.edit`||
|BLEND, SPLINEDIT, CHANGE, MLEADEREDIT, DDEDIT|Remaining edits|P2|`drawing.blend`, `drawing.spline.edit`, `drawing.change`, `drawing.mleader.edit`||
|ARRAYCLASSIC, FLATTEN, XPLODE, MINSERT, 3D options|Legacy/3D|SKIP|—|Z-normalisation is import's job|

### 2.4 Layers and properties (03 §1–3, §10; 01 §5–6)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|Layer record|Name, colour, linetype, lineweight, plot, on/off, frozen, locked, transparency|P0|`drawing.layer.create`, `drawing.layer.set`|v1 adds `plot`, `frozen`|
|Layer 0 + Defpoints|`0` always exists; Defpoints never plots|P0|`drawing.layer.set` (refuses)|DXF 256 ByLayer, 0 ByBlock, negative = off|
|ByLayer / ByBlock / explicit|Explicit → block reference → layer|P0|`drawing.properties.set`|Overrides preserved, shown as overrides|
|Layer panel|Dense table, inline toggles, filter, current marker|P0|`view.palette.show` (`layers`)|No modals; most-used surface|
|Current layer + defaults|Off turns on; frozen not current; new = colour 7, CONTINUOUS, DEFAULT|P0|`drawing.layer.set_current`, `drawing.layer.create`|Locked current refuses new geometry|
|Rename / delete guards|Refuse 0, Defpoints, current, used, xref; name reason|P0|`drawing.layer.rename`, `drawing.layer.delete`|Offer merge|
|On/off, freeze, lock, plot|Off hidden, unplotted; frozen not regenerated; lock blocks edits|P0|`drawing.layer.set`|Freeze P1; no command bypasses a lock|
|Layer states|Named snapshot + restore checklist|P1|`drawing.layer.state.save`, `drawing.layer.state.restore`||
|Filters + bulk tools|LAYISO, LAYOFF, LAYFRZ, LAYLCK, LAYON, LAYTHW|P1|`drawing.layer.isolate`|30–150 layers is normal|
|Cleanup, LAYMCH, SETBYLAYER|LAYMRG, LAYCUR, COPYTOLAYER; layer match; reset ByLayer|P1|`drawing.layer.merge`, `drawing.layer.match`, `drawing.set_by_layer`||
|LAYTRANS, CAD standards|Import layer map; DWS named-object checks|P1|`drawing.layer.translate`, `drawing.standards.check`|CAD standards P2; agent proposes map, architect confirms|
|Linetypes + scaling|CONTINUOUS, DASHED, HIDDEN, CENTER, DOT, DASHDOT; LTSCALE × object|P0|`drawing.linetype.set`, `drawing.ltype_scale.set`|Scaling P1; paper mm; complex patterns flagged continuous|
|Lineweights + plot style|Standard mm list, DEFAULT 0.25, 0 = hairline; CTB/STB|P0|`drawing.properties.set`|CTB/STB P2, flagged `not claimed`; plot exact|
|Current properties + Quick Select|New-object defaults; QSELECT button|P0|`drawing.properties.set`, `selection.filter`|Quick Select P1|

### 2.5 Blocks, attributes, xrefs, underlays (03 §4–6, §11; 01 §4.7; 05 K27)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|BLOCK (`B`)|Name, base point, objects, unit, description|P1|`drawing.block.define`|01 P1, 03 P0-for-v1|
|INSERT (`I`)|Point, scale, rotation; attribute prompts|P1|`drawing.block.insert`|Base point on cursor; preview|
|Nested blocks + `INSUNITS`|Nested references; unit-ratio scaling|P1|`drawing.block.insert`|Print ratio or refuse|
|Non-uniform / mirrored refs|Arcs/circles become conics|P1|`drawing.block.insert`|Ellipse arcs or typed refusal (open Q)|
|BEDIT + redefinition|Edit definition; all references update|P1|`drawing.block.edit`|Banner "N references will update"|
|WBLOCK, palette|Block file export/import; thumbnails|P1|`drawing.block.export`, `view.palette.show`||
|Dynamic blocks|Read evaluated geometry; authoring is SKIP|P1|— (read)|Authoring SKIP; flag `dynamic: not interpreted`|
|ATTDEF / ATTRIB|Tag, prompt, default, modes; per-reference values|P1|`drawing.attdef.create`, `drawing.attrib.set`|Model P1, authoring P2|
|Attribute editor, BATTMAN, ATTSYNC, ATTDISP|Per-reference form; definition sync; visibility|P1|`drawing.attrib.edit`, `drawing.block.sync`, `drawing.attrib.show`|Report references changed; values kept|
|Attribute extraction|Schedules by block + attribute|P1|`drawing.schedule.create`|DERIVED|
|Groups|Named/unnamed sets, selectable flag|P1|`drawing.group.create`|Authoring P2; preserve on read|
|Xrefs: flatten on import|`xref\|layer` names, clip applied, unresolved flagged|P1|`sensor.dxf.import`|03 SKIP live; 05 K15 P1 — open|
|Xrefs: attach/reload/bind|Live references; XCLIP; REFEDIT, VISRETAIN|P1|`drawing.xref.attach`, `drawing.xref.reload`, `drawing.xref.bind`|Open question — conflicts 03 PRI-35; refedit SKIP|
|Underlays + raster; DesignCenter|PDF/DWF/DGN attach, clip, snap; cross-drawing browsing|SKIP|—|03 SKIP vs 05 K19 P1 — open|

### 2.6 Annotation, dimensions, hatch, text (01 §4.5–4.7; 03 §7, §11)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|TEXT + style|Per-line TEXT; style font/height/width/oblique|P0|`drawing.text.create`, `drawing.textstyle.set`|Bundled TTF; SHX → declared substitute|
|MTEXT|Paragraphs, wrap width, attachment|P1|`drawing.mtext.create`|Raw codes flagged; columns/masks P2|
|DIMLINEAR / DIMALIGNED|Origins or select object; text/angle options|P1|`drawing.dim.linear_create`, `drawing.dim.aligned_create`|05 K28 also lists radial/diameter/angular P0|
|Dimension honesty|Overrides, `<>`, DIMLFAC, rounding|P1|`drawing.dim.create`|Measured vs displayed separate; mismatch flagged|
|Associative dims, annotation monitor|Follow geometry; badge when anchor gone|P1|`drawing.dim.reassociate`, `drawing.annotation.audit`|DERIVED; mark when disassociated|
|DIMSTYLE + overrides|Named style; per-dimension overrides|P1|`drawing.dimstyle.set`, `drawing.dim.edit`|Overrides visibly marked|
|Other dimension types, batch tools|Angular, arc, radius, diameter, ordinate; baseline, continue, QDIM|P2|`drawing.dim.angle_create`, `drawing.dim.radius_create`, `drawing.dim.baseline_create`|01 P2; 05 K28 P0|
|Annotative objects / scales|Paper height + scale list|P2|— (store, unused)|Arrives with viewports|
|MLEADER / MLEADERSTYLE|Arrow, leader, landing, MTEXT/block|P1|`drawing.mleader.create`|01 P2, 03 P1|
|Tables / TABLESTYLE|Rows/columns/cells, merges|P2|`drawing.table.create`, `drawing.tablestyle.set`|Schedules from model P1|
|DATALINK|Live Excel cells|SKIP|—|Flag link, do not evaluate|
|Revision clouds|Arc polyline, revision level, markup layer|P1|`drawing.revcloud.create`|Never building geometry|
|Revision tags, centre marks, MLINE styles, fields|Attributed block; associative marks; styles; live text|P2|`drawing.block.insert`, `drawing.centermark.create`|Fields never confirmed|
|SPELL|Text check|P2|`drawing.text.spellcheck`||

### 2.7 Layouts, sheets, plot, PDF (03 §8; 04 §5, §12–13; 05 K4, K16–17, K30)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|Model/paper space + tabs|Model, Layout tabs, `+`, Model/Paper button|P1|`view.space.set`, `view.layout.set`|v0 is 1:1 paper; 04 P0 for the UI shell|
|LAYOUT, MVIEW, viewport scale/lock|New/rename/copy/delete; scaled views; Display Locked|P1|`view.layout.create`, `view.viewport.create`, `view.viewport.set`|Declared scale with provenance|
|Page setup, titleblock, templates|Per-layout setup, named setups; paper-space block + attributes; seeds|P1|`plot.page_setup.set`, `plot.titleblock.set`, `app.template.new_from`||
|Sheet sets (`.dst`), named views|Subsets, sheet views, sheet list, publish unit; saved view areas|P2|`plot.sheet_set.create`, `view.named.save`|03 P2 vs 05 K16 P1|
|PLOT dialog core + `-PLOT`|PDF device, paper, area Layout/Extents/Window, offset + centre, n:n, orientation, lineweights, Preview, Apply, Plot to File|P0|`plot.run`, `plot.preview`|No Fit to Paper on issued sheets; never clip silently|
|Deterministic SVG|(No AutoCAD equivalent)|P0|`plot.export_svg`|Byte-identical; PROPOSED ghost|
|PDF at scale|Layers, lineweights, title block|P0|`plot.to_pdf`|Register block; font substitution|
|Plot style tables|CTB/STB plot-time overrides|P2|`plot.style_table.set`|Flag dependency|
|Plot stamp → register block|Deterministic source block|P1|`plot.register_block.set`|No clock|
|EXPORTPDF / PUBLISH|Multi-sheet; selected layouts; DSD|P1|`plot.publish`||
|PROPOSED gate|(No AutoCAD equivalent)|P0|`plot.run` (gate)|Blood's gate, not a layer colour|

### 2.8 UI, workspace, command line, shortcuts (04 §1–11, §14–17; 01 §8; 02 §7)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|Window anatomy|Title+name, ribbon, area, tabs, command line, status bar|P0|`view.workspace.set`|Spec §5|
|State chip|Drawing name + confirmed/proposed state|P0|`view.state.query`|Never colour alone|
|QAT|New/Open/Save/Plot, Undo/Redo history|P0|`view.qat.set`||
|Ribbon|Home/View/Output tabs, panels, contextual; minimise, galleries|P0|`view.ribbon.set`|Minimise/galleries, Annotate/Insert P1; no 3D tabs|
|Clean Screen (Ctrl+0)|Hides ribbon/palettes, keeps command line|P0|`view.clean_screen.set`||
|Palettes|Properties, Layers, Command Line, Proposals; dock/auto-hide/transparency|P0|`view.palette.show`|Tool/Blocks/Sheet Set/Quick Properties P1|
|Workspaces|Drafting & Annotation only; gear; Save Current As|P0|`prefs.workspace.set`|Panel state persisted|
|Command line anatomy|Docked bottom-left; history rows; Recent; Ctrl+9; F2|P0|`view.cmdline.toggle`|Always visible|
|Prompt grammar|`Specify/Enter`; `[Options]` capitals clickable; `<default>`|P0|registry prompts|Machine-readable protocol|
|Enter, Space, Esc, repeat|Both commit; Esc cancels, again clears; empty Enter repeats|P0|`app.cancel`, `app.repeat`|Spaces insert text when editing text|
|Aliases|PGP-style data table; full names; case-insensitive|P0|`app.alias.set`|Never shadow standard aliases (§4)|
|Autocomplete, history|Suggestion list, layers/blocks, usage-ranked; Up/Down|P0|`app.cmdline.set`|Usage ranking P1; never auto-executes|
|`-` twins, `'` transparent, echo, errors|Prompt-only twins; `'ZOOM`/`'PAN`; unknown command + nearest alias|P0|same command (`--script`), `app.log.query`|Transparent commands P1; refusals partial-free; no uncomputed numbers|
|Right-click, wheel, pan, ZOOM|Enter at prompts, menu at idle; 60 % step, double-click Extents|P0|`prefs.set`, `view.zoom.set`, `view.pan.set`||
|Rollover tooltips|Object properties under cursor|P1|`view.tooltip.set`|Layer, state, provenance, residual|
|Proposals palette + Register chip|Proposed list; `FACTS · DERIVED · ESTIMATES · PROPOSED · not claimed`|P0|`agent.proposals.list`, `agent.register.query`|Same string everywhere|
|PROPOSED ghost + contextual tab|Dashed `#7C3AED` + marker; Proposed tab|P0|`view.ghost.set`|Contextual tab P1; Blood's gate is authority|
|Agent commands + assistant|`PROPOSE/ACCEPT/REJECT/REGISTER`; InfoCenter assistant|P0|`agent.propose`, `drawing.accept`, `drawing.reject`, `agent.explain`|Assistant palette P1; no chat-only side door|
|Keys|F2, F3, F7–F12; Ctrl+0/1/9, Z/Y, S/O/N/P, W, A, U; Shift; Lock UI|P0|`view.*.set`, `app.shortcut.set`, `view.override.set`|Shift override, Lock UI P1; F4–F6 SKIP|
|Start tab, file tabs, search, legacy bars|Search, recent, file tabs, classic menus|P1|`app.recent.list`|Legacy bars P2; ViewCube/NavBar SKIP|

### 2.9 Files and interop (05 §1–2, §8; 03 §9; 02 §5)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|DXF reader, v0 kinds|LINE, LWPOLYLINE, ARC, CIRCLE, TEXT, layers, units|P0|`sensor.dxf.import`|v0 exists; byte-identical|
|DXF writer|AC1032, byte-stable, header vars, extents|P0|`plot.export_dxf`|v0.1 = entity set it reads|
|DXF full read/write + R12 export|MTEXT, INSERT/ATTRIB, DIMENSION, HATCH, STYLE, LTYPE, layouts; R12 flattened|P1|`sensor.dxf.import`, `plot.export_dxf_r12`|05 K3 P0; R12 lossy — say so|
|DWG read/write (2018), proxies|Read AC1015–AC1032, write AC1032; reject newer; unknown classes kept|P1|`sensor.dwg.import`, `plot.export_dwg`|Licensed sidecar; 05 B21 P0; proxies `not claimed`|
|OPEN, QNEW, QSAVE, SAVEAS|Named save silent; Save As switches; SAVE writes copy|P0|`app.open`, `app.new`, `app.save`, `app.save_as`||
|`.bak`, autosave, recovery|Previous generation; interval; recovery lists every open plan|P0|`app.autosave.set`, `app.recover`|Atomic temp→fsync→rename|
|Diff|DWGCOMPARE overlay; Activity Insights|P0|`drawing.diff`|Deterministic, entity-level, hashable|
|Audit, purge, overkill, manifest|Integrity + cleanup; what was mapped, approximated, dropped|P0|`drawing.audit`, `drawing.purge`, `drawing.import.manifest`|Integrity ≠ design checks; register line|
|Units in file|`INSUNITS=0` trap, `MEASUREMENT`|P1|`drawing.units.set`|Declare; refuse to guess|
|PDF/image input|PDFIMPORT; underlay snap, approximate|P0|`sensor.pdf.import`, `sensor.image.import`|Calibration provenance; `unclaimed` when undeclared|
|Templates, standards, eTransmit|Seeds; standards; packaging|P1|`app.template.new_from`, `plot.package.create`||
|Georeferencing; DGN, DWF, underlays, SVG|Marker + CRS; import/view formats; AutoCAD has no SVG|P2|`plot.export_svg`|SVG export is P0 (see 2.7); store marker only|

### 2.10 Automation, API, scripting (05 §3; 04 §14; parity doc)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|Command registry|Every command has a command-line form|P0|`app.commands.list`|One source for CLI, palette, agent schema|
|Registry parity|Everything nominally scriptable|P0|`app.commands.list`|No UI handler without a command|
|Envelope `scarpa.command/1`|(No equivalent)|P0|`agent.call`|actor, preview/commit, change record, typed error|
|Named-edit journal + replay|Undo stack; action macros|P0|`history.list`, `history.replay`||
|Action macros; `.scr` in/out|Record/replay; flat command files|P1|`history.macro.record`, `plot.script.import`, `plot.script.export`|05 K39 P0; typed refusals|
|AutoCAD-vocabulary aliases|LINE, PLINE, TRIM, DIM, HATCH…|P0|aliases into journal||
|No code from drawings; sandboxed LISP|LISP/ARX/VBA via trusted paths; AutoLISP corpus|P0|`app.policy.set` (refuse)|Sandboxed LISP P2, only if demanded; no runtime, no trusted paths|
|Extension contract; generated interface; plugins|ARX/.NET/ActiveX, App Store; CUIx|P1|`app.schema.export`, `view.workspace.generate`|Generated interface P2; plugin platform SKIP; stable ids, command schema, journal|
|Agent control + permissions|(Assistant is chat-first; no policy)|P0|`agent.propose`, `drawing.accept`, `drawing.reject`, `agent.explain`, `app.policy.set`|Human-only policy; agent cannot widen permissions|
|Sensors as commands; headless CLI|Camera relay, consent; scripted flows|P0|`sensor.relay.pair`, `sensor.camera.start`, `sensor.calibrate.set`, `scarpa-loop exec`|Agent tools call the CLI, never the UI|

### 2.11 Performance and reliability (05 §6, K53–K60)

|Capability|Bar (targets, not measurements)|Pri|Our command|Notes|
|---|---|---|---|---|
|Open|5k entities < 100 ms; 100k < 1 s|P0|`app.open`||
|DXF sense|10 MB < 2 s, byte-identical|P0|`sensor.dxf.import`||
|Pan/zoom|60 fps at 200k segments / 20k arcs|P0|`view.zoom.set`, `view.pan.set`|No GPU-lottery|
|Render|SVG 10k < 500 ms; PDF A1/300 dpi < 2 s|P0|`plot.export_svg`, `plot.to_pdf`||
|Diff|Two 50k plans < 250 ms|P0|`drawing.diff`||
|Save model|Journal append + compacted snapshots|P0|`app.save`|No full rewrite; no backup-for-speed trade|
|Threading, startup|Off UI thread; < 300 ms start|P0|—|No plugin scan|
|Memory|1M entities < 1 GB|P1|`app.stats`||
|Determinism, spatial index|Byte-identical outputs, no clock; always-on index|P0|`app.stats`, `selection.*`||
|REGEN / REDRAW; no hidden state|Deterministic repaint; geometry settings in the plan|P0|`view.regen`, `view.redraw`, `prefs.set`|REDRAW and plan-object settings P1|

### 2.12 Collaboration and web (05 §4)

|Capability|AutoCAD behaviour / UI convention to copy|Pri|Our command|Notes|
|---|---|---|---|---|
|Local-first core|Accounts and cloud for Web|P0|`app.policy.set` (`network off`)|No cloud calls in v0|
|Trace analogue + provenance log|Markups live outside the drawing; Activity Insights|P0|`agent.propose`, `history.list`|PROPOSED done honestly; actor on every edit|
|Phone relay|(Cloud sync)|P1|`sensor.relay.pair`, `sensor.capture`|Local WiFi, sheet frame|
|Review bundle; redline import|Shared Views; ML Markup Import/Assist|P1|`plot.export_bundle`, `sensor.redline.import`|Sensor → PROPOSED with residual|
|Checkout/merge, web apps, cloud docs|Cloud collaboration|SKIP|—||

## 3. The P0 "eclipse v0.1" slice, then P1, then P2

**(judgement)** P0 is the first release a partner architect can use on a real small plan (one A3 sheet, 1:1
paper space) without feeling it is a toy — and without us lying. P1 is the real-office v1.

|Slice|Must contain (minimal)|Commands|Done when|
|---|---|---|---|
|Model|`line`, `polyline` (closed flag), `arc`, `circle`, `text`, layers, state/provenance/residual, journal, register|—|`scarpa.plan/1` + additive v0.1 fields; byte-identical JSON|
|Draw|LINE, PLINE (line mode), RECTANG, ARC (5 methods), CIRCLE (centre-radius), TEXT, STYLE|`drawing.line.create` … `drawing.text.create`, `drawing.textstyle.set`|Reachable by alias, ribbon, prompt|
|Precision|`X,Y`, `@dX,dY`, `@dist<angle`, direct distance; ORTHO; OSNAP END/MID/CEN/INT/INS/PER + NON; dynamic input|prompt grammar; `view.ortho.set`, `view.osnap.set`, `view.dyn.set`|Exact µm; snapped-point provenance|
|Edit|02 §6.2's set: MOVE, COPY, ROTATE, SCALE, MIRROR, STRETCH, ERASE, EXPLODE, OFFSET, TRIM, EXTEND, FILLET, JOIN, BREAK, ARRAY, MATCHPROP, PROPERTIES, TEXTEDIT, UNDO/U/REDO (HATCHEDIT follows HATCH in P1)|`drawing.move` … `drawing.break`, `drawing.array.create`, `drawing.matchprop`, `drawing.text.edit`, `history.undo`, `history.redo`|Typed refusals; no silent TRIM delete|
|Select + grips|Pick, Window/Crossing, W/C/BOX, All, Add/Remove, Enter, Previous, Fence; grip cycle + Copy `C`|`selection.pick`, `selection.window`, `selection.crossing`, `selection.all`, `selection.add`, `selection.previous`, `view.grips.set`, `drawing.grip.edit`|Marquee colours per §5|
|Organise|Layer panel; guards; ByLayer/ByBlock/explicit; Properties; MATCHPROP|`drawing.layer.create`, `drawing.layer.set`, `drawing.layer.set_current`, `drawing.layer.rename`, `drawing.layer.delete`, `view.palette.show`|A 30-layer plan is comfortable|
|Annotate|TEXT only (MTEXT, dimensions are P1)|`drawing.text.create`|Labels read in SVG/PDF|
|UI|Anatomy (§5); ribbon Home/View/Output; QAT; Model/Layout1 tabs; command line; live toggles; Properties, Register, Proposals palettes; chip; ghost; Clean Screen|`view.workspace.set`, `view.ribbon.set`, `view.qat.set`, `view.palette.show`, `view.cmdline.toggle`, `view.ghost.set`|Every control maps to a command|
|Command line|Prompt, options, Enter/Space, Esc, repeat, aliases, autocomplete, history, F2, `-` twins, typed errors|`view.cmdline.set`, `app.alias.set`, `app.repeat`, `app.cancel`|Typing `L`, `TR`, `Z` feels native|
|Honest loop|State on every entity; propose/accept/reject; register line; manifest; diff; DXF and image sensing|`agent.propose`, `drawing.accept`, `drawing.reject`, `drawing.diff`, `drawing.import.manifest`, `sensor.dxf.import`, `sensor.image.import`|PROPOSED never issued|
|File I/O|Atomic save, prior generation, autosave, recovery; DXF in/out (v0 kinds); SVG; PDF 1:1 A3 with register block; audit/purge|`app.open`, `app.save`, `app.save_as`, `app.recover`, `plot.export_dxf`, `plot.export_svg`, `plot.to_pdf`, `plot.run`, `drawing.audit`|Small DXF round-trips audit-clean|
|Machinery|Registry JSON, envelope, pure functions, journal/replay, policies, `exec`, no embedded code, local-first|`app.commands.list`, `agent.call`, `history.list`, `history.replay`, `app.policy.set`|Preview leaves bytes identical; human vs agent differ only by actor|
|Speed|PR1–PR8 at v0.1 sizes; spatial index; off-thread work; < 300 ms start|`view.regen`, `app.stats`|Measured in `scarpa-eval`|

**P1 (eclipse v1, real office).** MTEXT; XLINE; POINT; REVCLOUD; HATCH solid→patterns + HATCHEDIT;
BOUNDARY; DIMLINEAR/DIMALIGNED + DIMSTYLE + associative dims + annotation monitor; MLEADER; extended styles;
blocks, INSERT, attributes, block editor/sync, schedules; groups (read); simple linetypes; freeze/thaw; layer
states, filters, bulk tools, LAYTRANS; SETBYLAYER; QSELECT, SELECTSIMILAR, lasso; grip Mirror, multi-grip,
grip menu; CHAMFER, LENGTHEN, BREAKATPOINT, ALIGN, OVERKILL, OOPS, PEDIT basics, ARRAYEDIT,
SCALETEXT/JUSTIFYTEXT, DIMEDIT/DIMTEDIT; full DXF reader/writer, R12 export, DWG sidecar, proxies; model
space, layouts, viewports, page setups, titleblocks, templates; plot style tables read/flag, register
block, PUBLISH/EXPORTPDF, sheet-set index, eTransmit; PDF input to sensor; `.scr` in/out; action macros;
extension contract; review bundle; phone relay; redline import; proposed-work recovery; settings as plan
objects; memory budget; P1 UI (file tabs, palettes, ribbon minimise, contextual Proposed tab, assistant
palette, rollover tooltips, selection cycling).

**P2 (later/selective).** Absolute polar, WCS `*`, UCS, grid/snap, GCE/TAN/APP/PAR snaps, OTRACK if not P1;
ELLIPSE, SPLINE, POLYGON, DONUT, RAY, MEASURE/DIVIDE, REGION, WIPEOUT, SOLID, TABLE, GROUP authoring, FIELD,
MLEADEREDIT, SPLINEDIT, BLEND, CHANGE, path arrays, full PEDIT vertices, QDIM and other dimension types,
annotative scales, centre marks, revision tags, complex linetypes, CTB/STB, plot transparency, background,
presets, named views, sheet-set authoring, georeferencing, sandboxed LISP, generated interface, spell check.

**SKIP:** the "not copied" table of §1.

## 4. Gaps and inconsistencies the five docs leave open

**Priority conflicts (normalised in §2; ratify or overrule):**

|Item|What the docs say|Here|
|---|---|---|
|Dynamic input (F12)|01 P1; 04 P0|P0|
|Polar (F10) / OTRACK (F11)|01 P1 / P2; 04 P0 both|P1 / P1|
|Selection cycling|01 SKIP; 02 P1; 04 P0|P1|
|Grid / Snap; F2 history|01 P2 both; 04 P1 / P0|P2; P0|
|QSELECT / SELECTSIMILAR; MATCHPROP|02 P0 (all); 03 P1 (QSELECT, MATCHPROP)|P1; P0|
|HATCHEDIT; HATCH, blocks, MTEXT, dims|02 P0; 01 P1; 05 K27–K29 P0|P1|
|Block management, BEDIT, WBLOCK; tables; leaders|03 P1 (tables/leaders); 01 P2|P1; P2 (tables); P1|
|Angular/radial/diameter/arc dims|01 P2; 05 K28 P0|P2|
|Lasso|02 P1; 04 P2|P1|
|Live xrefs; underlays/raster|03 SKIP; 05 K15 / K19 P1|flatten P1, live open; SKIP, open|
|DWG|05 B21 P0; K11–K12 P1; §8 says DXF first|P1 sidecar|
|Layout tabs; CTB/STB, true colour, transparency|04 P0 UI / 03 P1; 05 K32 P1 / 03 P2|UI P0, function P1; P2|

**Contradictions and silences.**

1. **Live xrefs vs single document.** 03 wants flatten-on-import with `xref|layer` provenance; 05 K15/FR9
   wants live load/unload/reload references.
2. **Underlays as tracing reference.** 03 rejects them; 05 K19 wants snap-able clipped underlays; 05 FR10
   says underlay tracing is out; README has the sensor doing paper-in.
3. **Alias shadowing.** 04 §16.3 proposes loop aliases including `PL` for plot, yet `PL` is PLINE (04 §10,
   01) and 04 §17.14 forbids shadowing standard aliases. `PR` = PROPERTIES is fine; `PL` is not.
4. **"v1" means two things.** 03's v1 reads/writes DXF/DWG in 1:1 paper space; 05 puts DWG in a P1 sidecar
   outside v0; 01 leaves DWG internals out of scope.
5. **Schema evolution against a frozen contract.** 03 V1-01/03 add `plot`, `frozen`, override flags to
   `scarpa.plan/1`; 01 wants bulge on polyline vertices. Whether these stay `/1` or become `/2`, and who
   owns the extension, is unstated.
6. **Inherited open questions (03 closing):** sheets as a `sheets` array or separate files; non-uniform
   block scale → ellipse arcs or refusal; bundled TTF set for SHX substitution; imported DXF dimensions as
   `proposed` with recompute or outside.
7. **Dual coordinate record.** 05 UR2/K24 calls paper mm + model mm at declared scale P0, but v0 is 1:1
   paper only; when model space at scale lands is undefined.
8. **Source caveats.** 04 admits AutoCAD's factory toggle states are undocumented, so §16.2 defaults are
   Scarpa's, not AutoCAD facts; Shift-remove is flagged "verify" in 04 but sourced in 02 §1.2 (trust 02);
   REVCLOUD and sheet-set revision workflows were not fetched by 04 (01/03 cover them); **`INSPECT` is not
   a real command** (05 F75) — use `audit`/`validate`; "doc silent" rules in 02 (trim at tangency,
   collinear overlap) are Scarpa rules, not AutoCAD claims.
9. **No owner for the combined `drawing.*` catalogue or alias table; DWG licensing tier unresolved**
   (05 §8 options A–C, LibreDWG sidecar): it depends on distribution/cloud plans not decided.
10. **Performance targets are unmeasured** against a real office corpus; corpus licensing (05 L17) has no
    owner. **No failure policy** exists for SKIP content in an imported drawing, nor a fixed `not claimed`
    vocabulary.

**Ten questions for the principal / manager:**

1. **DWG path.** Fund a licensed sidecar (ODA Commercial/Sustaining or RealDWG) for v1, or hold at "DXF
   works today" until a pilot pays — who owns that call?
2. **v0.1 scope.** Is eclipse v0.1 the §3 slice, or draw + erase/undo/move/trim + layers + plot only, with
   the rest in v0.2?
3. **Xrefs and underlays.** Permanently SKIP with flatten-on-import only (03), or does v1 need
   attach/reload and tracing underlays (05 K15, K19)?
4. **Sheets and schema.** Do layouts live in the plan as `sheets` or as separate files; do v1 additive
   fields go in `scarpa.plan/1` or `/2`?
5. **Priority overrule.** Accept Dynamic Input in v0.1 and Polar/OTRACK/selection cycling deferred to v1,
   though 04 calls all three P0 in the UI?
6. **Alias table.** Which loop aliases may we claim (`AC`, `RG`, `PR`, `PLOT`?), and does `PL` stay PLINE?
7. **Conics, imported dimensions.** Refuse non-uniform block scaling of arcs/circles or implement
   elliptical arcs; do imported DXF dimensions enter as `proposed` with recompute, or stay outside?
8. **Fonts.** Which bundled TrueType set ships, and who signs the SHX → TTF substitution table and its
   licence (05 L10)?
9. **Model space at scale.** Is the dual coordinate record a v1.0 gate, or may v1 stay 1:1 paper until
   layouts/viewports?
10. **SKIP-content policy.** For dynamic blocks, CTB styles, annotative objects, fields, proxies: accept
    with `not claimed`, or refuse the file — and who owns that vocabulary?

## 5. UI must-copy spec digest

**Window anatomy (04 §16.1).** Title bar: QAT `[New][Open][Save][Plot] │ [Undo ▾][Redo ▾]`, drawing name +
state chip → ribbon tabs `Home · Insert · Annotate · View · Output` (P0: Home, View, Output; one tab row, one
panel row) → drawing area: crosshair + pickbox, pre-selection highlight, static X/Y paper triad, PROPOSED
ghost → modeless side palettes (Properties `Ctrl+1`, Layers, Proposals, Command line `Ctrl+9`; dock,
auto-hide, anchor overlays without squeezing the drawing), hidden by Clean Screen → bottom-left
`[Model][Layout1][+]` → command line docked bottom-left above the status bar (prompt, 1–3 history rows,
Recent button) → status bar: coordinates, toggles, register chip, workspace gear, Clean Screen; minimum
1024×640.

**Status bar, left → right (04 §16.2; keys 04 §10, 01 §3.3).** Ship only working buttons; right-click a
toggle opens its settings.

|#|Button|Key|Default|Tier|
|---|---|---|---|---|
|1|Coordinates readout (paper mm, 3 decimals)|—|shown|P0|
|2|Model / Paper|click|Model|P0 shell / P1 function|
|3|Grid|F7|off|P2|
|4|Snap|F9|off|P2|
|5|Ortho (hold Shift to override)|F8|off|P0|
|6|Polar (15/30/45/90° presets)|F10|off|P1|
|7|2D Object Snap|F3|on|P0|
|8|Object Snap Tracking|F11|on|P1|
|9|Dynamic Input|F12|on|P0|
|10|Lineweight|—|off|P1|
|11|Selection Cycling (badge mode)|Ctrl+W|off|P1|
|12|Annotation / Plot Scale readout (`1:1` in layout)|—|shown|P0|
|13|Isolate Proposed|—|off|P0|
|14|Register chip (`FACTS · DERIVED · ESTIMATES · PROPOSED · not claimed`)|click|always|P0|
|15|Workspace menu (Drafting & Annotation)|—|—|P0|
|16|Clean Screen|Ctrl+0|off|P0|

Never shown: 3D Object Snap (F4), Isometric (F5), Dynamic UCS (F6), Gizmo, Infer Constraints, Graphics
Performance, viewport lock/scale/sync, Units.

**Command line (04 §16.3; 01 §8).** Idle `Command:` with caret, always visible. Prompt `Specify next point
or [Undo/Close]:` — options bracketed, shortcut letter capitalised and clickable; defaults in `<...>`;
vocabulary `Specify …` / `Enter …`. **Enter and Space both commit** (inside text editing they insert text).
Esc cancels; second Esc clears selection; Ctrl+[ cancels. Typing the capital letter + Enter, or clicking
the option, selects it. Empty Enter/Space repeats; `MULTIPLE <cmd>` loops. Aliases: PGP-compatible table
(`L, C, A, PL, REC, E, M, CO, RO, SC, O, TR, EX, F, X, Z, P, RE, R, U, H, T, D, B, I, LA, MA…`), full
names accepted, case-insensitive, never shadowing standard aliases. Autocomplete from first letters, Enter
accepts the highlight, includes layers/blocks, usage-ranked (P1), never auto-executes. Up/Down history,
Recent button, F2 history. Every dialog command has a `-` twin; `'ZOOM`/`'PAN` transparent (`ZOOM All`
refused). Commands echo; unknown command names the nearest alias; refusals are typed, partial-free. Loop
commands (`PROPOSE`, `ACCEPT`, `REJECT`, `REGISTER`) are ordinary typed commands.

**Dynamic input tooltip (04 §8).** Near-cursor prompt, live kernel length/angle (or X/Y) fields, option
chevron; Tab locks the next field; Enter in the first field = direct distance; Down opens options; Up
recalls input; F12 toggles, hold suspends. Same prompt machine as the command line; numbers only from
Blood/Rust, residuals labelled estimates.

**Selection, marquee, grips (02 §1–2, §7; 04 §11).** Pickbox 3 DIP; hover pre-highlight distinct from
selected highlight. Drag **left → right = Window**: blue translucent (ACI 150), 25 % opacity, enclosed
only. **Right → left = Crossing**: green translucent (ACI 100), 25 % opacity, enclosed or touched,
visually differentiated; direction hard-coded. `PICKFIRST=1`, `PICKADD=2`, `PICKAUTO=5`. Shift-click or
Shift-drag removes. Enter/Space/right-click accepts the set; Esc cancels, second Esc clears. `All`/Ctrl+A
excludes frozen and locked layers. `Previous` (`P`) recalls the last set, invalidated by deleting commits.
Grips: squares at endpoints, vertices, centres, polyline midpoints (`GRIPS=2`); none on locked layers;
unselected 150, hot 12, size 5 DIP. Click a grip → Stretch; Space/Enter cycles **Stretch → Move → Rotate →
Scale → Mirror**; prompt names the mode, badge shows it, Esc exits. `C` copies in any mode; `B` changes
base point; Shift selects several grips; hover opens the grip menu. Right-click: Enter at prompts, menu at
idle/selection. Wheel: zoom 60 % step at cursor, double-click Extents, drag pan. Candidate list shows id,
layer, state, provenance.

**Plot dialog essentials (04 §12; 03 SHT-15).** **Page setup** Name / Add; **Printer/Plotter** Name (PDF
pseudo-device), Properties, Plot to File; **Paper size** (printable area dashed, warn if unsupported);
**Plot area** Layout / Extents / Window (+ Limits in model); **Plot offset** Centre the plot, X / Y; **Plot
scale** custom `n:n` (1:1 default for layouts; Fit to Paper never on an issued sheet), Scale Lineweights;
**Plot options** Plot Object Lineweights (on), Plot with Plot Styles (P1), Plot Paperspace Last (P1), Save
Changes to Layout (P1), Plot Stamp → register block; **Orientation** Portrait / Landscape; **Preview**;
**Apply to Layout**; **More options**. `-PLOT` is the identical prompt sequence. The dialog shows a
`PROPOSED p` warning; Blood's gate decides what an issued sheet contains. Plot style tables change
appearance only, never document state.

## 6. Traceability

|Matrix area|Primary source file and sections|Also draws on|
|---|---|---|
|2.1 Objects and drafting|01 §4, §5, §7.1, §9|03 §11 V1-10–22; 04 §2|
|2.2 Coordinates, snaps, aids|01 §2, §3, §6, §7.2|04 §6, §8, §10, §16.2; 05 U1–U24|
|2.3 Modify, selection, grips|02 §1–7|04 §11; 03 PRO-01–15|
|2.4 Layers and properties|03 §1–3, §10 PRI-01–21|01 §5–6; 02 §3.4; 04 §3|
|2.5 Blocks, attributes, xrefs, underlays|03 §4–6, §11 V1-18–21, PRI-22–37|01 §4.7, §5; 05 K15, K27, K34–35, FR9|
|2.6 Annotation, dimensions, hatch, text|01 §4.5–4.7; 03 §7 ANN-01–50, PRI-38–53|02 §3.4; 05 K26–29, K31, K35|
|2.7 Layouts, sheets, plot, PDF|03 §8 SHT-01–29, PRI-54–60; 04 §5, §12, §13, §15|05 K4, K16–17, K30, F55, F81–85|
|2.8 UI, workspace, command line, shortcuts|04 §1–11, §14–17, §19|01 §8; 02 §7|
|2.9 Files and interop|05 §1 (F1–F92, FR1–FR11), §2, §8 (L1–L17), K1–K22|03 §9 DXF-01–09; 02 §5; v0-contract|
|2.10 Automation, API, scripting|05 §3 (A1–A39, AR1–AR7), §5 (V1–V39, VR1–VR5), K37–K52|`agent-command-parity.md`; 04 §14; README|
|2.11 Performance and reliability|05 §6 (P1–P26, PR1–PR8), K53–K60, F65–F70|v0-contract; README|
|2.12 Collaboration and web|05 §4 (C1–C19, CR1–CR6), K46–K47|04 §14; README|

Priority labels in the notes are each note's own judgement; this file re-normalises them once (§2, §4).
Tiers, v0.1 slice boundaries, alias cautions and the ten questions are this synthesis's calls. Where a
note says "doc silent" (02 §5), the rule is Scarpa's, not AutoCAD's.
