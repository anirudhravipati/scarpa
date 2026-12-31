# Font research — bundled type for the drawing, UI, command line and plot

**Scope.** Picks open-source fonts for Scarpa (Blood core, Rust/wgpu viewer, SVG/PDF plot, Windows-first). Today [`viewer/src/text.rs`](../../viewer/src/text.rs) loads Windows' Segoe UI, Microsoft YaHei, Segoe UI Symbol and Emoji through `fontdue` 0.9.5 ([phase10-viewer.md](../phase10-viewer.md)); the PDF writer uses unembedded standard-14 Helvetica/WinAnsi ([render.md](../render.md)) — proprietary, Windows-only, no CJK or non-WinAnsi text.

**Method (2026-12-31).** Versions and licences were read on official repository, release and licence pages. Official archives were downloaded to a scratch directory outside the repo and measured with fontTools 4.64.0: name-table version, glyph count, `fvar`, `OS/2.fsType`, cap/x-height, digit advances, GSUB features, cmap. "Verified" means measured this way. Coverage is a 52-code-point CAD suite (`° ± Ø × ÷ → ↑ ← ↓ ′ ″ ² ³ ⌀ ∅ Ω α σ Δ π θ λ ≤ ≥ ≈ ≠ √ − ∞ ⊥ ∠ ∥ ℄ ℓ Å µ § № … — ‘ ’ “ ” • ✓ € £ ¥ © ® ™`) plus Latin-extended, Greek, Cyrillic and CJK probes. Legibility notes are assessments; no 11–13 px render test has been run (§7).

## 1. Recommendation

One superfamily plus two Noto fallbacks, all SIL OFL 1.1, shipped as unmodified upstream static TTFs: **IBM Plex Sans** (drawing, UI, optional Condensed), **IBM Plex Mono** (command line, coordinates), **Noto Sans Math** (symbols) and a lazy **Noto Sans CJK** pack.

- **Tabular numerals are the default** in Plex Sans and Plex Mono (verified: ten equal digit advances, no `tnum` needed). Inter, Archivo, Barlow, Public Sans, Manrope, Red Hat and Fira default to proportional digits and need a `tnum` feature `fontdue` cannot apply. Dimension strings, coordinates and schedules align in every renderer today.
- **One design, four roles.** Sans, Condensed and Mono share proportions and terminals; drawing, titleblock, panels and command line read as one product under one copyright notice and one RFN.
- **Coverage, measured.** Plex Sans (1,076 glyphs) has Latin, Greek, Cyrillic, arrows, primes, `≤ ≥ ≈ √` and 46/52 suite symbols, missing `⌀ ∅ ⊥ ∠ ∥ ℄`; Noto Sans Math (5,130 glyphs) supplies `⌀ ∅ ⊥ ∠ ∥` and maths. `℄` (U+2104, centreline) has no bundled glyph: show a missing-glyph mark and an `Unsupported` report.
- **Right shape, maintained.** Statics are 203–205 KB per Sans/Condensed weight and 169–171 KB per Mono weight, `fsType = 0`, TrueType outlines, loadable in `fontdue` 0.9.5 today. Plex Sans 3.6 (2026-11-18), Mono 2.5 (2026-06-11) and Condensed 3.1 (2026-11-18) are 2026 releases.
- **Price.** RFN **"Plex"** (modified builds must be renamed); no optical-size axis; Plex Mono has no Greek script and lacks `∅ ⌀ ⊥ ∠ ∥ ℄` (Greek falls through to Noto Sans Math or Plex Sans); Noto Sans Math is a per-glyph symbol fallback only — almost no Latin, missing `Ø ² ³ µ № ™`.

**Table 1 — Recommendation**

| Role | Font (verified version) | Licence | Files / size | Fallback |
|---|---|---|---|---|
| Drawing/annotation: dimensions, room names, notes, titleblock | IBM Plex Sans 3.6 (name table 3.006; `@ibm/plex-sans@1.3.6`, 2026-11-18) | OFL 1.1, RFN "Plex" | `IBMPlexSans-{Regular,Medium,SemiBold,Bold}.ttf`; 203 / 205 / 205 / 203 KB | Noto Sans Math → Noto Sans CJK → missing-glyph mark + report |
| UI chrome at 11–13 px (400/600/700 = the viewer's three faces) | IBM Plex Sans 3.6 — Regular, SemiBold, Bold | OFL 1.1 | reuses row 1; 0 extra | same |
| Dense panels, schedules (optional) | IBM Plex Sans Condensed 3.1 (3.001; `@ibm/plex-sans-condensed@2.3.1`) | OFL 1.1, RFN "Plex" | `IBMPlexSansCondensed-{Regular,SemiBold}.ttf`; 203 / 205 KB | same |
| Command line, coordinates, mono tables | IBM Plex Mono 2.5 (2.005; `@ibm/plex-mono@2.5.0`, 2026-06-11) — Regular, Medium, SemiBold | OFL 1.1, RFN "Plex" | `IBMPlexMono-{Regular,Medium,SemiBold}.ttf`; 169 / 170 / 171 KB (Bold 171) | Noto Sans Math → Noto Sans CJK |
| Symbols fallback (`⌀ ∅ ∠ ⊥ ∥ ≤ ≥ ≈ √`, arrows, primes) | Noto Sans Math 3.000, Regular only | OFL 1.1, no RFN | `NotoSansMath-Regular.ttf`; 992 KB | Plex Sans for `Ø ² ³ µ № ™`; `℄` → report |
| CJK fallback, lazy optional pack | Noto Sans CJK 2.004, regional variable TTFs | OFL 1.1, no RFN | `NotoSans{sc,tc,jp,kr}-VF.ttf`; 16.9 / 11.4 / 9.1 / 9.9 MiB = 47.4 MiB (TTC 36.3 MiB) | region by language tag; Plex for Latin |

Optional Light 300 (205 KB) and Italic 400 (210 KB) cover thin-pen colour and oblique text; emoji is not bundled (optional system emoji only).

**Bundle size.** Core (Sans ×4 + Mono ×3 + Math = 2,371,588 B + ~17 KB licences) ≈ **2.3 MiB (2.4 MB)**; optional Light, Italic, Condensed ×2 and Mono Bold add 1,018,788 B → **3.2 MiB (3.4 MB)**; the lazy CJK pack (SC+TC+JP+KR) is 49,722,084 B ≈ **47.4 MiB (49.7 MB)**, one all-region TTC 36.3 MiB, adding HK +11.4 MiB. A static regional CJK OTF is 15.7 MiB per weight, so the VF is the smaller honest choice.

```
assets/fonts/IBM-Plex/{Sans/3.6,SansCondensed/3.1,Mono/2.5}/*.ttf
assets/fonts/Noto/Math/NotoSansMath-Regular.ttf
assets/fonts/Noto/CJK/2.004/NotoSans{sc,tc,jp,kr}-VF.ttf      (optional pack, lazy-loaded)
assets/fonts/LICENSES/OFL-1.1.txt · IBM-Plex/LICENSE.txt · Noto/Math/OFL.txt · Noto/CJK/LICENSE
assets/fonts/{README.md,MANIFEST.json}   source URL, version, SHA-256, date, "unmodified"
```

The same copyright lines, licence notice and OFL text must be reachable in **About → Licences**; pin files by SHA-256, not "latest".

## 2. Candidates compared

All measured files report `OS/2.fsType = 0` (installable embedding), and every licence below permits PDF embedding and subsetting; none blocks it. Static TTFs subset most simply; variable axes and `tnum` need parley or cosmic-text, because `fontdue` 0.9.5 renders only a variable font's default instance. At large zoom all are vector outlines; legibility differs mainly at 11–13 px, judged here from design and specimen, not yet measured.

**Table 2 — Candidate comparison** (missing symbols are from the 52-symbol suite; metrics = UPM, cap height / x-height)

| Candidate (verified version) | Licence | Coverage (verified) | Build, size, metrics | Activity 2024–26 | Verdict / pitfalls |
|---|---|---|---|---|---|
| [IBM Plex Sans 3.6](https://github.com/IBM/plex/releases/tag/@ibm/plex-sans@1.3.6) + [Condensed 3.1](https://github.com/IBM/plex/releases/tag/@ibm/plex-sans-condensed@2.3.1) + [Mono 2.5](https://github.com/IBM/plex/releases/tag/@ibm/plex-mono@2.5.0) | OFL 1.1, RFN "Plex" | Sans 46/52 (miss `⌀ ∅ ⊥ ∠ ∥ ℄`); Latin/Greek/Cyrillic; Mono 40/52, no Greek script | Static 203–205 KB (Mono 169–171 KB); Var 540 + 604 KB (`wght 100–700`, `wdth 85–100`); 1000, 698/516 | Sans 2026-11-18; Mono 2026-06-11; repo 2026-12-30 | **Chosen.** Default tabular digits; sturdy, technical; RFN |
| [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) (4.001) | OFL 1.1; README asserts RFN "Inter" | 47/52 (miss `⌀ ⊥ ∠ ∥ ℄`; has `∅`); Greek/Cyrillic | 402–411 KB static; VF 859 KB (`opsz 14–32`, `wght 100–900`); 2048, 1490/1118 | v4.1 2024-11-16; repo quiet since | **Runner-up.** Best screen clarity and optical sizing; proportional digits by default (`tnum`); 2× size |
| [Source Sans 3](https://github.com/adobe-fonts/source-sans/releases/tag/3.052R) 3.052 | OFL 1.1, RFN "Source" | 46/52 (miss `⌀ ∅ ⊥ ∠ ∥ ℄`); Greek/Cyrillic | 418–421 KB static; VF 631 KB (`wght 200–900`); 1000, 660/486 | release 2023-04; repo 2026-12-15 | **Runner-up.** Tabular default; humanist; heavier; no mono sibling |
| [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304) 2.304 | OFL 1.1, no RFN | 49/52 (miss `⌀ ∠ ℄`; has `∅ ⊥ ∥`); Greek 11/12 | 267 KB (NL 204); VF 183 KB; 1000, 730/550; asc/desc 1020/−300 | v2.304 2023-01; repo 2025-01 | **Mono runner-up.** Crisp, tall; 1.32 em line box vs Plex 1.0; 1.6× size |
| [Noto Sans](https://github.com/google/fonts/tree/main/ofl/notosans) / [Noto Sans Mono](https://github.com/google/fonts/tree/main/ofl/notosansmono) (Google Fonts VF) | OFL 1.1, no RFN | Sans 36/52 (no arrows, `⌀ ∅ ≤ ≥ ≈ ≠ √ ∞ ⊥ ∠ ∥ ✓`); Mono 49/52 | 2.0 MB / 1.67 MB VF; 1000, 714/536 | GF 2.015 / 2.014; upstream 2026-12-17 | CJK companion design; too heavy; Latin build still needs Math |
| [Noto Sans CJK](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004) 2.004 | OFL 1.1, no RFN in file | SC 31,036 glyphs; 50/52 (miss `⌀ ℄`); kana; no Hangul in SC | SC 16.9, TC 11.4, JP 9.1, KR 9.9 MiB; TTC 36.3 MiB; 1000, 733/543 | release 2022-01; repo 2025-12 | **Chosen** lazy fallback; large; Regular only under fontdue |
| [Noto Sans Math](https://github.com/google/fonts/tree/main/ofl/notosansmath) 3.000 | OFL 1.1, no RFN | 45/52 (miss `Ø ² ³ µ № ™ ℄`); Greek; Latin 2/35 | 992 KB static; 1000, 714/536 | GF 3.000; upstream 2026-11-03 | **Chosen** per-glyph fallback only; maths cut looks foreign beside UI |
| [Noto Sans Symbols 2](https://github.com/google/fonts/tree/main/ofl/notosanssymbols2) 2.008 | OFL 1.1, no RFN | 21/52 (miss `±`, arrows, maths, `⌀ ∅`, Greek) | 1,204 KB static; 1000, 945/536 | GF 2.008; upstream 2026-11-03 | Rejected: wrong tool despite the name |
| [Open Sans](https://github.com/googlefonts/opensans) 3.003 VF | OFL 1.1, no RFN | 41/52 (miss arrows, `⌀ ∅ ⊥ ∠ ∥ ℄ ✓`) | 520 KB VF; 2048, 1462/1096 | upstream 2026-11-10 | Competent; no advantage over Plex or Inter |
| [Roboto](https://github.com/google/fonts/tree/main/ofl/roboto) 3.015 VF | OFL 1.1, no RFN | 41/52 (same gaps) | 477 KB VF; 2048, 1456/1082 | upstream 2026-06-17 | Tabular default; adds nothing for CAD |
| [Barlow](https://github.com/jpt/barlow) 1.408 | OFL 1.1, no RFN | 36/52 (miss arrows, `⌀ ∅ ⊥ ∠ ∥ ℄ ✓ №`); Greek 4/12, no Cyrillic | 101–108 KB static only; 1000, 700/506 | quiet since 2020-07 | Drafting/DIN flavour; too thin on coverage |
| [Archivo](https://github.com/Omnibus-Type/Archivo) 2.001 VF | OFL 1.1, no RFN | 42/52 (miss `⌀ α σ θ λ ⊥ ∠ ∥ ℄ ✓`); no Cyrillic | 643 KB VF; 1000, 686/526 | upstream 2026-09-02 | Display grotesque; proportional default |
| [Public Sans](https://github.com/uswds/public-sans) 2.001 | OFL 1.1 + CC0 GSA mods | 34/52 (miss arrows, primes, `⌀ ∅` Greek, `⊥ ∠ ∥ ℄ ✓`); Latin only | 101 KB VF; 2000, 1446/1034 | release 2022-05; repo 2026-10 | Latin-only; rejected |
| [Atkinson Hyperlegible Next](https://github.com/googlefonts/atkinson-hyperlegible-next) 2.001 | OFL 1.1, no RFN | 33/52 (miss arrows, primes, `⌀ ∅` Greek, `⊥ ∠ ∥ ℄ µ № ✓`) | 112 KB VF; 1000, 668/496 | archived 2026-08 | Outstanding low-vision clarity; cannot carry drawings |
| [Fira Sans](https://github.com/mozilla/Fira) 4.203 | OFL 1.1, no RFN | 44/52 (miss primes, `⌀ ⊥ ∠ ∥ ℄ ✓`); Greek/Cyrillic | 446 KB static; 1000, 689/527 | dormant since 2019-05 | Dormant; ~2× heavier |
| [Manrope](https://github.com/googlefonts/manrope) 4.505 | OFL 1.1, no RFN | 43/52 (miss primes, `⌀ ⊥ ∠ ∥ ℄ ℓ ✓`); Greek 11/12; Cyrillic | 161 KB VF; 2000, 1440/1080 | upstream 2026-09-14 | Geometric; incomplete symbols |
| [Red Hat Text](https://github.com/RedHatOfficial/RedHatFont) (GF 1.030) | OFL 1.1, RFN "Red Hat" (README) | 29/52 (miss arrows, Greek, `≤ ≥ √ ∞ ⌀ ∅ ⊥ ∠ ∥ ℄ ℓ № ✓`); Latin only | 95 KB VF; 1000, 700/488 | upstream 2026-04-28 | Too narrow |
| [Iosevka](https://github.com/be5invis/Iosevka/releases/tag/v34.10.0) 34.10.0 | OFL 1.1, no RFN | Configurable; not byte-verified | PkgTTC zips 28–137 MiB | 2026-12-27 | Powerful; build/config overhead unjustified |
| [DejaVu Sans](https://github.com/dejavu-fonts/dejavu-fonts/releases/tag/version_2_37) 2.37 | Bitstream Vera + PD Arev (not OFL/Apache) | 52/52; Greek/Cyrillic; no CJK | 739 KB Regular / 689 KB Bold; 2048 upm | 2016 release; last commit 2017 | Only full-coverage permissive font; licence outside policy; dormant |

## 3. Licences and obligations

All chosen fonts are **SIL Open Font License 1.1** ([official text](https://openfontlicense.org/documents/OFL.txt); [FAQ 1.1-update8, Nov 2026](https://openfontlicense.org/ofl-faq/); [RFN guidance](https://openfontlicense.org/ofl-reserved-font-names/)).

| Font | Official licence file | Copyright / Reserved Font Name |
|---|---|---|
| IBM Plex Sans, Sans Condensed, Mono | [IBM/plex `LICENSE.txt`](https://github.com/IBM/plex/blob/master/LICENSE.txt) | © 2017 IBM Corp., RFN **"Plex"** |
| Noto Sans Math | [OFL.txt](https://github.com/google/fonts/blob/main/ofl/notosansmath/OFL.txt) | © 2022 The Noto Project Authors, no RFN |
| Noto Sans CJK | [Sans/`LICENSE`](https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE) | Noto Project Authors / Adobe (Source Han Sans), no RFN in file |
| Inter | [Inter `LICENSE.txt`](https://github.com/rsms/inter/blob/master/LICENSE.txt) | © 2016 The Inter Project Authors; README asserts RFN "Inter" |
| Source Sans 3 | [Source Sans `LICENSE.md`](https://github.com/adobe-fonts/source-sans/blob/release/LICENSE.md) | © 2010–2024 Adobe, RFN "Source" |
| JetBrains Mono | [OFL.txt](https://github.com/JetBrains/JetBrainsMono/blob/master/OFL.txt) | © 2020 The JetBrains Mono Project Authors, no RFN |
| Noto Sans / Mono | [OFL.txt](https://github.com/google/fonts/blob/main/ofl/notosans/OFL.txt) | © 2022 The Noto Project Authors, no RFN |

- **Bundling.** OFL §2 requires each copy to carry the copyright notice and licence; the FAQ (§1.1, §1.10) wants notice and licence text reachable — licence files beside the binaries plus About → Licences. The fonts stay OFL whatever licence Scarpa uses and may not be sold by themselves.
- **Reserved Font Names.** OFL §3 forbids a *Modified Version* from using an RFN. Shipping unmodified upstream files is not modification. Re-instancing a variable font, merging, subsetting for the bundle or editing metrics or family names makes a Modified Version: rename it (e.g. "Scarpa Sans") and keep it OFL. PDF and SVG embedding — full or subset — is explicitly allowed and places no OFL condition on the drawing (FAQ §1.12); PDF/A-2b only needs the font embedded with `ToUnicode`.
- **Checked others.** Public Sans is OFL 1.1 plus CC0 US-government modifications of Libre Franklin; DejaVu is Bitstream Vera plus public-domain Arev (no OFL/Apache; no release since 2016); older Roboto was Apache 2.0, Google Fonts Roboto is OFL 1.1. Every measured candidate reports `fsType = 0`.

## 4. Rust text stack and PDF embedding

- **Replace the system stack.** `viewer/src/text.rs` reads `segoeui.ttf`, `seguisb.ttf`, `segoeuib.ttf`, `msyh.ttc`, `seguisym.ttf` and `seguiemj.ttf` from `C:\Windows\Fonts` — proprietary, Windows-only, metric-dependent in goldens. Bundled Plex maps onto the viewer's 400/600/700 faces, so advances and ink boxes match on Windows, Linux, macOS and CI.
- **Static first.** `fontdue` 0.9.5 is a rasteriser and naive line-layout helper with no shaping, kerning, bidi or fallback (its README points to cosmic-text). [`FontSettings`](https://docs.rs/fontdue/latest/fontdue/struct.FontSettings.html) has only `collection_index`, `scale` and `load_substitutions`: no variation coordinate or feature switch, so a variable font renders its default instance and `tnum`/`opsz` never apply. Plex's default tabular digits and static weights sidestep this; `collection_index` can still select a TTC face.
- **When the stack grows up** ([rendering.md](rendering.md) §3, §6): **[parley 0.14.0](https://github.com/linebender/parley)** (2026-12-02; Fontique fallback, HarfRust shaping, Skrifa, ICU4X; `FontVariation`/`FontFeature`, e.g. `wght`, `opsz`, `tnum`) or **[cosmic-text 0.19.0](https://github.com/pop-os/cosmic-text)** (2026-04-22; HarfRust, swash, fontdb, bidi, hinting, `font_features`, variable fonts matched on `wght`). The Plex Sans Var pair (540 + 604 KB, `wght 100–700`, `wdth 85–100`) could then replace six statics for about the same bytes; no need to start there.
- **CJK lazily.** Load regional VFs only when a code point outside Plex + Noto Sans Math appears; eager fallback faces already cost ~0.9 s of first frame ([performance.md](../performance.md)). Map `zh-Hans`→SC, `zh-Hant`/`zh-HK`→TC (or HK), `ja`→JP, `ko`→KR so Han variants are correct; tag runs; index cmap ranges instead of parsing 47 MB up front. Expect Regular only until a shaper is present.
- **PDF.** Move from standard-14 Helvetica/WinAnsi to embedded subsets (Type0 / CIDFontType2, Identity-H, `/W` widths, `ToUnicode`) for every run — mandatory for CJK, extraction outside WinAnsi and PDF/A-2b. **[krilla 0.8.2](https://github.com/LaurenzV/krilla)** (MIT/Apache-2.0; PDF 1.4–2.0, PDF/A-1/2/3/4 and PDF/UA-1; CFF and TTF subsetting; `Font::new_variable`) builds on parley/harfrust; **[otf-fonts-subset 0.12.0](https://crates.io/crates/otf-fonts-subset)** (2026-12-30, hb-subset port) or `subsetter` are alternatives. Assert `OS/2.fsType` in CI; Latin subsets cost tens of KB per sheet, CJK scales with glyphs used. SVG print embeds the same subsets or outlines the same runs.
- **One metric source.** Blood's `text_width_em` stays approximate; the display list should carry font id, weight and resolved advances from the same files and kerning rule everywhere (GPOS kerning shifts widths ~1–2%; decide once). MSDF/SDF is unnecessary: paper-defined text heights suit a size-indexed glyph atlas ([rendering.md](rendering.md)).

## 5. SHX → TTF substitution

DXF/DWG does not embed SHX fonts: the STYLE table stores the primary font filename (group 3) and big-font filename (group 4) ([Autodesk DXF STYLE](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-EF68AF7C-13EF-45A1-8175-ED6CE66C8FC9.htm)). AutoCAD resolves a missing font through its font map (`FONTMAP`, default `acad.fmp`), then the style font, then `FONTALT` (default `simplex.shx`), then prompts ([About Substitute Fonts](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-928DF015-1E04-4CC2-AF1B-0037548DFBAE.htm); [FONTMAP](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-FC45A5DC-31F5-4725-A482-C95769273C1C.htm)). Scarpa should follow the same order: exact file if supplied, then this table, recording the substitution visibly on the text style and display list.

**Table 3 — SHX substitution**

| SHX file(s) | Substitute | Why / what changes |
|---|---|---|
| `txt.shx` | Plex Sans Regular | Simple proportional single-stroke |
| `monotxt.shx` | Plex Mono Regular | Monospace intent preserved |
| `simplex.shx` | Plex Sans Regular (Light 300 optional for a thinner pen) | AutoCAD's default `FONTALT`; Hershey Roman Simplex lineage |
| `romans.shx` | Plex Sans Regular | Single-stroke Roman sans; the most common real-world style |
| `romand.shx` / `romanc.shx` / `romant.shx` | Plex Sans Medium / SemiBold / Bold | Double- to triple-stroke → heavier weight; no serif bundled |
| `italic.shx` / `italicc.shx` / `italict.shx` | Plex Sans Italic (Medium/SemiBold Italic optional) | Keep width factor and oblique separately |
| `scripts.shx` / `scriptc.shx` | Plex Sans Italic | Script lettering not bundled → flagged |
| `isocp*.shx`, `isoct*.shx`, `iso.shx`, `isocpeur.shx` | Plex Sans Regular | Closest to ISO 3098 lettering; the rounded ISOCPEUR shape is lost |
| `gothic*.shx` (`gothice`, `gothicg`, `gothici`, other `gothic*`) | Plex Sans SemiBold | Blackletter/display not bundled → flagged; largest visual change |
| `gbenor.shx` / `gbeitc.shx` | Plex Sans Regular / Italic | GB Latin companion fonts |
| `greeks.shx` / `greekc.shx` | Plex Sans Regular / Medium | Plex Sans has Greek; Plex Mono does not |
| `syastro`, `symap`, `symath`, `symeteo`, `symusic`, `amgdt` | Noto Sans Math Regular | Map by code point; unresolved symbols → missing-glyph mark + report |
| `bigfont`, `extfont`, `extfont2`, `@extfont2`, `spec_bar`, `spec_sl`, `special`; `chineset.shx`; `gbcbig.shx`; `whgdtxt`, `whgtxt`, `whtgtxt`, `whtmtxt` | Noto Sans CJK JP; TC; SC; KR | Autodesk Asian big fonts, matched to language ([list](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-CBC3F683-06F3-4B9C-8747-D01F3C262956.htm)) |
| `ltypeshp.shx` | none — not a text font | Linetype shapes, handled as geometry |
| any other `*.shx` | Plex Sans Regular | Same default as AutoCAD; mark `substituted` |

**What is lost.**

- **Stroke versus outline.** SHX glyphs are open polylines drawn with the entity's lineweight and never filled on plot; Plex and Noto glyphs are filled outlines. At small plot sizes or thin pens they look darker, and stroke weight no longer follows the pen.
- **Metrics and wrapping.** Advances come from `hmtx` plus kerning instead of SHX widths × width factor, so string extents, MTEXT breaks, table columns, room-name fits and dimension-text gaps shift. Map text height to cap height (Plex 0.698 em), keep width factor and oblique as affine transforms, measure extents with the substitute and flag reflow.
- **Encoding and repertoire.** Legacy SHX fonts are code-page indexed. Decode AutoCAD codes per [Autodesk's symbol table](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-518E1A9D-398C-4A8A-AC32-2D85590CDBE1.htm): `%%c` diameter → U+2205 `∅`, `%%d` → `°`, `%%p` → `±`. Plex has `° ±` but neither `∅` nor `⌀`, so diameter runs pass through Noto Sans Math; `℄` (U+2104), some GD&T signs and music/meteorology glyphs have no bundled substitute and must be shown missing and reported.
- **Style semantics and round-trip.** SHX has no bold or italic files, so weight is inferred and emphasis can change. On DXF export write the original SHX names, width factor and oblique back into STYLE (keep the source font name in the model); never replace `romans.shx` with a TTF filename.

**Open-source SHX-compatible alternatives?** Not as a drop-in OFL/Apache set.

- **[cadrender-shx](https://github.com/hameddavodi/cadrender/blob/main/crates/cadrender-shx/README.md) 0.2.0** (2026-11-16, MIT OR Apache-2.0, pure Rust, 57 KB crate, ~930 downloads) parses real SHX — normal, unifont, Asian big font — resolves style names, and embeds two Hershey-derived stroke fonts (Roman Simplex, Roman Duplex) as last resort for `romans/simplex/txt/isocp…` and `romand/romanc/romant…`. The closest open thing to real SHX output, but young (0.2.0), its Hershey acknowledgement must ship, and its README says the built-ins *look like* rather than match Autodesk's fonts. Good for an optional "load SHX from this folder" path (true polylines from the user's own files), not as bundled Autodesk replacements.
- **[ezdxf `fonts/strokefonts/`](https://github.com/mozman/ezdxf/tree/master/fonts/strokefonts)** ships real Unicode `.shx`: `iso3098.shx` (from a Wikimedia ISO 3098 SVG; its `.lff` twin's header says GPL v2 or later), `kst32b.shx` (KST32B v2 licence) and `azomix.shx` (licence recorded as "?"; mixes ISO3098, MPLUS, KST32B). Licence-mixed, not OFL/Apache; ezdxf's own [fonts README](https://github.com/mozman/ezdxf/blob/master/fonts/README.md) notes SHX/SHP are generally copyright-protected and treats GPL `.lff` fonts as a problem for its MIT package.
- **LibreCAD `.lff` / QCAD `.cxf`.** [LibreCAD's licence file](https://github.com/LibreCAD/LibreCAD/blob/master/licenses/readme.md) records mostly GPLv2+ (some OFL, KST32B for AZOmix) and notes QCAD's CXF fonts other than Hershey became public domain in 2013; [QCAD 3](https://github.com/qcad/qcad/blob/master/LICENSE.txt) is GPLv3. `.lff`/`.cxf` are different formats, not SHX, and GPL data in an OFL bundle is a licence mix to avoid.
- **Hershey `.jhf`** (U.S. National Bureau of Standards, public domain — [QCAD's `hershey.readme`](https://github.com/qcad/qcad/blob/master/fonts/hershey.readme), [Paul Bourke's compilation](https://paulbourke.net/dataformats/hershey/)) is the ancestor of `simplex`/`scripts` shapes, not Autodesk's glyphs or metrics. **[osifont](https://github.com/hikikomori82/osifont)** is a TTF (not SHX) ISO 3098-style face under GPLv3+/GPLv2+/LGPLv3+ with font exception, updated with CAD symbols in 2025–26 — copyleft-adjacent, so user-installed only. GNU Unifont is not SHX.
- **Plan.** Ship the TTF table as default; optionally accept user-supplied SHX files (e.g. via `cadrender-shx`) for exact strokes; mark every substituted style in the UI and exported metadata (`font-substitution: romans.shx → IBM Plex Sans Regular`); never bundle Autodesk SHX or GPL/freeware stroke fonts in the OFL font folder.

## 6. Runner-ups and why not

| Alternative | Why it lost |
|---|---|
| Inter 4.1 + JetBrains Mono 2.304 | Best alternative set: excellent screen clarity, optical sizing, `∅`, active community. Loses on default proportional digits (`tnum` required; fontdue cannot), 2× static size, two unrelated designs, Inter's quiet cadence since 2024 and its RFN. Switch if 11 px tests clearly favour Inter *and* the stack is on parley/cosmic-text. |
| Source Sans 3 (+ Source Code Pro) | Tabular default, solid humanist family, OFL, active. Less technical, ~2× heavier, RFN "Source", separate mono. |
| Noto Sans + Noto Sans Mono | Widest glyph counts but 2.0 + 1.67 MB VFs, and the Google Fonts Noto Sans build still lacks arrows, `⌀`, `∅` and maths; no reason to pay more than Plex. |
| Barlow | DIN-like drafting voice, tiny statics; no arrows, `⌀`, `∅`, mostly no Greek; static only, quiet since 2020. Future wordmark only. |
| Atkinson Hyperlegible Next | Excellent low-vision design; 392 glyphs, no arrows, primes, Greek, `⌀` or `∅`; upstream archived in 2026. Optional UI skin later. |
| DejaVu Sans | Only tested font covering all 52 symbols; licence is Bitstream Vera + public domain, not OFL/Apache; dormant since 2016. |
| Archivo, Manrope, Public Sans, Red Hat Text, Open Sans, Roboto | Thinner symbol and Greek coverage, mostly proportional digits; none beats Plex for a technical drawing app. |
| Fira Sans / Iosevka / Noto Sans Symbols 2 | Fira dormant (2019) and ~2× heavier; Iosevka current but build-to-order (28–137 MiB packages); Symbols 2 verified to miss `±`, arrows, maths, `⌀`, `∅`, Greek (21/52). |

## 7. Open items before lock-in

- Render Plex Sans 400/600/700 and Plex Mono 400 at 11/12/13 px with `fontdue` at Windows DPI 100–200 %; check hinted stems, `0/O`, `1/l/I` and apparent x-height against Inter. Hinting quality at 11 px is measured, not assumed.
- Record `OS/2.fsType`, cap height and SHA-256 for every shipped file in `MANIFEST.json`, and add a CI check that the bytes are the pinned ones.
- Decide whether Light, Italic, Condensed and Mono Bold join the core bundle now (+1.0 MB) or wait for a screen that needs them.
- Decide CJK packaging (regional VFs 47.4 MiB versus one 36.3 MiB TTC needing face-index handling) and measure first-CJK-glyph latency.
- Prototype `cadrender-shx` on real `txt/romans/isocp` drawings before promising exact SHX fidelity; add a substitution provenance field to the display list.

## Sources for the chosen files

| Item | Official source / download | Licence |
|---|---|---|
| IBM Plex Sans 3.6 | <https://github.com/IBM/plex/releases/tag/@ibm/plex-sans@1.3.6> | <https://github.com/IBM/plex/blob/master/LICENSE.txt> |
| IBM Plex Sans Condensed 3.1 | <https://github.com/IBM/plex/releases/tag/@ibm/plex-sans-condensed@2.3.1> | same |
| IBM Plex Mono 2.5 | <https://github.com/IBM/plex/releases/tag/@ibm/plex-mono@2.5.0> | same |
| Noto Sans Math | <https://github.com/google/fonts/tree/main/ofl/notosansmath> | <https://github.com/google/fonts/blob/main/ofl/notosansmath/OFL.txt> |
| Noto Sans CJK 2.004 | <https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004> (subset VFs under `/Sans/Variable/TTF/Subset`) | <https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE> |
| OFL 1.1 text, FAQ, RFN | <https://openfontlicense.org/documents/OFL.txt> | <https://openfontlicense.org/ofl-faq/> |

*North-star: consulted — visible substitution and missing-glyph honesty (capability boundary, bullet 5); no scope added.*
