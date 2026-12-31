# AutoCAD organize & annotate: layers, linetypes, properties, blocks, xrefs, groups, annotation, sheets

**Scope.** Research note for the Scarpa paper-loop 2D building-plan product (`docs/paper-loop/README.md`, `docs/paper-loop/v0-contract.md`): how AutoCAD organises a drawing (layers, linetypes, lineweights, properties), how it reuses geometry (blocks, attributes, dynamic blocks, xrefs, underlays, groups, content libraries), how it annotates (text, dimensions, leaders, tables, revision clouds, centre marks, multiline styles, fields, annotative objects) and how it packages sheets (layouts, viewports, page setups, named views, Sheet Set Manager). It ends with a P0/P1/P2/SKIP triage for our product, the minimal layer/annotation/block support for v1, and the AutoCAD UI affordances worth copying (and a few worth refusing).

**Method.** Autodesk documentation and Autodesk support articles, read December 2026; URLs are pinned to the AutoCAD 2026/2027 English help (`help.autodesk.com/cloudhelp/2026/ENU/...` and `.../2027/ENU/...`) plus a few `autodesk.com/support/...` articles and one Autodesk University 2025 handout. Every row cites a source key; the registry below resolves each key to its URL. Where a feature is an AutoCAD Architecture/MEP or vertical-product feature, or is not a documented core AutoCAD command, the row says so. The item count (ID-prefixed rows in the body tables, excluding this registry) is stated in the closing section.

**Priority scale used in §10.**

| Label | Meaning for the 2D building-plan product |
| --- | --- |
| **P0** | Must work in v1. Without it a plan cannot be read, edited, confirmed or issued honestly, or a DXF/DWG round trip loses meaning. |
| **P1** | Next (v1.x / early). High drafting value for architectural plans; a v1 plan can be issued without it if the absence is shown as `not claimed`. |
| **P2** | Later or selective. Large-office workflow, legacy compatibility or complex annotation; can be approximated or refused explicitly. |
| **SKIP** | Out of scope for a 2D building-plan loop (3D, vertical-product machinery, or ceremony that would add hidden state without adding truth). |

## Source registry

| Key | Source | URL |
| --- | --- | --- |
| L1 | Layers (AutoCAD Getting Started) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-GettingStarted/files/GUID-FA005756-B8F5-4A78-988F-31335A68D77C.htm |
| L2 | Layer Properties Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B297EBD9-D68C-47E1-87CE-1B3798496599.htm |
| L3 | -LAYER (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2C75A883-10CA-4B6C-96AC-BCD7A7794614.htm |
| L4 | About Layers (2015) | https://help.autodesk.com/cloudhelp/2015/ENU/AutoCAD-Core/files/GUID-6B3E3B5D-3AE2-4162-A5FE-CFE42AB0743B.htm |
| L5 | To Work with Layers (LT Mac) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT-MAC/files/GUID-FC86A3EC-5BC9-46E4-8244-260659D0316E.htm |
| L6 | "The selected layer was not deleted" (Autodesk support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Unable-to-delete-a-layer-in-AutoCAD.html |
| L7 | Layer States Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3E0F662B-226F-4A27-B5BB-D15252CC994C.htm |
| L8 | About Layer States (Have You Tried) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-5312A8BD-DD94-47D6-B1BA-5E0AF5E0CED8.htm |
| L9 | To Work With Layer States | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-CD3DA238-70EE-4931-815C-34BED7227BE2.htm |
| L10 | Creating and Applying a Layer Filter (Have You Tried) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-46F22B6E-D087-4AB4-8D4F-580E0E75FAD3.htm |
| L11 | About Types of Layer Filters (Architecture) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Architecture/files/GUID-68BF04AD-9F26-4FAA-89E5-E9BD06A82849.htm |
| L12 | About Working With Layer Groups (Architecture) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Architecture/files/GUID-ACA0470C-989F-4EB6-957F-E74797F1177B.htm |
| L13 | LAYTRANS (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-83CFD677-78F3-492F-A5A3-5A0197D2FA2C.htm |
| L14 | About Layer Translations | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F2793AC4-872D-40D1-8359-EDA51C51EEEA.htm |
| L15 | Layer Translator Dialog Box | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-597F7140-6BB9-444C-8F14-5E5655556B69.htm |
| L16 | Commands for Layers | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-0583B566-FD44-404D-8F95-5271EE390935.htm |
| L17 | Block Object Properties Reference | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-25E9F20C-D146-426C-8815-37DF48D2D33F.htm |
| L18 | LAYER (DXF) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-D94802B0-8BE8-4AC9-8054-17197688AFDB.htm |
| L19 | Common Group Codes for Entities (DXF) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DXF/files/GUID-3610039E-27D1-4E23-B6D3-7E60B22BB5BD.htm |
| L20 | 8. Change Object Properties and Organize Objects with Layers (AutoCAD Foundations) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN8.html |
| L21 | About Object Properties | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-627B3F47-0184-45C7-8C46-631C84BAB82B.htm |
| L22 | Assign Color to a Layer (.NET) | https://help.autodesk.com/cloudhelp/2027/CSY/OARX-DevGuide-Managed/files/GUID-4C6504CF-3AEE-4CBF-97DE-55BDF2515192.htm |
| L23 | Select Color Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/DWGTrueView/files/GUID-13DB5AB6-218C-46E7-8A84-34E685ABD33E.htm |
| L24 | About Setting the Color of Objects | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT/files/GUID-14BC039D-238D-4D9E-921B-F4015F96CB54.htm |
| L25 | TRANSPARENCYDISPLAY (System Variable) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-0908F1AC-D122-4B3D-A17C-8705D03A0D0C.htm |
| L26 | About Creating and Managing CAD Standards | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-9985B23D-C42D-431D-B766-D1E5FE3ECC07.htm |
| L27 | Cleaning Up Layers (AutoCAD 2020) | https://help.autodesk.com/view/ACD/2020/ENU?guid=GUID-94AEE956-8603-4F1F-BB7F-C47A87074617 |
| L28 | Some Layer properties are not maintained when the drawing is used as XRef (support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Some-Layer-properties-are-not-maintained-when-the-drawing-is-used-as-XRef-in-AutoCAD.html |
| L29 | To Override Layer Properties in a Layout Viewport (2018) | https://help.autodesk.com/view/ACD/2018/ENU?caas=caas/documentation/ACDLT/2014/ENU/files/GUID-C96B67FA-B992-4C49-BB72-FB3E44FFB6BC-htm.html |
| T1 | About Linetypes | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-20B4D4B3-1220-426A-847B-5BBE36EC6FDF.htm |
| T2 | Linetype Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-19A63E71-A551-4767-88FA-A6F54034C9DE.htm |
| T3 | LTSCALE (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-47B3793A-37BF-45FC-94CB-670433ADD366.htm |
| T4 | About Custom Linetypes and Linetype Definitions | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Customization/files/GUID-5A6E6759-8A9A-4A8A-9AEE-EE9DB72F792D.htm |
| T5 | About Simple Custom Linetypes | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Customization/files/GUID-EF1DF0A9-2088-487C-8085-16FEE6425405.htm |
| T6 | How to manage linetype scale system variables (MSLTSCALE and PSLTSCALE) (support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Linetype-Scale-MSLTSCALE-and-PSLTSCALE.html |
| T7 | PSLTSCALE (System Variable, LT 2026) | https://help.autodesk.com/view/ACDLT/2026/ENU?caas=caas/documentation/ACDLT/2014/ENU/files/GUID-23EA4D64-AE7D-41E5-A8D0-20F060313D62-htm.html |
| T8 | About Lineweights | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-4B33ACD3-F6DD-4CB5-8C55-D6D0D7130905.htm |
| T9 | Lineweight Settings Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-1BB43E62-DF93-494E-ACF2-55824ACD5130.htm |
| T10 | -LWEIGHT (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B67E6B06-D2FE-49FB-8289-96DBD74F8A0C.htm |
| T11 | To Work With Linetypes | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-45EABA0C-6558-4CEF-940F-023170207587.htm |
| T12 | Using plot style tables in AutoCAD (support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Use-plot-style-tables.html |
| T13 | Table View and Form View Tabs (Plot Style Table Editor) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-EA164540-48C9-4C85-8EDB-55975D89F22A.htm |
| P1 | Properties Palette | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-0AA644F1-1165-492F-A4D1-3EDA8598C644.htm |
| P2 | About Object Properties Tools | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-81585857-F1B1-44F4-B7D0-B707386CA721.htm |
| P3 | The Properties Palette (Have You Tried) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-94C065AB-FF9E-4752-B778-23D2FBB87E18.htm |
| P4 | MATCHPROP (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-BD476C7C-2CA4-4FB2-8A9E-EAAD5A072445.htm |
| P5 | Property Settings Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E228268B-F773-4911-9E61-588155B1B2C9.htm |
| P6 | To Copy Properties From One Object to Other Objects | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F1EB0CCC-49E4-4798-A12E-709795CAD1C2.htm |
| P7 | Matching Properties (Have You Tried) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-B40824DE-CE30-4664-8958-82DB21205AC7.htm |
| P8 | SETBYLAYER (Command) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-A9D9FF14-4EF6-4A25-B0F4-506C6B792E9E.htm |
| P9 | QSELECT (Command) | https://help.autodesk.com/view/ACD/2025/ENU?guid=GUID-40893D34-ADBE-406A-8993-9035F2771F1D |
| P10 | Overview of Object Properties (Mac) | https://help.autodesk.com/cloudhelp/2026/KOR/AutoCAD-MAC-Core/files/GUID-A39FB53B-3C6A-4C0E-A83A-63FE67AAD658.htm |
| B1 | BLOCK (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B03434BE-0F68-4E31-BA8D-640EEC1D7FC9.htm |
| B2 | About Defining Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F81D7F1E-1F0A-45AD-AC7E-891A85A0033A.htm |
| B3 | Block Definition Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-03B61417-F040-4EB0-AFEA-B229AD303D91.htm |
| B4 | Block Editor | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B69D58AD-7920-4198-AB2A-0E24B944F6CD.htm |
| B5 | 11. Create and Insert Blocks (AutoCAD Foundations) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN11.html |
| B6 | -INSERT (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-BB831F94-6385-4490-8DE9-7C565CD1B639.htm |
| B7 | About Block Units and Insertion Scale | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6C46049D-8636-442D-8BAC-CF4FD515FDC0.htm |
| B8 | About Inserting Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-BC0FD3C1-3BFC-4C5D-AB9A-BF480D5084BE.htm |
| B9 | About Dynamic Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3C2FB982-3AF6-437B-987F-4EDF81EA0662.htm |
| B10 | About Creating Dynamic Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-DF133028-1A0C-4739-859F-83D967041B91.htm |
| B11 | About Lookup Actions | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-AA47163A-9ECC-49FE-92DB-AB05D2691E1C.htm |
| B12 | About Using a Block Properties Table | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-64C09188-A89D-401D-AA8B-45EFB3EF783E.htm |
| B13 | About Specifying Properties for Dynamic Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2AD97498-3E30-46E7-A4B3-3AB469C1371A.htm |
| B14 | To Add a Lookup Action to a Dynamic Block Definition | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-9D5BDD59-1429-4F88-9DD2-0906A4CB2E57.htm |
| B15 | To Set Up a New Visibility State in a Dynamic Block | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-19EB1833-9F3D-4F6D-8FE7-F88CC10E377B.htm |
| B16 | A Dynamic Lab on Dynamic Block Creation in AutoCAD (AU 2025 handout) | https://static.au-uw2-prd.autodesk.com/AS1465_ClassPresentation-1465-Chadwick-AU2025_1757430450718001wsGO.pdf |
| B17 | Commands for Block Attributes | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-61A6871E-E74F-4959-8281-934C77D1EBF4.htm |
| B18 | Attribute Definition Dialog Box | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-92A7CE9D-2E1C-415E-A1BF-5CB35D5E2D38.htm |
| B19 | -ATTDEF (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-5C99524B-B5BB-4067-AE18-BD3575F29DBF.htm |
| B20 | About Defining and Attaching Block Attributes | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-67A2DDAD-2217-412F-8AEF-D4495192F45B.htm |
| B21 | About Modifying Block Attribute Definitions | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F351FDBB-2731-40C1-A186-1B1F47779E32.htm |
| B22 | ATTDISP (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-BCFF32DB-6860-4812-BEF1-3BB658126B26.htm |
| B23 | -ATTEDIT (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B1B9504C-A75A-4CF4-8D12-C193C1D9CDD0.htm |
| B24 | Block Attribute Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-4920952B-6809-49E7-956E-C6A94BEA6FA1.htm |
| B25 | Difference between Block Attribute Manager and Enhanced Attribute Editor (support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Difference-between-Block-Attribute-Manager-and-Enhanced-Attribute-Editor.html |
| B26 | ATTSYNC (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-56B14079-250B-4C99-AB3D-F95BA1C32AB7.htm |
| B27 | ATTREDEF (Command) | https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-CB8237C2-EB63-4839-9B84-5B890C979CBB.htm |
| B28 | DATAEXTRACTION (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5A39FFE8-10AC-4AE5-8EF4-D097C8261D1A.htm |
| B29 | Have You Tried: Extract Attribute Values from Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-EEA21D36-EE8C-4ED8-AF1C-40AA95A373C0.htm |
| B30 | Data Extraction Wizard | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D1433C93-0E7F-46D0-8D05-78DF3626B146.htm |
| B31 | About Extracting Data from Block Attributes | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-BA68DD22-A3CD-4538-90A9-6101C33BC963.htm |
| B32 | How to export objects to a drawing file with WBLOCK (support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Export-Objects-to-Drawing-File-with-WBLOCK-Command.html |
| B33 | Have You Tried: Work with Attributes in Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-BC868565-3A41-4803-A1E2-791677EE0644.htm |
| C1 | About DesignCenter | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B3071AE7-76BB-436C-9BAE-CC54CFBD4F96.htm |
| C2 | About Adding Content With DesignCenter | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B2BA9E9E-942F-4E01-89C9-DBA1AB9A2C6A.htm |
| C3 | DesignCenter Window | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D3DC5347-1E4F-4FA7-90AF-8919C1AA4D14.htm |
| C4 | About Creating Tool Palettes | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-6B20D7DF-447A-4A8D-8FF1-8339CF54FFBD.htm |
| C5 | About Content Explorer | https://help.autodesk.com/cloudhelp/2016/ENU/AutoCAD-Core/files/GUID-BD1904F7-C62C-48BC-99AE-1177DCDF7311.htm |
| C6 | CONTENTEXPLORER (Command) | https://help.autodesk.com/cloudhelp/2015/ENU/AutoCAD-Core/files/GUID-9EB1D80C-6FD0-4322-AA46-5D4895F7B3EC.htm |
| X1 | About Attaching and Detaching Referenced Drawings (Xrefs) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-A987D2FF-45BD-474E-99C1-E6316A42F667.htm |
| X2 | -XREF (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-70599862-DF52-4291-B64B-8A4C45599F39.htm |
| X3 | Bind Xrefs/DGN Underlays Dialog Box | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-E3039A04-4524-462B-AA27-E5F7DE8C4E9E.htm |
| X4 | About Clipping External References and Blocks | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-58C43BAA-B13F-479F-BA00-932BB75AD2C6.htm |
| X5 | XCLIP (Command) | https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-104EDB9F-F025-4F67-B5C9-B3F174CFE2F3.htm |
| X6 | To Clip an Xref | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-55ED3E89-6903-4941-8AE5-8CDC7F021657.htm |
| X7 | To Work With Attaching and Detaching Referenced Drawings | https://help.autodesk.com/cloudhelp/2027/ENG/AutoCAD-Core/files/GUID-3E6FFC2C-B509-47EA-88D7-5287347BA1E7.htm |
| X8 | Manage References Outside AutoCAD (Reference Manager) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-DidYouKnow/files/GUID-D04C68E3-DCB9-4251-AB96-DC02C90E1573.htm |
| X9 | About Reference Manager and Underlays | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-Core/files/GUID-E1CAF0EF-32FF-4C04-9C3E-747F33F08BC6.htm |
| X10 | About Underlays | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-09D63C05-6647-4086-B7E3-86A019E4F93D.htm |
| X11 | About Attaching Files as Underlays | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-7D42F81C-1007-4D3C-83CE-88D2AF49918E.htm |
| X12 | PDFATTACH (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-77D6192C-925B-46A3-8717-240702ED5715.htm |
| X13 | About Adjusting the Appearance of Underlays | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E8C90EB7-A132-4AFE-B5F5-2E504920B931.htm |
| X14 | PDF Underlay Ribbon Contextual Tab | https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-Core/files/GUID-947B8EA5-6BCE-45A3-B4B5-47E9145CF0DB.htm |
| X15 | To Attach a PDF Underlay | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-EE6787B6-DD70-42D3-A719-01CAF51E5E9A.htm |
| X16 | To Attach a DWF or DWFx Underlay | https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-Core/files/GUID-EA5455B3-DDCF-4551-9008-5F44FF227D71.htm |
| X17 | PDFIMPORT (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-02D97F82-47EC-4EE8-9429-E9CF6198EF34.htm |
| X18 | UNDERLAY (DXF) | https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-DXF/files/GUID-3EC8FBCC-A85A-4B0B-93CD-C6C785959077.htm |
| X19 | VISRETAIN (System Variable) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-897B1672-4E09-42E0-B857-A9D1F96ED671.htm |
| X20 | About Xref Layer Property Overrides | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-5070C6C7-EAEF-45F0-ABB8-F894E585C54D.htm |
| X21 | -REFEDIT (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C2F74110-2DA4-46DA-99EB-E89CF32D30B9.htm |
| X22 | Reference Edit Dialog Box | https://help.autodesk.com/view/ACD/2027/ENU?guid=GUID-FD66291F-A997-4D0A-B84C-07C9B8EFB150 |
| X23 | External Reference Visor (XOPEN; LT Mac) | https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-LT-MAC/files/GUID-8839C7CA-2C70-4F53-8AF5-D48CD10CB56E.htm |
| X24 | PDFLAYERS (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3BD29D3C-B645-486F-B88A-E282F3F64A22.htm |
| X25 | About Controlling the Display of Layers in an Underlay | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-MAC-Core/files/GUID-D9D69604-8CBD-4211-8EC5-1D60DD7E5AC1.htm |
| X26 | ULAYERS (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-MAC-Core/files/GUID-168F1CF4-8E69-49A4-9E83-DE50FC61DBCB.htm |
| X27 | FRAME (System Variable) | https://help.autodesk.com/cloudhelp/2015/ENU/AutoCAD-Core/files/GUID-29BD70BB-07BF-41A2-8C2F-AD41C9402486.htm |
| X28 | Imaging Commands (AutoCAD Raster Design) | https://help.autodesk.com/cloudhelp/2022/ENU/AutoCAD-RasterDesign/files/GUID-0AE78A3F-2990-4BF8-93BE-5DAD775D47F6.htm |
| X29 | About Scaling Raster Images | https://help.autodesk.com/cloudhelp/2022/ENU/AutoCAD-Core/files/GUID-075AED05-46E8-4ABF-812D-75D0E450FDF1.htm |
| G1 | About Groups | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C20C24AD-81F5-4E4A-A414-B1A2BC71E041.htm |
| G2 | GROUP (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-23E1D601-0814-46A4-BC1D-02162957BF7B.htm |
| G3 | -GROUP (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2AED1AD1-95C7-4445-9975-4632D809B53C.htm |
| G4 | To Group Objects | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B3367C63-CC23-4F0A-8C65-7FA42E4268B2.htm |
| G5 | Object Grouping Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5A47FB53-C8FA-4153-8C84-E9EA7B46514E.htm |
| G6 | GROUPDISPLAYMODE (System Variable) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-1EDF8F98-A769-415C-9FF3-B8C304369094.htm |
| A1 | Annotate (AutoCAD Getting Started) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-GettingStarted/files/GUID-9399B4F7-F500-4FEF-9D2E-4C4E0E391656.htm |
| A2 | Text Style Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-1ED81E98-6463-4574-875F-183C8280C4AC.htm |
| A3 | How to create or modify text styles in AutoCAD (support) | https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-create-or-modify-text-styles-in-AutoCAD-LT.html |
| A4 | Text Editor Ribbon Contextual Tab | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5B8A1DB8-8AF0-44EC-BA48-A8E06118D3DC.htm |
| A5 | Background Mask Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-MAC-Core/files/GUID-3448A24E-E18B-4C8C-B8AB-84F4CD4EBC81.htm |
| A6 | TEXTMASK (Express Tool) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C16E8C64-1DB8-4706-A44D-3C5E0655540D.htm |
| A7 | TFRAMES (Express Tool) | https://help.autodesk.com/cloudhelp/2015/ENU/AutoCAD-Core/files/GUID-088EFB42-AA6C-4C0F-8AD7-34C7615D10C4.htm |
| A8 | Using Annotative Objects and Annotation Scaling (Have You Tried) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-C33D5B68-5A3F-4AF6-9AFB-F74DAB8B6722.htm |
| A9 | About Annotative Objects and Styles | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6D4A620B-30AB-4593-B168-F9FF084017C6.htm |
| A10 | About Setting the Scale for Dimensions | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-30D6D9C8-AB99-47D1-B420-3D4EB6C7B0D1.htm |
| A11 | 10. Add Dimensions to a Design (AutoCAD Foundations) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN10.html |
| A12 | -DIMSTYLE (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-61AD7FCE-E7C5-401E-BAA4-3059F914FAD9.htm |
| A13 | Have You Tried: Associative Dimensions | https://help.autodesk.com/view/ACD/2024/ENU?guid=GUID-7C7B6F58-2E17-4A77-9579-D42E205800BF |
| A14 | DIMASSOC (System Variable) | https://help.autodesk.com/view/ACD/2026/ENU?caas=caas/documentation/ACDLT/2014/ENU/files/GUID-D77085A3-6E4C-4C18-AD70-21F54ED72492-htm.html |
| A15 | Multileaders for Labels and Callouts (Have You Tried) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-DidYouKnow/files/GUID-142037E1-5598-44C0-AEB2-2279A04FB213.htm |
| A16 | Multileader Style Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C4202790-AA18-4516-862D-110FE6A5E43B.htm |
| A17 | TABLESTYLE (Command) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-64621CE7-B7A2-42CD-897F-67ABE475D684.htm |
| A18 | About Modifying Tables | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-MAC-Core/files/GUID-6FFAB6C1-C330-4618-A976-8C2821EA5DDE.htm |
| A19 | DATALINK (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-E6AD1DCE-6A0A-4714-808E-FA4D895C2E7B.htm |
| A20 | Data Link Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F3E99252-D893-4939-AEC2-52794C65263A.htm |
| A21 | About Revision Clouds | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-823393E9-7CDA-41FC-A55D-51B0535D8D52.htm |
| A22 | REVCLOUD (Command) | https://help.autodesk.com/cloudhelp/2020/ENU/AutoCAD-Core/files/GUID-7BC6D4B1-5279-4B5F-90E0-AC87DA861E78.htm |
| A23 | REVCLOUDPROPERTIES (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-3E6C3A78-D839-4555-8E0D-721C247D67DE.htm |
| A24 | About Revision Cloud Tools (Architecture) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Architecture/files/GUID-85725F6D-6A77-4A06-A3B4-B11821E7EE26.htm |
| A25 | REVCLOUDLAYER (System Variable) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-44C31427-9C3D-4189-9B87-11EB00A9B2F4.htm |
| A26 | About Center Marks and Centerlines | https://help.autodesk.com/view/ACD/2026/ENU?guid=GUID-C078E9E4-FF38-4BA7-B72B-F2DAB92AFC99 |
| A27 | Create Associative Center Marks and Centerlines (LT Have You Tried) | https://help.autodesk.com/cloudhelp/2022/ENU/AutoCAD-LT-DidYouKnow/files/GUID-EA8F28C5-2A89-4265-8543-FD7A6DDA731C.htm |
| A28 | ANNOMONITOR (System Variable) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-EEF0796B-9C18-476A-A0E8-876BC5346C97.htm |
| A29 | SPELL (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5FDA1883-8A61-4762-9D83-0432E323729B.htm |
| A30 | About Spelling Check | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-C717CC2C-C0D5-411A-B607-CFDE4C1DC9FD.htm |
| A31 | Check Spelling Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-6F12A83B-D3E9-4DCF-A0F4-15CC98FA9B61.htm |
| A32 | FIELD (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-742C92C3-1284-4722-B650-C46F9191C701.htm |
| A33 | About Using Fields in Text | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-B9ADAE6A-2DD1-4C44-B126-CF3FF92EBC68.htm |
| A34 | Field Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-1B6DD22B-10D1-44ED-BAA2-E6D79FE52327.htm |
| A35 | About Contextual Fields in Blocks and Xrefs | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-D32A29E7-7B98-4ADB-BF32-5CC24DBCC8C3.htm |
| A36 | New or Modify Multiline Style Dialog Boxes | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-9AE65983-DFCA-4140-889E-227B8A31D047.htm |
| A37 | Multiline Style Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F6B59910-4160-4B3F-A91F-C0E9783BA03B.htm |
| A38 | To Modify Multilines | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-382A64BA-20C2-4D1E-85ED-25E7C5676723.htm |
| A39 | -MTEXT (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-F94BE932-DA31-437E-9610-27F46ACD5711.htm |
| A40 | Column Settings Dialog Box | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-ADF140B5-627E-4D36-B8D5-DD46691F3564.htm |
| A41 | Updated AutoCAD Commands and System Variables Reference (2027) | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-4FEBA606-95E0-4DC4-A116-257ED86DCD58.htm |
| A42 | About the Types of Dimensions | https://help.autodesk.com/view/ACD/2026/ENU/?guid=GUID-9A8AB1F2-4754-444C-B90D-CD3F2FC8A3E0 |
| S1 | About Layouts | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-93E88E2A-3BA8-40C1-8BF5-9A50B716EB34.htm |
| S2 | 12. Organize and Output a Design with Layouts (AutoCAD Foundations) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-OnBoarding/files/ACD_FOUNDATIONS_MAIN12.html |
| S3 | Layout (AutoCAD Getting Started) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-GettingStarted/files/GUID-DF5C5E9A-113E-456E-AFC4-4CEDAEE60A78.htm |
| S4 | About Layout Viewports | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2B5D404A-DCAB-4AF6-A5C1-51593B38F519.htm |
| S5 | MVIEW (Command) | https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-731B2752-B9E2-443E-816A-9B4851296455.htm |
| S6 | -VPORTS (Layout Viewports) | https://help.autodesk.com/cloudhelp/2023/ENU/AutoCAD-Core/files/GUID-93641503-3EA3-4BC3-8E47-A33EAA6CD20A.htm |
| S7 | MVSETUP on a Named Layout in Paper Space | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-8FCB2B0B-4381-4878-8DA8-64C128203C55.htm |
| S8 | Page Setup Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-B06031A0-EF7E-4287-8E34-ABDCC40FF8C4.htm |
| S9 | About Named Page Setups | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-2C5C9DE4-0740-4D7F-A781-745A04F588B0.htm |
| S10 | About Sheet Sets | https://help.autodesk.com/cloudhelp/2027/ENU/AutoCAD-Core/files/GUID-34D889BC-19AD-4CD1-ADB1-F359D9B515FB.htm |
| S11 | View Manager | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-5B36C4A7-DDBF-4B10-A6F8-7FE542C102A1.htm |
| S12 | -VIEW (Command) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-Core/files/GUID-21738F8B-82B0-4911-A215-227EB54FCE5D.htm |
| S13 | New View Dialog Box (LT) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT/files/GUID-97D17F3C-D35A-4AF0-B878-4B26CA8FD30E.htm |
| S14 | INSUNITS (System Variable) | https://help.autodesk.com/cloudhelp/2026/ENU/AutoCAD-LT/files/GUID-A58A87BB-482B-4042-A00A-EEF55A2B4FD8.htm |

---

## 1. Layers

### 1.1 The layer record: what a layer carries

| ID | Layer property / concept | AutoCAD semantics (what we must reproduce or deliberately refuse) | Source |
| --- | --- | --- | --- |
| LAY-01 | Layer identity | A drawing's layer table holds named layers; every drawing contains layer `0`, which cannot be deleted or renamed so that at least one layer always exists. Names are unique case-insensitively. | L1, L4 |
| LAY-02 | Layer 0 | Default layer present in every drawing; documented as having "esoteric properties" that affect objects in blocks, with the advice to create purpose-named layers instead of drawing on 0. Its block behaviour is in §1.5. | L1, L20 |
| LAY-03 | Defpoints | A reserved layer automatically present once a drawing contains a dimension object; objects on Defpoints do not plot; it cannot be deleted or renamed. Dimensions keep their definition points there. | L20, L5, L6 |
| LAY-04 | Layer name rules | Up to 255 characters (alphanumeric, spaces, some specials); may not contain less-than, greater-than, slash, backslash, double quote, colon, semicolon, question mark, asterisk, vertical bar, equals or apostrophe. | L5 |
| LAY-05 | Xref-dependent layer names | Layers coming from an attached xref are xref-dependent, named in the host as the xref name plus a vertical bar plus the source layer name (`xref\|layer`); they are flagged in DXF (bit 16) and cannot be seen or edited like local layers; DXF SAVEAS writes them with linetype CONTINUOUS. | L18, X3 |
| LAY-06 | On / Off | On: visible and available for plotting. Off: invisible **and not plotted**, even if the layer's Plot column is on. In DXF, group 62 is negative when the layer is off. | L2, L18 |
| LAY-07 | Freeze / Thaw | Frozen layers are not displayed, plotted or regenerated (a regeneration-performance control); a frozen layer cannot be made current. Freeze is distinct from Off: Off suppresses plotting, Freeze suppresses regeneration too. | L2, L3 |
| LAY-08 | Freeze in new viewports | "New VP Freeze" freezes a layer by default in new layout viewports (DXF LAYER flag bit 2). | L2, L18 |
| LAY-09 | Lock / Unlock | Locked layers keep their objects visible but prevent them from being modified; the palette offers a fade level for locked-layer objects so they read as background. | L2, L5 |
| LAY-10 | Colour: ACI | A layer carries a colour from the 255 AutoCAD Color Index (ACI) colours; a new layer gets colour number 7. Layer colour is what ByLayer objects inherit. | L3, L23 |
| LAY-11 | Colour: true colour and colour books | The Select Color dialog has three tabs — Index Color (ACI), True Color (24-bit RGB), Color Book (e.g. manufacturer/standard colour books); a layer colour can hold an ACI number, an RGB value, or a colour-book colour. | L23, L22 |
| LAY-12 | Linetype | A layer carries a linetype name; a new layer defaults to CONTINUOUS; ByLayer objects inherit it. | L3, T1 |
| LAY-13 | Lineweight | A layer carries a lineweight; a new layer defaults to DEFAULT (LWDEFAULT, initially 0.25 mm); ByLayer objects inherit it. | L3, T9 |
| LAY-14 | Transparency | A layer carries transparency; `TRANSPARENCYDISPLAY` (initial value 1) controls whether transparency is shown or suppressed, and plotting is controlled independently in the Plot/Page Setup dialog. | L25, L2 |
| LAY-15 | Plot / No-plot | The Plot column (DXF group 290: 0 = do not plot) excludes a layer's objects from plots while leaving them visible on screen. Off overrides Plot: an off layer never plots. | L2, L18 |
| LAY-16 | Plot style | The layer carries a plot style name (DXF group 390: handle of the PlotStyleName object) used by colour-dependent (CTB) or named (STB) plot style tables. | L18, T12 |
| LAY-17 | Description and status | Layers may carry a description; the palette shows a Status column (current, in use, etc.), a layer-usage indicator (`SHOWLAYERUSAGE`) and customisable columns. | L2 |
| LAY-18 | Layout-viewport overrides (VP columns) | On a layout tab, the Layer Properties Manager exposes per-viewport override columns: VP Freeze, VP Colour, VP Linetype, VP Lineweight, VP Transparency, VP Plot Style. They change a ByLayer object's layer properties **in that viewport only**. | L2, L29 |

### 1.2 Layer operations

| ID | Operation / rule | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| LAY-19 | Current layer: Make vs Set | `-LAYER Make` creates the layer if absent and makes it current; `-LAYER Set` does not create it; if the layer is off it is turned on; a frozen layer cannot be made current. New objects go on the current layer. | L3 |
| LAY-20 | New-layer defaults | A created layer is on, colour 7, linetype CONTINUOUS, lineweight DEFAULT. | L3 |
| LAY-21 | Rename / Delete guards | Layers that cannot be deleted: `0`, `Defpoints`, the current layer, layers containing objects (including objects inside block definitions), xref-dependent layers. Unused layers are removed with PURGE. | L5, L6 |
| LAY-22 | Layer contains a block definition only | A layer stays "used" — and undeletable — while any block definition references it, even if all block references were deleted; the block definition must be purged too. | L6 |
| LAY-23 | Layer cleanup tools | Layer Merge (`LAYMRG`: move all objects from source layers to a target and delete the sources), `LAYDEL` (delete a layer with its objects), `LAYWALK` (view one layer at a time), `LAYCUR`/`COPYTOLAYER` (move objects to the current layer / copy to another), `LAYCUR`, `LAYERP` (undo last layer change), `LAYERPMODE` (track layer-setting changes). | L27, L16 |
| LAY-24 | Bulk layer tools | `LAYISO` (isolate objects on selected layers), `LAYUNISO`, `LAYOFF`, `LAYON`, `LAYFRZ`, `LAYTHW`, `LAYLCK`, `LAYULK` apply a layer state to objects selected on screen. | L16 |
| LAY-25 | Layer Match (`LAYMCH`) | Changes the layer of selected objects to the layer of a picked destination object; listed alongside MATCHPROP among the property-matching tools. (The task's "LAYERMATCH" is the Layer Match operation; the documented command is `LAYMCH`/`-LAYMCH`.) | P7 |
| LAY-26 | Set ByLayer | `SETBYLAYER` changes property overrides on selected objects back to ByLayer; the user chooses which properties (colour, linetype, lineweight, material) are reset. | P8 |
| LAY-27 | LAYER vs -LAYER | `LAYER` opens the Layer Properties Manager palette (modeless, stays open); `-LAYER` exposes the same operations as command-line prompts (list, make, set, new, rename, on, off, colour, ltype, lweight, freeze, thaw, lock, unlock, plot, transparency, etc.). | L2, L3 |
| LAY-28 | Delete warning text | AutoCAD's refusal names the reason: "Layer 0 and Defpoints; current layer; layers containing objects; xref-dependent layers"; a merge or LAYDEL is the offered remedy. | L6 |

### 1.3 Layer states

| ID | Layer-state behaviour | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| LAY-29 | What a layer state is | A named snapshot of the layer table and its settings (which layers are on/off, frozen/thawed, locked, plotted, colours, linetypes, lineweights, current layer …) that can be restored later; saved in the drawing. | L8, L9 |
| LAY-30 | Layer States Manager | New (name + optional description), Save (overwrite selected state with current settings), Restore, Delete, Edit, Import/Export; notes that states saved inside xrefs cannot be edited. | L7 |
| LAY-31 | Selective restore | Each layer state stores its own *Layer Properties to Restore* checklist: only the checked categories are applied on Restore. On/Off and Frozen/Thawed apply to model-space viewports; Visibility in Current VP applies to layout viewports. | L7 |
| LAY-32 | LAS export/import | Layer states export to and import from `.las` files; on import, new layers can be created and missing linetypes/plot styles are imported from the source drawing; when importing from a bare LAS whose linetype/plot style does not exist in the drawing, AutoCAD reports the property could not be restored. | L7 |

### 1.4 Layer filters, groups and standards

| ID | Mechanism | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| LAY-33 | Layer filters | Filters limit which layers the Layer Properties Manager and the layer drop-down list; AutoCAD creates some filters automatically (e.g. filters separating xref layers). | L10 |
| LAY-34 | Filter types | Three kinds: **group filters** (manually chosen layers; drag layers in and out), **property filters** (criteria on name and properties, e.g. on and thawed only), and **layer standard filters** (layers that pass/fail a layer standard from a standards file). | L11 |
| LAY-35 | Layer groups (Architecture) | In AutoCAD Architecture, layer groups produce working views/backgrounds from large building data sets; changing a group's settings applies to every layer in the group at once. Not a core AutoCAD layer property. | L12 |
| LAY-36 | Layer Translator (`LAYTRANS`) | Maps layers in the current drawing to different names and properties defined by a target drawing, a standards (`.dws`) file or an explicit translation map, then converts the drawing using those mappings. | L13, L14, L15 |
| LAY-37 | CAD Standards | AutoCAD's CAD Standards framework checks layers, linetypes, text styles, dimension styles, etc. against `.dws` files, with layer naming and property conventions; the stated property convention includes ByLayer/ByBlock/explicit object properties, and `LAYTRANS` reorganises layers to match a standard. | L14, L26 |

### 1.5 Layer 0 and ByLayer / ByBlock / ByEntity semantics

| ID | Rule | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| LAY-38 | Block object property rules | For objects inside a block: **retain original properties** → put them on any layer except `0` and give them explicit properties (neither ByBlock nor ByLayer); **inherit properties from the insertion layer** → layer `0` with ByLayer properties; **inherit per-property, then layer** → any layer with ByBlock properties. The rules also apply to components of nested blocks. | L17 |
| LAY-39 | Layer 0 in xrefs | Layer 0 in a reference drawing is special: objects on the xref's layer 0 take the layer properties of the **host's** layer 0; placing the xref on its own named layer is the documented way to control its visibility. | L28 |
| LAY-40 | ByLayer | An object set to ByLayer takes colour, linetype, lineweight (and transparency, plot style where applicable) from its layer; changing the layer changes its appearance. ByLayer is the default and the basis of layer standards. | L21, L24 |
| LAY-41 | ByBlock | A floating value: colour/linetype/lineweight display as the default (colour 7, CONTINUOUS, default lineweight) until the object is inside a block; at insertion the object inherits the block reference's property. In DXF a colour of 0 means ByBlock, of 256 means ByLayer. | T1, T8, L19 |
| LAY-42 | Explicit (ByEntity) override | An explicitly set property (e.g. a red line on a blue layer, a linetype DASHDOT on a continuous layer) overrides the layer's value for that object only; it is what MATCHPROP copies and SETBYLAYER removes. | T1, P8 |

---

## 2. Linetypes and lineweights

### 2.1 Linetypes

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| LIN-01 | Linetype property values | Continuous (solid, unbroken), ByLayer (the layer's linetype), an explicit linetype such as DASHDOT (regardless of layer), or ByBlock (Continuous until the object is in a block, then the block's linetype). | T1 |
| LIN-02 | `LINETYPE` / Linetype Manager | Loads, sets and modifies linetypes. The Manager sets Current (BYLAYER/BYBLOCK or a name, stored in `CELTYPE`), shows Details (name, description), loads/unloads/deletes linetypes, and edits the three scale controls. | T2 |
| LIN-03 | Linetype definition files | Linetypes are defined in `.lin` text files: `acad.lin` (imperial) and `acadiso.lin` (metric) in full AutoCAD; `acadlt.lin` and `acadltiso.lin` in LT. Autodesk warns against mixing the imperial and metric files because of scaling. Linetypes used often belong in the template drawing. | T2, T1 |
| LIN-04 | Definition syntax | Each linetype is two lines: line 1 = name, comma, description; line 2 = alignment code `A` followed by comma-separated pattern elements (positive = dash length, negative = gap, zero = dot). Names/patterns are relative lengths multiplied by the scale factors. | T5, T4 |
| LIN-05 | Standard architectural linetypes | The shipped metric file includes the simple families DASHED, HIDDEN, CENTER, PHANTOM, DOT, DASHDOT, DIVIDE, BORDER and ISO dash patterns (ACAD_ISO…); the 2 and X2 suffixed variants are half- and double-length versions of the same pattern. | T2, T4 |
| LIN-06 | Complex linetypes | Linetype definitions may include embedded text strings or shapes (e.g. a gas line with the word GAS, a fence with X marks) — they reference a text style and/or a compiled shape file; we should treat these as out of the simple pattern model and render/flag honestly. | T4 |
| LIN-07 | Global scale `LTSCALE` | Drawing-wide scale factor for all linetypes, default 1.0; smaller factor = more repetitions and smaller spacing in every pattern; changing it regenerates the drawing. | T3, T1 |
| LIN-08 | Current object scale `CELTSCALE` | Default 1.0; when geometry is created this value becomes the object's linetype scale property, editable per object in the Properties palette. | T1 |
| LIN-09 | Combined scale rule | Effective linetype scale of an object is `LTSCALE × object linetype scale` (a CELTSCALE of 2 with LTSCALE 0.5 looks like CELTSCALE 1 with LTSCALE 1). | T1 |
| LIN-10 | Paper-space scale `PSLTSCALE` | 0 = no special scaling: linetypes use the global LTSCALE setting. 1 = viewport scaling governs: with TILEMODE 0 dash lengths are based on paper-space units even for objects in model space, so patterns plot consistently across viewports of different scales. | T1, T7, T6 |
| LIN-11 | Model-space scale `MSLTSCALE` | 0 = linetypes on the Model tab are not scaled by the annotation scale; 1 = they are scaled by the annotation scale (default 1). After REGEN/REGENALL AutoCAD recalculates the display. | T6, T1 |
| LIN-12 | ISO pen-width presets | The Linetype Manager offers ISO pen-width values that set the current object linetype scale to a standard value from a list (for ISO plotting conventions). | T2 |
| LIN-13 | Linetype scale at entity level | DXF entity group 48 stores the object's linetype scale (default 1.0); group 6 stores the linetype name (absent = ByLayer, `BYBLOCK` = floating). | L19 |
| LIN-14 | Loading / reloading | Before a linetype can be used it must be loaded into the drawing (Linetype Manager → Load, from a LIN file); template drawings carry the standard set; a missing linetype in an incoming drawing is a fidelity hazard to flag. | T1, T2, T11 |

### 2.2 Lineweights

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| LIN-15 | Lineweight property | A property of graphical objects, hatches, leader lines and dimension geometry; explicit value or ByLayer or ByBlock. ByLayer uses the layer's lineweight; ByBlock uses the default until inserted into a block, then acquires the block reference's setting. | T8 |
| LIN-16 | Standard lineweight values | Fixed standard settings in millimetres (and inch equivalents): 0.00, 0.05, 0.09, 0.13, 0.15, 0.18, 0.20, 0.25, 0.30, 0.35, 0.40, 0.50, 0.53, 0.60, 0.70, 0.80, 0.90, 1.00, 1.06, 1.20, 1.40, 1.58, 2.00, 2.11 mm — plus BYLAYER, BYBLOCK and DEFAULT. `LWUNITS` selects mm or inches for listing. | T9, T10 |
| LIN-17 | DEFAULT lineweight | `LWDEFAULT` has an initial value of 0.01 inch or 0.25 mm; all new layers use DEFAULT. | T9 |
| LIN-18 | Lineweight 0 | Plots at the thinnest lineweight available on the specified plotting device, and is displayed one pixel wide in model space. | T9 |
| LIN-19 | Display: model vs paper | In model space lineweights draw in pixels proportional to their plot value and **do not change with zoom** (0 = 1 px); in a paper-space layout they display in real-world units and change with zoom. `LWDISPLAY` / the status-bar Lineweight toggle (`LWT`) turns display on or off. | T8, T9 |
| LIN-20 | Model display scale | The Lineweight Settings dialog's "Adjust Display Scale" changes only the Model-tab pixel mapping (useful on high-resolution monitors); it has no effect on layouts or on plotting. | T9 |
| LIN-21 | Plotting lineweights | By default lineweights plot at the exact assigned width; the Plot/Page Setup dialog controls whether lineweights plot and whether they are scaled; plot style tables can remap fixed lineweights. | T8, T9 |
| LIN-22 | Plot style tables (CTB/STB) | Two kinds: colour-dependent plot styles (`.ctb`) and named plot styles (`.stb`); `PSTYLEMODE` selects the drawing's mode. Plot styles can override an object's colour and lineweight at plot time; the Plot Style Table Editor table view lists each style's properties across columns. | T12, T13 |

---

## 3. Properties, matching and selection

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| PRO-01 | Properties palette | `PROPERTIES`: with nothing selected it shows and edits the current general properties for new objects; with one object selected it shows all properties; with several selected it shows only the properties common to all. | P1 |
| PRO-02 | Property-editing surfaces | The Properties palette is the most complete list; also Quick Properties (a small on-selection palette), the ribbon Properties panel, layer drop-down, and MATCHPROP. | P2, P3 |
| PRO-03 | General vs object-specific properties | General properties apply to most objects: layer, colour, linetype, linetype scale, lineweight, transparency, plot style (plus 3D material). Object-specific properties include radius, length, area, text style/height, etc. | P10, P1 |
| PRO-04 | Current properties | When no object is selected the palette edits the settings all new objects will use (current layer, current colour/linetype/lineweight). Setting the current layer to Dimensions makes new objects land on Dimensions. | L21, P1 |
| PRO-05 | ByLayer inheritance | A property set to ByLayer inherits its value from the object's assigned layer; the palette shows the resulting value; changing the layer changes the inherited value. | L20, L21 |
| PRO-06 | `MATCHPROP` | Applies the properties of a source object to selected destination objects. Copyable types include colour, layer, linetype, linetype scale, lineweight, plot style, transparency and "other specified properties". Selecting the source first, then destinations, is the interaction model. | P4, P6 |
| PRO-07 | MATCHPROP settings | The `Settings` option opens the Property Settings dialog: basic properties (colour, layer, linetype, linetype scale, lineweight, plot style, transparency) and special properties (dimension, polyline, table, text, viewport, hatch, material, etc.) can be toggled individually; settings persist across sessions. | P5, P7 |
| PRO-08 | What MATCHPROP does not copy | Properties not ticked in Settings stay as they are (e.g. the DidYouKnow walk-through leaves layer and colour untouched after unticking them). | P7 |
| PRO-09 | "COPYPROPERTIES" | Not a documented core AutoCAD command. Autodesk's command reference returns MATCHPROP / "To Copy Properties From One Object to Other Objects" for property copying; vertical products (AutoCAD Architecture/MEP) offer AEC "copy properties" tools for their object types. For us the feature is one command under MATCHPROP's name. | P4, P6 |
| PRO-10 | `SETBYLAYER` | Bulk reverse of MATCHPROP for overrides: selected objects' overridden properties are reset to ByLayer (choose colour, linetype, lineweight, material), including objects inside blocks as an option. | P8 |
| PRO-11 | `QSELECT` (Quick Select) | Creates a selection set by filtering on object type and property (with operator and value); applies to the entire drawing or the current selection; can append to the existing selection set. | P9 |
| PRO-12 | Property-driven selection | Quick Select's property list depends on the chosen object type (general properties for all, object-specific properties per type); it is the main way to select "all lines on layer A-ANNO-TEXT with colour red". | P9 |
| PRO-13 | Precedence: override over layer | Appearance order for an entity: explicit (ByEntity) property wins over the layer value; layer off/frozen removes it entirely regardless of overrides; a locked layer blocks edits but not display; a layout viewport's VP overrides replace the layer property for ByLayer objects in that viewport only. | L2, T1, L29 |
| PRO-14 | ByBlock resolution | For objects inside blocks set to ByBlock, the effective value is the block reference's property; in DXF colour 0 = ByBlock, 256 = ByLayer, a negative layer colour = layer off. | L19, L17 |
| PRO-15 | Plot style as a property | Objects and layers carry a plot style (ByLayer-capable general property); plot styles only take effect at plot time, which is why screen appearance and plotted appearance can legitimately differ. | L18, T12 |

---

## 4. Blocks, attributes, dynamic blocks and reuse

### 4.1 Block definitions and insertion

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| BLK-01 | Block definition anatomy | A block definition holds the block name, the objects included, a base point used for placing the block, and optionally attribute objects storing data (part number, vendor, service information …). | B2 |
| BLK-02 | Definition vs reference | A block reference is an instance whose graphics are generated from the block definition; definitions are stored in the drawing as non-graphic information (geometry, layers, colours, linetypes, attributes). | B5 |
| BLK-03 | Inserting a drawing as a block | A DWG inserted into a drawing creates a block definition from the source drawing's model-space geometry and then a block reference; the source layers/colours/linetypes come in with the definition. | B5, B8 |
| BLK-04 | `BLOCK` command / Block Definition dialog | Creates a definition from selected objects: Name, Base point (default coordinates 0,0,0, or Specify On-Screen / Pick Insertion Base Point), Objects (retain / convert to block / delete), Description, Block unit, and Behaviour settings. | B1, B3 |
| BLK-05 | Block behaviour options | **Annotative** (block references scale with annotation scale); **Match Block Orientation to Layout** (paper-space references follow layout orientation; unavailable unless Annotative); **Scale Uniformly** (forbids non-uniform scaling of references); **Allow Exploding** (whether references may be exploded). | B3 |
| BLK-06 | Block unit | A block definition can be assigned a unit of measurement (or left unitless/unspecified); it controls automatic scaling at insertion. | B7 |
| BLK-07 | Insertion scale and `INSUNITS` | Drawing insertion units (`INSUNITS`, initial value 1 imperial or 4 metric) auto-scale a block/drawing whose unit differs: the scale factor is the ratio of destination to source units (e.g. metres destination, centimetres block → 1/100). Specify Unitless to suppress scaling. INSUNITS is ignored when inserting annotative blocks; `INSUNITSDEFSOURCE`/`INSUNITSDEFTARGET` supply values when INSUNITS is 0. | B7, B8, S14 |
| BLK-08 | `INSUNITS` value codes | 0 Unspecified (unitless), 1 Inches, 2 Feet, 3 Miles, 4 Millimeters, 5 Centimeters, 6 Meters, 7 Kilometers, 8 Microinches, 9 Mils, 10 Yards, … 20 Parsecs (20-code list). | S14 |
| BLK-09 | Base point | The insertion base point is the part of the block reference attached to the cursor at insertion; default 0,0,0 if not picked. | B3, B5 |
| BLK-10 | `INSERT` | Inserts a block or drawing at a chosen location, scale and rotation; later references to the same definition can be inserted at different locations, scales and rotations independently. Sources: blocks in the drawing, other drawings, block library drawings, vendor content. | B8 |
| BLK-11 | `-INSERT` command-line options | Prompts for block name, insertion point, scale and rotation; `*name` inserts the block exploded (individual parts, definition not added); `name=filename` replaces an existing definition with an external file's definition; `~` opens the file picker. | B6 |
| BLK-12 | Nested blocks | Block references included inside a block definition are nested blocks; the layer-0/ByBlock/ByLayer property rules also govern components of nested blocks. | B2, L17 |
| BLK-13 | Block redefinition | Redefining a block (re-running BLOCK/BEDIT, or `name=file` at INSERT) updates every existing reference; attribute definitions changed in the definition are pushed to references with ATTSYNC/ATTREDEF rather than automatically. | B6, B26 |
| BLK-14 | Lifecycle: layers, purge, explode | Layers used only inside block definitions remain in use and undeletable until the definition is purged. Exploding a reference converts its parts into individual objects (they remain governed by their own layer/ByBlock properties); the definition remains. `Allow exploding` can forbid it. | L6, B3 |
| BLK-15 | `WBLOCK` | Writes objects, a whole block definition, or the entire drawing out to a new DWG file that can be inserted elsewhere as a block; the Write Block dialog lets you choose the source (block / entire drawing / objects) and destination file name; object selection includes a base point. | B32 |
| BLK-16 | Block library drawings | Related blocks can be collected in a dedicated block-library DWG; any drawing can insert blocks from it individually, and inserting the whole library drawing adds all its definitions to the current drawing at once. | B2 |
| BLK-17 | `BEDIT` / Block Editor | A special authoring area where you draw and edit geometry and add parameters and actions; reached with BEDIT, with `BLOCKEDITLOCK=1` it cannot be opened. Commands available only in the editor include BACTION, BPARAMETER, BLOOKUPTABLE, BVSTATE, BVSHOW/BVHIDE, BGRIPSET, BATTORDER, BCONSTRUCTION, BTESTBLOCK, BSAVE, BSAVEAS, BCLOSE, BCPARAMETER (not LT). | B4 |
| BLK-18 | Block authoring workflow | Plan content → create geometry → add geometric/dimensional constraints (not LT) → add parameters → add actions → define parameter properties → test with Test Block → save; constraints and parameters/actions can conflict. | B10 |

### 4.2 Block attributes

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| BLK-19 | Annotative blocks and attributes | Blocks and attribute definitions can be annotative; their references then carry scale representations and may match layout orientation in paper space. | B3, A9, A8 |
| BLK-20 | Attribute definition (`ATTDEF`) | An attribute stores a unique tag, a prompt shown at insertion, and a default value; the Attribute Definition dialog also sets text position, style, height, rotation, justification and annotative behaviour. | B20, B18 |
| BLK-21 | Attribute modes | **Invisible** (not displayed or plotted, stored and extractable; ATTDISP overrides), **Constant** (fixed value, never changes), **Verify** (prompt to confirm value at insertion), **Preset** (default value, no prompt at insertion), **Lock position**, **Multiple lines**, **Annotative**. | B18, B19 |
| BLK-22 | Attaching attributes to a block | Attributes are attached by including the ATTDEF objects in the selection set when defining/redefining the block; a block can carry several attributes provided each tag is unique (the classic CHAIR example: Type, Manufacturer, Model, Cost). | B20, B33 |
| BLK-23 | Attribute values per reference | Each block reference stores its own values; invisible attribute values are still stored and can be extracted to a database/table. | B20, B18 |
| BLK-24 | Attribute visibility `ATTDISP` | Controls visibility overrides for all block attributes in the drawing: Normal (as defined), On (all visible), Off (all invisible); the current state is stored in `ATTMODE`. | B22 |
| BLK-25 | `ATTEDIT` / `-ATTEDIT` | Changes attribute information in block references; filters by block name, attribute tag and/or current value (case-sensitive); one-at-a-time or global; edits the value (change or replace), position, height and other text properties. | B23 |
| BLK-26 | Enhanced Attribute Editor (`EATTEDIT`) | Edits the attributes of an individual block reference (the per-instance editor, opened by double-clicking a block with attributes). | B25, B17 |
| BLK-27 | `BATTMAN` (Block Attribute Manager) | Manages attribute **definitions** for blocks: edit tag, prompt, default, mode, annotative property; remove attributes; change the prompt order; shows instance counts (drawing and current space); Sync updates all instances. Definition edits can reset modes, change text display (alignment, style, height, rotation, width, annotative) and layer/colour/lineweight properties. | B24, B21 |
| BLK-28 | BATTMAN vs EATTEDIT | BATTMAN edits the definition (changes apply to all references if "Apply Changes to Existing References" is set) and does **not** rewrite values stored in individual references; EATTEDIT edits one reference. | B25 |
| BLK-29 | `ATTSYNC` | Applies attribute changes made to a block definition to all block references; does not change values already assigned; removes format/property changes made with ATTEDIT/EATTEDIT, deletes extended data, and may affect dynamic and third-party blocks. | B26 |
| BLK-30 | `ATTREDEF` | Redefines a block and updates associated attributes: new attributes get default values, old attributes keep their old values, attributes dropped from the definition are deleted; also removes ATTEDIT/EATTEDIT format changes. | B27 |
| BLK-31 | `DATAEXTRACTION` | Extracts object properties, block attributes and drawing information to an AutoCAD table or external file, merging external data; the Data Extraction Wizard steps through source drawings/sheet sets, object types, categories, column refinement and output. | B28, B30, B31 |
| BLK-32 | Attribute extraction workflow | Choose blocks only, category Attribute, tick the attribute/property columns, rename display names, refine/sort/hide columns, then insert a table into the drawing or export; settings are saved in a `.dxe` file (2024 and earlier) or `.dxex` (2025+). | B29 |

### 4.3 Dynamic blocks

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| BLK-33 | What a dynamic block is | A block definition with rules and restrictions that control its appearance/behaviour at insert time and on later modification; controls are limited to 2D operations; any existing block can be given these controls. | B9 |
| BLK-34 | Typical uses | Auto-align to a wall or pipe, extra movement grips, multiple insertion points cycled with Ctrl while inserting, flip/mirror option, sizing to standard increments (e.g. door width), tabular family-of-parts lookup. | B9 |
| BLK-35 | Parameters | Added with BPARAMETER: point, linear, polar, XY, rotation, flip, alignment, visibility, lookup (plus base); parameters can expose **custom properties** shown under Custom in the Properties palette. | B4, B13 |
| BLK-36 | Actions | Actions define what happens to geometry when a reference is manipulated: move, scale, stretch, polar stretch, rotate, flip, array, lookup, chain; parameter sets bundle common parameter+action groups (authoring notes, AU handout). | B4, B16 |
| BLK-37 | Visibility states | A visibility parameter enables named visibility states; geometry is hidden or shown per state (BVHIDE/BVSHOW, Visibility States dialog, BVSTATE); a reference grip switches state. | B15, B4 |
| BLK-38 | Lookup tables and actions | A lookup parameter + lookup table associates input parameter values with other specified data (e.g. model or part number); when a reference's parameter values match a row, the lookup property outputs follow; a Lookup Action selects the parameter(s) and table. | B11, B14 |
| BLK-39 | Block Properties Table | One table per block definition; columns are parameters/properties and rows are value sets; a selected block reference can be set to a defined row. | B12 |

### 4.4 Content reuse: palettes, libraries, catalogs

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| BLK-40 | Tool palettes | A tabbed window that organises blocks, hatches and custom tools; palettes can be created from blocks/DesignCenter/drawings, grouped, and tools placed by clicking or dragging into the drawing. | C4 |
| BLK-41 | DesignCenter | Browses drawings, blocks, hatches and other content on local, network, and web locations; shows definition tables (blocks, layers, styles) of any drawing and lets you insert, attach, copy or paste definitions, and redefine blocks in the current drawing. | C1, C3 |
| BLK-42 | Adding content through DesignCenter | Content area navigates drawings → blocks/icons → block thumbnails; drag or right-click to insert/copy; a DWG can be attached as an xref from DesignCenter. | C2, X7 |
| BLK-43 | Content Explorer and Content Browser | AutoCAD's **Content Explorer** (`CONTENTEXPLORER`) indexes specified folders so drawings, blocks and styles can be searched and inserted. **Content Browser** is the AutoCAD Architecture/MEP catalog browser (tool catalogs, e.g. revision-cloud and tag tools). Neither is core to a plan model. | C5, C6, A24 |

---

## 5. External references and underlays

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| XRF-01 | Xref nature | A DWG attached as an external reference is linked, not stored in the host drawing; changes to the referenced file appear when the host is opened or the xref is reloaded. | X1, X12 |
| XRF-02 | Attach vs overlay | **Attach**: if the referenced drawing contains attached xrefs, they appear nested in the host. **Overlay**: if the referenced drawing contains overlaid xrefs, the overlaid nested xrefs do not appear in the host. Nested xrefs cannot be detached directly from the host. | X2, X1 |
| XRF-03 | Path types | Full (absolute) path, relative path, or no path (search by file name in project/support paths); `-XREF PATHTYPE` switches relative/full; `PATH` edits a reference's stored path. | X2, X1 |
| XRF-04 | Attach workflow | External References palette → Attach DWG (or XATTACH); choose one or many files; pick Reference Type (Attachment or Overlay), insertion point, scale and rotation (or Specify On-Screen). | X7, X1 |
| XRF-05 | Xref-dependent layers | Layers/linetypes/styles/blocks brought in by an xref are xref-dependent: named `xrefname\|name` in the host, flagged in DXF (bit 16 = externally dependent, bit 32 = resolved), not freely editable, and saved with SAVEAS. | X3, L18 |
| XRF-06 | Layer 0 in xrefs | Content placed on the xref's layer 0 takes the host's layer 0 properties; put the xref on its own host layer to control its visibility/plotting. | L28 |
| XRF-07 | `VISRETAIN` | 0 = the xref's own layer table takes precedence; changes made to xref-dependent layers in the host are session-only and lost on reopen. 1 (initial value) = host overrides of xref layer settings are saved with the host and persist. Controls visibility, colour, linetype, lineweight and plot styles. | X19 |
| XRF-08 | `VISRETAINMODE` and `XREFOVERRIDE` | `VISRETAINMODE` is a bit-coded choice of which xref-layer properties auto-sync on reload when VISRETAIN=1. `XREFOVERRIDE`=1 treats objects on xref layers as if their properties were ByLayer (so the host layer overrides apply); 0 honours the xref objects' own property assignments. | X20 |
| XRF-09 | Xref layer overrides per viewport | The VP columns of the Layer Properties Manager work for xref-dependent layers too (per-viewport colour/linetype/lineweight/visibility control). | L2, L29 |
| XRF-10 | Load / unload / reload | Unload suppresses loading an xref (keeps the definition, speeds opening); Reload reads the current file again; `-XREF ?` lists reference name, path, type and count. | X2, X1 |
| XRF-11 | Detach vs erase vs bind | Detach removes the xref and marks its definition for deletion (only directly attached xrefs can be detached); Bind converts the xref into a block permanently part of the drawing. | X2, X3 |
| XRF-12 | Bind vs Insert naming | **Bind** renames xref-dependent definitions from `blockname\|definitionname` to `blockname$n$definitionname` so each gets unique names; **Insert** does not alter the definition-table names on insert. Binding a nested xref requires selecting the parent xref too. | X3 |
| XRF-13 | `XBIND` | Adds individual xref-dependent named objects (blocks, text styles, dimension styles, layers, linetypes) to the host's local definition tables without binding the whole xref. | X3 |
| XRF-14 | `REFEDIT` (edit in place) | Edits an xref or block definition directly within the current drawing; you select the reference (and nesting level) and work in place; the Reference Edit dialog names the reference and its nested references. | X21, X22 |
| XRF-15 | `XOPEN` | Opens the selected xref drawing in a new window for direct editing of the source file (as opposed to in-place editing). | X23 |
| XRF-16 | `XCLIP` (clipping) | Crops the display of an xref or block reference to a rectangular, polygonal or polyline boundary; clipping can be on/off, inverted (hide inside instead of outside), and given front/back clip depth; visible clipped boundary is controlled by `XCLIPFRAME`. | X4, X5, X6 |
| XRF-17 | Reference Manager | A standalone utility (not in AutoCAD LT) that inspects one or many drawings for missing reference files, produces a report of all references, and edits paths in bulk; also handles underlays (load/unload, path edits). | X8, X9 |
| XRF-18 | Underlays | DWF, DWFx, DGN and PDF files can be attached as underlays: visual content linked by a path, with object snapping and clipping, like raster images — but unlike xrefs, underlays **cannot be bound** into the drawing. | X10, X11 |
| XRF-19 | PDF and DWF underlay attach | PDFATTACH / the Attach PDF Underlay dialog selects one or several pages and an insertion point, scale and rotation; DWF/DWFx attach selects sheet(s) similarly; the referenced file updates on open/reload. | X12, X15, X16 |
| XRF-20 | Underlay layers | `PDFLAYERS` (PDF) and `ULAYERS` (all underlay types) open the Underlay Layers dialog; all visible layers of an underlay are turned on by default and unneeded ones can be turned off. | X24, X25, X26 |
| XRF-21 | Underlay appearance | Contrast, fade and monochrome can be adjusted (and underlay colour inverted) per instance in the Properties palette or the PDF Underlay contextual tab; adjustments never modify the source file and do not affect other instances. | X13, X14 |
| XRF-22 | Frames for references and underlays | Frame visibility is governed by `FRAME` (0 = frame neither displays nor plots, 1 = displays and plots, 2 = displays only, 3 = settings vary) which sets IMAGEFRAME, DWFFRAME, PDFFRAME, DGNFRAME, XCLIPFRAME and WIPEOUTFRAME to the same value. | X27 |
| XRF-23 | Raster images | `IMAGE` attaches, detaches, loads, reloads and unloads raster images; `IMAGEADJUST` changes brightness/contrast/fade (display-only); `IMAGEFRAME` toggles frames; images default to unitless with a scale factor of 1 and can be scaled to match the drawing. (There is no core command called "PDFIMAGE": PDFs are underlays via PDFATTACH or converted via PDFIMPORT.) | X28, X29 |
| XRF-24 | `PDFIMPORT` | Converts PDF geometry, fills, raster images and TrueType text into drawing objects, either from a selected PDF underlay or from a PDF file. | X17 |

---

## 6. Groups

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| GRP-01 | Groups | Saved sets of objects treated as a unit: clicking any member selects the whole group, and the group can be moved, copied, rotated and modified like a single object; `GROUP` creates, `UNGROUP` dissolves. | G1, G2 |
| GRP-02 | Named vs unnamed groups | Groups can be named (Name option of GROUP) or unnamed; unnamed groups get default names such as `*A1` and are meant for temporary groupings; a group can be selected by typing its name at any Select Objects prompt. | G1, G4 |
| GRP-03 | Overlapping membership | An object may belong to more than one group; selecting an object that belongs to several groups selects all groups it belongs to. | G1 |
| GRP-04 | Group selection and editing | Groups have a Selectable flag (Object Grouping dialog, CLASSICGROUP); to edit individual members you turn group selection off or use grip editing; objects on locked or frozen layers are not selected with the group. | G1, G5 |
| GRP-05 | Group display modes | `GROUPDISPLAYMODE` (initial value 2): 0 = grips on all objects in the selected group; 1 = a single grip at the centre of the grouped objects; 2 = a bounding box around the grouped objects. | G6 |
| GRP-06 | Command-line groups | `-GROUP` exposes list, create/order, add/remove objects, rename, description, selectable flag, explode/ungroup options at the prompt. | G3 |
| GRP-07 | Groups are not blocks and not layers | A group adds no geometry definition, no attribute and no single layer; members keep their own layers and properties; the group is a selection/transform convenience only. | G1 |

---

## 7. Annotation

### 7.1 Text, text styles and fonts

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| ANN-01 | TEXT and MTEXT | Single-line TEXT and multiline MTEXT are the two text objects; `MTEXT` (or `MT`) prompts for a text box with two clicks and opens the In-Place Text Editor with tabs, indents, columns, spell check and a contextual ribbon tab. | A1, A4 |
| ANN-02 | Text style | A name the drawing saves and restores: font name (TrueType family or compiled SHX file), font style, height, effects and annotative/layout-orientation flags. Default style is Standard. | A2, A1 |
| ANN-03 | Fonts: TTF vs SHX | Font Name lists registered TrueType fonts and compiled shape (SHX) fonts in the Fonts folder; a TrueType font offers a font style. SHX fonts can pair with a "Use Big Font" file for Asian text; the order of choosing font/style is a create-style step. | A2, A3 |
| ANN-04 | Text style effects | Height (0 = not fixed by the style, set per object; otherwise all text using the style is that height), Width Factor (less than 1 condenses, greater expands), Oblique Angle (−85 to 85, positive slants right), plus Annotative and Match Text Orientation to Layout. | A3, A2 |
| ANN-05 | Style changes propagate | Changing the orientation or font file of an existing text style makes all text using that style update on regeneration; style names can be up to 255 characters and may use letters, digits, `$`, `_`, `-`. | A2, A3 |
| ANN-06 | MTEXT width and columns | MTEXT has a defined width used for wrapping (edited by dragging the right boundary of the text frame), and optional columns configured in the Column Settings dialog (column type, number, height, gutter). | A40, A1 |
| ANN-07 | MTEXT background mask | An opaque background behind MTEXT: boundary offset factor relative to text height (1.0 suits one line, 1.5 gives wider padding) and fill colour; with multiple columns the mask covers column areas, not the gutter. | A5 |
| ANN-08 | `TEXTMASK` and masks | The Express Tool TEXTMASK hides objects behind selected text/MTEXT by creating a mask object offset behind the text and grouping mask with text so they move together. | A6 |
| ANN-09 | Text frames | Core AutoCAD has no "text frame" annotation property; frames in the drawing are a display aid for references/objects (`TFRAMES` toggles frames of image and wipeout objects; `TEXTMASK` builds a background box). Any boxed note is drawn geometry, not a text attribute. Treat "text frame" as the MTEXT background-mask box in our vocabulary. | A7, A6, A5 |
| ANN-10 | Fields | `FIELD` inserts a field (a live instruction to display data) in any kind of text except tolerances; the Field dialog picks a category and field name (Date & Time, Document, Objects, etc.) and format; `FIELDEVAL` and `UPDATEFIELD` govern when values refresh. | A32, A33, A34 |
| ANN-11 | Where fields live | Fields can be placed in text, MTEXT, table cells, attributes, property-set definitions, object properties and styles; the displayed value is refreshed when the field updates. | A33 |
| ANN-12 | Contextual fields in blocks and xrefs | Contextual fields (`CurrentSheetNumber`, `CurrentSheetTitle`, `CurrentSheetSet`, `CurrentSheetSubSet`, `CurrentSheetCustom`, `CurrentSheetDescription`, `CurrentSheetNumberAndTitle`, `PaperSize`, `PlotScale`, `PlotOrientation`, `PlotDate`, `PageSetupName`, `PlotStyleTable`, `DeviceName`) differ by layout; in blocks/xrefs they are **not** updated on insertion and show the last cached value unless inserted as an attribute (the titleblock pattern). | A35 |
| ANN-13 | Non-contextual fields and sheet-set references | Most fields update in blocks/xrefs (fields in xrefs evaluate against the host). A SheetSet field can name a specific sheet and property such as SheetNumber; if that sheet leaves the sheet set, the field becomes invalid and displays pound signs (####). | A35 |
| ANN-14 | Placeholder sheet fields | Some sheet-set fields can be inserted as placeholders in callout/label blocks; inserting the block from the Sheet Set Manager's Views list fills in the sheet number/title. | A35 |

### 7.2 Annotative objects and scales

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| ANN-15 | Annotative objects and styles | Annotation with one or more representations at different scales instead of separate copies on frozen layers; defined by a paper height/scale plus the scales at which they display. | A8, A9 |
| ANN-16 | Which objects can be annotative | Hatch; single-line and multiline text and text styles; dimensions and dimension styles; geometric tolerances; multileaders and multileader styles; blocks and attribute definitions. **Tables and table styles are not supported** as annotative. | A8, A9 |
| ANN-17 | Annotation scale rule | Each viewport (and model space) has an annotation scale, often equal to the viewport scale; an annotative object displays only in viewports whose annotation scale is assigned to it — if a scale is not assigned, the object does not display there. | A9 |
| ANN-18 | Scale representations | An annotative object can carry several scales; each scale representation may be moved independently of the others; text is driven by the specified paper height. | A9, A8 |
| ANN-19 | Annotation tools and alternatives | Scale list editing (`SCALELISTEDIT`), current annotation scale, visibility of all scales (`ANNOALLVISIBLE`), auto-adding annotation scales (`ANNOAUTOSCALE`); the three documented strategies are multiple copies on per-viewport frozen layers, paper-space annotation at 1:1, or annotative objects. | A8 |

### 7.3 Dimensions

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| ANN-20 | Dimension object and types | A dimension is one object (extension lines, dimension line, arrowheads, text) of a type: linear, aligned, angular, arc length, ordinate, radius, diameter, jogged (plus baseline/continue chains); it can generate a leader automatically when the text does not fit. | A42, A11 |
| ANN-21 | Dimension associativity | Associative dimensions update location, orientation and measured value when the measured geometry changes; non-associative dimensions do not; partially associative = only one extension line is attached. | A13 |
| ANN-22 | Losing associativity | A dimension disassociates when its measured geometry is deleted or exploded ("Dimension disassociated" message); associative support excludes hatches, images, underlays, multiline objects and 2D solids. | A13 |
| ANN-23 | `DIMASSOC` | 0 = exploded dimensions (lines, arcs, arrowheads, text as separate objects); 1 = non-associative dimension object; 2 = associative dimension object. "Make New Dimensions Associative" in Options controls the default. | A14, A13 |
| ANN-24 | `DIMSTYLE` | Creates, modifies, saves and restores named dimension styles (sets of dimensioning system variables); a redefined style regenerates associative dimensions that use it; `-DIMSTYLE` does the same at the prompt. | A12, A26 |
| ANN-25 | Dimension style content | Tabs for Lines, Symbols and Arrows, Text, Fit, Primary Units, Alternate Units, Tolerances; an Annotative flag; saved with the drawing. | A12, A10 |
| ANN-26 | `DIMSCALE` | Scales dimension geometry (text height, arrowhead size) and offsets (extension-line origin offset) relative to the drawing, **not** measured lengths; for model-space plotting set it to the inverse of the plot scale; 0 = automatic scaling for paper-space layouts; annotative dimensions scale by annotation scale instead. | A10 |
| ANN-27 | Dimensions in layouts and `DIMLFAC` | Dimensions can be created in paper space on model-space objects; default associativity holds; `DIMSCALE` and `DIMLFAC` stay at 1.0; for associative paper-space dimensions the viewport display scale is combined with `DIMLFAC` and reported by LIST as a style override; non-associative ones need manual DIMLFAC. | A10 |
| ANN-28 | Dimension overrides | Per-dimension style overrides sit on top of the named style (reported by LIST and the Properties palette); they are how one dimension can carry a different linear factor, text or arrow size without editing the style. | A10 |
| ANN-29 | Annotative dimensions | Annotative dimension styles scale dimensions to the current annotation scale so they display at the right size in layout viewports. | A10 |

### 7.4 Leaders and multileaders

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| ANN-30 | Multileader object | `MLEADER` creates text with leader lines for labels, callouts, bubbles and reference tags: pick arrowhead point, landing point, then type; grip menus add leader segments or additional leaders; double-click edits the text. | A15, A1 |
| ANN-31 | Multileader styles | `MLEADERSTYLE` opens the Multileader Style Manager: landing/leader lines, arrowheads and content. The Content tab switches multileader type between MText and Block; a bubble callout style uses a block such as Circle as its content. | A16, A15 |

### 7.5 Tables

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| ANN-32 | Table object | Rows and columns of cells; after creation you can resize rows/columns, merge and unmerge cells and create table breaks. | A18 |
| ANN-33 | Table styles | `TABLESTYLE` creates/modifies table styles controlling background colours, margins, borders, text and other characteristics; the current table style determines the look of new tables. | A17 |
| ANN-34 | Table data links | `DATALINK` links a table to an Excel sheet (whole sheet, range, row, column, cell); the Data Link Manager lists links and their validity; Excel formatting is not preserved in the linked table. | A19, A20 |
| ANN-35 | Tables are not annotative | Table objects and table styles are excluded from annotative objects; they must be placed in paper space or sized by layer/scale practice. | A8 |

### 7.6 Revision clouds, revision tags, centre marks, multiline styles

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| ANN-36 | `REVCLOUD` | Creates a revision cloud from two corners, polygonal points, drag, or by converting a closed object (circle, polyline, etc.) to highlight parts of a drawing being revised; arcs can be uniform or varying. | A22, A21 |
| ANN-37 | Revision cloud properties | `REVCLOUDPROPERTIES` changes the approximate chord length for the arcs of a selected cloud (default derived from the first cloud's size); clouds carry a revision level; since AutoCAD 2026.1 `REVCLOUDLAYER` names the layer new clouds are created on. | A23, A41, A25 |
| ANN-38 | Revision tags | In AutoCAD Architecture/MEP revision clouds and tags are tool-palette/Content Browser tools; a tag symbol is a block reference controlled by annotative scaling. Core AutoCAD ships no separate revision-tag object — a tag is a block with attributes/fields. | A24 |
| ANN-39 | `CENTERMARK` and `CENTERLINE` | Dimensioning references to the centre of a circle/arc and to axes of symmetry between two line segments; both are associative (they follow their geometry) and can be disassociated or reassociated; `DIMCENTER` is the older centre-mark command. | A26, A27 |
| ANN-40 | Centre mark/centreline control and limits | Centre-mark size, extension line scaling/font and suppression of extensions are controllable; the feature set explicitly has **no annotative scaling and no dimension-style support** and is aimed at drawings printed from model space or annotated in paper space. | A26 |
| ANN-41 | Multiline styles (`MLSTYLE`) | Controls the number of parallel line elements, each element's offset, colour, linetype and lineweight, plus joints, end caps (line, outer arc, inner arc, butt) and fill/background; MLINE draws multilines from the style, MLEDIT modifies them. | A37, A36, A38 |
| ANN-42 | Annotation monitor (`ANNOMONITOR`) | When on, a yellow warning badge displays on all **non-associative dimensions and leaders**; values: 0 off; 1/-1 on/off toggled from the status bar; 2/-2 on/off where -2 automatically changes to 2 on a Model Documentation edit/update event; initial value -2, saved in the drawing. | A28 |

### 7.7 Spelling and annotation housekeeping

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| ANN-43 | `SPELL` | Checks spelling across the drawing: single-line and multiline text, dimension text, multileader text, block attribute values and text within xrefs; a misspelled word is highlighted and the view zooms to it. Scope can be entire drawing (model space then each paper-space layout), or selected text. | A29, A30 |
| ANN-44 | Spell-check settings | Check Spelling settings choose which object types are included (dimension text, block attributes, xrefs/nested references) and which main/custom dictionaries are used. | A31 |
| ANN-45 | Annotation and scale in the paper-space idiom | Autodesk's own three methods (annotation in paper space at 1:1, annotative objects, frozen-layer copies) are the vocabulary Scarpa's v0 paper-space model already implies: at 1:1 paper space, annotation size is literal and no scale list is needed. | A8 |
| ANN-46 | Fields and honesty | A field is a deferred computation shown as text; when its source disappears it displays #### rather than a stale value — a useful honesty precedent for derived annotations such as schedule totals. | A35 |
| ANN-47 | Dimension text vs measured value | Dimension text is the measured value by default but can be overridden; an override that disagrees with geometry is exactly the kind of transcription discrepancy the paper loop must surface, not copy silently. | A10 |
| ANN-48 | Annotation monitor as precedent | AutoCAD's own warning badge for non-associative dimensions/leaders is an existing precedent for Scarpa's "this annotation no longer follows its geometry" marks. | A28 |
| ANN-49 | Spell check as a defect check | Spell check is a deterministic text check over text entities, dimension text, multileader text, attribute values and xrefs; the same scope list is a good checklist for our text audit. | A30 |
| ANN-50 | Revision clouds as markup geometry | A revision cloud is closed polyline-like geometry with a revision level; it is mark-up, not building geometry, and belongs on a revision/markup layer. | A22, A23 |

---

## 8. Sheets, layouts, views and sheet sets

| ID | Feature | AutoCAD semantics | Source |
| --- | --- | --- | --- |
| SHT-01 | Model space and paper space | Geometry is drawn in model space at full size; a named **layout** (paper space) presents scaled views of model space on a sheet and holds the sheet-level annotation. `TILEMODE` switches between them. | S1, S3 |
| SHT-02 | Layout | A 2D working environment for a drawing sheet: titleblock, scaled views through layout viewports, tables, schedules, notes and dimensions; layouts sit on tabs beside the Model tab; a drawing can carry several layouts (A1 plan, A3 details, …). | S1, S3 |
| SHT-03 | Layout page setup | Each layout stores its own page setup (sheet size, orientation and output settings); managed by `PAGESETUP` / Page Setup Manager. | S1, S8 |
| SHT-04 | Paper-space annotation at 1:1 | Annotation added in paper space is drawn at sheet size (1:1) and needs no scale factor; Linetypes and linewidths can differ between model and paper space (PSLTSCALE). | S3, S2 |
| SHT-05 | `LAYOUT` | Creates and modifies drawing layouts (new, rename, copy, delete, import from template, set current). | S2 |
| SHT-06 | `MVIEW` | Creates and controls layout viewports: rectangular corners, On/Off, Lock, Polygonal, Object, Fit, etc.; `MAXACTVP` limits how many viewports are active (displayed) at once. | S5 |
| SHT-07 | Layout viewports | Each layout viewport is "like a closed circuit TV monitor" of model space at a specified scale and orientation; one or more per layout; created, scaled and placed in paper space. | S4 |
| SHT-08 | `VPORTS` / `-VPORTS` | Creates multiple viewports in layouts (and tiled viewport configurations in model space); the number and arrangement of viewports is a viewport configuration. | S6 |
| SHT-09 | Viewport scale and annotation scale | A viewport's scale is chosen from the standard scale list or set custom; the viewport also has an annotation scale (often the same value) that governs which annotative objects display there. | S4, A9 |
| SHT-10 | `VPCLIP` and non-rectangular viewports | Layout viewports can have non-rectangular boundaries (polygonal/object from MVIEW); VPCLIP redefines an existing viewport's clipping boundary so the sheet masks model geometry to the drawn outline. | S4, S5 |
| SHT-11 | Locked viewports | Every layout viewport has a **Display Locked** property (Properties palette, right-click menu, ribbon Layout Viewports tab, status bar) that prevents accidental panning and zooming while still allowing editing inside the viewport. | S4 |
| SHT-12 | `MVSETUP` | On a named layout in paper space, MVSETUP inserts a title block into the drawing and creates a set of layout viewports inside the titleblock area using a global scale ratio between the titleblock and model-space drawing; it prepares page settings too. | S7 |
| SHT-13 | Viewport layer and overrides | The layer palette's VP Freeze/VP Colour/VP Linetype/VP Lineweight/VP Transparency/VP Plot Style columns override layer properties for the current viewport; since AutoCAD 2027 new viewports are created on the layer named by `VIEWPORTLAYER`. | L2, L29, A41 |
| SHT-14 | Page Setup Manager | Lists the current layout (or sheet set), and lets you create, modify, import named page setups and assign them to layouts; named page setups let one layout be plotted several ways or several layouts share output settings. | S8, S9 |
| SHT-15 | Plot settings in a page setup | Paper size/orientation, plot scale, plot style table (CTB/STB), plot options (plot lineweights, lineweight scaling, plot styles), plot stamp; the Plot dialog runs a plot immediately with the same settings. | S9, T8, T12 |
| SHT-16 | Named views and view categories | `VIEW` / `VIEWMANAGER` saves and restores named views (area/boundary of the drawing, plus view/clipping properties); model views and layout views are separate; `-VIEW` lists names, including the space each belongs to; a named view can be assigned a view category (New/Edit View dialog) such as Elevations. | S11, S12, S13 |
| SHT-17 | Drawing templates (`DWT`) and view templates | Plain AutoCAD's reusable template is the drawing template file (`.dwt`), which stores default settings, styles, layers, layouts and other data for new drawings. "View templates" proper are an AutoCAD Architecture/MEP concept; for our product DWT-like plan templates cover the need. | S13, L1 |
| SHT-18 | Sheet Set Manager | Manages multiple drawings as a **sheet set**: a sheet is a selected layout from a drawing file; a sheet set is a named collection of sheets from several drawing files, managed, transmitted, published and archived as one unit. | S10 |
| SHT-19 | Sheet-set data file (DST) | Sheet-set structure (sheets, subsets, views, custom properties and their fields) lives in a sheet-set data file (`.dst`) separate from the DWGs; AutoCAD's "modify sheets from the open sheet set" rule exists so all sheet-set data and fields stay in sync. | S10 |
| SHT-20 | Sheet subsets | Subsets are nested groupings inside a sheet set, typically by discipline (e.g. Structural) or review status; sheets and subsets can be reordered by dragging in the tree. | S10 |
| SHT-21 | Sheet views and view categories | Views are placed on sheets from the drawing and grouped into (nestable) view categories such as Elevations; they can be displayed by category or by the sheet they sit on. | S10 |
| SHT-22 | Importing layouts as sheets | A layout from any drawing can be imported into a sheet set as a numbered sheet; open sheet sets let you add sheets and renumber. | S10 |
| SHT-23 | Sheet custom properties | The sheet set, each subset and each sheet carry properties (number, title, description, custom properties) that titleblock and callout fields read through the `CurrentSheet*` / `SheetSet*` fields. | A35 |
| SHT-24 | Fields referencing sheets | Sheet-set fields pick a sheet set + sheet + property (e.g. SheetNumber, SheetTitle) and update when the sheet set changes; `CurrentSheet*` fields are contextual to the sheet holding the titleblock; placeholder fields in callout/label blocks fill in when the block is inserted from the Sheet Set Manager's views list. | A35 |
| SHT-25 | Invalid fields | When a referenced sheet is removed from the sheet set, its fields become invalid and display pound signs (####) rather than keeping a stale value. | A35 |
| SHT-26 | Sheet list table | A sheet list table is a table whose cells are sheet-set fields (sheet number, title, issue, custom properties); update fields after changing the sheet set so the list matches. | A35, S10 |
| SHT-27 | Titleblocks | In AutoCAD a titleblock is a block (often with a drawing border and viewport frame) inserted in paper space; sheet-specific values are **attributes** holding contextual fields (`CurrentSheetNumber`, `CurrentSheetTitle`, …) so the block's visible text follows the layout it sits in. | A35, S7 |
| SHT-28 | Publishing and transmitting sheet sets | The Sheet Set Manager can publish, transmit and archive the whole sheet set as a unit; subsets, sheet list and fields travel with it. | S10 |
| SHT-29 | Paper-space model for Scarpa v0/v1 | The v0 contract is a 1:1 paper-space plan (the sheet is the world) with sheets to come later; the AutoCAD model/paper split and the annotative-scale mechanism are what we will have to map when model-space-at-scale arrives. | S1, A8 |

---

## 9. Layers and references in DXF/DWG: the codes we must read and write

| ID | DXF/DWG carrier | Meaning | Source |
| --- | --- | --- | --- |
| DXF-01 | LAYER table record (group codes) | 100 subclass marker (AcDbLayerTableRecord); 2 layer name; 70 flags; 62 colour number; 6 linetype name; 290 plotting flag (0 = do not plot); 370 lineweight enum; 390 handle of the PlotStyleName object; 347 handle to a Material object. | L18 |
| DXF-02 | LAYER flags (group 70) | Bit 1 frozen; bit 2 frozen by default in new viewports; bit 4 locked; bit 16 externally dependent on an xref; bit 32 (with 16) xref successfully resolved; bit 64 referenced by at least one entity at last edit. | L18 |
| DXF-03 | Layer colour and off state | Group 62: colour number; a **negative** value means the layer is off. Group 420 carries a 24-bit true colour on an entity (lowest byte blue, middle green, third red, top byte zero); group 430 is a colour name; group 440 is a transparency value. | L18, L19 |
| DXF-04 | Entity colour / linetype defaults | Group 62 colour: 0 = BYBLOCK (floating), 256 = BYLAYER, omitted = BYLAYER. Group 6 linetype name: `BYBLOCK` = floating, omitted = BYLAYER. Group 48 = linetype scale (default 1.0). | L19 |
| DXF-05 | Entity lineweight and visibility | Group 370 = lineweight enum (16-bit integer; measurable values are hundredths of a millimetre, with the special BYLAYER/BYBLOCK/DEFAULT codes); group 60 visibility (0 visible, 1 invisible). | L19, L18 |
| DXF-06 | Xref-dependent layers in DXF | Xref-dependent layers are written during SAVEAS and their associated linetype name is always CONTINUOUS in the DXF file; the xref dependency itself is flag bit 16. | L18 |
| DXF-07 | Xref table handle | Xref bind naming uses a vertical bar for xref-dependent names (`blockname\|definitionname`) and dollar-n for bound names (`blockname$n$definitionname`), so a DXF/DWG round trip must keep the vertical-bar-style names recognisable as external. | X3 |
| DXF-08 | Underlay DXF object | DGNUNDERLAY, DWFUNDERLAY and PDFUNDERLAY share the UNDERLAY group codes; the distinction is group 0's object name. | X18 |
| DXF-09 | DWG vs DXF | DWG is the native drawing database (layer table, block definitions, xref definitions, layouts, dictionaries); DXF is the documented interchange view of the same tables/objects, with the LAYER table and common entity codes above. Our exchange path must read/write both and never silently drop a property that DXF can express. | L18, L19 |

---

## 10. Triage for a 2D building-plan product (P0 / P1 / P2 / SKIP)

The product: an exact 2D plan (Blood) with `confirmed` / `proposed` state, paper↔plan translation, deterministic SVG/plot and DXF/DWG exchange, the architect as controller. "P0" is what v1 cannot ship without; "P1" is v1.x; "P2" is later/selective; "SKIP" means do not build it (refuse or flag instead).

| ID | AutoCAD feature | Why it does or does not earn its place in our loop | Verdict | Source |
| --- | --- | --- | --- | --- |
| PRI-01 | Layer table: name, colour (ACI + true colour), linetype, lineweight, plot/no-plot, on/off, locked | The organising backbone of every architectural drawing and of the v0 contract; every DWG/DXF carries it and every issued plot depends on it. | **P0** | L1, L2, L18 |
| PRI-02 | Layer 0 + ByLayer/ByBlock/ByEntity resolution | Without it blocks and xrefs render inside-out and a DXF round trip repaints the drawing; layer 0 is an invariant. | **P0** | L17, L21 |
| PRI-03 | Layer panel with inline toggles, current layer, guards | The single most-used AutoCAD surface; architects live in it; a plan tool without it feels broken. | **P0** | L2, L3 |
| PRI-04 | Entity-level property overrides preserved (and shown as overrides, not as layer truth) | Imported drawings are full of overrides; dropping or "normalising" them silently would be a lie. | **P0** | P8, T1 |
| PRI-05 | Freeze/thaw distinct from off; New-VP freeze flag | Needed for faithful read/write; the on-screen/plot difference between off and frozen is subtle — keep the flag, expose "off" first. | **P1** | L2, L18 |
| PRI-06 | Layer states (named snapshots with restore checklist) | Architectural drawings have standard working views (structure, services, furniture, issue); cheap to store on the plan and a big usability win. | **P1** | L7, L8 |
| PRI-07 | Layer filter box and property filters in the layer panel | Real plans have 30–150 layers; a text filter earns its place fast; property filters are a refinement. | **P1** | L10, L11 |
| PRI-08 | Layer translation map on import (LAYTRANS-like) | The agent's transcription job: map a consultant's layer names to our scheme, propose the map, architect confirms it as a named edit. | **P1** | L13, L14 |
| PRI-09 | CAD Standards / `.dws` checker | Office standards governance is a large-firm concern and duplicates the layer-map workflow; skip the DWS machinery. | **P2** | L26 |
| PRI-10 | Viewport layer overrides (VP Freeze, VP Colour, …) | Only matters once layouts/viewports exist; useful for one plan fitting several sheets. | **P2** | L2, L29 |
| PRI-11 | Bulk layer tools (LAYISO, LAYOFF, LAYFRZ, LAYLCK, LAYON, LAYTHW) | LayISO ("show only what I picked") is a daily move when checking a plan; the rest are cheap variants. | **P1** | L16 |
| PRI-12 | Layer cleanup (LAYMRG, LAYDEL, LAYCUR, COPYTOLAYER) | Needed when consolidating imported drawings; LAYMRG/LAYCUR first, LAYDEL last. | **P1** | L27, L16 |
| PRI-13 | Plot style tables (CTB/STB) and layer plot styles | Legacy drawings rely on CTB to decide plotted weight/colour; supporting the full style engine is a rabbit hole. Recognise the record, plot object/layer lineweight, flag the CTB/STB dependency `not claimed`. | **P2** | T12, L18 |
| PRI-14 | Simple linetype patterns read from the drawing's LTYPE definitions (continuous, dashed, hidden, center, dot, dashdot) | Dashed/hidden/centre lines carry architectural meaning (above cut, hidden, centreline, grid); patterns are small and exact in paper mm. | **P0** | T1, T4, T5 |
| PRI-15 | Linetype scale variables (LTSCALE, CELTSCALE, PSLTSCALE, MSLTSCALE) | In the 1:1 paper-space model they reduce to paper-mm patterns; their real meaning arrives with model-space-at-scale and viewports. Store them, apply them when model space exists. | **P1** | T1, T6, T7 |
| PRI-16 | Standard lineweight list, DEFAULT, 0 = thinnest, exact plot widths, LWT display | Lineweight hierarchy is the drawing's grammar (cut vs elevation vs annotation); exact plotting is a v0 promise. The LWT screen preview (model pixels vs paper mm) is a P1 convenience. | **P0** (plot) / **P1** (display) | T8, T9 |
| PRI-17 | Complex linetypes (text/shape in the pattern) | Rare and renderer-dependent; draw a continuous line and flag the linetype as not rendered honestly. | **P2** | T4 |
| PRI-18 | Properties panel (current properties with nothing selected; all for one; common for many; ByLayer vs override source) | The second most-used AutoCAD surface; it is where the architect reads and controls truth per entity. | **P0** | P1, P2 |
| PRI-19 | Match properties (MATCHPROP), Set ByLayer, Layer Match (LAYMCH) | Cheap, familiar ways to fix an entity's style and clean up imported drawings; deterministic and easy to audit as named edits; the MATCHPROP settings popover is optional. | **P1** | P4, P5, P8, P7 |
| PRI-20 | Quick Select (QSELECT by type, property, operator, value) | The reliable way to build a selection like "all TEXT on A-ANNO-TEXT"; needed for batch confirm/style operations. | **P1** | P9 |
| PRI-21 | "COPYPROPERTIES" as a separate command | It is MATCHPROP in AutoCAD; one name, one behaviour. | **SKIP** | P4, P6 |
| PRI-22 | Block definitions and references (base point, scale, rotation, layer, name) | Door/window symbols, furniture, grids bubbles, north points and section markers are blocks; a plan product without blocks forces exploding, which loses meaning. | **P0** | B1, B2, B8 |
| PRI-23 | Nested blocks resolution | Titleblocks and composite symbols nest blocks; the resolver must walk them and apply the same property rules. | **P0** | B2, L17 |
| PRI-24 | Non-uniform block scale and mirrored references | Real drawings use mirrored door swings and stretched symbols; non-uniform scale turns arcs/circles into ellipses, so v1 must either handle conics or refuse and flag — never distort silently. | **P1** | B8, B3 |
| PRI-25 | Insertion units and INSUNITS (declare units, auto-scale ratio, unitless) | Unit mistakes are the classic silent lie (mm vs m vs inches); read INSUNITS and block units, declare the result, refuse to guess. | **P0** | B7, S14 |
| PRI-26 | Block attributes (ATTDEF + values + modes), per-reference editing (EATTEDIT-like), ATTDISP visibility | Door numbers, room tags, window types and titleblock fields are attributes; they are the bridge from symbols to schedules. Architects edit tags constantly, and showing invisible attributes on demand prevents "missing" data. | **P1** | B18, B20, B22, B23, B25 |
| PRI-27 | Block definition management (BATTMAN, ATTSYNC, ATTREDEF) | Redefining a symbol and pushing definition changes to references as an explicit, counted edit is high value and matches our named-edit journal. | **P1** | B24, B26, B27 |
| PRI-28 | Attribute extraction / DATAEXTRACTION-style schedules | Counts and schedules (doors by type, windows by size) are a core reason to have a computable plan; our register line fits naturally (counts = DERIVED). | **P1** | B28, B29, B31 |
| PRI-29 | Block editor (BEDIT) and WBLOCK, block library DWG | Editing a definition in place with "N references will update", and exporting a block as a DWG for reuse, both follow from the block model. | **P1** | B4, B32, B2 |
| PRI-30 | Dynamic blocks: read and preserve evaluated geometry | Incoming DWGs contain dynamic blocks (door widths, visibility states); read the evaluated anonymous geometry and flag the dynamic parameters as not interpreted. | **P1** | B9, B11 |
| PRI-31 | Dynamic blocks: authoring parameters, actions, visibility states, lookup tables | A whole parametric engine inside blocks, with opacity outside AutoCAD and 2D-only controls; our parametrics belong in the exact plan kernel, not inside opaque symbols. | **SKIP** | B9, B10, B16 |
| PRI-32 | Tool palette / block library palette | The insertion surface for blocks: thumbnails, drag or click, scale/rotation, recent and library folders. | **P1** | C4 |
| PRI-33 | DesignCenter, Content Explorer, Content Browser | DesignCenter-style cross-drawing browsing is superseded by our block palette; Explorer/Browser indexing is desktop file-management machinery. | **SKIP** | C1, C5, C6 |
| PRI-34 | Groups (named/unnamed, selectable, bounding box) | Useful for moving a furniture set together, but blocks do the semantic job better; preserve groups on read, expose named groups later. | **P1** | G1, G6 |
| PRI-35 | Xrefs: attach/overlay, path types, load/reload, bind/insert, edit in place, VISRETAIN, Reference Manager | A plan model is one authoritative document; live linked references, session-layer overrides and edit-in-place fight that. Instead: resolve/flatten xrefs on import with `xref\|layer` provenance and clip applied, and flag unresolved references. | **P1** (flatten on import); live xref system **SKIP** | X1, X19, X5 |
| PRI-36 | Underlays (PDF/DWF/DGN attach, fade/contrast, underlay layers, frames) and raster images | Paper-in is our own sensor's job (deterministic vector/raster parse with calibration and residual), not AutoCAD's underlay viewer; underlay objects as live references are not part of the plan. | **SKIP** (as AutoCAD objects) | X10, X13, X28 |
| PRI-37 | PDF vector/text import (PDFIMPORT-equivalent) | Highly relevant to the paper loop — but owned by `scarpa-sense` and the PDF/vectorisor research, not by the annotation model. | **P1** | X17 |
| PRI-38 | TEXT + text style (font, height, width factor, oblique, rotation, style per object) | Room names, notes, dimensions and tags; v0 already carries position/height/rotation/text. Styles add the shared typographic record. | **P0** | A2, A3 |
| PRI-39 | MTEXT (paragraphs, defined width wrap, alignment) | Most imported architectural notes and room names are MTEXT; basic wrapping is table stakes; columns and masks can wait. | **P0** | A1, A39 |
| PRI-40 | Fonts: bundled TrueType (P0) vs SHX shape fonts (P1, declared substitution) | Existing drawings use `romans.shx`, `simplex.shx`, etc.; we cannot embed every SHX, so substitute with a declared mapping and state it, never silently change metrics. | **P0** (TTF), **P1** (SHX mapping) | A2, A3 |
| PRI-41 | MTEXT columns, background masks, inline formatting codes, TEXTMASK/TFRAMES | Cosmetic and renderer-specific; keep raw text, strip or flag codes; background mask is a P2 nice-to-have. | **P2** | A5, A40, A4 |
| PRI-42 | Fields (date, document, object properties) | Most field categories are volatile metadata (dates, file names) or sheet-set machinery; v1 derives values from the plan instead. | **P2** | A32, A33 |
| PRI-43 | Annotative objects, annotation scales and annotative blocks | Powerful in model-space sheets; the v0/v1 paper-space 1:1 model does not need scale lists. When model space + viewports arrive, read the right representation per scale. | **P2** | A8, A9, B3 |
| PRI-44 | Dimensions: read, recompute, compare with stored text; declared dimensions anchored to entity IDs / exact points with style + overrides | Imported dimensions are claims about geometry; recomputing and flagging disagreement is exactly the translator's value. Scarpa already anchors Phase 5 dimensions to stable IDs; a dimension derived from exact geometry (and flagged when disassociated) beats AutoCAD's DIMASSOC because the dependency is exact. | **P1** | A11, A10, A13, A14 |
| PRI-45 | Annotation monitor (flag non-associative dimensions and leaders) | Its single idea — visibly mark annotations that no longer follow geometry — is directly reusable as a P1 honesty check. | **P1** | A28 |
| PRI-46 | Multileaders and leaders (arrow, landing, text/block content, style) | Keynotes, door/window tags and callout bubbles are everyday plan annotation; the leader is a simple anchored object. | **P1** | A15, A16 |
| PRI-47 | Tables and table styles (schedules, revision tables) | Schedules are better generated from the model than hand-drawn as free tables; still, read/emit TABLE entities and offer a simple table for revision lists. | **P1** | A17, A18 |
| PRI-48 | Excel data links (DATALINK) | Mutable external data cannot be part of a deterministic issued sheet; flag the link, do not evaluate it. | **SKIP** | A19, A20 |
| PRI-49 | Revision clouds | The architect's redline language and the visual carrier of the paper feedback loop; geometry is simple and deterministic. | **P1** | A21, A22, A23 |
| PRI-50 | Revision tags | Just a block with attributes/fields; no special object needed. | **P2** | A24 |
| PRI-51 | Centre marks and centrelines | Useful for columns and circular features; simple associative annotation, but a v1 plan can be issued without it. | **P2** | A26, A27 |
| PRI-52 | Multiline styles (MLINE) | Walls drawn as parallel multiline objects are a legacy drafting artefact; preserve geometry as plain lines, flag the style. | **P2** | A37, A38 |
| PRI-53 | Spell check | Nice quality check over text, dimension text, attribute values; deterministic and cheap once text extraction exists. | **P2** | A29, A30 |
| PRI-54 | Model space / paper space and layouts | The phase scope names sheets/layouts; v0 is 1:1 paper, v1.x adds layout tabs and sheet composition. | **P1** | S1, S3 |
| PRI-55 | Viewports (scale, lock, VPCLIP, MVSETUP) | Needed for multi-scale sheets (1:100 plan, 1:20 detail); scale and lock are the essential two; MVSETUP-style titleblock + viewport layout wizard is a convenience. | **P1** | S4, S7, S11 |
| PRI-56 | Page setups and plot settings | A deterministic plot to PDF/SVG at a declared paper size and scale is core; named page setups are the reusable form. | **P1** | S8, S9 |
| PRI-57 | Named views and view categories | Convenient navigation and sheet-view bookkeeping; not needed while a plan is one sheet. | **P2** | S11, S12 |
| PRI-58 | Sheet Set Manager (.dst, subsets, sheet list, publishing) | Valuable once a project has many sheets in many files; for our single-plan model, sheets live in the plan and the sheet set becomes a derived index — not a separate file. | **P2** | S10 |
| PRI-59 | Titleblocks as blocks with attributes and sheet fields | Every sheet needs one, and block+attribute+field is the exact mechanism that makes sheet number/title change once and propagate. | **P1** | A35, S7 |
| PRI-60 | Drawing templates (DWT-like plan templates) and AEC view templates | Plan templates (layers, linetypes, text/dim styles, titleblock, sheet sizes) are the honest way to start a drawing; AEC view templates are vertical-product machinery. | **P1** (plan templates), **SKIP** (AEC view templates) | S13, L1 |

---

## 11. Minimal layer, annotation and block support for v1

"v1" here means the first paper-loop release after v0 that still works in **paper coordinates (1:1 sheet = world)** but must now read and write real architectural DXF/DWG plans honestly. The v0 `scarpa.plan/1` layer is already `{name, color, lineweight_mm, linetype, visible, locked}`; v1 extends it additively without breaking v0 readers.

| ID | v1 minimal capability | What it contains / rule | Source / precedent |
| --- | --- | --- | --- |
| V1-01 | Layer record (v1) | Add `plot: bool` and `frozen: bool` to the v0 layer, keep `visible` as "on/off" (AutoCAD Off ≠ Frozen: both invisible on screen, but a frozen layer is not regenerated and cannot be current); optional `description`, `transparency`, `aci`. Colour stays `#RRGGBB` (covers ACI→RGB and true colour); keep the original ACI byte as optional if the DXF must be written back. | L2, L18 |
| V1-02 | Layer 0 invariant | Layer `0` always exists, cannot be renamed or deleted, is the default layer for new entities, and is what block content on layer 0 inherits from. A `Defpoints` layer is read as an ordinary layer with `plot=false` (reserved name, cannot be deleted). | L4, L5, L20 |
| V1-03 | Entity property resolution | Each entity has optional overrides `color_byblock`, `linetype`, `lineweight_mm`, `override` flags; absent = ByLayer. Resolution order: explicit entity value → (if in a block) block reference value for ByBlock → layer value. Render/plot uses the resolved value; Properties shows both "ByLayer" (source) and the resolved value. | L17, L21, L19 |
| V1-04 | Linetype table in the plan | Plan-level linetypes `{name, description, pattern_mm: [dash, gap, dot…]}` loaded from the drawing's LTYPE definitions on import; built-in definitions for continuous, dashed, hidden, center, dot, dashdot as the fallback (explicitly named as fallback in provenance). Pattern rendered in paper mm; complex linetypes flagged and drawn continuous. | T1, T4, T5 |
| V1-05 | Lineweight vocabulary | Standard AutoCAD values (0.00–2.11 mm) as the allowed `lineweight_mm` set plus `"default"` (0.25 mm), `"bylayer"`, `"byblock"`; 0 plots at the thinnest hairline. Reject non-standard values with a typed refusal or normalise and declare. | T9, T10 |
| V1-06 | Current layer and draw discipline | A `current_layer` on the plan; new entities land on it; off/frozen layers cannot be current (Set/Make turns an off layer on; frozen must be thawed first — or our UI explains and offers thaw). Locked current layer refuses new geometry. | L3 |
| V1-07 | Layer commands as named edits | `layer-new`, `layer-rename` (updates every entity reference in the same journal entry), `layer-delete` (refuses if used/0/current/Defpoints with the AutoCAD reason words), `layer-merge` (moves entities, deletes source), `layer-set` (current), `layer-toggle` (on/off), `layer-freeze`, `layer-lock`, `layer-plot`, `layer-match`, `set-by-layer`. Each is one undoable named edit with affected ids. | L6, L27, P8 |
| V1-08 | Layer map on import | A declared mapping `{source_layer → target_layer, default_properties?}` applied as a named edit; the agent proposes the map over the sensed/imported layer names and the architect confirms it. Mapped-away layers remain in provenance (`from_layer`). | L13, L14 |
| V1-09 | Issued-plot rule for layers | Layers with `plot=false` never appear on an issued sheet (they may appear ghosted in working views). `PROPOSED` entities print dashed/violet with the PROPOSED marker and never styled as issued. | L2, README |
| V1-10 | Text style record | Plan-level text styles `{name, font_family, bold/italic, width_factor, oblique_deg, fixed_height_um (0 = per object), annotative: bool (stored, unused in v1)}`; a default "Standard" style; per-entity style reference. | A2, A3 |
| V1-11 | TEXT entity | v0 already carries `position_um, height_um, rotation_mdeg, text`; v1 adds `style`, alignment/justification (left/centre/right × baseline), width factor via style, measured extents from bundled font metrics. TEXT remains an exact string (FACTS from source; content edit is a named edit). | v0 contract, A2 |
| V1-12 | MTEXT entity (basic) | Paragraphs separated by `\P`, defined wrap width `width_um`, attachment point (top-left etc.), style, line spacing factor; wrapped lines laid out deterministically by the same metrics. Inline formatting codes are preserved raw and flagged as not rendered (no silent stripping). | A1, A39 |
| V1-13 | Fonts and substitution | Bundle a small declared TTF set for byte-deterministic plot; any imported style whose font is not bundled is rendered with a declared substitute and the substitution is recorded on the style and printed in the report (`font substituted: romans.shx → …`). No guessing of SHX metrics. | A2, A3 |
| V1-14 | Imported dimensions are claims, not facts | A dimension read from DXF keeps its definition points, stored text/override and style; the kernel recomputes the measured value exactly from the anchor points. If stored text contradicts the measurement (or is a text override), the entity is flagged `discrepancy` and cannot be accepted silently. | A10, A11 |
| V1-15 | Declared dimensions anchored to exact ids | A new dimension references entity ids or exact points; its value is derived (register `DERIVED`), updates on `move`, and shows the annotation-monitor mark when an anchor is gone (`disassociated`). Style carries the minimal dial: text height, arrow size, extension offset/extension, precision, unit suffix, linear factor (default 1). | A13, A14, A28 |
| V1-16 | Leaders / multileaders (minimal) | Arrow tip (anchored point or id), one or more leader vertices, landing length, and text content or a block reference (bubble); stored as annotation entities; move updates landing/text; text can be confirmed/proposed like any other. | A15, A16 |
| V1-17 | Revision clouds and revision tags | Cloud = closed polyline of arcs (arc chord length, revision level, optional tag `{letter, text}`), belongs to a markup/revision layer; tag is a plain block reference with attributes. Clouds never count as building geometry in reports. | A21, A23, A24 |
| V1-18 | Block definitions and references (minimal) | Definition `{name, base_point_um, entities[], attributes[]}`, reference `{name, at_um, scale_x, scale_y, rotation_mdeg, layer, attributes{tag:value}}`. Blocks nest (definition may contain references). Insertion scale multiplies geometry exactly in the kernel; non-uniform scale of arcs/circles is either represented as ellipse arcs or refused with a typed reason (v1 may refuse). | B1, B2, B8, L17 |
| V1-19 | Block attribute model | Attribute definitions `{tag, prompt, default, visible, constant, verify, preset, multiline, position, height, style}`; values on each reference. Invisible attributes are stored and shown on demand (eye toggle). Constant attributes are fixed. `attsync`-like "sync definition" updates the definition and reports how many references changed (values preserved). | B18, B20, B24, B26 |
| V1-20 | Block lifecycle edits | `block-insert`, `block-edit-definition` (counts and updates all references in one named edit), `block-explode` (emits the component entities as `PROPOSED`, preserving overrides), `block-export`/`block-import` (single-block DWG/DXF file, WBLOCK-like), `block-rename` (updates references). Dynamic-block input keeps its evaluated geometry and records `dynamic: not interpreted`. | B4, B32, B9 |
| V1-21 | Units and scale honesty | The plan stays in paper µm; a block or drawing inserted with a different `INSUNITS` carries a declared unit on its definition. The ratio is applied and printed (e.g. "block unit mm, drawing unit m → scale 0.001") or refused; nothing is auto-scaled silently. | B7, S14 |
| V1-22 | Schedules without a table object | v1 counts and lists from the plan (block references by name + attribute columns, lengths, areas) with the register line; free-form TABLE entities from imported files are preserved as annotation geometry with their text extracted as proposed/recorded, not trusted. | B28, B31, README |

**Not in v1** (name them in the report as `not claimed` when encountered): dynamic-block parameters/actions, annotative object scales, associative dimensions from AutoCAD (imported dimensions are static claims until re-anchored), fields, tables as live objects, xrefs as live links, underlays, sheet sets, plot style tables, CTB/STB evaluation, complex linetypes, MLINE styles, CTB colour remapping.

---

## 12. Must-copy UI affordances (and anti-affordances)

| ID | Affordance to copy | What makes it work in AutoCAD | Source |
| --- | --- | --- | --- |
| UI-01 | Layer panel as a dense editable table | Inline icon toggles per row (on/off, freeze, lock, plot), colour swatch, linetype preview, lineweight sample, name filter box, current layer marker, multi-row editing; no modal dialogs. | L2, L10 |
| UI-02 | Creation defaults and guarded destructive actions | New-layer defaults stated up front (colour 7, CONTINUOUS, DEFAULT weight); delete/rename explains the reason (0/Defpoints/current/used/xref) and offers merge. | L3, L6 |
| UI-03 | Properties panel that distinguishes source from value | Shows the resolved value plus its source (ByLayer vs explicit override); nothing selected edits current properties; multi-selection shows only common properties; one click returns a property to ByLayer. | P1, L20 |
| UI-04 | Eyedropper property matching (MATCHPROP) | Pick a source object, then destinations; a small settings list of which properties travel (and which stay); persistent settings. | P4, P5 |
| UI-05 | Quick Select dialog | Object type + property + operator + value, scoped to whole drawing or current selection, append-to-selection option; the fastest path to "all texts on layer X". | P9 |
| UI-06 | Select-all-on-layer and selection feedback | Clicking a layer's entity count / "select objects" picks everything on that layer; selection count is always visible; frozen/locked layers excluded from selection. | L2, G5 |
| UI-07 | Layer states as named working views | A drop-down that snapshots/restores which layers are on/frozen/plotted, with an explicit checklist of what a restore will change. | L7, L8 |
| UI-08 | Block palette with visual thumbnails | Thumbnails, tabs/folders for libraries, drag-to-place or click-then-place, recent blocks, a placement prompt that shows scale and rotation. | C4 |
| UI-09 | Insertion cursor anchored at the block base point | The base point is visibly the point attached to the cursor; live preview, repeat insert, Esc cancels; unit auto-scale reported in the prompt when units differ. | B3, B5, B7 |
| UI-10 | In-context block definition editing with consequences stated | A clear banner "editing block X — N references will update on save"; save is one named edit applied to all references; discard is free. | B4, B26 |
| UI-11 | Per-reference attribute editing (double-click form) | Double-click a block opens its attributes as a small labelled form (prompt text, tag, value); invisible attributes have an eye toggle; constant attributes are read-only; edits are per reference. | B25, B22 |
| UI-12 | Definition-level attribute manager | A BATTMAN-style table of tag/prompt/default/mode/order for a block, with instance counts and an explicit "sync N references" action that keeps existing values. | B24, B25 |
| UI-13 | Extraction / schedule preview with register line | Pick block + attribute columns, preview the table, see the count, insert as a derived schedule that names its provenance (`DERIVED n` from block references). | B29, B30 |
| UI-14 | Scale control in the status bar | One glance shows the current annotation/viewport scale; annotative objects list their scales and state why they are hidden at the current one; scale list is editable. | A8, A9 |
| UI-15 | Dimension style manager + override badge | Named styles edited in one place; per-dimension overrides are visibly marked (LIST's "style override" precedent), and non-associative dimensions carry a warning badge. | A10, A28 |
| UI-16 | Revision cloud tool | Drag a cloud, set arc length and revision level/tag, auto-place on the markup layer; the cloud is obviously mark-up, visually distinct from building geometry. | A22, A23, A25 |
| UI-17 | Model / Layout tabs with viewport chips | Tabs along the bottom; on a layout each viewport shows its scale and a lock toggle; titleblocks come from a template; page setup is one dialog away. | S1, S4, S8 |
| UI-18 | Sheet tree with live fields | A sheet-set-style tree (subsets → sheets) where number/title/custom properties are edited once and placeholders in the titleblock fill in; an invalid reference shows ####, never a stale value. | S10, A35 |
| UI-19 | PROPOSED ghost and register line in every surface (Scarpa-specific) | The architect must always see what is `confirmed`, what is `proposed`, and what is `not claimed`; the plot repeats the register line and the PROPOSED entities are never styled as issued. | README, north star |
| UI-20 | Honest refusal banner for unsupported AutoCAD content | When a drawing contains dynamic blocks, annotative objects, xrefs, CTB plot styles or substituted SHX fonts, the UI says so in drawing words ("SHX font romans.shx replaced by Inter — line lengths may differ") and says what would be needed, instead of silently approximating. | north star |

**Anti-affordances — do not copy.**

- **Hundreds of persistent system variables with hidden effects** (LTSCALE, PSLTSCALE, MSLTSCALE, VISRETAIN, VISRETAINMODE, XREFOVERRIDE, FRAME, ANNOMONITOR, GROUPDISPLAYMODE …): every one is a place where two drawings on screen look different for reasons nobody can see. Keep our equivalents in the plan document, visible and named.
- **Two-look drawings** where screen, plot style table (CTB/STB) and lineweight display (LWT) disagree by default; our issued sheet is derived from the plan, and a colour-to-weight remap must be an explicit, printed rule.
- **Modal dialogs for routine edits** (the 1990s-style dialogs behind many commands): AutoCAD itself moved to modeless palettes (Layer Properties Manager, Properties, palettes); copy that, not the dialogs.
- **Opaque parametric symbols** (dynamic blocks): behaviour trapped in a definition the rest of the world reads as frozen geometry. Parametrics in Scarpa belong to the exact plan kernel with declared parameters and consequences.
- **Live external links inside an issued drawing** (xrefs that break paths, DATALINK to Excel, fields showing ####): excellent for coordination, unacceptable as an unexamined dependency of an issued sheet; our model flattens with provenance and flags.
- **Annotative auto-scaling that silently adds scales** and hides objects at unlisted scales without explanation: if we ever scale annotations, the reason and scale list must be visible.
- **Layers named `0` as a dumping ground** and `Defpoints` as a plotting trick: keep the invariants for compatibility, but never encourage them as drawing practice.

---

## Closing: counts and open questions

- **Item count:** 343 ID-prefixed body rows — LAY 42, LIN 22, PRO 15, BLK 43, XRF 24, GRP 7, ANN 50, SHT 29, DXF 9, PRI 60, V1 22, UI 20 (the source-registry rows are not counted).
- **Consulted:** `docs/north-star.md` — decisions recorded in §11 and UI-19/UI-20 (proposed never printed as issued; fonts and units substituted or rescaled only when declared; unsupported AutoCAD content refused in the architect's words rather than approximated).
- **Open questions for the build team:** (1) Whether v1 layout sheets live inside `scarpa.plan/1` as a `sheets` array or as separate plan files referencing a shared layer/style table. (2) Whether non-uniform block scaling of arcs/circles is represented as true ellipse geometry in v1 or refused. (3) Which bundled TTF set gives acceptable SHX substitution for UK/EU architectural plans (romans/simplex/isocp mapping table). (4) Whether imported DXF dimensions enter as `proposed` with a recompute check (this note's recommendation) or are held outside the plan until re-anchored.

