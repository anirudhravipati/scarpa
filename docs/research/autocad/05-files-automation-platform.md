# 05 — AutoCAD files, interchange, automation, platform and the competitive bar

**Scope.** What AutoCAD (through the 2026/2027 releases) actually does for files, units, automation,
collaboration, customisation and performance, and what Scarpa's paper↔plan loop must match, may omit,
or can beat. Read with `docs/paper-loop/README.md` and `docs/paper-loop/v0-contract.md`: Scarpa is not
replacing AutoCAD, it reads and writes AutoCAD's world and replaces the manual drafting loop with a
deterministic kernel plus an agent translator.

**Method and honesty.** Compiled December 2026 from Autodesk help/support pages (2023–2027 editions),
the Open Design Alliance (ODA) specification, LOC format descriptions, Bricsys's published comparison,
and named third-party sources where Autodesk is silent. Every row that states a fact carries a source.
Where the brief asked for something no Autodesk page documents (the drawing-health "INSPECT" command),
that is said explicitly instead of invented. Prices are third-party observations (Dec 2026) and move.

**Item ids** (`F` files, `U` units, `A` automation, `C` collaboration, `V` variables/customisation,
`P` performance, `B` competitive bar, `L` legal, `K` checklist) are referenced by the ranked checklist in §9.
**Scarpa read** rows are judgements for our architecture, not claims about AutoCAD.

---

## 1. Files and interchange

### 1.1 DWG: versions, what changed, compatibility

| ID | Code / format name | Releases saved by default | What changed / consequence | Source |
|---|---|---|---|---|
| F1 | `MC0.0`, `AC1.2`, `AC1.4`, `AC1.50`, `AC2.10`, `AC1002`, `AC1003`, `AC1004`, `AC1006` | R1.1 → R10 | Pre-R11 codes; historical only. Do not support. | [Autodesk version codes](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawing-version-codes-for-autocad.html) |
| F2 | `AC1009` | R11/R12 (LT R1/R2) | Paired with **R12 DXF**, still offered in Save As as the universal lowest common denominator. | [Version codes](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawing-version-codes-for-autocad.html); [Format compatibility](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-drawing-file-format.html) |
| F3 | `AC1012` | R13 (LT95) | First code in ODA's Open Design Specification coverage (R13–R2018). | [ODA spec](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf) |
| F4 | `AC1014` | R14, 14.01 (LT97/98) | Still listed as a Save As target. Object model close to R13. | [Version codes](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawing-version-codes-for-autocad.html); [third-party notes](https://github.com/rodeobuild/rodeo/blob/main/docs/formats/dwg.md) |
| F5 | `AC1015` | 2000, 2000i, 2002 | **Format baseline** most DWG libraries implement. Third-party reverse-engineering notes record: bit-coded default thickness/extrusion, a handle-stream offset before each handle, layer/linetype handles moved into the entity head after colour, default-relative doubles in LINE/LWPOLYLINE. | [Version codes](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawing-version-codes-for-autocad.html); [rodeo notes](https://github.com/rodeobuild/rodeo/blob/main/docs/formats/dwg.md) |
| F6 | `AC1018` | 2004, 2005, 2006 | R2004 introduces LZ77-style **compression** (ODA spec §4.7) and a later object container; the 2004 release is where Sheet Set Manager, fields, true colour, gradient hatches and PDF/DWF publishing entered the 2D workflow. | [ODA spec](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf); [Sheet set history](https://www.autodesk.com/blogs/autocad/creating-new-sheet-set) |
| F7 | `AC1021` | 2007, 2008, 2009 | **Unicode text**: strings become UTF-16 (`TU`, `TV` = `T` before 2004, `TU` from 2007); ODA spec §4.7 documents the container/compression. R2007 has its **own container** (interleaved Reed–Solomon blocks holding a compressed header, page map and section map) that 2010 dropped again for the 2004 container. | [ODA spec](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf); [spec mirror](https://kldp.org/files/OpenDesign_Specification_for_.dwg_files.pdf); [LoriCAD reader notes](https://github.com/OpenEngineeringSoftware/LoriCAD/pull/575) |
| F8 | `AC1024` | 2010, 2011, 2012 | New format "to add enhancements to AEC objects (walls, spaces, windows, doors)"; drops the 2007 container. | [Autodesk 2010 format note](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/2010-DWG-file-format-change.html); [LoriCAD notes](https://github.com/OpenEngineeringSoftware/LoriCAD/pull/575) |
| F9 | `AC1027` | 2013, 2014, 2015, 2016, 2017 | New format "to deliver customer-requested feature improvements... for all AutoCAD-based products"; lasted five releases. | [Autodesk 2013 format note](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-2013-DWG-file-format-change.html) |
| F10 | `AC1032` | 2018 → 2027 (ten releases) | **Structurally almost identical to 2013.** ODA lists: three zero `int16` appended to the auxiliary file header; an unknown `int32` after the section size in `AcDb:Header` when maintenance version > 3; changes to `ACAD_PROXY_ENTITY`, `ATTRIB`, `ATTDEF`, `MTEXT`; `MLINESTYLE` references linetypes by handle. | [ODA spec §8](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf) |
| F11 | Default Save As list | 2018, 2013, 2010, 2007, 2004, 2000, R14, R12 DXF | The Options default format only applies to normal saves; it does **not** convert `WBLOCK`, `REFEDIT`, or `COPYCLIP`/`COPYBASE` output, which stay in the native format. | [About DWG changes](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-D029509F-A2A0-4A7E-BDD5-FE95E7235C5C.htm) |
| F12 | Forward/backward compatibility | — | New AutoCAD opens older DWGs; old AutoCAD cannot open newer DWGs. 2018–2027 share one format, so a 2027 drawing opens in 2018 without conversion. | [About DWG changes](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-D029509F-A2A0-4A7E-BDD5-FE95E7235C5C.htm); [format compatibility](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-drawing-file-format.html) |
| F13 | Format detection | — | First six bytes are the ASCII version id (`AC1032`…). Readers must reject an unknown/newer id rather than guessing. | [ODA spec §3.2.1](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf) |
| F14 | DWG path limit | — | File name **including path** is limited to 256 characters. | [About Saving Drawings](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5692ECA7-091D-446B-B946-BC8FF893E296.htm) |
| F15 | Vertical/AEC objects | — | AEC objects (walls, spaces, doors…) need object enablers; "Export to AutoCAD" flattens them to basic AutoCAD entities and the intelligence is lost. | [Autodesk 2010 format note](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/2010-DWG-file-format-change.html) |
| F16 | Proxy objects | — | Unknown/custom classes survive as `ACAD_PROXY_ENTITY` (format changed in 2018). A reader that drops them silently loses data; it must preserve, flag or refuse. | [ODA spec §8](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf) |
| F17 | Specification status | — | DWG is proprietary; Autodesk publishes no formal DWG specification (LOC: "No specification has been published by Autodesk"). ODA's Open Design Specification is the de facto public description (R13 → 2018 in current editions). | [LOC DWG](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml); [ODA spec](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf) |
| F18 | Format longevity | — | AC1032 has now been the write format for 2018–2027; choosing **2018 DWG** as our write target maximises reach without legacy-format work. | [Version codes](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawing-version-codes-for-autocad.html); [format compatibility](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-drawing-file-format.html) |
| F19 | Preservation view | — | A preservation-policy report (2019) notes Autodesk kept AC1027 for five releases and AC1032 from 2018, and that AutoCAD reads all older releases and can convert down, but is not forward compatible. | [Datable preservation report](http://datable.be/files/2019_HNI_RapportDWG-DXF_v1-0.pdf) |

### 1.2 DXF: structure, versions, limits

| ID | Aspect | Fact | Source |
|---|---|---|---|
| F20 | Two encodings | DXF is either **ASCII** or **binary**; "DXF file" usually means ASCII. | [About DXF](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-73E9E797-3BAA-4795-BBD8-4CE7A03E93CF.htm) |
| F21 | Binary sentinel | Binary DXF starts with the 22-byte sentinel `AutoCAD Binary DXF\r\n\x1a\x00`. | [cadmpeg notes](https://github.com/cadmpeg/cadmpeg/blob/main/docs/formats/dxf.md); [Datable report](http://datable.be/files/2019_HNI_RapportDWG-DXF_v1-0.pdf) |
| F22 | Binary group codes | 1-byte group codes before R14 (R12 escapes ≥255 with `0xFF` + int16), 2-byte little-endian from R13/R14 on. | [cadmpeg notes](https://github.com/cadmpeg/cadmpeg/blob/main/docs/formats/dxf.md); [truedxf notes](https://github.com/tth05/truedxf/blob/master/research/notes/01-file-format.md) |
| F23 | Sections | `HEADER`, `CLASSES`, `TABLES`, `BLOCKS`, `ENTITIES`, `OBJECTS`. R12 DXF has five sections (no `OBJECTS`/`CLASSES`). | [General DXF structure](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-D939EA11-0CEC-4636-91A8-756640A031D3.htm); [R12 DXF reference](https://damassets.autodesk.net/content/dam/autodesk/www/developer-network/platform-technologies/autocad-dxf-archive/acad_r12_dxf.pdf) |
| F24 | HEADER | Database version (`$ACADVER`) plus system-variable values; `$INSUNITS` (code 70), `$INSBASE`, limits and drawing defaults live here. | [General DXF structure](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-D939EA11-0CEC-4636-91A8-756640A031D3.htm); [HEADER group codes](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-A85E8E67-27CD-4C59-BE61-4DC9FADBE74A.htm) |
| F25 | CLASSES | Application-defined classes whose instances appear in BLOCKS/ENTITIES/OBJECTS. | [General DXF structure](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-D939EA11-0CEC-4636-91A8-756640A031D3.htm) |
| F26 | TABLES | Symbol tables: `APPID`, `BLOCK_RECORD`, `DIMSTYLE`, `LAYER`, `LTYPE`, `STYLE`, `UCS`, `VIEW`, `VPORT` (and more in modern DXF). | [General DXF structure](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-D939EA11-0CEC-4636-91A8-756640A031D3.htm) |
| F27 | Entities vs objects | Entities have a graphical representation (LINE, ARC, TEXT…); objects (dictionaries, xrecords) do not. Group codes 1000–1071 carry extended data (XDATA). | [Object and entity codes](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DXF/files/GUID-A35B8C2A-1885-4A8E-8533-E61D8A423D62.htm) |
| F28 | `$ACADVER` mapping | DXF carries the same version codes as DWG (`AC1009` R12 … `AC1032` 2018), with the same release mapping. | [LOC DXF](https://www.loc.gov/preservation/digital/formats/fdd/fdd000446.shtml); [cadmpeg notes](https://github.com/cadmpeg/cadmpeg/blob/main/docs/formats/dxf.md) |
| F29 | Autodesk's stated equivalence | Autodesk is "committed to supporting both DWG and DXF storage formats as logically equivalent in content"; DWG is proprietary binary for I/O performance, DXF is "a published format intended to both minimize application parsing requirements and maximize compatibility". | [LOC DWG quoting Autodesk](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml) |
| F30 | The practical gap | DXF is "a slightly looser guarantee about the fringes of the drawing" and is much larger on disk; DWG is compact and carries everything AutoCAD can author including vertical-product objects. | [dwgvieweronline](https://dwgvieweronline.com/dwg-vs-dxf); [LOC DWG](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml) |
| F31 | Published spec | The DXF Reference is published by Autodesk (R12 archive and current help). This is why DXF is the open interchange path. | [DXF Reference R12](https://damassets.autodesk.net/content/dam/autodesk/www/developer-network/platform-technologies/autocad-dxf-archive/acad_r12_dxf.pdf); [DXF help](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-73E9E797-3BAA-4795-BBD8-4CE7A03E93CF.htm) |
| F32 | `DXFIN` / `DXFOUT` | DXF is written/read via Save As (DXF options) or `DXFOUT`/`DXFIN`; `DXFOUT`'s Entities option writes only the ENTITIES section. | [R12 DXF reference](https://damassets.autodesk.net/content/dam/autodesk/www/developer-network/platform-technologies/autocad-dxf-archive/acad_r12_dxf.pdf) |
| F33 | R12 DXF as lingua franca | R12 DXF is the format every CAM/laser/plot package reads; it predates LWPOLYLINE, HATCH, MTEXT and the OBJECTS section, so a modern plan flattened to R12 loses entity richness. | [R12 DXF reference](https://damassets.autodesk.net/content/dam/autodesk/www/developer-network/platform-technologies/autocad-dxf-archive/acad_r12_dxf.pdf) |
| F34 | Binary DXF reach | Binary DXF can be read by AutoCAD Release 10 and later; ODA/eyeball tools vary. ASCII remains the safe choice for third parties. | [Datable report](http://datable.be/files/2019_HNI_RapportDWG-DXF_v1-0.pdf) |
| F35 | Fidelity risk | LEFT AS FACT: DXF round-trips can degrade dynamic-block parameters, constraints, custom objects, proxy graphics and some annotation features; Autodesk itself recommends DWG for archival exchange. Treat "DXF in → DXF out" as a lossy channel and record what was dropped. | [LOC DWG](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml); [dwgvieweronline](https://dwgvieweronline.com/dwg-vs-dxf) |
| F36 | Other interchange formats in Autodesk's list | Slide (SLD) and Slide Library (SLB) sit alongside DXF/binary DXF as "interchange" formats. | [About DXF](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-73E9E797-3BAA-4795-BBD8-4CE7A03E93CF.htm) |

### 1.3 Everything else AutoCAD opens, underlays or writes

| ID | Format / feature | What AutoCAD does | Source |
|---|---|---|---|
| F37 | **DWT** (drawing template) | New drawing seed (`QNEW`), carries layers/styles/scale list/layouts; `.dwt` files appear in Drawing Recovery after a crash. `acad.dwt` imperial, `acadiso.dwt` metric; template scales are imported into new drawings, profile scales are not. | [Start tab](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-53EC6386-50E6-4983-A2BE-33BFB46F495B.htm); [system failure](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-DDDADE14-9558-4EDB-A8C9-C235291CCBB4.htm); [scaling views](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-A576A246-5D21-45C8-8C12-F1FA2F9E373D.htm) |
| F38 | **DWS** (drawing standards) | A drawing saved with `.dws` extension; defines standard properties for layers, text styles, linetypes, dimension styles and multileader styles. `CHECKSTANDARDS` reports violations with suggested fixes; standards notification can flag violations live. | [About CAD Standards](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D64F8076-4978-44B7-B056-D921C77FEA88.htm); [CHECKSTANDARDS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F47E5F56-88BE-4FC2-A0D6-D35E8DFAC7A6.htm) |
| F39 | DWS limits | Only those named objects are checkable; one DWS cannot define different standards per discipline in one check. | [CHECKSTANDARDS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F47E5F56-88BE-4FC2-A0D6-D35E8DFAC7A6.htm); [CAD standards blog](https://www.autodesk.com/blogs/autocad/cad-standards-tuesday-tips-with-frank) |
| F40 | **DGN** import | `DGNIMPORT` imports V7 and V8 DGN into DWG; text/E xref handling options and unit selection from DGN unit settings; "specialized data as best fit". | [Importing DGN](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-3F4F7D09-E6A7-444F-B9C3-CA6A6E466DB1.htm) |
| F41 | **DGN** underlay | `DGNATTACH` / XATTACH references a DGN visually with object snap and clipping; underlays **cannot be bound**. | [Working with DGN](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Importing-DGN-Microstation-files-s.html); [Underlays](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-09D63C05-6647-4086-B7E3-86A019E4F93D.htm) |
| F42 | **DWF / DWFx** | Secure, highly compressed Autodesk formats to publish one drawing or many sheets for review; DWFx is based on Microsoft XPS. | [About DWF and DWFx](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DFC086F4-E98C-4FF7-A55E-67FC35007DE5.htm) |
| F43 | DWFx vs DWF vs PDF | DWFx opens in the Microsoft XPS Viewer; PDF is cross-platform but "limited to lines, cubic Bézier curves, fills, TrueType text, colors, and layers" and lacks CAD-specific data; DWF was designed for digital review. | [About DWF and DWFx](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DFC086F4-E98C-4FF7-A55E-67FC35007DE5.htm) |
| F44 | DWF underlay | `DWFATTACH`: DWF/DWFx can be underlaid, snapped and clipped, not bound. | [Underlays](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-09D63C05-6647-4086-B7E3-86A019E4F93D.htm) |
| F45 | **PDF underlay** | `PDFATTACH`: PDF is underlaid as a reference supporting object snap and clipping; cannot be bound. Snap-to-PDF is approximate (vector or raster). | [Underlays](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-09D63C05-6647-4086-B7E3-86A019E4F93D.htm) |
| F46 | **PDFIMPORT** | Imports geometry, fills, raster images and TrueType text from a PDF into the drawing; can preserve scale, layers, lineweights, colours. | [About Importing PDF](https://help.autodesk.com/view/ACD/2025/ENU?guid=GUID-1202CC8A-364F-4E93-8E86-6F476CD83C72) |
| F47 | PDF import accuracy | Autodesk warns the accuracy of the resulting geometry depends on the PDF's quality/creator; it is an approximation, not a lossless model. | [How to convert a PDF to DWG](https://help.autodesk.com/view/ARCHDESK/2024/ENU?caas=caas%2Fsfdcarticles%2Fsfdcarticles%2FHow-to-convert-a-PDF-to-a-DWG-in-AutoCAD.html) |
| F48 | PDF text limitation | PDF carries TrueType text and layers at best; SHX/vector-outline text and CAD semantics are not in the format (the DWF/PDF comparison above). | [About DWF and DWFx](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DFC086F4-E98C-4FF7-A55E-67FC35007DE5.htm) |
| F49 | Raster image underlay | Raster images attach like underlays with object snap and clipping; IMAGEATTACH is the command family. | [Underlays](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-09D63C05-6647-4086-B7E3-86A019E4F93D.htm) |
| F50 | Import list (wide) | AutoCAD imports 3D Studio, ACIS, Inventor, CATIA V4/V5 and more; the list is mostly 3D/solid translators, not 2D-plan interchange. | [Import formats](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/What-file-formats-can-AutoCAD-import.html) |
| F51 | Export list | `EXPORT` writes 3D DWF/DWFx, ACIS SAT, bitmap BMP, block DWG (WBLOCK), DXX attribute extract, EPS, IGES and more; most 3D formats are unavailable in LT. | [EXPORT (Command)](https://help.autodesk.com/view/ACD/2026/ENU?contextId=EXPORT) |
| F52 | **SVG: not native** | "AutoCAD does not have the capability to convert DWG files to SVG"; no built-in SVG import/export. A third-party free LISP tool (`SVGimport`) is the community workaround. | [Autodesk support: DWG to SVG](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Convert-DWG-files-to-SVG-format.html); [SVGimport blog](https://forums.autodesk.com/t5/community-blog-aec-english/svgimport-gets-your-svg-files-into-autocad-or-from-autocad/ba-p/14096133) |
| F53 | SVG consequence for Scarpa | Scarpa's deterministic SVG plot is already outside AutoCAD's native output set; SVG is our paper-out channel, DXF/DWG/PDF the exchange channels. | [DWG to SVG](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Convert-DWG-files-to-SVG-format.html); [v0-contract](../../paper-loop/v0-contract.md) |
| F54 | Markup inputs | Markup Import accepts **PDF, PNG or JPG** (digital copy, photo or scan), overlays it in Trace, and machine-identifies markups as mtext, mleaders and revision clouds; Markup Assist inserts them as geometry. Not in LT or Mac. | [Markup Import/Assist](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-WhatsNew/files/GUID-64CFD65E-ABD0-49A8-9218-D4E2D22BC070.htm); [Working with Markup Import](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Platform/files/GUID-3F94ED5A-EAB3-46F9-89F1-6605248EEA56.htm) |
| F55 | Plot/print outputs | `PLOT`, `PUBLISH` and sheet-set publishing emit PDF/DWF/DWFx/plotter output; PDF is the de facto review artefact. | [About DWF and DWFx](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DFC086F4-E98C-4FF7-A55E-67FC35007DE5.htm); [eTransmit](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-DD451786-5D5A-42A5-92D5-943CE9D66016.htm) |
| F56 | **DGN/DWF/PDF underlays cannot be bound** | Unlike DWG xrefs, non-DWG underlays stay external forever; an archive package must ship them. | [Underlays](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-09D63C05-6647-4086-B7E3-86A019E4F93D.htm) |

### 1.4 File lifecycle: open, save, backup, recover, clean, compare, transmit, sheets, xrefs

| ID | Command / variable / file | Behaviour | Source |
|---|---|---|---|
| F57 | `OPEN` | Opens DWG/DWT/DWS/DXF; prompts read-only when locked; a **recovery notification** appears for files marked damaged. | [Restore, Repair, Recover](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-C62ED04D-3638-4EFE-ADA1-5677F7DE7835.htm); [Damaged drawing files](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-353D7074-378B-401E-A983-B2E6C1930264.htm) |
| F58 | Start tab | Default startup surface: new/open, templates, recent drawings, sheet sets, online/learning. | [About the Start tab](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-53EC6386-50E6-4983-A2BE-33BFB46F495B.htm) |
| F59 | File tabs (`FILETAB`) | Tabs across the top for every open drawing; `+` starts a new drawing from the QNEW template (or last template); drag files onto the bar; Ctrl+Tab cycles. | [FILETAB](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1A2A6927-5916-4207-A3FB-379A94A27527.htm) |
| F60 | `QNEW` | New drawing from the default template without a dialog; the `+` on the file-tab bar uses it. | [FILETAB](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1A2A6927-5916-4207-A3FB-379A94A27527.htm); [Start tab](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-53EC6386-50E6-4983-A2BE-33BFB46F495B.htm) |
| F61 | `QSAVE` | If named: saves with no prompt; if unnamed: shows Save Drawing As. All Save icons use QSAVE. | [QSAVE](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-99900C99-230D-4709-B8DD-A44435328A13.htm) |
| F62 | `SAVEAS` | Saves under a new name/location and **makes it current**; previous drawing closes without saving. | [SAVEAS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1FF801F9-7FEE-4494-854D-4704A7784232.htm) |
| F63 | `SAVE` | Full AutoCAD: saves a **copy**, current drawing unchanged. LT: `SAVE` = `QSAVE`. | [SAVE](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-155255B4-ADFA-4C21-958F-601DE09260EB.htm) |
| F64 | Default format | Options ▸ Open and Save sets the default save format (2018 native by default). | [About Saving Drawings](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5692ECA7-091D-446B-B946-BC8FF893E296.htm) |
| F65 | `.bak` backup | With `ISAVEBAK=1` (default), each manual save writes the previous version as `<name>.bak` next to the DWG. Restore = rename/copy to `.dwg`. | [Backup and autosave](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Understanding-AutoCAD-backup-and-autosave-files.html); [Backup help](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F930FDF6-0AAB-439E-8D14-6AC90BC4596F.htm) |
| F66 | `.sv$` autosave | Automatic save at `SAVETIME` interval, default **10 minutes**; location `SAVEFILEPATH`; name exposed read-only in `SAVEFILE`; disabled while the Block Editor is open. | [Open and Save tab](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B0644A61-DE0C-485D-A251-AEC7CE261E07.htm); [About Saving Drawings](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5692ECA7-091D-446B-B946-BC8FF893E296.htm) |
| F67 | `.ac$` temp files | Temporary files that accompany an open drawing; after a crash they are among the artefacts found by users. | [Backup and autosave](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Understanding-AutoCAD-backup-and-autosave-files.html) |
| F68 | `ISAVEPERCENT` | Incremental-save budget: a percentage of waste allowed before a full save. Autodesk's tuning guidance sets it to 0 (and `ISAVEBAK=0`) to speed saving of huge files, trading safety for time. | [Slow performance / large file](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Slow-drawing-performance-due-to-large-file-size-in-AutoCAD.html) |
| F69 | Unexpected closure | Drawing Recovery Manager opens on next start, lists every drawing open at failure (DWG, DWT and other drawing files) with its backup/autosave children; the current work can be saved as `<Drawing>_recover.dwg`. | [System failure](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-DDDADE14-9558-4EDB-A8C9-C235291CCBB4.htm); [Recovery Manager](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3F8671B7-B5E7-4092-96C7-C7C330E6C06C.htm) |
| F70 | `DRAWINGRECOVERY` | Command to reopen the Drawing Recovery Manager (in LT it is typed at the prompt). | [Recovery Manager](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3F8671B7-B5E7-4092-96C7-C7C330E6C06C.htm) |
| F71 | `RECOVER` | Audits and repairs a **damaged** file as it opens; cannot run AUDIT on a file that will not open. | [Restore, Repair, Recover](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-C62ED04D-3638-4EFE-ADA1-5677F7DE7835.htm) |
| F72 | `AUDIT` | Evaluates drawing integrity and optionally fixes errors; erroneous objects go to the Previous selection set; `AUDITCTL=1` writes an `.adt` report; if it cannot fix, use RECOVER. | [AUDIT](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-62DDB935-61B1-49DA-8238-3EF1CC45259B.htm); [To Repair](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-7AFE414B-BCC6-470C-B0E9-8228A252EE7C.htm) |
| F73 | `RECOVERALL` | Audits and repairs the drawing plus its attached xrefs (taught alongside AUDIT/RECOVER). | [Autodesk drawing maintenance PDF](https://files.upskill-dev.autodesk.com/public/autocad-design-drafting-cert-prep/ACADCP24/PDF/ACADCP24_SBS_M1-05-01_Perform%20drawing%20maintenance.pdf) |
| F74 | `acad.err` | Diagnostic file written on errors, for problem reports. | [About Repairing Damaged Drawing Files](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-353D7074-378B-401E-A983-B2E6C1930264.htm) |
| F75 | **INSPECT** (brief item) | No drawing-health `INSPECT` command is documented in current core help; what exists is the **Visual LISP Inspect window** (browse/modify LISP objects, entities, selection sets), `DIMINSPECT` (inspection dimensions), and the integrity tools AUDIT/RECOVER/RECOVERALL above. Treat "INSPECT" as a VLISP/QA term, not a recovery command. | [VLISP Inspect](http://docs.autodesk.com/ACD/2011/ENU/filesALG/WS73099cc142f4875516d84be10ebc87a53f-78b2.htm); [DIMINSPECT](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-MAC-Core/files/GUID-CC40F9D5-D70D-41D0-8AEC-3775045A502E.htm) |
| F76 | `PURGE` | Removes unused named objects (blocks, layers, dimension styles, linetypes, text styles, materials, scales…) and zero-length geometry, empty text, orphaned data. `-PURGE` + `R` removes unreferenced **RegApps** (command line only). | [Purge/Audit/Recover](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Optimizing-the-AutoCAD-drawing-file-Purge-Audit-Recover.html); [Drawing Cleanup Utility](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Autodesk-Drawing-Cleanup-Utility-for-AutoCAD.html) |
| F77 | `OVERKILL` | Deletes overlapping/duplicate objects and combines collinear/coincident geometry; the standard "tidy before issue" tool. | [Purge and Overkill](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-5150F6AD-3FEC-4BA0-8905-5154ABBB6E9A.htm) |
| F78 | Drawing Cleanup Utility | Standalone Autodesk utility that automates purge + cleanup: blocks, dimstyles, layers, linetypes, text styles, RegApps, scales, materials, nested/unnamed items, zero-length geometry, empty text, orphaned data, unreferenced xrefs. | [Drawing Cleanup Utility](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Autodesk-Drawing-Cleanup-Utility-for-AutoCAD.html) |
| F79 | `DWGCOMPARE` | Toolbar comparing the current drawing with a specified comparison drawing; colours unchanged/added/removed entities. For two revisions of the same file use Activity Insights instead. | [Compare drawings](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-744D8A49-D582-4C06-80B1-6B0313E92CA2.htm) |
| F80 | Compare via Activity Insights | Version history and "What's Changed" overlays compare a drawing with its own earlier saves; works for Docs, local and third-party cloud files. | [Activity Insights](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-57A1B411-9F00-4318-9CA1-A6490571597D.htm); [AutoCAD features](http://www.autodesk.com/products/autocad/features.takeover) |
| F81 | `eTransmit` | Packages the drawing with CTB/STB plot styles, PC3 plotter configs, xrefs (DWG, DWF, DGN, images), fonts; ZIP or folder; can add non-referenced files and **resave all drawings to a chosen format**. | [Package Drawings](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-DD451786-5D5A-42A5-92D5-943CE9D66016.htm) |
| F82 | eTransmit from sheet sets | Transmit a whole sheet set, subset or single sheet; relative xref paths recommended. | [Transmit a sheet set](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-21C65B7B-6E50-46D6-B218-54FF88C17944.htm); [Sheet sets PDF](https://damassets.autodesk.net/content/dam/autodesk/www/cad-manager-center/articles/Mastering-AutoCAD-Sheet-Sets_Final_EN.pdf) |
| F83 | **Sheet sets** (`.dst`) | A sheet is a layout from a drawing; a sheet set is a named collection of sheets across drawings with subsets/categories; managed, transmitted, published and archived as a unit. | [About Sheet Sets](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-34D889BC-19AD-4CD1-ADB1-F359D9B515FB.htm) |
| F84 | DST is XML | "The sheet set file is an XML-based file with a DST extension... pointers to your drawing files." | [Creating a sheet set](https://www.autodesk.com/blogs/autocad/creating-new-sheet-set) |
| F85 | Sheet views/categories | Sheet Views tab organises named views into categories, so views can be placed on sheets via fields. | [About Sheet Sets](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-34D889BC-19AD-4CD1-ADB1-F359D9B515FB.htm) |
| F86 | **Xrefs** attach/detach | A DWG attached as xref links to the referenced model space; edits appear on open/reload; does not significantly grow the host file. | [Attaching xrefs](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A987D2FF-45BD-474E-99C1-E6316A42F667.htm) |
| F87 | Xref binding | DWG xrefs can be bound/inserted; DWF/DWFx/DGN/PDF underlays cannot. | [Underlays](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-09D63C05-6647-4086-B7E3-86A019E4F93D.htm) |
| F88 | Xref demand loading | `XLOADCTL` 0 off, 1 on (keeps refs open/locked), 2 on (opens copies, default 2); works with `INDEXCTL` and `XLOADPATH`; referenced drawings must be saved with layer/spatial indexes. | [XLOADCTL](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C89AD1A8-458B-4F51-B651-7C9A754EBF05.htm); [Xref performance](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5A45465D-287F-460A-91B5-2CB8593FC7F1.htm) |
| F89 | `WBLOCK` | Writes selected objects/blocks to a new DWG; output stays in native format regardless of default save format. | [About DWG changes](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-D029509F-A2A0-4A7E-BDD5-FE95E7235C5C.htm) |
| F90 | `REFEDIT` | In-place xref editing; edited xrefs must be re-saved to an older format if needed. | [About DWG changes](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-D029509F-A2A0-4A7E-BDD5-FE95E7235C5C.htm) |
| F91 | File size vs open time | Autodesk's own troubleshooting lists corrupt DWG, outdated GPU driver, unnecessary objects, Civil 3D object enabler, add-ins/plugins as causes of slow opens. | [Long open times](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawings-take-a-long-time-to-open-in-autocad.html) |
| F92 | Crash-safety expectations | Users expect: last manual save + `.bak` + autosave within 10 minutes + recovery manager listing every open drawing. | [System failure](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-DDDADE14-9558-4EDB-A8C9-C235291CCBB4.htm) |

### 1.5 Scarpa read — files

| ID | Decision | Rationale |
|---|---|---|
| FR1 | **DWG 2018 (AC1032) is the write target**; read AC1015–AC1032 (2013–2018 first, then 2000–2010) and refuse newer cleanly. | AC1032 has been the format for ten releases (F10, F18); 2013 covers most legacy offices. |
| FR2 | **DXF is the guaranteed open path**: write AC1032 ASCII DXF with LINE/LWPOLYLINE/ARC/CIRCLE/TEXT/MTEXT/INSERT/DIMENSION/HATCH/LAYER/LTYPE/STYLE, and offer an R12 DXF "flattened" export. | F29–F33: published spec; R12 is the universal reader but loses HATCH/MTEXT/LWPOLYLINE. |
| FR3 | The **Blood `scarpa.plan/1` JSON is the authority**; DWG/DXF are projections. Every import records which source entities were mapped, approximated or preserved-as-unknown. | F30, F35, F16: every external format is lossy at the fringes. |
| FR4 | **Never drop proxy/custom objects silently** — classify as `not claimed`, keep raw record for round-trip, and say so in the register line. | F16, F35. |
| FR5 | **Atomic saves + journal**: write temp, fsync, rename; keep previous generation; autosave as a separate file like `.sv$`, never overwrite the last good plan. | F65–F69; v0 determinism. |
| FR6 | **Save granularity**: user-facing `save` (copy), `save-as` (switch file), `qsave` (fast, keeps file) mirroring F61–F63 semantics only where useful; the plan journal makes undo/recovery independent of file writes. | F61–F63. |
| FR7 | **Compare is a first-class command**, not a toolbar: entity-level diff with added/removed/changed/proposed, deterministic and hashable (beat `DWGCOMPARE`, F79). | F79–F80. |
| FR8 | **Sheet set = simple XML index** of our own, import/export `.dst` read-only at first; publish package = eTransmit-equivalent (plan + all xrefs/images/fonts + PDF/SVG + manifest) as a zip. | F81–F85. |
| FR9 | **Xrefs**: model references (DWG/DXF/image/PDF) with relative paths, explicit load/unload/reload, never silently bind. | F86–F88, F56. |
| FR10 | **PDF is input and output**: PDF underlay for tracing is out (we sense raster/vector ourselves); PDF/plot at scale is out; PDFIMPORT-grade vector extraction belongs in `scarpa-sense`, with residual per entity. | F45–F47; README loop. |
| FR11 | SVG stays ours (F52); no AutoCAD user will send us SVG, but every architect can receive one. | F52–F53. |

---

## 2. Units, coordinates, scale and georeferencing

| ID | Topic | Fact | Source |
|---|---|---|---|
| U1 | Units are unitless | Coordinates and distances are "always measured in units, which do not represent any specific type of units such as millimeters or inches"; the user decides what one unit means. | [About Coordinate Entry](https://help.autodesk.com/view/ACD/2026/ENU?caas=caas%2Fdocumentation%2FACDLT%2F2014%2FENU%2Ffiles%2FGUID-0A0135DB-3216-482B-81DD-74E6DB8CA3E3-htm.html) |
| U2 | `UNITS` format only | `UNITS` controls display/entry format (linear, angular, precision), not geometry. | [About Coordinate Entry](https://help.autodesk.com/view/ACD/2026/ENU?caas=caas%2Fdocumentation%2FACDLT%2F2014%2FENU%2Ffiles%2FGUID-0A0135DB-3216-482B-81DD-74E6DB8CA3E3-htm.html) |
| U3 | `LUNITS` | 1 Scientific, 2 Decimal, 3 Engineering, 4 Architectural, 5 Fractional (default 2). | [LUNITS](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D7C80D1F-B1C0-44A9-898E-B3100FF391CB.htm) |
| U4 | Angular format | `AUNITS` (decimal degrees, DMS, grads, radians, surveyor's), `AUPREC`, `ANGDIR`, `ANGBASE` control angle entry/display. | [About Coordinate Entry](https://help.autodesk.com/view/ACD/2026/ENU?caas=caas%2Fdocumentation%2FACDLT%2F2014%2FENU%2Ffiles%2FGUID-0A0135DB-3216-482B-81DD-74E6DB8CA3E3-htm.html) |
| U5 | `INSUNITS` values | 0 Unspecified, 1 Inches, 2 Feet, 3 Miles, 4 Millimeters, 5 Centimeters, 6 Meters, 7 Kilometers, 8 Microinches, 9 Mils, 10 Yards, 11 Angstroms, 12 Nanometers, 13 Microns, 14 Decimeters, 15 Dekameters, 16 Hectometers, 17 Gigameters… plus survey units. | [INSUNITS](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A58A87BB-482B-4042-A00A-EEF55A2B4FD8.htm) |
| U6 | `INSUNITS` purpose | Automatic scaling of blocks/images/xrefs on insertion; **initial value 1 (imperial) or 4 (metric)**; ignored for annotative blocks. | [INSUNITS](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A58A87BB-482B-4042-A00A-EEF55A2B4FD8.htm) |
| U7 | `INSUNITS=0` | The dangerous default: "Unspecified (no units)" means hosts cannot scale inserted content; unitless drawings are a known source of silent 25.4/1000 errors. | [INSUNITS](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A58A87BB-482B-4042-A00A-EEF55A2B4FD8.htm) |
| U8 | `MEASUREMENT` | 0 imperial, 1 metric; selects the default hatch/linetype files and the default scale list; set by the template (`acad.dwt` vs `acadiso.dwt`). | [Scale list not retained](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Cannot-change-default-scale-list-in-AutoCAD.html) |
| U9 | `INSUNITS` in DXF | Written in HEADER as group code 70 (`$INSUNITS`). | [HEADER group codes](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-A85E8E67-27CD-4C59-BE61-4DC9FADBE74A.htm) |
| U10 | Scale list is per drawing | Since AutoCAD 2008 the scale list is stored **in each drawing**, not in the profile/registry; custom scales do not travel to other drawings. | [Custom scales](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Custom-scales-not-available-in-other-drawings.html) |
| U11 | Default Scale List dialog | The dialog edits imperial/metric lists "for editing purposes only"; the saved default comes from `MEASUREMENT` and the template. | [Scale list not retained](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Cannot-change-default-scale-list-in-AutoCAD.html) |
| U12 | `SCALELISTEDIT` / `-SCALELISTEDIT` | Add/Delete/Reset scales; a scale in use by the current viewport or an annotative object cannot be deleted. | [-SCALELISTEDIT](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-MAC-Core/files/GUID-BF3A0E9D-E009-45C1-A778-C6148C5CAEC8.htm) |
| U13 | Reset bug | Resetting the scale list in a metre drawing temporarily repopulates wrong definitions (1:100 as 100 drawing units) until reopen — a documented Autodesk defect. | [Resetting scales](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Resetting-the-scales-list-leads-to-wrong-scale-definitions-that-are-corrected-after-reopening-the-DWG.html) |
| U14 | Template scales | New drawings take scales from the template; user-profile scales are not imported. | [Scaling views](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-A576A246-5D21-45C8-8C12-F1FA2F9E373D.htm) |
| U15 | Annotation scale | Annotative objects carry paper height + a set of scales; a viewport shows the representation matching its scale; mismatch = invisible annotation. | [Annotative objects](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6D4A620B-30AB-4593-B168-F9FF084017C6.htm); [Annotative FAQ](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-2BD75FA2-4FB2-4FFC-973A-DB972F3870E3.htm) |
| U16 | Viewport scale sync | Viewport scale vs annotation scale can diverge; "Viewport Scale Sync" equalises them. | [Annotative FAQ](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-2BD75FA2-4FB2-4FFC-973A-DB972F3870E3.htm) |
| U17 | Viewport scaling methods | Viewport scale via Properties, triangular grip, status bar, or `ZOOM` `XP`; stretching the viewport border does not change scale. | [Scaling views](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-A576A246-5D21-45C8-8C12-F1FA2F9E373D.htm) |
| U18 | `LTSCALE` | Global linetype scale factor; dash lengths in linetype definitions are drawing units multiplied by it. | [LTSCALE](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-88787AE5-957B-483C-9EEF-51564114181F.htm); [LTSCALE/PSLTSCALE](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/LTSCALE-and-PSLTSCALE-system-variables.html) |
| U19 | `DIMSCALE` | Overall scale factor for dimension sizes/distances/offsets; `0` computes it from model/paper scale in a viewport. | [DIMSCALE](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-AEA309F0-B831-4432-8085-FB6CD49CDC78.htm) |
| U20 | UCS | A movable Cartesian system defining the XY work plane, ortho/polar directions, grid, hatch, text and dimension orientation. | [About UCS](https://help.autodesk.com/view/ACD/2026/ENU?guid=GUID-E658D5E7-EE5C-4A06-BF34-F71CDB363A71) |
| U21 | `UCS` command | Sets origin/orientation; a UCS can be stored per viewport when `UCSVP=1`; named UCSs persist in the drawing. | [UCS command](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0BE49DA1-B323-4758-B49B-4C497D194C7A.htm) |
| U22 | WCS | All DXF entity coordinates are stored in WCS (extrusion + OCS for some 2D entities); the UCS is only the construction frame. | [HEADER group codes](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-A85E8E67-27CD-4C59-BE61-4DC9FADBE74A.htm); [About UCS](https://help.autodesk.com/view/ACD/2026/ENU?guid=GUID-E658D5E7-EE5C-4A06-BF34-F71CDB363A71) |
| U23 | `COORDS` | Status-bar coordinate readout: 0 absolute on pick, 1 absolute live, 2 relative polar while a command is active, 3 geographic lat/long live. | [COORDS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-91D3C93C-9C89-4397-B855-92AFD5228422.htm) |
| U24 | Coordinate entry modes | Absolute, relative (`@`), polar (`@d<a`), direct distance entry; formats scientific/decimal/engineering/architectural/fractional and DMS/grads/radians/surveyor. | [About Coordinate Entry](https://help.autodesk.com/view/ACD/2026/ENU?caas=caas%2Fdocumentation%2FACDLT%2F2014%2FENU%2Ffiles%2FGUID-0A0135DB-3216-482B-81DD-74E6DB8CA3E3-htm.html) |
| U25 | Geographic marker | `GEOGRAPHICLOCATION` places a marker at a model-space point with known lat/long, elevation and north direction; all other points derive geographic coordinates from it. | [Setting Geographic Location](https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-47B2082F-204E-499A-99AD-96DC2BA3738F.htm) |
| U26 | GIS coordinate system | Assigning a location also assigns a GIS coordinate system (e.g. WGS 84); it can be changed later from the Geolocation tab. | [Change GIS CS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-9CEED44E-E8D3-43FE-B4CF-D838379C7D78.htm); [Geographic Location](https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-47B2082F-204E-499A-99AD-96DC2BA3738F.htm) |
| U27 | Georeferencing scope | Geolocation is a single-marker affine tie (translation + north rotation); map imagery (`GEOMAP`) is online and licensed — not usable offline. | [Geographic Location](https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-47B2082F-204E-499A-99AD-96DC2BA3738F.htm) |
| U28 | Unit errors are real | The metre-scale reset bug (U13) and `INSUNITS=0` (U7) show scale assumptions are a recurring defect class in the incumbent. | [Resetting scales](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Resetting-the-scales-list-leads-to-wrong-scale-definitions-that-are-corrected-after-reopening-the-DWG.html) |

### 2.1 Scarpa read — units and coordinates

| ID | Decision | Rationale |
|---|---|---|
| UR1 | **No silent scale, ever.** Our `paper.calibration` is `known` only from a declared dimension, grid, sheet size or user calibration; otherwise `unclaimed`. This beats AutoCAD where `INSUNITS=0` silently permits 1 unit = anything. | README non-negotiables; U1, U7. |
| UR2 | **Dual coordinate record**: paper millimetres (the world frame for sensing) and model millimetres/metres at a declared scale, with an explicit scale object (`n:m`, unit, provenance). v0 is 1:1 paper-space; model-space-at-scale is the next step. | U10–U17; v0-contract. |
| UR3 | **Import unit heuristics must be explicit**: read `$INSUNITS`, `$MEASUREMENT`, extents, text heights and typed dimension values; when they disagree, propose a calibration (`PROPOSED`) rather than applying it. | U5–U9, U19. |
| UR4 | **Preserve UCS/named views on import** as metadata; operate only in WCS/paper coordinates in the kernel so no command silently depends on a UCS. | U20–U22. |
| UR5 | **Georeferencing is P2**: store a marker + CRS name if present in DXF/DWG; do not attempt map imagery or projection maths in v0. | U25–U27. |
| UR6 | **Angles**: store signed millidegrees CCW; honour `ANGDIR`/`ANGBASE` only at the display/import boundary. | U4; v0-contract. |

---

## 3. Automation and APIs

### 3.1 What exists, what it runs on

| ID | Surface | Fact | Source |
|---|---|---|---|
| A1 | **Command line** | Every command has a command-line form with prompts; everything in AutoCAD is at least nominally scriptable. | [About Customization](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-CDF5C4CB-BE69-4ECE-B9EC-49BA422B878E.htm); [Scripts vs action macros](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-B07858CD-9B39-42CD-ADF1-D67B61F8B9A5.htm) |
| A2 | **Dialog suppression** | `FILEDIA=0` hides file dialogs (tilde `~` forces one); `CMDDIA`, `ATTDIA` suppress command/attribute dialogs. Autodesk's fix for "dialogs don't open" is to reset them to 1. | [FILEDIA](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-99736BD7-E60E-4F4A-83F7-436B6F9C67A1.htm); [Dialogs do not open](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/File-selection-dialog-boxes-do-not-appear-in-AutoCAD.html) |
| A3 | **Scripts (`.scr`)** | ASCII file of commands and options run with `SCRIPT`; can load AutoLISP, ObjectARX, VBA or .NET files. A script is a flat sequence (no branching, no error handling); deprecated/changed commands silently break old scripts. | [Recording action macros](https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Customization/files/GUID-FEAD3614-CD33-4B60-BC00-4CBC98D8CBCB.htm); [Action macro files](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-B07858CD-9B39-42CD-ADF1-D67B61F8B9A5.htm) |
| A4 | **Action Recorder** | Records commands and input entered in the UI into an action macro; shows a red circle while recording; can pause for input, insert base points and messages; manages macros via Action Macro Manager. | [Recording action macros](https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Customization/files/GUID-FEAD3614-CD33-4B60-BC00-4CBC98D8CBCB.htm); [About Action Macros](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-6F3A7AB7-C85B-4331-BBC4-D9A75E5D1C99.htm) |
| A5 | Action macro file format | Stored as XML with extension `.actmx` from AutoCAD 2025; `.actm` files from 2024 and earlier must be migrated; macros fail if custom commands or VBA macros they reference are not loaded. | [Action macro files](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-B07858CD-9B39-42CD-ADF1-D67B61F8B9A5.htm); [About Action Macros](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-6F3A7AB7-C85B-4331-BBC4-D9A75E5D1C99.htm) |
| A6 | **AutoLISP** | LISP-dialect interpreter built into AutoCAD; code can be typed at the prompt or loaded from files; based on LISP (1950s), originally aimed at AI. | [AutoLISP and Visual LISP](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-AutoLISP/files/GUID-49AAEA0E-C422-48C4-87F0-52FCA491BF2C.htm) |
| A7 | AutoLISP file types | `.lsp` ASCII source; `.fas` compiled single-file fast-load; `.vlx` compiled bundle of one or more LSP and/or DCL files. | [LT AutoLISP applications](https://help.autodesk.com/view/ACDLT/2026/ENU?guid=GUID-16DC15FC-5329-492E-B66A-401D49CF971F); [FAS and VLX](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/FAS-and-VLX-files.html) |
| A8 | Compiling | LSP → FAS/VLX "to protect and optimize": compile is Windows-AutoCAD only (not LT); VLX loads on Windows only; `LISPSYS=1` builds Unicode VLX not loadable in 2020-and-earlier; `MAKELISPAPP` compiles VLX. | [Compiling AutoLISP](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-AutoLISP/files/GUID-D39EA37A-4248-4F05-A822-0F41EA4ECF68.htm); [MAKELISPAPP](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1A8B50AA-1DEA-4853-AAA8-09AF0827A0ED.htm) |
| A9 | **Visual LISP / VLIDE** | IDE historically shipped as VLIDE; the 2027 docs route editing/debugging through VS Code with the **AutoLISP Extension** (syntax check, attach to AutoCAD, debug), launched with the `VLISP` command on Windows full AutoCAD. | [VS Code getting started](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-AutoLISP/files/GUID-7BE00235-5D40-4789-9E34-D57685E83875.htm) |
| A10 | VLISP Inspect | Browse and modify LISP objects, drawing entities and selection sets — the only documented "Inspect" in the core product. | [VLISP Inspect](http://docs.autodesk.com/ACD/2011/ENU/filesALG/WS73099cc142f4875516d84be10ebc87a53f-78b2.htm) |
| A11 | AutoLISP in **LT** | AutoCAD LT 2024 (Windows) added AutoLISP **and DCL**; limitations: most `vl*`/`vla*`/`vlax*`/`vlr*` work but third-party automation libraries do not; `vlax-create-object`, `vlax-get-object`, `vlax-get-or-create-object`, `vlax-import-type-library`, `vla-GetInterfaceObject` not supported; no FAS/VLX compilation; VLX Windows-only. | [LT AutoLISP differences](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-AutoLISP/files/GUID-037BF4D4-755E-4A5C-8136-80E85CCEDF3E.htm); [LT support note](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Are-VBA-SCR-and-LISP-working-in-AutoCAD-LT.html) |
| A12 | Auto-loading LISP | `acad.lsp` and `acaddoc.lsp` (LT: `acadlt.lsp`, `acadltdoc.lsp`) load automatically; `.mnl` next to the current CUIx; demand-loading via `autoload` is recommended to cut startup/shutdown cost. | [Auto-loading LISP](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-FDB4038D-1620-4A56-8824-D37729D42520.htm); [Optimize performance](https://help.autodesk.com/view/ACD/2025/ENU?guid=GUID-8621E3CA-F8ED-4002-9B8A-339DE9C010F5) |
| A13 | **DCL** | Dialog Control Language describes dialogs; DCL files compile together with LSP into VLX; supported in LT from 2024. | [LT AutoLISP applications](https://help.autodesk.com/view/ACDLT/2026/ENU?guid=GUID-16DC15FC-5329-492E-B66A-401D49CF971F); [LT AutoLISP differences](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-AutoLISP/files/GUID-037BF4D4-755E-4A5C-8136-80E85CCEDF3E.htm) |
| A14 | **ActiveX Automation** | COM object model of AutoCAD, usable from many languages; when driven from AutoLISP (Windows only) often faster than classic AutoLISP for object manipulation. | [ActiveX with AutoLISP](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-AutoLISP/files/GUID-BA470FE7-6488-4BC9-8FC8-ED93C32D86AA.htm) |
| A15 | **VBA** | `.dvb` projects loaded into AutoCAD; VBA talks through ActiveX. The runtime/IDE is **no longer installed by default** — download from autodesk.com/vba-download; not all VBA projects survive migration; Autodesk suggests moving to .NET. | [Developing with VBA](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-2CD40631-D67B-4DF0-A2C4-606E9B613252.htm); [VBA/ActiveX compatibility](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-927E71C2-E515-438E-9D7A-246D97BEF93F.htm); [Transition from VBA](https://help.autodesk.com/cloudhelp/2026/ENU/OARX-DevGuide-Managed/files/GUID-5E161BE8-6F26-4A82-98B3-F062E865827C.htm) |
| A16 | **.NET API** | Managed API exposing AutoCAD objects to any .NET language; opened AutoCAD to more environments; integrates with Windows apps. Windows full AutoCAD only. | [.NET API overview](https://help.autodesk.com/cloudhelp/2026/ENU/OARX-DevGuide-Managed/files/GUID-390A47DB-77AF-433A-994C-2AFBBE9996AE.htm); [Supported interfaces](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-E6429154-36DF-4D84-8ABC-9FCA15B66158.htm) |
| A17 | **ObjectARX** | Compiled C++ (the APS page also lists C#/VB .NET interfaces) running **in the same address space** as AutoCAD, with direct access to database structures, graphics system and native command definition; the basis of vertical products. Windows and Mac full AutoCAD. | [About ObjectARX](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-3FF72BD0-9863-4739-8A45-B14AF1B67B06.htm); [APS ObjectARX](https://aps.autodesk.com/developer/overview/objectarx-autocad-sdk) |
| A18 | **JavaScript API** | Listed as supported on Windows full AutoCAD only. Little public documentation compared with LISP/.NET; niche. | [Supported interfaces](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-E6429154-36DF-4D84-8ABC-9FCA15B66158.htm) |
| A19 | **APS / platform APIs** | Autodesk Platform Services markets AutoCAD as "a platform for developing specialized design and drafting applications", with ObjectARX, .NET, Visual LISP and ActiveX, and an add-on ecosystem on the Autodesk App Store via the Developer Network. | [APS AutoCAD API](http://aps.autodesk.com/developer/overview/autocad) |
| A20 | Release coupling | "Third-party applications might need to be repurchased and in-house custom .NET and ObjectARX applications might need to be recompiled when upgrading"; API change volume varies per release. | [Application compatibility](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-D54B0935-1638-4F97-8B37-1EC3635A1E71.htm) |

### 3.2 Interface availability matrix (from Autodesk's own table)

| Interface | Win AutoCAD | Win AutoCAD LT | Mac AutoCAD | Mac LT | AutoCAD Web |
|---|---|---|---|---|---|
| AutoLISP | ✓ | ✓ (2024+) | ✓ | — | ✓ |
| ObjectARX | ✓ | — | ✓ | — | — |
| Visual LISP | ✓ | limited | — | — | — |
| Managed .NET | ✓ | — | — | — | — |
| ActiveX Automation | ✓ | AutoLISP-only, limited | — | — | — |
| VBA | ✓ | — | — | — | — |
| JavaScript | ✓ | — | — | — | — |

Source: [About Supported Programming Interfaces](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-E6429154-36DF-4D84-8ABC-9FCA15B66158.htm) (also [OARX edition](https://help.autodesk.com/view/OARX/2026/ENU?guid=GUID-E6429154-36DF-4D84-8ABC-9FCA15B66158)).

### 3.3 Trust, security and distribution

| ID | Mechanism | Fact | Source |
|---|---|---|---|
| A21 | `SECURELOAD` | 0 loads executables from anywhere (not recommended); 1 loads only from `TRUSTEDPATHS`, warns elsewhere; 2 allows only trusted locations, no warning; stored in Registry, initial 1, may be locked by CAD administrator. | [SECURELOAD](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-541566C6-2738-49DD-87C3-C1490E924A02.htm) |
| A22 | `TRUSTEDPATHS` | Semicolon-separated quoted folders; read-only recommended. Covers ARX, DBX, CRX, HDI, LSP, FAS, VLX, MNL, SCR, .NET assemblies, VBA (DVB), `acad.rx`, JavaScript, DLLs. | [TRUSTEDPATHS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-2FB4611D-F141-48D5-9B6E-460EB59351AF.htm) |
| A23 | Threat model | Autodesk explicitly frames these controls as protecting against viruses/malicious code in drawings and add-ons; trusted locations should be controlled, auditable, read-only, lockable. | [Security and viruses](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-9C7E997D-28F8-4605-8583-09606610F26D.htm) |
| A24 | Digital signatures | Optional but recommended for custom program files; they tell the user who published the file and whether it changed since signing. | [Signing custom programs](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-0A93626D-8389-45FC-969B-B86A2F37D691.htm); [Digital signatures](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-EDBB6671-94A9-4B0C-A6F2-BC3EFBBBCBC2.htm) |
| A25 | Autoloader `.bundle` | Package folder with `PackageContents.xml` declaring products/releases/OS and load triggers (startup or on command); replaces ad-hoc installers; can target several releases and OSes. | [Installing plug-ins](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-5E50A846-C80B-4FFD-8DD3-C20B22098008.htm); [PackageContents.xml](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-BC76355D-682B-46ED-B9B7-66C95EEF2BD0.htm) |
| A26 | Trusted install location | Plug-ins under `%PROGRAMFILES%\Autodesk\ApplicationPlugins` are trusted and not signature-checked; other `ApplicationPlugins` folders must be trusted and "should be digitally signed". | [Installing plug-ins](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-5E50A846-C80B-4FFD-8DD3-C20B22098008.htm) |
| A27 | ProgramData hardening | Autodesk stopped loading plugins from `%ProgramData%\Autodesk\ApplicationPlugins` at startup and stopped installing new ones there, after internal pen-testing showed privilege-escalation paths. | [Autodesk blog](https://blog.autodesk.io/enhancing-security-by-removing-programdata-support-for-autocad-plugins) |
| A28 | App Store | Autodesk App Store distributes third-party and Autodesk plug-ins/companion apps; publishers are members of the Autodesk Developer Network. Publishers must use the autoloader and provide activation or a working trial. | [App Store FAQ](https://apps.autodesk.com/Publisher/Public/FAQ); [Publisher guidelines](https://www.autodesk.com/developer-network/app-store/autocad) |
| A29 | App Store is not a safety guarantee | Autodesk states publishers are responsible for their own privacy/security policies; users must judge add-ons. | [Is it safe to use add-ons](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-safe-is-it-to-use-addins-from-Autodesk-app-store.html) |
| A30 | Trust history | Trusted paths + autoloader arrived in AutoCAD 2016; the trust model has been tightened repeatedly since, meaning old LISP/ARX workflows often fail on locked-down machines. | [Autodesk blog 2016](https://blog.autodesk.io/autocad-2016-trusted-paths-and-autoloader) |

### 3.4 The automation moat — why it matters for adoption

| ID | Moat layer | Why it locks users in | Source |
|---|---|---|---|
| A31 | **File gravity** | DWG is the format clients, consultants and authorities exchange; alternate editors must read/write it flawlessly or they are second-class. | [LOC DWG](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml); [Bricsys comparison](https://help.bricsys.com/en-us/document/bricscad/getting-started-with-bricscad/bricscad-and-autocad-feature-comparison) |
| A32 | **Command vocabulary** | Two generations of drafters, scripts, macros and tutorials are written in AutoCAD command names and prompt sequences; muscle memory and `.scr`/`.actmx` libraries transfer only to command-compatible products. | [Action macro files](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-B07858CD-9B39-42CD-ADF1-D67B61F8B9A5.htm); [Customization handout](https://static.au-uw2-prd.autodesk.com/Class_Handout_AS500221_ClassHandout-AS500221-Ambrosius-AU2021.pdf) |
| A33 | **AutoLISP corpus** | Hundreds of thousands of office routines (layer tools, plot macros, title-block fillers) run unmodified because AutoCAD embeds the interpreter; LT gained LISP in 2024, widening the lock-in downward. | [AutoLISP overview](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-AutoLISP/files/GUID-49AAEA0E-C422-48C4-87F0-52FCA491BF2C.htm); [LT 2024 LISP](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Are-VBA-SCR-and-LISP-working-in-AutoCAD-LT.html) |
| A34 | **Compiled IP** | FAS/VLX protect office tools and commercial add-ons; VLX packages DCL+LSP; VLX is Windows-only. | [FAS and VLX](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/FAS-and-VLX-files.html) |
| A35 | **Vertical toolsets** | AutoCAD Architecture, Mechanical, Civil 3D, Plant 3D are ObjectARX-based and share the format; AEC objects need enablers, which pulls whole project teams onto AutoCAD. | [APS ObjectARX](https://aps.autodesk.com/developer/overview/objectarx-autocad-sdk); [2010 format note](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/2010-DWG-file-format-change.html) |
| A36 | **.NET/COM shops** | Firms with in-house .NET or ActiveX tools cannot move to LT (no .NET/VBA) or to Mac/Web; that locks seats to full Windows AutoCAD. | [Supported interfaces](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-E6429154-36DF-4D84-8ABC-9FCA15B66158.htm) |
| A37 | **CAD-manager config estate** | CUIx, partial CUIx, PGP aliases, templates, tool palettes, layer standards (DWS), plot styles and trusted paths are enterprise assets that only AutoCAD reads. | [About Customization](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-CDF5C4CB-BE69-4ECE-B9EC-49BA422B878E.htm); [CAD standards](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D64F8076-4978-44B7-B056-D921C77FEA88.htm) |
| A38 | **App Store/ADN** | Marketplace + developer programme + training/books/certification make AutoCAD the default platform on which new tools appear first. | [APS AutoCAD API](http://aps.autodesk.com/developer/overview/autocad); [App Store FAQ](https://apps.autodesk.com/Publisher/Public/FAQ) |
| A39 | **Web/mobile parity enough** | Web now has command line and AutoLISP, so casual users and reviewers stay in the Autodesk account ecosystem instead of demanding a desktop clone. | [Work with AutoCAD Anywhere](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-B4A46563-E5CA-4A34-918C-78ADEA2FEEB4.htm); [Supported interfaces](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-E6429154-36DF-4D84-8ABC-9FCA15B66158.htm) |

### 3.5 Scarpa read — automation

| ID | Decision | Rationale |
|---|---|---|
| AR1 | **Command parity where it costs nothing**: implement the classic command names for the operations we support (`LINE`, `PLINE`, `ARC`, `CIRCLE`, `TEXT`, `MTEXT`, `LAYER`, `-LAYER`, `MOVE`, `COPY`, `ROTATE`, `SCALE`, `TRIM`, `EXTEND`, `OFFSET`, `FILLET`, `CHAMFER`, `DIM`, `DIMLINEAR`, `HATCH`, `BLOCK`, `INSERT`, `EXPLODE`, `SAVE`, `QSAVE`, `SAVEAS`, `OPEN`, `PLOT`, `AUDIT`, `PURGE`, `ZOOM`, `PAN`, `REGEN`, `UNDO`, `REDO`) as aliases into our typed command journal. | A32, A33, A37. Badges of competence; scripts and muscle memory carry over. |
| AR2 | **Scripts are first-class import/export**: read `.scr` (best-effort, typed refusals for dialogs/unsupported prompts) and emit deterministic `.scr` from the journal. | A3, A4. |
| AR3 | **Do not execute untrusted code from drawings.** No AutoLISP, no VBA, no arbitrary code loading in v0; no "trusted paths" attack surface. If LISP compatibility comes later, it is a sandboxed pure-LISP subset with an explicit capability list (no filesystem, no shell, no COM), and it runs on proposed state only until accepted. | A21–A23, A27, A29. |
| AR4 | **Typed automation API** (Rust/Blood commands + JSON in/out, deterministic, no GUI required) is the sovereign interface; agent tools call it directly, never the UI. | README stack; v0-contract. |
| AR5 | **Action macros** (record → named operation) map naturally to our named-edit journal: every command is already an action macro with parameters. Ship "replay journal" as the macro feature. | A4–A5; README named-edit command/undo journal. |
| AR6 | **Don't clone the plugin platform.** No CUIx/ARX/.NET ABI, no App Store. The moat is the corpus (A31–A38); we win by being the bridge (DWGs in/out, paper loop) and by owning the automation layer for the agent, not by re-hosting 30 years of third-party binaries. | A31–A39. |
| AR7 | **Publish an extension contract** (stable entity ids, command schema, event journal) so agents and scripts — ours and customers' — can be written once against Scarpa and replayed deterministically. | A20, AR4. |

---

## 4. Collaboration, cloud, web and mobile

| ID | Surface | Fact | Source |
|---|---|---|---|
| C1 | **AutoCAD Web** | Browser app (web.autocad.com) with ribbon-like UI, properties panel and command line; no installation; shares desktop UI conventions. | [Work with AutoCAD Anywhere](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-B4A46563-E5CA-4A34-918C-78ADEA2FEEB4.htm); [Web access](https://help.autodesk.com/view/ACADWEB/ENU?guid=access_web) |
| C2 | Web capabilities | View and measure; create/edit geometry; layers; annotation and revision clouds; view xrefs; insert blocks defined in the drawing; "core commands". | [Anywhere](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-B4A46563-E5CA-4A34-918C-78ADEA2FEEB4.htm) |
| C3 | Web storage | Opens 2D/3D DWG from Autodesk Drive and Autodesk Docs, plus OneDrive, Google Drive, Dropbox and Box. | [AutoCAD Web overview](https://www.autodesk.com/products/autocad-web/overview); [Web key features](http://autodesk.com/products/autocad-web/features) |
| C4 | Web scripting | AutoLISP is available in AutoCAD Web (per the supported-interface table); ObjectARX, .NET, VBA, ActiveX and JavaScript are not. | [Supported interfaces](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-E6429154-36DF-4D84-8ABC-9FCA15B66158.htm) |
| C5 | Web compliance | Autodesk markets SOC 2 compliance for Web file access. | [Web key features](http://autodesk.com/products/autocad-web/features) |
| C6 | Web licensing | Included with AutoCAD and AutoCAD LT subscriptions (and suites/collections containing them); can be bought separately, in which case it gives web+mobile only. | [Is AutoCAD Web included](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-360-Pro-Mobile-App-Free-with-AutoCAD-Subscription.html) |
| C7 | **AutoCAD Mobile** | Phone/tablet app to view, create, edit and annotate DWG; works **offline and syncs later**; free with AutoCAD/LT subscription. | [Mobile app](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-20A8F96D-0ACA-49F6-A6FF-D7DD71A8D03A.htm); [Web overview](https://www.autodesk.com/products/autocad-web/overview) |
| C8 | **Trace** | "Virtual collaborative tracing paper" over a drawing: create a trace in desktop (Win/Mac), web or mobile, add markups/comments/geometry without altering the drawing; share so collaborators can view and add their own contributions. | [About Trace](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Platform/files/GUID-5D5E0BA1-10E7-4662-8118-E046EC579B08.htm); [Working with Trace](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Platform/files/GUID-5A5D518A-3F76-4721-81B7-4A2ED6340560.htm) |
| C9 | Trace contribution rules | You cannot edit someone else's contributions; you can add your own; visibility of others' contributions toggles. | [Working with Trace](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Platform/files/GUID-5A5D518A-3F76-4721-81B7-4A2ED6340560.htm) |
| C10 | **Checkout & merge** (cross-platform) | Check out specific objects of a drawing someone else has open for edit, edit them in the Trace environment, submit for review; the read-write owner merges the changes. | [Cross-platform features](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Platform/files/GUID-C46065E4-DC1B-430F-944A-CB4F20E08F88.htm) |
| C11 | **Markup Import** | Overlay a marked-up PDF/JPG/PNG (digital copy, photo or scan) on the drawing inside Trace; auto-align/rotate; machine-identifies markups as mtext, mleaders, revision clouds. | [Markup Import/Assist](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-WhatsNew/files/GUID-64CFD65E-ABD0-49A8-9218-D4E2D22BC070.htm); [Working with Markup Import](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Platform/files/GUID-3F94ED5A-EAB3-46F9-89F1-6605248EEA56.htm) |
| C12 | **Markup Assist** | Lets the user insert detected markups into the drawing as geometry (ML-driven). Absent from LT and Mac. | [Markup Import/Assist](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-WhatsNew/files/GUID-64CFD65E-ABD0-49A8-9218-D4E2D22BC070.htm); [Working with Markup Import](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Platform/files/GUID-3F94ED5A-EAB3-46F9-89F1-6605248EEA56.htm) |
| C13 | **Shared Views** | Upload a visual representation of the current views from inside AutoCAD; send a link; anyone can view and comment in Autodesk Viewer without an Autodesk product. | [Subscription benefits](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Subscription/files/GUID-75DC6F68-0CCA-4968-AB81-74B38B335B1E.htm) |
| C14 | **Activity Insights** | Records each contributor's updates; logs 35+ activity types; version history, file comparison, "What's Changed"; logs even when the palette is closed. | [About Activity Insights](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-57A1B411-9F00-4318-9CA1-A6490571597D.htm); [AutoCAD features](http://www.autodesk.com/products/autocad/features.takeover) |
| C15 | Activity Insights storage | Default is `C:\Users\{user}\AppData\Local\Autodesk\ActivityInsights\Common` (single-user); changing to a shared location enables multi-user logs. Supported for Autodesk Docs, local files and third-party cloud storage. | [Work with Activity Insights](https://help.autodesk.com/view/ACD/2026/ENU/index.html?guid=GUID-4912A2C1-D16C-4536-BFFC-1C4DFB3D65A1); [AutoCAD features](http://www.autodesk.com/products/autocad/features.takeover) |
| C16 | DWG Compare vs Insights | `DWGCOMPARE` compares two separate drawings; comparing two revisions of the same drawing is done through Activity Insights. | [Compare drawings](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-744D8A49-D582-4C06-80B1-6B0313E92CA2.htm) |
| C17 | Autodesk Docs/Drive | Cloud document management (versions, permissions, sheets, viewing in browser/mobile) integrates directly with AutoCAD open/save-as and Web/Mobile. | [AutoCAD Web overview](https://www.autodesk.com/products/autocad-web/overview); [Activity Insights](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-57A1B411-9F00-4318-9CA1-A6490571597D.htm) |
| C18 | Lightweight review | Shared Views and Trace let non-CAD stakeholders review and comment without a seat or a DWG copy. | [Subscription benefits](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Subscription/files/GUID-75DC6F68-0CCA-4968-AB81-74B38B335B1E.htm); [About Trace](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Platform/files/GUID-5D5E0BA1-10E7-4662-8118-E046EC579B08.htm) |
| C19 | Licensing shape (not core) | Subscription per seat; AutoCAD and LT include Web + Mobile; Web standalone is cheaper but gives no desktop app. Third-party Dec 2026 list prices: AutoCAD ≈ $2,095/yr ($260/mo), LT ≈ $540–550/yr ($70/mo), BricsCAD Lite ≈ $350, BricsCAD Pro ≈ $780 (perpetual option), DraftSight Pro ≈ $300, Premium ≈ $600. | [Is Web included](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-360-Pro-Mobile-App-Free-with-AutoCAD-Subscription.html); [draftingbench](https://draftingbench.com/autocad-vs-bricscad-vs-draftsight); [plan7architect](https://plan7architect.com/autocad-vs-draftsight-cla1) |

### 4.1 Scarpa read — collaboration

| ID | Decision | Rationale |
|---|---|---|
| CR1 | **v0 is local and account-free** (README non-negotiable: no cloud calls). The phone relay over local WiFi is our "multi-device" story. | README. |
| CR2 | **Trace is already our PROPOSED layer, done honestly**: Trace markups live outside the drawing and never become confirmed geometry without a human step; Scarpa makes the redline computable (vector, measured, residual) and shows a register line. This is where we exceed C8–C12. | C8–C12; README register. |
| CR3 | **Provenance log is our Activity Insights**: every named edit already carries actor/time-free journal entries; optional human actor labels and deterministic diff replace cloud logs. | C14–C16. |
| CR4 | **One-file review bundle** (HTML/SVG + PDF + JSON register) replaces Shared Views for external reviewers without accounts; no data leaves the office. | C13. |
| CR5 | **Checkout/merge is not built**; instead the plan's entity states + diff make file-level merges reviewable by the architect. Revisit only if multi-user is ever in scope. | C10. |
| CR6 | **Markup Import is the competitive proof point**: Autodesk needs machine learning to guess markups and a cloud-staged Trace, and still hands the user unverified geometry; our deterministic sensor + PROPOSED/accept is the stronger promise — and must actually work on real phone photos and PDFs. | C11–C12; README sensor claims. |

---

## 5. System variables and customisation

### 5.1 Key system variables

| ID | Variable | Meaning / values (default) | Saved in | Source |
|---|---|---|---|---|
| V1 | `OSMODE` | Running object snaps as a bitcode: 0 none, 1 endpoint, 2 midpoint, 4 center, 8 node, 16 quadrant, 32 intersection, 64 insertion, 128 perpendicular, 256 tangent, 512 nearest, 1024 geometric center, 2048 apparent intersection, 4096 extension (initial 4133 = endpoint+center+intersection+extension). Third-party lists add 8192 parallel and 16384 "snaps off". | Registry | [OSMODE](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-DD9B3216-A533-4D47-95D8-7585F738FD75.htm); [tutorda](https://tutorda.org/pages/courses/autocad-customisation/sec4_1.html) |
| V2 | `ORTHOMODE` | Constrains cursor to orthogonal directions relative to UCS/snap angle (`0`/`1`). | Registry | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V3 | `SNAPMODE`, `GRIDMODE`, `SNAPANG`, `GRIDUNIT` | Snap-to-grid and grid display state/spacing. | Registry/drawing | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V4 | `LUNITS` / `LUPREC` | Linear unit format 1–5 (default 2 decimal) and display precision. | Drawing | [LUNITS](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D7C80D1F-B1C0-44A9-898E-B3100FF391CB.htm) |
| V5 | `AUNITS` / `AUPREC` / `ANGDIR` / `ANGBASE` | Angular units, precision, direction (0 CCW / 1 CW), zero-angle base. | Drawing | [Coordinate entry](https://help.autodesk.com/view/ACD/2026/ENU?caas=caas%2Fdocumentation%2FACDLT%2F2014%2FENU%2Ffiles%2FGUID-0A0135DB-3216-482B-81DD-74E6DB8CA3E3-htm.html) |
| V6 | `INSUNITS` | Drawing insertion units 0–24+ (initial 1 imperial / 4 metric); 0 unspecified. | Drawing | [INSUNITS](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A58A87BB-482B-4042-A00A-EEF55A2B4FD8.htm) |
| V7 | `MEASUREMENT` | 0 imperial / 1 metric; picks hatch/linetype and default scale list; template sets it. | Registry | [Scale list not retained](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Cannot-change-default-scale-list-in-AutoCAD.html) |
| V8 | `LTSCALE` | Global linetype scale (default 1.0). | Drawing | [LTSCALE](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-88787AE5-957B-483C-9EEF-51564114181F.htm) |
| V9 | `PSLTSCALE`, `MSLTSCALE`, `CELTSCALE` | Paper/model linetype scaling and per-object linetype scale; paper-space scaling in viewports. | Drawing | [LTSCALE/PSLTSCALE](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/LTSCALE-and-PSLTSCALE-system-variables.html); [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V10 | `DIMSCALE` | Overall dimension scale (default 1.0; 0 = derive from viewport scale). | Drawing | [DIMSCALE](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-AEA309F0-B831-4432-8085-FB6CD49CDC78.htm) |
| V11 | `DIMASSOC` | Dimension associativity: 0 exploded, 1 non-associative, 2 associative to object snap points. | Drawing | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V12 | `CMDECHO` | Echoes AutoLISP command prompts to the command line (useful in scripts; noisy in UI). | Registry | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V13 | `FILEDIA` | 0 no file dialogs, 1 dialogs (scripts get prompts anyway). | Registry | [FILEDIA](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-99736BD7-E60E-4F4A-83F7-436B6F9C67A1.htm) |
| V14 | `CMDDIA`, `ATTDIA`, `EXPERT` | Suppress command/attribute dialogs; suppress "about to regenerate / already loaded" style prompts. | Registry | [Dialogs do not open](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/File-selection-dialog-boxes-do-not-appear-in-AutoCAD.html); [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V15 | `SAVETIME` | Minutes between automatic saves (default 10, 0 = off). | Registry | [Open and Save tab](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B0644A61-DE0C-485D-A251-AEC7CE261E07.htm) |
| V16 | `ISAVEBAK` | 1 creates `.bak` on each save. | Registry | [Backup and autosave](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Understanding-AutoCAD-backup-and-autosave-files.html) |
| V17 | `ISAVEPERCENT` | Incremental-save waste allowance; 0 forces full saves. | Registry | [Slow performance / large file](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Slow-drawing-performance-due-to-large-file-size-in-AutoCAD.html) |
| V18 | `SAVEFILEPATH`, `SAVEFILE` | Where autosave files go; `SAVEFILE` is read-only name of the current autosave. | Registry | [Open and Save tab](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B0644A61-DE0C-485D-A251-AEC7CE261E07.htm) |
| V19 | `SECURELOAD`, `TRUSTEDPATHS` | Executable-code loading policy and trusted folders (see §3.3). | Registry | [SECURELOAD](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-541566C6-2738-49DD-87C3-C1490E924A02.htm); [TRUSTEDPATHS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-2FB4611D-F141-48D5-9B6E-460EB59351AF.htm) |
| V20 | `XLOADCTL`, `INDEXCTL`, `XLOADPATH` | Xref demand loading, index saving (layer/spatial) and index location. | Registry/drawing | [XLOADCTL](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C89AD1A8-458B-4F51-B651-7C9A754EBF05.htm); [Xref performance](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5A45465D-287F-460A-91B5-2CB8593FC7F1.htm) |
| V21 | `VIEWRES` | Circle/arc tessellation for display and fast zoom; lower = faster, coarser. | Drawing | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V22 | `COORDS` | 0–3 coordinate display mode (see U23). | Registry | [COORDS](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-91D3C93C-9C89-4397-B855-92AFD5228422.htm) |
| V23 | `UCSICON`, `UCSVP`, `UCSFOLLOW` | UCS icon display, per-viewport UCS preservation, auto-plan view on UCS change. | Drawing | [UCS command](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0BE49DA1-B323-4758-B49B-4C497D194C7A.htm); [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V24 | `PICKBOX`, `APERTURE`, `PICKADD`, `PICKDRAG` | Selection target size, osnap aperture, additive selection, drag-window behaviour. | Registry | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V25 | `QTEXTMODE`, `REGENAUTO`, `WHIPARC` | Text-as-boxes for speed; automatic regeneration; smooth (wireframe-free) arc display. | Drawing/registry | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V26 | `PROXYGRAPHICS`, `PROXYSHOW` | Whether proxy objects store preview graphics and how they display — controls size vs fidelity of drawings opened without the originating app. | Registry | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| V27 | `CANNOSCALE`, `CANNOSCALEVALUE` | Current annotation scale name and its value. | Drawing | [Annotative objects](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6D4A620B-30AB-4593-B168-F9FF084017C6.htm) |
| V28 | `AUDITCTL` | 1 writes an `.adt` audit report next to the drawing. | Registry | [AUDIT](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-62DDB935-61B1-49DA-8238-3EF1CC45259B.htm) |
| V29 | `LISPSYS` | Selects AutoLISP engine/Unicode behaviour; 1 required for `MAKELISPAPP`. | Registry | [MAKELISPAPP](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1A8B50AA-1DEA-4853-AAA8-09AF0827A0ED.htm) |
| V30 | Storage split | Some variables live **in the drawing** (travel with the DWG, written to DXF HEADER) and some in the **registry/profile** (per machine); this split is why the same drawing behaves differently on two machines. | Both | [INSUNITS](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A58A87BB-482B-4042-A00A-EEF55A2B4FD8.htm); [OSMODE](https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-DD9B3216-A533-4D47-95D8-7585F738FD75.htm) |

### 5.2 Customisation estate

| ID | Item | Fact | Source |
|---|---|---|---|
| V31 | **CUIx** | Customisation package: multiple XML files + images, one per UI element type; edited in the CUI Editor; main and enterprise designations. | [About CUIx](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-B7E59965-0B56-4974-BB20-1D61BB96747A.htm); [Glossary](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-9006C34E-495F-4F19-82F4-D531E88B2CC7.htm) |
| V32 | **Partial CUIx** | Separate CUIx that adds/changes UI elements without touching the main file; loaded/unloaded via the CUI Editor or `CUILOAD`/`CUIUNLOAD`; standard way firms layer their own ribbon/toolbars. | [Partial CUIx](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-D148C822-34AC-4A12-897A-60742F375406.htm) |
| V33 | Legacy menu files | On Windows, CUIx replaced CUI, MNU, MNS and MNC from earlier releases. | [Glossary](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-9006C34E-495F-4F19-82F4-D531E88B2CC7.htm) |
| V34 | **PGP aliases** | `acad.pgp` (LT: `acadlt.pgp`; Mac user aliases in `acaduser.pgp`/`acadltuser.pgp`): `C, *CIRCLE` style alias → command. Simplest customisation; survives upgrades only if maintained. | [About Customization](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-CDF5C4CB-BE69-4ECE-B9EC-49BA422B878E.htm); [Restoring aliases](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Restoring-command-aliases.html) |
| V35 | **Tool palettes** | Tools created by dragging objects from drawings onto a palette; block/content libraries live here; shared via enterprise catalogs. | [About Customization](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-CDF5C4CB-BE69-4ECE-B9EC-49BA422B878E.htm) |
| V36 | **Templates** | `.dwt` seeds (imperial `acad.dwt`, metric `acadiso.dwt`) carry layers, styles, layouts, scale lists; `QNEW` uses the default template. | [Scale list not retained](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Cannot-change-default-scale-list-in-AutoCAD.html); [FILETAB](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1A2A6927-5916-4207-A3FB-379A94A27527.htm) |
| V37 | Command alias discipline | Autodesk's own AU handout calls aliases "one of the simplest forms of AutoCAD customization" and notes the point is to avoid leaving the drawing area. | [AU handout](https://static.au-uw2-prd.autodesk.com/Class_Handout_AS500221_ClassHandout-AS500221-Ambrosius-AU2021.pdf) |
| V38 | Auto-load hooks | `acaddoc.lsp` per drawing, `acad.lsp` per session, `.mnl` tied to the CUIx; these are how office standards get injected into every drawing — and how rogue code gets in. | [Auto-loading LISP](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-FDB4038D-1620-4A56-8824-D37729D42520.htm) |
| V39 | Standards files (DWS) | Checkable named objects: layers, text styles, linetypes, dimension styles, multileader styles. | [CAD standards](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D64F8076-4978-44B7-B056-D921C77FEA88.htm) |

### 5.3 Scarpa read — variables and customisation

| ID | Decision | Rationale |
|---|---|---|
| VR1 | **No hidden per-machine state.** All drafting settings that affect geometry are in the plan (units, scale, osnap policy, text/dim styles) and serialised deterministically; nothing depends on a registry. | V30 split; v0 byte-identical output rule. |
| VR2 | **Settings are named, versioned plan objects** — a Scarpa "profile" is a JSON block with schema, diffable and attachable to a project, not a `.pgp`/`CUIx`/registry maze. | V31–V38. |
| VR3 | **Adopt AutoCAD's vocabulary for the settings users know** (osnap names/modes, ortho, grid, ltscale, dimscale, units) so a drafter can predict behaviour; implement as typed commands with one source of truth. | V1–V11. |
| VR4 | **Aliases and macros are data**: a small alias table (C→CIRCLE) and replayable action macros (A4/AR5) — no binary CUIx, no external code. | V32, V34, A4. |
| VR5 | **Generated interface**: because the command set and plan are typed, the agent or a firm can emit a task-specific palette/ribbon (JSON → UI) instead of hand-editing a 30-file CUIx. | V31–V32; README "generated custom interface". |

---

## 6. Performance and hardware

| ID | Topic | Fact | Source |
|---|---|---|---|
| P1 | AutoCAD 2026 system requirements (Windows) | 64-bit Windows 11 and Windows 10; **Basic** 2.5–2.9 GHz with 8 logical cores, **Recommended** 3+ GHz base / 4+ GHz turbo; RAM **Basic 8 GB, Recommended 32 GB**; display resolution and GPU/disk listed on the same page. | [System requirements 2026](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/System-requirements-for-AutoCAD-2026-including-Specialized-Toolsets.html) |
| P2 | Interactive core speed | The recommended CPU spec is a high **turbo** clock, not more cores; plan for single-thread-bound interactive operations and put bulk work (indexing, sensing, plotting) on worker threads of our own. | [System requirements 2026](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/System-requirements-for-AutoCAD-2026-including-Specialized-Toolsets.html) |
| P3 | Hardware acceleration | Autodesk recommends leaving hardware acceleration **on for 2D as well as 3D** drawings; the GPU then performs display regeneration, pan/zoom/orbit, object selection, hatching and transparency. | [Evaluating hardware performance](https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Customization/files/GUID-1436634D-B2EA-4B77-A1F9-577042E3EA3A.htm); [Optimize performance](https://help.autodesk.com/view/ACD/2025/ENU?guid=GUID-8621E3CA-F8ED-4002-9B8A-339DE9C010F5) |
| P4 | `GRAPHICSCONFIG` | Dialog for hardware acceleration and display effects (High Quality Geometry, Smooth Line Display, 2D display settings); switching acceleration off forces **software mode**. | [Graphics Performance dialog](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-14929CF2-8E39-4F87-B8C2-18440B12922E.htm); [Slow performance](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Graphics-system-causes-slow-performance-in-AutoCAD.html) |
| P5 | Graphics tuning | Autodesk examines the GPU and 3D driver and turns off features that did not pass certification or are known to misbehave. | [Graphics performance tuning](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DCCB26D0-F147-4C4B-9E77-908BF8A7EC46.htm) |
| P6 | Driver sensitivity | An outdated or damaged GPU driver is a first-line cause of slow opens and poor drawing performance; updating the certified driver is standard advice. | [Long open times](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawings-take-a-long-time-to-open-in-autocad.html); [Poor performance](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Troubleshooting-poor-performance-with-specific-drawings-in-AutoCAD.html) |
| P7 | Slow-drawing causes (Autodesk list) | Corrupt DWG, outdated/broken GPU driver, unnecessary objects, plus (for slow opens) add-ins/plug-ins and the Civil 3D Object Enabler. | [Poor performance](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Troubleshooting-poor-performance-with-specific-drawings-in-AutoCAD.html); [Long open times](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/drawings-take-a-long-time-to-open-in-autocad.html) |
| P8 | First-line repair | Run **PURGE, AUDIT, RECOVER** on a drawing that performs badly before blaming hardware. | [Poor performance](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Troubleshooting-poor-performance-with-specific-drawings-in-AutoCAD.html); [Purge/Audit/Recover](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Optimizing-the-AutoCAD-drawing-file-Purge-Audit-Recover.html) |
| P9 | Save-time tuning | Autodesk's large-file guidance: `ISAVEBAK=0`, `ISAVEPERCENT=0` (no incremental slack) to cut save time — a direct trade of crash safety for speed. | [Slow performance / large file](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Slow-drawing-performance-due-to-large-file-size-in-AutoCAD.html) |
| P10 | Geometry causes | Convert 3D polylines to plain polylines; select and simplify polylines with huge vertex counts; make point display/removal workable via `PTYPE`. | [Slow performance / large file](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Slow-drawing-performance-due-to-large-file-size-in-AutoCAD.html) |
| P11 | RegApp bloat | Unreferenced RegApps stay in the APPID table after XData-bearing objects are deleted; xref-attached drawings clone their RegApps into the host and keep them after detach; they inflate files and hurt performance. Only `-PURGE` `R` removes them. | [Excess regapp IDs](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Excess-unreferenced-regapp-IDs-causing-performance-issues.html) |
| P12 | Orphaned data | Drawing Cleanup Utility removes orphaned data (including DGN-linetype remnants), zero-length geometry, empty text, unused nested/unnamed objects, unreferenced xrefs and drawing scales. | [Drawing Cleanup Utility](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Autodesk-Drawing-Cleanup-Utility-for-AutoCAD.html) |
| P13 | Xref demand loading | Only the data needed to regenerate is loaded; controlled by `INDEXCTL`, `XLOADCTL`, `XLOADPATH`; referenced files should be saved with layer and spatial indexes and use frozen layers/clipping. | [Xref performance](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5A45465D-287F-460A-91B5-2CB8593FC7F1.htm) |
| P14 | `XLOADCTL` values | 0 off (whole drawing loaded); 1 on, referenced drawings open and locked; 2 on, copies opened and locked (default). | [XLOADCTL](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C89AD1A8-458B-4F51-B651-7C9A754EBF05.htm) |
| P15 | Startup cost | Demand-load applications (AutoLISP `autoload`, ARX/.NET demand loading) rather than loading everything at startup. | [Optimize performance](https://help.autodesk.com/view/ACD/2025/ENU?guid=GUID-8621E3CA-F8ED-4002-9B8A-339DE9C010F5) |
| P16 | 2D display pipeline | Autodesk's performance page names display regeneration, viewing/panning/zooming 2D and 3D, object selection, hatching and transparency as the operations hardware acceleration speeds up. | [Optimize performance](https://help.autodesk.com/view/ACD/2025/ENU?guid=GUID-8621E3CA-F8ED-4002-9B8A-339DE9C010F5) |
| P17 | `REGEN` / `REGENALL` | Full drawing regeneration recomputes display geometry; needed after some edits, expensive on large plans; `REGENAUTO` controls automatic regeneration. | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| P18 | `VIEWRES` | Controls circle/arc display tessellation and enables fast zoom; low values speed display at the cost of smooth curves (arcs become polygons on screen). | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| P19 | `QTEXTMODE` | Replaces text with bounding boxes for speed in text-heavy drawings (plot quality unaffected). | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| P20 | `WHIPARC` | Smooth arc display via the graphics card; part of the 2D display-quality/speed trade-off. | [sysvar list](https://www.74mph.com/faq/FAQ00066.html) |
| P21 | Software-mode fallback | Some systems genuinely run better with hardware acceleration off; the setting exists because GPU/driver faults can be worse than CPU drawing. | [Slow performance](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Graphics-system-causes-slow-performance-in-AutoCAD.html) |
| P22 | Network and file location | Autodesk lists file, hardware and network issues as performance causes; cloud/network-referenced xrefs and drawings add latency to open/save. | [Slow performance causes](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Graphics-system-causes-slow-performance-in-AutoCAD.html) |
| P23 | Progress bar / incremental save | Long saves are the norm on big drawings; `ISAVEPERCENT` was introduced to trade disk waste for faster incremental saves. | [Slow performance / large file](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Slow-drawing-performance-due-to-large-file-size-in-AutoCAD.html) |
| P24 | Block Editor gap | Automatic save is disabled while the Block Editor is open (and the block editor is not in LT) — an editable state with less crash protection. | [Open and Save tab](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B0644A61-DE0C-485D-A251-AEC7CE261E07.htm) |
| P25 | Open-time content | Opening time depends on 2D/3D content, xrefs and external references the drawing pulls in; the optimisation page asks users to consider object types and file size when choosing hardware. | [Optimize performance](https://help.autodesk.com/view/ACD/2025/ENU?guid=GUID-8621E3CA-F8ED-4002-9B8A-339DE9C010F5) |
| P26 | Regeneration cost is visible to users | Documentation and courses teach `REGEN`/`REGENALL`/`AUDIT` as routine maintenance, i.e. drawing-database repair and redraw cost is a normal part of the AutoCAD day. | [Drawing maintenance PDF](https://files.upskill-dev.autodesk.com/public/autocad-design-drafting-cert-prep/ACADCP24/PDF/ACADCP24_SBS_M1-05-01_Perform%20drawing%20maintenance.pdf) |

### 6.1 Scarpa performance targets (targets, not measurements)

| ID | Target | Bar / rationale |
|---|---|---|
| PR1 | Open a 5,000-entity `scarpa.plan/1` JSON in **< 100 ms**; 100,000 entities in < 1 s on a laptop | The plan is our authority; must beat DWG open on typical A1 plans. |
| PR2 | Pan/zoom **60 fps** at 200k line segments / 20k arcs with retained GPU buffers and analytic AA | README rendering research; P3/P16 show where AutoCAD spends GPU. |
| PR3 | `dxf` sense of a 10 MB ASCII DXF in **< 2 s**; byte-identical re-run | v0 contract determinism. |
| PR4 | `render` to SVG for 10k entities in **< 500 ms**; PDF at A1/300 dpi < 2 s | Plot-back is in the loop, must be cheap enough to run every iteration. |
| PR5 | `diff` two plans of 50k entities in **< 250 ms** | Compare must be interactive, unlike DWGCOMPARE (F79). |
| PR6 | Save = atomic write of the touched log + periodic compacted snapshot; no full-file rewrite per command | Avoid P9/P23 trade-off entirely. |
| PR7 | All heavy work off the UI thread; no cloud round-trips (v0) | P2, P22; README no cloud in v0. |
| PR8 | Startup < 300 ms with no plugins to scan or trusted paths to check | P15; contrast AutoCAD's startup/load model (A12, A25). |

---

## 7. The competitive bar

### 7.1 The field (Dec 2026)

| Product | Position | Price signal (third-party) | Native DWG | Runs AutoLISP | Other APIs | 3D |
|---|---|---|---|---|---|---|
| **AutoCAD LT** | Full-time 2D drafting, documentation; includes Web + Mobile | ≈ $540–550/yr ($70/mo) | Yes (Autodesk) | Windows LT 2024+, no VLIDE/compile | None (no .NET/ARX/VBA; ActiveX limited via LISP) | No |
| **AutoCAD** (full) | 2D + 3D + collaboration + all APIs | ≈ $2,095–2,100/yr ($260/mo) | Yes (Autodesk) | Yes + Visual LISP/VLIDE | ObjectARX, .NET, VBA/ActiveX, JavaScript; Windows only | Yes |
| **AutoCAD Web / Mobile** | Browser/phone review, markup, quick edits; included with subscriptions or standalone | Included / standalone tier | Yes (view/edit 2D/3D DWG) | AutoLISP on Web | No | View 3D |
| **BricsCAD Lite** | 2D DWG clone | ≈ $350/yr, perpetual option | Yes (ODA) | Windows + Mac, VLIDE | None (Lite); BRX/.NET only on Pro | No |
| **BricsCAD Pro** | 2D + 3D, BRX/.NET | ≈ $780/yr, perpetual option | Yes (ODA) | Yes | BRX (ARX-compatible), .NET | Yes |
| **DraftSight Pro / Premium** | Dassault 2D (/3D on Premium) | ≈ $300 / $600/yr | Yes (ODA) | Yes | .NET, C++ | Premium only |
| **Revit** | BIM authoring: walls, doors, floors as building elements; plans/sections/schedules generated | Subscription | No (RVT; DWG import/link/export) | n/a (Dynamo/API) | .NET, Dynamo | Yes |

Sources: [draftingbench comparison](https://draftingbench.com/autocad-vs-bricscad-vs-draftsight); [AutoCAD vs LT vs Web](https://aplus-technologies.com/en/blog/autocad-vs-autocad-lt-vs-web); [Autodesk: AutoCAD vs LT](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-vs-AutoCAD-LT.html); [plan7architect](https://plan7architect.com/autocad-vs-draftsight-cla1); [Bricsys feature comparison](https://help.bricsys.com/en-us/document/bricscad/getting-started-with-bricscad/bricscad-and-autocad-feature-comparison); [Illustrarch BricsCAD](https://illustrarch.com/articles/design-softwares/133340-bricscad-vs-autocad.html); [Illustrarch Revit](https://illustrarch.com/articles/design-softwares/45381-autocad-vs-revit.html); [AutoCAD LT overview](https://www.autodesk.com/products/autocad-lt/overview).

| ID | Observation | Why it sets the bar | Source |
|---|---|---|---|
| B1 | LT is "ideal for two-dimensional drafting, drawing, and modeling"; full AutoCAD adds 3D and online collaboration. | The 2D feature set of LT is the **floor**, not the ceiling: if we cannot replace LT for 2D plans, architects keep a seat. | [AutoCAD vs LT](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/AutoCAD-vs-AutoCAD-LT.html) |
| B2 | LT includes drawing compare, counting, tables, AutoLISP routines, desktop+web+mobile. | Table stakes for a 2D plan tool in 2026: compare, count, tables, scripting. | [AutoCAD LT overview](https://www.autodesk.com/products/autocad-lt/overview) |
| B3 | BricsCAD Lite/Pro claim native DWG through AutoCAD 2026, eTransmit, Sheet Set Manager, Geographic Location, Drawing Compare, Cloud Collaboration, DWG password protection. | A cheaper clone already matches most of AutoCAD's file/sheet/collab surface using ODA DWG; file compatibility alone is not a differentiator. | [Bricsys comparison](https://help.bricsys.com/en-us/document/bricscad/getting-started-with-bricscad/bricscad-and-autocad-feature-comparison) |
| B4 | BricsCAD runs on Windows, macOS and Linux with perpetual licences; DraftSight is cheaper still with .NET/C++ APIs. | Price + platform + API parity is the commodity pressure on AutoCAD; Scarpa must not compete on price for a drafting clone. | [Illustrarch BricsCAD](https://illustrarch.com/articles/design-softwares/133340-bricscad-vs-autocad.html); [draftingbench](https://draftingbench.com/autocad-vs-bricscad-vs-draftsight) |
| B5 | AutoCAD Web is positioned for viewing, marking up and quick edits; reviewers/site staff more than drafters. | Web is a review channel. Our SVG/PDF/HTML bundle competes with review, not drafting. | [AutoCAD vs LT vs Web](https://aplus-technologies.com/en/blog/autocad-vs-autocad-lt-vs-web) |
| B6 | Markup Import/Assist (ML markup detection, photo/scan overlay) is absent from LT and Mac. | Autodesk's own paper→model path is premium-only and ML-guess-based; the honest deterministic version is open to us. | [Working with Markup Import](https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Platform/files/GUID-3F94ED5A-EAB3-46F9-89F1-6605248EEA56.htm) |
| B7 | Revit's unit is the building element; drawings are outputs. | Revit is better than AutoCAD where a coordinated building model is wanted; it is a different job. Scarpa explicitly withdraws from BIM and should integrate (DXF/PDF in, plans out), not compete with Revit. | [Illustrarch Revit](https://illustrarch.com/articles/design-softwares/45381-autocad-vs-revit.html); [paper-loop README](../../paper-loop/README.md) |
| B8 | Even AutoCAD's clone competitors license ODA DWG; Autodesk's RealDWG is the only "from the source" toolkit. | DWG fidelity is a licensing problem before it is a programming problem (see §8). | [ODA pricing](https://www.opendesign.com/pricing); [RealDWG](https://aps.autodesk.com/developer/overview/realdwg-api) |

### 7.2 Where AutoCAD's 2D workflow is weak (and the loop exceeds it)

| ID | AutoCAD's state of the art | Its limit | Scarpa + agentic deterministic loop | Source / Scarpa read |
|---|---|---|---|---|
| B9 | Paper/redline enters via **Trace** (+ overlays) or **Markup Import** (ML guesses markups as MTEXT/MLEADER/clouds) and **Markup Assist** (inserts guesses as geometry). | Markups are guesses or painted layers; no residual, no confidence, no confirmation ledger; photo alignment is manual; premium-only. | Deterministic sensor measures strokes and fits exact primitives with `residual_um`; every sensed entity is `PROPOSED` with provenance and never counts until `accept`. | C8–C12; README. |
| B10 | **PDFIMPORT** / **PDF underlay + snap**. | Approximate geometry; SHX text becomes outlines; accuracy depends on the PDF; snapping to an underlay produces near-misses. | Vector parse in `scarpa-sense` with calibrated scale and per-entity residual; uncalibrated paper is explicitly `unclaimed`, never assumed 1:100. | F45–F47; README. |
| B11 | **Trace** geometry lives outside the drawing; merging is a manual copy or Checkout/merge between users. | The redline never becomes verified geometry with consequences computed. | Accept/move/trim on the exact plan kernel: consequence (what moved, what intersects, what is now inconsistent) is computed before confirmation. | C8–C10; README. |
| B12 | **DWGCOMPARE** colours differences between two files; Activity Insights compares versions. | Visual overlay only; no machine-readable entity diff, no proposed/confirmed semantics, no hash-stable report. | Deterministic entity-level diff with counts and areas; byte-equal outputs make diffs reproducible and signable. | F79–F80; README. |
| B13 | **CHECKSTANDARDS** checks layers, text styles, linetypes, dim styles, mleader styles against one DWS. | Named-object standards only; no geometric checks (gaps, duplicates, open polylines, wrong scale, mislabelled areas) and per-discipline standards are awkward. | Checks are kernel computations over confirmed geometry (count/measure/intersect/diff) and emitted with `FACTS / DERIVED / PROPOSED / not claimed`. | F38–F39; README. |
| B14 | **AUDIT / RECOVER / RECOVERALL / DRAWINGRECOVERY**. | Database integrity only — finds corrupt objects, not design errors; INSPECT is not a drawing-health command (F75). | Integrity plus semantic checks; a plan journal that can always answer "what was confirmed last and by what edit". | F69–F75. |
| B15 | **UNDO/REDO** is a command stack; named undo is not a first-class concept; recovery trades safety for speed (`ISAVEBAK=0`). | No named, replayable, auditable edit history with parameters. | Named-edit command journal is the persistence and the undo unit; replay is deterministic; autosave/backup never needs disabling. | F68, P9, README. |
| B16 | Coordinates are IEEE doubles with geometric tolerances; OCS/UCS/annotation-scale/INSUNITS traps cause real defects. | Scale and unit mistakes are a documented defect class (U7, U13). | Exact integer micrometres + exact i128 predicates; scale is a declared object with provenance. | v0-contract; U7, U13. |
| B17 | Associative dimensions (`DIMASSOC=2`) and associative hatches exist. | Association breaks silently and is per-object; annotation scaling (`CANNOSCALE`) can hide annotation on scale mismatch. | Must match associative dims/hatches, then exceed by recomputing and reporting every dependent on each confirmed edit. | V11, U15–U16. |
| B18 | Customisation is hand-built CUIx/partial CUIx/PGP/tool palettes/LISP; interfaces are static per user profile. | High setup cost; machine-bound state (V30) breaks reproducibility. | Plan + schema + typed commands let the agent generate a task-specific view/palette per project, deterministically and without registry state. | V30–V38; README. |
| B19 | AI features are bolt-ons (Markup Assist ML; cloud-dependent). | Numbers still come from the user or a guess; no honest register of what is computed vs proposed. | Two-layer contract: LLM names/explains/proposes over exact entity ids, kernel computes every number; `not claimed` is printed when uncomputed. | README honesty register. |
| B20 | Performance depends on GPU certification, driver, demand loading, purge discipline; crash safety is traded for save speed. | The user is the maintenance crew. | Deterministic immutable snapshots, log-compacted saves, spatial index always on, no plugin scan — safety is not a tunable. | P3–P15; PR1–PR8. |

### 7.3 What to match, what to omit

| ID | Capability | Verdict | Bar to clear (minimum) | Evidence |
|---|---|---|---|---|
| B21 | DWG read (2013–2018) and write (2018) for LINE, LWPOLYLINE, ARC, CIRCLE, TEXT, MTEXT, INSERT/ATTRIB, DIMENSION, HATCH, LAYER/LTYPE/STYLE, layouts | **Match (P0)** | Real client DWGs open without losing entities; written DWGs open in AutoCAD/BricsCAD without audit errors. | F5–F18, F29–F35 |
| B22 | DXF ASCII read/write (2018 + R12 flattened export) | **Match (P0)** | Published-spec compliant; byte-stable writer. | F20–F36 |
| B23 | PDF out at scale, PDF/SVG review artefacts, PNG/JPG export | **Match (P0)** for PDF/SVG; PNG P1 | Plot at A3/A1 with layers, lineweights, title block; correct font substitution. | F51–F55 |
| B24 | Layers, linetypes, lineweights, colours (ACI + true colour), plot styles (CTB/STB read), transparency | **Match (P0)** for layers/linetypes/lineweights/ACI; P1 for true colour/CTB/transparency | Drafter's drawings look right when printed. | B2, V-settings |
| B25 | Blocks with attributes; dynamic blocks (read/explode) | **Match (P0)** static blocks + attributes; **P1** read dynamic blocks; **P2** author dynamic blocks | Libraries are the office's reusable content. | A35 |
| B26 | Xrefs (attach/reload/unload, relative paths, overlay/attach) | **Match (P1)** | Multi-sheet projects reference base plans. | F86–F88 |
| B27 | Paper space/layouts, viewports, annotative scale, viewport scale | **Match (P1)** | 1:50, 1:100, 1:200 sheets with correct scale. | U10–U17, F83–F85 |
| B28 | Dimensions (linear, aligned, angular, radial, diameter, continued/baseline) with associativity; hatches with boundaries | **Match (P0 for linear/aligned/radial; P1 rest)** | Must be editable and associative, not baked geometry. | V11 |
| B29 | Text/MTEXT, leaders/multileaders, tables, revision clouds | **Match (P0 text/MTEXT; P1 leaders/tables/clouds)** | Schedules and notes are part of plans. | B2 |
| B30 | Sheet sets (DST), publish, eTransmit-equivalent packaging | **P1** | One click issues a set with a manifest. | F81–F85 |
| B31 | Compare (two files and two versions), counts, measurement queries | **Match (P0)** and exceed with deterministic diff | B12. | F79–F80 |
| B32 | Undo/redo, autosave, backup, recovery, audit | **Match (P0)** | Never lose the confirmed plan; one-command recovery. | F61–F75 |
| B33 | Scripting/automation: scripts in/out, typed API, action macros | **Match (P0)** typed API + scripts; no LISP runtime | AR1–AR7. | A1–A5 |
| B34 | AutoLISP/VLIDE/FAS/VLX, DCL, VBA, .NET, ObjectARX, JavaScript, App Store | **Omit (platform)** | Provide migration adapters (command names, `.scr`) only; document the gap. | A6–A20, AR6 |
| B35 | **3D solids, surfaces, meshes, ACIS, rendering, point clouds, 3D navigation** | **Omit** | 2D plans only; REFOCUS README withdraws from BIM/3D viewer. | README; F50–F51 |
| B36 | Verticals (Architecture/Mechanical/Civil 3D), Rail/Plant | **Omit** | Consume flattened output only (F15). | F15, A35 |
| B37 | Dynamic block authoring, parametric constraints, data extraction, field expressions | **P2 / omit** | Agent logic covers parameter-driven variation better in the plan model. | A35 |
| B38 | Cloud accounts, Activity Insights cloud, Shared Views, Trace, Autodesk Docs | **Omit in v0** | Local-first; one-file review bundle (CR4). | CR1–CR4, README |
| B39 | Georeferencing, map imagery | **P2** | Store marker/CRS; no map service. | U25–U27, UR5 |
| B40 | Licensing, App Store, marketplace, certification | **Omit** | Not a platform play in 2026. | A28–A29, A36 |

### 7.4 Must-match summary to eclipse AutoCAD for 2D plans

Scarpa eclipses AutoCAD's 2D drafting loop when **all** of the following hold, and not before:

1. **Round trip is invisible** — a 2018 DWG from a real office opens, renders, senses, edits, and writes back without audit errors or lost layers/blocks/dimensions (B21–B22, F1–F35).
2. **The sheet is right** — A3/A4/A1 at declared scale, lineweights, linetypes, fonts, title block and layer structure survive to PDF/SVG (B23–B24, U1–U24).
3. **The entities are real** — lines, polylines, arcs, circles, text, blocks, dimensions, hatches, sheets; not a picture of a plan (B25–B29).
4. **The paper loop works on real paper** — phone photo, scan or PDF, with honest calibration, per-entity residual, and visible PROPOSED state (B9–B11, README).
5. **@Confirm is cheaper than redrawing** — accepting, moving and trimming proposed entities takes fewer operations than AutoCAD and never corrupts confirmed state (B10–B16).
6. **Recovery is boring** — crash, kill, power loss: confirmed plan intact, proposed work recoverable, byte-identical output after reload (B32, PR6).
7. **It is fast enough to live in the loop** — open, sense, render, diff in the targets of §6.1 (PR1–PR8).
8. **It does not lie** — register line on every report; PROPOSED never printed as issued; `not claimed` where uncomputed (B13, B19).

---

## 8. Legal and interoperability constraints (DWG licensing note)

*Not legal advice; verified facts and a proposed engineering policy.*

| ID | Constraint | Fact | Source |
|---|---|---|---|
| L1 | DWG is proprietary and undocumented by Autodesk | "The DWG format is a proprietary format developed and maintained by Autodesk. No specification has been published by Autodesk." The semantic side is best documented through the DXF reference. | [LOC DWG](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml) |
| L2 | ODA Open Design Specification | Free guest download; describes DWG R13 → R2018 in current editions (v5.4 covered R13–R2013; a newer edition adds fixed 2018 changes). It is the de facto public description of the binary format. | [ODA spec](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf); [v5.4 copy](https://static.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf) |
| L3 | ODA membership cost and rights | Commercial **$3,000** first year / $2,250 renewal: commercial distribution with a **100-seat limit**, no web/SaaS use. Sustaining **$7,500** / $4,500: unlimited redistribution, web/SaaS, extensions available. Founding **$37,500** / $18,000: source-code access. SDKs are binary, headers, examples, docs (C++, .NET, Python, Java). Membership grants a limited, non-exclusive, royalty-free object-code licence. | [ODA pricing](https://www.opendesign.com/pricing); [ODA membership](https://www.opendesign.com/oda-membership); [Commercial agreement](https://www.opendesign.com/agreements/2026/en/ODA%20Commercial%20Membership%20Agreement%202026%20Sep.pdf) |
| L4 | ODA membership rules scope | The Rules define a "DWG Editing Application" as software that creates/opens/edits/saves DWG and DXF **as a primary function** with graphical editing, layers, coordinate tools and a command line — i.e. the exact category Scarpa's 2D plan editor would fall into if it wrote DWG itself. | [ODA rules PDF](https://www.opendesign.com/agreements/2026/en/ODA%20Membership%20Rules%20and%20Policies%20-%20Sep%2022%202026.pdf) |
| L5 | Autodesk RealDWG | Autodesk's own licensed SDK, marketed as "the only software development toolkit that provides DWG file read/write capability from the source" — the safest fidelity, under Autodesk's commercial terms. | [RealDWG API](https://aps.autodesk.com/developer/overview/realdwg-api) |
| L6 | LibreDWG | GNU GPLv3+ C library (v0.13.4 manual, Mar 2026). Community assessment: reader is good, writer is not (no 2007, CRC errors for 2010–2018), C memory-safety CVEs; GPL means it cannot be linked into a closed-source core, only run as a separate GPL program or with legal review. | [LibreDWG manual](https://www.gnu.org/software/libredwg/manual/LibreDWG.pdf); [GNU LibreDWG](https://www.gnu.org/software/libredwg); [third-party assessment](https://github.com/hito-project/hito/discussions/123) |
| L7 | DXF is the open door | Autodesk publishes the DXF Reference and states DWG and DXF are "logically equivalent in content", DXF being published for interchange. DXF implementation carries no ODA/Autodesk SDK fee. | [LOC DWG](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml); [DXF Reference R12](https://damassets.autodesk.net/content/dam/autodesk/www/developer-network/platform-technologies/autocad-dxf-archive/acad_r12_dxf.pdf) |
| L8 | DXF is not the whole DWG spec | DXF documents entities/tables as text; it does not document the DWG container, compression, class/proxy internals, and omits what a writer needs for full-fidelity DWG round-trip (F7–F10, F16). | [ODA spec](https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf); [LOC DWG](https://www.loc.gov/preservation/digital/formats/fdd/fdd000445.shtml) |
| L9 | Other formats | PDF is an ISO open standard, SVG is W3C, XPS is Microsoft's; DWF/DWFx are Autodesk formats, DGN is Bentley's (import/underlay only in AutoCAD). Do not assume DWF or DGN can be produced without their owners' tools/specs. | [DWF/DWFx](https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DFC086F4-E98C-4FF7-A55E-67FC35007DE5.htm); [DGN import](https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-3F4F7D09-E6A7-444F-B9C3-CA6A6E466DB1.htm) |
| L10 | Fonts | SHX shapes and TrueType fonts embedded/plotted into PDF/SVG carry their own licences; shipping an AutoCAD `Fonts` folder or Autodesk SHX files with Scarpa needs checking. | Guidance; F51–F55 |
| L11 | Trademarks | AutoCAD, DWG, DXF, ObjectARX, RealDWG and Autodesk are Autodesk marks; use them nominatively ("reads/writes DWG", "DXF compatible") and do not imply endorsement. | Guidance; [APS AutoCAD API](http://aps.autodesk.com/developer/overview/autocad) |
| L12 | Clean-room / provenance | Writing a DWG reader from the public ODA spec plus independently obtained test files is defensible; copying code or constants from GPL or licensed SDKs into the open core is not. Keep a provenance log per module and per test file. | Guidance; L2–L6 |
| L13 | **Policy option A — open core, DXF + plan JSON only** | Ship the Blood/Rust core with DXF (2018 + R12), PDF, SVG, JSON; no DWG code in the open repo. Matches the current stack constraint and carry no licence. | L7–L8; README stack |
| L14 | **Policy option B — licensed DWG adapter behind a feature flag** | A separately distributed adapter (ODA Commercial for ≤100 seats, Sustaining if SaaS/multi-seat or if web use matters; RealDWG if "from the source" fidelity or Autodesk partnership is needed). The core never links it directly; the adapter is a sidecar process with a versioned RPC. | L3–L5, L13 |
| L15 | **Policy option C — user-supplied AutoCAD/converter bridge** | Users who already own AutoCAD run a scripted `DXFOUT`/`SAVEAS`/`eTransmit` step; Scarpa owns the DXF side and never redistributes Autodesk code. Check the AutoCAD EULA for automation/server use before bundling anything. | A3, F61–F63, F81; guidance |
| L16 | LibreDWG sidecar | Only as an optional GPL sidecar the user installs themselves, never linked, never the default write path (writer incomplete). | L6 |
| L17 | Test corpus provenance | Real office DWGs used for round-trip tests must be licensed/consented for that use and scrubbed of client-identifying data; keep the corpus out of the repo if it cannot be redistributed. | Guidance; F30, F35 |

**Recommendation.** v0 stays **DXF + JSON + PDF/SVG**. DWG import/export is a **sidecar adapter** with a clear licence boundary; until that adapter exists, say "DWG not yet supported — DXF works today" rather than shipping a fragile or licence-tainted writer. Autodesk is unlikely to license RealDWG to a product positioned as "encompassing and bypassing AutoCAD", so ODA (Sustaining if any web/SaaS or >100-seat distribution) is the realistic path if/when DWG becomes P0 in-product.

---

## 9. Ranked checklist — must support to eclipse AutoCAD

Priority key: **P0** = without it we cannot replace an AutoCAD/LT 2D seat for the paper loop; **P1** = needed for a real office, deferrable a release; **P2** = valuable, not part of "eclipsing"; **Omit** = explicitly out (see §7.3).

### 9.1 Files and interchange

| ID | Pri | Item | Source rows |
|---|---|---|---|
| K1 | P0 | DXF ASCII reader: HEADER/TABLES/BLOCKS/ENTITIES; LINE, LWPOLYLINE, POLYLINE, ARC, CIRCLE, TEXT, MTEXT, INSERT/ATTRIB, LAYER, LTYPE, STYLE, DIMENSION, HATCH (read), units/scale header vars | F20–F36, U9 |
| K2 | P0 | DXF ASCII writer (AC1032), deterministic, byte-stable, with `$INSUNITS`, `$MEASUREMENT`, `$LTSCALE`, extents, layers/linetypes/lineweights | F23–F29 |
| K3 | P0 | R12 DXF flattened export (LINE/POLYLINE/ARC/CIRCLE/TEXT/INSERT only) for universal CAM/plot consumers | F33 |
| K4 | P0 | PDF plot at declared scale (paper + model), layers/lineweights, title block, PROPOSED ghost clearly marked and never styled as issued | F55, README |
| K5 | P0 | SVG deterministic plot (already v0) + PNG raster export | F52–F53 |
| K6 | P0 | PDF/image input to the sensor with explicit calibration provenance; `unclaimed` when no declared dimension/grid | F45–F47, UR1 |
| K7 | P0 | Atomic save, `.bak`/previous-generation, autosave-equivalent, crash recovery listing every open plan; load after crash verifies hash/journal | F65–F70, FR5 |
| K8 | P0 | Entity-level **diff/compare** (two plans, and version history) with counts/areas; deterministic | F79–F80, FR7 |
| K9 | P0 | Import/export manifest: what was mapped, approximated, dropped or kept as unknown; register line in every report | F35, FR3–FR4 |
| K10 | P0 | File integrity check: database-level validation + orphan/duplicate/zero-length cleanup + repair, distinct from design checks | F71–F78, B14 |
| K11 | P1 | DWG read (AC1027, AC1032 first; then AC1021/AC1024) via licensed sidecar; refuse newer ids cleanly | F3–F18, L14–L15 |
| K12 | P1 | DWG write AC1032 via licensed sidecar; round-trip corpus with audit-clean guarantee | F10, F18, L3–L5 |
| K13 | P1 | DWT-level template support (plan template objects: layers, styles, scales, layouts) | F37, V36 |
| K14 | P1 | DWS-equivalent standards profile + automatic standards check on confirmed state | F38–F39, B13 |
| K15 | P1 | Xrefs: attach/reload/unload/list, relative paths, cycle detection, never silently bind | F86–F88, FR9 |
| K16 | P1 | Sheet sets: own XML index, multi-sheet publishing, import read-only `.dst` | F81–F85 |
| K17 | P1 | eTransmit-equivalent package (zip with all references, fonts, plot styles, manifest, checksums) | F81–F82 |
| K18 | P1 | DWF/DWFx and DGN as view/underlay references only (read) | F40–F44, F56 |
| K19 | P1 | Raster/PDF underlay objects with snap and clip, for tracing against a reference | F44–F45, F49 |
| K20 | P2 | DGN import (V7/V8) | F40 |
| K21 | P2 | DWF/DWFx export | F42–F43 |
| K22 | P2 | Georeferencing marker + CRS metadata round-trip | U25–U27 |

### 9.2 Units, coordinates, annotations

| ID | Pri | Item | Source rows |
|---|---|---|---|
| K23 | P0 | Unit declaration in plan (`mm`/`m`/inches), explicit scale object with provenance; no unitless default | U1–U9, UR1–UR2 |
| K24 | P0 | Paper-space µm ↔ model-space at declared scale; v0 1:1 paper then 1:50/1:100/1:200 | U10–U17, v0-contract |
| K25 | P0 | Exact geometry kernel (i128 orientation, intersections, areas, lengths) — no f64 sign tests | B16, v0-contract |
| K26 | P0 | Text + MTEXT with height, rotation, style, width factor; layer-based colour/lineweight | B29 |
| K27 | P0 | Blocks + attributes (define, insert, explode, edit attributes) | B25 |
| K28 | P0 | Dimensions: linear, aligned, radial, diameter, angular; editable and associative | B28, V11 |
| K29 | P0 | Hatches with boundary detection and associativity; solid + patterns | B28 |
| K30 | P1 | Layouts/viewports with viewport scale and annotation scale, per-sheet plot setup | U15–U17, F83 |
| K31 | P1 | Multileaders, tables, revision clouds | B29 |
| K32 | P1 | True colour, transparency, lineweight display/plot mapping, CTB/STB read | B24 |
| K33 | P1 | Linetype scaling model (`LTSCALE`/`PSLTSCALE`/`CELTSCALE`) matching expected dash appearance | U18–U19, V9 |
| K34 | P1 | Dynamic blocks: read, display, explode; author later | B25 |
| K35 | P2 | Parametric constraints, fields, data extraction | B37 |
| K36 | P2 | GIS coordinate system and map integration | U25–U27 |

### 9.3 Automation, platform and collaboration

| ID | Pri | Item | Source rows |
|---|---|---|---|
| K37 | P0 | Typed command API + deterministic command journal (named edits, replay, undo/redo) callable headless | A4, AR4–AR5 |
| K38 | P0 | AutoCAD-vocabulary commands and aliases for every supported operation (LINE, PLINE, TRIM, DIM, HATCH, BLOCK, PURGE, AUDIT, …) | AR1, A1 |
| K39 | P0 | `.scr` import/export (typed refusals for dialogs/unsupported prompts) | A3, AR2 |
| K40 | P0 | PROPOSED/confirmed state machine enforced everywhere; agent can only propose; printed issued sheet excludes proposed | B9–B11, B19 |
| K41 | P0 | Provenance + register line on every output (`FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed`) | B13, B19, README |
| K42 | P0 | No execution of code embedded in drawings; no AutoLISP/VBA/COM runtime; no trusted-path surface | A21–A29, AR3 |
| K43 | P0 | Local-first, no accounts, no cloud calls in the core; deterministic byte-equal outputs | CR1, README |
| K44 | P1 | Action-macro view of the journal (record, name, parameterise, replay) | A4–A5, AR5 |
| K45 | P1 | Settings as versioned plan objects (osnap mode, ortho, grid, pick tolerance, text/dim styles) with AutoCAD-recognisable names | V1–V30, VR1–VR3 |
| K46 | P1 | One-file review bundle (HTML/SVG + PDF + register JSON) replacing Shared Views/Trace for external reviewers | C8, C13, CR4 |
| K47 | P1 | Local WiFi phone relay for paper capture, origin-stamped to the sheet frame | README loop |
| K48 | P1 | Stable extension contract (entity ids, command schema, event journal) for agent and customer scripts | AR7 |
| K49 | P2 | Generated task-specific interface (plan schema → palette/panel) | VR5, B18 |
| K50 | P2 | Sandboxed AutoLISP-subset compatibility layer (pure functions only, proposed-state writes) — only if customers demand migration | A6–A12, AR3 |
| K51 | Omit | AutoLISP/VLIDE/FAS/VLX/DCL full runtime; VBA/ActiveX; .NET API; ObjectARX; JavaScript; App Store | A6–A20, B34 |
| K52 | Omit | Checkout/merge, Activity Insights cloud, Autodesk Docs/Drive connectors, licensing | C10, C14–C17, B38 |

### 9.4 Performance, reliability and experience

| ID | Pri | Item | Source rows |
|---|---|---|---|
| K53 | P0 | Open/save/undo within §6.1 targets; UI never blocked; all heavy work off-thread | PR1–PR8, P2 |
| K54 | P0 | Crash-safe journal + periodic compacted snapshots; recovery prompt listing every open plan; no "turn off backup for speed" knob | F65–F70, P9, PR6 |
| K55 | P0 | Retained GPU rendering with analytic AA; 60 fps pan/zoom at 200k segments; no GPU-certification/software-mode lottery | PR2, P3–P5 |
| K56 | P0 | Always-on spatial index; selection/picking exact and fast at scale | P13–P14, PR2 |
| K57 | P0 | One-command integrity + cleanup (audit, purge equivalents, duplicate/overlap removal) with a machine-readable report | F76–F78, P8–P12 |
| K58 | P1 | Drawing-level recovery of autosaved proposed work after crash, clearly marked PROPOSED | F66–F69 |
| K59 | P1 | Standards/design checks on confirmed state (duplicates, gaps, open polylines, mislabelled areas, uncalibrated imports) | B13, F38 |
| K60 | P1 | Memory budget: 1M entities < 1 GB resident; no per-command full-plan copy | PR1, PR6 |
| K61 | P2 | Batch/publish queue for many sheets | F81–F83 |
| K62 | Omit | 3D solids/surfaces/meshes, ACIS, point clouds, rendering, verticals, Revit-style BIM authoring | B7, B35–B36, README |

### 9.5 The ordered must-support list (to eclipse AutoCAD for 2D plans)

1. **K1–K2 — DXF (2018) read/write plus K3 R12 DXF export** (the open interchange floor).
2. **K4–K5 — PDF at scale + deterministic SVG** (paper out).
3. **K6 — honest paper/PDF/image sensing with calibration provenance** (the loop's sensor).
4. **K25 — exact 2D kernel** (i128 predicates, intersections, measurement) — the source of every number.
5. **K40–K41 — PROPOSED/confirmed states + register line** — the honesty contract.
6. **K23–K24 — declared units and scale** (no silent 1:100).
7. **K26–K29 — text, blocks+attributes, associative dimensions, associative hatches** (real plan entities).
8. **K7 + K54 — atomic saves, journal, crash recovery** (trust).
9. **K37–K39 — typed command API, AutoCAD-vocabulary commands, scripts in/out** (automation without a plugin platform).
10. **K42–K43 — no embedded code execution, local-first determinism** (security + reproducibility).
11. **K8 + K9 — entity-level diff + import manifest** (beat DWGCOMPARE).
12. **K53–K57 — speed, GPU rendering, spatial index, integrity/cleanup** (live in the loop).
13. **K11–K12 — licensed DWG sidecar** as soon as a paying pilot needs it (L13–L15).
14. **K15–K17 — xrefs, sheet sets, eTransmit package** (real offices issue sets).
15. **K30–K33 — layouts/viewports, annotation scale, leaders/tables/clouds, plot styles** (sheet craft).

**Where we exceed AutoCAD, in one line each:** paper becomes computable geometry with residuals (not ML markups painted on a Trace); every edit is a named, replayable, consequence-computed journal entry (not an undo stack); every output carries a register of what is fact, derived, estimated, proposed or not claimed (AutoCAD has no such vocabulary); and the interface, checks and diff are generated from a typed plan rather than configured by hand in CUIx, PGP and LISP.

**Where AutoCAD still wins, honestly:** 40 years of drafting edge cases, plotter/PDF fidelity, dynamic blocks, annotation scale subtleties, the LISP/.NET/ARX corpus (A31–A38), and the fact that every client already has it. The strategy in the README — encompass and bypass, do not replace — is the only one consistent with this evidence.

---

*North-star: consulted — honesty register (`PROPOSED`/`not claimed`), capability boundaries (DWG licensing, sensor calibration, what outputs claim), vocabulary (user-facing terms borrowed from AutoCAD where they help predictability), and ties between comparable options (DXF vs DWG, reflection vs replacement).*

