# Exact geometry, planar arrangements and the deterministic paper sensor

Research note for the Paper Loop v0 kernel and `scarpa-sense`, 31 Dec 2026. Bounds assume the frozen contract range: integer micrometre coordinates with `|x|, |y| <= 10^15`.

## 1. Exact predicates on an integer micrometre grid

**Why `f64` cross products fail.** At `10^15` µm every integer coordinate is exactly representable in `f64` (below `2^53`), but products are not. For `n = 10^15`, `a = (0,0)`, `b = (n, n-1)`, `c = (n-1, n-2)`, the exact orientation is `n(n-2) - (n-1)^2 = -1`; both products round to the same `f64` (`~9.99999999999998e29`) and a naive cross product returns `0`. Near `10^30` one `f64` step is `2^47 ≈ 1.4e14`, so any determinant smaller than that can vanish or flip sign; epsilon guards only move the failure. Classic robustness failures ([EGC chapter](http://www.csun.edu/~ctoth/Handbook/chap45.pdf), [Kettner et al.](https://www.sciencedirect.com/science/article/pii/S1567832604000773)). Shewchuk's adaptive predicates fall back to exact expansion arithmetic only when an error bound cannot certify the sign ([paper](https://link.springer.com/article/10.1007/PL00009321), [code](https://www.cs.cmu.edu/~quake/robust.html), Rust port [geometry-predicates-rs](https://github.com/elrnv/geometry-predicates-rs)). For integer coordinates an integer filter plus exact integer path is simpler and certifiable.

| Quantity (coords in `[-10^15, 10^15]`) | Worst case | Bits |
|---|---:|---:|
| coordinate difference | `2e15 < 2^51` | 51 |
| product of two differences | `4e30 < 2^102` | 102 |
| signed cross product | `8e30 < 2^103` | 103 magnitude bits |
| signed 128-bit magnitude | `2^127 - 1` | 127 |

So orientation and segment-classification signs fit in 128 bits with ~24 bits of headroom; a sign-magnitude cross is safe to about `|coord| < 2^62`. **Do not** assume 128 bits for arbitrary `i64`: differences reach `2^64`, products `2^128`, the cross may need 129 magnitude bits. Validate the cap at every entry point (JSON, DXF, commands, sensor output) and refuse outside it.

**64×64 → 128 without `i128` in Blood.** Represent a product magnitude as `(hi, lo)` of `u64`. With 32-bit halves `a = a0 + 2^32 a1`, `b = b0 + 2^32 b1`: `p00 = a0*b0`; `t = (p00 >> 32) + (a0*b1 & 0xffffffff) + (a1*b0 & 0xffffffff)`; `lo = (p00 & 0xffffffff) | (t << 32)`; `hi = a1*b1 + (a0*b1 >> 32) + (a1*b0 >> 32) + (t >> 32)`. Intermediates fit `u64`. For a signed cross, multiply absolute component differences into two magnitudes, add/subtract per product sign (carry/borrow; smaller from larger), apply the sign. Return `-1/0/1` only. The same helpers back `on_segment`, `segments_intersect`, `point_in_polygon` and trim side.

| Rust option | Exact for contract range | Role |
|---|---|---|
| `i128` | Yes (103 bits); absent in Blood | Rust oracle, fuzz checks |
| `u64` limb pair | Yes, no dependency, ~8 multiplies/cross | Shared Blood/Rust algorithm |
| [`num-bigint`](https://docs.rs/num-bigint) | Arbitrary integers, heap | Oracle; rare >128-bit work |
| [`num-rational`](https://docs.rs/num-rational) | Exact rationals | Arrangement oracle, parameters |
| [`rug`](https://docs.rs/rug) | GMP/MPFR, C toolchain | Benchmarks only |

**Exactness is tiered.**

| Operation | Exact in 128 bits? | Consequence |
|---|---|---|
| Orientation, point-on-segment, segment pair class (proper/touch/overlap) | Yes | Exact predicates and classification |
| Ordering two intersections along one segment | No (`~206` bits) | `f64` order plus ambiguity threshold, or 256-bit/BigInt later |
| Line–circle existence (`r²|d|² - (d×f)²`, ~206 bits) | No | `f64` discriminant; document tangent tolerance; never claim exact tangency |
| Circle–circle existence (`d²` vs `(r1±r2)²`) | Yes | Exact classification; coordinates stay square roots |
| Arc membership near endpoints | Mixed | Exact endpoint orientation; near hits become endpoint or uncertain |
| Lengths, areas, residuals | No | Derived `f64`, never predicates |

**Snapping and tolerance model.** The world is the integer lattice; tolerance is used only where a human or sensor selects a target (snap aperture, import quantisation, clustering raster evidence). Once chosen, commit the exact coordinate. Distinguish *incidence by construction* (shared integer coordinates, stored rational parameter) from *coincidence by tolerance*. Rounding intersections to the grid changes topology; snap rounding guarantees valid output with vertices moved at most `sqrt(2)/2` grid units ([CGAL](https://doc.cgal.org/latest/Snap_rounding_2/index.html), [Hobby 1999](https://doi.org/10.1016/S0925-7721(99)00021-8), [stable snap rounding](https://dl.acm.org/doi/pdf/10.1145/1998196.1998226)). Preserve the rational cutter parameter as trim provenance; if the endpoint must be integer, round once, revalidate incidence, record the residual — a rounded endpoint generally no longer lies exactly on the old line.

**Curves.** Line–circle: substitute `p = a + t(b-a)` into `|p-c|² = r²`; discriminant `D = r²|d|² - (d×f)²` (`d = b-a`, `f = a-c`), not naive `B²-4AC`. Circle–circle: radical axis plus one square root; classify existence exactly, compute coordinates in `f64`, filter arc endpoints with exact orientation. Report tangent/near-coincident cases as touch/uncertain, never a proper crossing. DXF bulges (`tan(θ/4)`) are decimals, so bulge→integer centre/radius/sweep already rounds; record it.

## 2. Planar arrangements, topology and associativity

**Topology.** A DCEL/half-edge map stores half-edges (`origin`, `twin`, `next`, `prev`, `face`) and face walks (outer components and holes); CGAL's `Planar_map` is the reference ([CGAL 2D Arrangements](https://doc.cgal.org/latest/Arrangement_on_surface_2/index.html)). The arrangement is the split graph: every segment cut at every intersection, each edge carrying source entity and parameter interval; face tracing yields point location, hatch boundaries, edge cycles. CGAL's exact circular kernel handles arcs with algebraic degree-two intersections ([Circular Kernel](https://doc.cgal.org/latest/Circular_kernel_2/index.html)) — gold standard, not a v0 dependency.

**Construction.** Bentley–Ottmann reports all `k` intersections of `n` segments in `O((n+k) log n)` ([paper](https://ieeexplore.ieee.org/document/1675432)); robust sweeps need exact predicates and explicit handling of verticals, overlaps and multi-way events ([robust sweep](https://epubs.siam.org/doi/10.1137/S0097539797329373)). For v0, all-pairs with exact classification and AABB rejection is `O(n²)`, fine for hundreds to a few thousand entities, with no event-order bugs. Publish hits in canonical order; add a sweep/spatial index after predicates freeze.

**Incremental move/consequence.** Keep `entity → pairs`, pair hits with parameters, and edges tagged by source entity ids. Moving `E` touches only pairs containing `E` and split points on `E` and partners; the consequence is a sorted diff of removed/added/moved hits and edges. Dependents recompute from explicit references, never proximity.

**Associativity.** Trims, dimensions and hatches are derived nodes over independent geometry. Store `(entity_id, role, parameter/end)` references in an acyclic graph with persistent ids; history shows the fragility of persistent naming under re-evaluation ([Kripac 1997](https://www.sciencedirect.com/science/article/pii/S0010448596000401), [review](https://www.sciencedirect.com/science/article/pii/S1110016818300814)). Recompute in topological order, reject cycles; if a reference vanishes or a boundary opens, mark the dependent `detached`/`not claimed` and keep its last confirmed value. AutoCAD's dimensions degrade when references vanish ([Autodesk](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-8B7E8C96-C30D-409E-881E-7942871E80DA.htm)) and hatches lose associativity when boundaries open ([Autodesk](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-6FF62998-46E5-4649-9F68-3CFC6C4BFC46.htm)). A variational solver ([SolveSpace](https://solvespace.com/tech.pl)) is a later layer.

**Hatch boundaries.** Ray-cast with exact orientation from an interior pick to the containing face; its outer half-edge walk is the boundary, inner cycles are islands. Store boundary edge ids, fill rule, origin; regenerate after edits or detach if the face no longer closes.

**Snap candidates.** Baseline is AutoCAD object snap: endpoint, midpoint, centre, geometric centre, node, quadrant, intersection (incl. apparent/extended), insertion, perpendicular, tangent, nearest ([Autodesk](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-50383F73-4F23-4F70-B4FC-52D5748D80AF.htm)).

| Snap | Candidate from cursor `q` | Exactness |
|---|---|---|
| Endpoint/node/insertion | stored vertex/anchor | integer |
| Midpoint | `(a+b)/2`; arc midpoint | rational or one rounding |
| Centre / geometric centre | circle/arc centre; polyline centroid | exact / approximate |
| Quadrant | `centre ± (r,0)` or `(0,r)` | integer if inputs are |
| Intersection | line–line, extended, line–arc, arc–arc | line–line exact; curves approximate |
| Perpendicular / nearest | projection `a + ((q-a)·d)/(d·d) d`, clamped for nearest | rational |
| Tangent | from `q` to circle: angle `±acos(r/|q-c|)` | square root; side picks one |

Use an explicit aperture in µm (pixels only with known scale); rank by type priority, distance, entity id; show the candidate kind before commit; never snap outside the aperture.

**Polygon/offset/boolean libraries.**

| Library | Strengths | Limits here |
|---|---|---|
| [`i_overlay`](https://github.com/iShape-Rust/iOverlay) | Rust integer `i16/i32/i64` + float APIs; booleans, self-intersection, fill rules, buffering, polyline clip; powers `geo` | Range `±2^62` (fits `10^15`), bounds unchecked, no native arcs ([docs](https://docs.rs/i_overlay/latest/i_overlay/core/integer/index.html)) |
| [`Clipper2`](https://github.com/PolyClipping/Clipper2) / [`clipper2-rs`](https://github.com/serdarvaran/clipper2-rs) | Mature integer clipping/offsetting | Accuracy degrades beyond `±1e15`; shift to local origin ([docs](https://www.angusj.com/clipper2/Docs/Overview.htm)) |
| [`cavalier_contours`](https://github.com/jbuckmccready/cavalier_contours) | True line/arc offsets and booleans | `f64`/fuzzy topology; bulge in `[-1,1]`; not authority |
| [`geo`](https://github.com/georust/geo) / [`geo-booleanop`](https://github.com/21re/rust-geo-booleanop) | Broad Rust types; `geo` booleans use `i_overlay` | `f64`; no certified incidence |
| CGAL | Exact constructions, arrangements, circular arcs | C++ dependency; oracle |

v0 gives the exact plan no float polygon dependency. Use `i_overlay` later for integer hatch/offset polygons after local-origin checks; chord arcs only with recorded sagitta residual.

## 3. Vector import: loss map

| Format | Parse | Lost / approximated | v0 approach |
|---|---|---|---|
| DXF | ASCII `(code, value)` pairs; `SECTION/ENDSEC`; `TABLES` (LAYER, LTYPE), `BLOCKS`, `ENTITIES`; group 8 layer, 6 linetype, 10/20 coords; LWPOLYLINE group 42 bulge `tan(θ/4)` ([Autodesk](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DXF/files/GUID-748FC305-F3F2-4F74-825A-61F04D757A50.htm), [ezdxf](https://ezdxf.readthedocs.io/en/stable/dxfinternals/filestructure.html)) | `INSERT` transforms, OCS/extrusion, `$INSUNITS`, precision, dashes, lineweights/colours, splines, ellipses, hatches, dimensions, paper space | LINE, LWPOLYLINE, ARC, CIRCLE, TEXT + layers; no block expansion; report unsupported counts; refuse unit conversion; record bulge residual |
| PDF | Content streams: `m l c v y h re`, paint `S f f* B b n`, `q/Q/cm`, `W` clip, `BT/ET Tj/TJ` ([PDF 32000-1](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf)); extract via PDFium/MuPDF/PyMuPDF ([drawings](https://pymupdf.readthedocs.io/en/latest/classes/page/drawings.html), [text boxes](https://docs.rs/pdfium/latest/pdfium/struct.PdfiumTextPage.html)) | No layers/semantics; strokes/fills/dashes/clips; cubics not arcs; text as glyphs/outlines; rotation/crop boxes; hidden geometry; 1/72-inch units | Later; paths + character boxes; apply CTM/clips; report Bézier flattening error; never infer semantics |
| SVG | `<path>` `M/L/H/V/C/S/Q/T/A/Z`, elliptical arcs, transforms, `viewBox` ([SVG](https://www.w3.org/TR/SVG11/paths.html), [arc notes](https://www.w3.org/TR/SVG11/implnote.html)); `usvg` normalises | CSS/markers/filters/clips, images, non-standard layers, circles turned ellipses by transforms, text | Later; flatten Béziers at recorded tolerance; keep or refuse ellipses; no units without `width/height` |

Vector input is not semantic truth: a PDF of a scan is an image; a DXF `INSERT` is unresolved until transformed. Each adapter emits `scarpa.sensed/1` plus a deterministic unsupported-feature report in `paper.note`.

## 4. Raster sensor (paper/sketch), no vision model

Realistic claim: a flat, reasonably lit sheet with four detectable edges or a declared fiducial board. Learned dewarping ([DocUNet](https://openaccess.thecvf.com/content_cvpr_2018/papers/Ma_DocUNet_Document_Image_CVPR_2018_paper.pdf)) and vectorisation are context only.

| Stage | Deterministic method | Failure / reporting |
|---|---|---|
| Paper detection | Downscale; threshold/saturation mask; Sobel/Canny; largest convex quad contour or four dominant Hough lines; corners as line intersections | Shadows, cropping; reject non-convex quad; report corner residual |
| Lens/homography | Undistort if calibrated; normalised DLT (8×8 SVD for 4 points, least squares for more), optional RANSAC + LM ([Hartley & Zisserman](https://users.cecs.anu.edu.au/~hartley/Papers/CVPR99-tutorial/tutorial.pdf), [OpenCV](https://docs.opencv.org/4.x/d9/dab/tutorial_homography.html)) | Planar only; folded paper violates model; report reprojection RMS px, worst-case µm |
| Calibration/scale | Declared sheet size or printed board with known spacing; ChArUco/ArUco/AprilTag corners and intrinsics ([ChArUco](https://docs.opencv.org/4.13.0/df/d4a/tutorial_charuco_detection.html), [AprilTag](https://april.eecs.umich.edu/media/pdfs/olson2011tags.pdf), [Zhang 2000](https://doi.org/10.1109/34.888718)) | No declared size/dimension ⇒ `unclaimed`; never infer scale from proportions |
| Ink extraction | Large-window blur/median or morphological closing background, divide/subtract; local adaptive threshold (Sauvola/Niblack), not global Otsu ([Sauvola & Pietikäinen](https://www.sciencedirect.com/science/article/abs/pii/S0031320399000552), [DIBCO](https://users.iit.demokritos.gr/~bgat/DIBCO2009/DIBCO2009.pdf)) | Pencil, shadow, show-through; mask F-measure/PSNR is not µm accuracy |
| Hand occlusion | Mask large non-stroke blobs, break strokes at the mask, mark gaps, lower confidence | No deterministic recovery under a hand; never inpaint and claim a line; request retake |
| Line detection | LSD (gradient regions + a-contrario NFA), EDLines (edge drawing + least-squares split), or Hough + RANSAC/TLS ([LSD](https://ieeexplore.ieee.org/document/4731268), [EDLines](https://www.sciencedirect.com/science/article/pii/S0167865511001772), [RANSAC](https://dl.acm.org/doi/10.1145/358669.358692)) | Fragmentation, double edges; fit ink/skeleton pixels; report RMS residual |
| Skeleton/graph | Zhang–Suen or Guo–Hall thinning ([Zhang–Suen](https://dl.acm.org/doi/10.1145/357994.358023), [Guo–Hall](https://dl.acm.org/doi/10.1145/62065.62074)); prune spurs, cluster junctions, trace chains | Junction bias; collapse junctions deterministically |
| Fit/simplify | TLS/RANSAC line; Pratt or Taubin circle, validated by Chernov–Lesort ([Pratt](https://dl.acm.org/doi/10.1145/37402.37420), [Taubin](http://mesh.brown.edu/taubin/pdfs/taubin-pami91.pdf), [Chernov–Lesort](https://arxiv.org/pdf/cs/0301001)); RDP or Visvalingam–Whyatt ([RDP](https://utppublishing.com/doi/10.3138/FM57-6770-U75U-7727), [VW](https://www.tandfonline.com/doi/abs/10.1179/000870493786962263)) | Pixel thresholds → µm; junctions/arc ends survive simplification; enough angular support |

**Uncertainty.** A homography has 8 DoF: four points determine it, more should be overdetermined with residual. Propagate corner noise through the Jacobian (or a fixed-seed ensemble) to µm uncertainty at sheet corners; report worst case plus each entity's RMS residual. `calibration: known` needs a declared physical basis; straightness and scale only check distortion, not prove it absent.

**Determinism.** Fix decode path, grayscale weights, kernels, thresholds and iteration orders; RANSAC exhaustive or fixed-seed; no unordered-map iteration, clocks or parallel float reductions; canonical ordering and fixed rounding; record parameters in the pipeline version and `paper.note`.

| Need | Crate | Role / caveat |
|---|---|---|
| Decode PNG/JPEG | `image` | v0 pins `png`; add for camera input |
| Filters, edges, Hough, morphology | `imageproc` | Baseline; Hough below LSD; verify iteration order |
| SVD/DLT/LM | `nalgebra` | Homography, SVD, Jacobians; pure Rust |
| Calibration / fiducials | `opencv` (feature-gated) or pure-Rust [`locus-tag`](https://github.com/NoeFontana/locus-tag), [`vision-calibration`](https://vitalyvorobyev.github.io/calibration-rs/book/architecture.html) | OpenCV breaks v0 rule; vet pure-Rust accuracy |
| QR/fiducial payload | [`rqrr`](https://crates.io/crates/rqrr), [`zxing-cpp`](https://crates.io/crates/zxing-cpp) | Sheet id/scale; decoding is not measurement |
| Exact polygons later | `i_overlay` + Blood `exact2d` | Hatches/offsets; Blood is authority |

## 5. Sketch understanding / CAD literature

| Work | Establishes | Consequence |
|---|---|---|
| [SketchGraphs](https://arxiv.org/html/2007.08506) | 15M CAD sketches with constraint graphs | Benchmark from vector primitives, not pixels |
| [FloorPlanCAD](https://openaccess.thecvf.com/content/ICCV2021/papers/Fan_FloorPlanCAD_A_Large-Scale_CAD_Drawing_Dataset_for_Panoptic_Symbol_Spotting_ICCV_2021_paper.pdf), [ArchCAD-400k](https://arxiv.org/html/2503.22346) | Vector floor plans; learned symbol spotting | Semantics is a separate trained, vector-input problem |
| [Deep Vectorization of Technical Drawings](https://www.ecva.net/papers/eccv_2020/papers_ECCV/papers/123580579.pdf) | Learned cleaning + primitive prediction | Needs training data/GPU; not offline v0 |
| [PolyVector fields](https://dl.acm.org/doi/fullHtml/10.1145/3202661) | Junction-aware vectorisation | Judge graph stage on topology, not pixels |
| [Free2CAD](https://dl.acm.org/doi/fullHtml/10.1145/3528223.3530133), [Sketch2CAD](https://dl.acm.org/doi/fullHtml/10.1145/3414685.3417807) | Learned sketch→CAD sequences | Intent inference is research-grade; the architect remains parser |

Realistic without LLM vision: lines, polylines, circles/arcs and junctions from clean scans with calibrated residuals; vector import with loss map; exact arrangement/snapping/trims/measurement in Blood. Not realistic in v0: semantic walls/doors, scale from unconfirmed dimension text, occluded strokes, design intent. Evaluate geometry (endpoint/intersection recall, Chamfer distance, stroke-length error, RMS residual µm) separately from semantics (F1). Primary benchmark: synthetic truth with controlled blur, skew, noise, occlusion, plus a few real captures.

## 6. Testing

1. **Deterministic vectors:** the `n=10^15` example, permutations, overlaps, shared endpoints, verticals, duplicates, boundary coordinates; signs vs `i128` and `BigInt`.
2. **Property-based** (`proptest`, [book](https://proptest-rs.github.io/proptest); [QuickCheck](https://doi.org/10.1145/351240.351266)): full-range uniform, small grids with duplicates, constructed near-collinear triples. Properties: cyclic invariance, swap/reflection negation, integer translation and 90° rotation invariance, output in `{-1,0,1}`.
3. **Metamorphic intersection oracle:** swapping segments returns the same point with parameters swapped; integer translation translates the hit; reversal maps `t → 1-t`; proper hits pass side tests; overlaps equal the sorted shared interval. Cross-check against a Rust `BigRational` solver.
4. **Arrangement invariants:** every edge has a source; every proper pair appears once; no output edges cross properly; face walks close; an interior segment adds one face; incremental move equals full rebuild byte-for-byte after sorting.
5. **Fuzzing:** `cargo-fuzz` ([book](https://rust-fuzz.github.io/book/cargo-fuzz.html)) over DXF/JSON and geometry entry points; no panics, hangs, unbounded allocation, or out-of-range acceptance; include near-degenerate inputs.
6. **Tolerance table:** predicates/topology zero tolerance; integer µm coordinates; materialised intersections nearest µm (`<= sqrt(2)/2` µm error); explicit `tol_um` for snaps; vector import `<= 0.5` µm per coordinate; raster residuals reported, never folded into predicates. Never loosen a frozen golden/threshold with product code; add scenarios under the oracle guard.

## 7. Recommendation and experiments

**Blood `exact2d` v0.** Implement `mul64`, 128-bit add/sub/compare and signed cross as pure functions; build `orient`, segment classification, `point_in_polygon` and trim-side selection on exact signs. Validate `|coord| <= 10^15` at entry. Classify `SegHit` exactly first, compute `f64` parameters only for `.Point`, materialise to µm as a separate rounding step. Solve curves in `f64` with explicit tangents, never claiming exact tangency. Lengths/areas are derived `f64` with compensated summation. Order intersections along a segment by `f64` parameter with an explicit ambiguity threshold (256-bit limbs or BigInt if promoted). Then add snap candidates and arrangement helpers behind the contract, replace all-pairs with a sweep/spatial index, add incremental updates, and layer trims, dimensions and hatches on the DAG.

**Rust sensor next.** Stay on pinned `serde`/`serde_json`/`png`/`sha2` with a hand-rolled planar pipeline; add `image` and `nalgebra` for JPEG and SVD homography; use `i_overlay` after local-origin checks; evaluate `cavalier_contours` for arc offsets only. Put fiducials behind a calibration feature; a printed board plus declared scale is the cleanest route to `calibration: known`.

**Five experiments.**

1. **Predicate parity and cost.** Blood limb predicates vs Rust `i128`/`BigInt` on one million full-range, grid, near-collinear and boundary triples. Success: zero mismatches, `n=10^15` returns `-1`, acceptable ns/orientation.
2. **Arrangement and move consequence.** Random/adversarial sheets (50–2,000 segments: overlaps, verticals, triple crossings, near-coincident hits); compare with a BigRational oracle and verify single-entity move equals full rebuild. Record time and ambiguous-order buckets.
3. **Synthetic raster sweep.** Known plans at 150/300/600 dpi with blur, skew, illumination gradient, stroke width, noise and occluders; corner→homography→ink→trace→fit. Report endpoint/intersection recall, RMS residual µm, over-segmentation, false positives.
4. **Real capture and calibration.** Photograph printed A3/A4 plans from several angles; compare corner homography, fiducial rectification and flatbed scan. Success: µm error map, stable `known` with declared scale, refusal/`unclaimed` without.
5. **Vector loss audit.** DXF fixtures for layers, units, bulges, blocks, linetypes, arcs/circles and unsupported entities (then PDF/SVG); measure round-trip error and dropped properties. Success: complete loss report, zero silent reinterpretation.
