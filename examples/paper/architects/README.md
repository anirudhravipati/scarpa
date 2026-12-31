# Public-domain plan corpus for the paper sensor

Real architectural plan sheets with clear rights, for testing Scarpa's deterministic paper
sensor (`loop/sense`) on drawings it did not synthesise. Every file is a **HABS measured
drawing** (US Government work, public domain) downloaded from the Library of Congress on
**2026-12-31**. No original architect drawings are included.

- **13 sheets, 14.85 MiB (15,575,348 bytes)**, all single-page bitonal TIFFs (1-bit, 200–400 dpi).
- Exact metadata (source page, direct URL, permalink, rights, SHA-256, bytes, dimensions):
  [`manifest.json`](manifest.json). Attribution: [`NOTICE.md`](NOTICE.md).
- Research notes (what exists legally per architect, URL patterns, testing advice):
  [`docs/research/public-plan-corpus.md`](../../../docs/research/public-plan-corpus.md).

## Rights in one line

Each record's Library of Congress rights advisory reads *"No known restrictions on images
made by the U.S. Government; images copied from other sources may be restricted."* The NPS
HABS drawing guidelines state that HABS drawings are placed in the public domain at the
Library of Congress. These are the US Government's measured drawings (redrawn by HABS
delineators), not the architects' original drawings.

## Corpus

| Architect | Building (survey) | File | Format | Rights | What to test on it |
|---|---|---|---|---|---|
| — (HAPCo House, GP-01b source) | Hawaiian Pineapple Co. (HAPCo) Ltd. House, Lanai City, HI — HABS HI-547, sheet 1 of 3, *Site Plan* | `hapco-house/habs-hi-547-sheet-01-site-plan.tif` | TIFF 1-bit G4, 300 dpi, 10800×7253, 588 KB | Public domain (US Gov., HABS) | Site plan with hand-lettered title, text block, trees and location map; non-floor-plan control. |
| — (HAPCo House, GP-01b source) | HAPCo House — HABS HI-547, sheet 2 of 3, *Floor Plan and Sections* | `hapco-house/habs-hi-547-sheet-02-floor-plan-and-sections.tif` | TIFF 1-bit G4, 300 dpi, 10800×7253, 455 KB | Public domain (US Gov., HABS) | **Baseline real-paper test.** Verified at LOC: the exact sheet the GP-01b fixture reconstructs. Floor plan at 3/8″ = 1′-0″ with overall chains (36′-6½″ × 18′-4″), rooms 100–106, two sections, north arrow. |
| — (HAPCo House, GP-01b source) | HAPCo House — HABS HI-547, sheet 3 of 3, *Elevations* | `hapco-house/habs-hi-547-sheet-03-elevations.tif` | TIFF 1-bit G4, 300 dpi, 10800×7259, 640 KB | Public domain (US Gov., HABS) | Four elevations at 3/8″ = 1′-0″; negative control (no plan on sheet). |
| Frank Lloyd Wright | Frederick C. Robie House, Chicago, IL — HABS IL-1005, sheet 2 of 25, *First (Ground) Floor Plan* | `wright/habs-il-1005-robie-house-sheet-02-first-ground-floor-plan.tif` | TIFF 1-bit G4, 400 dpi, 9654×7616, 660 KB | Public domain (US Gov., HABS) | 1963 hand-lettered HABS sheet, faint thin ink on white; low-contrast stroke tracing, room labels, notes block, 1/4″ scale. |
| Frank Lloyd Wright | Robie House — HABS IL-1005, sheet 3 of 25, *Second (Main) Floor Plan* | `wright/habs-il-1005-robie-house-sheet-03-second-main-floor-plan.tif` | TIFF 1-bit G4, 400 dpi, 9654×7616, 630 KB | Public domain (US Gov., HABS) | Same 1963 set; main floor with living/dining rooms, inglenook and service rooms; pair with sheet 2 for storey matching. |
| Frank Lloyd Wright | William H. Winslow House, River Forest, IL — HABS IL-1061, sheet 2 of 5, *First Floor Plan* | `wright/habs-il-1061-winslow-house-sheet-02-first-floor-plan.tif` | TIFF 1-bit G4, 400 dpi, 9634×7584, 641 KB | Public domain (US Gov., HABS) | Clean 1964 ink-drafted plan at 1/4″: curved porch/stair walls, door swings, wall poche, title block. |
| Frank Lloyd Wright | Unity Temple, Oak Park, IL — HABS IL-1093, sheet 4 of 7, *Plan Balcony Level* | `wright/habs-il-1093-unity-temple-sheet-04-plan-balcony-level.tif` | TIFF 1-bit G4, 400 dpi, 9652×7584, 837 KB | Public domain (US Gov., HABS) | 1997/2003 hand-drafted plan: heavy poche, terraces, thick walls, dense dimensions; tests line-vs-poche separation. |
| Frank Lloyd Wright | Unity Temple — HABS IL-1093, sheet 5 of 7, *Plan Ground Floor* | `wright/habs-il-1093-unity-temple-sheet-05-plan-ground-floor.tif` | TIFF 1-bit G4, 400 dpi, 9642×7584, 736 KB | Public domain (US Gov., HABS) | Ground floor (auditorium, foyer, cloister, classrooms); pairs with sheet 4. |
| Frank Lloyd Wright | Fallingwater (Kaufmann House), Ohiopyle, PA — HABS PA-5346, sheet 4 of 11, *First Floor Plan* | `wright/habs-pa-5346-fallingwater-sheet-04-first-floor-plan.tif` | TIFF 1-bit LZW, 400 dpi, 13632×17683, 2.39 MiB | Public domain (US Gov., HABS) | 2010 Peterson Prize E-size sheet: terraces, stone paving hatch, contours, built-in furniture; dense linework at maximum resolution. |
| Frank Lloyd Wright | Fallingwater — HABS PA-5346, sheet 5 of 11, *Second Floor Plan* | `wright/habs-pa-5346-fallingwater-sheet-05-second-floor-plan.tif` | TIFF 1-bit LZW, 400 dpi, 13632×17685, 2.26 MiB | Public domain (US Gov., HABS) | Second floor with bedrooms, study, stairs, terraces, planting; pairs with sheet 4. |
| Frank Lloyd Wright | Tan-Y-Deri, Taliesin, Spring Green, WI — HABS WI-349, sheet 3 of 12, *Ground Floor* | `wright/habs-wi-349-tan-y-deri-sheet-03-ground-floor.tif` | TIFF 1-bit G4, 400 dpi, 14450×9632, 405 KB | Public domain (US Gov., HABS) | 1/4″ ground-floor plan sitting small on a large E-size sheet with wide margins; tests plan-region finding. |
| Louis Kahn (Stonorov & Kahn) | Camp Hofnung, Dormitory No. 1, Pipersville, PA — HABS PA-6207-A, sheet 2 of 6, *Floor Plan* | `kahn/habs-pa-6207-a-camp-hofnung-dormitory-no-1-sheet-02-floor-plan.tif` | TIFF 1-bit G4, 400 dpi, 14460×9632, 615 KB | Public domain (US Gov., HABS) | 1995 plan with sparse ink on a mostly blank sheet; north arrow, room names, dimensions; tests thresholding and region-of-interest finding. |
| Louis Kahn | Margaret Esherick House, Philadelphia, PA — HABS PA-6775, sheet 1 of 4, *Title sheet with floor plans* | `kahn/habs-pa-6775-esherick-house-sheet-01-title-sheet-with-floor-plans.tif` | TIFF 1-bit uncompressed, 200 dpi, 7200×4800, 4.15 MiB | Public domain (US Gov., HABS) | 2009 composite sheet: title text, site plan, first- and second-floor plans, grey screened tones; tests multi-plan segmentation and text handling. |

Sheet titles and scales were verified by opening the downloaded TIFFs (see `manifest.json`
notes). Files keep a slug of the record and sheet so they can be traced back without the
manifest.

## Not available (nothing unlicensed was substituted)

| Architect | Status | Why |
|---|---|---|
| **Carlo Scarpa** (d. 1978) | None | No LOC HABS/HAER/HALS record (`q=scarpa` → 0). Archivio Carlo Scarpa (Museo di Castelvecchio, Verona) terms of use prohibit reproduction/download/saving/publication except personal non-commercial download and print. Works still in copyright. |
| **Jørn Utzon** (d. 2008) | None | No LOC HABS/HAER/HALS record (`q=utzon` → 0). Utzon Archives (Utzon Center / Aalborg University) provide material "for research and educational use only"; Sydney Opera House drawings at State Library of NSW / MHNSW are rights-managed. Works still in copyright. |
| **Le Corbusier** (d. 1965) | None | No HABS measured drawings: HABS NY-6076 (UN Headquarters, LOC `ny0948`) has photos + data pages only; no HABS record for the Carpenter Center. Works still in copyright (FLC/ADAGP). |
| **Alvar Aalto** (d. 1976) | None | No LOC HABS/HAER/HALS record (`q=aalto` → 0). Baker House drawings are held by MIT (Facilities Archive / MIT DOME) and credited © ARS/Kuvasto; no open licence found. Works still in copyright. |
| **Louis Kahn**, other buildings | Only Esherick House and Camp Hofnung Dormitory No. 1 | LOC author search "kahn louis" gives three HABS records: PA-6775 (4 sheets), PA-6207-A (6 sheets) and University of Pennsylvania Dental Hall (`pa3376`, photos/data only). No HABS measured drawings located for Exeter Library, Richards Labs, Salk Institute or Trenton Bath House. |
| **Frank Lloyd Wright**, more buildings | Available to expand | Price Tower (HABS OK-67, LOC `ok0106`, 17 sheets), Fallingwater Guest House (HABS PA-5346-A, LOC `pa2187`, 4 sheets), Taliesin West units (HABS AZ-218-A…G, LOC `az0668`, `az0669`, `az0677`, `az0678`, `az0718`), plus remaining sheets of Robie, Unity Temple, Winslow, Tan-Y-Deri and Fallingwater. Ennis House (`ca0227`) has only an elevation/gates sheet; Hollyhock House (`ca0231`) has no drawings. |

## Verifying and regenerating

```powershell
# verify every file against the manifest (PowerShell 7+ / Python)
python -c "import json,hashlib,os; r='examples/paper/architects'; m=json.load(open(r+'/manifest.json',encoding='utf-8')); [print(it['id'], hashlib.sha256(open(os.path.join(r,it['file']),'rb').read()).hexdigest()==it['sha256']) for it in m['items']]"
```

To re-download one sheet, use its `direct_file_url` from `manifest.json`, e.g.:

```powershell
curl.exe -L -o habs-hi-547-sheet-02-floor-plan-and-sections.tif `
  "https://tile.loc.gov/storage-services/service/pnp/habshaer/hi/hi0900/hi0934/sheet/00002a.tif"
```

The direct-URL pattern is
`https://tile.loc.gov/storage-services/service/pnp/habshaer/<st>/<st>NNN/<record>/sheet/0000Na.tif`
(for example `il/il0000/il0039/sheet/00002a.tif`), with 1024 px and 640 px JPEG service
images at `0000Nv.jpg` and `0000Nr.jpg`. `www.loc.gov` record pages and JSON endpoints may be
slow or challenge automated clients; `tile.loc.gov` and `cdn.loc.gov` serve the files
directly. `.gitattributes` in this directory marks `*.tif` as binary so Git does not touch
line endings.
