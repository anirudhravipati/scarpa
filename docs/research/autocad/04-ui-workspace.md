# 04 — AutoCAD user interface, workspaces, layout/plot workflow and interaction design

Research for the refocused Scarpa paper loop (two-way translator between paper and a computable 2D
plan **in the AutoCAD idiom**; see [paper-loop README](../../paper-loop/README.md) and
[v0 contract](../../paper-loop/v0-contract.md)). The product must read like AutoCAD to an
architect who already drafts in it: same window regions, same command line, same model/layout
tabs, same status-bar toggles, same plot dialog vocabulary. This file records what AutoCAD
actually does, with sources, and then says what we copy, in what order, and what we refuse to
copy.

Method and caveats:

- Sources are Autodesk Help (AutoCAD 2024–2027, Core / Customization / Did You Know / Getting
  Started / OnBoarding), Autodesk Support articles, the Autodesk Shortcuts Guide and a small
  number of clearly marked third-party pages. Help URLs carry the release in the path
  (`/cloudhelp/2026/ENU/...`); names and defaults drift between releases and between full AutoCAD
  and AutoCAD LT (LT lacks 3D tools, Express Tools and some palettes). Every claim below cites a
  numbered source listed in §20; `[S#]` markers resolve there.
- "AutoCAD" here means full AutoCAD on Windows in the **Drafting & Annotation** workspace. This
  is a 2D-plan product: 3D-only surface (ViewCube orbits, 3D object snaps, Gizmo, Dynamic UCS,
  SteeringWheels 3D, Materials, shaded viewport options) is documented for completeness and then
  marked SKIP.
- North-star tie-in: AutoCAD has **no native `PROPOSED` state**. Its nearest analogues are
  review markups (Markup Set Manager), non-plotting/Definition-point layers, plot style tables and
  plot stamps. Scarpa's `confirmed` / `proposed` split, the register line and "PROPOSED never
  prints as issued" live in Blood and must be *surfaced* through AutoCAD-shaped surfaces, not
  quietly folded into layer colour or a dashed linetype (§16, §18, §19).

---

## 1. Window anatomy — every region, top to bottom, left to right

Sources: [S1], [S2], [S3], [S6], [S40], [S100], [S112], [S113], [S115].

| # | Region | Where it sits | What AutoCAD does there | Priority |
| --- | --- | --- | --- | --- |
| 1 | **Title bar** | Top edge, spanning the window | Application name + current drawing name; a drawing created in a Student Version product carries a permanent title-bar label and an automatic student-version plot stamp [S64] | P0 (drawing name + state badge) |
| 2 | **Application button / Application menu** | Top-left "A" button | Create, open, save, export/print, publish, drawing utilities, close; **Command Search field at the top of the application menu** searches menu commands, tooltips and prompt strings for the current workspace [S1], [S14], [S2] | P1 |
| 3 | **Start tab** | Leftmost document tab at startup | Open (file, sheet set, samples), New (default template, templates, Create Sheet Set wizard), Recent with pinning, learning links, announcements, Connect/sign-in [S112], [S1] | P1 |
| 4 | **File (drawing) tabs** | Below the QAT, above the ribbon | One tab per open drawing showing the file name; hover shows previews of the model and layouts; right-click for open/close/save options; `+` opens a new drawing from the QNEW template; drag a tab out to float the drawing on another monitor and drag its title bar back to re-dock; `Ctrl+Tab` cycles; drop a DWG from Explorer onto the bar to open it [S1], [S113], [S114] | P1 |
| 5 | **Quick Access Toolbar (QAT)** | Immediately right of the application button | Frequently used tools; default set is file-management tools (New, Open, Save, Plot, Undo, Redo; recent releases add Save As and web/mobile entries) [S2], [S100], [S123]; Customize drop-down adds/removes tools; **Undo and Redo each have a drop-down listing history** for jumping back several steps [S100]; right-click a ribbon command → *Add to Quick Access Toolbar* [S2] | P0 (Undo/Redo + Plot + Save) |
| 6 | **InfoCenter** | Top-right of the title bar area | Search box, Autodesk Account / App Store, Help drop-down (F1), and the **Autodesk Assistant icon** that opens the assistant palette [S2], [S14], [S103] | P2 (Help/search only) |
| 7 | **Ribbon** | Docked horizontally across the top of the drawing area by default; can dock vertically left/right or float [S3] | Tabs → panels → tools; right-click the ribbon to show/hide tabs and panels; `RIBBON` command re-displays it with the current workspace's tabs [S4] | P0 (Home + View subsets) |
| 8 | **Ribbon tabs** | Row inside the ribbon | Drafting & Annotation: **Home, Insert, Annotate, Parametric, View, Manage, Output, Collaborate** (LT/suite-dependent) [S121], [S1]; a **contextual tab** appears when a relevant object is selected — e.g. the *Layout Viewports* tab when a viewport is selected [S59] | P0 (Home, View, Output); P1 (Annotate, Insert, Manage); P2 (rest) |
| 9 | **Ribbon panels** | Groups inside each tab | Home contains e.g. *Draw* (Line, Polyline, Circle, Arc, Ellipse…) and *Modify* (Move, Copy, Rotate, Trim…), plus Layers/Properties/Clipboard/Utilities/Groups [S1], [S121]; each panel title sits under its tools; a down-arrow **slide-out** or dialog-box launcher opens related settings/dialogs [S3], [S111]; panels can float so they stay visible across tabs [S93] | P0 |
| 10 | **Ribbon minimize states** | "Minimize To" up-arrow + drop-down right of the last tab | Four states: **Minimize to Tabs**, **Minimize to Panel Titles**, **Minimize to Panel Buttons**, and **Cycle Through All** (full → panel buttons → panel titles → tabs) [S4], [S124] | P1 |
| 11 | **Ribbon galleries & controls** | Inside panels | Panel controls include rows, sub-panels, fold panels, **drop-down menus**, menu separators, text boxes, sliders and gallery-style drop-downs that show visual choices; a control whose text is too long collapses into a slide-out [S111] | P1 (layer/property drop-downs) |
| 12 | **Legacy menu bar** | Below the title bar when enabled | Off by default (`MENUBAR` initial value 0); enable via *Show Menu Bar* in the QAT drop-down or `MENUBAR 1`; classic pull-downs give complete command lists and take less vertical space [S115], [S116] | P2 |
| 13 | **Classic toolbars** | Docked to drawing-area edges or floating | Button strips that start commands; buttons with a small black triangle are **flyouts** (hold left mouse button to reveal related commands); right-click any toolbar to list/toggle toolbars; drag by the double bars to dock/undock; QAT is itself a toolbar [S101] | P2 |
| 14 | **Drawing area** | Centre | The canvas: model space or the active layout's paper space [S1], [S61] | P0 |
| 15 | **Viewport controls** | Upper-left corner of the drawing area | Text controls to toggle ViewCube/navigation tools, set viewport count, pick a named/preset view or visual style [S1] | P2 |
| 16 | **ViewCube** | Upper-right, floats over drawing area | Shows current orientation and reorients the view; available via Navigation Bar / Viewport controls [S52], [S48] | P2 (2D compass only) / SKIP 3D |
| 17 | **Navigation Bar** | Floats along one edge of the drawing area | SteeringWheels, Pan, Zoom, Orbit tools, ShowMotion, 3Dconnexion; the menu at its lower-right customises which tools show; in **paper space only the 2D tools** (2D SteeringWheel, Pan, Zoom) are available [S48], [S1], [S53] | P2 |
| 18 | **SteeringWheels** | Tracking menu opened from Navigation Bar | Radial "wedges", one per navigation tool; task-specific wheels (2D navigation wheel has Pan/Zoom) [S49] | P2 / SKIP |
| 19 | **UCS icon** | Lower-left of the drawing area (movable) | Shows positive X and Y axes of the user coordinate system; origin/axes can be dragged; 2D vs 3D style, size, colour configurable [S50], [S51] | P0 (static X/Y "world/paper" indicator) |
| 20 | **Crosshair + pickbox** | At the cursor | Pickbox is the square aperture at the crosshair intersection; hover highlights the object under it; click selects [S32] | P0 |
| 21 | **Model and Layout tabs** | Bottom-left of the drawing area: `Model` first, then layouts (`Layout1`, …), `+` to add | Switch model ↔ paper space; right-click for layout operations; dock inline with the status bar or above it; hide with `OPTIONS > Display > Display Layout and Model Tabs` [S54], [S117] | P0 |
| 22 | **Command line** | Docked at the bottom-left of the drawing area by default; resizable, dockable, floatable, can be transparent | Prompt/command entry + history; `Ctrl+9` toggles the window; `F2` expands history / shows the Text window [S10], [S12], [S17] | P0 |
| 23 | **Status bar** | Bottom-right of the application window | Cursor coordinates, drafting-aid toggles, annotation tools, Workspace Switching and a **Customization** menu at the far right; `STATUSBAR 0/1` hides/shows it [S6], [S7], [S8], [S9] | P0 |
| 24 | **InfoCenter assistant / secondary palettes** | Docked or floating over the drawing area | Tool Palettes, Properties, Layers, Sheet Set Manager, Command Line, Markup Set Manager, Assistant — all modeless and dockable (§3) | P1 |

---

## 2. Ribbon, tooltips and the parts that matter for a 2D plan tool

| Element | AutoCAD rule | Source | Copy? |
| --- | --- | --- | --- |
| Tooltip levels | Hovering a ribbon button shows a **basic tooltip** (name + short line); continuing to hover **expands the extended tooltip** with more detail/help | [S5] | P1 |
| Tooltip configuration | Options → Display → Show Tooltips (toggle); tooltip timing options exist | [S5] | P1 |
| Ribbon placement | Docked top (default), docked vertical left/right, or floating; right-click → show/hide tabs and panels | [S3] | P1 |
| Panel title + slide-out | Panel title sits at the bottom; a down arrow expands the panel into a slide-out with extra rows | [S111] | P1 |
| Fold panels | When ribbon width is tight, a fold panel collapses to images only (buttons must be Large-with-Text) | [S111] | P2 |
| Gallery-style drop-down | Ribbon galleries present a visual grid of choices with a drop-down chevron (e.g. dimension/style swatches) rather than a text list | [S111] | P1 (layer/linetype/plot-style pickers) |
| Contextual tab | A tab that appears only for the selected object type (e.g. *Layout Viewports*) | [S59] | P1 (for `Proposed` selection, §16) |
| Floating panel | Panel can be floated to remain visible across tab switches | [S93] | P2 |
| Menu bar escape hatch | Classic menus give a text-complete list of commands when icons are not enough | [S115] | P2 |

---

## 3. Palettes and dockable windows

AutoCAD is a **modeless-palette** application: Properties, Tool Palettes, DesignCenter, Command
window and the ribbon can each be docked, anchored or floated; palettes are opened/closed by
`Ctrl+<n>` or the View tab's Palettes panel [S40], [S17].

| Palette | Toggle | Role in AutoCAD | Behaviour notes | Source | Priority |
| --- | --- | --- | --- | --- | --- |
| **Properties** | `Ctrl+1` | Modeless list of every editable property of the selection (or of the drawing when nothing is selected) | Dock/float; right-click title bar for Move/Size/Close; property groups collapse | [S17], [S42] | P0 |
| **Layers** (Layer Properties Manager) | ribbon / `LAYER` | Palette to create layers, set current, freeze/lock/colour/linetype/lineweight per layer | Palette; column list | [S6 layer context], [S2] | P0 |
| **Quick Properties** | `Ctrl+Shift+P` (toggle), status-bar button | Small floating subset of Properties that appears next to the selection; can collapse automatically and expand on rollover; minimum row count configurable | Modeless, near-cursor | [S17], [S6], [S36] | P1 |
| **Blocks palette** | Insert tab | Insert/library of blocks in the drawing and recent libraries | Palette | [S1 Insert tab] | P1 |
| **DesignCenter** | `Ctrl+2` | Reuse content (layers, blocks, layouts, styles) from drawings / folders | Dockable palette | [S17] | P2 |
| **Tool Palettes** | `Ctrl+3` | Tabbed window of tools: blocks, hatches, commands, custom tools; drag content in; group into palette groups; right-click palette/tab/tool for Add Text, Add Separator, new palette etc. | Allow Docking / Auto-hide / anchor on the title-bar shortcut menu | [S17], [S43], [S44], [S45] | P1 (paper/sensed tool sets) |
| **Sheet Set Manager** | `Ctrl+4` | Manage many drawings as a named sheet set: Sheet List tab (subsets), Sheet Views tab (categories), Model Views; publish the set | Palette with tree views | [S17], [S75] | P1 |
| **Markup Set Manager** | `Ctrl+7` | Open review markups (from DWF design review) in a palette; View tab → Palettes panel → Markup Set Manager | Palette with markup list | [S17], [S46], [S47] | P1 (redline review analogue) |
| **Command Line window** | `Ctrl+9` | §8 | Dock/float, transparency, history rows | [S17], [S12] | P0 |
| **Materials** palette | ribbon | 3D materials library | — | [S2] | SKIP |
| **QuickCalc** | `Ctrl+8` | Calculator palette | — | [S17] | P2 |
| **dbConnect Manager** | `Ctrl+6` | External databases | — | [S17] | SKIP |

Docking and window behaviour (the rules our palette host must implement) [S40], [S41], [S109]:

| Behaviour | AutoCAD definition | Source |
| --- | --- | --- |
| **Dock** | Palette adheres to one side of the application window; the drawing area is resized | [S40] |
| **Anchor** | Palette attaches to left/right edge of the drawing area and **rolls open/closed as the cursor crosses it**; when open it overlaps (does not resize) the drawing area; cannot stay open; Allow Docking must be on first | [S40] |
| **Auto-hide** | A floating (or undocked-with-auto-hide) palette appears as a bar inside the drawing area and rolls open on hover; clearing auto-hide keeps it open continuously | [S40] |
| **Transparency** | Palette can be made semi-transparent (also on mouse-over) so geometry underneath stays readable; more opaque when hovered; not on every window | [S40] |
| **Resize** | Drag an edge to resize; drag the bar between panes | [S40] |
| **Lock UI** | Status-bar toggle (with drop-down) locks position/size of toolbars, panels and dockable windows; **hold Ctrl to temporarily unlock** while locked | [S6], [S40] |
| **Workspace capture** | A workspace records which palettes are visible, their state (docked/floating/anchored/auto-hidden) and size | [S93], [S109], [S99] |
| **Title-bar menu** | Right-click a palette title bar: Allow Docking, Anchor, Auto-hide, Transparency, Move, Size, Close | [S40], [S42] |

---

## 4. Drawing area, cursor, navigation

| Item | AutoCAD behaviour | Source | Priority |
| --- | --- | --- | --- |
| Crosshair cursor | Full-drawing-area crosshair; size adjustable; the pickbox aperture replaces/joins it over selectable geometry | [S32] | P0 |
| Pickbox hover | Object under the pickbox is highlighted before click (pre-selection) | [S32] | P0 |
| Pre-selection | Click an object with no command active = select it (grips appear); then start a command to act on it | [S32], [S91] | P0 |
| Grips | Selected objects show square grips for direct editing; (seen in AutoCAD; grip behaviour is the direct-manipulation half of "move") | [S32] | P1 |
| UCS icon | Shows +X/+Y; selectable, movable; 2D style is a simple axis pair; can be hidden/placed at origin or lower-left | [S50], [S51] | P0 (non-interactive X/Y triad in paper/world frame) |
| Viewport controls | Upper-left text: [-][Top][2D Wireframe] style controls for views/viewport count/visual style | [S1] | P2 |
| ViewCube | Orientation cube with compass; click faces/edges/corners to reorient; WCS/UCS switch | [S52] | P2 (flat "PLAN / paper" compass only) |
| Navigation Bar | Edge-docked translucent bar; SteeringWheel, Pan, Zoom, Orbit, ShowMotion; customise via its menu button; paper space restricts to 2D tools | [S48], [S53] | P2 |
| SteeringWheels | Task-specific radial wheels; 2D navigation wheel = Pan + Zoom | [S49] | P2 |
| Wheel zoom | Roll wheel forward/back = zoom in/out; **default step 60%** (`ZOOMFACTOR`, default 60); `ZOOMWHEEL` flips direction | [S27] | P0 |
| Wheel double-click | Zoom to drawing **Extents** | [S27] | P0 |
| Wheel drag | Pan (hold wheel button and drag; `MBUTTONPAN=1`) | [S27], [S83] | P0 |
| `ZOOM` command | See options table below | [S82] | P0 |
| `PAN` command | Left-button drag or middle-button drag; `-PAN` accepts 1–2 points at the command line | [S83], [S84] | P0 |
| `REGEN` | Regenerates the drawing in the viewport: recomputes locations/visibility of all objects, reindexes the display database, resets the viewport area; **cannot be used transparently for `All`** | [S85], [S82] | P0 (deterministic repaint/resync) |
| `REDRAW` | Refreshes the current viewport and removes temporary/stray graphics; `REGEN` for stray pixels | [S86] | P1 |
| Realtime Zoom menu | Right-click during realtime ZOOM/PAN switches between Exit, Pan, Zoom and zoom options | [S88], [S89] | P2 |
| Pan/zoom transparency | `'ZOOM` / `'PAN` can be used transparently inside another command (unlike `ZOOM All`) — the `'` prefix convention | [S82] | P1 |

`ZOOM` options (command line, `Z` alias) [S82]:

| Option | Meaning | 2D-plan priority |
| --- | --- | --- |
| `All` | All visible objects **plus visual aids such as grid limits**, whichever is larger; always regenerates | P1 |
| `Extents` | Everything that contains objects in the current space | P0 |
| `Window` | Two-corner rectangle fills the view | P0 |
| `Object` | Selected objects as large as possible, centred | P1 |
| `Previous` | Restores up to 10 previous views | P1 |
| `Scale` / `nX` / `nXP` | Scale factor relative to current view (`x`) or paper-space units (`xp`); bare number is relative to drawing limits | P1 |
| `Center` | Centre point + magnification/height | P2 |
| `Dynamic` | Pan/zoom with a draggable view box | P2 |
| `Real Time` | Interactive zoom; reaches zoom-in/out limits | P0 (wheel already covers) |
| `Layout`/`In`/`Out`/`Left` | Other options exist in the same prompt list | P2 |

---

## 5. Model space vs paper space, layouts, viewports

| Concept | AutoCAD definition / behaviour | Source | Priority |
| --- | --- | --- | --- |
| Model space | By default you start in a limitless drawing area where you draw at full size (one unit = mm/cm/m per your choice) | [S61] | P0 |
| Paper space / layout | A 2D environment representing a sheet: border, title block, layout viewports showing scaled views of model space, notes, dimensions, tables, schedules | [S58], [S119], [S112], [S62] | P0 |
| Model/Layout tabs | Bottom-left, Model tab first, then layout tabs; `+` adds a layout; layout tab menu lists layouts and commands; dock inline with status bar or above it | [S54], [S57] | P0 |
| Layout operations | `LAYOUT` command: Copy, Delete, New, Template, Rename, Save As, Set, `?`; much of it on the layout tab right-click menu | [S56], [S58] | P1 |
| Layout tab right-click menu | New layout, New Layout from Template, Delete, Rename, Move/Copy, Select All Layouts, Activate Previous Layout, Hide Layout and Model Tabs, Dock Above/Inline with Status Bar, Plot, Page Setup Manager, Publish, Import Layout as Sheet, Export Layout to Model | [S54], [S55] | P1 |
| Layout as sheet | A **sheet** is a selected layout from a drawing file; layouts can be imported into a sheet set as numbered sheets | [S75] | P1 |
| Layout viewports | Objects in paper space that display views of model space — "closed-circuit TV monitors" of the model at a chosen scale and orientation; rectangular, named, or from a closed object (circle/closed polyline) | [S59] | P1 |
| Viewport scale | Ratio of actual model size to layout size; set per viewport; status bar shows Viewport Scale when a viewport is selected | [S60], [S6] | P1 |
| Viewport lock | Prevent accidental zoom/pan of a viewport: Display Locked property; when locked, zooming affects the layout, not the viewport's scale; available on Properties, right-click, ribbon and status bar | [S59], [S6] | P1 |
| Model/Layout toggle on status bar | Button shows **Model** when in model space (click → most recent layout) and **Paper** in a layout (click → model space inside a viewport) | [S6] | P0 |
| Double-click into viewport | Double-click inside a viewport activates model space in it; the ink from the blog "double-click in it to activate it, pan/zoom/work as in model" | [S118] | P1 |
| Maximise viewport | Status-bar *Maximize Viewport* expands the current layout viewport to fill the screen; button flips to *Minimize Viewport* | [S6] | P2 |
| Annotative objects | Objects can carry one or more annotation scales; displayed only at matching scales | [S6] | P2 |
| Annotation Scale / AutoScale / Annotation Visibility | Status-bar controls: current annotation scale in model space; AutoScale adds scales to annotative objects when the scale changes; Annotation Visibility shows all annotative objects or only those matching the current scale | [S6] | P2 |
| Viewport scale sync | Status-bar indicator shows whether viewport scale equals annotation scale (click syncs) | [S6] | P2 |
| Page setup | Every layout stores its own page setup: plotter, paper size, orientation and more; set in Page Setup Manager (`PAGESETUP`), nameable, reusable, assignable to model space too | [S58], [S63], [S65], [S107] | P0 |
| Page setup manager | Output tab → Plot panel → Page Setup Manager; lists page setups, modify, import; plot style table chosen per layout | [S63], [S108] | P1 |
| Layout vs model plot defaults | Model tab defaults to **Fit to Paper**; a layout defaults to **1:1** | [S64] | P0 (no fit on issued sheets!) |

---

## 6. Status bar — complete toggle inventory

Structure: status bar sits bottom-right; the far-right **Customization** (hamburger) menu chooses
which buttons are displayed; coordinates at its left end; `STATUSBAR` 0/1 hides/shows the whole
bar; a plus/"clean screen" swap happens when the drawing area is maximised [S6], [S8], [S9].
Hovering a toggle shows its name/tooltip; **right-clicking a toggle opens its settings**
(e.g. Dynamic Input → Settings; Selection Cycling → settings) [S15], [S30].

| Toggle (AutoCAD label) | Key | Sysvar | What it does | Priority |
| --- | --- | --- | --- | --- |
| **Coordinates** | — | — | Displays cursor coordinates | P0 (readout) |
| **Model Space / Paper Space** | — | — | Shows current space; click toggles model ↔ last layout / paper ↔ model-in-viewport | P0 |
| **Grid** | F7 | `GRIDMODE` | Shows grid in the drawing area | P1 |
| **Snap Mode** | F9 | `SNAPMODE` | Snap-to-grid (or polar distance snap) | P1 |
| **Infer Constraints** | — | — | Auto-applies geometric constraints (full AutoCAD only) | SKIP |
| **Dynamic Input** | F12 | `DYNMODE` | Cursor-near tooltip for commands, distances, angles | P0 |
| **Ortho Mode** | F8 | `ORTHOMODE` | Constrains cursor to horizontal/vertical | P0 |
| **Polar Tracking** | F10 | — | Tracks cursor along specified polar angles | P0 |
| **Isometric Drafting** | F5 (isoplane) | `ISOPLANE` | Simulates isometric axes at 120° | P2 / SKIP |
| **Object Snap Tracking** | F11 | — | Alignment paths from acquired object-snap points | P0 |
| **2D Object Snap** | F3 | `OSNAP` / `OSMODE` | Running snaps to endpoints, midpoints, centres, intersections… | P0 |
| **Lineweight** | — | `LWDISPLAY` | Shows lineweights; **model space as proportional pixel width, layouts in real-world units** | P1 |
| **Transparency** | — | — | Shows object/layer transparency; off = everything opaque | P2 |
| **Selection Cycling** | Ctrl+W | `SELECTIONCYCLING` | Overlap badge / selection dialog when hovering/selecting overlapping objects | P0 |
| **3D Object Snap** | F4 | `3DOSNAP` | 3D-only snaps (vertex, edge midpoint, nearest to face) | SKIP |
| **Dynamic UCS** | F6 | `UCSDETECT` | Temporarily aligns XY to a 3D face | SKIP |
| **Selection Filtering** | — | — | Chooses which subobjects highlight on hover (3D subobjects) | P1 (2D analogue: type filter) |
| **Gizmo** | — | — | 3D move/rotate/scale gizmo | SKIP |
| **Maximize / Minimize Viewport** | — | — | Expands current layout viewport to fill the screen / restores it | P2 |
| **Annotation Visibility** | — | — | Annotative objects: all vs current scale only | P2 |
| **AutoScale** | — | — | Adds annotation scales automatically when scale changes | P2 |
| **Annotation Scale** | — | — | Sets current annotation scale (model space) | P1 (paper/annotation scale readout) |
| **Viewport Lock** | — | — | Locks display/scale of selected layout viewports | P1 |
| **Viewport Scale** | — | — | Shows selected viewport's scale (visible only with viewport selected) | P2 |
| **Viewport Scale Sync** | — | — | Syncs viewport scale to annotation scale | P2 |
| **Workspace Switching** | — | `WSCURRENT` | Gear icon: pick workspace, Workspace Settings, Save Current As | P0 (single "Drafting" workspace menu) |
| **Annotation Monitor** | — | — | Badges non-associative annotations | P2 |
| **Units** | — | `INSUNITS`-family | Sets drawing units (mm, m, in…) | P1 (paper mm vs model mm) |
| **Quick Properties** | Ctrl+Shift+P | — | Shows Quick Properties palette on selection | P2 |
| **Lock UI** | — | — | Locks toolbar/palette position and size (Ctrl to peek) | P1 |
| **Graphics Performance** | — | — | Toggles hardware acceleration (uses GPU instead of CPU) | P2 / SKIP |
| **Clean Screen** | Ctrl+0 | — | Hides ribbon, toolbars and palettes **except the command window** to maximise the drawing area; replaces/reverts to restore | P0 |
| **Isolate Objects** | — | — | Hides selected objects or restores hidden objects | P1 |
| **Customization (far right)** | — | — | Menu of every status-bar button (tick = shown) | P1 |
| **Register/Status chip (Scarpa addition, §16)** | — | — | `FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed` summary, click opens register | P0 (Scarpa) |

---

## 7. Command line — the primary interface

Sources: [S10], [S11], [S12], [S13], [S14], [S15], [S17], [S82].

| Aspect | AutoCAD behaviour | Priority |
| --- | --- | --- |
| Placement | Docked bottom-left of the drawing area by default; dockable, resizable, floatable, can be made transparent; `Ctrl+9` toggles it [S10], [S12], [S17] | P0 |
| Anatomy | Prompt line; temporary prompt history for the current command (default 1 row, 0–50 rows via Customize → Lines of Prompt History); a **Recent Commands button** to the left of the text box; Customize button with Input Settings / Input Search Options / Transparency / history rows [S11], [S12] | P0 |
| Prompt format | `Command:` when idle; a command shows the step (`Specify next point or [Arc/Halfwidth/Length/Undo/Width]:`); brackets list options with the shortcut letter capitalised and coloured; the default option/current value appears in angle brackets (`Enter number of sides <4>:`) [S10] | P0 |
| Choosing options | Type the capitalised letter (upper or lower case) + Enter; or **click the option** in the prompt text [S10] | P0 |
| Completing entry | **Enter or Spacebar** completes a typed command/entry; right-click can also act as Enter (per Right-Click settings) [S10], [S11] | P0 |
| Cancelling | `Esc` cancels the command; `Ctrl+[` / `Ctrl+\` also cancel [S11], [S17] | P0 |
| Starting a command | Full name + Enter/Space, autocompleted name + Enter, command alias (`.pgp`) + Enter, ribbon/toolbar/menu, dynamic input tooltip, or tool palette drag [S10], [S11] | P0 |
| Case | Command names and option letters are case-insensitive [S10] | P0 |
| AutoComplete | As you type, a suggestion list appears (in the command window and the dynamic input box); with AutoComplete on, the matching command/system variable fills in and Enter accepts the highlight [S11], [S13], [S14] | P0 |
| Suggestion ranking | Most-used commands starting with the typed letters come first and re-rank over time with use; misspellings you repeatedly choose are learned (AutoCorrect); list includes commands that *contain* the letters (Mid-string Search option) [S14], [S13] | P1 |
| Suggestion content | Can include **named objects** — blocks, layers, hatch patterns, text/dimension styles — alongside commands and system variables (Search Content option, with content-type ordering); Tab switches the list to system variables [S13], [S14] | P1 (layers, blocks in suggestions) |
| Input settings | AutoComplete, AutoCorrect, Search System Variables, Search Content, Mid-string Search; suggestion list delay in ms; synonyms/corrections in `autoCorrectUserDB.pgp` / `acadSynonymsGlobalDB.pgp` [S13] | P1 |
| Command Search | Application menu has a search field over menu commands, basic tooltips and prompt strings, scoped to the current workspace [S14] | P2 |
| Recent commands | Up/Down arrows in the command line; Recent Commands button; right-click command line → Recent Commands; right-click drawing area → Recent Input list [S11] | P0 |
| Recent input history | `INPUTHISTORYMODE` (default 15): bit 1 = Up/Down history at prompt, 2 = current-command history in shortcut menu, 4 = session history in shortcut menu, 8 = markers for recent point input in the drawing; `CMDINPUTHISTORYMAX` caps remembered values [S12] | P1 |
| Repeat | Enter or Space at the empty prompt repeats the last command; `MULTIPLE <command>` repeats; right-click Repeat Last Command (per settings) [S11] | P0 |
| Text window / history | `F2`: expands command-line history when floating, or shows the Text window when docked; `Ctrl+F2` shows the Text window [S17] | P0 |
| Transparent commands | Prefix `'` runs a command inside another (e.g. `'ZOOM`); `ZOOM All` is refused transparently because it regenerates [S82] | P1 |
| Hidden prompts caveat | Commands launched from some ribbon controls (colour/layer/linestyle pickers) suppress prompt spam on the command line [S10] — a reminder that UI-initiated property changes need not echo every keystroke, but should remain in history/undo | P1 |
| Scripted twin | `-PLOT` and other `-`-prefixed commands run the same operation purely from prompts (no dialog) — scriptable, testable, deterministic [S70] | P0 (our CLI/script verbs mirror this) |

---

## 8. Dynamic input tooltip

| Aspect | AutoCAD behaviour | Source | Priority |
| --- | --- | --- | --- |
| Definition | A command interface **near the cursor** in the drawing area; when active, a tooltip shows dynamically updated information and accepts options and values | [S15] | P0 |
| Components | Three parts: **pointer input**, **dimension input** (live distance/angle fields), and **dynamic prompts** (the prompt appears in the tooltip near the cursor) | [S15] | P0 |
| Prompt interaction | Enter values/options in the tooltip instead of the command line; **Down Arrow** opens/selects options; **Up Arrow** recalls recent input | [S15] | P0 |
| Toggle | Status-bar Dynamic Input button, `F12`, `DYNMODE` (1/2/3 on, 0 off); hold `F12` while a command is active to turn it off temporarily | [S15], [S16] | P0 |
| Settings | Right-click the Dynamic Input status-bar button → Settings: enable/disable pointer input, dimension input, dynamic prompts independently | [S15] | P1 |
| Relationship to command line | Same actions/prompts as the command line; AutoComplete also works in the dynamic input box | [S15], [S14] | P0 |
| Ruler/units | Dynamic input distances and angles come from the drawing's units and the geometry the cursor snaps to — the numbers are computed, never typed by an assistant | [S15], [S10] | P0 (kernel numbers only) |

---

## 9. Workspaces, CUI and profiles

| Item | AutoCAD behaviour | Source | Priority |
| --- | --- | --- | --- |
| Workspace definition | A saved set of ribbon tabs/panels, QAT, palettes, toolbars, menus (and optionally layout tabs and status bar) arranged for a task | [S92], [S93], [S99] | P0 (one "Drafting" workspace + persisted panel state) |
| Built-in workspaces | **Drafting & Annotation** (2D), **3D Basics**, **3D Modeling**; older docs list "2D Drafting & Annotation" | [S92], [S93], [S121] | P0 (Drafting & Annotation only) |
| Switch workspace | Status bar → Workspace Switching gear → pick workspace | [S92], [S95] | P0 |
| Save workspace | Workspace Switching → Save Current As; or `WSSAVE`; `WORKSPACE` command: Set Current, Save As, Edit, Rename, Delete, Settings | [S93], [S94], [S95] | P1 |
| Workspace settings | Dialog controlling whether changing a workspace switches the drawing/layout-tab display and similar options | [S94] | P2 |
| Persistence | Workspaces live in the CUIx customization file, not in the drawing | [S97] | P1 |
| Profiles | Profiles save environment settings (options, drafting settings, paths); updated as you change options; managed from the Options dialog; "Save Current As" can preserve profile settings in a workspace; AutoCAD users distinguish workspaces (UI layout) from profiles (environment) | [S92], [S125] | P2 |
| CUI editor | `CUI`: XML-based CUIx edited in Customize User Interface Editor — add/delete/change ribbon tabs and panels, QAT, shortcuts, override keys, workspaces, rollover tooltips, Quick Properties | [S97], [S98], [S36] | P2 (JSON/Blood-side equivalent later) |
| What a workspace controls | QAT, ribbon tabs, palettes, toolbars, pull-down menus, menu/status/navigation bars, and where supported layout tabs and status bar | [S99], [S93] | P1 |
| Partial customization | CUIx can be partial and loaded as enterprise/partial files | [S97] | SKIP |

---

## 10. Keyboard: function keys, Ctrl combinations, aliases, override keys

### Function keys (defaults) [S17]

| Key | Action | Priority |
| --- | --- | --- |
| F1 | Help | P2 |
| F2 | Expanded command-line history (floating) / Text window (docked) | P0 |
| F3 | Toggle running object snap (`OSNAP`) | P0 |
| F4 | 3D object snap (LT: tablet mode) | SKIP |
| F5 | Isoplane toggle | P2 / SKIP |
| F6 | Dynamic UCS (`UCSDETECT`) | SKIP |
| F7 | Grid | P1 |
| F8 | Ortho | P0 |
| F9 | Snap | P1 |
| F10 | Polar tracking | P0 |
| F11 | Object snap tracking | P0 |
| F12 | Dynamic input | P0 |
| Shift+F1…F5 | 3D subobject selection filters | SKIP |

### Ctrl and Alt combinations [S17], [S18], [S19]

| Shortcut | Action | Priority |
| --- | --- | --- |
| `Ctrl+0` | Clean Screen toggle | P0 |
| `Ctrl+1` | Properties palette | P0 |
| `Ctrl+2` | DesignCenter | P2 |
| `Ctrl+3` | Tool Palettes | P1 |
| `Ctrl+4` | Sheet Set Manager | P1 |
| `Ctrl+6` / `Ctrl+8` / `Ctrl+7` | dbConnect / QuickCalc / Markup Set Manager | SKIP / P2 / P1 |
| `Ctrl+9` | Command Line window toggle | P0 |
| `Ctrl+A` | Select all objects not locked or frozen | P1 |
| `Ctrl+Shift+A` | Toggle Groups | P2 |
| `Ctrl+B` | Snap toggle | P1 |
| `Ctrl+C` / `Ctrl+Shift+C` | Copy to clipboard / copy with base point | P1 |
| `Ctrl+X` / `Ctrl+V` / `Ctrl+Shift+V` | Cut / paste / paste as block | P1 |
| `Ctrl+U` | Polar tracking toggle | P0 |
| `Ctrl+W` | Selection cycling toggle | P0 |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo (Cancel preceding Undo) | P0 |
| `Ctrl+Shift+Y` | 3D object snap | SKIP |
| `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+P` / `Ctrl+Q` | New / Open / Save / Save As / Plot / Quit | P0 |
| `Ctrl+F2` / `Ctrl+F4` / `Ctrl+F6` / `Ctrl+Tab` / `Ctrl+Shift+Tab` | Text window / close drawing / next file tab / next tab / previous tab | P1 |
| `Ctrl+Home` | Focus Start tab | P2 |
| `Ctrl+Page Up` / `Ctrl+Page Down` | Previous / next layout | P1 |
| `Ctrl+R` | Cycle tiled/paper viewports | P2 |
| `Ctrl+T` | Tablet mode | SKIP |
| `Ctrl+Shift+P` | Toggle Quick Properties | P2 |
| `Ctrl+[` / `Ctrl+\` | Cancel current command | P0 |
| `Ctrl+click` | (a) with Lock UI on, hold Ctrl to temporarily unlock palettes/toolbars [S40]; (b) 3D subobject selection | P1 (lock peek) |
| `Alt+F4` / `Alt+F8` / `Alt+F11` | Close app / Macros / VBA editor | P2 / SKIP |
| `Shift` (hold) | Temporary override: toggles Ortho | P1 |
| `Shift+Space` | Cycle through overlapping objects (with selection cycling) | P0 |
| `Shift+right-click` | Object Snap shortcut menu (one-shot snap override) | P1 |
| `Ctrl+right-click`? | not an AutoCAD drawing-area convention; do not invent | — |

### Command aliases (`acad.pgp`) [S20], [S21], [S22], [S23], [S24]

| Alias | Command | Alias | Command | Alias | Command |
| --- | --- | --- | --- | --- | --- |
| `L` | LINE | `C` | CIRCLE | `A` | ARC |
| `PL` | PLINE | `REC` | RECTANG | `POL` | POLYGON |
| `E` | ERASE | `M` | MOVE | `CO` / `CP` | COPY |
| `RO` | ROTATE | `SC` | SCALE | `MI` | MIRROR |
| `O` | OFFSET | `TR` | TRIM | `EX` | EXTEND |
| `F` | FILLET | `X` | EXPLODE | `AR` | ARRAY |
| `S` | STRETCH | `H` | HATCH | `T` / `MT` | TEXT / MTEXT |
| `D` | DIMSTYLE (style dialog) | `DI` | DIST | `LI` / `LS` | LIST |
| `B` | BLOCK | `I` | INSERT | `W` | WBLOCK |
| `LA` | LAYER | `MA` | MATCHPROP | `ST` | STYLE |
| `Z` | ZOOM | `P` | PAN | `RE` | REGEN |
| `R` | REDRAW | `U` | UNDO | `Q` | QSAVE |

Alias rules: plain-ASCII `.pgp` file in the support search path (first one found wins);
`ALIASEDIT` (Express Tools) or Manage tab → Customization → Edit Aliases edits it; aliases are
**not** the same thing as keyboard shortcuts; do not copy an old `.pgp` over a new release
(you lose new aliases) — migrate instead [S21], [S22], [S23]. Shortcut keys (Ctrl/F-keys) are
defined in CUIx, not PGP [S22].

### Temporary override keys [S25], [S26]

| Key | Effect | Key | Effect |
| --- | --- | --- | --- |
| `F3` / `Shift+A` / `Shift+'` | Toggle OSNAP | `F8` / `Shift` | Toggle Ortho |
| `F9` | Toggle Snap | `F10` / `Shift+.` / `Shift+X` | Toggle Polar |
| `F11` / `Shift+Q` / `Shift+]` | Toggle Object Snap Tracking | `F12` | Toggle Dynamic Input |
| `Shift+C` / `Shift+,` | Object Snap override: Center | `Shift+E` / `Shift+P` | Override: Endpoint |
| `Shift+M` / `Shift+V` | Override: Midpoint | `Shift+D` / `Shift+L` | Disable all snapping and tracking |
| `Shift+S` / `Shift+;` | Enables Object Snap Enforcement | `Shift+W` / `Shift+[` | Toggle Placement Suggestion |
| `F6` / `Shift+/` / `Shift+Z` | Toggle UCSDETECT | `Shift+O`? | not listed — do not invent |

Mechanism: override keys are "key down" / "key up" macros; releasing the key restores the
previous system-variable state [S25]. Lesson for Scarpa: hold-to-override (Shift = ortho) is a
cheap, loved 2D convention — copy `Shift` ortho and `Shift+right-click` one-shot snap first.

---

## 11. Mouse conventions, selection, selection cycling, rollover

### Mouse map [S27], [S28], [S38], [S30], [S31], [S35], [S40]

| Input | AutoCAD effect | Notes / sysvar | Priority |
| --- | --- | --- | --- |
| Left click (no command) | Select object under pickbox (pre-selection); click empty space clears selection | Pickbox hover highlights first | P0 |
| Left click (in command) | Pick point / choose option / press button | — | P0 |
| Right click | Context-dependent: end a command (Enter), open shortcut menu, or open the Object Snap menu | `SHORTCUTMENU`; time-sensitive right-click: quick click = Enter, long press = menu | P0 |
| Right-click menu modes | Default (no selection/no command): Repeat Last Command or Shortcut Menu; Edit (selection, no command): Repeat or Shortcut Menu; Command mode (in command): Enter, Shortcut Menu always, or Shortcut Menu only when options exist | Right-Click Customization dialog (Options → User Preferences) | P1 |
| Wheel roll | Zoom in/out; default step 60% | `ZOOMFACTOR`, `ZOOMWHEEL` | P0 |
| Wheel double-click | Zoom Extents | — | P0 |
| Wheel press-drag | Pan | `MBUTTONPAN=1` | P0 |
| Ctrl + wheel press-drag | Pan (joystick) / swivel camera when `MBUTTONPAN=0` | 2D: just pan | P1 |
| Wheel click | Object Snap shortcut menu when `MBUTTONPAN=0` | — | P2 |
| Shift + right-click | Object Snap one-shot shortcut menu | — | P1 |
| Shift + left click | Widely used to add/remove objects from a selection set, but **not confirmed in the fetched sources — verify against AutoCAD before shipping** | — | P2 |
| Shift+Space | Cycle through overlapping candidates at the cursor | with selection cycling | P0 |
| Ctrl+W | Toggle selection cycling | `SELECTIONCYCLING` | P0 |
| Ctrl+click | (Lock UI) hold Ctrl to temporarily unlock palettes | not a selection modifier in 2D | P2 |
| Right-click ribbon/tab/toolbar | Show/hide tabs, panels, toolbars; Add to QAT | — | P1 |
| Right-click status-bar button | Open that toggle's settings (Dynamic Input Settings, Selection Cycling settings…) | — | P1 |
| Hover (no click) | Rollover tooltip with selected properties of the object under the cursor; pickbox highlight | `ROLLOVERTIPS` (initial 1) | P1 |
| Drag left→right | **Window** selection: only objects entirely enclosed | — | P0 |
| Drag right→left | **Crossing** selection: objects enclosed *or crossed* | Hard-coded; cannot be swapped | P0 |
| Click-move-click | Rectangular selection with two clicks (instead of drag) | — | P1 |
| Click-drag-release | **Lasso** selection | — | P2 |

### Selection cycling in detail [S30], [S31], [S35]

| Aspect | AutoCAD behaviour |
| --- | --- |
| What it is | When the cursor hovers over/selects an object that overlaps others, show an overlap **badge** icon; click to open a small **selection dialog** listing the candidates, grouped by object type; pick one |
| Default state | Overlap display is **turned off by default**; when on, settings choose whether a badge and/or the Selection dialog displays on hover/selection (Scarpa recommendation: badge on hover, click opens the candidate dialog) |
| Ways to cycle | `Shift+Space` cycles candidates at the cursor; or choose from the Selection dialog |
| Settings | Right-click the status-bar button → selection cycling settings (badge vs dialog trigger) |
| Why it matters for a plan | A 2D plan is dense with collinear/overlapping walls, hatches, dimensions, text: cycling and pre-selection highlight are the only sanity-preserving pick tools |
| Scarpa extension | Candidate list should show entity id, layer, state (`confirmed`/`proposed`) and provenance, then select exact id — never a fuzzy "closest" guess |

### Rollover tooltips and Quick Properties [S36], [S37]

| Aspect | AutoCAD behaviour |
| --- | --- |
| Rollover tooltips | Hovering an object in the drawing area shows a tooltip with the current values of a configurable set of properties for that object type; controlled per object type and property in the CUI editor; `ROLLOVERTIPS` toggles |
| Quick Properties | A compact, customisable subset of Properties shown on selection, near the cursor; collapsible/expand-on-rollover behaviour |
| Tooltips in general | Basic tooltip on hover, expanded tooltip on continued hover; toggled in Options → Display → Show Tooltips [S5] |
| Scarpa use | Rollover = layer, state, provenance, sensed residual; never a number the kernel did not compute |

---

## 12. Plotting workflow — `PLOT`, page setup, plot styles

### The workflow AutoCAD teaches [S62], [S63], [S106], [S110], [S64]

1. Draw at full size in **model space**.
2. Create/finish a **layout** (paper space): page setup (plotter, paper size, orientation), title
   block, layout viewport(s) at an explicit scale, notes/dimensions/tables [S58], [S62].
3. `PLOT` (or `Ctrl+P`, QAT Plot button): choose device, paper, area, offset, scale, plot style
   table and options; **Preview**; plot/apply to layout [S64], [S110].
4. For many sheets: `PUBLISH` or `EXPORTPDF`, or Publish from Sheet Set Manager [S71], [S72], [S75].

### `PLOT` dialog fields [S64]

| Group | Field | AutoCAD options / meaning | Scarpa priority |
| --- | --- | --- | --- |
| Page setup | **Name / Add** | List of saved named page setups in the drawing; `Add` saves current dialog settings as a named page setup (managed in Page Setup Manager) | P1 |
| Printer/Plotter | **Name** | PC3 plotter configs or system printers | P0 (PDF/plot-to-file pseudo-device) |
| Printer/Plotter | **Properties** | Opens Plotter Configuration Editor (PC3) | P2 |
| Printer/Plotter | **Plot to File** | Output to a file instead of a device; OK then opens the file dialog | P0 |
| Printer/Plotter | **PDF Options** | Shown only for PDF-generating PC3; set PDF purpose/quality | P2 |
| Printer/Plotter | **Partial Preview** | Shows effective plot area relative to paper and printable area; tooltip gives paper size and printable area | P1 |
| Paper size | **Paper size** | Standard sizes supported by device; layout draws the **printable area as a dashed line**; warning if the device lacks the chosen size; raster output is sized in pixels | P0 |
| Copies | **Number of copies** | Disabled when plotting to file | P2 |
| Plot area | **Layout / Limits** | Layout: everything in the printable area, origin at 0,0 of the layout. Model: the drawing limits | P0 |
| Plot area | **Extents** | All geometry in the current space; may regenerate to compute extents | P0 |
| Plot area | **Display** | The current viewport view | P1 |
| Plot area | **View** | A named view saved with `VIEW` (disabled if none) | P2 |
| Plot area | **Window** | Two picked corners / coordinates; Window button becomes available | P0 |
| Plot offset | **Center the plot** | Computes X/Y offsets to centre on paper; not available when area = Layout | P0 |
| Plot offset | **X / Y** | Positive/negative offsets in plotter units on paper; relative to printable-area corner or paper edge per Options | P0 |
| Plot scale | **Fit to Paper** | Scales to fit paper; **default when plotting from Model** — displays the custom factor it chose | P2 (never on an issued sheet) |
| Plot scale | **Scale (Custom, n:n)** | Exact scale: paper mm (or inches) = drawing units; 1:1 default for layouts | P0 |
| Plot scale | **Scale Lineweights** | Scales lineweights in proportion to plot scale; normally lineweights plot at their stated width regardless of scale | P0 |
| Plot scale | SCALELISTEDIT | Edits the list of standard scales offered in the drop-down | P1 |
| Preview | **Preview** | Runs `PREVIEW`: full drawing as it will plot; exit with Esc, Enter or right-click → Exit | P0 |
| Persist | **Apply to Layout** | Saves dialog settings to the current layout's page setup | P1 |
| More options | toggle | Shows/hides plot style table, shaded viewport options, plot options, orientation | P1 |
| Plot style table | **Name / New / Edit** | Assign CTB/STB; New launches Add Plot Style Table wizard; Edit opens Plot Style Table Editor | P1 |
| Shaded viewport options | Shade plot / Quality / DPI | 3D shaded viewports only | SKIP |
| Plot options | **Plot in Background** | Background processing (`BACKGROUNDPLOT`) | P2 |
| Plot options | **Plot Object Lineweights** | Whether object/layer lineweights are plotted — **lineweight plot is opt-out-able, on by default in normal use** | P0 |
| Plot options | **Plot Transparency** | Whether transparency plots; off by default for performance; `PLOTTRANSPARENCYOVERRIDE` can override | P2 |
| Plot options | **Plot with Plot Styles** | Apply CTB/STB plot styles | P1 |
| Plot options | **Plot Paperspace Last** | Plots model-space geometry first, then paper-space geometry | P1 (equivalent: sheet frame over views) |
| Plot options | **Hide Paperspace Objects** | HIDE applies in paper space viewports (layout only) | SKIP |
| Plot options | **Plot Stamp On** + **Settings…** | Places a stamp (drawing name, layout, date/time, plot scale, etc.) at a chosen corner and/or logs it; student-version drawings always stamp | P1 (replace with register/source block) |
| Plot options | **Save Changes to Layout** | Saves dialog changes to the layout | P1 |
| Orientation | **Portrait / Landscape / Plot Upside-Down** | Paper icon = media orientation, letter icon = drawing orientation | P0 |
| Scriptable twin | `-PLOT` | Same steps as prompts; `?` lists layouts/page setups; No/Yes detailed configuration | P0 |

### Plot style tables (CTB vs STB) and half-tone [S63], [S66], [S67], [S68], [S69], [S108]

| Concept | AutoCAD rule |
| --- | --- |
| What a plot style does | Optional override of how each object/layer plots (colour, lineweight, linetype, screening…). **Only the plotted appearance is affected** — the drawing is unchanged |
| CTB (colour-dependent) | Colour of the object selects the style; cannot assign colour-dependent styles directly to objects — change the object's colour; `acad.ctb` ships monochrome etc. |
| STB (named) | Named styles assigned directly to objects or layers; style assigned to an object overrides its layer; works independently of object colour |
| `PSTYLEMODE` | System variable fixing whether the drawing uses colour-dependent or named plot styles; default plot style chosen in Options → Plot and Publish |
| Table editor columns | Colour, **Screening** (0–100% ink), **Grayscale**, **Dither**, Lineweight, Linetype, End style, Line join style, Fill style — "table view" and "form view" tabs |
| Half-tone | AutoCAD expresses half-tone as **Screening** (ink percentage) plus Grayscale conversion in the plot style table, not as a separate half-tone checkbox in PLOT; e.g. screening 50% = half ink |
| Plot transparency warning | Transparency disabled by default for performance; must be ticked to plot transparent objects (and PDF viewers may mis-render transparent objects/wipeouts) [S64], [S71] |
| Scarpa tie-in | Plot style tables are AutoCAD's "plot-time re-skinning": exactly the hook for a `PROPOSED` ghost layer style that can never be selected for an issued sheet. In Scarpa the gate lives in Blood's `svg.blood`, not in a CTB — the CTB must merely not undo it |

### Plot stamp fields (Plot Stamp dialog) [S63], [S64]

| Aspect | AutoCAD behaviour | Scarpa |
| --- | --- | --- |
| Content | Drawing name, layout name, date and time, plot scale, and so on | Replace clock-dependent fields with deterministic register block (no clock/randomness in issued output per v0 contract) |
| Placement | Specified corner of each plot; and/or logged to a file | Title/register block at bottom of sheet |
| Student stamp | Drawings from a Student Version always stamp "PRODUCED BY AN AUTODESK STUDENT VERSION"; `STUDENTDRAWING` reports it | Analogue: a `PROPOSED` / `UNCLAIMED` stamp that cannot be switched off while proposed entities or uncalibrated paper exist |

---

## 13. `PUBLISH`, `EXPORTPDF`, sheet sets, DWF/PDF, revisions

### Which command for which job (Autodesk's own guidance) [S71]

| Job | Recommended command |
| --- | --- |
| Export model space or a single layout to PDF | `PLOT` or `EXPORTPDF` |
| Export **all layouts** of a drawing to PDF | `EXPORTPDF` |
| Export selected layouts of one drawing | `PUBLISH` |
| Export model space + selected layouts | `PUBLISH` |
| Export multiple drawing files | `PUBLISH` |
| Export a sheet set to PDF | Sheet Set Manager → Publish to PDF |
| Scripted/CI plotting | `-PLOT` [S70] |

### `PUBLISH` dialog [S72], [S73], [S74]

| Group | Option | Meaning | Priority |
| --- | --- | --- | --- |
| Publish To | **Plotter Named in Page Setup** | Uses each sheet's page-setup device (paper or plot files) | P1 |
| Publish To | **DWF / DWFx / PDF** | One multi-sheet electronic file | P1 (PDF only) |
| PDF preset | **PDF Preset** | Loads a PC3 preset (quality/file-size purpose) | P2 |
| Options | **Publish Options / Sheet Set Publish Options** | Per-device publish settings | P2 |
| Sheet list | Add sheets (current drawing layouts, other drawings, sheet sets), reorder, rename, copy | Builds the drawing set; saved as a **DSD** file for republishing (replace/append) | P1 |
| Output | **Publish Output** | Single-sheet vs multi-sheet file; ignored (single file) when publishing to DWF/DWFx/PDF | P1 |
| Output | **Precision** | DPI optimisation presets (manufacturing / architecture / civil / custom) | P2 |
| Output | **Send in reverse order** | Paper sets only | P2 |
| Output | **Open in viewer when done** | Launches viewer | SKIP |
| Background | Background publishing | Option in Options → Plot and Publish | P2 |
| Auto publish | **Auto Publish** | Create a PDF/DWF when saving/closing, fully automatic or prompted | P2 |

### `EXPORTPDF` [S71], [S78]

| Aspect | Behaviour |
| --- | --- |
| Scope | Multi-sheet PDF and access to page setup overrides in one dialog |
| Presets | Named groups of PDF settings stored as PC3 files (file size vs quality vs functionality) |
| Wireframe limitation | Wireframe viewports are exported as PDF path objects; PDFs with transparent objects/wipeouts may mis-print from Acrobat defaults |

### Sheet Set Manager [S75], [S76], [S77], [S79], [S80], [S81], [S122]

| Concept | AutoCAD behaviour |
| --- | --- |
| Sheet | A selected layout from a drawing file; any layout can be imported as a numbered sheet |
| Sheet set | Named, organised collection of sheets from several drawings, managed as one unit (organise, transmit, publish, archive) |
| Sheet List tab | Sheets arranged into **subsets** (tree) |
| Sheet Views tab | Views arranged into **categories**; drag views to recategorise |
| Model views | Views of model space that can be placed on sheets via view labels |
| Publish | From Sheet Set Manager publish the whole set, a subset, or one sheet — more efficient than the Publish dialog; reverse order supported; publish in background |
| Sheet list table | A table placed on a sheet (title, subsets/sheets included, columns) linked to the sheet set so it updates when sheets are added; default columns Sheet Number + Sheet Title, columns addable/removable/reorderable; sheet-set custom properties and title-block attributes (`CurrentSheetSetCustom`, `CurrentSheetNumber`, `CurrentSheetTitle`, revision number/date fields in the sheet list table data) feed title blocks |
| Revision tracking | Core AutoCAD carries revisions through **sheet-set custom properties, sheet list table columns and title-block attributes**; editing revisions across every sheet of a set is manual enough that third-party "Sheet Set Revision Manager" exists to edit sheet revisions and auto-update the revision schedule [S81], [S122]. There is no AutoCAD-native "proposal state" or entity-level review ledger |
| Transmit / archive | Package a sheet set for transmission/archiving from the Sheet Set Manager |
| Command surface | Sheet-set work has its own command family (Sheet Set Manager, sheet-list table and publish commands) [S120] |

---

## 14. Where agent-appropriate extensions fit (without breaking AutoCAD idiom)

Autodesk has already put an AI assistant into AutoCAD, which gives us the sanctioned seat:
the **Autodesk Assistant** icon sits in **InfoCenter (upper right)**, opens a **palette**, and in
2025 was described as "AI-guided self-service" plus support options [S103], [S104], [S127]; the
2027 help describes prompting to "check standards, get drawing info, select objects, and get
help", with a toolbar along the top and some features labelled **Tech Preview** with "results may
not be accurate" [S102], together with published prompting tips [S126]. Scarpa's agent must be strictly stronger on honesty: **nothing the model says
is a measurement, and nothing it proposes becomes confirmed without the architect**.

| Extension | AutoCAD surface it must use | What it does in Scarpa | Hard rules |
| --- | --- | --- | --- |
| **Agent commands on the command line** | Command line (P0): a command name, prompts with `[options]`, Enter/Space to commit, Esc to cancel, Up-arrow history, suggestions list | E.g. `PROPOSE` / `RECONCILE` / `ACCEPT` / `REGISTER` as first-class commands (typed, aliasable, scriptable); agent intents are commands with explicit prompts, never a separate chat-only side door | No hidden state: every prompt, default and refusal appears in the prompt/history; typed refusals (`scarpa-loop for <path>: <reason>` style) are echoed; commands are undoable via the command/undo journal |
| **Command suggestion list** | Autocomplete list with Search Content (blocks, layers, styles) [S13], ranked by usage [S14] | Suggestions surface layers, blocks and **commands**; typing `accept` completes `ACCEPT`; optional "proposed" filter; named-object completion lets the user type a layer/block name | Usage-ranked reordering must not reorder command semantics; suggestion list never auto-executes |
| **Proposal review queue** | **Palette** (dock right, auto-hide/transparency, Ctrl+<n> toggle) — the Markup Set Manager analogue [S46], [S47] | A "Proposals" palette: list of proposed entities/changes with entity id, kind, layer, provenance (sensed/agent), residual, confidence, proposed value vs current value; accept/reject per item or all; register counts `FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed` at top; click item → zoom to exact geometry | `PROPOSED` is an entity **state**, not a layer colour; accepting is an explicit named edit (journaled, undoable); bulk accept is explicit; proposal never changes number/geometry without confirmation |
| **Contextual ribbon tab for selection** | Contextual ribbon tab that appears only for a selection [S59] | When proposed entities are selected: a **Proposed** contextual tab with Accept, Reject, Explain, Measure (kernel-computed), Show provenance | Contextual tab is a shortcut, not the only path (command line + palette always work) |
| **Dynamic input / cursor tooltip** | Dynamic input tooltip: pointer/dimension/prompt components, F12 [S15] | While drawing or editing: live **kernel-computed** distance/angle/residual; under the cursor when hovering a sensed point: `residual 0.42 mm · ESTIMATE · unclaimed` | Numbers only from Blood/Rust, never from the LLM; label estimates as estimates; never display inferred semantic labels as facts |
| **Ghost overlay for proposed geometry** | Drawing-area overlay; paper-space vs model-space; plot style table | Proposed entities drawn in the v0-contract ghost style (dashed `#7C3AED` + `PROPOSED` marker) with selection cycling aware of confusion between confirmed and proposed twins | Ghost is never styled as issued; plot dialog and publish show a blocking/annotated `PROPOSED p` warning; Blood's `svg.blood` gate is the authority |
| **Register status chip** | Status bar, next to Workspaces/Annotation controls | A compact readout `FACTS 0 · DERIVED n · ESTIMATES 0 · PROPOSED p · not claimed` opening the register panel; mirrors the plot title block | The same register string must appear in status, palette, plot preview and issued sheet — one vocabulary |
| **Paper-in / redline** | Markup Set Manager palette, rollover tooltips, selection cycling | Sensed drawing imported as `PROPOSED` with provenance, calibration (`known|unclaimed`) and per-entity residual; a "Sensed" palette grouped by source | Sensed geometry never auto-accepted; calibration `unclaimed` must be visible wherever scale is displayed; no silent `1:100` |
| **Chat / explain** | InfoCenter assistant-like palette, clearly labelled as assistant (Tech Preview–style label where applicable) [S102], [S104] | Ask "what changed?" / "why is this wall off by 12 mm?" → answer cites entity ids and kernel-computed numbers; offers a **PROPOSED** command to run, never executes it | Chat panel is optional and collapsible; never blocks the drawing area; transcript does not print; assistant text is never a fact source in the register |
| **Lock/protect confirmed work** | Layer lock, Isolate Objects, Lock UI | Confirmed entities lockable; agent works in a proposal layer/overlay; "Isolate proposed" toggle | Confirm-before-mutate is non-negotiable; undo must reveal whether an edit was proposed or issued |
| **Shortcuts for the loop** | `acad.pgp`-style alias file stored as Blood text | Ship aliases for the loop commands (`PA` propose-accept? `AC` accept, `RG` register, `PR` props, `PL` plot…) | Follow PGP rules (plain text, first found wins, documented), and never shadow standard aliases |

---

## 15. Priority matrix for the 2D plan product

Legend: **P0** = copy in the v0 UI; **P1** = next, needed for comfortable daily use; **P2** =
later/nice; **SKIP** = out of scope for a 2D paper↔plan tool.

| Area | P0 | P1 | P2 | SKIP |
| --- | --- | --- | --- | --- |
| Window | Title bar with drawing name + state; drawing area; command line; status bar; **Clean Screen Ctrl+0** | File tabs; Start tab; QAT (Undo/Redo history, Plot, Save); ribbon Home/View/Output subsets; context-sensitive help | Application menu + Command Search; legacy menu bar; classic toolbars; InfoCenter | 3D workspaces, web/mobile entries |
| Ribbon | Home (Draw/Modify/Layers/Properties), View, Output tabs | Minimize states; panel slide-outs; contextual tab for selection; galleries for layer/linetype/plot style | Floating panels; fold panels; CUI editor | Parametric tab, 3D ribbon tabs, Action Recorder, CAD Standards |
| Palettes | Properties (Ctrl+1), Layers, Proposals/Register (Scarpa), Command Line (Ctrl+9) | Tool Palettes (Ctrl+3), Blocks, Sheet Set Manager (Ctrl+4), Markup Set Manager analogue (Ctrl+7), Quick Properties | DesignCenter (Ctrl+2), QuickCalc, anchor/auto-hide/transparency parity, Lock UI | Materials, dbConnect (Ctrl+6) |
| Drawing area | Crosshair + pickbox, pre-selection highlight, grips, X/Y paper triad, cursor coordinate readout | Selection cycling badge + list; rollover tooltip (layer/state/residual); rubber-band previews | Viewport controls (named views), lasso | ViewCube 3D, SteeringWheels 3D, Orbit, ShowMotion, visual styles |
| Navigation | Wheel zoom (60% step, cursor anchored), wheel-drag pan, double-click wheel = extents, `Z`/`ZOOM` Window/Extents/Previous, `P`/`PAN`, `REGEN`, `REDRAW` | `ZOOM` Object/Scale/All; transparent `'ZOOM`; named views | Dynamic/Center ZOOM; realtime shortcut menu | Orbit/walk/fly |
| Status bar | Coordinates, Model/Paper, Grid, Snap, Ortho, Polar, OSNAP, Object Snap Tracking, Dynamic Input, Lineweight, Selection Cycling, Annotation/Plot scale readout, Workspace menu, Clean Screen, **Register chip** | Units, Isolate Objects, Lock UI, Transparency, Customization menu | Quick Properties, annotation scale trio, viewport scale sync, Graphics Performance | 3D Object Snap, Dynamic UCS, Gizmo, Infer Constraints, Isometric Drafting, Selection Filtering (3D), Annotation Monitor |
| Command line | Prompt with `[options]` and `<defaults>`, Enter **and** Space commit, Esc cancel, aliases (`.pgp`), autocomplete + suggestion list, Up/Down history, Recent commands, F2 history, repeat via Enter, `'` transparent commands, `-`-prefixed scriptable twins | `INPUTHISTORYMODE`, Input Settings toggles, named-object search (layers/blocks), command search field | Synonyms/AutoCorrect learning; docked/floating transparency controls | Tablet mode |
| Dynamic input | Tooltip near cursor: prompt + kernel distance/angle fields; F12 toggle; Up/Down recall; right-click settings | Independent toggle of pointer/dimension/prompt parts | Hold F12 to suspend | — |
| Keyboard/mouse | F2, F3, F7–F12 subset, Ctrl+0/1/3/4/9, Ctrl+Z/Y, Ctrl+P, Ctrl+S/O/N, Ctrl+W, Shift+Space, Shift (ortho override), Shift+right-click, right-click modes | Ctrl+A, clipboard, Ctrl+Tab/PgUp/PgDn, customisable aliases, temporary override key table | Ctrl+R, Ctrl+Shift+A groups, shortcut editor | 3D F4/F5/F6, 3D subobject keys, VBA |
| Spaces & sheets | Model tab + Layout tabs (at least one), paper/model toggle, explicit sheet size and scale, title block, page setup (paper, orientation, scale 1:1 layout), `PLOT` to PDF/plot file | Multiple layouts, layout tab menu, viewports + viewport scale/lock, named page setups, Page Setup Manager, annotative scale display | Maximize viewport, Viewport Scale Sync, AutoScale | Hidden-line/shaded viewport options |
| Plot | PLOT dialog core: printer/PDF, paper size, plot area (Layout/Extents/Window/Limits), offset + centre, exact scale n:n, orientation, **Plot Object Lineweights**, Preview, Apply to Layout, Plot to File | Plot style table (CTB/STB) select + edit (screening/grayscale/dither/lineweight), Plot with Plot Styles, Plot Paperspace Last, plot stamp → **register block**, `-PLOT`, Save Changes to Layout, PDF presets | Plot in Background, Plot Transparency, copies, partial preview | Shaded viewport options, DPI quality |
| Output sets | PDF export of current layout at scale with register intact | `EXPORTPDF` (all layouts), `PUBLISH` (sheet list, multi-sheet PDF, DSD), Sheet Set Manager basics | Auto Publish, precision presets, transmit/archive | DWF/DWFx (support only if free), reverse order, open-in-viewer |
| Model state | `confirmed`/`proposed` state on every entity, register line in status + plot, `PROPOSED` ghost never issued, accept as explicit journaled edit | Proposal review palette, provenance/residual tooltips, paper calibration badge (`known`/`unclaimed`) | Revision clouds/redline import as proposals | Entity-level "revision tracking by sheet number" mimicking AutoCAD's manual sheet-set revisions |

---

## 16. Must-copy-first specification (the exact first UI)

### 16.1 Window layout (1024×640 minimum, clean hierarchy)

```
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ [A]  QAT: [New][Open][Save][Plot] │ [Undo ▾][Redo ▾]     scarpa-plan — kitchen-a3.plan  │  title bar + drawing name + state chip
├───────────────────────────────────────────────────────────────────────────────────────┤
│ [Home] [Insert] [Annotate] [View] [Output]                            (Minimize ▴▾)   │  ribbon tabs
│  ┌─ Draw ─────┐ ┌─ Modify ───┐ ┌─ Layers ───────┐ ┌─ Properties ──┐ ┌─ Register ──────┐│  ribbon panels
│  │ Line ⌄     │ │ Move  Copy │ │ [0 ▾]  ▣ ▢ 🔒 │ │ [ByLayer ▾]   │ │ FACTS 0 DERIVED ││
│  │ Polyline   │ │ Rotate Trim│ │ Layer Properties│ │ [ByLayer ▾]   │ │ n  PROPOSED p   ││
│  └────────────┘ └────────────┘ └────────────────┘ └───────────────┘ └─────────────────┘│
├──────────────┬────────────────────────────────────────────────────────┬───────────────┤
│ Proposals    │                                                        │ Properties    │
│ (palette,    │                DRAWING AREA  (crosshair+pickbox)       │ (Ctrl+1)      │
│  dock right, │                                                        │               │
│  auto-hide)  │   [Viewport controls ▾]                  [paper 1:1]   │ Layer  [0 ▾]  │
│ ─────────────│                                                        │ Color  …      │
│ ▸ p12 line   │            ╲              ╱   ← proposed ghost #7C3AED  │ Linewt 0.25   │
│ ▸ p13 circle │             ╲            ╱      dashed, labelled       │ State  prop.  │
│ FACTS 0      │              ╲  X        ╱     (UCS/paper triad ↙)     │ Provenance    │
│ DERIVED 14   │               ╲        ╱                              │ Residual      │
│ PROPOSED 3   │                                                        │               │
├──────────────┴────────────────────────────────────────────────────────┴───────────────┤
│ Command: _line  Specify next point or [Undo]:  (prompt line, history 1–3 rows)        │  command line (docked BL)
│  Recent ▾   [Line]  [Polyline]  [Accept]  [Register]  …                               │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ [Model][Layout1][+]  ─────────────────────────────────────────────────────────────────│  model/layout tabs
│ 12.345, 67.890  [▣Grid][Snap][Ortho][Polar][OSNAP][TRACK][DYN][LWT][⌕Cycling] │ FACTS 0·DERIVED 14·PROP 3 │ ⚙Drafting │ ⛶ │  status bar
└───────────────────────────────────────────────────────────────────────────────────────┘
```

- Top: title bar (drawing name + state chip) → ribbon tabs → ribbon panels. **One row of tabs +
  one row of panels** is the whole ribbon at P0; minimize states land at P1.
- Left/right palette columns are **optional and auto-hide**; the drawing area is never resized
  below usable width when anchored palettes open over it (AutoCAD anchor semantics) [S40].
- Bottom-left: Model / Layout1 / `+`, then command line above the status bar (AutoCAD puts
  layout tabs at bottom-left of the drawing area and the command line below them; docked
  command line default at bottom-left) [S1], [S54], [S10].
- Bottom-right: status bar toggles, then Workspace gear, then Clean Screen.

### 16.2 Status bar toggles to ship first — exact order and defaults

Order mirrors AutoCAD's status bar (left → right); defaults are Scarpa's safe drafting start (a
subset of AutoCAD's Drafting & Annotation status bar; factory states differ per template, so
ship explicit defaults and persist user choice per workspace):

| Order | Button | Key | Scarpa default | Notes |
| --- | --- | --- | --- | --- |
| 1 | Coordinates readout (paper mm, 3 decimals) | — | shown | Never truncated like AutoCAD's 4-decimal default? Keep paper mm with 3 decimals per v0 contract |
| 2 | Model / Paper | click | Model | Shows `Layout1` name when in paper |
| 3 | Grid | F7 | **off** | Cosmetic only; grid never implies scale |
| 4 | Snap | F9 | **off** | Grid snap (5 mm step default, configurable) |
| 5 | Ortho | F8 | **off** | Hold `Shift` to override temporarily |
| 6 | Polar | F10 | **off** | 15°/30°/45°/90° presets |
| 7 | 2D Object Snap | F3 | **on** | Endpoint, Midpoint, Center, Intersection, Perpendicular, Nearest |
| 8 | Object Snap Tracking | F11 | **on** | Alignment paths from acquired points |
| 9 | Dynamic Input | F12 | **on** | Prompt + kernel distance/angle in cursor tooltip |
| 10 | Lineweight | — | **off** | Toggle shows layer lineweights; plot uses real weights |
| 11 | Selection Cycling | Ctrl+W | **off** (badge mode ready) | Badge on overlap; click for candidate list with id/state |
| 12 | Annotation / Plot Scale readout | — | `1:1` in layout, `model 1 mm = 1 mm` | Read-only chip; no "Fit" on issued sheets |
| 13 | Isolate Proposed (Scarpa) | — | off | Hides confirmed or proposed set; never changes state |
| 14 | **Register chip** (Scarpa) | click | always shown | `FACTS 0 · DERIVED n · ESTIMATES 0 · PROPOSED p` + `not claimed: …`; click opens register |
| 15 | Workspace menu (⚙) | — | `Drafting & Annotation` | Save Current As; Workspace Settings |
| 16 | Clean Screen | Ctrl+0 | off | Hides ribbon/toolbars/palettes **except command line**, like AutoCAD [S6] |

Deliberately **not** in the first status bar: 3D Object Snap, Dynamic UCS, Gizmo, Infer
Constraints, Isometric Drafting, Selection Filtering (3D), Gizmo, Graphics Performance,
Transparency, Quick Properties, Maximize Viewport, Viewport Lock/Scale Sync, Annotation Monitor,
Units (put units in drawing settings/page setup). They exist in the **Customization** menu only
when implemented; never render dead toggles.

### 16.3 Command line behaviours to copy first

| # | Behaviour | Exact requirement |
| --- | --- | --- |
| 1 | Idle prompt | Shows `Command:` with the input caret; prompt line always visible (Clean Screen keeps it) |
| 2 | Command prompt shape | `Specify next point or [Undo/Close]:` — options in square brackets, shortcut letter capitalised, **clickable**; defaults in `<angle brackets>` (`Enter number of sides <4>:`) [S10] |
| 3 | Commit keys | **Enter and Spacebar both commit** a typed command/entry; in text editing (TEXT/MTEXT/attribute/dimension override), Space and Enter insert text instead of repeating/committing [S10], [S11], [S91] |
| 4 | Cancel | `Esc` cancels the active command; a second `Esc` (or Esc at idle) clears the selection; `Ctrl+[` also cancels |
| 5 | Option selection | Typing the capital letter (any case) + Enter selects an option; clicking the option text in the prompt works too |
| 6 | Repeat | Enter/Space at an empty prompt repeats the last command; `MULTIPLE <cmd>` repeats through prompts; right-click repeat only per settings |
| 7 | Aliases | Ship `acad.pgp`-compatible alias table (L, C, A, PL, REC, E, M, CO, RO, SC, O, TR, EX, F, X, Z, P, RE, R, U, H, T, D, B, I, LA, MA…) plus loop aliases (AC accept, RG register, PR properties, PL plot) |
| 8 | Autocomplete + suggestions | From the first letters, a suggestion list appears above/below the prompt; Enter accepts the highlighted completion; ranking favours most-used; includes named objects (layers, blocks) and can be filtered; `Tab` cycles system variables/explicit names; list never blocks typing a full name |
| 9 | History | Up/Down arrows cycle recent commands/input at the prompt; a Recent Commands button left of the input; history rows visible during multi-step commands (default 1, up to 50 configurable) |
| 10 | F2 | `F2` opens the expanded command history / Text window; closing returns to the prompt |
| 11 | Recent input markers | `INPUTHISTORYMODE`-equivalent: recent point inputs can be recalled and optionally marked in the drawing |
| 12 | Scriptable twins | Every dialog command has a `-`-prefixed prompt-only twin (`-PLOT`, `-LAYER`…) that runs identically and is what Scarpa's CLI/tests drive (`-PLOT` → `scarpa-loop render`) |
| 13 | Transparent commands | `'ZOOM`, `'PAN` (and `'REGEN`? no — REGEN is not transparent) run inside another command with the apostrophe prefix; `ZOOM All` is refused transparently, matching AutoCAD [S82] |
| 14 | Echo + errors | Every command echoes in history; unknown command prints `Unknown command "XYZ".` and a suggestion for the nearest alias; typed refusals never partially execute and never print a number that was not computed |
| 15 | No hidden prompts | Ribbon property pickers may suppress prompt spam like AutoCAD [S10], but the change still appears in history and in the undo journal |
| 16 | Command-line-driven proposals | `ACCEPT`/`REJECT` prompts echo entity ids and the register deltas; accepting prints the new register line (`register FACTS 0 / DERIVED n / ESTIMATES 0 / PROPOSED p / not claimed: …`) |

---

## 17. Top UI pitfalls to avoid

1. **Turning `PROPOSED` into a layer colour or dashed linetype.** AutoCAD has no proposed
   state; if performs the same trick as a ghost layer, the plot/CTB/paper-space machinery will
   eventually print it as issued. State lives on the entity; the ghost style is a rendering of
   state, and Blood's plot gate must be the authority (§14, [S63], [S66]).
2. **Letting the agent mutate confirmed geometry.** Every accept/move/add must be an explicit,
   journaled named edit (undoable), never a side effect of an assistant message or a sensed
   import. Confirmed never silently changes.
3. **LLM numbers on screen.** Dynamic input, coordinate readout, rollover tooltips, dimensions
   and register counts are kernel-computed. Residual is an estimate and says so; semantic labels
   (wall/door) are `not claimed` and never rendered as facts.
4. **"Fit to Paper" on a calibrated sheet.** AutoCAD defaults model-space plots to *Fit to
   Paper* [S64]; for Scarpa an issued sheet always carries an explicit scale (n:n), and
   "unclaimed" calibration blocks scale claims rather than guessing 1:100 (repo non-negotiable).
5. **Hiding the command line or replacing it with chat.** AutoCAD users type `L`, `TR`, `Z`,
   press Space, read `[options]`. A chat-only UI breaks the muscle memory that makes the product
   "AutoCAD-like". The assistant is an addition to InfoCenter/palette, not a replacement [S102].
6. **Breaking Enter/Space/Esc semantics.** Space = Enter outside text editing; Enter accepts the
   `<default>`; Esc cancels then clears selection; empty Enter repeats. Any deviation must be a
   deliberate, documented option.
7. **Hijacking right-click.** AutoCAD makes right-click context-sensitive (Enter vs shortcut
   menu vs Object Snap menu; `SHORTCUTMENU`, time-sensitive click) [S28], [S29]. Pick one sane
   default (right-click = Enter during a command, shortcut menu at idle / on selection) and
   expose the switches.
8. **Selection cycling always on (or never on).** AutoCAD ships overlap display off [S30];
   inverted, it makes every click on overlapping plan linework a modal choice. Ship badge mode,
   `Shift+Space` cycling, and an explicit candidate list with entity id and state.
9. **Palettes that block or resize the drawing.** Follow dock / anchor / auto-hide /
   transparency / Lock UI rules [S40]; at minimum make every secondary palette collapsible,
   auto-hidable, and togglable by `Ctrl+<n>`, and remember workspace state.
10. **Rendering dead or 3D toggles.** Do not clone the status bar wholesale (3D snaps, Dynamic
    UCS, Gizmo, Isometric drafting); every visible button must do something real, otherwise the
    trust in the register chip next to it is eroded.
11. **Losing the plot preview and printable-area truth.** AutoCAD shows paper, printable area
    dashed, partial preview, and a full `PREVIEW` [S64]. A plot that silently clips geometry or
    ignores lineweights/screening destroys paper-loop fidelity.
12. **Confusing plot-time appearance with document state.** Plot style tables (CTB/STB) only
    change the plot, not the drawing [S63]. Never let a plot style table change what is
    `confirmed`; screening/grayscale/half-tone are presentation, not evidence.
13. **Clock- or locale-dependent "stamps".** AutoCAD plot stamps carry date/time [S63]; Scarpa's
    v0 contract demands byte-identical SVG for the same input. Use a register/source block, not
    a timestamp, as the stamp.
14. **Overwriting aliases or shortcuts silently.** PGP aliases are plain text with first-found
    precedence [S20]; never shadow standard AutoCAD aliases (L, C, Z, P, TR, EX, M, CO, RO, SC,
    E, O) with loop commands, and document every added alias.
15. **Model/Paper ambiguity in the status bar.** Always show which space is active, which
    layout, and the plot scale; AutoCAD's Model/Paper button and layout tabs exist precisely to
    prevent "drawing in the wrong space" errors [S6], [S54], [S58].
16. **Tooltip spam / hover jitter.** Follow AutoCAD's basic-then-extended tooltip escalation and
    delay [S5]; rollover tooltips should be dismissible and light (layer, state, provenance,
    residual), not modal cards that cover the geometry being inspected.
17. **Unseen destructive bulk operations.** "Accept all" and "Publish" must preview the
    consequence (counts, sheets, register delta) and be undoable; a DSD-like saved set makes
    repeat publishes reviewable [S73].
18. **Cleaning the screen except the command line.** Copy Ctrl+0 faithfully: ribbon/toolbars and
    palettes hide, the command line stays [S6]; do NOT hide the command line in "focus mode".

---

## 18. Source list (URLs)

Autodesk Help — AutoCAD Core / Customization / Did You Know / Getting Started / OnBoarding (2024–2027):

| ID | Title | URL |
| --- | --- | --- |
| S1 | Tour the AutoCAD UI (OnBoarding, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN1.html |
| S2 | AutoCAD Interface Overview (learning path) | https://download.autodesk.com/us/autocad/learningpath/interface_overview/Interface_Overview_ACAD.htm |
| S3 | About the Ribbon (2025) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-D20EF1D7-4135-48A7-B68E-65BF3BFF3D70.htm |
| S4 | To Display and Control the Display State of the Ribbon (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-627FCA86-38B1-404B-BB09-9FC3348B54F2.htm |
| S5 | About Tooltips (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DFC70450-E90B-4993-99E8-9F164F1BA8B4.htm |
| S6 | Status Bar Quick Reference (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E3B34B0A-EA98-45E9-937A-BF5FEF4152DB.htm |
| S7 | About the Status Bar (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C5C9380F-5469-4858-B306-B1BFFC19C0A9.htm |
| S8 | To Work With the Status Bar (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-9B416455-D3C9-4799-9433-AC1384F43138.htm |
| S9 | The Status Bar (Did You Know, 2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-0E4DE630-C2D9-4C0B-889B-16774D8AB1EE.htm |
| S10 | About Entering Commands in the Command Window (2027) | https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-BB0C3E79-66AF-4557-9140-D31B4CF3C9CF.htm |
| S11 | To Work With Entering Commands (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-945C8F74-064C-4EA6-99E1-232E6003CE27.htm |
| S12 | To Work With Command Window Appearance and History (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E33E9B0F-2077-4B66-9370-4030F69407F7.htm |
| S13 | To Work With the Command Line Suggestion List (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-74478DCE-92D4-49B1-93E9-DCF09D57FA0D.htm |
| S14 | About Searching for Commands (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D89B73C9-E124-4D22-AC72-0D0C53734C72.htm |
| S15 | About Using Dynamic Input Tooltips (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3EBD4C17-F0A5-49FA-B131-4AABE2E727DB.htm |
| S16 | How to enable or disable dynamic input in AutoCAD (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-enable-or-disable-dynamic-input-in-AutoCAD.html |
| S17 | Shortcut Keys Reference (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-B6A9C126-230D-47F5-8973-464BC80E3736.htm |
| S18 | AutoCAD Keyboard Commands & Shortcuts Guide | https://www.autodesk.com/shortcuts/autocad |
| S19 | AutoCAD 2024 Shortcuts Guide (PDF) | https://damassets.autodesk.net/content/dam/autodesk/www/shortcuts/autocad/autocad-shortcut-guide-en.pdf |
| S20 | About Command Aliases (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-BD3AD667-EBFC-4C0A-A691-C07D4436DAB0.htm |
| S21 | To Manage Command Aliases (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-D4CACED6-DFBA-43C3-BC42-8D980AB3AE75.htm |
| S22 | Command Aliases, Shortcut Keys, and AutoCorrect (Did You Know, 2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-D2B4BF16-B1F7-4EF2-89AF-88ACE85FAD73.htm |
| S23 | AutoCAD Command Aliases (Autodesk blog) | https://www.autodesk.com/blogs/autocad/autocad-command-aliases |
| S24 | Work Faster in AutoCAD: Essential Keyboard Shortcuts and Commands (Autodesk blog) | https://www.autodesk.com/blogs/autocad/work-faster-in-autocad-essential-keyboard-shortcuts-and-commands |
| S25 | About Temporary Override Keys (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT-Customization/files/GUID-0DE1073F-6635-4579-8CF4-A46FF13FB29F.htm |
| S26 | Temporary Override Keys Reference (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT-Customization/files/GUID-B4AC255C-DF3E-44BB-9235-6E91D53CBA90.htm |
| S27 | About Pointing Devices (2025) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Customization/files/GUID-B1CDEE41-F8BF-48A4-A895-273DBB295378.htm |
| S28 | Right-Click Customization Dialog Box (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-7C6AE349-DDF0-40DF-9D1E-FA9702BE88BB.htm |
| S29 | How to change setting for right mouse click (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-change-the-setting-for-right-mouse-click-in-AutoCAD.html |
| S30 | Selection Cycling (Status Bar Button) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6BD7F1F7-477E-43C4-B6AE-680F5FE6CB0D.htm |
| S31 | To Select Overlapping or Close Objects (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F401A2DC-0724-464E-8D0D-52B7CF02AF5C.htm |
| S32 | About Selecting Objects Individually (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0BDFD1F5-90EA-4224-B338-9E6961AA9596.htm |
| S33 | About Selecting Multiple Objects (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-531FB60D-833B-4813-927A-42275CF6777D.htm |
| S34 | Window, Fence, Lasso, and More (Did You Know, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-D0D5C0C3-F092-448A-8E81-D38F27094639.htm |
| S35 | How to cycle through overlapping objects for selection (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-cycle-through-overlapping-objects-for-selection-in-AutoCAD.html |
| S36 | About Rollover Tooltips (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-B9D65044-094E-45CC-80AA-319CCBF0B522.htm |
| S37 | ROLLOVERTIPS (System Variable) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-22E75D39-E601-41BD-935C-B359345DC47E.htm |
| S38 | About Using Object Snaps (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-8F5E5431-9EFB-414E-BC6D-2C65EFB2DAC3.htm |
| S39 | OSNAP (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-CF5780AD-D1AB-4526-9608-83D7952749E7.htm |
| S40 | About Setting the Behavior of Dockable Windows, Palettes, and Toolbars (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-6EF21814-B9FB-4F2A-897E-852B25679D17.htm |
| S41 | To Work with Docking, Floating, and Anchoring Windows or Palettes (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-893A3C0A-C735-49E4-878E-C8641DEAD618.htm |
| S42 | Properties Palette (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-0AA644F1-1165-492F-A4D1-3EDA8598C644.htm |
| S43 | About Creating Tool Palettes (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-6B20D7DF-447A-4A8D-8FF1-8339CF54FFBD.htm |
| S44 | TOOLPALETTES (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-167A8594-92CB-4FCC-B72C-0F546383E97C.htm |
| S45 | About Changing Tool Palette Settings (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-2CB6A81D-BE78-4FDC-BDF0-2EED13FBEADF.htm |
| S46 | To Open the Markup Set Manager (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E8690A34-FA67-4154-A874-26860A9E1CF9.htm |
| S47 | About Using Markups for Design Review (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6CCF63E7-4F8E-412C-B070-19EF3D3A7F37.htm |
| S48 | About the Navigation Bar (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-17225A0F-7A50-41B9-8404-7D415518DEFB.htm |
| S49 | About SteeringWheels (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0345448F-5C16-4566-90A7-A6D33A70F67F.htm |
| S50 | About the User Coordinate System (UCS) Icon (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C91AEB4B-CFD6-4691-B3F5-463AA1631863.htm |
| S51 | About Controlling the Display of the User Coordinate System Icon (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-355FA577-1344-4D4F-AE29-4ADBE0B5B967.htm |
| S52 | About the ViewCube (2026) | https://help.autodesk.com/view/ACD/2026/ENU/?caas=caas%2Fdocumentation%2FACD%2F2014%2FENU%2Ffiles%2FGUID-E6D3896C-AF39-4F5C-A57C-CACE2A1117F9-htm.html |
| S53 | To Control the Display of Navigation Tools (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3505BCA6-AD40-4AA4-8E5D-727FCF4CDE23.htm |
| S54 | About Switching Between the Model Tab and Layout Tabs (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DE4888EE-F07D-40D7-94AB-0AD9A1741153.htm |
| S55 | To Work With Layout Tabs (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A8C1E8DA-56FA-4957-8FE3-7E54DEF7CC83.htm |
| S56 | LAYOUT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-BCE3AD90-9DE0-488C-9CA4-5FDB9401DCE0.htm |
| S57 | Layout Tab Menu (What's New, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-WhatsNew/files/GUID-D90E5002-160C-4529-BEC9-F6C8A686FA57.htm |
| S58 | About Layouts (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-93E88E2A-3BA8-40C1-8BF5-9A50B716EB34.htm |
| S59 | About Layout Viewports (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-2B5D404A-DCAB-4AF6-A5C1-51593B38F519.htm |
| S60 | About Scaling Views in Layout Viewports (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-A576A246-5D21-45C8-8C12-F1FA2F9E373D.htm |
| S61 | About Model Space and Paper Space (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-990538B6-DDA1-4190-BCC0-BB5BA94C9879.htm |
| S62 | Organize and Output a Design with Layouts (OnBoarding 12, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN12.html |
| S63 | About Plotting (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2DB9EB8C-767C-4C91-B0A3-FFFEC4C5863A.htm |
| S64 | Plot Dialog Box (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-264D3513-0D22-4461-82D6-14F391BC5CDE.htm |
| S65 | Page Setup Dialog Box (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D8BE8598-D9F8-49C2-81BC-19786A390379.htm |
| S66 | Using plot style tables in AutoCAD (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Use-plot-style-tables.html |
| S67 | AutoCAD Plot style table settings explained (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Plot-style-table-settings-explained.html |
| S68 | Set Color, Screening, Grayscale, and Dither in Plot Style Tables (2025) | https://help.autodesk.com/cloudhelp/2025/ENU/DWGTrueView/files/GUID-01DCF7B6-5BCE-49A5-84A9-A92554C431C6.htm |
| S69 | How to set up plot screening (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Set-up-plot-screening.html |
| S70 | -PLOT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-625E395D-143A-494F-A1EA-1BF119B927DC.htm |
| S71 | About Exporting Drawing Files to PDF (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-EC9C6D47-814E-476D-840F-04104CF72B78.htm |
| S72 | PUBLISH (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-EE9F55FF-D253-4AEC-B95B-69DA4EBE90E8.htm |
| S73 | Publish Dialog Box (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-7BCCDFDC-562F-43A4-83F2-CEAE10C0DA64.htm |
| S74 | To Create a Drawing Set for Publishing (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-55DEBF19-ABC4-461F-9C48-956D7FFF703B.htm |
| S75 | About Sheet Sets (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-34D889BC-19AD-4CD1-ADB1-F359D9B515FB.htm |
| S76 | To Publish a Sheet Set to a DWF, DWFx, PDF, or Plot File (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-1484D4DE-BE0C-4FF6-BDA1-6F020DA3A177.htm |
| S77 | About Publishing, Transmitting, and Archiving Sheet Sets (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1D4AE986-169F-4783-A6B2-18F2C924A1B9.htm |
| S78 | Quickly Output PDF & DWF Files (Did You Know, 2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-611C1CF1-DBE5-42E8-AAEB-937AACED4BD9.htm |
| S79 | To Add a Sheet List Table (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-AF75182F-F6B0-4AEC-BBC1-5B82483160CA.htm |
| S80 | Edit Sheet List Table Settings Dialog Box (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D86D0B53-A79F-4847-8226-7A801D308C6C.htm |
| S81 | AutoCAD Sheet Sets (Autodesk CAD Manager Center, PDF) | https://damassets.autodesk.net/content/dam/autodesk/www/cad-manager-center/articles/Mastering-AutoCAD-Sheet-Sets_Final_EN.pdf |
| S82 | ZOOM (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-66E7DB72-B2A7-4166-9970-9E19CC06F739.htm |
| S83 | PAN (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2F05DC89-7065-4655-BA49-AC149B0F5E1A.htm |
| S84 | -PAN (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E7E03AF4-6AEA-405E-8FC4-4C271E6F599A.htm |
| S85 | REGEN (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-CC98095F-B4C4-4B25-9097-A7B6EF4260B2.htm |
| S86 | REDRAW (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6AD77E11-D549-47E7-AE4C-EFE372A0F0C4.htm |
| S87 | About Panning and Zooming in the Current View (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-FC9DE424-67E0-46E8-BCD7-C08B716F392D.htm |
| S88 | Zoom Realtime Shortcut Menu (2025) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-7C05698A-624A-423A-A330-FF89C8BC44C2.htm |
| S89 | Pan Shortcut Menu (2025) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-9214879C-B608-4B23-B772-7CF1A7C6A778.htm |
| S90 | View (Getting Started, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-GettingStarted/files/GUID-FFD36F14-5A5E-4DF3-86E9-4B811B158138.htm |
| S91 | Basics (Getting Started, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-GettingStarted/files/GUID-5B6347C1-B458-4336-AB2A-C16AF161B755.htm |
| S92 | About Using Task-Based Workspaces (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-52902E88-41B8-4890-A2FF-E47332CBD0D8.htm |
| S93 | Manage and Customize Your Workspace (Did You Know, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-1D87D5C3-21BC-499E-A560-79592348D47E.htm |
| S94 | WORKSPACE (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-8B5DFCAD-7CE6-4C57-9CA3-5243E54D5EB1.htm |
| S95 | To Work With Workspaces (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-51E1D144-1EC4-4B4B-B4FA-F8456D40A4AF.htm |
| S96 | About Workspace Customization (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-E9708BEF-4C19-49DE-A792-9188A140C27E.htm |
| S97 | About User Interface Customization (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-2285BF2B-C190-48F5-983A-A783140D813C.htm |
| S98 | Customize User Interface Editor (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C9BAB3A3-F0BD-47AE-AD85-798B0BAF54C5.htm |
| S99 | About Controlling the Display of User Interface Elements (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-D550C560-FDC0-4A68-A56C-52C98C3DD0A6.htm |
| S100 | About the Quick Access Toolbar (2025) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-BC96A2AA-2AEE-47C0-B1F2-85F8B60663D6.htm |
| S101 | About Toolbars (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-42E68723-BEBB-4572-B3B1-3C43E252FCF1.htm |
| S102 | About Autodesk Assistant in AutoCAD (2027) | https://help.autodesk.com/view/ACD/2027/ENU?guid=GUID-3E3B2C07-5C34-4FA2-B55A-040DA8EEF5F3 |
| S103 | To Work With the Autodesk Assistant (2024) | https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-GettingStarted/files/GUID-54059C00-BDAE-44DD-A0E0-11E1432BC275.htm |
| S104 | Autodesk Assistant (What's New 2025) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-WhatsNew/files/GUID-B4E1E636-E08E-4277-8971-910D47440116.htm |
| S105 | Have You Tried: Optimize Your AutoCAD Drawing Space (Did You Know, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-48F7D8A3-DD65-4940-918B-8D26FBBE5D67.htm |
| S106 | How to set up page size and scale representations for plotting (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-setup-page-size-and-scale-for-plotting-in-AutoCAD.html |
| S107 | Have You Tried: Create and Import Page Setups (2024) | https://help.autodesk.com/view/ACD/2024/ENU?guid=GUID-AD77C304-90AC-43E2-8380-434FFEF7C4D7 |
| S108 | To Work With Plot Style Tables Using Page Setup Manager (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-961E5EA1-8F21-4B40-A887-CA10E5B2CBCB.htm |
| S109 | About Controlling the Appearance of Palettes (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-CF105B57-A6CB-48B2-B129-6E73C4B74D11.htm |
| S110 | Print (Getting Started, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-GettingStarted/files/GUID-F5A39DF2-41FE-4341-BF26-AC620B3905F3.htm |
| S111 | About Organizing Commands and Controls on a Ribbon Panel (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-5DAC6811-BA2D-422D-9B2E-BC1E6C9A5C90.htm |
| S112 | About the Start tab (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-53EC6386-50E6-4983-A2BE-33BFB46F495B.htm |
| S113 | FILETAB (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1A2A6927-5916-4207-A3FB-379A94A27527.htm |
| S114 | To Work with Drawing File Tabs (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0C5A7A45-EB03-4C2A-9817-E7DDDA3B7F5A.htm |
| S115 | About Displaying the Classic Menu Bar (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-BCA14D48-584F-46AF-999C-A53F55F773BE.htm |
| S116 | To Display the Menu Bar (2025) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-D29092FB-184A-49CC-A053-EADDC121773C.htm |
| S117 | Layout and Model Tabs in AutoCAD (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/tsarticles/ts/3FXnJgXWRWKPs890JHn30J.html |
| S118 | How to Create a Viewport in AutoCAD (Autodesk blog) | https://www.autodesk.com/blogs/autocad/how-to-create-a-viewport-in-autocad |
| S119 | Layout (Getting Started, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-GettingStarted/files/GUID-DF5C5E9A-113E-456E-AFC4-4CEDAEE60A78.htm |
| S120 | Selected Commands for Working With Sheet Sets (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-970CBE0D-9232-4900-82F7-F32A4A1273AE.htm |
| S121 | AutoCAD Interface Explained (third-party overview of 2026 ribbon tabs; secondary) | https://thecivilstudies.com/autocad-interface |
| S122 | Sheet Set Revision Manager (Autodesk App Store listing; third-party app) | https://marketplace.autodesk.com/apps/d16c8166-30a3-48c5-9703-b6a6aa238d4a |
| S123 | AutoCAD User Interface Elements — QAT defaults (third-party blog; secondary) | http://cadpanacea.com/wp?p=2138 |
| S124 | Unable to see full ribbon tabs and panels in AutoCAD (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-maximize-the-ribbon-panels.html |
| S125 | AutoCAD Workspaces and Profiles: Tuesday Tips With Frank (Autodesk blog) | https://www.autodesk.com/blogs/autocad/autocad-workspaces |
| S126 | How to work with Autodesk Assistant prompting tips (2027) | https://help.autodesk.com/view/ACD/2027/ENU?guid=GUID-5B7199A4-3CFB-492C-B20B-33DD0481429D |
| S127 | AutoCAD 2026 Help — Autodesk Assistant (2026, Help integration) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-WhatsNew/files/GUID-A656580B-871D-48A8-9559-AC71FC357E03.htm |

Notes on sourcing gaps (honest list): (a) the exact factory on/off state of each status-bar toggle
in AutoCAD's default template is not stated in the fetched pages — the toggles table lists what
each does and the "ship first" defaults in §16.2 are explicitly Scarpa defaults, not a claim
about AutoCAD's shipped state; (b) modifiers such as Shift+left-click to remove from a selection
are common practice but were not in the fetched text and are flagged "verify"; (c) the
`REVCLOUD` command and sheet-set revision-cloud workflows were not fetched and are therefore
not specified here.

---

## 19. One-paragraph answer

Copy AutoCAD's **window anatomy** (title/QAT → ribbon tabs → panels → drawing area with
crosshair/pickbox and X/Y triad → bottom-left Model/Layout tabs → docked command line → status
bar with toggles and a far-right customize menu), its **one 2D workspace ("Drafting & Annotation")
with palettes as modeless, dockable, auto-hiding columns** (Properties, Layers, Proposals,
Command Line), and its **command line as the primary contract**: `Command:` prompt, bracketed
options with capital shortcut letters, `<defaults>`, Enter **and** Space commit, Esc cancel,
Up/Down history, usage-ranked autocomplete over commands and named objects, PGP aliases, `'`
transparent commands, `-`-prefixed scriptable twins, F2 history, and a cursor-near
**dynamic input tooltip** whose numbers come only from the kernel. Ship the status bar toggles
**Coordinates, Model/Paper, Grid, Snap, Ortho, Polar, 2D Object Snap, Object Snap Tracking,
Dynamic Input, Lineweight, Selection Cycling, Plot Scale, Register chip, Workspace, Clean
Screen** — nothing 3D or dead. Mirror AutoCAD's **Model space ↔ Layout (paper space)** split
with explicit page setup and scale, and its **PLOT** vocabulary (printer/PDF, paper size, plot
area Layout/Extents/Window, offset + centre, exact scale, orientation, Plot Object Lineweights,
plot style table, Preview, Apply to Layout) plus `EXPORTPDF`/`PUBLISH`/sheet sets for sets. Add
Scarpa's own surfaces **only** where AutoCAD already has a seat for them: an assistant palette
from InfoCenter, a Proposals (Markup-Set-like) review palette, a contextual Proposed ribbon tab,
a register chip in the status bar and in the plot title block — and keep `confirmed`/`proposed`,
kernel-only numbers, explicit accept, undoable named edits and the plot gate in Blood, never in
a layer colour, a CTB, or a chat message.
