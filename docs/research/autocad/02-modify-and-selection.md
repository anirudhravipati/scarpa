# 02 — AutoCAD selection, grips and modify commands

**Scope.** This note records how AutoCAD selects objects, edits them with grips, and modifies 2D geometry, as documented by Autodesk (AutoCAD 2025–2027 Help, plus LT pages where the feature is LT-identical). It is written for the Paper Loop 2D building-plan product (`docs/paper-loop/README.md`, `v0-contract.md`): every feature or command gets a priority, and the note closes with the minimal modify/selection set to ship first and the UI affordances that must be copied.

**Method.** Sources are Autodesk Help pages, Autodesk Support articles and Autodesk blogs, checked in December 2026 and listed with full URLs in §8. Two secondary pages are flagged where Autodesk's own page is silent or thin (`S127`, `S128`). Where AutoCAD's documentation is silent on an edge case, the row says **doc silent** and states a Scarpa rule instead of attributing a behaviour to AutoCAD. Nothing here changes the v0 contract; the modify commands operate on the plan's existing entities and leave `state` (`proposed`/`confirmed`) untouched.

**Priority key (for a 2D building-plan product)**

| Tag | Meaning |
|---|---|
| **P0** | Ship in the first modify/selection release. Core to everyday plan drafting and redlining, and no cheap substitute exists. |
| **P1** | Second wave. Common enough in plan work, but a workaround (other commands, Properties palette, manual edits) exists for a release. |
| **P2** | Occasional / power-user / import-cleanup or repair. Useful later; not needed to close the paper↔plan loop. |
| **SKIP** | 3D, mechanical, legacy or contrary to the 2D plan model. Recorded for completeness; do not build. |

---

## 1. Selection model

### 1.1 The `Select objects:` prompt grammar

AutoCAD's selection is a small command language typed at `Select objects:`. Most edit commands open with it; `SELECT` exists only to build a set for later recall with `Previous`/`p`. Entering `?` lists all options. `Auto` and `Add` are the defaults. [S1]

| Option | Key / trigger | Behaviour | Priority |
|---|---|---|---|
| Pick | click over object | Selects the object under the pickbox. Small square replaces crosshairs at the prompt. [S1] | P0 |
| Window (`W`) | click-click or type `W` | Objects completely inside the rectangle. Left-to-right drag also means Window. [S1] | P0 |
| Crossing (`C`) | type `C` | Objects inside or crossed by the rectangle; displayed dashed/highlighted to distinguish from Window. Right-to-left drag means Crossing. [S1] | P0 |
| Box (`BOX`) | type `BOX` | Window if corners are left→right, Crossing if right→left (the implied-window rule made explicit). [S1] | P0 |
| Last (`L`) | type `L` | Most recently created visible object in the current space, on a layer that is not frozen or off. [S1] | P2 |
| All (`ALL`) | type `ALL` | All objects in model space or the current layout **except** objects on frozen or locked layers. [S1] | P0 |
| Fence (`F`) | type `F` then points | Objects crossing a sequence of temporary line segments; open polyline, can cross itself; not affected by `PICKADD`. [S1] | P1 |
| WPolygon (`WP`) | type `WP` then points | Objects completely inside a closed polygon (auto-closed); polygon cannot cross or touch itself; not affected by `PICKADD`. [S1] | P2 |
| CPolygon (`CP`) | type `CP` then points | Objects inside or crossed by a closed polygon; same polygon rules; not affected by `PICKADD`. [S1] | P2 |
| Group | type group name, `*name` for unnamed | All objects in one or more named/unnamed groups. [S1] | P2 |
| Add | type `A` | Return to Add method. Default along with Auto. [S1] | P0 |
| Remove | type `R` | Remove objects using any selection method; `A` returns to adding. Shift-select is the usual alternative. [S1] [S3] | P0 |
| Multiple | type `M` | Select individually without highlighting; speeds selection of complex objects. [S1] | P2 |
| Previous | type `P` (Ctrl+Shift+L) | Most recent selection set. Cleared by operations that delete objects; ignored if spaces are switched. [S1] [S4] | P1 |
| Undo | type `U` | Cancels selection of the most recently added object. [S1] | P1 |
| Auto | type `AU` | Pointing at an object selects it; pointing at blank space starts a Box. Default. [S1] | P0 |
| Single | type `SI` | Select the first object or set designated, then stop prompting. [S1] | P2 |
| Subobject / Object | type `SU` / `O`, or hold Ctrl | 3D solid vertices/edges/faces; not available in LT. [S1] | SKIP |
| Help | type `?` | Lists the options. [S1] | P1 |
| End selection | Enter, Space, or right-click | Accepts the set and continues the command. [S29] | P0 |
| Cancel | Esc | Clears the selection set / cancels the active command. [S4] [S103] | P0 |

### 1.2 Pointer selection gestures and marquee behaviour

| Gesture | What AutoCAD does | Notes / defaults | Priority |
|---|---|---|---|
| Hover + pick | Object under pickbox highlights when selection preview is on. [S2] [S13] | `PICKBOX` default 3 device-independent px; `0` disables previewing. [S10] | P0 |
| Implied window (window) | Click empty space, drag **left → right**: blue translucent fill; only objects entirely enclosed are selected. [S3] [S29] | With dashed linetypes, an object is selected if all visible vectors inside the viewport fit the window. [S3] | P0 |
| Implied crossing | Click empty space, drag **right → left**: green translucent fill; objects enclosed or touched by the area are selected. [S3] [S29] | Crossing looks different from Window on purpose (dashed/highlighted). [S1] [S4] | P0 |
| Rectangular area colours | `WINDOWAREACOLOR` default **150** (blue); `CROSSINGAREACOLOR` default **100** (green); `SELECTIONAREAOPACITY` default **25** (%); `SELECTIONAREA` default **1** (on). [S16]–[S19] [S29] | `SELECTIONAREA=0` turns the fills off. | P0 |
| Lasso (window) | Click, hold and drag; drag left→right starts a window lasso. [S4] | `PICKDRAG=1` makes click-drag always lasso; `PICKDRAG=2` (default) allows two-point window or lasso; `PICKDRAG=0` two-point only. [S9] | P1 |
| Lasso (crossing) | Drag right→left starts a crossing lasso. [S4] | Lasso has three modes: window, crossing, fence; **Space cycles modes while dragging**. [S4] | P1 |
| Lasso (fence) | Space during lasso, or `Fence` then click-drag (with `PICKAUTO` bit 4). [S4] [S8] | Fence lasso selects what the path crosses. [S4] | P1 |
| Fence (explicit) | Pick empty point, type `F`, specify points, press Enter. [S4] | Fence can cross itself; open (not closed). [S1] | P1 |
| Polygon window / crossing | Enter `WP`/`CP`; polygon auto-closes on Enter; polygon lines may not intersect. [S4] | Last segment is drawn closed at all times. [S1] | P2 |
| Implied windowing | `PICKAUTO` default **5** (bit 1 + bit 4): automatic window/crossing when clicking off an object, automatic lasso on click-drag off an object; bit 2 lets drag start even over an object when selecting before a command. [S8] | With `PICKAUTO=0`, window options must be typed. [S8] | P0 |
| Remove from set | Hold **Shift** and click objects, or Shift-drag a window/crossing; releasing Shift returns to adding. [S3] [S4] [S124] | Both Shift-click and Shift-drag remove. Requires `PICKADD=2` for add-by-default. [S4] [S6] | P0 |
| Cycle overlapping picks | With preview on: hover the top object, hold **Shift**, press **Space** repeatedly until the wanted object highlights, click. With preview off: Shift+Space+click cycles; Esc stops. [S2] | Shift+Space is a temporary override even when selection cycling is off. [S12] [S121] | P1 |
| Selection cycling | Hover/click objects that overlap; badge appears; a Selection list box (Windows) lists candidates. `SELECTIONCYCLING`: **0** off (default), **1** badge only, **2** badge + list box; negative stores "off". Ctrl+W toggles. [S12] [S121] [S43] | Works on stacked objects and objects that merely appear stacked at different Z. [S120] | P1 |
| Clear a set | Press Esc, or draw a selection window in blank space. [S4] [S5] | — | P0 |
| Selection preview | `SELECTIONPREVIEW` default **3** (on when idle + when a command prompts); `PREVIEWFILTER` default **3** (exclude locked-layer objects and xref objects) plus bits 4/8/16/32 for tables/MTEXT/hatch/group objects. [S13] [S14] | Ignored when `COMMANDPREVIEW` is on. [S13] | P1 |
| Selected-object look | `SELECTIONEFFECT`: **0** dashed lines, **1** glowing highlight (default, needs hardware acceleration). [S15] | `HIGHLIGHT` toggles selection highlighting. [S20] | P1 |

### 1.3 Selection modes and system variables (what to make configurable)

| Variable | Default | Values / effect | Priority |
|---|---|---|---|
| `PICKFIRST` | 1 | 0 = verb-noun only (select after command); 1 = noun-verb allowed (select first). [S7] | P0 |
| `PICKADD` | 2 | 0 = newest pick replaces set; 1 = picks add; 2 = picks add and `SELECT` keeps objects selected after it ends; 3 = replace, but Shift adds and existing set survives if Shift picks nothing. [S6] | P0 |
| `PICKAUTO` | 5 | Bitcode: 1 implied window/crossing off-object, 2 drag start allowed over objects for pre-selection, 4 implied lasso/fence on drag off-object. [S8] | P0 |
| `PICKDRAG` | 2 | 0 two-point window, 1 click-drag lasso, 2 either method. [S9] | P1 |
| `PICKBOX` | 3 | Pickbox height in device-independent px; 0 disables selection previewing. [S10] | P0 |
| `PICKSTYLE` | 1 | 0 no group/hatch selection; 1 group selection; 2 associative-hatch selection; 3 both. Ctrl+H toggles. [S11] [S28] | P1 |
| `SELECTIONCYCLING` | 0 | 0 off, 1 badge, 2 badge + list box; Ctrl+W. [S12] | P1 |
| `SELECTIONPREVIEW` | 3 | Bitcode 1 idle, 2 during selection prompts. [S13] | P1 |
| `PREVIEWFILTER` | 3 | Exclusions: 1 locked layers, 2 xrefs, 4 tables, 8 MTEXT, 16 hatch, 32 groups. [S14] | P2 |
| `SELECTIONAREA` | 1 | 0/1 for translucent selection-area fills. [S16] | P1 |
| `SELECTIONAREAOPACITY` | 25 | 0–100; 100 opaque. [S19] | P2 |
| `WINDOWAREACOLOR` | 150 | ACI colour of window fill (blue). [S18] [S29] | P1 |
| `CROSSINGAREACOLOR` | 100 | ACI colour of crossing fill (green). [S17] [S29] | P1 |
| `SELECTIONEFFECT` | 1 | 0 dashed, 1 glow. [S15] | P2 |
| `HIGHLIGHT` | 1 | Highlight selected objects. [S20] | P1 |
| `COMMANDPREVIEW` | 1 | Shows a preview of the result at the prompt (e.g. trim/extend). [S20] [S67] | P1 |
| `GRIPOBJLIMIT`, `GRIPS`, … | see §2 | Grip display limits and look. [S30]–[S41] | P1 |

### 1.4 Bulk, filtered and property-based selection

| Tool | How it works | Key details | Priority |
|---|---|---|---|
| `SELECT` | Builds a selection set only; the set becomes the **Previous** set for a later command's `P` option. [S1] | With `PICKADD=2`, objects stay selected after `SELECT` ends. [S6] | P1 |
| `All` option / **Ctrl+A** | Selects everything in the current space that is not frozen or locked (including objects on layers that are merely OFF). [S1] [S28] [S126] | Ribbon *Select All* (`AI_SELALL`, Express Tools) is equivalent. [S128] | P0 |
| `QSELECT` | Quick Select dialog: filter by object type and property, with operator and value. [S21] [S22] | Operators: Equals, Not Equal To, Greater Than, Less Than, Wildcard Match (text fields only), Select All; applies to Entire drawing or Current selection; Include/Exclude; Append to current set. Does **not** select or count nested blocks. [S22] [S21] | P0 |
| `SELECTSIMILAR` | Pick sample object(s); all objects of the same type sharing the chosen properties are added. [S23] | Default match: **layer and object type**; Settings (`se`) adds Colour, Layer, Linetype, Linetype scale, Lineweight and object-specific properties; only objects of the same type are candidates — use QSELECT to cross types. [S23] [S24] [S122] | P0 |
| `FILTER` (alias `FI`; `'filter` transparent) | Named, saved selection filters built from property requirements. [S25] [S119] | Windows full AutoCAD; more elaborate than QSELECT. [S25] | P2 |
| `SELECTCOUNT` | Counts objects in a selection / drawing. [S20] | Useful for schedules; not an edit tool. | P2 |
| Select by layer | No single dedicated command: use layer filter in `QSELECT`, or `SELECTSIMILAR` with Layer enabled, or freeze/lock other layers. Layer drop-down "Select All" in Properties palette filters the property edits. [S22] [S24] [S4] | Layer isolation (`LAYISO`) is the drawing-side companion (see draw note). | P0 (as QSELECT layer filter) |
| Properties palette Quick Select | `QSELECT` button in the Properties palette. [S87] | Same dialog. | P1 |
| Group selection | Selecting any group member selects the whole group when `PICKSTYLE` has bit 1. Ctrl+H or Ctrl+Shift+A toggles. [S11] [S5] [S28] | `GROUP` (alias `G`) creates named sets. [S119] | P2 |
| Associative hatch selection | With `PICKSTYLE` bit 2, selecting an associative hatch also selects boundary objects. [S11] [S5] | Off by default (`PICKSTYLE=1`). | P2 |

### 1.5 Noun-verb vs verb-noun, and the interaction conventions

| Convention | AutoCAD behaviour | Source | Priority |
|---|---|---|---|
| Verb-noun | Start a command, then select objects at `Select objects:`. Always works. | [S123] | P0 |
| Noun-verb (pre-selection) | Select objects first, then start a command; the command skips its `Select objects:` prompt and acts on the set. Controlled by `PICKFIRST=1` (default). Many, but not all, editing and inquiry commands support it. | [S5] [S7] [S123] | P0 |
| Preselection cleared | If `PICKFIRST=0`, starting a command clears any selection set and prompts for objects. | [S7] [S123] | P0 |
| Right-click at the end of selection | Right-click ends object selection (default with shortcut menus; quick right-click = Enter when time-sensitive right-click is on). | [S26] [S29] | P0 |
| Right-click as Enter | With `SHORTCUTMENU=0` (or the *Shortcut Menus in Drawing Area* box cleared), right-click is interpreted as Enter everywhere. In Right-Click Customization, quick click = Enter, long press = shortcut menu; default/edit modes can be set to *Repeat Last Command*. | [S26] [S27] | P0 |
| Enter / Space | Enter or Space accepts the current prompt; in grip editing both cycle modes. On an empty command line they repeat the last command (when no objects are selected). | [S26] [S31] | P0 |
| Esc | Cancels the command in progress. | [S103] | P0 |
| Command line prompts | Active options appear in square brackets, e.g. `Specify offset distance or [Through/Erase/Layer] <Through>:`. Capital letters are the shortest unambiguous abbreviations. | [S61] [S67] | P0 |
| Dynamic input | With it on (F12), typed coordinates are relative by default and `#x,y` forces absolute; with it off, `@x,y` is relative. | [S44] | P1 |
| Undo inside a command | Many commands have a `U`/`Undo` option so a mistake is reversed without leaving the command. | [S101] | P1 |
| Transparent commands | Some commands can be entered at another prompt with a leading apostrophe (e.g. `'filter`, `'zoom`). | [S25] | P2 |

---

## 2. Grips

### 2.1 What grips are, when they show, and how they look

| Aspect | Behaviour / default | Source | Priority |
|---|---|---|---|
| Definition | Small squares/rectangles/triangles shown on selected objects; drag to stretch, move, copy, rotate, scale or mirror without starting a command. | [S31] | P0 |
| `GRIPS` | **2** (default): 0 hides, 1 shows grips, 2 also shows midpoint grips on polyline segments. | [S33] | P0 |
| `GRIPOBJLIMIT` | **100**; if the initial selection has more objects than this, grips are suppressed (later additions do not trigger the limit). 0 = always show. | [S35] [S30] | P1 |
| `GRIPBLOCK` | **0**: only the block insertion-point grip; 1: grips for objects inside the block. | [S36] | P2 |
| Locked layers | Grips are not displayed on objects on locked layers. | [S30] | P0 |
| Coincident grips | When several selected objects share coincident grips, grip modes work but object- or grip-specific options are unavailable. | [S30] | P1 |
| Multi-grip | Hold Shift, select several grips **before** dragging, release Shift: dragging one moves all selected grips, keeping the shape between them intact. Window-selecting grips is **not** supported. | [S31] [S30] | P1 |
| `GRIPSIZE` | **5** device-independent px (1–255); also the snap area for picking a grip. | [S34] | P0 |
| `GRIPCOLOR` | **150** — unselected grips. | [S31] | P1 |
| `GRIPHOT` | **12** — selected ("hot") grip. | [S37] | P1 |
| `GRIPHOVER` | **11** — fill of unselected grip on hover; marked obsolete on the 2026 page but still listed. | [S38] [S31] | P2 |
| `GRIPCONTOUR` | **251** — grip outline colour. | [S39] | P2 |
| `GRIPDYNCOLOR` | **140** — custom grips of dynamic blocks. | [S40] | SKIP |
| `GRIPTIPS` | **1** — grip tips on hover for dynamic blocks/custom objects. | [S41] | P2 |
| Hover feedback | Hovering a multifunctional grip shows a menu; clicking a grip highlights it and the prompt switches to the grip mode. | [S31] [S29] | P1 |

### 2.2 Grip modes

| Mode | How it is reached | Behaviour | Source | Priority |
|---|---|---|---|---|
| **STRETCH** (default) | Click a grip; default mode. | Stretches the object as the cursor moves; temporary until a point is clicked. | [S31] [S29] | P0 |
| **MOVE** | Space or Enter cycles to Move; cursor badge shows. | Moves the whole object using the grip as base point. | [S31] | P0 |
| **ROTATE** | Space/Enter again. | Rotates around the selected grip. | [S31] | P0 |
| **SCALE** | Space/Enter again. | Scales about the selected grip. | [S31] | P0 |
| **MIRROR** | Space/Enter again. | Mirrors about the grip; no cursor badge. | [S31] | P1 |
| Cycle order | Stretch → Move → Rotate → Scale → Mirror → back to Stretch, via **Space or Enter**; Esc exits at any time. | Prompt names the current mode. | [S31] | P0 |
| **Copy** option | Type `C` then Space/Enter in *any* grip mode. | Makes copies while stretching/moving/rotating/scaling/mirroring; keep picking destination points for multiple copies; each copy is taken from the original, not the previous copy. | [S31] | P0 |
| Base point (`B`) | Type `B` in any grip mode. | Changes the base point to another grip (e.g. rotate about the midpoint instead of the clicked end). | [S31] | P1 |
| Ctrl snap for repeats | While copying with grips, Ctrl snaps each new copy to the rotation angle or distance just used. | e.g. 30° copies, or 1-unit moves. | [S31] | P2 |
| Right-click menu | From a selected grip, right-click to switch to a specific mode and reach Base Point and Copy. | — | [S31] | P1 |

### 2.3 Grip editing per object type and edge cases

| Object / case | Grip behaviour | Source | Priority |
|---|---|---|---|
| Line | Endpoint grips stretch that endpoint; midpoint grip **moves** the line rather than stretching. | [S31] [S30] | P0 |
| Multi-grip stretch | Shift-select several grips of an object; dragging keeps geometry between them intact. | [S30] [S31] | P1 |
| Polyline / arc / spline / hatch | Multi-functional grips offering object- and grip-specific options. | [S29] | P1 |
| Text, block reference, point | Grips move the object rather than stretching it. | [S30] | P0 |
| Circle / ellipse quadrant grip | Typing a radius/distance after picking a quadrant grip measures the distance from the **centre**, not the grip. | [S30] | P1 |
| Circle / ellipse / block with Stretch | Cannot be stretched; grip modes move them. | [S49] | P0 |
| Object on non-current UCS plane | Stretched on the plane it was created on. | [S30] | SKIP |
| Associative hatch | One circular **control grip**; no boundary grips (edit the boundary objects instead). | [S114] | P1 |
| Non-associative hatch | Control grip **and** boundary grips. | [S114] | P2 |
| Dimension / multileader | Multi-functional grips; editing dimension text via its grip is often the convenient alternative to DIMTEDIT. | [S29] [S94] | P1 |

### 2.4 Dynamic grip menu (multifunctional grips)

| Aspect | Behaviour / default | Source | Priority |
|---|---|---|---|
| `GRIPMULTIFUNCTIONAL` | Bitcode, default **3**: 0 none; 1 Ctrl-cycling (press Ctrl to cycle grip options while a grip is active); 2 grip menu on hover; 3 both. | [S32] [S42] | P1 |
| Objects with grip menus | 2D: lines, polylines, arcs, elliptical arcs, splines, hatches. Annotation: dimensions, multileaders. (3D solids too.) | [S29] | P1 |
| Hover menu | Hovering a grip opens a small menu of actions valid for that grip (endpoint vs midpoint menus differ; not every grip has one). | [S31] | P1 |
| Ctrl-cycling | Select a grip then press Ctrl to cycle through the menu options. | [S31] [S32] | P2 |
| Troubleshooting | Missing grip menu is caused by `GRIPMULTIFUNCTIONAL=0` or `GRIPS=0`. | [S42] | P1 |
| Same grips, different objects | When selected objects share coincident grips, object-specific options are suppressed; modes still work. | [S30] | P1 |

---

## 3. Modify commands

Prompt strings below are quoted from Autodesk's command pages. "UI" gives the documented access route; every command is also typed at the command line. Aliases come from Autodesk's published alias table [S119] unless noted.

### 3.1 Transform, duplicate, array, offset

| Command | Alias | UI | Prompts / key options | Behaviour & consequence | Priority |
|---|---|---|---|---|---|
| **MOVE** | `M` | Home ▸ Modify ▸ Move | `Select objects` → `Specify base point or [Displacement] <Displacement>` → `Specify second point or <use first point as displacement>` | Moves a specified distance/direction. Enter at the second prompt treats the first point as the X,Y displacement (`2,3` = move +2,+3). Uses coordinates, grid snaps, object snaps; dynamic input `#` absolute / `@` relative. [S44] | P0 |
| **COPY** | `CO` (also `CP`) | Home ▸ Modify ▸ Copy | `Select objects` → `Specify base point or [Displacement/mOde/Multiple] <Displacement>` → `Specify second point or [Array] <use first point as displacement>` | Duplicates; `Mode` Single/Multiple (`COPYMODE`); `Array` makes a linear array: number of items **including the original**, then second point (increment) or `Fit` (final copy at the picked displacement). Multi-copy repeats the second-point prompt. [S45] [S128] | P0 |
| **ROTATE** | `RO` | Home ▸ Modify ▸ Rotate | `Select objects` → `Specify base point` → `Specify rotation angle` or `Copy` / `Reference` | Rotates about a base point around the UCS Z axis; positive = CCW. `Copy` keeps the original; `Reference` maps a specified angle to a new absolute angle. [S46] | P0 |
| **SCALE** | `SC` | Home ▸ Modify ▸ Scale | `Select objects` → `Base point` → `Scale Factor`, or `Copy` / `Reference` | Uniform scale by factor (>1 enlarges, 0<f<1 shrinks) or by reference length → new length. Base point stays fixed. Annotative objects scale position but **not** size. [S47] | P0 |
| **MIRROR** | `MI` | Home ▸ Modify ▸ Mirror | `Select objects` → `Specify first point, second point of mirror line` → `Erase source objects? [Yes/No] <N>` | Reflects across the line through two points. Text reading direction is **not** reversed unless `MIRRTEXT=1`. [S48] | P0 |
| **STRETCH** | `S` | Home ▸ Modify ▸ Stretch | `Select objects` (must use crossing window / CPolygon / crossing lasso) → `Base point` → `Second point` / displacement | Objects partially enclosed by a crossing selection are stretched; objects completely enclosed or picked individually are **moved**. Only vertices/endpoints inside the crossing move. Circles, ellipses, blocks cannot be stretched; does not modify 3D solids, polyline width, tangent or curve-fit info. [S49] [S50] | P0 |
| **ALIGN** | `AL` | Home ▸ Modify ▸ Align | `Select objects` → 1, 2 or 3 pairs of source/destination points | One pair = move. Two pairs = move + rotate + optional scale (prompted; destination point distance used as reference length). Three pairs = 3D align. In LT only from the command line. [S51] | P1 |
| **ERASE** | `E` | Home ▸ Modify ▸ Erase; Delete key | `Select objects` (or options `L`, `P`, `ALL`, `?`) | Removes objects; does **not** use the clipboard. `OOPS` restores the last erased set. [S52] [S104] | P0 |
| **EXPLODE** | `X` | Home ▸ Modify ▸ Explode | `Select objects` → Enter | Breaks compound objects one level at a time; colour/linetype/lineweight may change (see §4). `XPLODE` explodes with property overrides. [S53] | P0 |
| **ARRAY** | `AR` | Home ▸ Modify ▸ Array dropdown (Rectangular / Path / Polar) | `Select objects` → `Enter the type of array [Rectangular/PAth array/POlar]` → type-specific prompts; `ARRAYASSOCIATIVITY` / `Associative` setting | Creates Rectangular, Path (needs a line/polyline/spline/helix/arc/circle/ellipse as path) or Polar arrays. Associative arrays stay one array object editable by grips / Properties / `ARRAYEDIT`; non-associative arrays become independent objects. `DELOBJ` controls whether source objects are retained. Attribute objects are filtered out. Quick Select does not count nested blocks. [S54]–[S58] [S111] | P0 (rect, polar); P2 (path) |
| **ARRAYCLASSIC** | none listed | Command line only | Modal *Array* dialog: Rectangular (Rows, Columns, Row/Column offset, angle of array) or Polar (centre, method, count, angle to fill, rotate items) | Legacy dialog (pre-2012 behaviour); **no associativity and no path arrays**; max 100,000 elements per command (registry `MAXARRAY`). Kept only for compatibility. [S59] [S60] [S111] | SKIP |
| **ARRAYEDIT** | none listed | Contextual ribbon tab on an associative array / command line | `Select array` → type-specific: edit array properties, edit source, replace/delete items | Edits an associative array or its source; survives as one array object; `EXPLODE` converts it to copies. [S55] [S56] | P2 |
| **OFFSET** | `O` | Home ▸ Modify ▸ Offset | `Specify offset distance or [Through/Erase/Layer] <…>` → `Select object to offset or [Exit/Undo] <Exit>` → `Specify point on side to offset or [Exit/Multiple/Undo] <Exit>` | Parallel/concentric copy at a distance (`Through`: pass through a point). `Erase` deletes source after offsetting; `Layer` chooses Current or Source layer; repeats until Enter; `Multiple` repeats with the current distance. `OFFSETGAPTYPE` 0 sharp / 1 fillet / 2 chamfer for polyline corners. Splines/polylines auto-trimmed when the distance is too large; Through point works best near a segment midpoint. [S61]–[S63] | P0 |

**OFFSETGAPTYPE** [S63] — controls corner treatment when a polyline is offset outward:

| Value | Corner treatment |
|---|---|
| 0 (default) | Extend line segments to their projected intersection (sharp). |
| 1 | Fillet at projected intersection; arc radius = offset distance (true uniform distance). |
| 2 | Chamfer at projected intersection; perpendicular distance from chamfer to original vertex = offset distance (not a true uniform offset). |

### 3.2 Boundary editing: trim, extend, corner, length, break, join

| Command | Alias | UI | Prompts / key options | Behaviour & consequence | Priority |
|---|---|---|---|---|---|
| **TRIM** | `TR` | Home ▸ Modify ▸ Trim/Extend dropdown ▸ Trim | **Quick mode (default):** `Select object to trim or shift-select to extend or [cuTting edges/Crossing/mOde/Project/eRase]` — pick near the part to remove; all objects act as cutting edges; objects that cannot be trimmed are **deleted**. **Standard mode:** `Select cutting edges` (Enter = all) → `Select object to trim… [Edge/Project/Erase/Undo]`. | Cuts objects back to cutting edges. Shift-select extends instead. An object can be both cutting edge and trimmed. `Edge`=Extend trims to the extrapolated cutting edge (`EDGEMODE=1`); No Extend `EDGEMODE=0`. `Project` None/UCS/View. Blocks as cutting edges: only single, Crossing, Fence, Select All. Spline-fit polylines lose fit data (become ordinary segments); wide polylines trim at centreline. Default mode set by `TRIMEXTENDMODE`. [S65] [S67] [S117] | P0 |
| **EXTEND** | `EX` | Home ▸ Modify ▸ Trim/Extend dropdown ▸ Extend | **Quick mode:** `Select object to extend or shift-select to trim or [Boundary edges/Crossing/mOde/Project]` — all objects act as boundary edges. **Standard mode:** select boundary edges (Enter = all) → select objects to extend; options `Edge`, `Project`, `Undo`. | Lengthens objects to meet boundary edges (or their extensions with `Edge=Extend`). Shift-select trims instead. Extending a spline keeps the original shape and adds a control-frame vertex; the extension is linear and tangent to the end. Wide polylines extend at centreline with squared ends (taper continued if possible, else end width forced to 0). [S66] [S67] | P0 |
| **FILLET** | `F` | Home ▸ Modify ▸ Chamfer/Fillet dropdown ▸ Fillet | `Select first object` → `Select second object or shift-select to apply corner` / options `Undo`, `Polyline`, `Radius`, `Trim`, `Multiple` | Tangent arc between two objects (lines, polylines, arcs, circles, ellipses, elliptical arcs, rays, splines, xlines). **Radius 0** trims/extends to a sharp intersection. Shift on the second pick temporarily applies radius 0. Radius persists until changed. `Trim`/`No Trim` stored in `TRIMMODE`. `Polyline` fillets every vertex where two straight segments meet (segments too short are skipped; an arc between them is replaced). Circle is not trimmed. Layer rule: arc goes on the objects' layer if they share one, else on the current layer. [S68] [S69] | P0 |
| **CHAMFER** | `CHA` | Home ▸ Modify ▸ Chamfer/Fillet dropdown ▸ Chamfer | `Select first line` → `Select second line or shift-select to apply corner` / options `Undo`, `Polyline`, `Distance`, `Angle`, `Trim`, `Method`, `Multiple` | Bevel between two objects (lines, polylines, rays, xlines only). Distances/angle apply in the order objects are picked; `Method` Distance or Angle (`CHAMMODE`). Both distances 0 (or 0 angle) trims/extends to intersect. Shift on second pick applies a sharp corner. `Polyline` chamfers all vertices; too-short segments unchanged. Same layer rule as FILLET. [S70] [S116] | P1 |
| **BLEND** | not in [S119] | Home ▸ Modify ▸ Chamfer/Fillet dropdown (or command line) | `Select First Object or Continuity` → `Second Object` | Spline in the gap between two open curves (lines, arcs, elliptical arcs, helices, open polylines/splines); selected near the ends. `Tangent` = degree 3 (G1); `Smooth` = degree 5 (G2). Lengths of the selected objects are unchanged. [S71] | P2 |
| **LENGTHEN** | `LEN` | Home ▸ Modify ▸ Lengthen | `Select an object or [Delta/Percent/Total/DYnamic]` | Changes length (or arc included angle): `Delta` adds/subtracts from the endpoint nearest the pick (positive extends, negative trims); `Percent` sets percentage of total length; `Total` sets absolute length/angle from the fixed endpoint; `Dynamic` drags the nearest endpoint. **No effect on closed objects.** [S72] [S50] | P1 |
| **BREAK** | `BR` | Home ▸ Modify ▸ Break / Break at Point dropdown | `Select object` (pick point becomes first break point) → `Specify second break point or [First point]` | Erases the portion between two points; off-object points project onto the object. `First point` overrides the pick point. `@` at the second prompt breaks at the same point **without a gap**. Circle becomes an arc by removing the piece **counter-clockwise** from first to second point. To break off one end, put the second point beyond the end. [S73] | P0 |
| **BREAKATPOINT** | none listed | Home ▸ Modify ▸ Break at Point | `Select object` → `Specify break point` | Splits a line, arc or open polyline into two objects at one point with no gap; point projects onto the object. **Closed objects such as circles cannot be broken at a single point.** Added in AutoCAD/LT 2021. [S74] [S76] | P1 |
| **JOIN** | `J` | Home ▸ Modify panel (expanded) ▸ Join | `Select source object or multiple objects to join at once` → `Select objects to join` | Endpoint-joins lines, arcs, elliptical arcs, polylines, 3D polylines, splines, helixes. Result depends on the **type of the first/source object** and coplanarity; objects picked after the source inherit the source's properties. Lines must be collinear (gaps allowed); polylines + lines/arcs must be contiguous and coplanar; arcs need the same centre and radius and join counter-clockwise (gaps allowed; `Close` turns a single arc into a circle). Closed objects, xlines and rays cannot be joined. Non-touching non-collinear objects are ignored. [S75] [S77] | P0 |
| **OVERKILL** | none listed | Home ▸ Modify panel (expanded) ▸ Delete Duplicate Objects | Select objects → *Delete Duplicate Objects* dialog (or `-OVERKILL` prompts) | Deletes duplicate objects; deletes arcs drawn over circles; combines same-angle partially overlapping lines; deletes duplicate line/arc segments; deletes overlapping and **zero-length** polyline segments. `-OVERKILL` options: `Ignore` properties (Colour, Layer, Ltype, Ltscale, LWeight, Thickness, TRansparency, plotStyle, Material, All, None), `Tolerance`, `Optimize polylines`, `Combine Partial Overlap`, `Combine End to End`; **associative objects are not deleted or modified**. [S81]–[S83] [S125] | P1 |

### 3.3 Polylines, splines and compound objects

| Command | Alias | UI | Prompts / key options | Behaviour & consequence | Priority |
|---|---|---|---|---|---|
| **PEDIT** | `PE` | Home ▸ Modify panel (expanded) ▸ Edit Polyline | `Select polyline` or `Multiple` → if line/arc/spline: `Do you want to turn it into one?` → options `Close`/`Open`, `Join`, `Jointype` (Extend/Add/Both), `Width`, `Edit Vertex`, `Fit`, `Spline`, `Decurve`, `Ltype gen`, `Reverse`, `Undo`, `eXit` | Edits polylines and converts lines/arcs to polylines (`PEDITACCEPT=1` suppresses the prompt; `PLINECONVERTMODE` linear vs arc; `DELOBJ` keeps/deletes source). `Join` joins to an open polyline; touching endpoints required unless `Multiple` + **fuzz distance**. Edit Vertex: Next, Previous, Break, Insert, Move, Regen, Straighten, Tangent, Width, Exit (no wrap-around on closed polylines). `Fit` = arc-fit through all vertices; `Spline` = B-spline frame (spline-fit polyline); `Decurve` restores the frame. Ctrl+click selects a segment subobject (full AutoCAD). [S78] [S79] | P1 |
| **SPLINEDIT** | `SPE` | Home ▸ Modify panel (expanded) ▸ Edit Spline | `Select spline` → options `Close`/`Open`, `Join`, `Fit Data`, `Edit Vertex`, `convert to Polyline`, `Reverse`, `Undo`, `eXit` | Modifies spline data. Selecting a spline-fit polyline converts it to a spline immediately. `Fit Data`: Add/Delete/Move fit points, Kink, Purge, Tangents, Tolerance. `Edit Vertex`: Add/Delete control vertices, Elevate Order (max 26), Move, Weight. `Join` adds C0 kinks. `convert to Polyline` asks precision 0–99. Switching control-vertex ↔ fit-point display forces degree 3. [S80] | P2 |
| **EXPLODE** (results) | `X` | Home ▸ Modify ▸ Explode | Select objects → Enter | See §4.3 for the full result table. One nesting level at a time; scripts/ARX can explode only one object at a time. | P0 |

### 3.4 Properties, annotation and history

| Command | Alias | UI | Prompts / key options | Behaviour & consequence | Priority |
|---|---|---|---|---|---|
| **PROPERTIES** | `PR`, `MO`, `CH`, Ctrl+1 | View ▸ Palettes ▸ Properties; right-click object ▸ Properties | No prompt; palette shows properties of selection | With several objects selected, only properties **common to all** are shown; with none, current settings are shown. Edit by typing, drop-down, Pick Point, calculator, arrows or `[…]` dialog. Toggles `PICKADD`; has Quick Select. `PROPOBJLIMIT` default **25 000** (max 32 767, 0 = unlimited) caps how many objects can be changed at once. Undo palette edits via right-click ▸ Undo (Ctrl+Z inside a palette field does not undo). [S86]–[S89] | P0 |
| **MATCHPROP** | `MA` | Home ▸ Clipboard/Modify ▸ Match Properties | `Select source object` → `Select destination object(s) or [Settings]` | Copies colour, layer, linetype, linetype scale, lineweight, plot style, transparency and other properties; `Settings` chooses which. Repeats destination picks until Enter. Works across drawings. [S84] | P0 |
| **CHANGE** | none (`CH` runs PROPERTIES) | Command line (`-CHANGE` also) | `Select objects` → `Specify change point or [Properties]` | Prompt-based editing of endpoints of the nearest line ends (Ortho mode forces lines parallel to X/Y instead), circle radius, text insertion point, block location/rotation; `Properties`: Color, Elev, Layer, Ltype, Ltscale, Lweight, Thickness, Transparency, Material, Annotative. Mixed line/non-line sets give order-dependent results. [S85] | P2 |
| **HATCHEDIT** | `HE` | Home ▸ Modify panel ▸ Edit Hatch; double-click hatch | Select hatch → *Hatch Edit* dialog; `-HATCHEDIT` prompts: `Disassociate`, `Style` (Ignore/Outer/Normal), `Properties`, `Draw Order`, `Add boundaries`, `Remove boundaries`, `Recreate Boundary`, `Associate`, `Separate Hatches`, `Origin`, `Annotative`, `Hatch Color`, `Layer`, `Transparency` | Modifies pattern, scale, angle, fill, islands, draw order, origin, layer, transparency; can add/remove boundaries, recreate a boundary, and make the hatch associative again (pick internal point or objects). `Disassociate` strips associativity. [S90] [S91] | P0 (properties, associativity); P2 (boundary surgery) |
| **DIMEDIT** | `DED` | Annotate ▸ Dimensions panel (or command line) | `Enter type of dimension editing [Home/New/Rotate/Oblique] <Home>` → `Select objects` → option-specific prompts | Edits dimension text and extension lines. `New` opens in-place editor; the generated measurement appears as `< >` — delete the brackets to replace it, `[ ]` shows alternate units. `Rotate` rotates text (0 = default); `Oblique` slants extension lines; `Home` restores default position. [S93] | P1 |
| **DIMTEDIT** | `DIMTED` (acad.pgp, per [S127]; absent from [S119]) | Annotate ▸ Dimensions panel | `Select Dimension` → `Specify new location for dimension text or [Left/Right/Center/Home/Angle]` | Moves/rotates dimension text and relocates the dimension line; dimension and extension lines adjust. Left/Right/Center apply to linear, radius and diameter dimensions. `Home` restores default position; `Angle` rotates text about its centre (0 = default). [S94] | P1 |
| **TEXTEDIT** | `TEDIT` | Double-click text/dimension; Annotate ▸ Text | `Select an annotation object` → in-place editor; options `Undo`, `Mode` (`Single`/`Multiple`, `TEXTEDITMODE`) | Edits single-line text, multiline text, or dimension text in place. [S95] [S119] | P0 |
| **DDEDIT** | `ED` | Command line / legacy double-click editor | `Select an annotation object` or `[Undo/EXit]` | Predecessor of TEXTEDIT; edits single-line text, dimension text, attribute definitions and feature control frames. [S119] | P2 (alias kept for ED) |
| **SCALETEXT** | none listed | Annotate ▸ Text panel (expanded) ▸ Scale Text | `Select objects` → `Base point option for scaling` → `New model height` / `Paper height` / `Match object` / `Scale factor` (`Reference`) | Scales text/mtext/attributes **without changing locations**; base point option is applied individually to each object and does not move the insertion point relative to the text. New model height only for non-annotative; paper height only for annotative; `Match object` only like-for-like. [S96] | P1 |
| **JUSTIFYTEXT** | none listed | Annotate ▸ Text panel (expanded) ▸ Justify | `Select objects` → `Enter a justification option` | Changes the justification/attachment point of text, mtext, leader text, attributes **without moving the text**. Options: Left, Align, Fit, Center, Middle, Right, TL, TC, TR, ML, MC, MR, BL, BC, BR (Align/Fit/Left ≡ BL for mtext). [S97] | P1 |
| **MLEADEREDIT** | `MLE` | Annotate ▸ Leaders panel ▸ Add/Remove Leader | `Select a multileader` → `Specify leader arrowhead location` / `Add leader` / `Remove leader` | Adds or removes leader lines on a multileader; side depends on cursor position. [S98] | P2 |
| **UNDO** | none | Quick Access ▸ Undo; Ctrl+Z | `Enter the number of operations to undo` or `Auto`, `Control` (All/None/One/Combine/Layer), `Begin`/`End`, `Mark`/`Back` | Reverses commands step by step and echoes the command/sysvar stepped past. `Mark`/`Back` return to a bookmark; `Begin`/`End` group actions into one undo step; `Control` limits or disables undo. No effect on open/save/display/plot-type operations. [S99] [S103] | P0 |
| **U** | (command `U`) | Command line | — | Reverses the single most recent operation; equivalent to `undo 1`; repeat for more. Changes to modes or transparent commands made during a command are undone with it. [S100] [S103] | P0 |
| **REDO** | none | Quick Access ▸ Redo; Ctrl+Y | — | Reverses one immediately preceding `U`/`UNDO`; must immediately follow it. [S101] | P0 |
| **MREDO** | none listed (some PGPs use `MR`) | Command line | `Enter action [Number/All/Last]` | Reverses several previous `UNDO`/`U` actions: count, `All`, or `Last`. [S102] | P1 |
| **OOPS** | none | Command line | — | Restores the objects erased by the **last ERASE** (also useful after BLOCK/WBLOCK that erased sources). Single level only; cannot restore objects on a purged layer. [S104] | P1 |
| **FLATTEN** | none | Express Tools (not LT) | Select objects → Enter → remove hidden lines? Y/N | Express Tool; projects selected objects onto the current viewing plane (XY in plan view) and forces thickness/elevation to 0, retaining layers, linetypes, colours and object types where possible. Needs Express Tools loaded; hatch layers are best turned off first. [S105] [S106] | SKIP |

---

## 4. Associativity and consequence rules

### 4.1 What updates automatically, what breaks

| Relationship | Controlled by | Default | Updates when… | Breaks / loses associativity when… | Priority for Scarpa |
|---|---|---|---|---|---|
| Associative hatch | `HPASSOC`; hatch/dialog *Associate* toggle | **1** (on) | Boundary objects are modified (moved, trimmed, stretched, edited) | Hatch is non-associative; `HATCHEDIT Disassociate`; boundary defined with **individual objects** then a FILLET/CHAMFER is added (associativity removed); boundary built from a polyline keeps associativity through fillet/chamfer. [S68] [S70] [S112] [S113] | P0 |
| Associative dimension | `DIMASSOC` | **2** (associative; 0 exploded, 1 non-associative) | Geometry's association points move → dimension location, orientation and measured value update | Geometry deleted → partially associative ("Dimension disassociated" / "Dimension extension disassociated"); dimension snapped to another dimension cannot be associative; `DIMDISASSOCIATE`; `EXPLODE`; `DIMASSOC=1`; partially associative can be fixed with `DIMREASSOCIATE`. [S107]–[S110] | P0 |
| Associative (multileader) | — | — | Leader can be associative with geometry | — | P2 |
| Associative array | `ARRAYASSOCIATIVITY`; ARRAY *Associative* option | **1** (on) | Array properties (count, spacing, angle), source items or replaced items edited via grips, Properties palette, `ARRAYEDIT` | Non-associative array (or `ARRAYASSOCIATIVITY=0`); `EXPLODE` turns the array into independent copies. [S56] [S57] [S111] | P1 |
| Annotation monitor | `ANNOMONITOR` | on | — | Badges dimensions that have become disassociated (when on). Off by default in the sense that no indicator is shown unless enabled; verify via Properties/LIST. [S109] | P2 |

### 4.2 Command-specific consequence rules

| Rule | Detail | Source |
|---|---|---|
| FILLET `Trim` mode | `Trim`: selected objects/lines are trimmed or extended to the arc endpoints. `No Trim`: objects left intact and the arc is added. Stored in `TRIMMODE` (shared with CHAMFER). | [S68] |
| FILLET radius persistence | Changing `Radius` affects subsequent fillets only; existing fillets unchanged. Radius 0 produces a sharp intersection (no arc). | [S68] [S69] |
| FILLET layer rule | Same layer → arc created on that layer; different layers → arc created on the current layer. | [S68] |
| FILLET polyline rule | Filleting start and end segments of an open polyline closes it; a vertex arc between two straight segments is removed and replaced; too-short segments are not modified. | [S69] [S68] |
| CHAMFER layer rule | Same as FILLET: same layer → chamfer line on that layer, else current layer. | [S70] |
| CHAMFER trim rule | With `Trim`, if the selected objects do not reach the chamfer line, they are extended or trimmed before the chamfer line is added. | [S70] |
| TRIM ↔ EXTEND | Holding Shift in TRIM extends; holding Shift in EXTEND trims. `EDGEMODE` (Edge option) decides whether cutting/boundary edges are extrapolated. | [S65] [S66] [S67] |
| TRIM cutting edge participation | An object can be both a cutting edge and the object trimmed (e.g. a circle trimming lines while also being trimmed). | [S65] [S67] |
| TRIM effect on polylines | Wide polylines trim/extend at the centreline, ends squared off; tapered end continues its taper or collapses to width 0. Trimming a spline-fit polyline removes curve-fit data. | [S67] |
| EXTEND effect on splines | Shape of the original portion preserved; extended portion is linear and tangent to the end; adds a control-frame vertex. | [S67] |
| OFFSET layer option | `Layer` = Current (new objects go on current layer) or Source (same layer as the object offset). Default shown in prompt transcripts is `Layer=Source`. | [S61] [S128] |
| OFFSET erase option | `Erase` = yes deletes the source object after the offset is created. | [S61] |
| OFFSET corner gaps | `OFFSETGAPTYPE` sharp/fillet/chamfer; only value 1 (fillet) keeps a true uniform distance at corners. | [S63] |
| JOIN inheritance | Objects picked after the source inherit the **source object's** properties. | [S77] |
| JOIN arc direction | Arcs with the same centre/radius are joined counter-clockwise starting from the source arc; gaps allowed; a complete circle can result. | [S75] [S77] |
| BREAK circle direction | Circle cut between first and second break point becomes an arc; the removed piece runs counter-clockwise from first to second point. | [S73] |
| EXPLODE one level | Block inside block or polyline inside block exposes the outer compound object only; explode again for the contents. | [S53] |
| Copy/move with snaps | MOVE/COPY use object snaps, grid snaps, ortho/polar tracking and typed coordinates; snap-to-geometry is how exact distances are achieved (base point on an endpoint/intersection, second point on another snap). Enter at the second prompt uses the base point as a relative displacement. | [S44] [S45] [S29] |
| Move/copy and associative dims | Moving geometry that an associative dimension measures updates the dimension (by definition of `DIMASSOC=2`); non-associative dimensions do not change. | [S107] [S108] |
| MIRROR text | Text is not reversed unless `MIRRTEXT=1`. | [S48] |
| SCALE and annotation | Annotative objects scale **position** relative to the base point but keep their size; non-annotative geometry scales fully. | [S47] |
| STRETCH selection requirement | Only crossing-type selections (crossing window, crossing polygon, crossing lasso) make sense; a window or individual pick moves the object wholly. | [S49] [S50] |
| Properties palette multi-edit | Applies the changed property to all selected objects; only common properties are shown; capped by `PROPOBJLIMIT`. | [S86] [S89] |
| MATCHPROP scope | Copies object properties, not geometry or text content; `Settings` limits which properties are copied. | [S84] |
| UNDO grouping | Pan/zoom consecutive operations combine into one undo step by default; `UNDO Begin/End` groups arbitrary sequences. | [S99] |

### 4.3 EXPLODE results (what "explode" means per object)

| Object | Result | Source |
|---|---|---|
| 2D polyline | Discards width/tangent info; wide polylines yield lines/arcs along the centreline. | [S53] |
| 3D polyline | Line segments; linetype applied to each segment. | [S53] |
| Block (uniform scale) | One nesting level removed; component objects exposed. | [S53] |
| Block with attributes | Attribute **values deleted**; attribute definitions redisplayed. | [S53] |
| Non-uniformly scaled block | May produce unexpected objects; objects that cannot be exploded are gathered in an anonymous `*E…` block; if nothing can be exploded, the block is not exploded (BODY/3D solid/region not explodable in that case). | [S53] |
| Xref / MINSERT block | Cannot be exploded. | [S53] |
| Associative array | Copies of the original objects (array is no longer associative). | [S53] |
| Dimension | Separate lines, arcs, arrowheads and text (same as `DIMASSOC=0`). | [S53] [S108] |
| Multiline text (MTEXT) | Text objects (one per line). | [S53] |
| Hatch | Pattern geometry (no longer a hatch); no longer associative. | [S53] |
| Arc / circle in non-uniformly scaled block | Elliptical arc / ellipse. | [S53] |
| Region | Lines, arcs or splines. | [S53] |
| Leader / multileader | Lines, splines, solids (arrowheads), block inserts, mtext or tolerance objects. | [S53] |
| Annotative object | Current scale representation only; result is no longer annotative; other representations removed. | [S53] |

---

## 5. Exactness and edge cases

| # | Case | AutoCAD behaviour (documented) | Rule / consequence for Scarpa | Source |
|---|---|---|---|---|
| 1 | TRIM pick where more than one trim result is possible | "If more than one trim result is possible, the location of the first selection point determines the result." | Keep the side of the pick point bounded by the **nearest** cutting intersection along the target; trim is a function of (target, cut set, pick point). | [S65] |
| 2 | TRIM crossing selection is ambiguous | TRIM resolves it by following the rectangular crossing window **clockwise from the first point** to the first object encountered. | Deterministic tie-break must be specified in our trim contract if a crossing box is ever accepted as a trim gesture; until then expose only single-target `trim` with explicit pick point (as in v0 `trim PLAN TARGET CUTTER PICK`). | [S65] |
| 3 | TRIM quick mode on an object with no cutting edge crossing it | The selected object **is deleted** instead. | Never silently delete a target in Scarpa; a trim that cannot cut must refuse with a typed error, not delete. | [S65] |
| 4 | TRIM at tangency / where the cut meets the target at an endpoint | Doc silent on the exact classification; trimming an object only at its endpoint removes nothing or the whole object depending on geometry. | Refuse zero-length results: if the retained piece has zero length, report a typed refusal instead of materialising a degenerate entity. | doc silent |
| 5 | TRIM against collinear overlapping geometry | Doc silent. | Treat collinear overlap endpoints as cut points; refuse if the retained interval is ambiguous. | doc silent |
| 6 | TRIM on hatches with `Edge=Extend` | Gaps in trim boundaries will not be bridged when trimming hatches, even with a correct gap tolerance. | If hatch trimming is built, disallow extrapolated cutting edges for hatch boundaries. | [S65] |
| 7 | TRIM/EXTEND with Z mismatch or closed polyline | "Does not intersect with the cutting edge" is commonly caused by different Z values or a closed polyline; solution is flattening to Z=0 or exploding. | Our model is 2D at Z=0; import must normalise Z (see §6, FLATTEN) so this class of failure does not exist. | [S118] |
| 8 | FILLET radius larger than segments allow | Fillets between selected objects fail to insert when the segments are too short; in a polyline those segments are left unmodified. | Validate radius ≤ available tangent length; refuse with typed reason "fillet does not fit" rather than produce a partial arc. | [S68] [S69] |
| 9 | FILLET two parallel lines | A tangent arc is created; **current radius is ignored** and adjusted to the distance between the two lines (radius = half the perpendicular distance). First object must be a line or ray; second can be line, ray or xline; must be coplanar. | Support as a special case: parallel line pair → semicircular tangent arc of radius d/2 on the side selected. | [S69] [S116] |
| 10 | FILLET between line and circle | The **circle is not trimmed**; the fillet arc meets the circle smoothly. | Tangency solver must handle line–circle and circle–circle; circle remains whole. | [S68] |
| 11 | FILLET/CHAMFER with Shift on second pick | Temporary radius/value of 0: objects are trimmed or extended to a sharp corner. | Shift-override is a P1 UX nicety; radius-0 mode is P0. | [S68] [S70] |
| 12 | FILLET/CHAMFER where to put the arc/bevel | Determined by the points picked to select the objects — "always select an object closest to where you want the endpoints to be drawn" (direction and length of arc; selection side determines which quadrant/solution). | The pick point on each object is an input to the solver, not a convenience: different picks on the same pair can give different tangent solutions. | [S68] [S69] |
| 13 | CHAMFER parallel lines | Rejected ("lines are parallel"); use FILLET for a tangent arc. | Refuse chamfer on parallel lines; direct the user to fillet. | [S116] |
| 14 | CHAMFER both distances zero | Selected objects are extended or trimmed so they intersect. | Equivalent to FILLET radius 0. | [S70] |
| 15 | OFFSET polyline with overlapping/self-intersecting segments | "Cannot offset that object." Causes listed: polyline with overlapping segments, or spline exported with multiple vertices by third-party tools; fix with OVERKILL, grip editing, EXPLODE, or spline→polyline. | Detect self-overlap and refuse with a typed error; offer OVERKILL-style cleanup as the remediation. | [S64] |
| 16 | OFFSET distance too large for the curve | Splines and polylines are trimmed automatically when the offset distance is larger than can otherwise be accommodated; polyline segments can be trimmed, deleted, or extended to fill gaps. | Offset must return possibly-multiple/trimmed output or a refusal; never assume a 1:1 vertex correspondence. | [S62] |
| 17 | OFFSET `Through` near a polyline corner | Doc advises specifying the through point near the **midpoint of a segment**, not near a corner, for best results. | Snap the through-point derivation to the nearest segment's midpoint projection, or document the restriction in UI. | [S61] |
| 18 | OFFSETGAPTYPE chamfer (2) | Chamfer is accurate only at the point perpendicular to the corner of the original object; not a uniform distance. | Warn in UI/tooltip; prefer 0 or 1 for wall offsets. | [S63] [S129] |
| 19 | JOIN lines that are not collinear or not touching | Ignored; JOIN only extends collinear lines and closes gaps between collinear lines. Polylines must be contiguous and coplanar. | Join must be grouped by (type, collinearity/endpoint incidence); silently ignoring non-joinable objects is AutoCAD's behaviour, but Scarpa should report "n joined, m ignored". | [S75] [S77] |
| 20 | JOIN arcs into a full circle | Multiple-arc join can produce a circle; single-arc `Close` converts an arc to a circle; you cannot join multiple arcs to create a closed circle via the source-object route. | Result type depends on closure delta (2π). | [S75] [S77] |
| 21 | JOIN closed objects / xlines / rays | Cannot be joined. | Refuse with a typed reason. | [S75] |
| 22 | BREAK with second point off the object | Nearest point on the object is used; to remove one end of a line/arc/polyline, the second point must lie **beyond** that end. | Project both points; if second point is beyond an endpoint, truncation (not a two-piece split) is the result. | [S73] |
| 23 | BREAK on a circle | Converts circle to an arc by removing the piece counter-clockwise from first to second point. | Orientation matters: removal interval is CCW from p1 to p2. | [S73] |
| 24 | BREAKATPOINT on closed objects | Valid for lines, arcs, open polylines; closed objects such as circles cannot be broken at a single point. | Refuse on closed entities. | [S74] |
| 25 | BREAK with `@` (zero gap) | Splits at one point, leaving two abutting objects, equivalent to BREAKATPOINT. | `split` primitive must allow coincident endpoints without losing incidence. | [S73] [S76] |
| 26 | LENGTHEN on closed objects | No effect. Acts on the endpoint closest to the pick point. | Refuse or no-op with message on closed polylines/circles. | [S72] |
| 27 | STRETCH on circles, ellipses, blocks | Cannot be stretched; fully enclosed or individually picked objects are moved rather than stretched. | A rectangle-building tool may want "stretch wall run" semantics; in Scarpa, STRETCH applies only to vertex-bearing entities (lines, polylines, arcs, text anchor if desired) and refuses circles/ellipses/blocks. | [S49] |
| 28 | OVERKILL zero-length geometry | Overlapping and zero-length polyline segments are deleted; duplicate lines/arcs deleted; arcs over circles deleted; partial overlaps combined. | Use as the cleanup pass for sensed/imported linework, but keep it explicit and previewable; note QSELECT/associativity interactions below. | [S81] [S83] |
| 29 | HATCH with self-intersecting/overlapping boundary | A closed boundary may not be found, or an incorrect/overlapping hatch region is produced; ensure geometry has no overlapping areas and adjust island detection. | Reject self-intersecting hatch boundaries with a typed error and show the offending node/overlap. | [S115] [S92] |
| 30 | QSELECT semantics | Applies to entire drawing or current selection; with *Append* the filter runs over the entire drawing; `Wildcard Match` only on editable text fields; does not select/count nested blocks or blocks nested in associative arrays. | Mirror the dialog's fields 1:1; document exclusions. | [S22] [S21] [S56] |
| 31 | Previous selection set invalidation | Previous is cleared by operations that delete objects and ignored if spaces are switched. | Tie "Previous selection" to a plan revision counter; invalidate on any commit that deletes an entity. | [S1] |
| 32 | Selection of objects on frozen/locked layers | `All` excludes objects on frozen or locked layers; locks prevent selection; grips are not shown on locked layers. | Locked layers are the plan's "do not touch reference" mechanism; ensure no modify command bypasses it. | [S1] [S30] |
| 33 | EXPLODE block with attributes | Attribute values are deleted; definitions redisplayed. | Never explode a block carrying attribute data without confirming loss (or refuse). | [S53] |
| 34 | EXPLODE non-uniform block | Anonymous `*E…` block for non-explodable contents; may not explode at all. | Refuse if any member is non-explodable; report which. | [S53] |
| 35 | FILLET/CHAMFER over a hatch boundary made of individual objects | Associativity of the hatch is removed; if the boundary was a polyline, associativity is maintained. | Store hatch boundary as a single closed polyline (or boundary entity ids) and prefer polyline boundaries so fillets keep the hatch associative. | [S68] [S70] |
| 36 | Moving/copying with snaps and dynamic input | Coordinates, grid snaps, object snaps; dynamic input makes relative coordinates default (`@` needed only when it is off). | Snap candidates are an exact geometric service; MOVE/COPY must record the resolved displacement vector, not the cursor pixels. | [S44] [S45] |

---

## 6. Priority summary and the minimal set to ship first

### 6.1 Priority roll-up

| Tier | Selection | Grips | Commands |
|---|---|---|---|
| **P0** | Pick + pickbox; implied Window (L→R) and Crossing (R→L) with blue/green fill and opacity; explicit W/C/Box; All / Ctrl+A; Add/Remove incl. Shift-remove; noun-verb (`PICKFIRST`) and verb-noun; Enter/Space/right-click accept; Esc cancel; QSELECT; SELECTSIMILAR; select-by-layer via QSELECT; `P` Previous. | Stretch → Move → Rotate → Scale; Copy option in every mode; base point; multi-grip (Shift); dynamic grip menu (hover); grip colours/size; no grips on locked layers. | MOVE, COPY, ROTATE, SCALE, MIRROR, STRETCH, ERASE, EXPLODE, OFFSET, TRIM, EXTEND, FILLET (R=0 and R>0), JOIN, BREAK, ARRAY (rect + polar), MATCHPROP, PROPERTIES, HATCHEDIT (properties + associativity), TEXTEDIT, UNDO, U, REDO. |
| **P1** | Fence; lasso (window/crossing/fence, Space cycles); selection preview + range; selection cycling + Shift+Space; `SELECT` command and `P`; grip mirror mode; MA/CO one-command variants. | Mirror mode; base-point change; Ctrl-cycling; Ctrl snap repeats; multi-functional grip options per entity (line/polyline/arc/hatch/dim). | CHAMFER, LENGTHEN, BREAKATPOINT, ALIGN, OVERKILL, OOPS, PEDIT (join/width/reverse/open-close), SCALETEXT, JUSTIFYTEXT, DIMEDIT, DIMTEDIT, ARRAYEDIT (basic), MREDO, HATCHEDIT boundary add/remove (light). |
| **P2** | WPolygon/CPolygon; `Last`; `Single`; `Multiple`; FILTER; SELECTCOUNT; GROUPs. | Grip contour, hover, dyn colour, grip tips; window-selection of grips is not supported in AutoCAD either. | BLEND, SPLINEDIT, CHANGE, DDEDIT (keep `ED` alias), MLEADEREDIT, FILTER, full PEDIT vertex editing, path arrays, QSELECT wildcards beyond text. |
| **SKIP** | Subobject selection (3D), xref selection filters. | Dynamic-block custom grips. | ARRAYCLASSIC, FLATTEN, 3D options of TRIM/EXTEND/FILLET/CHAMFER/ALIGN/JOIN (3D polyline, non-coplanar), XPLODE, MINSERT. |

### 6.2 The minimal modify/selection surface to ship first

**Selection (must ship):** pick with pickbox; implied window/crossing with the blue/green translucent marquee; explicit `W`/`C`/`BOX`; fence; `All`/Ctrl+A; Add/Remove with Shift-remove; `P` Previous; `QSELECT` (by type, layer, and core properties) and `SELECTSIMILAR`; selection preview and cycling; noun-verb and verb-noun; Enter/Space/right-click to finish selection; Esc to cancel.

**Grips (must ship):** grips on selected objects with hot/hover/unselected colours; Stretch → Move → Rotate → Scale (→ Mirror in P1) cycling on Space/Enter; Copy within any mode; base point; multi-grip with Shift; dynamic grip menu on hover for line/polyline/arc/hatch/dimension; midpoint grips on polylines.

**Commands (must ship: 20 P0 commands, then 3 P1 riders that are cheap and complete the story):**

1. `MOVE` (`M`) — base point → second point; first point as displacement on Enter. [S44]
2. `COPY` (`CO`, `CP`) — multiple copies; linear `Array` option. [S45]
3. `ROTATE` (`RO`) — angle, `Copy`, `Reference`. [S46]
4. `SCALE` (`SC`) — factor, `Copy`, `Reference`. [S47]
5. `MIRROR` (`MI`) — mirror line, keep/erase source, `MIRRTEXT` default off. [S48]
6. `STRETCH` (`S`) — crossing selection only; vertices inside move; enclosed objects move. [S49]
7. `ERASE` (`E`, Delete) — removes the selection without using the clipboard. [S52]
8. `EXPLODE` (`X`) — one level; polyline, block, associative array, dimension, hatch. [S53]
9. `OFFSET` (`O`) — distance/Through, Erase, Layer, Multiple, Undo; `OFFSETGAPTYPE`. [S61]
10. `TRIM` (`TR`) — Quick mode default, Shift=Extend, pick-point decides the kept side, refuses rather than deletes. [S65]
11. `EXTEND` (`EX`) — Quick mode, Shift=Trim, Edge extrapolation off by default. [S66]
12. `FILLET` (`F`) — radius 0 and radius >0, Trim/No Trim, Multiple, Polyline, parallel-line arc, line–circle tangent. [S68]
13. `JOIN` (`J`) — collinear lines with gaps, contiguous polylines/arcs, arc→circle close. [S75]
14. `BREAK` (`BR`) — two-point gap, `@` zero-gap split, circle→arc CCW. [S73]
15. `ARRAY` (`AR`) — Rectangular and Polar, associative by default; `ARRAYASSOCIATIVITY`. [S54]–[S58]
16. `MATCHPROP` (`MA`) — layer/colour/linetype/lineweight paint with Settings. [S84]
17. `PROPERTIES` (`PR`/`MO`/`CH`, Ctrl+1) — common-property multi-edit, `PROPOBJLIMIT`, typing/layer/colour/linetype/coordinates. [S86]
18. `HATCHEDIT` (`HE`) — pattern/scale/angle/layer/associativity toggle; keep associative hatch updated on boundary edits. [S90]
19. `TEXTEDIT` (`TEDIT`) — in-place edit of text/mtext/dimension text. [S95]
20. `UNDO` / `U` / `REDO` — Ctrl+Z / Ctrl+Y, command-line `U`, multiple undo, `UNDO Begin/End` grouping. [S99]–[S103]

**P1 riders worth pulling into the first drop (3):**

21. `OOPS` — one-level restore of the last erase; high trust value for almost no code. [S104]
22. `BREAKATPOINT` — split at a projected point with no gap; completes the BREAK story. [S74]
23. `OVERKILL` — cleanup pass for imported/sensed duplicate, overlapping and zero-length linework. [S81]

Everything else is deferred with the priorities in §6.1: CHAMFER, LENGTHEN, ALIGN, PEDIT, SCALETEXT/JUSTIFYTEXT, DIMEDIT/DIMTEDIT (P1); BLEND, SPLINEDIT, MLEADEREDIT, CHANGE, ARRAYEDIT, path arrays, grip mirror mode and full PEDIT vertex editing (P2); ARRAYCLASSIC and FLATTEN are not built (SKIP). FLATTEN is skipped because the plan model is 2D by contract (`scarpa.plan/1` has no Z): Z-normalisation belongs to import/sensing, not to a user command. ARRAYCLASSIC is skipped because the modern associative ARRAY strictly supersedes it for plan work.

---

## 7. UI affordances that must be copied

| Affordance | AutoCAD reference behaviour | What Scarpa must copy | Source |
|---|---|---|---|
| Grips as direct handles | Small squares on selected objects; square at line ends and midpoint; polyline midpoints with `GRIPS=2`. | Selected entities show grips at endpoints/vertices/midpoints/centres; unselected grip colour 150, hot grip 12, size 5 DIP; hover highlight. | [S31] [S33] [S34] [S37] |
| Grip mode cycling | Default Stretch; Space or Enter cycles Stretch → Move → Rotate → Scale → Mirror; prompt names the mode; Esc cancels. | Copy the cycle order and the Space/Enter gesture + a visible prompt/badge; add cursor badges for Move/Rotate/Scale. | [S31] |
| Copy inside grip modes | Type `C` in any mode; pick multiple destinations; copies come from the original; Ctrl snaps repeats. | `C` (or Copy chip) inside any grip mode, multi-copy from original. | [S31] |
| Base point change | `B` in any grip mode, or right-click ▸ Base Point. | `B` and context-menu entry. | [S31] |
| Multi-grip | Shift-select several grips before dragging; geometry between selected grips preserved. | Shift-click multiple grips; drag edits all selected grips as one rigid segment. | [S30] [S31] |
| Dynamic grip menu | Hover a multifunctional grip → menu of valid options for that grip; Ctrl cycles options; `GRIPMULTIFUNCTIONAL=3`. | Hover menu for line endpoints/midpoints, polyline vertices/segments, arcs, hatch control grip, dimension text grip. | [S31] [S32] [S29] |
| Marquee colours | Window: blue translucent fill (ACI 150, 25 % opacity); crossing: green translucent fill (ACI 100, 25 % opacity); crossing is dashed/differentiated; `SELECTIONAREA` on. | Left→right blue "window" (enclose only), right→left green "crossing" (touch or enclose), both translucent at 25 %; lasso takes the current mode's colour. | [S16]–[S19] [S29] [S4] |
| Lasso modes | Window/crossing/fence lasso; Space cycles while dragging; fence lasso crosses. | P1: lasso with Space-cycled mode and mode label on the prompt. | [S4] |
| Pickbox + preview | Square target replacing crosshairs; hover highlights selectable object; `PICKBOX=3`; preview on idle and during prompts (`SELECTIONPREVIEW=3`). | Hover highlight in pickbox range; configurable pickbox size; hover pre-highlight separate from selected highlight. | [S1] [S10] [S13] |
| Overlap cycling | Shifting+Space cycles overlapping candidates; optional Selection list box with badge on hover (`SELECTIONCYCLING=2`); Ctrl+W toggles. | P1: badge + candidate list when multiple entities lie under the pickbox; Shift+Space stepping with preview. | [S12] [S120] [S121] |
| Shift-remove | Shift-click or Shift-drag removes from the set; releasing Shift returns to adding. | Copy exactly, working both at the prompt and in pre-selection. | [S3] [S4] |
| Prompt vocabulary | `Select objects:`, `Specify base point or [Displacement] <Displacement>:`, `Specify second point or [Array] <use first point as displacement>:`, `Specify offset distance or [Through/Erase/Layer] <…>:`, `Select object to trim or shift-select to extend or […]`, `Specify rotation angle or [Copy/Reference]`, `Select object to offset or [Exit/Undo] <Exit>`. | Reuse the same option names and bracketed-option grammar, with capitalised shortcut letters; keep `<…>` defaults and Enter accepts default. | [S1] [S44] [S45] [S61] [S65] |
| Right-click / Enter / Space | Enter, Space or right-click ends object selection; Enter/Space accepts prompt; empty-line Enter or right-click repeats last command; `SHORTCUTMENU=0` makes right-click pure Enter; time-sensitive right-click quick=Enter, hold=menu. | Enter and Space both accept; right-click accepts at prompts (with optional hold-for-menu); empty Enter repeats last command; Esc cancels. | [S29] [S26] [S27] [S31] |
| Verb-noun and noun-verb | `PICKFIRST=1`: select first then command skips `Select objects:`; verb first also works. | Both paths converge on the same command pipeline; preselection visible before running. | [S5] [S7] |
| Option defaults in prompts | Angle brackets show the current default (e.g. `<Through>`, `<Exit>`, `<N>` for Erase source objects); Enter accepts it. | Show current radius, offset distance, trim mode and copy mode as the default in the prompt. | [S61] [S48] [S65] |
| Selection feedback | Objects highlight (glow or dashed, `SELECTIONEFFECT`); selection area is visible; `Previous` retrieves last set. | Highlight immediately; keep a persistent "selection set" chip with count and a `P` recall. | [S15] [S1] |
| Contextual right-click menu | Shortcut menus repeat last command, cancel, list recent input, cut/copy/paste, show command options, undo; modes for default/edit/command states. | P1: right-click during a command shows that command's options (matching the bracketed list); Esc/Undo entries. | [S28] [S27] |
| Properties palette | Ctrl+1; common properties only for multi-selection; apply edits to the whole selection; Quick Select button; Palette-object limit. | Docked side panel with multi-select common properties and type-appropriate fields; QSELECT launcher; undoable edits. | [S86] [S87] [S89] |

---

## 8. Sources

All URLs checked December 2026. Every `help.autodesk.com` page below resolved (HTTP 200); `www.autodesk.com` blog/support pages are live but return 403 to command-line clients that do not present a browser user agent.

**Selection**

- **S1** — SELECT (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-0DD5DA73-9DC5-4424-8FED-7BBE3BE52A4D.htm
- **S2** — About Selecting Objects Individually, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-0BDFD1F5-90EA-4224-B338-9E6961AA9596.htm
- **S3** — About Selecting Multiple Objects, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-531FB60D-833B-4813-927A-42275CF6777D.htm
- **S4** — Window, Fence, Lasso, and More (Have You Tried), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-D0D5C0C3-F092-448A-8E81-D38F27094639.htm
- **S5** — Selection Tab (Options Dialog Box), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DD2A36B6-1196-4205-9A07-32056292F0B5.htm
- **S6** — PICKADD (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-47C2A568-30EE-4F07-916F-884CDE25CBCA.htm
- **S7** — PICKFIRST (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-258E01D5-83E8-40EB-9662-78C626A60844.htm
- **S8** — PICKAUTO (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-7BAAA374-8409-4296-B520-C5355941C836.htm
- **S9** — PICKDRAG (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-46CBF4EF-E210-447D-AE6E-793249551640.htm
- **S10** — PICKBOX (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-363698CF-C3DC-4770-81EF-CB09D86B3D3A.htm
- **S11** — PICKSTYLE (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0F1D2321-E474-48AA-9179-98F17CCCA239.htm
- **S12** — SELECTIONCYCLING (System Variable), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-08FA6975-49A7-4029-A3F3-ABDA3B2A7122.htm
- **S13** — SELECTIONPREVIEW (System Variable), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-77B3B59F-95E5-4F8A-85E2-D9411D712AF0.htm
- **S14** — PREVIEWFILTER (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-9B75C028-6429-4FC0-9EC6-72C21E29A5D8.htm
- **S15** — SELECTIONEFFECT (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-E3D7841C-87EB-4F5C-86C7-213FF9469BA8.htm
- **S16** — SELECTIONAREA (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-78E758D3-4953-44DB-BC11-D11BF9718C7E.htm
- **S17** — CROSSINGAREACOLOR (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-64DE9794-60FC-45E6-B117-F32BB4EADC94.htm
- **S18** — WINDOWAREACOLOR (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-67BDB659-F4F4-407F-9746-3861C4CD92A2.htm
- **S19** — SELECTIONAREAOPACITY (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-02C900C5-D8AA-4E2F-BC28-4FE194031711.htm
- **S20** — Commands for Selecting Objects, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-63C4EB0E-8D31-4DD2-92DC-F1B88C49AD57.htm
- **S21** — QSELECT (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-40893D34-ADBE-406A-8993-9035F2771F1D.htm
- **S22** — Quick Select Dialog Box, AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-84E1116E-DEAE-4A0B-9364-F61DACF5C300.htm
- **S23** — SELECTSIMILAR (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C160A9C9-1287-4111-8D27-05AFBAA7C29F.htm
- **S24** — Select Similar Settings Dialog Box, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-AECF8059-5938-47B6-9BA6-ACF2E6B75EEA.htm
- **S25** — About Selecting Objects Based on Shared Properties, AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-FBBA809F-9BD4-4A34-B671-0B8A920B18A4.htm
- **S26** — Right-Click Customization Dialog Box, AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-7C6AE349-DDF0-40DF-9D1E-FA9702BE88BB.htm
- **S27** — SHORTCUTMENU (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-27079CDD-85E0-4883-A961-82C8FC5C7F46.htm
- **S28** — Shortcut Keys Reference (AutoCAD Customization), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Customization/files/GUID-B6A9C126-230D-47F5-8973-464BC80E3736.htm
- **S29** — AutoCAD Foundations: 7. Select, Modify, and Duplicate Objects, AutoCAD 2025: https://help.autodesk.com/view/ACD/2025/ENU?guid=ACD_FOUNDATIONS_MAIN7

**Grips**

- **S30** — About Editing with Grips, AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-01DE459C-21A7-4E92-A1D6-E2C36CD89F0C.htm
- **S31** — Just Grip It! (Have You Tried), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-BBEA1F71-EB16-4D49-80D9-970A6909F508.htm
- **S32** — GRIPMULTIFUNCTIONAL (System Variable), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A88576CB-7CDD-4DC4-819C-EA0F892E72CB.htm
- **S33** — GRIPS (System Variable), AutoCAD 2023: https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-97AD30F3-A1A3-4027-91B7-49008841A447.htm
- **S34** — GRIPSIZE (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-5F355F5F-0DDE-49B4-B253-C6BA717BAF8B.htm
- **S35** — GRIPOBJLIMIT (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-705F3A42-4A2F-4B5C-A2A6-0CF8949B8ED5.htm
- **S36** — GRIPBLOCK (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-325AE351-DEC3-41E9-BC9D-22A08D805261.htm
- **S37** — GRIPHOT (System Variable), AutoCAD 2026 (LT): https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT/files/GUID-96ABB239-7C6F-431B-BB37-672123472EC8.htm
- **S38** — GRIPHOVER (System Variable), AutoCAD 2026 (LT): https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT/files/GUID-9CC870B5-A4B9-41E3-9B0B-B9566530587B.htm
- **S39** — GRIPCONTOUR (System Variable), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2523202B-F6EB-4AA6-AF05-2E3931C4C12D.htm
- **S40** — GRIPDYNCOLOR (System Variable), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-1BA695E9-20BB-4BBA-A307-A51F6A4046AE.htm
- **S41** — GRIPTIPS (System Variable), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-8ADD9045-DD1B-416E-92E4-839C6FADC109.htm
- **S42** — How to enable and disable the grip menu in AutoCAD products (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Grip-menu-is-not-displayed-when-selecting-a-grip-on-a-spline-object-in-AutoCAD.html
- **S43** — You're in Control With Selection Cycling in AutoCAD: Tuesday Tips With Frank (Autodesk blog): https://www.autodesk.com/blogs/autocad/selection-cycling-autocad-tuesday-tips-frank

**Modify commands**

- **S44** — MOVE (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-47CE7325-84C0-4414-80A3-29DC98392709.htm
- **S45** — COPY (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-1CF9287F-06E8-4D03-8377-2E130862FE02.htm
- **S46** — ROTATE (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1C265537-FBAC-48D5-B448-B72E777071E5.htm
- **S47** — SCALE (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-D4E17E51-5000-4AB6-8D6A-6D2AB4863C75.htm
- **S48** — MIRROR (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-595277C8-9B87-4CFB-A3AF-769537A22F3D.htm
- **S49** — STRETCH (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F000A502-D39E-4D31-A8E2-4A626473FB72.htm
- **S50** — The Stretch and Lengthen Commands (Have You Tried), AutoCAD 2024: https://help.autodesk.com/view/ACD/2024/ENU/index.html?guid=GUID-19FDC9E4-049E-40BA-AB6D-58A4C2557570
- **S51** — ALIGN (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-D0FA10D5-76EE-4B80-A285-43C7F39916DB.htm
- **S52** — ERASE (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-040C580C-63A2-4C98-9964-4573EF8C9514.htm
- **S53** — EXPLODE (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-E98BCEF4-DED6-48A6-87EB-10FE87188083.htm
- **S54** — ARRAY (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-E23F6125-E5E9-4645-9615-23717902C33B.htm
- **S55** — ARRAY (Command), AutoCAD Web Help: https://help.autodesk.com/cloudhelp/ENU/AutoCAD-Web-Help/files/List-Commands/ARRAY_COMMAND.html
- **S56** — About Arrays, AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-07CB282A-2C71-46FE-937F-BC3DFB2C068B.htm
- **S57** — ARRAYASSOCIATIVITY (System Variable), AutoCAD 2027 (LT): https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-LT/files/GUID-298A0544-E6C3-496F-9FA1-12AEC2FF5647.htm
- **S58** — ARRAYRECT (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-BB3DA888-0C3A-4C68-A3ED-E0E528781205.htm
- **S59** — Array Dialog Box (ARRAYCLASSIC), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-661CF0F1-F856-47E6-9604-D436F47CA70A.htm
- **S60** — How to display the array dialog window in AutoCAD (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/You-want-to-use-a-dialog-box-to-create-an-array.html
- **S61** — OFFSET (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-C0E4246D-C420-42BD-A6FC-8B1852EFD005.htm
- **S62** — About Offsetting Objects, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-704C1ADE-A4AE-4A85-8822-454ACAC1345A.htm
- **S63** — OFFSETGAPTYPE (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-EB2A74E1-E6C8-4690-9658-7F731AB7FD84.htm
- **S64** — "Cannot offset that object" while using the OFFSET command (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Cannot-offset-that-object-while-using-the-OFFSET-command-in-AutoCAD.html
- **S65** — TRIM (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B1A185EF-07C6-4C53-A76F-05ADE11F5C32.htm
- **S66** — EXTEND (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-89DD7B0F-F4F1-410D-9A3A-5847CA5F8744.htm
- **S67** — About Trimming and Extending Objects, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-725D3A7A-5E52-47F0-BA7A-7D15F9EF6D7F.htm
- **S68** — FILLET (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-64F8B700-23B3-4BD6-8C03-66121AA13E8F.htm
- **S69** — About Fillets and Rounds, AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-357499AE-7EF5-4228-8DE9-7FA6A8F11C27.htm
- **S70** — CHAMFER (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B1DCF991-90A7-4DB0-96FC-BDA3FB76337C.htm
- **S71** — BLEND (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-9EF74C66-88CA-4C16-B761-CB1119C0F897.htm
- **S72** — LENGTHEN (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-76C74C62-DBAA-41E7-8422-F0EE7E769638.htm
- **S73** — BREAK (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-36A1CDE0-3871-4B25-AC98-93235FA83863.htm
- **S74** — BREAKATPOINT (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E0439DE0-B2C3-4233-BB4D-5A574A00694B.htm
- **S75** — JOIN (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-4D2A28C3-3E7F-4830-BE6A-7C9907C95488.htm
- **S76** — About Breaking and Joining Objects, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-0F184F86-2F66-4DE5-B0F1-97E989F6EBE6.htm
- **S77** — Joining 2D Objects (Have You Tried), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-DidYouKnow/files/GUID-29D46150-7550-420A-B151-73BE44146665.htm
- **S78** — PEDIT (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-0C422AA9-23DD-4650-AD66-68E9D7989E3F.htm
- **S79** — 2D Polyline Selection (PEDIT), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-648BDC21-E835-478F-A318-9D201479998D.htm
- **S80** — SPLINEDIT (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-5530922C-6828-48B1-804C-EDD9053535BD.htm
- **S81** — OVERKILL (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-44B9ECFC-752C-4CC5-9DA3-84DBF3B17CA6.htm
- **S82** — -OVERKILL (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-0916FE53-F816-4C40-AA5E-5E8CBFD7F73F.htm
- **S83** — Delete Duplicate Objects Dialog Box, AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A9927B3C-7C30-43FB-B6A9-29843B35001C.htm
- **S84** — MATCHPROP (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-BD476C7C-2CA4-4FB2-8A9E-EAAD5A072445.htm
- **S85** — CHANGE (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-0D1BC415-5CDC-449D-8019-885F654FB1B5.htm
- **S86** — PROPERTIES (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DC3674C5-A4C7-4CF6-9148-9B124DF29B78.htm
- **S87** — Properties Palette, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-0AA644F1-1165-492F-A4D1-3EDA8598C644.htm
- **S88** — The Properties Palette (Have You Tried), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-94C065AB-FF9E-4752-B778-23D2FBB87E18.htm
- **S89** — Properties palette is blank when objects are selected / PROPOBJLIMIT (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Properties-palette-is-blank-and-does-not-work-in-AutoCAD.html
- **S90** — HATCHEDIT (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2424838A-4B9D-4577-84E7-AE7949DA31AF.htm
- **S91** — -HATCHEDIT (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-B2F5A812-81A8-48C2-83E1-C21708732CD5.htm
- **S92** — -HATCH (Command), AutoCAD 2027 (Island Detection, Ray Casting): https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-410ECEBF-7CC2-4000-A45E-18F1F6BEE423.htm
- **S93** — DIMEDIT (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-4C422870-32A1-457B-8D1E-BD4AF7967FF1.htm
- **S94** — DIMTEDIT (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-B70E17BC-E284-4FD3-9F3D-A9F18C022BDE.htm
- **S95** — TEXTEDIT (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B184DB8A-7566-4756-A78E-3721960D86DE.htm
- **S96** — SCALETEXT (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-A6C97247-F81C-4D83-BF2B-BE9F6BD55EB0.htm
- **S97** — JUSTIFYTEXT (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-72F7D0C0-20B3-4F70-998A-794ABEAE431C.htm
- **S98** — MLEADEREDIT (Command), AutoCAD 2026 (LT): https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT/files/GUID-9B157447-A952-42A2-AF68-98CC7B6F12FD.htm
- **S99** — UNDO (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-2729A466-B199-4840-B92B-4D8A38A8ADB8.htm
- **S100** — U (Command), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-87AAEC8D-45D9-49F9-8DB8-FBABDAB1BB96.htm
- **S101** — REDO (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-BA4CEE11-D8AD-4644-8488-7CEBCA50AFFE.htm
- **S102** — MREDO (Command), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B7FA1535-51E4-4980-A6F7-CDF98C86B3B6.htm
- **S103** — About Correcting Mistakes, AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-58926D42-665C-4F68-AC5D-B29E0A2A746F.htm
- **S104** — OOPS (Command), AutoCAD 2025: https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-0E72CDCD-9ECA-453A-8A04-CA2921740270.htm
- **S105** — FLATTEN (Express Tool), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-84039380-7A83-4969-9465-73C6C8784C1E.htm
- **S106** — How to flatten geometry in a drawing in AutoCAD Products (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/how-to-flatten-a-drawing-in-autocad.html

**Associativity and related**

- **S107** — DIMASSOC (System Variable), AutoCAD 2023: https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-D77085A3-6E4C-4C18-AD70-21F54ED72492.htm
- **S108** — About Associative Dimensions, AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-8B7E8C96-C30D-409E-881E-7942871E80DA.htm
- **S109** — Associative Dimensions (Did You Know), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-7C7B6F58-2E17-4A77-9579-D42E205800BF.htm
- **S110** — To Work with Dimension Associativity, AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-04334508-47C9-43E3-875C-DD5FEC9F9930.htm
- **S111** — Associative Arrays (Did You Know), AutoCAD 2026: https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-11F6539E-DFA2-4DC9-8146-50C95799675C.htm
- **S112** — About Hatch Patterns and Fills, AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F943F802-18F1-423C-B2B8-42C797CDF5E2.htm
- **S113** — HPASSOC (System Variable), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-4875C3C9-77E8-49F9-8E91-C89084C76733.htm
- **S114** — Common Options (Hatch and Gradient Dialog Box) — associative hatch control grip / boundary grips, AutoCAD 2027: https://help.autodesk.com/view/ACD/2027/ENU/?caas=caas%2Fdocumentation%2FACD%2F2014%2FENU%2Ffiles%2FGUID-006BE8D3-0731-47BA-A7CF-1B50282CD108-htm.html
- **S115** — HATCH command creates incorrect or inaccurate hatch areas when picked by internal point (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/HATCH-command-creates-incorrect-or-inaccurate-hatch-areas-when-picked-by-internal-point-in-AutoCAD.html

**Other Autodesk sources and secondary references**

- **S116** — How to Use Fillet in AutoCAD (Autodesk blog): https://www.autodesk.com/blogs/autocad/how-to-use-fillet-in-autocad
- **S117** — How to Trim in AutoCAD: Tuesday Tips With Frank (Autodesk blog): https://www.autodesk.com/blogs/autocad/how-to-trim-in-autocad-tuesday-tips-with-frank
- **S118** — "Does not intersect with the cutting edge" when doing TRIM command (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-TRIM-command-does-not-intersect-with-the-cutting-edge.html
- **S119** — Nothing to Hide: AutoCAD Command Aliases (Autodesk blog alias table): https://www.autodesk.com/blogs/autocad/autocad-command-aliases
- **S120** — Work with Stacked Objects / Selection Cycling (Have You Tried), AutoCAD 2027: https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-D6B80776-EB76-4B70-BAC3-1E3778B910DA.htm
- **S121** — How to cycle through overlapping objects for selection (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-cycle-through-overlapping-objects-for-selection-in-AutoCAD.html
- **S122** — Selecting all objects of similar type in drawing (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Selecting-all-objects-of-similar-type-in-drawing.html
- **S123** — Objects do not stay selected when entering a command in AutoCAD (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Entering-a-command-in-AutoCAD-clears-the-selection-set.html
- **S124** — Remove objects from a selection set in AutoCAD (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Remove-Objects-from-a-Selection-Set-s.html
- **S125** — Using OVERKILL to remove duplicate or overlapping objects (Autodesk Support): https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Using-OVERKILL.html
- **S126** — AutoCAD Foundations / tutorial note that layers that are merely OFF are still selected (Autodesk University handout "Keyboard Selection: The Key is using the Keys", AU 2021): https://static.au-uw2-prd.autodesk.com/Class_Handout_CES500075_ClassHandout-CES500075-Wilcox-AU2021.pdf
- **S127** — *Secondary*: Edit dimensions in AutoCAD: DIMTEDIT, DIMEDIT (IIC; reports the 2027 `acad.pgp` alias `DIMTED` and prompt transcripts): https://iic.huce.edu.vn/en/news/edit-dimensions-in-autocad.html
- **S128** — *Secondary*: Select All (AI_SELALL) ribbon utility (LinkedIn Learning excerpt): https://www.linkedin.com/learning/autocad-working-with-utilities-and-properties/select-all-ai-selall
- **S129** — AutoCAD Offset Options: Tuesday Tips With Frank (Autodesk blog; chamfer-distance caveat): https://www.autodesk.com/blogs/autocad/autocad-offset-options-tuesday-tips-with-frank
