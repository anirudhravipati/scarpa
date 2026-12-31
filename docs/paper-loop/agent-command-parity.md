# Agent command parity — the agent can operate the whole app

**Principle.** In addition to the sensors (camera, microphone, files), the agent gets the app's
full machinery. **There is nothing a human can do in the app that the agent cannot do.** Every
human affordance is backed by a registered command; the UI, CLI, scripts and the agent call the
same registry. Saving, opening, quitting, changing preferences, switching view mode, layer
visibility, zoom/pan, selection, undo/redo, plotting, starting the camera, pairing a phone — all
of it is a command with a typed schema. If a new UI feature is added without a command behind it,
it is not done.

The model of the application is therefore:

```
        ┌──── UI (mouse/keyboard/web chrome) ────┐
        │                                        │
human ──┤  command palette / command line          ├──▶  COMMAND REGISTRY  ──▶ app + document state
agent ──┤  agent tool calls (same schema)         │        │
script ─┘                                        │        ▼
        └────────────────────────────────────────┘   change log (actor, mode, hashes, affected ids)
```

## 1. Command registry, not an agent bolt-on

Every operation is a command descriptor:

| Field | Meaning |
|---|---|
| `name` | stable namespace.name, e.g. `drawing.line.create`, `view.zoom.set`, `app.save`, `prefs.set`, `sensor.camera.start`, `history.undo` |
| `version` | integer; breaking arg changes bump it (old versions can be refused typed) |
| `args` | typed JSON schema (integer micrometres, enums, ids); validated before any effect |
| `reads` / `mutates` | document / view / prefs / sensor / app lifecycle; declared so preview and undo are precise |
| `undoable` | yes/no + how (named edit in the document history; prefs changes are logged and reversible) |
| `requires_confirm` | destructive or exiting defaults (quit with unsaved changes, delete, overwrite, bulk edit, permission change) |
| `aliases` | AutoCAD command names/abbreviations for the command line (`L` → `drawing.line.create`, etc.) |
| `description` | one line in the architect's words, used in help and as the agent's tool description |

The catalog is genuinely enumerated: `scarpa-loop commands --json` (and the app's command
palette, and the agent's tool schema) all come from one source. The agent can discover every
command, its arguments, and whether it needs confirmation.

## 2. Command envelope (next slice)

```json
{
  "schema": "scarpa.command/1",
  "actor": { "kind": "human|agent|script", "id": "architect|agent-session-id|script-name" },
  "mode": "preview|commit",
  "name": "drawing.line.create",
  "version": 1,
  "args": { "layer": "walls", "a_um": [0, 0], "b_um": [5000, 0], "state": "confirmed" },
  "base_revision": 12,
  "plan_id": "plan-abc"
}
```

Response: `{ "ok": true, "result": {...}, "revision": 13, "change": { "command": "...",
"args": {...}, "actor": {...}, "mode": "commit", "affected_ids": ["e13"],
"before_hash": "...", "after_hash": "..." }, "register": { "facts": 0, "derived": 4,
"estimates": 0, "proposed": 0, "not_claimed": [] } }`. On failure: typed error
`{ "ok": false, "error": { "code": "UnknownId|InvalidModel|Unsupported|PermissionDenied|...",
"message": "...", "detail": ... } }` and **no state change**.

`preview` computes the candidate result and change summary (`affected_ids`, register delta,
proposed overlay data) with **no side effects**: no file write, no prefs change, no undo entry,
no sensor started. `commit` applies atomically and appends one change record.

## 3. What "every operation" covers

These are namespaces, not an exhaustive list; every new affordance is an entry in one of them.

- **Document lifecycle**: new, open, recent, load paper reference, save, save-as, autosave,
  recover, close, quit (with unsaved-changes guard), export/import formats, dirty-state query.
- **History**: undo, redo, history list, named edit grouping, revert to revision, journal/replay.
- **Drawing**: create/modify/delete entities and properties; layers; blocks; annotations; hatch;
  trim/extend/offset/fillet; the full AutoCAD-like command set from `docs/research/autocad/`.
- **Selection**: set/replace/add/remove/clear, select by id/kind/layer/property/box/crossing,
  isolation/hide, pick query, current selection query.
- **View**: model/paper space, layout/view tab, pan, zoom (window, extents, scale, fit), orbit
  (if 3D), projection, visual style, layer visibility override, lineweight/transparency show,
  grid/snap/ortho/polar/osnap/dyn toggles and settings, UCS/annotation scale, named views,
  redraw/regenerate, view state query. View changes do not dirty the document; they are still
  commands and still actor-logged.
- **Preferences/app state**: units/precision, aliases, autosave interval, confirm policies,
  theme/scale, language, workspace layout, panel docking/visibility, telemetry/network policy,
  licence state (read), recent files, trusted locations, plugin enablement. Agent may read and
  invoke them exactly like a human; security-sensitive changes require explicit confirmation and
  the agent cannot grant itself new permissions.
- **Plot/output**: page setup, plot preview, plot to PDF/SVG/plotter, publish set, export DXF/DWG,
  export image, plot style tables, sheet sets, titleblock/register edits.
- **Sensors/relay**: list/select devices, pair (QR/token), start/stop camera/mic, calibrate,
  set paper/scale calibration, set resolution/fps, request snapshot, sensor status/errors,
  consent/recording indicator.
- **Agent control**: list tools/commands, plan/propose, accept/reject proposal, cancel run,
  explain last change, query register, inspect diff, read log. (Agent control never bypasses the
  permission policy; the architect can always see and undo what the agent did.)
- **App diagnostics**: help, validate/audit, purge, stats/performance, error log, version.

## 4. Permissions and the honesty register

"Free rein to operate the machinery" means **no capability gap between human and agent**, not that
the agent runs unsigned and unchecked:

- Every command call carries an actor and is recorded in the change log; the human always sees the
  agent's name on the edit and can undo it as one named edit.
- The architect owns the policy: by default, read + preview + view are free; document commits,
  deletes, file overwrite, quit-with-unsaved, prefs that change security/network, and sensor
  start/stop may be set to propose-then-confirm or auto-commit per scope. The policy itself is a
  command only the human identity can change (the agent cannot widen its own permissions; a tool
  result cannot grant permission).
- `PROPOSED` output from an agent is never counted as issued geometry, never hashed into the
  document digest, never printed on an issued sheet. Confirmation is a human command
  (`drawing.accept`) or an explicitly delegated auto-confirm in policy.
- Sensor-derived numbers come from the deterministic sensor/kernel, never from an LLM. The agent
  can call the sensor and the geometry commands; it cannot invent coordinates.
- Errors are typed; failed commands leave state untouched and no partial artifact.

## 5. How this lands in the code (and what v0 already fixes)

- v0 (`loop/src/plan.blood`) implements commands as **pure, named functions** returning a new
  plan/result (`import_sensed`, `accept`, `move`, `add_line`, `trim`, report/render queries).
  They must not hide state or perform I/O inside command logic; the CLI is a thin adapter.
- `scarpa-loop commands --json` will enumerate this catalog (name, args, mutates, undoable,
  description) from the same registry in the next slice; the CLI verbs remain stable aliases.
- Next: `scarpa-loop exec COMMAND.json` / `--json` envelope with `--actor`, `--dry-run`
  (`preview`), and change records; then the JSON command envelope becomes the agent tool schema
  and the UI's dispatch layer.
- Tests that enforce parity: (1) every command in the catalog validates its args and returns a
  typed error on bad input; (2) `preview` of every mutating command leaves bytes/state identical;
  (3) a synthetic "human" command and "agent" command with the same args produce identical state
  changes and differ only in the actor field of the change record; (4) no UI action handler
  exists without a command name (code review/arch test); (5) permissions: agent cannot call a
  policy-changing command without human grant.

## 6. Manager checklist addition

- Is there any app affordance (menu item, shortcut, palette action, view toggle, preference,
  lifecycle action) with no command behind it? That is a gap.
- Can the agent enumerate and call it with the same schema as the UI? Is the actor recorded?
- Does `preview` truly have zero side effects, including for file/prefs/sensor commands?
- Can the agent do something the human cannot? That is also a bug: parity goes both ways.
