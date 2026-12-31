# Font research — bundled type for the drawing, UI, command line and plot

**Scope.** Picks open-source fonts for Scarpa (Blood core, Rust/wgpu viewer, SVG/PDF plot, Windows-first). Today [`viewer/src/text.rs`](../../viewer/src/text.rs) loads Segoe UI, Microsoft YaHei and Segoe UI Symbol/Emoji via `fontdue` 0.9.5; the PDF writer uses unembedded standard-14 Helvetica/WinAnsi ([render.md](../render.md)) — proprietary, Windows-only, no CJK or non-WinAnsi text.

**Method (2026-12-31).** Versions and licences come from official pages; official archives were measured outside the repo with fontTools 4.64.0 (version, glyphs, `fvar`, `fsType`, cap/x-height, digit advances, GSUB, cmap). "Verified" = measured. Coverage is a 52-symbol CAD suite (Latin-1 symbols, arrows, primes, superscripts, `⌀ ∅ ∠ ⊥ ∥ ≤ ≥ ≈ ≠ √ ∞ ℄`, punctuation, currency, `• ✓`) plus Latin, Greek, Cyrillic and CJK probes. Legibility is assessed, not yet measured at 11–13 px (§6).

## 1. Recommendation

**IBM Plex Sans** (drawing and UI, optional Condensed), **IBM Plex Mono** (command line, coordinates), **Noto Sans Math** (symbols) and a lazy **Noto Sans CJK** pack — all SIL OFL 1.1, unmodified upstream files.

Plex's digits are tabular by default (ten equal advances, no `tnum`); proportionally-digit families in Table 2 need `tnum`, which `fontdue` cannot apply. Plex Sans covers 46/52 suite symbols, Noto Sans Math adds `⌀ ∅ ⊥ ∠ ∥`, and only `℄` is unsupported (shown missing, reported). Statics are 203–205 KB (Sans), 169–171 KB (Mono), `fsType = 0`, loadable in `fontdue`; all shipped in 2026. Cost: RFN **"Plex"** (rename modified builds), no optical-size axis, Plex Mono lacks Greek script, and Noto Sans Math is a per-glyph fallback only. Hinting: Plex, Inter and Source Sans carry TrueType instructions, JetBrains Mono and Noto Sans Math are ttfautohinted (name tables), Noto Sans CJK VF is unhinted; 11 px quality is still to measure.

**Table 1 — Recommendation**

|Role|Font (version)|Licence|Files; size|Fallback|
|---|---|---|---|---|
|Drawing and UI: dimensions, room names, notes, titleblock; 11–13 px chrome (400/600/700)|IBM Plex Sans 3.6 (`@ibm/plex-sans@1.3.6`, 2026-11-18)|OFL 1.1, RFN "Plex"|`IBMPlexSans-{Regular,Medium,SemiBold,Bold}.ttf`; 203–205 KB|Math → CJK → missing glyph + report|
|Command line, coordinates, mono tables|IBM Plex Mono 2.5 (`@ibm/plex-mono@2.5.0`, 2026-06-11)|OFL 1.1, RFN "Plex"|`IBMPlexMono-{Regular,Medium,SemiBold}.ttf`; 169–171 KB|Math → CJK|
|Symbols fallback|Noto Sans Math 3.000, Regular|OFL 1.1|`NotoSansMath-Regular.ttf`; 992 KB|Plex Sans for `Ø ² ³ µ № ™`; `℄` → report|
|CJK fallback, lazy optional pack|Noto Sans CJK 2.004, regional VFs|OFL 1.1|`NotoSans{sc,tc,jp,kr}-VF.ttf`; 16.9 / 11.4 / 9.1 / 9.9 MiB = 47.4 MiB (TTC 36.3 MiB)|region by language tag|

**Bundle size.** Core (Sans ×4 + Mono ×3 + Math + licences) ≈ **2.3 MiB (2.4 MB)**; optional Light, Italic, Condensed ×2 and Mono Bold add 1,018,788 B → **3.2 MiB (3.4 MB)**; lazy CJK pack 49,722,084 B ≈ **47.4 MiB (49.7 MB)** (all-region TTC 36.3 MiB; static regional OTF 15.7 MiB/weight). No emoji bundled.

```
assets/fonts/{IBM-Plex/{Sans/3.6,SansCondensed/3.1,Mono/2.5},Noto/Math,Noto/CJK/2.004}/…
assets/fonts/LICENSES/{OFL-1.1.txt,IBM-Plex-LICENSE.txt,Noto-Math-OFL.txt,Noto-CJK-LICENSE}
```

The same copyright lines, licence notice and OFL text must be reachable in **About → Licences**; record source, version, date, "unmodified" and SHA-256 in `README.md` / `MANIFEST.json`, and pin by hash, not "latest".

## 2. Candidates compared

**PDF embedding:** all measured files report `OS/2.fsType = 0`, and every licence permits embedding and subsetting; static TTFs subset most simply. Variable axes and `tnum` need parley or cosmic-text (`fontdue` renders the default instance). Metrics = UPM, cap/x-height.

**Table 2 — Candidate comparison** (missing symbols are from the 52-symbol suite)

|Candidate (version) — licence|Coverage|Weights, size, metrics|Activity 2024–26|Legibility / verdict|
|---|---|---|---|---|
|[IBM Plex Sans 3.6](https://github.com/IBM/plex/releases/tag/@ibm/plex-sans@1.3.6) + [Condensed 3.1](https://github.com/IBM/plex/releases/tag/@ibm/plex-sans-condensed@2.3.1) + [Mono 2.5](https://github.com/IBM/plex/releases/tag/@ibm/plex-mono@2.5.0) — OFL 1.1, RFN "Plex"|46/52 `⌀∅⊥∠∥℄`; Lat Gk Cyr; Mono 40/52|static 4 wt 203–205 KB (Mono 169–171); VF 540+604 KB; 1000, 698/516|2026-11|**Chosen.** Tabular digits; sturdy|
|[Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) — OFL 1.1; README asserts RFN "Inter"|47/52 `⌀⊥∠∥℄`; Lat Gk Cyr|static 402–411 KB; VF 859 KB (`opsz 14–32`, `wght 100–900`); 2048, 1490/1118|2024-11, quiet|**Runner-up:** screen clarity, opsz; needs `tnum`; 2× size|
|[Source Sans 3 3.052](https://github.com/adobe-fonts/source-sans/releases/tag/3.052R) — OFL 1.1, RFN "Source"|46/52 `⌀∅⊥∠∥℄`; Lat Gk Cyr|static 418–421 KB; VF 631 KB; 1000, 660/486|2023-04|**Runner-up:** tabular, humanist; heavy; no mono|
|[JetBrains Mono 2.304](https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304) — OFL 1.1|49/52 `⌀∠℄` (has `∅⊥∥`); Greek 11/12|static 267 KB (NL 204); VF 183 KB; 1000, 730/550; line 1.32 em|2023-01|**Mono runner-up:** crisp, tall; 1.6× size|
|[Noto Sans](https://github.com/google/fonts/tree/main/ofl/notosans) 2.015 / [Mono](https://github.com/google/fonts/tree/main/ofl/notosansmono) 2.014 (GF VF) — OFL 1.1|Sans 36/52 (no arrows, `⌀∅` maths); Mono 49/52|VF 2.0 / 1.67 MB; 1000, 714/536|2026-12|Too heavy; Latin build still needs Math|
|[Noto Sans CJK 2.004](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004) — OFL 1.1|50/52 `⌀℄`; 31,036 glyphs (SC); kana|VF `wght 100–900`; SC 16.9, TC 11.4, JP 9.1, KR 9.9 MiB; 1000, 733/543|2022-01|**Chosen** CJK; Regular only in fontdue|
|[Noto Sans Math 3.000](https://github.com/google/fonts/tree/main/ofl/notosansmath) — OFL 1.1|45/52 `Ø²³µ№™℄`; Greek; Latin 2/35|static 400, 992 KB; 1000, 714/536|2026-11|**Chosen** symbols only; maths cut looks foreign|
|[Noto Sans Symbols 2 2.008](https://github.com/google/fonts/tree/main/ofl/notosanssymbols2) — OFL 1.1|21/52: `±` arrows maths `⌀∅` Greek|static 400, 1,204 KB; 1000, 945/536|2026-11|Rejected: wrong tool despite the name|
|[Open Sans 3.003](https://github.com/googlefonts/opensans) / [Roboto 3.015](https://github.com/google/fonts/tree/main/ofl/roboto) / [Barlow 1.408](https://github.com/jpt/barlow) — OFL 1.1|41/41/36 of 52: arrows `⌀∅⊥∠∥℄✓`|VF 520/477 KB, static 101–108 KB; 2048, 1462/1096 · 2048, 1456/1082 · 1000, 700/506|2026-11 / 2026-06 / 2020-07|Familiar / Material / DIN; Barlow static-only|
|[Archivo 2.001](https://github.com/Omnibus-Type/Archivo) / [Manrope 4.505](https://github.com/googlefonts/manrope) / [Red Hat Text 1.030](https://github.com/RedHatOfficial/RedHatFont) — OFL 1.1 (Red Hat RFN)|42/43/29 of 52; `⌀`, most maths missing; Red Hat Latin only|VF 643/161/95 KB; 1000, 686/526 · 2000, 1440/1080 · 1000, 700/488|2026-09 / 2026-09 / 2026-04|Grotesque / geometric / narrow; proportional digits|
|[Public Sans 2.001](https://github.com/uswds/public-sans) / [Atkinson Hyperlegible Next 2.001](https://github.com/googlefonts/atkinson-hyperlegible-next) — OFL 1.1 (+CC0 / archived)|34/33 of 52; Latin only|VF 101/112 KB; 2000, 1446/1034 · 1000, 668/496|2026-10 / 2026-08|Latin-only / low-vision star; neither carries drawings|
|[DejaVu Sans 2.37](https://github.com/dejavu-fonts/dejavu-fonts/releases/tag/version_2_37) — Bitstream Vera + PD (not OFL)|52/52; Lat Gk Cyr; no CJK|static 739 / 689 KB; 2048 upm|2016, dormant|Full coverage; licence outside policy|

## 3. Licences and obligations

All chosen fonts are **SIL Open Font License 1.1** ([text](https://openfontlicense.org/documents/OFL.txt); [FAQ 1.1-update8, Nov 2026](https://openfontlicense.org/ofl-faq/); [RFN guidance](https://openfontlicense.org/ofl-reserved-font-names/)).

|Font|Official licence file(s)|Reserved Font Name|
|---|---|---|
|IBM Plex Sans, Condensed, Mono|[LICENSE.txt](https://github.com/IBM/plex/blob/master/LICENSE.txt)|**"Plex"** (© 2017 IBM Corp.)|
|Noto Sans Math / CJK / Symbols 2|[Math](https://github.com/google/fonts/blob/main/ofl/notosansmath/OFL.txt) · [CJK](https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE) · [Symbols 2](https://github.com/google/fonts/blob/main/ofl/notosanssymbols2/OFL.txt)|none (© 2022 Noto Project Authors / Adobe)|
|Inter / Source Sans 3|[Inter](https://github.com/rsms/inter/blob/master/LICENSE.txt) · [Source](https://github.com/adobe-fonts/source-sans/blob/release/LICENSE.md)|"Inter" (README only), "Source"|
|JetBrains Mono / Noto Sans|[JetBrains](https://github.com/JetBrains/JetBrainsMono/blob/master/OFL.txt) · [Noto](https://github.com/google/fonts/blob/main/ofl/notosans/OFL.txt)|none|

- **Bundling (OFL §2, FAQ §1.1/1.10).** Each copy carries the copyright notice and licence — files beside the binaries plus About → Licences. Fonts stay OFL, never sold alone.
- **Modification and RFN (OFL §3).** Unmodified upstream files are fine; re-instancing a VF, merging, bundling subsets or editing metrics/names makes a Modified Version — rename it and keep it OFL. PDF/SVG embedding (full or subset) is allowed with no OFL condition on the drawing (FAQ §1.12); PDF/A-2b needs embedding plus `ToUnicode`.
- **Others.** Public Sans = OFL 1.1 + CC0 GSA mods; DejaVu = Bitstream Vera + PD Arev (not OFL/Apache).

## 4. Rust text stack and PDF embedding

- **Replace the system stack.** `viewer/src/text.rs` reads `segoeui.ttf`, `seguisb.ttf`, `segoeuib.ttf`, `msyh.ttc`, `seguisym.ttf`, `seguiemj.ttf` from `C:\Windows\Fonts` — proprietary, Windows-only, metric-dependent; bundled Plex maps onto the 400/600/700 faces and gives identical advances everywhere.
- **Static first.** `fontdue` 0.9.5 has no shaping, kerning, bidi or fallback; [`FontSettings`](https://docs.rs/fontdue/latest/fontdue/struct.FontSettings.html) exposes only `collection_index`, `scale`, `load_substitutions` — no axes or features, so VFs render the default instance and `tnum`/`opsz` never apply. Plex's tabular statics sidestep this.
- **When the stack grows up** ([rendering.md](rendering.md) §3): **[parley 0.14.0](https://github.com/linebender/parley)** (2026-12-02; Fontique fallback, HarfRust shaping, Skrifa, ICU4X; `FontVariation`/`FontFeature`) or **[cosmic-text 0.19.0](https://github.com/pop-os/cosmic-text)** (2026-04-22; HarfRust, swash, hinting, `font_features`, `wght`). The Plex Sans Var pair (540 + 604 KB) then replaces six statics for similar bytes.
- **CJK lazily.** Load regional CJK VFs only when a code point outside Plex + Noto Sans Math appears (eager fallback faces cost ~0.9 s of first frame, [performance.md](../performance.md)); map `zh-Hans`→SC, `zh-Hant`/`zh-HK`→TC, `ja`→JP, `ko`→KR.
- **PDF.** Replace standard-14 Helvetica/WinAnsi with embedded subsets (Type0/CIDFontType2, Identity-H, `/W`, `ToUnicode`) for every run — mandatory for CJK and PDF/A-2b. **[krilla 0.8.2](https://github.com/LaurenzV/krilla)** (MIT/Apache-2.0; PDF/A-1/2/3/4, PDF/UA-1; CFF/TTF subsetting; `Font::new_variable`) builds on parley; **[otf-fonts-subset 0.12.0](https://crates.io/crates/otf-fonts-subset)** or `subsetter` are alternatives. Assert `fsType` in CI; Latin subsets are tens of KB, CJK scales with use. One metric source: same font id, weight and advances in viewport, SVG and PDF; no MSDF — a size-indexed atlas suits paper heights ([rendering.md](rendering.md)).

## 5. SHX → TTF substitution

DXF/DWG stores only SHX names: STYLE group 3 (primary font) and 4 (big font) ([Autodesk DXF STYLE](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-EF68AF7C-13EF-45A1-8175-ED6CE66C8FC9.htm)); AutoCAD falls back via `FONTMAP` (`acad.fmp`), then `FONTALT` (default `simplex.shx`) ([Substitute Fonts](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-928DF015-1E04-4CC2-AF1B-0037548DFBAE.htm)). Scarpa follows that order, then this table, recording each substitution.

**Table 3 — SHX substitution**

|SHX file(s)|Substitute|Why / what changes|
|---|---|---|
|`txt.shx` / `monotxt.shx`|Plex Sans / Plex Mono Regular|Single-stroke proportional / monospace|
|`simplex.shx`, `romans.shx`|Plex Sans Regular (Light 300 for thin pens)|Single-stroke Roman; `simplex` is default `FONTALT`, `romans` the most common real style|
|`romand.shx` / `romanc.shx` / `romant.shx`|Plex Sans Medium / SemiBold / Bold|Double/triple stroke → heavier; no serif bundled|
|`italic*.shx`, `script*.shx`|Plex Sans Italic (Medium/SemiBold optional)|Keep width factor/oblique; script not bundled → flagged|
|`isocp*.shx`, `isoct*.shx`, `iso.shx`, `isocpeur.shx`|Plex Sans Regular|Closest to ISO 3098; rounded ISOCPEUR lost|
|`gothic*.shx` (`gothice`, `gothicg`, `gothici`…)|Plex Sans SemiBold|Blackletter not bundled → flagged; largest change|
|`gbenor.shx` / `gbeitc.shx`|Plex Sans Regular / Italic|GB Latin companions|
|`greeks.shx` / `greekc.shx`|Plex Sans Regular / Medium|Plex Sans has Greek; Plex Mono does not|
|`syastro`, `symap`, `symath`, `symeteo`, `symusic`, `amgdt`|Noto Sans Math Regular|By code point; unresolved → missing glyph + report|
|`bigfont`, `@extfont2`, `extfont*`, `spec_*`, `special` / `chineset.shx` / `gbcbig.shx` / `whg*`|Noto Sans CJK JP / TC / SC / KR|Autodesk Asian big fonts ([list](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-CBC3F683-06F3-4B9C-8747-D01F3C262956.htm))|

`ltypeshp.shx` is linetype geometry, not text; any other `*.shx` falls back to Plex Sans Regular, marked `substituted`.

**What is lost.**

- **Stroke vs outline.** SHX is open polylines stroked in the entity's lineweight, never filled; Plex and Noto are filled outlines — darker at small sizes, and pen weight no longer sets stroke width.
- **Metrics.** `hmtx` + kerning replaces SHX width × width factor, shifting extents, MTEXT breaks and dimension gaps; map height to cap height (0.698 em), keep width factor/oblique as transforms, measure with the substitute, flag reflow.
- **Encoding.** Decode per [Autodesk](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-518E1A9D-398C-4A8A-AC32-2D85590CDBE1.htm): `%%c` → U+2205 `∅`, `%%d` → `°`, `%%p` → `±`. Plex lacks `∅ ⌀` (via Noto Sans Math); `℄`, GD&T and music/meteorology signs have no substitute — show missing, report.
- **Style and round-trip.** SHX has no bold/italic files, so inferred weight can shift emphasis; write the original SHX names, width factor and oblique back into STYLE on export.

**Open-source SHX alternatives — not a drop-in OFL/Apache set.**

- **cadrender-shx 0.2.0** ([README](https://github.com/hameddavodi/cadrender/blob/main/crates/cadrender-shx/README.md); 2026-11-16, MIT OR Apache-2.0, pure Rust, 57 KB) parses real SHX (normal, unifont, big font) and embeds Hershey-derived Roman Simplex/Duplex for `romans/simplex/txt/isocp…`, `romand/romanc/romant…`. Closest open substitute, but young, must ship its Hershey notice, and only *looks like* Autodesk's fonts — optional user SHX only, not bundled replacements.
- **Others.** ezdxf [`fonts/strokefonts/`](https://github.com/mozman/ezdxf/tree/master/fonts/strokefonts) ships `iso3098.shx` (`.lff` twin GPLv2+), `kst32b.shx` (KST32B v2), `azomix.shx` (licence "?") — mixed; [LibreCAD `.lff`](https://github.com/LibreCAD/LibreCAD/blob/master/licenses/readme.md) is mostly GPLv2+; QCAD CXF fonts (except Hershey) are public domain since 2013; neither is SHX. Hershey `.jhf` (public domain) is their ancestor, not Autodesk metrics; **osifont** is GPL+font-exception TTF → user-installed only.
- **Plan.** TTF table by default; optional user SHX loader; substitutions marked in UI and export metadata; no Autodesk or GPL stroke data in the OFL folder.

## 6. Runner-ups, why not, and open items

**Runner-ups.** Inter 4.1 + JetBrains Mono 2.304 is the best alternative (screen clarity, opsz, `∅`) but needs `tnum`, doubles static size and splits the design — switch only if 11 px tests favour Inter on parley/cosmic-text. Source Sans 3 is tabular but heavier, less technical; [Fira Sans 4.203](https://github.com/mozilla/Fira) (44/52, static 446 KB) is dormant since 2019; [Iosevka 34.10.0](https://github.com/be5invis/Iosevka/releases/tag/v34.10.0) (OFL 1.1, 2026-12-27) is built to order (28–137 MiB).

- Render Plex 400/600/700 and Mono 400 at 11/12/13 px in `fontdue` at 100–200 % DPI; check stems, `0/O`, `1/l/I` and x-height against Inter.
- Record `fsType`, cap height and SHA-256 in `MANIFEST.json`; assert pinned bytes in CI; decide whether Light, Italic, Condensed and Mono Bold join the core (+1.0 MB).
- Settle CJK packaging (47.4 MiB regional VFs vs 36.3 MiB TTC) and first-glyph latency; prototype `cadrender-shx` on real drawings; add substitution provenance to the display list.

## Sources

Chosen: [IBM Plex Sans 3.6](https://github.com/IBM/plex/releases/tag/@ibm/plex-sans@1.3.6) · [Condensed 3.1](https://github.com/IBM/plex/releases/tag/@ibm/plex-sans-condensed@2.3.1) · [Mono 2.5](https://github.com/IBM/plex/releases/tag/@ibm/plex-mono@2.5.0) · [licence](https://github.com/IBM/plex/blob/master/LICENSE.txt) · [Noto Sans Math](https://github.com/google/fonts/tree/main/ofl/notosansmath) ([OFL](https://github.com/google/fonts/blob/main/ofl/notosansmath/OFL.txt)) · [Noto Sans CJK 2.004](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004), subset VFs under `/Sans/Variable/TTF/Subset` ([licence](https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE)) · [OFL 1.1](https://openfontlicense.org/documents/OFL.txt), [FAQ](https://openfontlicense.org/ofl-faq/).

*North-star: consulted — visible substitution and missing-glyph honesty (capability boundary, bullet 5); no scope added.*
