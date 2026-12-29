# The kernel boundary — what Scarpa declares to the kernel-host

**Status:** declared, not linked. `src/kernel_boundary.blood` (namespace
`scarpa.kernel_boundary`) is the Blood-side declaration and
`tests/kernel_boundary_tests.blood` pins it. Nothing in this PR builds, links
or calls OCCT or Manifold; `scarpa.exe` gains no kernel dependency, no FFI
declaration and no extern. What this document and the code disagree on, the
code and the tests are the bug to fix.

**How to read this document.** Every claim is marked: **FACT** = measured in
the kernel spike ([spikes/kernel/README.md](../spikes/kernel/README.md),
commit `6ad3893`); **DECLARATION** = a rule this repository commits to for
M1 and has not yet run against a live kernel-host.

## 1. What the spike proved (FACT)

- OCCT 8.0.2 (B-rep, the official Windows/MSVC prebuilt) and Manifold 4.0.0
  (mesh CSG, built by `manifold3d-sys` 4.0.1) built, linked and passed 17/17
  checks through one Blood `extern service` boundary against closed-form
  oracles; the largest relative error was 2.76e-16.
- The wrapper is one Rust cdylib (`scarpa_kernel_spike.dll`, 497,664 B) with
  four plain-C exports; Manifold is statically vendored in it. The runtime DLL
  set is 17 DLLs, 30,892,032 B: wrapper 497,664 B + 14 OCCT toolkits
  29,574,144 B + `tbb12.dll` 322,048 B + `jemalloc.dll` 498,176 B. That size
  is why the kernel is never statically imported into `scarpa.exe`: it is a
  separate program, not a linked library.
- `cargo build --release` from clean: 59.6 s; the Blood probe built in 0.6 s
  warm.
- What the spike did **not** prove: robustness on real building geometry (one
  boolean and one loft on OCCT, one boolean on Manifold), performance or
  memory; tessellation, STEP/BREP/STL I/O, persistent shape handles, error
  strings or caching; multi-threading or any CI; a tolerance model; a stale-DLL
  or version-mismatch refusal (the `versions` call was sketched but never run
  against a wrong or missing DLL); panic safety across the C ABI beyond what
  `catch_unwind` gives (no test drove a panic through a struct-returning or
  buffer-filling call).

## 2. The boundary in one page (DECLARATION)

- Scarpa never links the kernel. A separate program, the **kernel-host**,
  carries OCCT, Manifold and their DLL set.
- Scarpa never holds a kernel pointer. What crosses the boundary: one
  structured `KernelAbiVersion` answer (the handshake), `KernelRequest`
  records out, `KernelResult` records and `KRN1` byte buffers back, and the
  two-u64 `ShapeHandle` values that name shapes living in the host.
- The whole-number-micrometre exact domain stays the authority, always on.
  The kernel is asked only for what the exact domain cannot decide: arcs and
  curls, general booleans, a ruled loft, tessellation for display.
- A call happens only after the handshake is accepted. A mismatched host is
  refused typed; there is no unguarded call path.

## 3. The exact domain stays the authority (DECLARATION)

- Boxes, rectangular and profile extrusions, prism cuts, quantities, hashes:
  computed in the exact integer-micrometre domain, with or without a
  kernel-host present.
- `KernelOperation` lists the only asks that leave the domain:

  | Variant | What it asks for |
  | --- | --- |
  | `ArcLoop` | a closed loop of declared arcs/curls — the curved edge vocabulary the exact domain lacks |
  | `BooleanCut`, `BooleanUnion`, `BooleanIntersect` | a general boolean the exact domain cannot decide (curved, coplanar or otherwise inexact operands) |
  | `RuledLoft` | a ruled solid between two closed loops |
  | `Tessellate` | a `KRN1` tessellation of a kernel-owned shape |

- Nothing from the exact domain is rounded on its way in:
  `KernelRequest.parameters_um: Vec<i64>` are whole-number micrometres.
- Nothing from the kernel is silently pulled back into the exact domain: a
  `KRN1` buffer's coordinates are the kernel's f64 metres. Whether a kernel
  result ever re-enters the exact domain is undecided and is not done by
  anything declared here.

## 4. The kernel-host process and the message shapes (DECLARATION)

- The kernel-host is a separate process. It is **not built here**: the host
  program itself (executable, owning the OCCT/Manifold runtime and the shape
  table) is M1 work.
- Three records cross the boundary, all declared in
  `src/kernel_boundary.blood` and encoding as JSON (`@derive(std.Json,
  std.Eq)`):
  - `KernelAbiVersion { abi_major: u16, abi_minor: u16, occt_version: str,
    manifold_version: str, fuzzy_tolerance_um: u64 }` — the answer to
    `kernel_abi_version()`, the first exchange, before anything is asked.
  - `KernelRequest { abi_major: u16, operation: KernelOperation, operands:
    Vec<ShapeHandle>, operand_hashes: Vec<str>, parameters_um: Vec<i64> }` —
    one ask. `operands` are handles the host already issued, in operand
    order; `operand_hashes` are the exact-domain content hashes of those
    operands in the same order; `abi_major` restates the ABI Scarpa speaks.
  - `KernelResult { operation: KernelOperation, shape: ShapeHandle,
    result_hash: str }` — one answer: the handle of the result shape the host
    now holds, and the result hash that names it.
- **Not declared here:** the transport (pipes, socket), the framing, and the
  executable's name and location. Those are M1 decisions; the records above
  are the shapes they must carry.
- A host-side failure comes back as a status value (the spike's
  `KernelMeasure.status` pattern: one signed status per call, 0 = ok), never
  as an exception; Scarpa turns it into a typed `KernelBoundaryError`. The
  process-protocol status vocabulary is M1 work.

## 5. The handshake — `kernel_abi_version()` (DECLARATION)

The host answers `kernel_abi_version()` with one structured `KernelAbiVersion`
record — never a text line to be parsed loosely. Scarpa's rule is
`handshake_verdict` in `src/kernel_boundary.blood`, checked against the
declared constants:

| Constant | Value |
| --- | --- |
| `KERNEL_ABI_MAJOR` | `1` |
| `KERNEL_ABI_MINOR` | `0` |
| `DECLARED_OCCT_VERSION` | `"8.0.2"` |
| `DECLARED_MANIFOLD_VERSION` | `"4.0.0"` |
| `DECLARED_FUZZY_TOLERANCE_UM` | `1` (µm) |

In the order the verdict checks them:

1. `abi_major` is not `1` → `AbiMajorMismatch { scarpa_major, scarpa_minor,
   kernel_major, kernel_minor }`.
2. `abi_minor` is below `0` → `AbiMinorTooOld { scarpa_minor, kernel_minor }`
   (cannot fire at ABI 1.0; the rule is declared for later minors). A higher
   minor is accepted as backward compatible.
3. `occt_version` is not `"8.0.2"` → `OcctVersionMismatch { declared,
   reported }`.
4. `manifold_version` is not `"4.0.0"` → `ManifoldVersionMismatch { declared,
   reported }`.
5. `fuzzy_tolerance_um` is not `1` → `FuzzyToleranceMismatch { declared_um,
   reported_um }`.

An accepted verdict returns the record the host actually answered;
`result_hash_input` takes the OCCT version and the tolerance from that record,
never from a local constant. On a refusal no request is ever sent: a refused
handshake is never retried into a silent call. **Not exercised:** no real
handshake has been run against a host, matching or mismatched.

## 6. Generational shape handles (DECLARATION)

- `ShapeHandle { index: u64, generation: u64 }` — the slot index in the
  host's shape table plus the generation the slot carried when the handle was
  issued. Two u64s, never a pointer.
- `ShapeTable { slots: Vec<ShapeSlot> }` and `ShapeSlot { generation: u64,
  live: bool }` state the rule as a pure value:
  - **issue**: the first free slot at its already-bumped generation, else a
    new slot at generation 1;
  - **resolve**: valid only while the slot at `index` is live and its
    generation equals the handle's. An index never issued is `UnknownShape {
    index }`; a freed slot, a reused slot, or a generation mismatch is
    `StaleShapeHandle { index, handle_generation, slot_generation }`;
  - **release**: bump the slot's generation and mark it free, so the released
    handle — and every handle issued before it — stays stale even after the
    index is reused.
- The host owns the real table (M1). Scarpa mirrors the rule so a stale
  handle is refused typed before any call, never resolved to whatever now
  occupies the index.

## 7. The result hash (DECLARATION)

Preimage: `ResultHashInput { occt_version: str, fuzzy_tolerance_um: u64,
operation: KernelOperation, operand_hashes: Vec<str> }`.

- `occt_version` and `fuzzy_tolerance_um` come from the accepted handshake
  record, never a local constant.
- `operation` is the operation asked; `operand_hashes` are the exact-domain
  content hashes of the operands, in operand order (order matters).
- Recipe: blake3 over the canonical JSON encoding of the record (declared
  field order), lowercase hex — 64 characters. The same recipe as
  `scarpa.geometry.canonical_hash`.
- Changing the OCCT version, the tolerance, the operation, or any operand
  hash changes the hash; the same input gives the same hash. Tests pin both.
- **Not exercised:** no kernel result has been hashed yet. The exact preimage
  bytes are whatever `std.json.encode` writes for the record; the code is the
  reference.

## 8. `KRN1` — the tessellation buffer (DECLARATION)

Magic: the four ASCII bytes `KRN1` (`4B 52 4E 31` hex; decimal 75 82 78 49).
Scarpa owns this envelope; the kernel-host writes it.

Header, 40 bytes, little-endian, packed, no padding:

| offset | size | field | rule |
| ---: | ---: | --- | --- |
| 0 | 4 | `magic` | ASCII `KRN1` (`4B 52 4E 31`) |
| 4 | 2 | `format_version` u16 | `1` |
| 6 | 2 | `flags` u16 | `0` |
| 8 | 8 | `shape_index` u64 | the handle's index |
| 16 | 8 | `shape_generation` u64 | the handle's generation |
| 24 | 4 | `vertex_count` u32 | |
| 28 | 4 | `triangle_count` u32 | |
| 32 | 8 | `payload_bytes` u64 | must equal `24 × vertex_count + 12 × triangle_count` |

Payload (40..): `vertex_count` vertices, each 3 f64 metres (24 B); then
`triangle_count` triangles, each 3 u32 vertex indices (12 B), counter-clockwise
seen from outside.

Refusals (typed `KernelBoundaryError`): `TessellationTooShort { have, need }`
(fewer bytes than the 40-byte header), `TessellationBadMagic {
first_mismatch_byte }` (1-based), `TessellationUnsupportedVersion { found }`,
`TessellationUnsupportedFlags { found }`, `TessellationPayloadMismatch {
declared_bytes, computed_bytes }`, `TessellationLengthMismatch {
declared_bytes, found_bytes }` (the buffer must be exactly `40 +
payload_bytes` long).

`check_tessellation_header(bytes)` takes no header field on trust and returns
`TessellationHeader { shape, vertex_count, triangle_count, payload_bytes }`.
**Not exercised:** the spike never tessellated; this layout is new here.

## 9. Rules the C++ shim and the Rust host must follow (DECLARATION — M1)

- **No exception crosses the FFI boundary.** Every C++ entry point catches
  `const Standard_Failure&` first (recording the OCCT failure), then
  `catch (...)` as a catch-all, and returns a status value instead of
  throwing. Nothing is thrown out of the shim.
- **`panic = "unwind"` on the Rust host.** The kernel-host crate sets
  `panic = "unwind"` in its profile so a Rust panic can be caught at the
  C-ABI entry with `catch_unwind` and turned into a status, not an abort or an
  unwind across `extern "C"`. FACT from the spike: panic safety across the
  C ABI is only what `catch_unwind` gives, and no spike test drove a panic
  through the boundary.
- **Deterministic booleans.** Every B-rep boolean sets
  `BOPAlgo_SetRunParallel(false)` — one thread, repeatable face and edge
  order — and passes the declared fuzzy tolerance
  `DECLARED_FUZZY_TOLERANCE_UM = 1` µm as its fuzzy value. Manifold is built
  single-threaded too: the spike's `manifold3d` uses `default-features =
  false` because its `parallel` feature needed a TBB download that failed on
  this host.
- **Version in the hash.** A result hash records the OCCT version, the
  declared fuzzy tolerance, the operation and the operand hashes (§7), so a
  result computed under another version or tolerance cannot carry the same
  hash.
- **C++17 and header order.** The shim compiles as C++17 (`/std:c++17`) and
  includes `<TopoDS_Shape.hxx>` before any other OCCT topology header — the
  two fixes the spike's build needed (C2061, C2079).

## 10. Licences (FACT from the spike, DECLARATION for M1)

- **OCCT 8.0.2 — LGPL-2.1 with the OCCT exception.** Linked dynamically
  (import libraries only); shipping the kernel means shipping the OCCT DLLs
  alongside the kernel-host and keeping the licence texts.
- **Manifold 4.0.0 — Apache-2.0.** Statically linked into the host, so
  Apache-2.0 §4 requires its LICENSE and NOTICE to travel with the runtime
  set, alongside OCCT's LGPL texts and the `manifold3d-sys` bundled
  third-party notice.
- No GPL code is involved.
- **DECLARATION:** a named licence/FFI owner and a dated licence review
  precede M1. Both are open: nobody owns that review yet, and the spike did
  not copy the notice files into its runtime set.

## 11. What is declared here, and what remains

| Thing | State |
| --- | --- |
| `src/kernel_boundary.blood` — the Blood declaration: handle type and generational validity rule, ABI record and handshake refusal, request/result records, result-hash input, `KRN1` magic and header check | DONE — pure Blood, no FFI, no extern, no OCCT import |
| `tests/kernel_boundary_tests.blood` — native tests pinning the declaration | DONE |
| The kernel-host process (executable, transport, framing, shape table, message loop) | NOT BUILT — M1 |
| The C++ shim (OCCT calls, catch rules, BOPAlgo flags, fuzzy value) | NOT BUILT — M1 |
| The OCCT 8.0.2 + Manifold 4.0.0 build (Rust wrapper, cmake, DLL staging) | NOT BUILT — M1 |
| Any real call through the boundary | NOT EXERCISED |
| RQ-025 / RQ-027 / RQ-029 / RQ-178 — the full M1 kernel work | LATER |

Open before M1: the named licence/FFI owner and dated licence review;
transport and framing for the messages; the host-side status vocabulary; how
(whether) a kernel result re-enters the exact domain; a panic-through-the-
boundary test; a mismatched or missing DLL test.

North-star: consulted — the honesty register (FACT vs DECLARATION, §1–§2),
typed refusals naming both sides (§5, §8), and the capability boundary that
the exact integer-micrometre domain stays the authority and the kernel is
asked only for what it cannot decide (§3).
