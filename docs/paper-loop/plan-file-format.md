# SCMB v1 — the Plan document file (`.scarpa`, plan schema 10)

**Status:** normative for the authored plan file in this worktree. The current schema is **10**
(model space + sheets/viewports; see §8 below and `docs/paper-loop/schema10-modelspace-sheets.md`).
Schema 8 and 9 files still load and migrate to 10; writes always emit schema 10. Sections below
§1–§7 describe the schema-8 envelope/records that schema 10 extends. The authored file is
**binary `.scarpa` only** — the same SCMB v1 envelope as the existing Building model
(`docs/scmb-format.md`), with a new schema number and plan-specific sections. JSON is a debug
export only (`scarpa-loop export-json`); no command reads or writes a JSON plan as its authored
format. `scarpa.sensed/1` stays JSON as the *interchange* artifact emitted by the Rust sensor and
ingested by `scarpa-loop import-sensed`; it is not a plan file.

Why binary: `.scarpa` is already Scarpa's canonical, CRC-checked, deterministic, versioned
format; reuse its envelope and canonical rules instead of inventing a second text format. The
existing Building reader refuses `schema_version > 7` typed (`Unsupported`), so old tools never
misread a plan file; the current plan reader accepts schema 10 (and migrates schema 8/9).

## 1. Header (32 bytes, identical layout to SCMB v1)

Little-endian, packed, no padding. Offsets are from byte 0.

| offset | size | field | value |
| ---: | ---: | --- | --- |
| 0 | 4 | `magic` | ASCII `SCMB` |
| 4 | 2 | `format_version` u16 | `1` |
| 6 | 2 | `schema_version` u16 | `8` (plan schema; Building is 6/7) |
| 8 | 2 | `flags` u16 | `0` (any bit set refused) |
| 10 | 2 | `header_size` u16 | `32` |
| 12 | 4 | `payload_length` u32 | bytes after the header |
| 16 | 4 | `checksum` u32 | CRC-32C (Castagnoli) over payload `[header_size, file_length)` |
| 20 | 4 | `section_count` u32 | `7` for the schema-8 layout below; **8** for schema 10 (§8, adds `sheets`) |
| 24 | 8 | `file_length` u64 | `header_size + payload_length`; equals actual file size |

No header field is trusted: magic, versions, flags, header size, section count, file length and
every section bound are cross-checked before payload decoding. The checksum is corruption
detection, not authentication.

## 2. Section table — 7 × 12 bytes

Immediately after the header (byte 32): `{ id u16, flags u16 = 0, offset u32, length u32 }`.
Ids `1..7` ascending, first section at `32 + 7*12 = 116`, sections contiguous with no padding,
last end = `file_length`, every section ≥ 1 byte. Unknown id → typed `Unsupported`; for the
schema-8 section 7 layout below, schema > 8 is refused; the current reader accepts schema 10
(8 sections, §8) and migrates schema 8/9; anything newer is `Unsupported`.

| id | section | encoded value |
| ---: | --- | --- |
| 1 | string table | §3 |
| 2 | schema_version | `u64` minimal LEB128 = `8`, must equal the header |
| 3 | name | `str` (string-table index) |
| 4 | paper | `width_um: i64` zigzag, `height_um: i64` zigzag (positive, ≤ 1e15) |
| 5 | layers | `Vec<Layer>` |
| 6 | entities | `Vec<Entity>` |
| 7 | next_id | `u64` minimal LEB128 (≥ 1) |

Fields are in declared order with no names/tags. Adding a plan field later bumps
`schema_version` to 9 and appends section id 8 (ids are never renumbered).

## 3. String table (section 1)

Identical to SCMB v1 §4: `count: u32` (≥ 1), `offsets: (n+1) u32` (`offsets[0] = offsets[1] = 0`,
strictly increasing from index 1, `offsets[n]` = blob length), UTF-8 blob; index 0 is `""`;
**first-use order**, deduplicated by content (a repeated string is refused), every listed string
must be referenced; section length must equal `4 + 4(n+1) + offsets[n]`.

## 4. Value encoding (identical to SCMB v1 §5)

- `u8`/`bool`: one byte (`bool` 0 or 1; other values refused).
- `u64`: minimal LEB128; overlong/truncated refused.
- `i64`: zigzag then minimal LEB128.
- `f64`: IEEE-754 binary64 little-endian, **finite only**; `-0.0` is written as `+0.0` and refused
  on read (compare bits to `0x8000_0000_0000_0000`).
- `str`: minimal-LEB128 string-table index.
- `Vec<T>`: minimal-LEB128 count then items; counts are bounds-checked against the remaining
  section bytes before allocation.
- Unknown tags (kind/state/provenance): refused typed.
- Every section must be consumed exactly (trailing bytes refused).
- The decoder enforces `encode(decode(x)) == x` on canonical inputs (string table order, minimal
  varints, +0.0 only, canonical layer/entity order = declaration order). A file above 256 MiB is
  refused from the header.

## 5. Records

`Layer`:
```
name: str
color: str              (e.g. "#1B222A"; validated as #RRGGBB hex by the plan model)
lineweight_mm: f64      (finite, 0..=10; plan default 0.25)
linetype: str           ("continuous" | "dashed" | "center" | ... ; plan validates known names)
visible: bool
locked: bool
```

`Entity` (flat record, common fields then kind-specific fields):
```
id: str                 (nonempty, unique in the document)
kind: u8 tag            0 = line, 1 = polyline, 2 = arc, 3 = circle, 4 = text
layer: str              (must name a layer in section 5)
state: u8 tag           0 = proposed, 1 = confirmed
provenance: u8 tag      0 = declared, 1 = sensed
sensed_id: str
residual_um: f64        (finite, >= 0)
confidence: f64         (finite, 0..=1)
kind-specific:
  line      a_x i64, a_y i64, b_x i64, b_y i64
  polyline  count u64, then (x i64, y i64) * count, closed bool   (count >= 2 for a valid polyline)
  arc       center_x i64, center_y i64, radius_um i64 (>0), start_mdeg i64, sweep_mdeg i64
  circle    center_x i64, center_y i64, radius_um i64 (>0)
  text      pos_x i64, pos_y i64, height_um i64 (>0), rotation_mdeg i64, text str
```
Coordinates are integer micrometres in paper coordinates (origin bottom-left, +Y up); angles are
signed millidegrees CCW positive. All coordinates are bounded to ±1e15 µm; they need NOT lie
inside the paper page (the page is the plot extent, not a coordinate jail). Arc `sweep_mdeg` is
nonzero with `|sweep| < 360000` (a full turn is a circle). Plan name/layer names/entity ids are
ASCII tokens (letters, digits, `_ - . #`; plan ≤128 chars, layer/entity ≤64; no
whitespace/control). Layer colour `#RRGGBB`; lineweight 0..10 mm; linetype one of continuous,
dashed, center, hidden, dotted. Geometry validation (positive radius/height, polyline count ≥ 2,
state/provenance tags) happens after decode and fails typed (`InvalidModel`), never silently
repairs.

## 6. CLI surface (binary authored plan)

```
scarpa-loop import-sensed SENSED.json OUT.scarpa
scarpa-loop accept PLAN.scarpa [--all | ID...] OUT.scarpa
scarpa-loop move PLAN.scarpa ID DX_UM DY_UM OUT.scarpa
scarpa-loop add-line PLAN.scarpa LAYER X1_UM Y1_UM X2_UM Y2_UM OUT.scarpa
scarpa-loop trim PLAN.scarpa TARGET_ID CUTTER_ID PICK_X_UM PICK_Y_UM OUT.scarpa
scarpa-loop report PLAN.scarpa
scarpa-loop render PLAN.scarpa OUT.svg [--paper WxH]
scarpa-loop export-json PLAN.scarpa OUT.json      (debug export only; re-reads to the same plan)
scarpa-loop commands [--json]
```

- Plan inputs are read by leading bytes: `SCMB` → plan binary decoder (schema 10; 8/9 migrate); anything
  else (including `{`) → typed refusal `not a plan file (binary .scarpa required)`. No JSON plan
  input in the product path.
- Outputs are written atomically (sibling temp + rename) only after the encode/validate/re-read
  self-check (`encode(plan)` → decode → compare with the plan) passes; a typed failure writes
  nothing.
- `export-json` is a debug view of the same plan (schema `scarpa.plan/1`, exact key names as the
  v0 contract), deterministic; it is not accepted by plan commands.
- `scarpa.sensed/1` JSON (Rust sensor → Blood) is unchanged as an interchange format.

## 7. Tests required

- Round-trip: plan → encode → decode == plan; re-encode byte-identical; deterministic.
- Bad magic → `not a Scarpa model file`; schema 7 (Building) → typed `not a plan file`; schema 8/9
  migrate to 10; schema > 10 → `Unsupported`; bad CRC, truncated file, trailing bytes, bad section order/offset, overlong
  varint, unknown kind/state/provenance tag, non-finite f64, `-0.0`, repeated/unreferenced string
  → typed refusals naming the section/offset where practical.
- CLI: every authored verb reads `.scarpa` and writes `.scarpa`; a JSON plan path is refused with
  no output file; `export-json` round-trips to the same plan and bytes after re-encode.
- Existing v0 JSON debug export still matches the contract keys.

North-star: consulted — versioned binary authored file with strict canonical decode and typed
refusals; JSON only as debug/interchange, never the authored artifact.

## 8. Schema 10 — model space + scaled sheets/viewports

Normative contract: `docs/paper-loop/schema10-modelspace-sheets.md`. Deltas from the schema-8
layout above:

- Header `schema_version = 10`, `section_count = 8`. Sections 1..7 are unchanged except that
  section 6 `entities` is now **model space** (true building size).
- New section 8 `sheets`: `Vec<Sheet>` — for each sheet: `id: str`, `name: str`,
  `paper: { width_um: i64, height_um: i64 }`, `entities: Vec<Entity>` (paper-space entities,
  same record encoding as section 6), `viewports: Vec<Viewport>` where each viewport is
  `id: str`, `center_x: i64`, `center_y: i64`, `width_um: i64`, `height_um: i64`,
  `model_center_x: i64`, `model_center_y: i64`, `scale_denominator: i64`, `rotation_mdeg: i64`,
  `locked: bool`.
- Entity ids are unique across model + all sheets; validation requires at least one sheet and
  the viewport rectangle inside its sheet paper; paper entities inside their sheet page; model
  entities anywhere in the bounded ±1e15 µm domain.
- Migration: schema 8/9 files decode with entities unchanged and a default sheet `layout1` /
  `Layout1` / paper = old paper / paper entities empty / one viewport `vp1` spanning the page
  with `model_center = page centre`, `scale_denominator = 1`, `rotation_mdeg = 0`,
  `locked = false` (reproduces the former paper-space drawing). Encoding always writes schema
  10; schema > 10 is `Unsupported`.
- Debug JSON `scarpa.plan/1` adds top-level `sheets` (with paper entities using the same flat
  entity keys and viewports); existing fields unchanged.
- Rules above (string table, minimal varints/zigzag/f64, canonical order, CRC, section table,
  typed refusals) are unchanged.
