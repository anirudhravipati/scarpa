# Font research — type for the drawing, the UI, the command line and the plot

**Scope.** Picks the bundled typefaces for Scarpa (Blood core, Rust/wgpu viewer, SVG/PDF plot, Windows first) and the rules for substituting AutoCAD SHX fonts. Today the viewer loads Windows' Segoe UI, Microsoft YaHei and Segoe UI Symbol/Emoji through `fontdue` ([`viewer/src/text.rs`](../../viewer/src/text.rs)), and the PDF writer uses unembedded standard-14 Helvetica/WinAnsi ([`docs/render.md`](../render.md)). Neither is redistributable, cross-platform or able to carry CJK.

**Method (2026-12-31).** Versions, dates and licences come from official repository and release pages. Candidates were downloaded to a scratch directory outside the repo and inspected with fontTools 4.64.0 (`cmap`, `fvar`, GSUB/GPOS, digit advances). Sizes are upstream files (KB = 1024 B). The coverage suite is 58 symbol code points (`° ± Ø × ÷ → ↑ ← ↓ ′ ″ ² ³ ⌀ ∅ Ω α σ Δ π θ λ ≤ ≥ ≈ ≠ √ − ∞ ⊥ ∠ ∥ ℄ ℓ Å µ § № … — ‘ ’ “ ” • ✓ € £ ¥ © ® ™` and spaces), Greek/Cyrillic probes and twelve CJK characters. "Verified" means measured.

---

## 1. Recommendation

**Use one superfamily for the application, plus two Noto fallbacks.** All are SIL Open Font License 1.1, all static TTFs at runtime, all unmodified upstream files.

- **Drawing and annotation, UI chrome, and monospace:** **IBM Plex Sans 3.006** (Regular 400, Medium 500, SemiBold 600, Bold 700; optional Light 300 and Italic 400) and **IBM Plex Mono 2.005** (Regular, Medium, SemiBold; optional Bold). Optional **IBM Plex Sans Condensed 3.1** (Regular, SemiBold) for dense panels, schedules and titleblocks.
- **Symbols fallback:** **Noto Sans Math Regular** (992 KB): the only tested OFL font that covers `⌀ ∅ ∠ ⊥ ∥ ≤ ≥ ≈ √` and arrows in one file.
- **CJK fallback (lazy, optional pack):** **Noto Sans CJK 2.004** regional variable TTFs (`sc`, `tc`, `jp`, `kr`), 47.3 MB, or the single all-region `NotoSansCJK-VF.ttf.ttc` (36.3 MB).

Why Plex wins over the more obvious Inter:

1. **Tabular numerals are the default** in Plex Sans 3.006 and Plex Mono 2.005 (verified: ten equal digit advances). Inter's default digits are proportional and need `tnum`; `fontdue` applies no GSUB/GPOS features. Dimension strings, coordinates, schedules and tables stay aligned regardless of text stack.
2. **One design system, four roles.** Sans, Condensed and Mono share proportions and terminals; drawings, titleblock, panels and command line read as one product, under one copyright notice and one RFN.
3. **Enough coverage, honestly measured.** Plex Sans 3.006 (1,076 glyphs) has Latin, Greek, Cyrillic, arrows, primes, `≤ ≥ ≈ √` and 51 of the 58 symbol code points; it lacks only `⌀ ∅ Å(212B) ∠ ⊥ ∥ ℄` — exactly what Noto Sans Math supplies. Plex Mono adds the same minus Greek.
4. **Right file shape.** Official static TTFs are 203–205 KB per Sans/Condensed weight and 169–171 KB per Mono weight; TrueType outlines embed and subset in PDF without variable-font handling, and they already work in `fontdue` 0.9.
5. **Maintained.** `@ibm/plex-sans@1.3.6` (font version 3.006) published 2026-11-18, `@ibm/plex-mono@2.5.0` (2.005) 2026-06-11, `@ibm/plex-sans-condensed@2.3.1` 2026-11-18; the repo was pushed 2026-12-30.

The price: Plex carries Reserved Font Name "Plex" (ship unmodified; any modified build must be renamed), has no optical-size axis (Inter's `opsz 14–32` plus Inter Display is its one real advantage), and Plex Mono has no Greek or `∅` (`Ω` in a coordinate or command-line run falls through to Noto Sans Math).

**Recommendation table**

| Role | Font / version | Licence | Files | Size | Fallback |
|---|---|---|---|---|---|
| Drawing/annotation: dimensions, room names, notes, titleblock | IBM Plex Sans 3.006 — 400/500/600/700 | OFL 1.1, RFN "Plex" | `IBMPlexSans-{Regular,Medium,SemiBold,Bold}.ttf` | 203 / 205 / 205 / 203 KB | Noto Sans Math → Noto Sans CJK → visible missing-glyph + report |
| UI chrome at 11–13 px | IBM Plex Sans 3.006 — 400/600/700 (matches viewer's three faces) | OFL 1.1 | reuses the files above | 0 KB extra | same chain |
| Dense panels, schedules, titleblock (optional) | IBM Plex Sans Condensed 3.1 — 400/600 | OFL 1.1, RFN "Plex" | `IBMPlexSansCondensed-{Regular,SemiBold}.ttf` | 203 / 205 KB | same |
| Light 300 (thin-pen colour) and Italic 400 (optional) | IBM Plex Sans 3.006 | OFL 1.1 | `IBMPlexSans-{Light,Italic}.ttf` | ≈ 203 KB each | same |
| Command line, coordinates, mono tables | IBM Plex Mono 2.005 — 400/500/600 (optional 700) | OFL 1.1, RFN "Plex" | `IBMPlexMono-{Regular,Medium,SemiBold}.ttf` | 169 / 170 / 171 KB | Noto Sans Math (Greek, math) → Noto Sans CJK |
| Symbols fallback (`⌀ ∠ ⊥ ∥ ≤ ≥ ≈ √` arrows) | Noto Sans Math Regular (static 400) | OFL 1.1, no RFN | `NotoSansMath-Regular.ttf` | 992 KB | primary Sans for `Ø ² ³ µ № ™`; `℄` unsupported → report |
| CJK fallback, lazy | Noto Sans CJK 2.004 — regional variable TTFs | OFL 1.1, no RFN | `NotoSansCJK{sc,tc,jp,kr}-VF.ttf` | 16.9 / 11.4 / 9.1 / 9.9 MB = **47.3 MB** (one `NotoSansCJK-VF.ttf.ttc`: 36.3 MB) | region by language tag; Plex covers Latin |
| Emoji | none bundled | — | — | — | optional system emoji, never required |

**Bundle size.** Core (Sans ×4 + Mono ×3 + Noto Sans Math + licences): **≈ 2.4 MB**; with optional Light, Italic, Condensed ×2 and Mono Bold, **≈ 3.3 MB**; with the four regional CJK VFs, **≈ 50 MB** installed (≈ 39 MB with one 36.3 MB TTC). No smaller honest CJK option exists: one static Noto Sans SC Regular OTF is 7.9 MB (~24 MB for three weights, one language); the SC variable font is 16.9 MB.

**Where things live.**

```
assets/fonts/
  IBM-Plex/Sans/3.006/IBMPlexSans-{Regular,Medium,SemiBold,Bold,Light,Italic}.ttf
  IBM-Plex/SansCondensed/3.1/IBMPlexSansCondensed-{Regular,SemiBold}.ttf
  IBM-Plex/Mono/2.005/IBMPlexMono-{Regular,Medium,SemiBold,Bold}.ttf
  Noto/Math/NotoSansMath-Regular.ttf
  Noto/CJK/2.004/NotoSansCJK{sc,tc,jp,kr}-VF.ttf        (optional pack, lazy-loaded)
  LICENSES/OFL-1.1.txt                                  (canonical text, once)
  IBM-Plex/LICENSE.txt                                   (copyright + RFN "Plex" + OFL)
  Noto/Math/OFL.txt   Noto/CJK/LICENSE
  README.md          (source URLs, versions, SHA-256, date, "unmodified")
  MANIFEST.json      (machine-readable list below)
```

The same copyright lines, licence notice and OFL text must also be reachable in the app's **About → Licences** panel (OFL FAQ §1: bundling requires the copyright statement, licence notice and licence text; a link alone is only tolerated in font metadata). Pin files by SHA-256, not by "latest"; update deliberately with a visual diff.

---

## 2. Candidate comparison

Coverage column lists what is **missing from the 58-symbol suite** unless noted. "Tabular" means digit advances are equal by default.

| Candidate (version, date) | Licence | Verified coverage | Build / size | Activity 2024–26 | Verdict |
|---|---|---|---|---|---|
| **IBM Plex Sans 3.006** + Condensed 3.1 + Mono 2.005 | OFL 1.1, RFN "Plex" | Sans: `⌀ ∅ Å ∠ ⊥ ∥ ℄`; Latin/Greek/Cyrillic, arrows, math, primes; tabular. Mono: same plus no Greek | Static 203–205 KB (Sans/Cond.); Mono 169–171 KB; Sans VF ≈ 525 KB (GF build) | Very active (Sans 2026-09-30; Mono 2.5 2026-06-11) | **Chosen** (drawing, UI, mono) |
| **Inter 4.1** (2024-11-16) | OFL 1.1, no RFN | `⌀ ∠ ⊥ ∥ ℄`; has `∅`, Greek/Cyrillic, arrows, math, primes; digits proportional, `tnum` feature | Static 402–411 KB; `InterVariable.ttf` 859 KB (`opsz 14–32`, `wght 100–900`); release zip 32.1 MB | Latest still 4.1; repo quiet since 2024-11 | **Runner-up**; best alternative UI family |
| **Source Sans 3.052R** (2023-04-04) | OFL 1.1, RFN "Source" | `⌀ ∅ Å ∠ ⊥ ∥ ℄`; Greek/Cyrillic, arrows, math, primes; tabular | VF 631 KB; static TTF zip 2.4 MB | Stable; repo pushed 2026-12 | Runner-up; fine, less distinctive for CAD |
| **Noto Sans / Noto Sans Mono** (Google Fonts VF) | OFL 1.1, no RFN | Sans: `→ ↑ ← ↓ ✓ ≤ ≥ ≈ √ ≠ ∞ ⌀ ∅ ∠ ⊥ ∥` (4,515 glyphs; has `℄`). Mono: `⌀ ✓ ∥` soft hyphen (has `∅`, `℄`, math, Greek) | 2.0 MB / 1.67 MB VF | Per-script repos active | Good CJK companion; too heavy and still needs math fallback |
| **Noto Sans CJK 2.004** | OFL 1.1, no RFN | `⌀ ℄`, thin space; CJK complete (SC VF 31,036 glyphs); has Greek/Cyrillic | VF TTF TTC 36.3 MB (OTF 31.2 MB); regional VF TTF SC 16.9, TC 11.4, JP 9.1, KR 9.9 MB; static SC OTF 7.9 MB/weight | Release 2022-01; repo 2025-12 | **Chosen** CJK fallback |
| **Open Sans** (Google Fonts VF) | OFL 1.1, no RFN | `→ ↑ ← ↓ ✓ ⌀ ∅ Å ∠ ⊥ ∥ ℄` (1,150 glyphs); Greek/Cyrillic, math, primes; tabular | VF 520 KB | Repo pushed 2026-11 | Competent; no advantage over Plex/Inter |
| **Roboto** (Google Fonts VF) | OFL 1.1 (earlier releases Apache 2.0), no RFN | `→ ↑ ← ↓ ✓ ⌀ ∅ Å ∠ ⊥ ∥ ℄` (1,326 glyphs); Greek/Cyrillic, math, primes; tabular | VF 477 KB | Upstream active | Ubiquitous/Material; adds nothing for CAD |
| **Barlow 1.422** (2019-07-16) | OFL 1.1, no RFN | Greek, Cyrillic, `→ ↑ ← ↓ ⌀ ∅ ℄ №` (694 glyphs; keeps math/primes); proportional default, `tnum` | Static only: 102–109 KB/weight; Semi Condensed sibling | Repo pushed 2024-08 | Great drafting/DIN flavour; coverage too thin |
| **Archivo** (Google Fonts VF) | OFL 1.1, no RFN | Greek, Cyrillic, `⌀ ✓ ∠ ⊥ ∥ ℄` (834 glyphs); arrows/math/primes; `tnum` feature | VF 643 KB (`wght 100–900`, `wdth 62–125`) | Repo pushed 2026-09 | Display grotesque; wrong tool for symbols |
| **Public Sans 2.001** | OFL 1.1 + US-gov public-domain modifications | `→ ↑ ← ↓ ′ ″ Greek ⌀ ∅ ∠ ⊥ ∥ ℄` (648 glyphs); Latin only; proportional default, `tnum` | VF 101 KB (GF subset) | Last release 2022-05; repo 2026-10 | Latin-only, rejected |
| **Atkinson Hyperlegible Next** | OFL 1.1, no RFN | `→ ↑ ← ↓ ′ ″ Greek ⌀ ∅ Ω(2126) µ ∠ ⊥ ∥ №` (392 glyphs); proportional default, `tnum` | VF 112 KB (`wght 200–800`) | Repo archived 2025-06 | Excellent accessibility; cannot carry drawings |
| **Fira Sans** (Google Fonts static) | OFL 1.1, no RFN | `′ ″ ⌀ Å ✓ ∠ ⊥ ∥ ℄` (2,708 glyphs; Greek/Cyrillic, arrows, math); proportional default, `tnum` | Static only: Regular 446 KB, SemiBold/Bold 478 KB | Archived 2020-12 | Dormant and 4× heavier |
| **Manrope** | OFL 1.1, no RFN | `′ ″ ⌀ Ω(2126) Å ✓ ∠ ⊥ ∥ ℄ ℓ` thin spaces (742 glyphs); Greek/Cyrillic, arrows, math; `tnum` | VF 161 KB (`wght 200–800`) | Repo pushed 2026-09 | Geometric UI; incomplete symbols |
| **Red Hat Text** (5.0.0, 2025-03) | OFL 1.1, RFN "Red Hat" | Greek, `→ ←`, `≤ ≥ ≈ √ ∞`, `⌀ ∅ ∠ ⊥ ∥ ℄ № ℓ` (450 glyphs); Latin only; proportional default, `tnum` | VF 95 KB (`wght 300–700`) | Repo pushed 2026-04 | Too narrow |
| **JetBrains Mono 2.304** (2023-01-14) | OFL 1.1, no RFN | `⌀ ∅ Ω(2126) Å ✓ ∠ ⊥ ℄` thin spaces (1,179 glyphs in VF; has Greek/Cyrillic, arrows, math, primes, `∥`; tabular) | Static 204–271 KB (Regular 267, NL 204); VF 183 KB | Release 2023; repo 2025-01 | Strong mono runner-up; taller and wider than Plex Mono |
| **Iosevka v34.10.0** (2026-12-27) | OFL 1.1, no RFN | Configurable; not byte-verified here | Built to order; `PkgTTC` zips 31–140 MB | Very active | Capable, but build/config overhead unjustified |
| **Noto Sans Math Regular** | OFL 1.1, no RFN | `Ø ² ³ µ № ℄ ™` soft hyphen; **covers `⌀ ∅ ∠ ⊥ ∥ ≤ ≥ ≈ √ →` and Greek** (5,130 glyphs) | Static 992 KB | Maintained with Noto | **Chosen** symbols fallback |
| **Noto Sans Symbols 2 Regular** | OFL 1.1, no RFN | `±`, arrows, math, `⌀ ∅`, Greek, `≤ ≥ ≈ √`, primes (2,976 glyphs) | Static 1.2 MB, 400 only | Maintained | Wrong tool (symbols/emoji, not math) |
| **DejaVu Sans 2.37** (2016-07-30) | Bitstream Vera + Arev (not OFL/Apache) | Nothing missing from the suite (6,253 glyphs); no CJK | Static 739 KB Regular, 689 KB Bold | Last release 2016; repo 2024-05 | Outside licence preference; dated |

---

## 3. Licences and obligations

All chosen files are **SIL Open Font License 1.1** ([text](https://openfontlicense.org/documents/OFL.txt), [FAQ 1.1-update8, Nov 2026](https://openfontlicense.org/ofl-faq/)).

| Font | Licence (official file) | Copyright / RFN |
|---|---|---|
| IBM Plex Sans, Sans Condensed, Mono | [OFL 1.1](https://github.com/IBM/plex/blob/master/LICENSE.txt) | © 2017 IBM Corp., RFN **"Plex"** |
| Noto Sans Math | [OFL 1.1](https://github.com/google/fonts/blob/main/ofl/notosansmath/OFL.txt) | © 2022 The Noto Project Authors, no RFN |
| Noto Sans CJK | [OFL 1.1](https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE) | The Noto Project Authors / Adobe (Source Han Sans), no RFN |

What this means in practice:

- **Bundling with the app** is permitted under any app licence (the fonts stay OFL). Each copy must carry the copyright notice, licence notice and OFL text — hence the files beside the binaries and the in-app licences panel. The fonts may not be sold by themselves.
- **Reserved Font Name.** "Plex" may not appear in the name of a *modified* version (OFL §3). Shipping the unmodified upstream TTFs is not a modification. Do not re-instance the variable fonts with `fontTools varLib.instancer`, merge subsets, rename families or patch metrics — if that is ever needed, the result must be renamed (e.g. "Scarpa Sans") and remain OFL. Use the upstream static files instead.
- **PDF and SVG embedding** is explicitly allowed, in full or as a subset, and does not put the document under OFL: "The restrictions regarding font modification and redistribution do not apply, as the font is not intended for use outside the document" (FAQ §1.12). PDF/A-2b then only needs the font actually embedded with `ToUnicode`.
- **Other licences checked.** All other compared families are OFL 1.1 (RFN: "Source", "Red Hat"); older Roboto files were Apache 2.0, current Google Fonts Roboto is OFL 1.1. **DejaVu is *not* OFL or Apache:** permissive Bitstream Vera plus Arev glyphs, with no explicit embedding clause in its current `LICENSE` (the "font exception" belongs to older GPL/Arev ancestry) and no release since 2016. Public Sans adds US-government public-domain modifications to OFL. GitHub reports "NOASSERTION" for Open Sans, Public Sans, Fira and DejaVu; the licence files themselves were read.

---

## 4. Rust text stack and PDF embedding

- **Replace the system stack.** `viewer/src/text.rs` reads `segoeui.ttf`, `segoeuib.ttf`, `msyh.ttc`, `seguisym.ttf` and `seguiemj.ttf` from Windows' font directory — proprietary, Windows-only, and platform-dependent in metrics and golden captures. Bundled Plex gives identical advances on Windows, Linux, macOS and CI, and its 400/600/700 faces map directly to the viewer's three weights.
- **Static first; variable later if at all.** `fontdue` 0.9 is a rasteriser and layout helper, not a shaper: no shaping, bidi, fallback or OpenType features (its README points to cosmic-text for those), so `tnum` and variable axes fail there; Plex's default tabular digits and static files sidestep that. When the viewer adopts **[parley](https://github.com/linebender/parley)** (HarfRust + Skrifa + fontique + ICU4X) or **[cosmic-text](https://github.com/pop-os/cosmic-text)** as [`rendering.md`](rendering.md) §3 recommends, shaping, bidi, language fallback, `tnum` and variable axes become available — a Plex Sans variable font can then replace four statics for UI, but there is no need to start there.
- **One metric source.** Blood's `text_width_em` stays approximate; resolved advances must come from the same files and kerning settings in viewport, SVG and PDF. The display list should carry font id, weight and per-glyph advances so plot and screen cannot disagree. Decide once whether GPOS kerning is applied (roughly 1–2 % on string widths) and use that everywhere.
- **CJK lazily.** Load the four regional VFs only when a code point outside Plex + Noto Sans Math appears; map language to region (`zh-Hans`→SC, `zh-Hant`/`zh-HK`→TC, `ja`→JP, `ko`→KR) for correct Han variants and tag runs. `rendering.md` notes eager fallback faces cost ~0.9 s of the first frame; index cmap ranges without parsing all 47 MB up front. Regional TTF VFs use TrueType outlines (`glyf`/`gvar`), safer across rasterisers and PDF subsetters than the CFF2 OTF TTC.
- **PDF.** Move from standard-14 Helvetica/WinAnsi to embedded subset fonts (Type0 / CIDFontType2, Identity-H, `/W` widths, `ToUnicode`) for every run; mandatory for CJK and PDF/A-2b, and it fixes text extraction outside WinAnsi. **[krilla](https://github.com/LaurenzV/krilla)** (PDF/A-1/2/3/4 export with CFF/TTF subsetting) or **[otf-fonts-subset](https://crates.io/crates/otf-fonts-subset)** (Fontations `skera` port of `hb-subset`; glyph map, `ToUnicode`, widths; honours `fsType`) fit the Rust PDF path; `subsetter` is a lighter alternative. Latin subsets cost tens of KB per document; CJK subsets scale with glyphs used. Check `OS/2.fsType` is installable-embedding in CI. SVG print output embeds the same subsets or outlines the same runs; text-as-text stays for DOM/eval checks.
- **MSDF/SDF** is not needed: paper-defined text heights suit a size-indexed glyph atlas (as `rendering.md` argues).

---

## 5. SHX → TTF substitution

DXF/DWG files do not embed SHX fonts: the STYLE table stores the primary font filename (group code 3) and the Asian big-font filename (group code 4) ([Autodesk DXF STYLE](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-EF68AF7C-13EF-45A1-8175-ED6CE66C8FC9.htm)). AutoCAD resolves a missing SHX through its font-mapping table, then the style's font, then `FONTALT` (default `simplex.shx`), then prompts ([About Substitute Fonts](https://help.autodesk.com/view/ACD/2026/ENU?caas=caas%2Fdocumentation%2FACDLT%2F2014%2FENU%2Ffiles%2FGUID-928DF015-1E04-4CC2-AF1B-0037548DFBAE-htm.html)). Scarpa should follow the same order: real file if supplied, else the table below, and record the substitution on the text style and display list.

| SHX file(s) | Substitute | Why / note |
|---|---|---|
| `txt.shx` | IBM Plex Sans Regular 400 | Simple single-stroke, proportional |
| `monotxt.shx` | IBM Plex Mono Regular 400 | Monospace intent preserved |
| `simplex.shx` | IBM Plex Sans Regular 400 (Light 300 for a thinner colour) | AutoCAD's default `FONTALT`; Hershey Roman Simplex lineage |
| `romans.shx` | IBM Plex Sans Regular 400 | Single-stroke Roman sans |
| `romand.shx` | IBM Plex Sans Medium 500 | Double-stroke → heavier weight |
| `romanc.shx` / `romant.shx` | Plex Sans SemiBold 600 / Bold 700 (optional: IBM Plex Serif Regular/Bold if added) | Serifed complex/triple-stroke; no serif is in the core bundle → flagged |
| `italic.shx`, `italicc.shx`, `italict.shx` | Plex Sans Italic 400 / Italic Medium 500 / Italic SemiBold 600 (or Regular + style oblique 12–15°) | Preserve style oblique/width factor separately |
| `scripts.shx` / `scriptc.shx` | Plex Sans Italic 400 / Italic Medium 500 | Script lettering not bundled → flagged |
| `isocp*.shx`, `isoct*.shx`, `iso.shx`, `isocpeur.shx` | IBM Plex Sans Regular 400 | Closest match to ISO 3098 technical lettering |
| `gbenor.shx` / `gbeitc.shx` | Plex Sans Regular 400 / Italic 400 | GB Latin companion fonts |
| `greeks.shx` / `greekc.shx` | Plex Sans Regular 400 / Medium 500 | Plex includes Greek |
| `gothice.shx`, `gothicg.shx`, `gothici.shx` (other `gothic*.shx`) | Plex Sans SemiBold 600 | Latin blackletter/display fonts; no blackletter bundled → flagged. Current AutoCAD's Asian big fonts are not `gothic*` but the list below |
| `syastro`, `symap`, `symath`, `symeteo`, `symusic`, `amgdt` (`*.shx`) | Noto Sans Math Regular 400 | Map by code point; unresolved symbols stay visible and are reported, never guessed |
| `bigfont`, `extfont`, `extfont2`, `@extfont2`, `spec_bar`, `spec_sl`, `special` (`*.shx`) | Noto Sans CJK JP | Autodesk's Japanese big fonts |
| `chineset.shx` / `gbcbig.shx` | Noto Sans CJK TC / SC | Traditional / Simplified Chinese big fonts |
| `whgdtxt`, `whgtxt`, `whtgtxt`, `whtmtxt` (`*.shx`) | Noto Sans CJK KR | Korean big fonts (list per [Autodesk Asian Big Fonts](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-CBC3F683-06F3-4B9C-8747-D01F3C262956.htm)) |
| `ltypeshp.shx` | none — not a text font | Linetype shapes, handled as geometry |
| any other `*.shx` | IBM Plex Sans Regular 400 | Same default as AutoCAD; mark `substituted` |

**What is lost.**

- **Stroke vs outline.** SHX glyphs are open polylines drawn with the entity's lineweight and never filled on plot ([truedxf notes](https://github.com/tth05/truedxf/blob/master/research/notes/04-text-fonts.md) §4.4); Plex glyphs are filled outlines. At small plot sizes or thin pens, Plex looks darker and its stroke weight no longer follows the pen.
- **Metrics and wrapping.** Advances come from `hmtx` (plus kerning) instead of SHX widths × width factor, so string extents, MTEXT line breaks, table columns, room-name fits and dimension-text gaps shift. Keep text height = cap height (SHX `above`, TTF cap height), width factor and oblique angle; where extents matter, measure with the substituted face and flag reflow.
- **Encoding and repertoire.** Legacy SHX fonts are code-page indexed; Unicode TTF maps code points directly. Some symbols (`℄`, GD&T signs, music/meteorology glyphs) have no substitute and must show a missing-glyph mark and an `Unsupported` report.
- **Style semantics.** SHX has no bold or italic; weight is inferred by the mapping, so the same drawing can change apparent emphasis. DBCS big-font lead-byte schemes disappear into Unicode.
- **Round-trip honesty.** When exporting DXF, write the *original* SHX names and width/oblique values back into STYLE (keep the source font name in the model); never replace `romans.shx` with `IBMPlexSans-Regular.ttf`, or AutoCAD users lose their intended font.

**Is there an open-source SHX-compatible alternative?** Not as a drop-in OFL/Apache set. Autodesk's SHX fonts are proprietary (ship with AutoCAD); third-party "free SHX" collections mostly lack traceable licences. Real open stroke fonts in CAD formats exist but are narrow or licence-mixed:

- **[cadrender-shx](https://docs.rs/cadrender-shx/latest/cadrender_shx/)** (0.2.0, pure Rust, no deps) parses real SHX — normal, `unifont`, `bigfont` — and embeds two Hershey-derived single-stroke built-ins (Simplex, Duplex; free to use with a shipped acknowledgement), plus an SHX→TTF fallback table. It is young and its own licence needs review.
- **[ezdxf `fonts/strokefonts/`](https://github.com/mozman/ezdxf/tree/master/fonts/strokefonts)** has genuine Unicode SHX unifonts: `iso3098.shx` (from a public-domain Wikimedia SVG; its LFF twin is GPLv2+), `kst32b.shx` (KST32B freeware, not OFL), `azomix.shx` (licence recorded as "?").
- **QCAD CXF / LibreCAD LFF** stroke fonts are public domain since 2013 *except* Hershey-derived ones and `osifont`; LibreCAD's ~47 LFFs carry mixed licences ([LibreCAD licences](https://github.com/LibreCAD/LibreCAD/blob/master/licenses/readme.md)). **[osifont](https://github.com/hikikomori82/osifont)** is a TTF (not SHX) ISO 3098-style font under GPLv3+/GPLv2+/LGPLv3+ with font exception — rejected as copyleft-adjacent.
- **Hershey `.jhf` fonts** (U.S. NBS origin) are the ancestor of `simplex`/`scripts` but not Autodesk's glyphs or metrics. **GNU Unifont** is a bitmap/outline Unicode font, not single-line SHX.

**Plan.** Ship the TTF table as default; add an optional "load SHX from this folder" path (`cadrender-shx` or a port; true polylines, big fonts) for exact Autodesk strokes; mark substituted styles visibly and in exported metadata (`font-substitution: romans.shx → IBM Plex Sans Regular`). Never bundle Autodesk SHX or mix GPL/freeware stroke fonts into the OFL font folder.

---

## 6. Runner-ups and why not

| Alternative | Why it lost |
|---|---|
| **Inter 4.1 + JetBrains Mono 2.304** | Best alternative set: no RFN, optical sizing, excellent screen clarity, active community. Loses on default proportional digits (`tnum` required; `fontdue` cannot), 2× larger static files (402–411 KB), and two unrelated licences/designs; Inter's release cadence is also slower (still 4.1 from Nov 2024). Switch if UI testing at 11 px clearly favours Inter **and** the stack is on parley/cosmic-text with `tnum` on. |
| Source Sans 3 + Source Code Pro | Strong Adobe UI family, OFL, tabular digits; less technical in character, heavier variable file (631 KB), RFN "Source". |
| Noto Sans + Noto Sans Mono | Widest glyph counts, but 2.0 MB + 1.67 MB variable files, and the Google Fonts Noto Sans build still lacks arrows and `≤ ≥ ≈ √`; no reason to pay more than Plex. |
| Barlow | Closest to a drafting/DIN voice and small static files; no Greek, no Cyrillic, no `→`, `⌀`, `∅` and static-only. Good for a future display wordmark only. |
| Atkinson Hyperlegible Next | Commendable low-vision design; 392 glyphs, no Greek, primes, arrows, math, `⌀` or `∅`; cannot serve drawings. Could be offered later as a user-selectable UI skin. |
| DejaVu Sans | Only tested font covering everything including `℄` and `⌀`; licence is not OFL/Apache and it has been dormant since 2016. Noto Sans Math + Plex cover the same gaps with cleaner terms. |
| Archivo, Manrope, Public Sans, Red Hat Text | Modern personalities, but Latin/limited symbol coverage, mostly proportional digits and heavier reliance on features; none beats Plex for a technical drawing app. |
| Fira Sans / Iosevka | Fira is dormant (2020) and 4× larger per static file. Iosevka is powerful and current but requires a build/config decision per variant and ships large packages; Plex Mono is adequate and already paired. |
| Noto Sans Symbols 2 | Verified to lack arrows, math operators, `⌀`, `∅` and Greek; Noto Sans Math is the correct fallback. |

---

## 7. Open items before lock-in

- Render Plex Sans 400/600/700 and Plex Mono 400 at 11/12/13 px with `fontdue` at Windows DPI 100–200; check hinted stems, zero and `1/l/I` distinction. Hinting quality at 11 px is measured, not assumed.
- Confirm `OS/2.fsType` and cap height for every shipped file; record SHA-256 in `MANIFEST.json`.
- Decide whether Light, Italic, Condensed and Mono Bold join the core bundle now (≈ +1.0 MB) or wait for a screen that needs them.
- Decide CJK packaging: lazy regional VFs (47.3 MB, robust) versus the 36.3 MB TTC (needs reliable TTC/face-index handling); measure first-CJK-glyph latency.
- Add a provenance field for SHX substitutions in the display list, and prototype `cadrender-shx` on real `txt/romans/isocp` drawings before promising exact SHX fidelity.

---

## Appendix — machine-readable candidate list

```json
{
  "researched": "2026-12-31",
  "ofl_url": "https://openfontlicense.org/documents/OFL.txt",
  "chosen": {
    "drawing_ui": {
      "family": "IBM Plex Sans", "version": "3.006", "package": "@ibm/plex-sans@1.3.6",
      "licence": "OFL-1.1", "rfn": "Plex",
      "licence_url": "https://github.com/IBM/plex/blob/master/LICENSE.txt",
      "source_url": "https://github.com/IBM/plex/releases/tag/%40ibm%2Fplex-sans%401.3.6",
      "size_kb": {"Regular": 203, "Medium": 205, "SemiBold": 205, "Bold": 203},
      "fallback": ["Noto Sans Math", "Noto Sans CJK"]
    },
    "ui_condensed_optional": {
      "family": "IBM Plex Sans Condensed", "version": "3.1", "package": "@ibm/plex-sans-condensed@2.3.1",
      "licence": "OFL-1.1", "rfn": "Plex",
      "source_url": "https://github.com/IBM/plex/releases/tag/%40ibm%2Fplex-sans-condensed%402.3.1",
      "size_kb": {"Regular": 203, "SemiBold": 205}
    },
    "mono": {
      "family": "IBM Plex Mono", "version": "2.005", "package": "@ibm/plex-mono@2.5.0",
      "licence": "OFL-1.1", "rfn": "Plex",
      "source_url": "https://github.com/IBM/plex/releases/tag/%40ibm%2Fplex-mono%402.5.0",
      "size_kb": {"Regular": 169, "Medium": 170, "SemiBold": 171},
      "fallback": ["Noto Sans Math", "Noto Sans CJK"]
    },
    "symbols": {
      "family": "Noto Sans Math", "version": "Google Fonts static 2026-12-31",
      "licence": "OFL-1.1", "rfn": null,
      "licence_url": "https://github.com/google/fonts/blob/main/ofl/notosansmath/OFL.txt",
      "source_url": "https://github.com/google/fonts/tree/main/ofl/notosansmath",
      "size_kb": {"Regular": 992},
      "covers_cad_symbols": ["U+2300", "U+2205", "U+2220", "U+22A5", "U+2225", "U+2264", "U+2265", "U+2248", "U+221A", "U+2192"]
    },
    "cjk": {
      "family": "Noto Sans CJK", "version": "2.004", "licence": "OFL-1.1", "rfn": null,
      "licence_url": "https://github.com/notofonts/noto-cjk/blob/main/Sans/LICENSE",
      "source_url": "https://github.com/notofonts/noto-cjk/blob/main/Sans/README.md",
      "size_mb": {"NotoSansCJKsc-VF.ttf": 16.9, "NotoSansCJKtc-VF.ttf": 11.4, "NotoSansCJKjp-VF.ttf": 9.1, "NotoSansCJKkr-VF.ttf": 9.9},
      "alternative_single_file": {"NotoSansCJK-VF.ttf.ttc": 36.3},
      "loading": "lazy", "region_by_language": {"zh-Hans": "sc", "zh-Hant": "tc", "zh-HK": "tc", "ja": "jp", "ko": "kr"}, "fallback": ["Noto Sans Math"]
    }
  },
  "runners_up": [
    {"id": "inter", "version": "4.1", "date": "2024-11-16", "licence": "OFL-1.1", "rfn": null, "source_url": "https://github.com/rsms/inter/releases/tag/v4.1", "licence_url": "https://github.com/rsms/inter/blob/master/LICENSE.txt", "static_ttf_kb": [402, 408, 410, 411], "variable_kb": 859, "glyphs": 2933, "digits_tabular_default": false, "tnum_feature": true, "missing_from_suite": ["U+2300", "U+2220", "U+22A5", "U+2225", "U+2104"], "status": "latest release 2024-11; repo quiet"},
    {"id": "jetbrains-mono", "version": "2.304", "date": "2023-01-14", "licence": "OFL-1.1", "rfn": null, "source_url": "https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304", "static_ttf_kb": {"Regular": 267, "NL-Regular": 204}, "variable_kb": 183, "glyphs": 1179, "digits_tabular_default": true, "missing_from_suite": ["U+2300", "U+2205", "U+2126", "U+212B", "U+2713", "U+2220", "U+22A5", "U+2104"]},
    {"id": "source-sans-3", "version": "3.052R", "date": "2023-04-04", "licence": "OFL-1.1", "rfn": "Source", "source_url": "https://github.com/adobe-fonts/source-sans/releases/tag/3.052R", "variable_kb": 631, "glyphs": 2478, "digits_tabular_default": true, "missing_from_suite": ["U+2300", "U+2205", "U+212B", "U+2220", "U+22A5", "U+2225", "U+2104"]},
    {"id": "noto-sans", "version": "Google Fonts variable", "licence": "OFL-1.1", "rfn": null, "variable_kb": 2001, "glyphs": 4515, "digits_tabular_default": true, "missing_from_suite": ["U+2192", "U+2191", "U+2190", "U+2193", "U+2264", "U+2265", "U+2248", "U+221A", "U+2713", "U+2300", "U+2205", "U+2220", "U+22A5", "U+2225"]},
    {"id": "noto-sans-mono", "version": "Google Fonts variable", "licence": "OFL-1.1", "rfn": null, "variable_kb": 1668, "glyphs": 3920, "digits_tabular_default": true, "missing_from_suite": ["U+2300", "U+2713", "U+2225", "U+00AD"]},
    {"id": "barlow", "version": "1.422", "date": "2019-07-16", "licence": "OFL-1.1", "rfn": null, "static_only": true, "regular_kb": 102, "glyphs": 694, "digits_tabular_default": false, "tnum_feature": true, "greek": false, "cyrillic": false, "missing_from_suite": ["U+2192", "U+2191", "U+2190", "U+2193", "U+2300", "U+2205", "U+212B", "U+2116", "U+2713", "U+2220", "U+22A5", "U+2225", "U+2104"]},
    {"id": "atkinson-hyperlegible-next", "version": "next, Google Fonts variable", "licence": "OFL-1.1", "rfn": null, "variable_kb": 112, "glyphs": 392, "digits_tabular_default": false, "tnum_feature": true, "greek": false, "missing_from_suite": ["arrows", "primes", "Greek", "U+2300", "U+2205", "U+2126", "U+00B5", "U+2116", "U+2220", "U+22A5", "U+2225", "U+2104"]},
    {"id": "dejavu-sans", "version": "2.37", "date": "2016-07-30", "licence": "Bitstream-Vera + Arev (not OFL/Apache)", "source_url": "https://github.com/dejavu-fonts/dejavu-fonts/releases/tag/version_2_37", "regular_kb": 739, "glyphs": 6253, "missing_from_suite": [], "note": "no CJK; last release 2016"},
    {"id": "noto-sans-symbols-2", "version": "Google Fonts static", "licence": "OFL-1.1", "rfn": null, "regular_kb": 1204, "glyphs": 2976, "missing_from_suite": ["arrows", "math", "U+2300", "U+2205", "Greek"]},
    {"id": "public-sans", "version": "2.001", "date": "2022-05-11", "licence": "OFL-1.1 + US-gov public-domain modifications", "variable_kb": 101, "glyphs": 648, "digits_tabular_default": false, "tnum_feature": true, "greek": false, "missing_from_suite": ["arrows", "primes", "Greek", "U+2300", "U+2205", "U+2220", "U+22A5", "U+2225", "U+2104"]},
    {"id": "fira-sans", "version": "Google Fonts static", "licence": "OFL-1.1", "rfn": null, "static_only": true, "regular_kb": 446, "glyphs": 2708, "digits_tabular_default": false, "tnum_feature": true, "missing_from_suite": ["primes", "U+2300", "U+212B", "U+2713", "U+2220", "U+22A5", "U+2225", "U+2104"], "status": "repo archived 2020"},
    {"id": "roboto", "version": "Google Fonts variable", "licence": "OFL-1.1 (earlier releases Apache-2.0)", "rfn": null, "variable_kb": 477, "glyphs": 1326, "digits_tabular_default": true, "missing_from_suite": ["arrows", "U+2300", "U+2205", "U+212B", "U+2713", "U+2220", "U+22A5", "U+2225", "U+2104"]},
    {"id": "open-sans", "version": "Google Fonts variable", "licence": "OFL-1.1", "rfn": null, "variable_kb": 520, "glyphs": 1150, "digits_tabular_default": true, "missing_from_suite": ["arrows", "U+2300", "U+2205", "U+212B", "U+2713", "U+2220", "U+22A5", "U+2225", "U+2104"]},
    {"id": "archivo", "version": "Google Fonts variable", "licence": "OFL-1.1", "rfn": null, "variable_kb": 643, "glyphs": 834, "digits_tabular_default": false, "tnum_feature": true, "greek": false, "missing_from_suite": ["U+2300", "U+2713", "U+2220", "U+22A5", "U+2225", "U+2104"]},
    {"id": "manrope", "version": "Google Fonts variable", "licence": "OFL-1.1", "rfn": null, "variable_kb": 161, "glyphs": 742, "digits_tabular_default": false, "tnum_feature": true, "missing_from_suite": ["primes", "U+2300", "U+2126", "U+212B", "U+2713", "U+2220", "U+22A5", "U+2225", "U+2104", "U+2113"]},
    {"id": "red-hat-text", "version": "5.0.0 / 2025-03-06", "licence": "OFL-1.1", "rfn": "Red Hat", "variable_kb": 95, "glyphs": 450, "digits_tabular_default": false, "tnum_feature": true, "greek": false, "missing_from_suite": ["U+2192", "U+2190", "Greek", "U+2264", "U+2265", "U+2248", "U+221A", "U+221E", "U+2300", "U+2205", "U+2220", "U+22A5", "U+2225", "U+2104", "U+2116", "U+2113"]},
    {"id": "iosevka", "version": "34.10.0", "date": "2026-12-27", "licence": "OFL-1.1", "rfn": null, "source_url": "https://github.com/be5invis/Iosevka/releases/tag/v34.10.0", "built_to_order": true, "note": "not byte-verified here; PkgTTC zips 31-140 MB"}
  ],
  "shx_map": {
    "txt.shx": "PlexSans-Regular", "monotxt.shx": "PlexMono-Regular", "simplex.shx": "PlexSans-Regular",
    "romans.shx": "PlexSans-Regular", "romand.shx": "PlexSans-Medium",
    "romanc.shx": "PlexSans-SemiBold", "romant.shx": "PlexSans-Bold",
    "italic.shx": "PlexSans-Italic", "italicc.shx": "PlexSans-Italic-Medium", "italict.shx": "PlexSans-Italic-SemiBold",
    "scripts.shx": "PlexSans-Italic", "scriptc.shx": "PlexSans-Italic-Medium",
    "isocp*.shx": "PlexSans-Regular", "isoct*.shx": "PlexSans-Regular", "iso.shx": "PlexSans-Regular", "isocpeur.shx": "PlexSans-Regular",
    "gbenor.shx": "PlexSans-Regular", "gbeitc.shx": "PlexSans-Italic",
    "greeks.shx": "PlexSans-Regular", "greekc.shx": "PlexSans-Medium",
    "gothic*.shx": "PlexSans-SemiBold",
    "syastro.shx|symap.shx|symath.shx|symeteo.shx|symusic.shx|amgdt.shx": "NotoSansMath-Regular",
    "bigfont.shx|extfont*.shx|@extfont2.shx|spec_*.shx|special.shx": "NotoSansCJKjp-VF",
    "chineset.shx": "NotoSansCJKtc-VF", "gbcbig.shx": "NotoSansCJKsc-VF",
    "whgdtxt.shx|whgtxt.shx|whtgtxt.shx|whtmtxt.shx": "NotoSansCJKkr-VF",
    "ltypeshp.shx": null, "*": "PlexSans-Regular"
  }
}
```

*Sizes in the JSON are KB/MB as reported by upstream archives and GitHub (rounded); the manifest must record exact bytes and SHA-256 after download. North-star: not consulted — every choice is forced by legibility, licence, metrics and the task's constraints.*
