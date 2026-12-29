# Kernel spike — OCCT 8.0.2 + Manifold 4.0.0 behind a Blood `extern service` boundary

**Verdict: GO.** On this Windows 11 host, OCCT 8.0.2 (B-rep) and Manifold 4.0.0 (mesh CSG) built,
linked and passed 17/17 checks through one Blood `extern service` boundary against closed-form
oracles; the largest relative error was **2.76e-16** (f64 machine epsilon).

This is a time-boxed spike (decision D4). It is additive only: nothing under `src/`, `tests/`,
`viewer/` or any fixture is touched.

## What is here

| Path | What it is |
| --- | --- |
| `wrapper/` | Rust cdylib `scarpa_kernel_spike` exposing a tiny C ABI, plus `cpp/occt_shim.cpp` (the OCCT 8.0.2 calls) and `build.rs` (compiles the shim, links OCCT import libs, lets `manifold3d-sys` build Manifold) |
| `blood/kernel_probe.blood.txt` | The Blood 0.0.23 probe: declares `extern service Kernel`, calls the boundary, compares each result against a closed-form oracle |
| `blood/package.blood.txt` | Package file that links the wrapper's import library on Windows |
| `build.ps1` | One command: download + extract OCCT and 3rdparty, `cargo build --release`, stage the probe, `blood build`, run the probe |
| `build/` | Everything the script produces; gitignored |

The Blood sources are stored as `*.blood.txt` on purpose: the repository's own `blood check`
loads every `.blood` file in the working tree. `build.ps1` copies them into
`build/probe-run/` as `.blood` before invoking Blood there.

## Run it

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File spikes/kernel/build.ps1
```

The script exits with the probe's exit code (0 = all checks passed). It is idempotent: downloads,
extractions and the cargo build are skipped when already present.

## Versions (all measured on this host)

| Thing | Version / identity |
| --- | --- |
| Windows | Windows 11, PowerShell 5.1 |
| Rust | rustc 1.101.0 (4fe83d837 2026-12-22), cargo 1.101.0 |
| Blood | blood 0.0.23 (#5451f8f8) |
| MSVC | VS 2022 BuildTools 14.44 (cl 19.44) and VS 18 BuildTools 14.51 (cl 19.51) installed; `cc` auto-detects |
| cmake | 3.31.6-msvc6, ships inside VS Build Tools — **not** on the default PATH |
| git | 2.52.0.windows.1 |
| vcpkg | not installed on this host; the Microsoft vcpkg ports repo carries opencascade **8.0.1** (port-version 1) |
| OCCT | 8.0.2, official Windows/MSVC prebuilt `opencascade-release-no-pch.zip` from the GitHub release `V8_0_2` |
| Manifold | 4.0.0, vendored by `manifold3d-sys` 4.0.1 (its build script `git clone`s `elalish/manifold` at tag `v4.0.0` and runs cmake) |
| Rust bindings | `manifold3d` 0.5.1 + `manifold3d-sys` 4.0.1 |

OCCT 8.0.2 is obtained the easy way — no build from source, no vcpkg:

- `opencascade-release-no-pch.zip` — 54,233,050 B, sha256
  `1c9ea17bc464b7041db483d4ddec4bd7618d0058381e4d54083b1a9d383d1fd4`; it **is a zip of a zip**
  and contains `opencascade-8.0.2-vc14-64.zip` (55,633,501 B, sha256
  `e6af51214c0d171542c6ea22b1bf108d63a09893f0effb3a2a7316a1c5f1ca09`), which unpacks to
  `inc/` (7,478 headers, 28.9 MB), `win64/vc14/lib` (74 import libs, 26.3 MB) and
  `win64/vc14/bin` (75 DLLs, 61.2 MB), plus `cmake/` and the licences.
- `3rdparty-vc14-64.zip` — 188,827,053 B; also a zip of a zip; provides `tbb12.dll` (TBB 2021.13.0)
  and `jemalloc.dll`, which `TKernel.dll` imports.

## Measured numbers

| Step | Time / size |
| --- | --- |
| Official OCCT release asset `opencascade-release-no-pch.zip` | 54,233,050 B — a zip that contains `opencascade-8.0.2-vc14-64.zip` (55,633,501 B, 7,882 entries) |
| Official 3rdparty asset `3rdparty-vc14-64.zip` | 188,827,053 B — also a zip of zips; provides `tbb12.dll` and `jemalloc.dll` |
| Staged OCCT tree `build/occt/opencascade-8.0.2-vc14-64` | `inc` 7,478 files 28.9 MB; `win64/vc14/bin` 75 files 61.2 MB; `win64/vc14/lib` 74 files 26.3 MB |
| **`cargo build --release` from `cargo clean`** | **59.6 s** (git clone + cmake build of Manifold 4.0.0 C++, OCCT shim compile, link) |
| `cargo build --release` after editing the shim | 4.8 s |
| `blood build kernel_probe.main -o kernel_probe.exe` | 0.6 s warm |
| `scarpa_kernel_spike.dll` | **497,664 B** (shim + statically vendored Manifold 4.0.0) |
| wrapper import lib / PDB | 4,068 B / 2,306,048 B |
| Runtime DLL set in `build/probe-run` | 17 DLLs, **30,892,032 B**: wrapper 497,664 + 14 OCCT toolkits 29,574,144 + `tbb12.dll` 322,048 + `jemalloc.dll` 498,176 |
| `kernel_probe.exe` | 182,272 B |

## Boundary shape

One Rust cdylib (`scarpa_kernel_spike.dll`), plain C ABI, four exported symbols; Blood reaches it
through the same `extern service` pattern the viewer uses (`src/viewer_host.blood`,
`package.blood` `ffi:` block).

```rust
// structs are #[repr(C)], all f64 in metres
struct KernelBox       { min_x, min_y, min_z, max_x, max_y, max_z: f64 }          // 48 B
struct KernelCylinder  { cx, cy, z0, z1, radius: f64 }                             // 40 B
struct KernelLoft      { radius_bottom, radius_top, z_bottom, z_top: f64 }         // 32 B
struct KernelMeasure   { status: i32, faces: i32, volume: f64, area: f64 }         // 24 B

KernelMeasure scarpa_kernel_spike_occt_boolean(const KernelBox*, const KernelCylinder*);
KernelMeasure scarpa_kernel_spike_occt_loft(const KernelLoft*);
i32           scarpa_kernel_spike_manifold_run(const u8* req, usize req_len, u8* out, usize out_len);
i32           scarpa_kernel_spike_versions(u8* out, usize out_len);
```

Blood side (verified against Blood 0.0.23 before building the wrapper: a `@repr(C)` struct
argument is passed as `const S *`, a struct return is by value, `[u8]` is `(ptr, len)`):

```
extern service Kernel {
    fn occt_boolean(solid: KernelBox, cutter: KernelCylinder) -> KernelMeasure = "scarpa_kernel_spike_occt_boolean"
    fn occt_loft(loft: KernelLoft) -> KernelMeasure = "scarpa_kernel_spike_occt_loft"
    fn manifold(request: [u8], mut out: [u8]) -> i32 = "scarpa_kernel_spike_manifold_run"
    fn versions(mut out: [u8]) -> i32 = "scarpa_kernel_spike_versions"
}
```

`KernelMeasure.status`: `0` ok (valid solid, measured), `1` OCCT says the shape is invalid,
`-1` boolean not done, `-2` loft not done, `-3` null shape, `-4` OCCT threw / wrapper panicked,
`-5` bad scalar argument, `-6` bad Manifold request, `-7` bad output buffer, `-8` Manifold
empty/invalid result.

Manifold goes through the `[u8]` buffer channel, little-endian:

- request, 48 bytes: `u32 op` (1 = box minus prism), `u32 sides`, `f64 size_x`, `f64 size_y`,
  `f64 size_z`, `f64 radius`, `f64 height`
- reply, 32 bytes: `i32 status`, `i32 genus`, `f64 volume`, `f64 area`, `u64 triangles`

## Oracle and results

Closed-form answers, computed in Blood with `std.f64.PI` / `std.f64.sin` / `std.f64.sqrt`
(relative tolerance 1e-9). `build/probe-run/kernel_probe.exe` printed:

```
scarpa kernel spike probe (Blood 0.0.23)
versions n=63 occt=8.0.2 manifold=4.0.0 manifold3d=0.5.1 manifold3d-sys=4.0.1
occt.boolean status=0 faces=7 volume=6.429203673205e+00 area=2.871238898038e+01
occt.loft status=0 faces=3 volume=3.665191429188e+00 area=1.364182957455e+01
manifold.boolean n=32 status=0 genus=1 volume=6.700961894323e+00 area=2.870096189432e+01 triangles=40
RESULT GO: 17 checks, 0 failed
```

| Check | Actual | Closed-form oracle | Relative error |
| --- | --- | --- | --- |
| OCCT boolean volume: box 2×2×2 at the origin minus a through-cylinder r = 0.5 | 6.429203673205 | 8 − π/2 = 6.429203673205103 | 2.76e-16 |
| OCCT boolean surface area | 28.71238898038 | 24 − 2π·0.25 + 2π·0.5·2 = 28.71238898038469 | 0 |
| OCCT boolean faces | 7 | 7 | — |
| OCCT loft volume: ruled solid between circle r = 0.5 at z = 0 and r = 1.0 at z = 2 | 3.665191429188 | π·h/3·(R²+Rr+r²) = π·2/3·1.75 = 3.6651914291880923 | 1.21e-16 |
| OCCT loft surface area | 13.64182957455 | π(R+r)·√(h²+(R−r)²) + πR² + πr² = 13.641829574... | 1.30e-16 |
| OCCT loft faces | 3 | 3 | — |
| Manifold volume: box 2×2×2 minus a 6-sided prism, circumradius 0.5, height 4 | 6.700961894323 | 8 − 2·(3/2·0.25·sin 60°) = 6.700961894323342 | 1.33e-16 |
| Manifold surface area | 28.70096189432 | 24 − 2·0.649519 + 3·2 = 28.700961894323342 | 0 |
| Manifold genus / triangles / reply bytes | 1 / 40 / 32 | genus 1, > 0 triangles, 32 | — |
| OCCT boolean with radius −0.5 | status −5 | typed refusal, no crash | — |

## What broke on the way (and the fix)

1. **Header order — C2079.** Including any OCCT topology header other than `TopoDS_Shape.hxx`
   first fails on MSVC: `NCollection_TListNode.hxx(65): error C2079: ... myValue uses undefined
   class 'TopoDS_Shape'`. In OCCT 8.0.2 `TopoDS_TShape.hxx` holds
   `NCollection_List<TopoDS_Shape> myShapes` by value while `TopoDS_Shape` is only
   forward-declared; MSVC instantiates the list member once a class deriving from
   `TopoDS_TShape` is instantiated. Reproduced with cl 19.44 and cl 19.51 under
   `/std:c++17`, `/std:c++20` and `/permissive`; `#include <TopoDS_Shape.hxx>` first (done at
   the top of `occt_shim.cpp`) compiles on both toolsets.
2. **C++ standard.** Without `/std:c++17` the shim dies with `C2061: syntax error: identifier
   'in_place_t'` and a cascade of `C2989`; `build.rs` sets `.std("c++17")`.
3. **The release assets are zips of zips.** Both `opencascade-release-no-pch.zip` and
   `3rdparty-vc14-64.zip` contain another zip of the same family; `build.ps1` unpacks twice.
4. **cmake is not on PATH.** `manifold3d-sys` runs cmake in its build script; on this host cmake
   only exists inside Visual Studio Build Tools, so a cold build failed with
   `failed to run cmake configure: program not found` until `build.ps1` prepended
   `<VS>/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin` to PATH. It also needs `git` on
   PATH (it clones Manifold v4.0.0 from GitHub on first build).
5. **`.blood` files are global.** The repository's `blood check` loads every `.blood` file in the
   tree, so the probe is committed as `.txt` and copied into `build/probe-run/` by the script.
6. **TBB off for Manifold.** `manifold3d`'s default `parallel` feature makes `manifold3d-sys`
   fetch TBB through CMake `FetchContent`, which failed on this host; `Cargo.toml` therefore uses
   `default-features = false` (single-threaded Manifold, enough for the spike). OCCT's own
   `tbb12.dll` still ships in the runtime set because `TKernel.dll` imports it.

Notes on the build: `BRepOffsetAPI_ThruSections` is called with `isRuled = true` so the loft
between the two circles is the straight-sided cone frustum the closed-form oracle describes
(the measured volume 3.665191429188 matches the frustum formula to 1.2e-16). vcpkg and a
source CMake build of OCCT were not needed: the official prebuilt is complete, and its 74
import libraries cover the 8 toolkits `build.rs` links.

## Licences

- **OCCT 8.0.2** — LGPL-2.1 with the OCCT exception (`LICENSE_LGPL_21.txt`,
  `OCCT_LGPL_EXCEPTION.txt` at the root of the prebuilt). The spike links the OCCT DLLs
  dynamically (import libs only), so the LGPL relinking obligation is satisfiable; shipping the
  kernel means shipping the OCCT DLLs alongside the app and keeping the licence texts.
- **Manifold 4.0.0** — Apache-2.0 (`elalish/manifold`). Statically linked into the wrapper DLL,
  so Apache-2.0 §4 requires its **LICENSE and NOTICE to travel with the runtime set** alongside
  the OCCT LGPL texts. The `manifold3d-sys` 4.0.1 crate declares `Apache-2.0 AND MIT AND
  Apache-2.0 WITH LLVM-exception` in its Cargo.toml; its bundled third-party notice (Manifold's
  own bundled dependencies, built statically into the DLL) must be carried in the package notice
  file too. The spike itself does not yet copy those notice files into `build/probe-run/`.
- **manifold3d 0.5.1 / manifold3d-sys 4.0.1** — Apache-2.0 (crate repo `zmerlynn/manifold-csg`).
- No GPL code is involved in this spike.

## What this does not prove

- One boolean and one loft on OCCT; one boolean on Manifold. Nothing about robustness on real
  building geometry (coplanar faces, tangent cuts, many-hole walls), performance, or memory.
- No tessellation, STEP/BREP/STL I/O, persistent shape handles, error strings or caching yet —
  each call builds, measures and drops its shape.
- Single-threaded, no concurrency test, no CI job; no multi-threaded use of either kernel.
- No declared-tolerance model: nothing yet decides how the f64 kernel results are rounded or
  declared against the exact integer-micrometre core.
- No stale-DLL / version-mismatch refusal: the `versions` handshake is sketched but never
  exercised against a mismatched or missing DLL.
- Panic safety across the C ABI is only what `catch_unwind` gives; no test drives a panic through
  a struct-returning or buffer-filling call.
- The **2.76e-16** figure is the probe's full-f64 computation printed truncated to 13 digits —
  accurate as printed, not rounded to a different value.

## Alternative kernels (survey, 2026-12-28)

| Library | What it gives | Licence | Activity / maturity | Windows + MSVC | Behind the same boundary? |
| --- | --- | --- | --- | --- | --- |
| **OCCT 8.0.2** | B-rep: booleans, lofts, fillets, STEP/IGES, NURBS | LGPL-2.1 + OCCT exception | Mature, 25+ years; release V8_0_2 | Official prebuilt zip (no build); vcpkg port 8.0.1; source build via CMake | **Proven here** |
| **Manifold 4.0.0** | Mesh CSG, exact predicates, guaranteed-manifold output; 2D cross-sections, extrusion, SDF | Apache-2.0 | Active (last push today), 2.5k stars | `manifold3d` 0.5.1 crate builds it with cmake + git (as here) | **Proven here** |
| `opencascade` 0.3.0 + `occt-sys` 7.8.1 (bschwind/opencascade-rs) | Rust bindings over OCCT | LGPL-2.1 (mirrors OCCT) | Hobby project, README says "major WIP"; occt-sys pins OCCT **7.8.1** not 8.x | Builds OCCT from source (needs CMake + C++), or `--no-default-features` against a preinstalled OCCT | Would work, but lags 8.0.2 and compiles OCCT itself |
| **truck** (truck-modeling, truck-shapeops, …) | Pure-Rust B-rep on NURBS + booleans (`truck-shapeops`), tessellation | Apache-2.0 | Active (pushed 2026-12-24), 1.7k stars; modeling 0.6.0 (Sep 2024) | Pure Rust, no C++ needed | Plausible; fewer guarantees than OCCT, not spike-tested |
| `csgrs` 0.20.1 | CSG on triangle meshes via BSP trees | MIT | 275 stars, active | Pure Rust | Yes for mesh CSG; weaker predicates than Manifold |
| `curvo` 0.5.2 | NURBS curves and surfaces | MIT | Active (Dec 2026), 512k downloads | Pure Rust | No — geometry library, no solid booleans |
| `cavalier_contours` 0.9.0 | 2D polyline offsetting and boolean ops | MIT OR Apache-2.0 | Active | Pure Rust | No — 2D only |
| `i_overlay` 9.5.0 | 2D polygon boolean ops | MIT OR Apache-2.0 | Very active, 16.8M downloads | Pure Rust | No — 2D only |
| `geo` 0.34 | 2D geospatial primitives and algorithms | MIT OR Apache-2.0 | Active | Pure Rust | No — 2D, not solid modelling |
| `parry3d` 0.31 | Collision detection and proximity queries in 3D | Apache-2.0 | Active, dimforge | Pure Rust | No — queries, not solid modelling |
| **CGAL** | Exact-arithmetic B-rep/polyhedra, Nef, booleans | Dual-licensed: GPL-3.0+ (open-source) or LGPL-3.0+ for the foundation layer, or a commercial licence from GeometryFactory | Mature, very heavy | CMake + MSVC via vcpkg; long builds | No — GPL conflicts with a permissive core |
| **libigl** | Mesh processing (geometry, ARAP, etc.) | MPL-2.0 (some GPL-3.0 parts) | Active | CMake; heavy template builds | No — mesh processing, not solid modelling |
| `fj` (Fornjot) 0.49 | Early Rust B-rep CAD kernel | 0BSD | **Archived / shut down June 2026** | — | No — dead |

Ranked fallback if OCCT were unavailable:
1. OCCT 8.0.2 official prebuilt (this spike) — B-rep of record.
2. OCCT via vcpkg port `opencascade` 8.0.1 — same API, one minor version behind; needs vcpkg installed.
3. Manifold 4.0.0 for mesh CSG only — already proven; exact math only when the model is a mesh.
4. `truck` (Apache-2.0, pure Rust B-rep + `truck-shapeops` booleans) — the best licence-clean
   pure-Rust B-rep candidate; needs its own spike before trusting booleans.
5. `csgrs` (MIT) — plain mesh CSG, last resort.
Never: CGAL (GPL), libigl (mesh processing), fornjot (shut down), parry3d/geo/i_overlay for solids.

North-star: consulted — the spike reports measurements, not claims; statuses and refusals are
typed, and nothing outside the proven boolean/loft is presented as supported.
