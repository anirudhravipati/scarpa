# Public-domain plan corpus for testing paper understanding

**Scope.** Which real architectural plan sheets can Scarpa legally commit and test its deterministic paper sensor on, focused on Carlo Scarpa, Frank Lloyd Wright, Louis Kahn, Le Corbusier, Alvar Aalto and Jørn Utzon. Verified **2026-12-31**; files and metadata are in [`examples/paper/architects/`](../../examples/paper/architects/README.md).

**Outcome.** The only clean, substantial source is the US **Historic American Buildings Survey (HABS/HAER/HALS)** at the Library of Congress: US Government measured drawings, public domain, free to download, scanned at 300–400 dpi as small bitonal TIFFs. It yields plans for **Frank Lloyd Wright** (8 sheets from 5 buildings committed) and **Louis Kahn** (2 records, both committed), plus the three **HABS HI-547 HAPCo House** sheets behind the GP-01b fixture. It yields nothing for **Scarpa, Utzon, Le Corbusier or Aalto**: no HABS measured drawings of their buildings exist, and their own drawings remain in copyright with no open-licence release. LOC holds no sheet PDFs (its PDFs are data pages and captions); sheets are images only.

## What was downloaded (13 sheets, 14.85 MiB)

| Architect | Building / record | Sheets | Character |
|---|---|---|---|
| — (fixture source) | HAPCo House, HABS HI-547 (`hi0934`) | 1 site plan; 2 floor plan + sections; 3 elevations | 300 dpi, hand-lettered 3/8″; **sheet 2 is the verified GP-01b source** (36′-6½″ × 18′-4″ chain, rooms 100–106, sections A/B). |
| Frank Lloyd Wright | Robie House, HABS IL-1005 (`il0039`) | 2 first floor; 3 second floor | 1963 hand-lettered, faint thin ink, 400 dpi. |
| Frank Lloyd Wright | Winslow House, HABS IL-1061 (`il0316`) | 2 first floor | 1964 ink-drafted, clean poche. |
| Frank Lloyd Wright | Unity Temple, HABS IL-1093 (`il0318`) | 4 balcony level; 5 ground floor | 1997/2003 hand-drafted, heavy poche, dense dimensions. |
| Frank Lloyd Wright | Fallingwater, HABS PA-5346 (`pa1690`) | 4 first floor; 5 second floor | 2010 Peterson Prize E-size, 13632×17683, LZW, paving/contour hatch. |
| Frank Lloyd Wright | Tan-Y-Deri, HABS WI-349 (`wi0376`) | 3 ground floor | 400 dpi, small plan, wide margins. |
| Louis Kahn (Stonorov & Kahn) | Camp Hofnung Dormitory No. 1, HABS PA-6207-A (`pa3501`) | 2 floor plan | 1995, sparse ink on a mostly blank sheet. |
| Louis Kahn | Margaret Esherick House, HABS PA-6775 (`pa4101`) | 1 title sheet with site + two floor plans | 2009, 200 dpi uncompressed, grey tones, three drawings on one sheet. |

Full metadata per item (URLs, SHA-256, bytes, pixels, dpi, compression, sheet title) is in `manifest.json`.

## Rights: what is clean and why

Each LOC record prints: *"No known restrictions on images made by the U.S. Government; images copied from other sources may be restricted"* (<https://www.loc.gov/rr/print/res/114_habs.html>). The NPS *HABS Guidelines* state HABS drawings are "placed in the public domain at the Library of Congress" and that "HABS drawings are in the public domain" (<https://www.nps.gov/subjects/heritagedocumentation/upload/HABS-Guidelines-Measured-Drawings_508.pdf>). That covers the US Government's measured drawings — redrawn by HABS delineators — not the architects' original drawings, which remain protected. Sheets ask for a credit line: "Historic American Buildings Survey, National Park Service, name of delineator, date of the drawing" (per-item lines in `NOTICE.md`).

## What exists legally — and what does not

- **Frank Lloyd Wright** (d. 1956): the richest vein. Beyond the five buildings committed, LOC holds Price Tower (HABS OK-67, LOC `ok0106`, 17 sheets, first floor plan on sheet 4), Fallingwater Guest House (HABS PA-5346-A, LOC `pa2187`, 4 sheets) and Taliesin West units (HABS AZ-218-A…G; e.g. `az0668`, `az0669`, `az0677`, `az0678`, `az0718`), plus the remaining sheets of the five sets here (Robie 25, Unity Temple 7, Winslow 5, Tan-Y-Deri 12, Fallingwater 11). Ennis House (`ca0227`) has one sheet only (west elevation and gates, no plan); Hollyhock House (`ca0231`) has photos/data only.
- **Louis Kahn** (d. 1974): two HABS records carry measured drawings — Esherick House (PA-6775, 4 sheets) and Camp Hofnung Dormitory No. 1 (PA-6207-A, 6 sheets, from Kahn's 1947 partnership with Stonorov). The third author hit, University of Pennsylvania Dental Hall (`pa3376`), has photos and data pages only. No HABS measured drawings were found for Exeter Library, Richards Labs, Salk or Trenton Bath House.
- **Le Corbusier** (d. 1965): nothing. HABS NY-6076 (UN Headquarters, `ny0948`) has photos and data pages only; no HABS record for the Carpenter Center. Original drawings: © Fondation Le Corbusier / ADAGP.
- **Alvar Aalto** (d. 1976): nothing. LOC HABS searches for "aalto" return zero. Baker House drawings sit in MIT's Facilities Archive / DOME, credited © ARS/Kuvasto; no open licence found.
- **Carlo Scarpa** (d. 1978): nothing. HABS search "scarpa" returns zero. The Archivio Carlo Scarpa (Museo di Castelvecchio – Musei Civici di Verona) Terms of Use make the material the museum's exclusive property and prohibit downloading, saving, publication or reproduction beyond personal non-commercial download-and-print (<https://archiviocarloscarpa.it/en/terms-of-use/>).
- **Jørn Utzon** (d. 2008): nothing. HABS search "utzon" returns zero. The Utzon Archives (Utzon Center / Aalborg University) provide material "for research and educational use only" (<https://utzon-archives.aau.dk/>); the Sydney Opera House drawings (State Library of NSW / MHNSW) are rights-managed.

For these four the manifest says "none legally usable"; nothing unlicensed was substituted. Getting their plans needs a licence or public-domain release, not a download.

## Formats and direct URLs

LOC's technical information (<https://www.loc.gov/collections/historic-american-buildings-landscapes-and-engineering-records/about-this-collection/technical-information>) describes drawings in B (18×24 in), D (24×36 in) or E (34×44 in) sizes scanned at 400 dpi, 1-bit, lossless ITU Group IV TIFF (typically 700–800 KB). Downloads match that, with exceptions: HAPCo is 300 dpi; Esherick is 200 dpi uncompressed (4.3 MB); Fallingwater is LZW (2.0–4.1 MB); all are 1-bit, no greyscale antialiasing.

- **Record page:** `https://www.loc.gov/item/<id>/`, gallery `https://www.loc.gov/resource/hhh.<id>.sheet?st=gallery&c=100`, single sheet `...sheet?sp=N`.
- **Permalink:** `https://hdl.loc.gov/loc.pnp/hhh.<id>/sheet.0000Na` (sheet number zero-padded to 4 digits; `a` is the archival scan).
- **Direct file (worked):** `https://tile.loc.gov/storage-services/service/pnp/habshaer/<st>/<st>NNN/<id>/sheet/0000Na.tif`, e.g. `.../pa/pa1600/pa1690/sheet/00004a.tif`. Service JPEGs: `0000Nv.jpg` (1024 px), `0000Nr.jpg` (640 px); thumbnails `0000N_150px.jpg`. `cdn.loc.gov/service/pnp/habshaer/...` serves the same paths.
- **Gotcha:** `www.loc.gov` HTML and `?fo=json` endpoints were slow and often returned 403/Cloudflare challenges to plain HTTP clients; `tile.loc.gov` and `cdn.loc.gov` served files directly. Guessed `/master/.../hi0934sheet2.pdf`-style paths returned 404/520, but sheets are not PDFs: sheet 2 of HI-547 is at `.../hi/hi0900/hi0934/sheet/00002a.tif` (466,314 bytes) and opened correctly here.

## How to expand

Search HABS/HAER/HALS by author (`https://www.loc.gov/pictures/search/?q=%22kahn+louis%22&co=hh&fi=author` works well) or fetch a record's sheet gallery to read titles. Check the Medium line for "Measured Drawing(s)" and the rights advisory first. Use `0000Nv.jpg` for quick tests, `0000Na.tif` for sensor ground truth. Other federal sources (NPS, GSA, state DOTs) may add public-domain sheets but were not surveyed; Wikimedia Commons mirrors many HABS sheets (e.g. Price Tower) with the same LOC provenance.

## Recommendations for testing "paper understanding"

1. **Start with HAPCo HI-547 sheet 2.** It is the exact sheet the GP-01b fixture reconstructs, so paper→model residuals can be checked against authored facts (overall chains, wall height 7′-10″, ridge 16′-3½″, 3/8″ scale). Sheets 1 and 3 are non-plan controls.
2. **Test across drafting eras.** 1963–64 hand-lettered sheets (Robie, Winslow) have thin, uneven ink that stresses binarisation and line fitting; 1990s hand-drafted sheets (Unity Temple, Camp Hofnung) have thick poche and crisp dimensions; Fallingwater (2010) has uniform line weights, hatching and contours at 400 dpi; Esherick is 200 dpi with grey screens and three drawings on one sheet.
3. **Exercise scale from printed evidence.** Scales differ (HAPCo 3/8″; Robie, Winslow, Unity Temple, Tan-Y-Deri 1/4″); bar scales, overall chains and title-block notes should be cross-checked, with `calibration: "unclaimed"` when none is read. HAPCo sheet 2's chain sums exactly (5′-0¾″ + 21′-5¾″ + 10′-0″ = 36′-6½″).
4. **Separate linework classes.** Evaluate poche vs hatch vs text vs dimension ticks and door-swing arcs where they coexist (Unity Temple sheet 5, Fallingwater sheet 4, Esherick sheet 1). The sensor should emit geometry only, never semantic wall/door labels.
5. **Measure registration and region finding.** Pairs from one set (Robie 2/3, Unity 4/5, Fallingwater 4/5) test multi-storey alignment; Camp Hofnung and Tan-Y-Deri test finding a small plan on a mostly blank E-size sheet.
6. **Mind the bitonal scan.** All files are 1-bit: stroke width is quantised to whole pixels (at 400 dpi, 1 px ≈ 0.064 mm on paper), so report residuals in paper millimetres with dpi and scale recorded rather than comparing raw values across sheets. This corpus is scanned paper only; vector-path testing needs another source.
