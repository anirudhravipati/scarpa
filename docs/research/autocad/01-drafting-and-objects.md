# AutoCAD drafting and object creation — port list for a 2D building-plan core

Research note for the Scarpa paper↔plan loop (`docs/paper-loop/README.md`, `v0-contract.md`).
It covers what AutoCAD lets a drafter *create* (commands, options, prompts, defaults), the
drafting aids that make picks exact, the UI conventions users bring with them, and the object
types Scarpa must model to read, write and round-trip real 2D building plans.

Scope: 2D creation and precision input only. Modify commands (MOVE, COPY, TRIM, OFFSET, FILLET,
PEDIT…), layers/plotting, sheets/layouts and 3D are out of scope except where they change what
a creation command emits or how a prompt behaves.

Method: Autodesk help pages (AutoCAD 2023–2027 `AutoCAD-Core`, the "Did You Know" and
"AutoCAD Foundations" onboarding sets, the Autodesk command-aliases blog and keyboard-shortcut
guide), plus one independent prompt/alias reference used only to cross-check first-prompt text.
Every claim below carries a `[S##]` tag resolved in §1. Priorities are **this research pass's
product judgement for Scarpa's 2D building-plan loop**, not an Autodesk classification.

### Priority legend

| Tag | Meaning for Scarpa |
| --- | --- |
| **P0** | First shippable drawing set / v0-core model. Without it an architect cannot draw a credible plan sheet or we cannot honour the v0 contract. |
| **P1** | Second wave. Needed for real plan sets, markup, and lossless DXF round-trip of common drawings. |
| **P2** | Fidelity, interop or convenience. Model it when encountered; authoring UI can wait. |
| **SKIP** | Out of product scope (3D, manufacturing GD&T, decorative). Where AutoCAD files may still contain it, read-fidelity or a typed refusal is noted. |

Model priority (what the document model must represent) can differ from authoring priority (when
the creation command ships); both are given where they differ.

---

## 1. Sources

Full URLs are given per row; page years (2023–2027) vary because Autodesk keeps several help
releases online and the live page for a command moves between them. All help URLs below were
checked to resolve (HTTP 200) at the time of writing; `www.autodesk.com` blog/support pages
reject scripted clients (HTTP 403) but are the canonical public pages returned by search.

### 1.1 Coordinate entry, precision aids, command-line behaviour

| ID | Source | URL |
| --- | --- | --- |
| S1 | About Coordinate Entry (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0A0135DB-3216-482B-81DD-74E6DB8CA3E3.htm |
| S2 | About Entering 2D Cartesian Coordinates (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F64F8008-E1C0-49CC-A268-A6B8C6E9B566.htm |
| S3 | About Entering 2D Polar Coordinates (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-58C1D97C-A9B3-4C3C-AC1B-95BE3DF2EDB9.htm |
| S4 | To Enter Relative 2D Polar Coordinates (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-FBC09695-4A3C-493D-8DD6-FD1EF763A9D7.htm |
| S5 | Direct Distance Entry (Command Modifier) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-BF4A06D8-2D66-427D-9460-B62A479B22B4.htm |
| S6 | About Specifying Distances, Lengths, and Angles (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-92BDE481-49D0-4AED-A6C5-0B78051EAE99.htm |
| S7 | Coordinate Entry with Dynamic Input (Did You Know, 2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-683349C0-E5C2-4E16-8846-5523E71172A9.htm |
| S8 | About Using Dynamic Input Tooltips (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3EBD4C17-F0A5-49FA-B131-4AABE2E727DB.htm |
| S9 | DYNMODE (System Variable) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-1ED138FF-2679-45C4-9C2C-332A821C9D12.htm |
| S10 | Dynamic Input Tab (Drafting Settings Dialog Box) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-38EC86CF-D96A-455F-A5DE-2CDA23C28FC4.htm |
| S11 | About the User Coordinate System (UCS) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-E658D5E7-EE5C-4A06-BF34-F71CDB363A71.htm |
| S12 | Using the UCS for 2D Drafting (Did You Know, 2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-84933E97-14E6-47C7-9F38-2A33BB47697D.htm |
| S13 | UCS (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-0BE49DA1-B323-4758-B49B-4C497D194C7A.htm |
| S14 | About Tracking Points Automatically Using Object Snaps (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-665DC37F-8C3E-414A-9369-72A13C0BE07A.htm |
| S15 | Object Snap Tracking (Did You Know, 2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-6FB309A8-2696-4383-8277-950E9E2756A8.htm |
| S16 | About Using Object Snaps (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-8F5E5431-9EFB-414E-BC6D-2C65EFB2DAC3.htm |
| S17 | OSNAP (Command) (2026) | https://help.autodesk.com/view/ACD/2026/ENU?guid=GUID-CF5780AD-D1AB-4526-9608-83D7952749E7 |
| S18 | OSMODE (System Variable) (2027) | https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-DD9B3216-A533-4D47-95D8-7585F738FD75.htm |
| S19 | Object Snap Tab (Drafting Settings Dialog Box) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-50383F73-4F23-4F70-B4FC-52D5748D80AF.htm |
| S20 | About Orthogonal Locking (Ortho Mode) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-C3B5D7B3-8057-4D8B-A3A2-0F5F0778BF37.htm |
| S21 | ORTHO (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-128AC5D7-72B0-498F-958D-7F619A73EC5F.htm |
| S22 | About Polar Tracking and PolarSnap (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-7EC3C63D-EA4E-4E65-A676-C3A3627E3F19.htm |
| S23 | POLARMODE (System Variable) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D91628CC-9975-4DBF-8D02-10B23A6F3ED5.htm |
| S24 | POLARANG (System Variable) (2027) | https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-0CF67F9E-F953-43D6-9227-0D56E0E693ED.htm |
| S25 | Polar Tracking Tab (Drafting Settings Dialog Box) (2024) | https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-Core/files/GUID-D7CBB7B0-9140-4C53-88EF-08EAA09FA9D7.htm |
| S26 | About Adjusting the Grid and Grid Snap (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-FEA6BC6E-D81E-4AD2-BD4C-70078C57709A.htm |
| S27 | GRID (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-7EC38AD6-FA34-4115-9E1C-6F13E1BA033D.htm |
| S28 | SNAP (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F47F4AAF-4859-45D4-846C-3742268834A9.htm |
| S29 | Snap and Grid Tab (Drafting Settings Dialog Box) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-66D637C9-6C47-420C-ADD1-83B64C73217A.htm |
| S30 | LWEIGHT (Command) (2026) | http://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DFDA9EE3-D303-44AE-973F-1AA57A9BB06E.htm |
| S31 | Lineweight (Status Bar Button) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-51D375D8-AA3D-4AA7-ADC4-1DCCC5BF6D12.htm |
| S32 | AutoCAD Keyboard Commands and Shortcuts Guide (Autodesk) | https://www.autodesk.com/shortcuts/autocad |
| S33 | Nothing to Hide: AutoCAD Command Aliases (Autodesk blog) | https://www.autodesk.com/blogs/autocad/autocad-command-aliases |
| S34 | AutoCAD commands list, with aliases and prompts (MellowCAD, third-party) | https://mellowcad.com/docs/commands |
| S35 | AutoCAD Foundations 6: Create Objects with Precision and Accuracy (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN6.html |
| S36 | AutoCAD Foundations 5: Create Basic 2D Objects (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN5.html |
| S37 | To Work With Entering Commands (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-945C8F74-064C-4EA6-99E1-232E6003CE27.htm |
| S38 | About Entering Commands in the Command Window (2027) | https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-BB0C3E79-66AF-4557-9140-D31B4CF3C9CF.htm |
| S39 | AutoCAD Foundations 4: Start Working with Commands (2026) | https://help.autodesk.com/view/ACD/2026/ENU/index.html?guid=ACD_FOUNDATIONS_MAIN4 |
| S40 | How to select options of a command in the AutoCAD command line (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-select-options-of-a-command-in-AutoCAD-command-line.html |
| S41 | How to Use AutoCAD Commands: AutoCAD Foundations (Autodesk blog) | https://www.autodesk.com/blogs/autocad/how-to-use-autocad-commands |

### 1.2 Creation commands

| ID | Source | URL |
| --- | --- | --- |
| S50 | LINE (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E8C1190C-A26C-484C-ADDD-DDF81666F69F.htm |
| S51 | PLINE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-11883C70-6435-4F80-8FB4-F6E933B8FD94.htm |
| S52 | To Draw Polylines (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-ACC319C8-34EA-4D9D-981E-B69B7B187400.htm |
| S53 | PLINETYPE (System Variable) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F6027128-2707-4BBE-A0A4-C757435D4874.htm |
| S54 | 3DPOLY (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-10E0EDAB-BF4C-442C-93DA-E516F6DEAA7B.htm |
| S55 | ARC (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-30ECFD30-A1D6-4D60-9DD1-B487603F6772.htm |
| S56 | About Arcs (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C78378FD-4704-4D0A-9D86-82FCBB118097.htm |
| S57 | To Work With Arcs (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-0B1DFB99-1508-4210-8C8A-333E94DF1E4A.htm |
| S58 | CIRCLE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-C60B6D5D-AAEB-420F-917F-6E6B47E92F48.htm |
| S59 | To Work With Circles (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3FCEA129-CB34-48E6-B3A2-36ADE2D3B584.htm |
| S60 | RECTANG (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-188B2DDA-6CD8-4D37-BF26-E6CF27C34C75.htm |
| S61 | POLYGON (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E5CD464D-C0DC-4464-BFDF-50C4ABEC8B91.htm |
| S62 | ELLIPSE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-45F9C588-2BA9-414D-8AFD-FB6B448BF273.htm |
| S63 | About Splines (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-58316136-30EB-499C-ACAD-31D0C653B2B2.htm |
| S64 | To Work With Splines (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2ED701EF-4089-47CF-BEEC-F08DC31B27C2.htm |
| S65 | DONUT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-46C0F9F2-6112-415C-AB2C-29EEE5984A6F.htm |
| S66 | To Create a Donut (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E0C0969D-A98C-43C7-A737-EA389F574FC7.htm |
| S67 | POINT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3F5861A1-9A63-42A6-8F12-3395771BAA6D.htm |
| S68 | XLINE (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-40650DCE-E8CA-483C-8E25-7FA9AB6992C1.htm |
| S69 | RAY (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-A7A32623-24A4-453C-B3DD-877A6E4D6216.htm |
| S70 | MLINE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-A6839A41-0D81-44F2-953A-220307F9380A.htm |
| S71 | To Draw a Multiline (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-FA4E9834-041E-4C5A-960D-1A28DDA3864B.htm |
| S72 | HATCH (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-27C104F2-B687-4025-B50B-A58E37329832.htm |
| S73 | -HATCH (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-410ECEBF-7CC2-4000-A45E-18F1F6BEE423.htm |
| S74 | GRADIENT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1AE69094-DFEF-4361-9B1D-E3F5448CCB02.htm |
| S75 | BOUNDARY (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5072D0D0-5DB7-4649-8B2F-1FD5A3FA3643.htm |
| S76 | REGION (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-ADD055CD-D351-424C-91F0-B8E5526B106C.htm |
| S77 | WIPEOUT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-4AD79F4F-A759-4310-A62D-4792FAA7B0EA.htm |
| S78 | REVCLOUD (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-7BC6D4B1-5279-4B5F-90E0-AC87DA861E78.htm |
| S79 | About Revision Clouds (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-823393E9-7CDA-41FC-A55D-51B0535D8D52.htm |
| S80 | HELIX (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C6FE985E-8978-4D11-8490-D81CFB323CDD.htm |
| S81 | TEXT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D1C664DD-63D9-467E-8EC1-2F5A1777A924.htm |
| S82 | MTEXT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E6BCE05D-B9E3-4875-BBBC-29134EA6FD51.htm |
| S83 | -MTEXT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F94BE932-DA31-437E-9610-27F46ACD5711.htm |
| S84 | STYLE (Command) (2026) | https://help.autodesk.com/view/ACD/2026/ENU/index.html?guid=GUID-F8EA1280-BF0E-4674-ABCF-EEA0D41752D6 |
| S85 | -STYLE (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-0496BC60-0D07-4982-A395-B83E39EA5CF4.htm |
| S86 | TABLE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-367470A6-6E6E-4181-9E53-9B0EC88F50DC.htm |
| S87 | -TABLE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B958B73F-E812-41DC-8AA3-074A1E125BF4.htm |
| S88 | FIELD (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-742C92C3-1284-4722-B650-C46F9191C701.htm |
| S89 | GROUP (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-23E1D601-0814-46A4-BC1D-02162957BF7B.htm |
| S90 | -GROUP (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2AED1AD1-95C7-4445-9975-4632D809B53C.htm |
| S91 | MEASURE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-212933E8-BC53-4872-A3DC-32C48DE1B2D0.htm |
| S92 | DIVIDE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-3427CA9F-831C-4B53-A903-49EB6378335C.htm |
| S93 | About Specifying Equal Intervals on Objects (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6157F6AB-2D6A-4991-987C-00AD46290CE8.htm |

### 1.3 Dimensions, annotation, blocks and attributes

| ID | Source | URL |
| --- | --- | --- |
| S100 | DIMLINEAR (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-E908848F-4621-43D2-B377-FD3FBC2B8848.htm |
| S101 | DIMALIGNED (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D7C05A85-8985-4576-B22C-5A795DD5B179.htm |
| S102 | DIMANGULAR (Command) (2023) | https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-6AB63ECB-BBCB-4D0F-B7BE-1674349A1FF9.htm |
| S103 | DIMARC (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-280C95BF-1CD6-451C-8093-C70ECBF8D7E7.htm |
| S104 | DIMORDINATE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-7F5C4A2C-117A-486B-A26E-6F8AC2BD9D8A.htm |
| S105 | DIMRADIUS (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-99EED401-D7DF-4CF3-95ED-BBD107A13855.htm |
| S106 | DIMDIAMETER (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2E64616D-5C96-46A6-BDA2-9782F9036BE3.htm |
| S107 | DIMJOGGED (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-3FC7CFBD-DAAC-48E0-8C4E-1DC795A34D12.htm |
| S108 | DIMBASELINE (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-19EA3161-D4A0-4280-9707-0A003C5B8A90.htm |
| S109 | DIMCONTINUE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-27CF5248-EECB-4F5E-9A25-39ED399EA1EC.htm |
| S110 | DIMSPACE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-18DF8B02-3E43-4531-ACE0-75FA7161F209.htm |
| S111 | DIMBREAK (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-926915C5-C398-46C6-A5D8-16F0D5791760.htm |
| S112 | DIMEDIT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-4C422870-32A1-457B-8D1E-BD4AF7967FF1.htm |
| S113 | DIMTEDIT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B70E17BC-E284-4FD3-9F3D-A9F18C022BDE.htm |
| S114 | DIMSTYLE (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-39D6E54F-E12F-46A4-9DD1-68D9357289E4.htm |
| S115 | -DIMSTYLE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-61AD7FCE-E7C5-401E-BAA4-3059F914FAD9.htm |
| S116 | QDIM (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-1FB628B7-C2AF-4B6D-B83E-20ADDD70614D.htm |
| S117 | MLEADER (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-764DA12B-1280-4D1A-8673-F9F8A136CB83.htm |
| S118 | Multileader Style Manager (MLEADERSTYLE) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-C4202790-AA18-4516-862D-110FE6A5E43B.htm |
| S119 | LEADER (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-BC466DEE-ACD8-419A-B017-AB3065336AD7.htm |
| S120 | TOLERANCE (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F83AC6CE-B180-458F-BB88-6EEF424F99C4.htm |
| S121 | DIMLFAC (System Variable) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B6063785-B199-4A9A-8BD7-2108EB0AB7ED.htm |
| S125 | BLOCK (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B03434BE-0F68-4E31-BA8D-640EEC1D7FC9.htm |
| S126 | -BLOCK (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-816B2D9C-F518-4E8B-971F-08E0E43006E7.htm |
| S127 | Block Definition Dialog Box (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-03B61417-F040-4EB0-AFEA-B229AD303D91.htm |
| S128 | About Defining Blocks (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-F81D7F1E-1F0A-45AD-AC7E-891A85A0033A.htm |
| S129 | INSERT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B840AB4A-91E2-4FEC-900A-33E40D1E1925.htm |
| S130 | ATTDEF (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-19B6B720-B40B-42B6-A521-888C1A383F34.htm |
| S131 | -ATTDEF (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-5C99524B-B5BB-4067-AE18-BD3575F29DBF.htm |
| S132 | ATTEDIT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-AB03D5EE-6B27-492A-8147-671D0F536CB5.htm |
| S133 | -ATTEDIT (Command) (2026) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B1B9504C-A75A-4CF4-8D12-C193C1D9CDD0.htm |
| S134 | EATTEDIT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-5878AFFC-100D-4D6E-BFA2-A08BF68A11B1.htm |
| S135 | Enhanced Attribute Editor (EATTEDIT) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-414DC467-291B-4A52-A70D-1165CDEA8B39.htm |
| S136 | BATTMAN (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-40613EEB-3049-4B39-AD1D-457146EEE0CB.htm |
| S137 | BEDIT (Command) (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-D57D4195-72FC-4FA5-B9F4-E021291D808C.htm |
| S138 | Commands for Block Attributes (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-61A6871E-E74F-4959-8281-934C77D1EBF4.htm |
| S139 | Block Attribute Manager vs Enhanced Attribute Editor (Autodesk Support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Difference-between-Block-Attribute-Manager-and-Enhanced-Attribute-Editor.html |

---

## 2. Coordinate entry and coordinate systems

AutoCAD's 2D plane is the XY work plane; a point is entered by picking, by coordinates, or by
direct distance. **0° is +X (east) and angles increase counter-clockwise** unless the drawing's
angle settings say otherwise. Absolute coordinates are measured from the current UCS origin, not
from the WCS, unless prefixed `*`. [S1][S3][S4][S11]

| # | Mechanism | Syntax / trigger | Behaviour | P | Src |
| --- | --- | --- | --- | --- | --- |
| 1 | Absolute Cartesian | `X,Y` (e.g. `1200,450`) | Point measured from current UCS origin; Z omitted = current elevation. | P0 | S1, S2 |
| 2 | Relative Cartesian | `@dX,dY` | Offset from the last point entered (e.g. `@3000,0`). | P0 | S2 |
| 3 | Absolute polar | `dist<angle` (e.g. `5000<30`) | Distance from UCS origin at angle from +X axis; absolute polar is the least-used form. | P2 | S1, S3 |
| 4 | Relative polar | `@dist<angle` (e.g. `@5000<90`) | Distance and angle from the previous point. | P0 | S3, S4 |
| 5 | WCS-prefixed entry | `@*dist<angle` or `*X,Y` | With dynamic input on, `*` prefix forces WCS coordinates instead of UCS; dynamic input off uses UCS by default. | P2 | S4 |
| 6 | Absolute override in tooltip | `#X,Y` | In a dynamic input field, `#` forces an absolute coordinate rather than relative. | P1 | S7 |
| 7 | Direct distance entry (DDE) | Move cursor to show direction, type distance, Enter | Places the next point that distance along the cursor direction; direction is constrained by ORTHO, POLAR or snap tracking. Works at any point prompt. | P0 | S5, S6, S35 |
| 8 | Dynamic input tooltip | F12 / DYNMODE | Prompt and value fields appear next to the crosshair; type value, `Tab` moves to and locks the next field; `Enter` in the first field interprets the value as direct distance entry. | P1 | S1, S7, S8 |
| 9 | DYNMODE values | System variable | 0 = all off; 1 = pointer input; 2 = dimension input; 3 = pointer + dimension input (default); negative = stored but off. | P1 | S9, S10 |
| 10 | Angle and unit formats | UNITS command | Coordinates accepted in scientific, decimal, engineering, architectural and fractional notation; angles in decimal degrees, grads, radians, surveyor's units or degrees/minutes/seconds. | P2 | S1 |
| 11 | UCS (user coordinate system) | `UCS` command | Movable origin + XY work plane + axis directions; every "absolute" coordinate and every ORTHO/POLAR angle is relative to the current UCS. | P1 (model P2) | S11, S12 |
| 12 | WCS (world coordinate system) | Fixed reference | Unmoving reference frame; `*` prefix addresses it directly. For Scarpa this is the natural world/paper frame standing behind any UCS. | P0 (concept) | S4, S11 |
| 13 | UCS in 2D | `UCS` options | 2D-relevant options: World (reset to WCS), move origin (pick new origin), rotate about Z (or `Object`/`View`/`3point`); `Previous` restores the last UCS; `Named`/`UCSMAN` manage saved UCSs. Rotating the UCS rotates the drawing grid and ORTHO/POLAR axes with it. | P2 | S12, S13 |
| 14 | UCS icon and named UCS | UCSICON / UCSMAN | Icon shows origin and orientation of current UCS; named UCS records are saved in the drawing. | P2 | S12, S13 |
| 15 | Dynamic UCS | F6 | Temporarily aligns the XY plane with a 3D face; 3D-only. | SKIP | S32 |
| 16 | Coordinate readout | Status bar | Current cursor coordinates are shown on the status bar (UCS coordinates). | P2 | S1 |
| 17 | Distance/angle inquiry | `DIST` (alias `DI`) | Measures distance and angle between two picked points without creating geometry; the check a drafter runs against coordinate entry. | P1 | S33 |

**Notes for Scarpa.** (a) `v0-contract.md` uses integer micrometres, +Y up, CCW-positive
millidegrees — the same convention as AutoCAD's default XY plane with 0° on +X, so conversion is
a scale change only. (b) Our first precision model can be UCS-free: treat the v0 paper/world
frame as the WCS and accept only absolute, relative Cartesian, relative polar and direct-distance
entry. (c) Direct distance entry depends on a *direction sensor* (cursor position); in a
command-line or API-only surface it must be expressed as an explicit relative coordinate
(`@dist<angle`) or as "along last direction".

---

## 3. Drafting aids (precision and on-screen feedback)

AutoCAD's drafting aids are **mode toggles on the status bar** (also function keys and system
variables), configured together in the **DSETTINGS / Drafting Settings** dialog (tabs: Snap and
Grid, Polar Tracking, Object Snap, 3D Object Snap, Dynamic Input, Quick Properties).
[S19][S25][S29][S10][S32]

### 3.1 Aids, toggles and variables

| # | Aid | Command / variable | Toggle (key, UI) | Behaviour | P | Src |
| --- | --- | --- | --- | --- | --- | --- |
| 18 | GRID | `GRID`, GRIDMODE, GRIDUNIT | F7; status-bar Grid | Displays a rectangular grid pattern (lines or dots) over the XY plane to aid visual scale; not geometry, not plotted. | P2 | S26, S27, S32 |
| 19 | SNAP (grid snap) | `SNAP` (alias `SN`), SNAPMODE, SNAPUNIT | F9; status-bar Snap | Restricts the crosshair to rectangular intervals; "grid snap" and "snap" are used interchangeably. Independent of GRID but usually on together. | P2 | S26, S28, S29, S32 |
| 20 | ORTHO | `ORTHO`, ORTHOMODE | F8; status-bar Ortho | While specifying points with the pointing device, cursor movement is restricted to horizontal and vertical (parallel/perpendicular to UCS axes). | P0 | S20, S21, S32, S35 |
| 21 | POLAR (polar tracking) | `POLARANG`, `POLARMODE`, AUTOSNAP | F10; status-bar Polar Tracking | Displays temporary alignment paths at a polar angle increment; cursor locks to nearest increment (0/90/180/270 plus increment) and a distance can be typed. POLARANG accepts 90, 45, 30, 22.5, 18, 15, 10, 5 (initial 90). POLARMODE selects absolute (UCS) vs relative-to-object angles and tracking behaviours. PolarSnap restricts movement to increments along the polar angle. | P1 | S22, S23, S24, S25, S32 |
| 22 | OSNAP (running object snaps) | `OSNAP` (alias `OS`), OSMODE bitmask | F3; status-bar Object Snap | Selected snap modes run automatically at every point prompt until toggled off. OSMODE stores the set as a sum of mode bit values. | P0 | S16, S17, S18, S32 |
| 23 | AutoSnap feedback | (part of OSNAP) | — | Hovering near a snap location shows a marker and tooltip naming the active snap (magnet pull to the snap point). | P1 | S16, S19 |
| 24 | Temporary snap override | Type the mode name at a point prompt, or Shift+right-click → Object Snap menu | one pick | Applies the named snap to the next point only, regardless of running modes; object snaps work only when a point is being prompted. | P1 | S16 |
| 25 | OTRACK (object snap tracking) | Object Snap Tracking button; AUTOSNAP | F11; status-bar Object Snap Tracking | Uses acquired object-snap points (shown with a small `+`) to project horizontal, vertical or polar alignment paths; the intersection of two paths is a precise pick without existing geometry. Works together with object snaps. | P2 | S14, S15, S32 |
| 26 | AutoTrack | (umbrella term) | — | Autodesk's name for polar tracking + object snap tracking combined: temporary alignment paths at angles or in relation to other objects. | P2 | S14 |
| 27 | DYN (dynamic input) | `DYNMODE`, F12 | F12; status-bar Dynamic Input | Command interface near the cursor: tooltips with prompt, numeric fields, option list and live preview (length/angle). | P1 | S8, S9, S10, S32 |
| 28 | LWT (lineweight display) | `LWEIGHT` (LW), LWDISPLAY | status-bar Lineweight button | Toggles on-screen display of assigned lineweights. In model space, weight 0 draws one pixel and other weights draw proportionally (display does not change with zoom); plots use the true plotted weight. | P1 | S30, S31 |
| 29 | DSETTINGS | `DSETTINGS` (alias `DS`) | Drafting Settings dialog | Single dialog for grid, snap, polar tracking, object snap modes, object snap tracking, dynamic input and Quick Properties. | P1 | S19, S25, S29, S10 |
| 30 | Selection cycling, Quick Properties, Isoplane, 3D object snap (F4) | — | — | Not drafting aids for 2D plan creation. | SKIP | S32 |

### 3.2 The object snap modes

All fifteen modes below plus `NONe` come from the OSNAP command description and the Object Snap
tab of Drafting Settings. [S17][S19][S16] Mode names are typed in upper-case letters as shown
(short form) or as the full word at a point prompt for a one-off override. [S16][S17]

| # | Mode | Keyword | Snaps to | P | Src |
| --- | --- | --- | --- | --- | --- |
| 31 | Endpoint | `END` | Closest endpoint or corner of a geometric object (line, arc, polyline segment, etc.). | P0 | S17 |
| 32 | Midpoint | `MID` | Midpoint of a geometric object (line, arc, polyline segment). | P0 | S17 |
| 33 | Center | `CEN` | Center of an arc, circle, ellipse or elliptical arc. | P0 | S17 |
| 34 | Geometric Center | `GCE` | Centroid of any closed polyline or spline. | P2 | S17 |
| 35 | Node | `NOD` | A point object, a dimension definition point, or a dimension text origin. | P1 | S17 |
| 36 | Quadrant | `QUA` | Quadrant point (0/90/180/270°) of an arc, circle, ellipse or elliptical arc. | P1 | S17 |
| 37 | Intersection | `INT` | Intersection of two geometric objects. | P0 | S17 |
| 38 | Extension | `EXT` | A point on a temporary extension line or arc projected from an object's endpoint after hovering it. | P1 | S17 |
| 39 | Insertion | `INS` | Insertion point of an attribute, block or text object. | P0 | S17 |
| 40 | Perpendicular | `PER` | Point perpendicular to the selected object (from the previous point). | P0 | S17 |
| 41 | Tangent | `TAN` | Tangent point on an arc, circle, ellipse, elliptical arc, polyline arc or spline. | P2 | S17 |
| 42 | Nearest | `NEA` | Nearest point on an object (arc, circle, ellipse, line, point, polyline, ray, spline, xline). | P1 | S17 |
| 43 | Apparent intersection | `APP` | Visual intersection of two objects that do not intersect in 3D but appear to intersect in the current view. In a 2D plan this is largely redundant with `INT`. | P2 | S17 |
| 44 | Parallel | `PAR` | Constrains a new line, polyline segment, ray or xline parallel to an existing linear object identified by hovering. | P2 | S17 |
| 45 | None | `NON` | Turns object snap off for the next pick (the universal "don't snap here" override). | P0 | S17 |

**Notes for Scarpa.** Snap candidates already exist in the `exact2d.blood` contract ("snap
candidates"); this list fixes the vocabulary and semantics to implement there. `insertion`,
`node` and `geometric center` require block/text/point/closed-polyline entities in the model;
`apparent intersection` and `parallel` can wait. `PER`/`TAN` are one-cursor-point-plus-one-object
picks (two-step snaps), unlike the single-object snaps.

### 3.3 Function-key map for the drafting toggles

| # | Key | Toggles | In scope | Src |
| --- | --- | --- | --- | --- |
| 46 | F1 | Help | — | S32 |
| 47 | F2 | Text window | P2 | S32 |
| 48 | F3 | Object snap mode (OSNAP) | P0 | S32 |
| 49 | F4 | 3D object snap | SKIP | S32 |
| 50 | F5 | Isoplane | SKIP | S32 |
| 51 | F6 | Dynamic UCS | SKIP | S32 |
| 52 | F7 | Grid mode | P2 | S32 |
| 53 | F8 | Ortho mode | P0 | S32 |
| 54 | F9 | Snap mode | P2 | S32 |
| 55 | F10 | Polar mode | P1 | S32 |
| 56 | F11 | Object snap tracking (OTRACK) | P2 | S32 |
| 57 | F12 | Dynamic input (DYN) | P1 | S32 |
| 58 | Esc / Ctrl+[ | Cancel current command | P0 | S32 |
| 59 | Ctrl+Z / Ctrl+Y | Undo / redo | P0 | S32 |
| 60 | Ctrl+9 | Show/hide Command Line window | P1 | S32 |

---

## 4. Object creation commands

Notation in "Key prompts" cells: prompts are quoted as AutoCAD prints them; `[...]` lists option
keywords; upper-case letters inside a keyword are the letters a user can type (e.g. `Arc` → `A`);
`<...>` is the default accepted with Enter. **UI** names the default Drafting & Annotation
workspace (Home / Annotate / Insert tabs); ribbon layouts move between releases, so the command
name and alias are authoritative. [S33][S34][S40]

### 4.1 Linear and polyline objects

| # | Command | Alias(es) | What it creates / behaviour | Key prompts and options | UI location | P | Src |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 61 | LINE | `L` | Chain of **independent** line segments; each segment is its own LINE entity. Enter ends; `C` closes back to first point; `U` undoes the last segment. Enter at the first prompt starts from the last line/arc endpoint (continuation). | `Specify first point:` → `Specify next point or [Undo]:` → `Specify next point or [Close/Undo]:` | Home ▸ Draw ▸ Line | P0 | S50, S33, S34 |
| 62 | PLINE | `PL` | **One** 2D polyline object (LWPOLYLINE with PLINETYPE=2, the default) of straight and arc segments; optional width/halfwidth; arc segments stored as per-vertex bulges; Enter at start continues from last polyline/line/arc endpoint. Ctrl toggles arc direction while dragging. | `Specify start point:` → `Specify next point or [Arc/Halfwidth/Length/Undo/Width]:`; Arc mode: `[Angle/CEnter/CLose/Direction/Halfwidth/Line/Radius/Second pt/Undo/Width]`. Common: `Close`, `Halfwidth`, `Width`, `Undo`. Line-only: `Arc`, `Length`. Arc-only: `Angle`, `CEnter` (type `ce`; `cen` is the center snap), `Direction`, `Line`, `Radius`, `Second pt`. | Home ▸ Draw ▸ Polyline | P0 | S51, S52, S53 |
| 63 | 3DPOLY | `3P` | 3D polyline: straight segments only, vertices in 3D, no arcs or width. Not a 2D plan entity. | `Specify start point of polyline:` → next points `[Close/Undo]` | Command line; 3D workspaces | SKIP | S54, S34 |
| 64 | XLINE | `XL` | Construction line of infinite length through a point; not a finite segment; used as reference/trim boundary/axis. Not plotted in normal practice (still a real entity). | `Specify a point or [Hor/Ver/Ang/Bisect/Offset]:` → `Specify through point:`. `Ang` takes angle or `Reference`; `Offset` takes distance or `Through`. | Home ▸ Draw ▸ Construction Line (expanded Draw panel) | P1 | S68, S34 |
| 65 | RAY | none by default | Semi-infinite line starting at a point and extending to infinity through another point; multiple rays share the start point. | `Specify start point:` → `Specify through point:` (repeats) | Command line; expanded Draw panel | P2 | S69 |
| 66 | MLINE | `ML` | Multiple parallel lines as one MLINE object driven by a multiline style (MLSTYLE): offsets per element. Shortcut for walls-as-double-lines, but editing and interop are poor; explodes to separate lines. | `Specify start point or [Justification/Scale/STyle]:` → `Specify next point or [Undo]:` → `[Close/Undo]`. Justification: Top / Zero / Bottom; Scale scales overall width; Style picks an MLSTYLE (or `?` to list). | Command line; classic Draw toolbar | P2 | S70, S71, S33 |
| 67 | RECTANG | `REC` (also `RECTANGLE`) | **Closed rectangular LWPOLYLINE** from two diagonally opposite corners; optional chamfer/fillet corners, width, rotation, area or dimension-driven sizing. | `Specify first corner point or [Chamfer/Elevation/Fillet/Thickness/Width]:` → `Specify other corner point or [Area/Dimensions/Rotation]:`; heading `Current settings: Rotation = 0`. | Home ▸ Draw ▸ Rectangle ▸ Rectangle | P0 | S60, S34 |
| 68 | POLYGON | `POL` | Equilateral **closed LWPOLYLINE** with 3–1024 sides, inscribed in or circumscribed about a circle, or defined by one edge. | `Enter number of sides <4>:` → `Specify center of polygon or [Edge]:` → `Enter an option [Inscribed in circle/Circumscribed about circle] <I>:` → `Specify radius of circle:` | Home ▸ Draw ▸ Rectangle ▸ Polygon | P2 | S61, S36, S34 |
| 69 | DONUT | `DO` | Filled circle or wide ring: actually a **closed wide LWPOLYLINE of two arc segments** (not a CIRCLE entity). Inner diameter 0 gives a filled dot; FILLMODE controls whether it is filled on screen. | `Specify inside diameter of donut <0.5000>:` → `Specify outside diameter of donut <1.0000>:` → `Specify center of donut or <exit>:` | Home ▸ Draw ▸ Rectangle ▸ Donut | P2 | S65, S66 |

### 4.2 Curved objects

#### ARC — command and the 11 construction methods

ARC (`A`) creates an ARC entity. Arcs are drawn **counter-clockwise by default**; hold Ctrl
while dragging to draw clockwise (and a negative angle/length/radius selects clockwise or the
major arc as noted). Pressing Enter at the first prompt creates an arc **tangent** to the last
line, arc or polyline drawn. The command-line options are `Start point` and `Center`, then
`End`-family options (`Angle`, `Direction`, `Radius`), and `Angle`/`chord Length` after a center
and start. [S55][S56][S57]

| # | Method (Arc drop-down / ribbon name) | Inputs | Command-line path and prompt keywords | Geometric note | P | Src |
| --- | --- | --- | --- | --- | --- | --- |
| 70 | ARC (command) | — | `Specify start point of arc or [Center]:` | Creates ARC; CCW default; Ctrl = CW; Enter = tangent continuation. | P0 | S55, S56 |
| 71 | 1. 3-Point | start, second point on arc, end | start → `Specify second point of arc or [Center/End]:` → `Specify end point of arc:` | Default method; direction (CW/CCW) is determined by the point order. | P0 | S55, S56, S57 |
| 72 | 2. Start, Center, End | start, center, end | start → `Center` → `Specify center point of arc:` → `Specify end point of arc or [Angle/chord Length]:` pick end | Radius = distance(start, center); endpoint lies on the ray from center through the picked third point (it need not lie on the arc). | P0 | S55, S57 |
| 73 | 3. Start, Center, Angle | start, center, included angle | start → `Center` → center → `Angle` → `Specify included angle:` | CCW from start; negative angle = clockwise. | P1 | S55, S57 |
| 74 | 4. Start, Center, Length | start, center, chord length | start → `Center` → center → `Length` → `Specify length of chord:` | Positive chord = minor arc CCW; negative = major arc CCW. | P2 | S55, S57 |
| 75 | 5. Start, End, Angle | start, end, included angle | start → `End` → `Specify end point of arc or [Angle/Direction/Radius]:` → `Angle` → `Specify included angle:` | Positive = CCW; negative = clockwise. | P1 | S55, S57 |
| 76 | 6. Start, End, Direction | start, end, tangent direction at start | start → `End` → end → `Direction` → `Specify tangent direction for the start point of arc:` | Any arc (major or minor, either direction) tangent to the given direction at the start. | P2 | S55, S57 |
| 77 | 7. Start, End, Radius | start, end, radius | start → `End` → end → `Radius` → `Specify radius of arc:` | Positive = minor arc CCW; negative = major arc CCW. | P0 | S55, S57 |
| 78 | 8. Center, Start, End | center, start, end | first prompt `Center` → `Specify center point of arc:` → `Specify start point of arc:` → end | CCW from start to the ray center→end; same geometry as method 2 with pick order reversed. | P0 | S55, S57 |
| 79 | 9. Center, Start, Angle | center, start, included angle | `Center` → center → start → `Angle` | CCW from start by included angle; negative = clockwise. | P2 | S55, S57 |
| 80 | 10. Center, Start, Length | center, start, chord length | `Center` → center → start → `Length` (chord) | Positive = minor arc, negative = major arc. | P2 | S55, S57 |
| 81 | 11. Continue (tangent) | endpoint of the tangent arc | `Enter` at first prompt (or ribbon Arc ▸ Continue) → `Specify end point of arc:` | New arc is tangent to the last line, arc or polyline drawn. | P0 | S55, S56, S57 |

Implementation subset: methods 1, 2, 7, 8 and 11 cover door swings, rounded corners and tangent
chains; method 5 is cheap once angle-from-chord math exists. A 2D arc in the model is always
safely normalised to (center, radius, start angle, sweep CCW), which is exactly the
`scarpa.sensed/1` arc shape (`center_um`, `radius_um`, `start_mdeg`, `sweep_mdeg`).

#### CIRCLE, ELLIPSE, SPLINE, HELIX, REVCLOUD

| # | Command | Alias(es) | What it creates / behaviour | Key prompts and options | UI location | P | Src |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 82 | CIRCLE (command) | `C` | Creates a CIRCLE entity. Default is center + radius; the radius prompt keeps the last radius (CIRCLERAD) as default. | `Specify center point for circle or [3P/2P/Ttr (tan tan radius)]:` → `Specify radius of circle or [Diameter]:` | Home ▸ Draw ▸ Circle ▸ … | P0 | S58, S34 |
| 83 | CIRCLE: Center, Radius | — | Center point + radius value or point. | center → radius | Circle drop-down | P0 | S58 |
| 84 | CIRCLE: Center, Diameter | — | Center point + diameter value, or a second point whose distance is the diameter. | center → `Diameter` → diameter / second point | Circle drop-down | P1 | S58 |
| 85 | CIRCLE: 2P | — | Circle whose diameter is the segment between two picked endpoints. | `2P` → `Specify first end point of circle's diameter:` → second point | Circle drop-down | P1 | S58 |
| 86 | CIRCLE: 3P | — | Circle through three points on the circumference (circumcircle). | `3P` → three points | Circle drop-down | P1 | S58 |
| 87 | CIRCLE: TTR (Tan, Tan, Radius) | — | Circle of a given radius tangent to two selected objects; if several fit, AutoCAD picks the one whose tangent points are nearest the picks. Snap mode `TAN` is switched on for the picks. | `Ttr` → pick first object → pick second object → `Specify radius of circle:` | Circle drop-down ▸ Tan, Tan, Radius | P2 | S58, S59 |
| 88 | CIRCLE: Tan, Tan, Tan | — | Circle tangent to three selected objects. Available from the ribbon drop-down; at the command line achieved with `3P` and three `TAN` snap overrides. | pick three tangent objects | Circle drop-down ▸ Tan, Tan, Tan | P2 | S58 |
| 89 | ELLIPSE | `EL` | Full ellipse or elliptical arc. First two picks set one axis (endpoints); the third sets the distance from the center to the other axis (half-length, not the full axis). `Rotation` defines the minor/major ratio by rotating a circle about the first axis (0–89.4°). | `Specify axis endpoint of ellipse or [Arc/Center]:` → `Specify other endpoint of axis:` → `Specify distance to other axis or [Rotation]:`; `Center` starts from the center; `Arc` adds start/end angles (or parameter). | Home ▸ Draw ▸ Ellipse ▸ Axis, End / Center / Elliptical Arc | P2 | S62, S34 |
| 90 | SPLINE | `SPL` | Smooth curve passing through or near points. **Fit** method: degree-3 (cubic) B-spline through fit points; tolerance > 0 lets the curve pass near them; optional start/end tangency. **CV** method: control vertices with a degree (parabolic = degree 2 with 3 CVs; cubic = 4 CVs like a Bézier). `Object` converts a spline-fit polyline to a spline. | `Specify first point or [Method/Knots/Object]:`; Fit: `Enter next point or [start Tangency/toLerance]:` … `[end Tangency/toLerance/Undo/Close]`; CV: `[Method/Degree/Object]` then `[Close/Undo]`. Knots: Chord / Square root / Uniform. | Home ▸ Draw ▸ Spline | P2 | S63, S64, S34 |
| 91 | HELIX | none by default | Open 2D spiral or 3D spring; defined by center, base radius, top radius, height/turns (3D) or turns (2D spiral). Mainly a sweep path for 3D. | `Center point of base` → `Base radius` → top radius or Enter (= base radius) → height | Home ▸ Draw ▸ Helix (expanded) | SKIP | S80 |
| 92 | REVCLOUD | none by default (commonly user-aliased, e.g. `RV`) | Revision cloud: a **closed polyline of sequential arcs** (LWPOLYLINE with bulges) used to flag reviewed/changed areas; can also convert an existing closed object to a cloud. First cloud in a drawing auto-sizes arcs from the viewport diagonal. | `Specify first corner point or [Arc length/Object/Rectangular/Polygonal/Freehand/Style/Modify]:`; `Arc length` sets approximate chord length per arc; `Style` Normal or Calligraphy; `Reverse direction` flips arc direction. | Home ▸ Draw ▸ Revision Cloud ▸ Rectangular / Polygonal / Freehand | P1 | S78, S79 |

**Notes for Scarpa.** ELLIPSE and SPLINE are where an exact integer-geometry kernel starts to
hurt: both are parametric curves that must either stay parametric in the model (plus a
deterministic flattening tolerance for plot/measure) or be refused. SPLINE in DXF carries degree,
knots, control points, weights, fit points and tolerances; do not silently replace it with a
polyline. DONUT, REVCLOUD and 2D polyline arcs are all the same underlying LWPOLYLINE-with-bulge
object — support `bulge` on polyline vertices first, and four "commands" become data.

### 4.3 Fills, boundaries and areas

| # | Command | Alias(es) | What it creates / behaviour | Key prompts and options | UI location | P | Src |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 93 | HATCH | `H` (also `BH`, `BHATCH`); line form `-H` / `-HATCH` | Fills an enclosed area (or selected closed objects) with a hatch pattern, solid fill or gradient. Boundary comes from an internal pick point (AutoCAD searches surrounding objects for a closed boundary) or from selected objects; islands inside the boundary are detected. With the ribbon active the Hatch Creation contextual tab carries settings; with the ribbon off the Hatch and Gradient dialog appears (HPDLGMODE). | `Pick internal point or [Select objects/Undo/settings]:` Dialog/tab controls: pattern or solid, scale, angle, colour, transparency, layer, associative, annotative, origin, island detection, gap tolerance. `-HATCH`: `Specify internal point or [Properties/Select objects/Remove boundaries/Advanced/Origin/Annotative/Associative/hatch COlor/LAyer/Transparency]:`. | Home ▸ Draw ▸ Hatch ▸ Hatch (flyout with Gradient) | P1 (solid first) | S72, S73 |
| 94 | GRADIENT | `GD` | Gradient fill (smooth transition between one or two colours, plus tint/shade and pattern) with the same boundary mechanics as HATCH; stored as a hatch variant with gradient fields. | Same as HATCH; Gradient tab: one-colour/two-colour, colours (GFCLR1/GFCLR2), shade/tint (GFCLRLUM), gradient pattern. | Home ▸ Draw ▸ Hatch ▸ Gradient | SKIP | S74 |
| 95 | BOUNDARY | `BO`; line form `-BO` / `-BOUNDARY` | Creates a **closed POLYLINE or REGION** from an area enclosed by existing objects (the inverse of picking objects: you pick an internal point). Island detection controls nested objects. | Dialog "Boundary Creation": Island detection, Object type (Region / Polyline), Boundary set. `-BOUNDARY`: `Specify internal point or [Advanced options]:`. | Home ▸ Draw ▸ Boundary (expanded Draw panel) | P1 | S75 |
| 96 | REGION | `REG` | Converts closed planar loops of lines, polylines, arcs, circles, elliptical arcs, ellipses or splines into 2D **region** objects (true areas supporting UNION/SUBTRACT/INTERSECT). Crossing or self-intersecting loops are rejected. Source objects are deleted unless DELOBJ is 0. | `Select objects:` | Home ▸ Draw ▸ Region (expanded) | P2 | S76 |
| 97 | WIPEOUT | none by default | Polygon that masks underlying objects with the current background colour; frame visibility/plotting controlled per drawing or per object. Used mainly to blank title-block areas over underlays/geometry. | `Specify first point or [Frames/Polyline]:`; `Frames` modes ON / OFF / Display but not plot; `Polyline` then `Erase Polyline` y/n. | Command line; expanded Draw panel | P2 | S77 |

**Notes for Scarpa.** HATCH is a first-class plan entity (wall poche, insulation, tiles) and its
DXF record is heavy: pattern name, solid flag, scale, angle, associativity, one or more boundary
paths (edge lists or polyline paths), island style, elevation, gradient fields. Because a hatch
is **derived from a boundary**, Scarpa must record whether the boundary is associative and
whether the fill still matches its boundary after any edit — a stale hatch is a register fact
("derived from boundary B at revision r"), never silently re-computed. GRADIENT is not used in
construction plans; if read, degrade to solid fill and say so.

### 4.4 Points and placement

| # | Command | Alias(es) | What it creates / behaviour | Key prompts and options | UI location | P | Src |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 98 | POINT | `PO` | Creates a point object at a 2D/3D location (current elevation assumed if Z omitted); points act as nodes for `NOD` snaps. Appearance controlled by PDMODE/PDSIZE (default is an inconspicuous dot, so PTYPE/point style is usually set first). Multiple points in one command. | `Specify a point:` | Home ▸ Draw ▸ Point ▸ Single Point / Multiple Points | P1 (model P1) | S67 |
| 99 | MEASURE | `ME` | Places point objects or blocks at a **fixed interval** along an object's length or perimeter, starting from the end picked; orientation follows the UCS XY plane. Result goes to the Previous selection set. | `Select object to measure:` → `Specify length of segment or [Block]:` | Home ▸ Draw ▸ Measure ▸ Measure | P2 | S91, S93 |
| 100 | DIVIDE | `DIV` | Places point objects or blocks at **N equal divisions** of an object (line, polyline, arc, circle, ellipse, spline); points are placed at division points, not at the ends. | `Select object to divide:` → `Enter number of segments or [Block]:` | Home ▸ Draw ▸ Measure ▸ Divide | P2 | S92, S93 |

**Notes for Scarpa.** POINT is cheap to model and makes survey levels, grid intersections and
"insert symbol here" markers round-trippable; it is the natural carrier for paper-derived
control points. MEASURE/DIVIDE are placement conveniences whose outputs would be PROPOSED
placements in our register until confirmed.

### 4.5 Text, tables, groups and fields

| # | Command | Alias(es) | What it creates / behaviour | Key prompts and options | UI location | P | Src |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 101 | TEXT | `DT` (also `DTEXT`) | Creates one **single-line TEXT entity per line** of text; each line is an independent object. Enter at the first prompt repeats below the previous line (skips height/rotation prompts). Initial height defaults to TEXTSIZE when the style has fixed height 0; in-place editor for the string. | `Specify start point of text or [Justify/Style]:` → `Specify height:` → `Specify rotation angle of text <0>:` → type text. `Justify` options: Left (default), Center, Right, Align, Middle, Fit, TL, TC, TR, ML, MC, MR, BL, BC, BR. | Home ▸ Annotation ▸ Text ▸ Single Line | P0 | S81, S34 |
| 102 | MTEXT | `T` / `MT`; line form `-MTEXT` | One **MTEXT object** holding paragraphs of text with inline formatting (font, bold, stacked fractions, paragraph breaks `\P`), a defined wrap width, attachment point and optional columns. Edited in the in-place Text Editor (ribbon contextual tab when ribbon is on). | `Specify first corner:` → `Specify opposite corner or [Height/Justify/Line spacing/Rotation/Style/Width/Columns]:` → editor. 9 attachment points TL…BR; line spacing At least / Exactly, spacing factor (1x, 2x…); columns Static/Dynamic/No columns. `-MTEXT` gives the same prompts at the command line. | Home ▸ Annotation ▸ Text ▸ Multiline Text | P1 | S82, S83 |
| 103 | STYLE | `ST` (also `DDSTYLE`); line form `-STYLE` | Creates, modifies or sets the current named **text style**: font family/file, fixed height (0 = height asked per text), width factor, oblique angle, annotative, upside-down/backwards. Text entities reference a style by name; changing the style restyles all text using it. | Dialog "Text Style" (Style list, font, height, effects). `-STYLE`: style name → font file → height → width factor → oblique angle → backwards? → upside-down? → annotative? | Home ▸ Annotation ▸ Text Style (dialog launcher) | P0 (minimal: name, font, fixed height) | S84, S85 |
| 104 | TABLE | `TB`; line form `-TABLE` | Compound **table object** of rows, columns and cells with a table style and cell styles; cells may hold text, blocks or formulas, and a table can be data-linked to an external spreadsheet. Very heavy DXF object; schedules can equally be drawn with lines + text. | Insert Table dialog: table style, insert options, columns/rows, column width, row height, cell styles. `-TABLE`: number of columns, number of rows, insertion point (upper-left), column width, row height (per prompts). | Home ▸ Annotation ▸ Tables ▸ Table | P2 | S86, S87 |
| 105 | FIELD | none by default | Inserts a **field** — a token inside TEXT/MTEXT/ATTRIB that is recomputed on update (date, drawing property, object property, formula, sheet info). Field dialog; FIELDEVAL / UPDATEFIELD decide when updates occur. | Field dialog (Field category, Field names, Format, Preview); Ctrl+F while editing text. | Insert ▸ Data ▸ Field; text editor context | P2 | S88 |
| 106 | GROUP | `G`; line form `-GROUP` | Named or unnamed **group**: a saved selection set. With group selection on, picking one member selects the whole group; move/copy/rotate act on it as one. Stored as a named-object-dictionary entry, not as geometry. | `Select objects:` then Enter → unnamed group created; `-GROUP` offers `[?/Order/Add/Remove/Explode/REName/Selectable/Create]` style options. | Home ▸ Groups ▸ Group | P2 | S89, S90, S33 |

**Notes for Scarpa.** TEXT is the only annotation the v0 contract carries; MTEXT is the next
gap (callouts, general notes) and needs a decision on how much inline formatting to keep: the
honest minimum is to store the raw MTEXT content plus the style/attachment/width/rotation, and
render a deterministic plain-text layout for SVG. FIELD is an honesty hazard for us: a live
field is a *derived* value by construction, so it must never be imported as a confirmed value.
STYLE handling is a font-availability risk (SHX vs TrueType); plan on a deterministic fallback
font with the substitution recorded, not silently.

### 4.6 Dimensions and annotation

All dimension commands create a DIMENSION entity (with its own anonymous `*D…` block of drawn
lines/arrows/text) plus an association to the measured geometry when associative dimensioning
is on. Commands that measure an object (DIMLINEAR with Enter, DIMALIGNED, DIMARC, DIMRADIUS,
DIMDIAMETER, DIMANGULAR) accept a pick on the object instead of typing origins. [S100][S101]

| # | Command | Alias(es) | Measures / creates | Key prompts and options | UI location | P | Src |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 107 | DIMLINEAR | `DLI`, `DIMLIN` | Horizontal, vertical or rotated linear dimension (replaces DIMHORIZONTAL / DIMVERTICAL); direction is inferred from the dimension-line location or forced by options. | `Specify first extension line origin or <select object>:` → `Specify second extension line origin:` → `Specify dimension line location or [Mtext/Text/Angle/Horizontal/Vertical/Rotated]:` | Annotate ▸ Dimensions ▸ Linear | P1 | S100, S34 |
| 108 | DIMALIGNED | `DAL`, `DIMALI` | Linear dimension aligned with (parallel to) the line joining the two extension-line origins. | origins or select object → `Specify dimension line location or [Mtext/Text/Angle]:` | Annotate ▸ Dimensions ▸ Aligned | P1 | S101 |
| 109 | DIMANGULAR | `DAN`, `DIMANG` | Angular dimension between two lines, on an arc, on a circle (angular span of a picked portion), or from three points (vertex + two endpoints). | `Select arc, circle, line, or <specify vertex>:` → (second line or endpoints) → `Specify dimension arc line location or [Mtext/Text/Angle/Quadrant]:` | Annotate ▸ Dimensions ▸ Angular | P2 | S102 |
| 110 | DIMARC | `DAR` | Arc-length dimension along an arc or polyline arc segment; arc symbol shown above or before the text; extension lines may be orthogonal or radial; `Partial` dimensions a sub-arc. | `Select arc or polyline arc segment:` → `Specify arc length dimension location or [Mtext/Text/Angle/Partial/Leader]:` | Annotate ▸ Dimensions ▸ Arc Length | P2 | S103 |
| 111 | DIMORDINATE | `DOR` | Ordinate dimension: X or Y distance of a feature from a datum origin, with a leader; avoids stacked tolerance errors. | `Specify feature location:` → `Specify leader endpoint or [Xdatum/Ydatum/Mtext/Text/Angle]:` | Annotate ▸ Dimensions ▸ Ordinate | P2 | S104 |
| 112 | DIMRADIUS | `DRA`, `DIMRAD` | Radius dimension of a circle or arc, prefixed with `R`. | `Select arc or circle:` → `Specify dimension arc line location or [Mtext/Text/Angle]:` | Annotate ▸ Dimensions ▸ Radius | P2 | S105 |
| 113 | DIMDIAMETER | `DDI`, `DIMDIA` | Diameter dimension of a circle or arc, prefixed with the diameter symbol. | `Select arc or circle:` → `Specify dimension arc line location or [Mtext/Text/Angle]:` | Annotate ▸ Dimensions ▸ Diameter | P2 | S106 |
| 114 | DIMJOGGED | `DJO`, `JOG` | Foreshortened ("jogged") radius dimension when the center of an arc/circle is off the layout; radius value shown with a jogged leader. | `Select arc or circle:` → `Specify center location override or [Mtext/Text/Angle]:` → `Specify dimension line location or [Mtext/Text/Angle]:` | Annotate ▸ Dimensions ▸ Jogged | P2 | S107 |
| 115 | DIMBASELINE | `DBA` | Series of linear/angular/ordinate dimensions all sharing one baseline (the previous or a selected dimension's first extension line); spacing from Baseline Spacing (DIMDLI). | (with no prior dim: `Select base dimension:`) → `Specify a second extension line origin or [Undo/Select] <Select>:` repeatedly | Annotate ▸ Dimensions ▸ Baseline | P2 | S108 |
| 116 | DIMCONTINUE | `DCO` | Chain of dimensions starting from the second extension line of the previous or selected dimension; dimension lines auto-align. | (no prior dim: `Select continued dimension:`) → `Specify a second extension line origin or [Undo/Select] <Select>:` | Annotate ▸ Dimensions ▸ Continue | P2 | S109 |
| 117 | DIMSPACE | none by default | Equalises spacing between parallel linear dimensions or concentric angular dimensions; spacing 0 aligns the dimension lines. | `Select base dimension:` → `Select dimensions to space:` → `Enter value or [Auto] <Auto>:` | Annotate ▸ Dimensions ▸ Adjust Space | P2 | S110 |
| 118 | DIMBREAK | none by default | Adds or removes breaks in dimension/extension lines (and multileaders) where they cross other objects; breaks made with object/auto options update when geometry moves. | `Select dimension:` → `[Select object/Multiple/Auto/Remove/Manual]` | Annotate ▸ Dimensions ▸ Dimension Break | P2 | S111 |
| 119 | DIMEDIT | `DED` | Edits dimension text and extension lines: `Home` (restore default text position), `New` (replace text), `Rotate` (rotate text), `Oblique` (tilt extension lines). | `Enter type of dimension editing [Home/New/Rotate/Oblique] <Home>:` → `Select objects:` → (New: text in `<>`; Rotate/Oblique: angle) | Annotate ▸ Dimensions ▸ Oblique; command line | P2 | S112 |
| 120 | DIMTEDIT | `DIMTED` | Moves/rotates dimension text and relocates the dimension line: Left / Right / Center / Home / Angle. Companion to DIMEDIT. | `Select dimension:` → `Specify new location for dimension text or [Left/Right/Center/Home/Angle]:` | Annotate ▸ Dimensions ▸ Align Text; command line | P2 | S113 |
| 121 | DIMSTYLE | `D`, `DST`, `DDIM`, `DIMSTY`; line form `-DIMSTYLE` | Named **dimension style**: a collection of dimension settings (dimension and extension lines, arrows, text, fit, primary units, alternate units, tolerances, scale). Dimension Style Manager creates/modifies/sets current/overrides/compares styles; `-DIMSTYLE` exposes the same at the command line. | Dialog; `-DIMSTYLE` prompts for a style name and options to save/restore variable groups | Annotate ▸ Dimensions ▸ dialog launcher; Home ▸ Annotation ▸ Dimension Style | P1 | S114, S115 |
| 122 | QDIM | none by default | Creates a batch of dimensions from selected geometry in one pass: continuous, staggered, baseline, ordinate, radius or diameter; datum point, edit point exclusions, snap priority settings. | `Select geometry to dimension:` → `Specify dimension line position or [Continuous/Staggered/Baseline/Ordinate/Radius/Diameter/datumPoint/Edit/seTtings] <Continuous>:` | Annotate ▸ Dimensions ▸ Quick Dimension | P2 | S116 |
| 123 | MLEADER | `MLD` | **Multileader** object: arrowhead + leader line (straight, spline or none) + optional horizontal landing + content (MTEXT, a block, or none). Can be created arrowhead-first, landing-first or content-first. | `Specify leader arrowhead location or [leader Landing first/Content first/Options] <Options>:` → `Specify leader landing location:` → text. Options: Leader type (Straight/Spline/None), Leader landing (yes/no + length), Content type (Block/Mtext/None), Maxpoints, First angle, Second angle, Layer. | Annotate ▸ Leaders ▸ Multileader | P2 | S117, S33 |
| 124 | MLEADERSTYLE | `MLS` | Named multileader style: leader format (type, arrowhead), leader structure (landing, angles), content (text/block, text style, attachment). Multileader Style Manager (New / Modify). | Dialog | Annotate ▸ Leaders ▸ dialog launcher | P2 | S118, S33 |
| 125 | LEADER | none by default (`LE` is QLEADER) | Legacy leader: line connecting annotation to a feature, ended by MTEXT, a tolerance frame, a block or nothing. Autodesk's own page recommends the MLEADER workflow instead. | `Specify leader start point:` → next point(s) → `[Annotation/Settings]` | Command line; classic Annotation toolbar | SKIP (authoring; keep read fidelity) | S119 |
| 126 | TOLERANCE | `TOL` | Geometric tolerance (GD&T) feature control frame: symbol, tolerance value, material condition, datum references, optional leader. Manufacturing-oriented. | Geometric Tolerance dialog | Annotate ▸ Dimensions ▸ Tolerance | SKIP | S120 |

**Dimension honesty (important for the register).** A dimension's *displayed* value is not the
measured geometry: (1) `Text`/`Mtext` options and DIMEDIT `New` can override the text arbitrarily
(angle brackets `<>` stand for the measured value); (2) `DIMLFAC` multiplies every linear
dimension distance (including radii, diameters and ordinates) before it becomes text — the
Autodesk UI itself recommends leaving it at 1.00; (3) DIMSTYLE rounding (`DIMDEC`) rounds what is
shown. [S121][S100][S112] So Scarpa must store, per dimension, both the **measured value
computed from its definition points** and the **displayed text/override**, and report a
mismatch as a register fact rather than trusting the text. QDIM, DIMBASELINE, DIMCONTINUE,
DIMSPACE and DIMBREAK then need almost no new geometry — they are batch generators or editors of
DIMENSION records.

### 4.7 Blocks and attributes

| # | Command | Alias(es) | What it creates / behaviour | Key prompts and options | UI location | P | Src |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 127 | BLOCK | `B` (also `BMAKE`) | Creates a **block definition** from selected objects: name, insertion base point, the objects (Retain / Convert to block / Delete), block unit, annotative/scale-uniformly/allow-exploding, description. Definition is stored in the drawing's block table; an INSERT is not placed automatically by the dialog's Convert option only if chosen. | Block Definition dialog. `-BLOCK`: block name → insertion base point → select objects → objects handling (Retain/Convert/Delete). | Home ▸ Block ▸ Create; Insert tab ▸ Block Definition ▸ Create Block | P1 | S125, S126, S127, S128 |
| 128 | INSERT | `I`; line form `-INSERT` | Inserts a **block reference** (INSERT entity) — a named block, or another drawing file treated as a block (its block definitions and layers come with it). Blocks palette on the ribbon. Prompts for attributes of the block after placement (unless ATTDIA suppresses the dialog). | `-INSERT`: `Enter block name or [?]:` → `Specify insertion point or [Basepoint/Scale/X/Y/Z/Rotate]:` → scale → rotation → attribute prompts. Blocks palette: current drawing, recent, libraries. | Home ▸ Block ▸ Insert; Insert tab | P1 | S129, S128 |
| 129 | ATTDEF | `ATT`; line form `-ATTDEF` | Defines an **attribute definition** inside a block definition: tag, prompt, default value, text settings (style/height/justification/rotation), and modes Invisible / Constant / Verify / Preset / Lock position. On insert each definition becomes an ATTRIB with a value. | Attribute Definition dialog. `-ATTDEF`: modes `[Invisible/Constant/Verify/Preset/Lock position] <Done>` → tag → prompt → default → text settings. | Home ▸ Block ▸ Define Attributes | P2 (authoring); **model P1** | S130, S131 |
| 130 | ATTEDIT | `ATE`; line form `-ATTEDIT` | Edits attribute values of block references. Dialog version picks a block and edits its attributes; `-ATTEDIT` filters by block name, attribute tag, attribute value or selection (values/tags are case-sensitive) and can edit values globally or per attribute. | `Select block reference:`; `-ATTEDIT`: filter prompts then value changes | Home ▸ Block ▸ Edit Attributes ▸ Edit Attributes | P2 | S132, S133 |
| 131 | EATTEDIT | none by default | **Enhanced Attribute Editor**: edits the attributes of one selected block reference (tabs Attribute, Text Options, Properties: value, style, height, rotation, layer, colour, etc.). | Command line; double-click a block reference with attributes; Properties palette | Command line / Properties | P2 | S134, S135, S139 |
| 132 | BATTMAN | none by default | **Block Attribute Manager**: changes attribute *definitions* of a selected block definition — order of prompts, add/remove attributes, edit properties; apply changes to existing references with ATTSYNC. | Dialog (Block list, attribute table, Edit/Remove/Move Up/Move Down, Sync) | Home ▸ Block ▸ Block Attribute Manager | P2 | S136, S139 |
| 133 | BEDIT | `BE` | Opens the **Block Editor**: a separate editing session showing the block definition's objects and its authoring palette; `BCLOSE` saves, `BSAVE` saves and keeps editing, `BEDIT`/`TESTBLOCK` tests. Block definitions are edited in place, so all references update. | `Enter name of block to edit` / Edit Block Definition dialog | Home ▸ Block ▸ Block Editor | P2 | S137, S34 |

**Notes for Scarpa.** Blocks are how plan symbols (doors, windows, sanitaryware, grid bubbles,
north arrows, level markers) are drawn and reused, and attribute tags are how door/window numbers
and title-block fields are carried. The **model** (block definition + INSERT with scale/rotation +
ATTRIB/ATTDEF, attributes sequence) should land in P1 alongside DXF round-trip; the authoring UI
(BLOCK dialog, ATTDEF, attribute managers, Block Editor) can be P2. Note that dimensions
themselves rely on anonymous blocks (`*D…`) in DXF, so a block-table reader is needed even
without user blocks.

---

## 5. Object types a 2D plan CAD must model

"Model P" = when the document model must represent it, independent of when authoring UI ships.
DXF hints name the common group codes for the import/export work (verify against the DXF
Reference when implementing) — they are given as orientation, not as a spec.

| # | Object type (DXF entity) | What the model must hold | Model P | Notes for Scarpa | Src |
| --- | --- | --- | --- | --- | --- |
| 134 | LINE | start point, end point, layer, linetype, colour, lineweight; thickness optional | P0 (v0) | v0 entity `line`; every other linear thing can degrade to it. | S50 |
| 135 | LWPOLYLINE (lightweight 2D polyline) | ordered vertices `(x, y, bulge, start width, end width)`, closed flag, constant width, elevation, linetype-generation; DXF: 10/20 vertex, 42 bulge, 43 constant width, 70 flags | P0 | v0 `polyline` is straight-only; **bulge is the single most important extension** — arcs inside polylines, revclouds and donuts all use it. | S51, S53 |
| 136 | Legacy 2D POLYLINE (POLYLINE/VERTEX/SEQEND) | same geometry as LWPOLYLINE (2D flag), per-vertex width and bulge, plus vertex entities | P1 (import) | Older DXF/R12 drawings; normalise to LWPOLYLINE on import, record the conversion. | S53 |
| 137 | 3D POLYLINE / POLYMESH | 3D vertices; no arcs/width | SKIP | 3D. Refuse or drop with a register note on import. | S54 |
| 138 | ARC | center, radius, start angle, end angle (CCW sweep) | P0 (v0) | v0 `arc`: `center_um`, `radius_um`, `start_mdeg`, `sweep_mdeg`. | S55 |
| 139 | CIRCLE | center, radius | P0 (v0) | v0 `circle`. | S58 |
| 140 | ELLIPSE / elliptical arc | center, major-axis endpoint vector (relative to center), minor/major ratio, start and end parameter (for arcs) | P2 | Parametric; decide flatten tolerance or refuse. Never approximate silently. | S62 |
| 141 | SPLINE | degree, knots, control points + weights (NURBS), fit points, knot parametrisation, start/end tangents, tolerances | P2 | Fit-method splines are cubic through fit points; CV splines are general NURBS. Keep parametric + a declared flattening tolerance. | S63, S64 |
| 142 | POINT | x, y, z; display mode from PDMODE/PDSIZE | P1 | Nodes for `NOD` snaps; survey/level markers. | S67 |
| 143 | TEXT | string, insertion point, height, rotation, width factor, oblique, text style, horizontal/vertical justification, generation flags; DXF: 1 value, 10 insertion, 40 height, 50 rotation, 7 style, 72/73 justification | P0 (v0) | v0 `text` keeps position, height, rotation, string, layer; add style + justification next. | S81 |
| 144 | MTEXT | content (with inline formatting codes), insertion point, attachment point (TL…BR), width, rotation, style, line spacing, columns, annotative flag; DXF: 1/3 text, 10 insertion, 40 height, 41 width, 71 attachment, 50 rotation, 7 style | P1 | Paragraph text for notes and callouts. Store raw content; deterministic plain-text layout for plot. | S82 |
| 145 | ATTRIB (attribute reference) | tag, value, text geometry and style, flags, lock position, the owning INSERT | P1 | Carried inside an INSERT's attributes-follow sequence (SEQEND terminated). Needed for door/window tags and title blocks. | S130, S138 |
| 146 | ATTDEF (attribute definition) | tag, prompt, default value, mode flags (invisible/constant/verify/preset), text geometry and style | P1 (model); P2 authoring | Lives only inside a block definition; turns into ATTRIB on insert. | S130 |
| 147 | INSERT (block reference) | block name, insertion point, X/Y scale, rotation, layer, attributes-follow flag, owning ATTRIBs | P1 | The symbol instance. Nested inserts possible. | S129 |
| 148 | BLOCK definition (BLOCK … ENDBLK) | name, base point, flags, layering, entities, block unit; includes `*Model_Space`, `*Paper_Space`, anonymous `*D…` (dimensions), `*U…` | P1 | Dimensions depend on anonymous blocks, so the block table reader is an early need even without user blocks. | S128, S132 |
| 149 | DIMENSION (linear / rotated / aligned) | definition points (13/14, for aligned; 10/13/14/15 for linear), dimension-line definition point, text midpoint, dimension type + flags, text override, measurement, dimension style name, anonymous block reference | P1 | The measured contract of the plan. Store measured value separately from displayed text. | S100, S101 |
| 150 | DIMENSION (angular, arc-length, radius, diameter, ordinate, jogged) | type-specific definition points and arc/leader location; arc-length and jogged are variants of the base types | P2 | DIMANGULAR, DIMARC, DIMRADIUS, DIMDIAMETER, DIMORDINATE, DIMJOGGED. | S102–S107 |
| 151 | DIMSTYLE (table record) | all dimension settings: line/arrow/text sizes, gaps, text style/height/placement, units/precision, DIMLFAC, DIMSCALE, tolerances, alternate units, arrow block names | P1 | Named style referenced by each DIMENSION; the honesty traps (DIMLFAC, rounding) live here. | S114, S121 |
| 152 | LEADER (legacy) | vertex list, annotation reference/type, style (arrow, landing) | P2 (import) | Superseded by MULTILEADER; keep for reading legacy drawings. | S119 |
| 153 | MULTILEADER (MLEADER) + MLEADERSTYLE | arrowhead/leader lines (straight/segmented/spline), landing, content (MTEXT or block reference or none), style, text location | P2 | Modern callout object. Model leader geometry + content, not just the anonymous block. | S117, S118 |
| 154 | TOLERANCE | feature-control frame content, location, style | SKIP (import optional) | Manufacturing GD&T; not in building plans. | S120 |
| 155 | HATCH | pattern name or solid flag, scale, angle, colour, associativity, elevation, boundary paths (polyline or edge loops), island style, seed points, gradient fields; DXF: 2 pattern, 70 solid, 41 scale, 52 angle, 91 loop count | P1 | Wall poche and material fills. Record boundary provenance; a stale associative hatch is a fact to flag, not fix silently. | S72, S73 |
| 156 | GRADIENT fill | gradient variant of HATCH (colours, shade/tint, pattern) | SKIP | Not a plan entity; degrade to solid hatch on import and register the degradation. | S74 |
| 157 | SOLID (2D solid / filled quad; also TRACE legacy) | 3–4 corner points, fill | P2 | Legacy fills and arrowheads in old drawings; cheap to render as a filled polygon. | S33 |
| 158 | REGION | closed planar area(s) with analytic boundary curves, boolean history | P2 | Boolean area operations; room areas can come from closed polylines instead. | S76 |
| 159 | WIPEOUT | polygon boundary, frame display/plot settings, mask background | P2 | Title-block masking. Same boundary geometry as a closed polyline. | S77 |
| 160 | TABLE (ACAD_TABLE) | rows, columns, cell contents (text, block, formula), merges, table style, cell styles, insertion point/direction | P2 | Schedules; heavy. Lines + text is the fallback representation. | S86 |
| 161 | REVCLOUD | modern AutoCAD stores revision clouds as closed LWPOLYLINE with arc bulges; older files may use a dedicated object; arc chord length, style | P1 | Markup currency for the paper loop; representation is just a polyline with bulges. | S78, S79 |
| 162 | XLINE | anchor point + unit direction, infinite both ways | P1 | Construction/reference lines; store as non-plotted reference geometry. | S68 |
| 163 | RAY | start point + unit direction, infinite one way | P2 | Rare; same treatment as XLINE with a finite start. | S69 |
| 164 | MLINE (+ MLSTYLE) | multiline style reference, scale, justification, vertex list | P2 | Explode to lines for editing; poor interop, avoid as internal wall representation. | S70 |
| 165 | DONUT | not an entity: closed wide LWPOLYLINE (two arc segments) | P2 | No special model type needed once bulge and width exist. | S65 |
| 166 | GROUP | name, description, ordered member entity handles, selectable flag | P2 | Selection convenience only; no geometry. | S89 |
| 167 | FIELD | field expression/format embedded in text via extension dictionary; cached display value | P2 | A live field is a derived value; never import as confirmed. | S88 |
| 168 | XREF (external DWG reference) | external block reference: path/name, insertion, scale, rotation, layer; resolution state (loaded/unloaded/unresolved) | P2 | Read/plot; offer bind (import as blocks) rather than live paths. | S129, S128 |
| 169 | RASTER IMAGE / PDF UNDERLAY / DWF UNDERLAY | file path, insertion point, scale, rotation, clipping boundary, fade/contrast, layer | P2 | Underlays are the natural "paper reference" layer in the loop; attach/update UI later. | S33 |
| 170 | VIEWPORT / LAYOUT (paper space) | layout tabs, viewport frames with view center/height/direction, locked flag, scale | P2 (owned by sheets/layouts) | Needed for issuing sheets; keep separate from model-space entity model. | S32 |
| 171 | LAYER (table record) | name, colour, linetype, lineweight, on/off, frozen, locked, plot flag, transparency | P0 | v0 layers already carry name, colour, lineweight, linetype, visible, locked. | S31 |
| 172 | LINETYPE (table record) | name, description, pattern (dash/dot/gap lengths), alignment | P1 | Hidden/centre/dashed lines for overheads, centre lines, door swing conventions. | S33 |
| 173 | TEXT STYLE (table record) | name, font family/file (SHX/TTF), fixed height, width factor, oblique, annotative, generation flags | P1 | Font substitution must be recorded, never silent. | S84 |
| 174 | TABLE STYLE / MLEADERSTYLE / MLINESTYLE / DIMSTYLE records | named style tables referenced by their objects | P2 | Only as needed by the owning object. | S86, S118, S70, S114 |
| 175 | UCS / VIEW (named records) | named UCS origin/axes; named views (center, height, direction) | P2 | Only needed for round-trip fidelity; not plan geometry. | S13 |
| 176 | Proxy / custom objects (ACAD_PROXY_ENTITY, civil/third-party objects) | opaque data with class id | SKIP | Typed refusal or preserve-as-opaque with a register note; never guess geometry. | S33 |

**Count of object types worth modelling (P0–P2):** 39 of the 43 rows above; 4 are SKIP
(3D POLYLINE, TOLERANCE, GRADIENT fill, proxy objects).

---

## 6. System variables and behaviours that affect exactness

These are the non-command settings a port must at least read (and mostly be able to show) so
that what is drawn is what is meant.

| # | Variable / behaviour | Meaning | Why Scarpa cares | P | Src |
| --- | --- | --- | --- | --- | --- |
| 177 | OSMODE | bitmask of running object snaps (END=1, MID=2, CEN=4, NOD=8, QUA=16, INT=32, INS=64, PER=128, TAN=256, NEA=512, GCE=1024; AutoCAD default 4133) | Explains which snap produced a picked point; part of a provenance story. | P1 | S18 |
| 178 | ORTHOMODE | 0/1 | Whether a pick was constrained orthogonal. | P1 | S21 |
| 179 | POLARANG / POLARMODE / AUTOSNAP | polar increment; polar/tracking bitcode; AutoSnap + tracking master | Which alignment paths the user saw. | P2 | S23, S24 |
| 180 | DYNMODE | 0–3 (default 3), negative = stored off | How coordinates were typed (tooltip vs command line). | P1 | S9 |
| 181 | GRIDMODE / GRIDUNIT, SNAPMODE / SNAPUNIT | grid display and snap spacing | Grid snap quantises picks; a snapped plan is only as exact as the snap spacing. Record if used. | P2 | S27, S28 |
| 182 | CIRCLERAD, FILLETRAD, PLINEWID, TEXTSIZE, TEXTSTYLE, DIMSTYLE, CLAYER, CELTYPE, CELWEIGHT, CECOLOR | defaults used by creation commands when a value is not typed | Reproducing a command's default output needs these; they are drawing/session state. | P1 | S34, S58 |
| 183 | PLINETYPE | 0 = legacy 2D polylines, 1/2 = lightweight LWPOLYLINE (default 2) | Tells you which polyline entity a PLINE will emit. | P1 | S53 |
| 184 | PDMODE / PDSIZE (PTYPE) | point display style and size | Point objects are invisible-by-default dots without this; visual fidelity only. | P2 | S67 |
| 185 | DIMLFAC | multiplies measured linear distances before they become dimension text (initial 1.0) | **Honesty hazard**: text can differ from geometry by a constant factor. | P1 | S121 |
| 186 | DIMSCALE, DIMDEC, DIMPOST, DIMTXT, DIMASZ, DIMEXO, DIMEXE, DIMGAP, DIMDLI | dimension style geometry/format: overall scale, decimal places, prefix/suffix, text height, arrow size, extension-line offsets, gap, baseline spacing | Needed to lay out dimensions deterministically and to explain rounding; DIMDLI drives DIMBASELINE spacing. | P1 | S114, S108 |
| 187 | LWDISPLAY (LWT) | on-screen lineweight display | Display only; plots use true lineweight. | P2 | S31 |
| 188 | DIMASSOC | associative vs non-associative dimensions | Whether a dimension follows geometry or is frozen text over old points. | P2 | — |
| 189 | DELOBJ | whether source objects are deleted after REGION/BOUNDARY-style conversions (REGION: deleted unless DELOBJ=0) | Explains "vanishing" source geometry. | P2 | S76 |
| 190 | HPASSOC, HPGAPTOL, HPDLGMODE | hatch associativity, gap tolerance, dialog vs ribbon | Hatch boundary matching and UI parity. | P2 | S72 |

---

## 7. Priority summary and the minimal first ship

### 7.1 Creation commands by priority

56 commands are listed in §4 (73 numbered rows minus the 11 ARC-method rows and 6 CIRCLE-method
rows, which are options of one command each). Tally by command:

| Priority | Commands | Rationale |
| --- | --- | --- |
| **P0** (7) | LINE, PLINE, RECTANG, ARC, CIRCLE, TEXT, STYLE | The smallest set that draws walls, openings, door swings, columns, stairs (as lines/polylines), outlines, room names and labels. Matches the v0 entity kinds (line, polyline, arc, circle, text) plus the style record text needs. |
| **P1** (11 + attribute model) | XLINE, REVCLOUD, HATCH (solid first, patterns second), BOUNDARY, POINT, MTEXT, BLOCK, INSERT, DIMLINEAR, DIMALIGNED, DIMSTYLE; plus ATTDEF/ATTRIB **model** support (authoring P2) | Second wave: reference axes, markup clouds, wall poche, room-boundary derivation, survey points, notes, symbols, the two dimensions that carry plan measurements, and dimension/attribute model completeness. |
| **P2** (33, incl. ATTDEF authoring) | RAY, MLINE, POLYGON, DONUT, ELLIPSE, SPLINE, REGION, WIPEOUT, MEASURE, DIVIDE, TABLE, FIELD, GROUP (13); DIMANGULAR, DIMARC, DIMORDINATE, DIMRADIUS, DIMDIAMETER, DIMJOGGED, DIMBASELINE, DIMCONTINUE, DIMSPACE, DIMBREAK, DIMEDIT, DIMTEDIT, QDIM, MLEADER, MLEADERSTYLE (15); ATTEDIT, EATTEDIT, BATTMAN, BEDIT, ATTDEF authoring (5) | Real-file fidelity, rarer annotation types, productivity batch tools, convenience placement, block-editing environments. Model as encountered; authoring UI later. |
| **SKIP** (5) | 3DPOLY, HELIX, GRADIENT, LEADER (authoring; read only), TOLERANCE | 3D, decorative, legacy or manufacturing-only. |

Total: 7 + 11 + 33 + 5 = 56 commands. ARC methods (11): P0 = 3-Point, Start-Center-End,
Start-End-Radius, Center-Start-End, Continue (5); P1 = Start-Center-Angle, Start-End-Angle (2);
P2 = Start-Center-Length, Start-End-Direction, Center-Start-Angle, Center-Start-Length (4).
CIRCLE methods (6): Center-Radius P0; Center-Diameter, 2P, 3P P1; TTR, Tan-Tan-Tan P2.

### 7.2 Drafting aids by priority

| Priority | Items |
| --- | --- |
| **P0** | Absolute Cartesian, relative Cartesian, relative polar, direct distance entry; ORTHO (F8); running OSNAP (F3) with END, MID, INT, CEN, PER, INS, NON; WCS as world frame |
| **P1** | Dynamic input tooltips (F12/DYNMODE), `#` absolute override, POLAR tracking (F10), AutoSnap markers, temporary snap overrides, EXT, QUA, NEA, NOD snaps, LWT display, DSETTINGS, DIST inquiry, UCS as concept |
| **P2** | Absolute polar, WCS `*` prefix, UCS authoring and named UCSs, OTRACK (F11), AutoTrack, GRID (F7), SNAP (F9), GCE, TAN, APP, PAR snaps, coordinate readout, F2 text window |
| **SKIP** | Dynamic UCS (F6), Isoplane (F5), 3D object snap (F4), selection cycling/Quick Properties |

### 7.3 The minimal 2D drawing command set to ship first

**Commands (P0):** `LINE` (L), `PLINE` (PL) with `Arc`, `Close`, `Width`, `Undo` (and `CEnter`/
`Radius`/`Second pt` arc variants), `RECTANG` (REC) as a closed-polyline shortcut, `ARC` (A)
with 3-Point, Start-Center-End, Start-End-Radius, Center-Start-End and Continue, `CIRCLE` (C)
with Center-Radius and (cheap) Center-Diameter / 2P / 3P, `TEXT` (DT) with `Justify`/`Style`,
and `STYLE` (ST) reduced to name + font + fixed height.

**Precision (P0):** four coordinate forms (absolute `X,Y`, relative `@dX,dY`, relative polar
`@d<angle`, direct distance entry); ORTHO toggle; running OSNAP with END, MID, INT, CEN, PER,
INS and NON override; the WCS as the single world frame (no UCS authoring yet).

**Model objects (P0):** `line`, `LWPOLYLINE` **with bulge** (closed flag, constant width),
`arc`, `circle`, `text`, `layer` — the v0 contract kinds, with bulge on polyline vertices being
the first schema extension, and `linetype` + `text style` records as the next.

**Adjacent minimum for a usable loop (owned by the modify/editing note, not this one):**
ERASE (E), UNDO (U), MOVE (M), TRIM (TR) — a drawing tool with no delete or undo is not usable,
and the v0 CLI already lists `trim`.

**First wave after P0 (P1):** XLINE, HATCH (solid), BOUNDARY, MTEXT, REVCLOUD, POINT, BLOCK,
INSERT, DIMLINEAR, DIMALIGNED, DIMSTYLE, plus linetype and text-style records.

---

## 8. AutoCAD UI conventions to mirror

These are the interaction habits an AutoCAD drafter brings; a Scarpa command surface that mirrors
them lowers the cost of switching, and the *prompt grammar* doubles as a machine-readable
protocol for an agent issuing commands.

| # | Convention | What AutoCAD does | What Scarpa should mirror | Src |
| --- | --- | --- | --- | --- |
| 191 | Command line | Docked at the bottom (Ctrl+9); type a full command name or an alias and press **Enter or Spacebar**; auto-completion highlights while typing. | A command entry that resolves full names and one/two-letter aliases (`L`→LINE, `PL`→PLINE, `C`→CIRCLE, `REC`→RECTANG…). Keep the alias table data-driven. | S37, S39, S33 |
| 192 | Repeat last command | With nothing running, pressing **Enter or Spacebar** recalls and repeats the last command. | Empty Enter = repeat last command; a visible "last command" state. | S39, S41 |
| 193 | Enter / Space as accept | Enter and Space are equivalent at prompts (Space is not text input inside the text editor). | Treat Space = Enter in prompt mode; only the text editor consumes spaces. | S37, S39 |
| 194 | Esc cancels | Esc (or Ctrl+[) cancels the current command, leaving drawn-so-far segments of LINE/PLINE committed. | Cancel returns to idle; entities already completed in the command remain (matching AutoCAD), and the journal records them. | S32 |
| 195 | Undo | `U` at a prompt undoes the last segment/sub-step inside a command (LINE, PLINE); Ctrl+Z / `U` command undoes the last command. | Per-segment undo inside chained commands; command-level undo in the document journal. | S32, S51 |
| 196 | Option keywords in brackets | Prompt ends `or [Arc/Halfwidth/Length/Undo/Width]:`; the **capitalised letters** are typed (e.g. `A`, `H`, `L`, `U`, `W`) or the full word clicked/typed. | Every prompt carries an ordered option list; expose short capitalised keywords exactly as AutoCAD does, and accept the whole keyword. | S38, S40, S51 |
| 197 | Default in angle brackets | `<...>` marks the value accepted by pressing Enter (e.g. `Enter number of sides <4>:`, `Specify rotation angle of text <0>:`). | Show the default in the prompt and let empty input take it. | S38, S40, S61 |
| 198 | Prompt vocabulary | Prompts start with `Specify …` (a point/value) or `Enter …` (a number/option) and end with `:`. Sub-prompts change as options are chosen. | Keep `Specify`/`Enter` phrasing and the exact option names so muscle memory and scripts port. | S38, S51, S60 |
| 199 | Direct distance entry | Move cursor to show direction, type the distance, Enter. | In a GUI: type a number while a rubber-band direction is live → point along that direction. In a CLI: reject typed bare numbers unless a direction is known, or require `@dist<angle>`. | S5, S6 |
| 200 | Dynamic input tooltip | A tooltip near the crosshair repeats the prompt, shows editable fields (length, angle, coordinates), an options drop-down, and live preview; `Tab` locks a field and advances; `Enter` in the first field = direct distance entry; `F12`/`DYNMODE` controls it; `#` forces absolute, `*` WCS. | Optional "near cursor" prompt HUD: prompt text, option list, two fields (length/angle or X/Y), Tab-to-lock, Enter-to-accept; same underlying prompt state machine as the command line. | S7, S8, S9, S1 |
| 201 | Running vs temporary snap | F3 toggles running snaps (multiple modes can be on); typing a mode name at a point prompt (e.g. `END`, `MID`, `INT`) or Shift+right-click menu overrides for the next pick only. | Status-bar snap toggles + per-pick override grammar (`END`, `MID`, …); AutoSnap marker and name tooltip at the candidate. | S16, S17 |
| 202 | Tracking paths | Polar tracking (F10) and object snap tracking (F11) draw dotted alignment paths; acquired points show `+`; intersection of paths is snappable. | Render alignment guide lines and acquired-point markers; snapping to guide intersections. | S14, S15, S35 |
| 203 | Function-key toggles | F3 OSNAP, F7 GRID, F8 ORTHO, F9 SNAP, F10 POLAR, F11 OTRACK, F12 DYN; status-bar buttons show on/off. | Same defaults; toggles belong to the drafting state, visibly lit. | S32 |
| 204 | Status bar | Bottom bar carries coordinate readout and drafting-mode buttons. | Cursor coordinate readout in the same units the user typed. | S1, S31 |
| 205 | Select-objects prompt | `Select objects:` collects a set; Enter finishes; typing an option (e.g. `ALL`) or using window/crossing picks is allowed; many commands accept Enter at a first point prompt to mean "measure an existing object". | Selection state with implied selection when a command starts while objects are selected; Enter = done; support `<select object>` defaults. | S100, S101, S34 |
| 206 | Ribbon and tabs | Home tab groups Draw, Modify, Annotation, Layers, Block, Properties, Utilities, Clipboard; Insert and Annotate tabs carry blocks, text, dimensions and leaders. | If Scarpa has a ribbon/draw panel, mirror Home ▸ Draw (Line, Polyline, Circle, Arc, Rectangle, Ellipse, Hatch, Spline, Revision Cloud), Home ▸ Annotation (Text, Dimension, Multileader, Table), Home ▸ Block (Insert, Create, Edit). | S72, S81, S114, S125 |
| 207 | Dialog vs command line | GUI commands show a dialog or ribbon tab with defaults; a `-` prefix gives the pure command-line version (`-HATCH`, `-MTEXT`, `-TABLE`, `-INSERT`, `-BLOCK`, `-GROUP`, `-BOUNDARY`, `-ATTDEF`, `-ATTEDIT`, `-DIMSTYLE`, `-STYLE`). | Ship command-line/agent-first versions; add dialogs later. The `-` line forms are the natural protocol surface. | S73, S83, S87, S129, S126, S90, S75 |
| 208 | Transparent commands | View commands can run while another command is active, prefixed with an apostrophe (e.g. `'ZOOM`, `'PAN`). | Allow pan/zoom without leaving the active prompt; do not cancel the command. | S33 |
| 209 | Grips and Properties palette | Selected objects show grips; endpoints drag (stretch by default), Properties palette and MATCHPROP edit layer/colour/style. | Later editing wave; note that a grip edit is a named-edit change like any other (MOVE etc.). | S33 |
| 210 | Dimension text can lie | `Text`/`Mtext` and DIMEDIT `New` override the displayed text; DIMLFAC scales the displayed measurement; DIMDEC rounds it. | Show measured vs displayed value side by side; confirm the measured value, never the text. | S100, S112, S121 |

---

## 9. Top 10 must-have object types

Ranked as **recommended model build order** for a 2D building-plan core that reads and writes
DXF. Rank 1–6 are the v0 kinds; 7–10 are the next four the model cannot do without.

| Rank | Object type | Why it is must-have | First home |
| --- | --- | --- | --- |
| 1 | **LINE** | Walls, openings, stairs, grid, anything straight; the lowest common denominator of every plan and of the sensor. | v0 `line` |
| 2 | **LWPOLYLINE with bulge** (closed flag, width) | Walls as closed outlines, rooms, polylines through arcs (door swings, rounded corners, revclouds, donuts). Bulge + closed + width are the whole extension needed for five "different" AutoCAD objects. | v0 `polyline` + bulge |
| 3 | **ARC** | Door swings, curved walls, fillets, symbols; half of any building plan's character. | v0 `arc` |
| 4 | **CIRCLE** | Columns, fixtures, grid bubbles, symbol carriage; simple exact geometry. | v0 `circle` |
| 5 | **TEXT** | Room names, room numbers, material notes, level tags; the only annotation in v0. | v0 `text` |
| 6 | **MTEXT** | General notes, callouts, multi-line descriptions; the step up from single-line text in every real plan. | P1 |
| 7 | **DIMENSION** (linear / aligned first, then the rest) + DIMSTYLE | The measured contract of the plan and the chief thing a paper↔plan loop must reconcile against; carries its own override hazards (DIMLFAC, text override). | P1 |
| 8 | **HATCH** (solid + pattern) | Wall poche, material fills, floor patterns; makes a plan read as a plan, and carries boundary provenance. | P1 |
| 9 | **INSERT / block reference** + **BLOCK definition** | Door, window, stair, sanitary and furniture symbols; grid bubbles and north arrows; also the vehicle for dimension anonymous blocks (`*D…`). | P1 |
| 10 | **ATTRIB / ATTDEF** (attribute reference and definition) | Tags and values inside blocks: door/window numbers, sheet data, title-block fields. Needed for lossless DXF round-trip of real plan sheets. | P1 (model), P2 (authoring) |

**Near misses and why they are not top 10:** POINT (#11 — cheap and useful for survey/levels,
but not core to plan drawings), SPLINE and ELLIPSE (site contours and fixtures; parametric and
rare in rectilinear building plans), REVCLOUD (a polyline with bulges once #2 exists),
MULTILEADER (annotation convenience), TABLE (schedules can be lines + text), REGION (areas can
come from closed polylines), XLINE/RAY/WIPEOUT (reference/masking helpers).

---

## 10. What this note does not cover

- **Modify and edit commands** (MOVE, COPY, ROTATE, SCALE, MIRROR, OFFSET, TRIM, EXTEND, FILLET,
  CHAMFER, JOIN, BREAK, STRETCH, ARRAY, EXPLODE, PEDIT, LENGTHEN) — a separate port list is
  needed; they are half of the drafter's day and should be prioritised right after the P0
  creation set.
- **Layers, properties and object snaps in depth** (LAYER, PROPERTIES, MATCHPROP, layer states,
  linetype scaling LTSCALE) — only referenced where creation output depends on them.
- **Annotation scaling** (annotative objects, annotation scale list, paper-space vs model-space
  sizing) — touched only through DIMLFAC/DIMSCALE; needed before issuing sheets at scale.
- **DWG format internals** — this note is command/object level; DXF group codes appear only as
  orientation hints. Verify them against the DXF Reference before coding the reader/writer.
- **Revit/BIM, 3D solids, point clouds, civil objects** — deliberately out of scope.

### Closing checklist for the port

1. **Minimal first ship:** LINE, PLINE (with bulge), RECTANG, ARC (3-Point, Start-Center-End,
   Start-End-Radius, Center-Start-End, Continue), CIRCLE (Center-Radius, plus 2P/3P), TEXT,
   STYLE — on absolute Cartesian, relative Cartesian, relative polar and direct-distance entry,
   ORTHO, running OSNAP (END, MID, INT, CEN, PER, INS, NON), WCS frame.
2. **UI conventions:** command line with aliases, Enter/Space = accept and = repeat last
   command, Esc cancels, `U` undo per step, options in `[...]` with capitalised shortcut
   letters, defaults in `<...>`, `Specify …:` prompts, Enter at first prompt = continue from last,
   dynamic input tooltip (Tab locks, Enter = direct distance, F12 toggles), AutoSnap markers,
   F3/F7/F8/F9/F10/F11/F12 toggles, `<select object>` defaults at dimension prompts.
3. **Top 10 object types:** LINE, LWPOLYLINE (bulge), ARC, CIRCLE, TEXT, MTEXT, DIMENSION (+
   DIMSTYLE), HATCH, INSERT + BLOCK definition, ATTRIB/ATTDEF.
