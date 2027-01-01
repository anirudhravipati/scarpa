# Prior art — AEC field capture, paper-to-digital, and hands-free practice

Role: AEC / field-capture prior-art researcher. Date: 2027-01-01. Design/research-only; no repo edits other than this memo. Inputs read: `_brief.md`,
`_addendum-agent-follow-me.md`, `_addendum-av-sync.md`, `field-workflow.md`, `follow-me.md`, `docs/north-star.md`. Method: web survey on 2027-01-01 of vendor
documentation, peer-reviewed studies, practitioner forums/blogs and press releases. No tool was installed or trialled; no architect was interviewed this round. Evidence
tags: **[V]** primary/vendor page read; **[Vc]** vendor claim not independently verified; **[P]** peer-reviewed; **[O]** practitioner opinion/anecdote; **[I]** my
inference.

## 0. Bottom line

1. **Paper is the incumbent surface, not a legacy one.** A 2024 survey finds paper 2D drawings remain widely used on US sites; a 2026 Bluebeam-backed survey reports 53%
   of UK AEC firms still use paper in design and 49% in planning. Practitioners say marking a printed sheet is faster than a PDF markup app and screen review is sometimes
   less thorough. Scarpa should treat paper as the normal input and the desktop model as the durable artifact.
2. **Field-capture products that work sell honesty about conditions** (lighting, speed, range, hardware); ones that overclaim get caught in forums (Matterport, LiDAR room
   scans). Nobody credible promises an absolute tolerance — Canvas explicitly refuses to.
3. **The closest analogue to "follow me" does not exist as a product.** Smart pens (Livescribe, Neo) capture strokes at exact page coordinates but only on proprietary dot
   paper and with no semantic plan; AI sketch-to-plan tools are one-shot batch redraws (1–2 min); Morpholio Trace is digital trace paper over imported files, not physical
   paper. There is an open category here.
4. **Voice field tools converge on "voice → structured draft → human reviews and submits, nothing auto-submits"** (Procore AI Go, Field-pm, Metrak, ArchitAI, Gradelog).
   That is exactly Scarpa's `PROPOSED`-until-accepted; copy the wording.
5. **Hands-free hardware is a tax:** LiDAR-only APIs, proprietary dot paper, hard-hat-certified headsets, reflective targets, accounts and cloud plans. Phone-camera +
   desktop, no account, local-first is the differentiator — but only if quality gates are as honest as Polycam/Canvas.

---

## 1. What the field actually does (reality check)

- **Survey evidence.** "Despite the well-known weaknesses of paper-based 2D drawings like cross-referencing and the dependency on other documents and instructions, they
  continue to be widely used in construction sites across the US"; weaknesses cause misinterpretation, errors, safety and productivity issues
  (https://www.tandfonline.com/doi/full/10.1080/15623599.2024.2331863, abstract, **[P]**). A 2026 Bluebeam "Building the Future" outlook (1,000+ AEC professionals, via
  Construction Briefing) reports 89% not yet fully digitally integrated, 53% still using paper in design, 49% in planning, 43% physical signatures/approvals
  (https://www.constructionbriefing.com/news/if-digitalisation-is-here-why-do-half-of-uk-construction-firms-still-depend-on-paper/8087847.article, **[V]** secondary).
- **Redlines are the strongest holdout.** "Marking a change on a printed sheet takes about four seconds. Doing the same thing in a PDF markup app takes longer"; paper
  redlines are "the fastest tool available" (https://pblueprints.com/blog/field-copies-bid-sets-redlines, **[O]**). Archinect users call Bluebeam redlines "painful… want
  to print draw and scan" (https://archinect.com/forum/thread/149946720/digital-redlines, **[O]**); a 2026 Eng-Tips thread says screen reviews are "sometimes not as
  thorough because the digital world lends to skimming" (https://www.eng-tips.com/threads/transitioning-from-pen-paper-to-bluebeam.585804, **[O]**). Procore community
  still keeps a full-size hard set for non-tech-savvy trades (https://community.procore.com/s/question/0D58V00008Ap1I5SAJ/going-paperless-benefits-struggles, **[O]**).
- **Why paper for design.** Architects sketch on paper in schematic phase because "you can think faster and draw faster than doing it on the computer", but "hand sketch
  floor plans are not nearly as accurate… and it gets messy very fast" (DamiLee podcast transcript, **[O]**
  https://podscan.fm/podcasts/damilee/episodes/how-i-use-my-ipad-for-architecture-1). "Physical scale" and tactile feel are cited as reasons a tablet has not replaced the
  drafting table, and drawing to scale on a tablet is "not as quick/easy as pen and paper" (r/LandscapeArchitecture, **[O]**
  https://www.reddit.com/r/LandscapeArchitecture/comments/1uxyb75/just_buying_a_tablet_instead_of_a_plotterscanner/). Perkins Eastman (2026) argues hand sketching is the
  design asset AI cannot replace because generated imagery hallucinates
  (https://www.perkinseastman.com/insights/the-proliferation-of-ai-reinforces-the-need-for-architectural-sketching-by-hand, **[O]**).
- **What architects adopt.** Bob Borson uses Morpholio Trace "like it was paper — it has replaced my trace paper and sketchbooks" but dislikes its text tool and
  resolution (https://www.lifeofanarchitect.com/ep-158-architects-and-ipads, **[O]**). AIA Small Project Design thread: one architect uses a reMarkable for
  existing-conditions surveys with a laser and tape for small jobs, "sort of hit or miss" on PDFs of as-builts depending on sheet size; another calls iPad Pro + Pencil +
  Morpholio Trace the most natural, "like using trace rolls/paper over your imported photos" (https://communityhub.aia.org/discussion/tools-technology-question, **[O]**).
- **What breaks in the field.** Same AIA thread: Matterport "cannot replace field measuring 100%. You still need to use a laser to get overall accurate dimensions. The
  point cloud provides too much data to choose from… Are you measuring from the baseboard, the wall surface, the window sill projection?? You can lose inches over an
  entire building" (Daniel Zimmerman, AIA, **[O]**). This is the architect's own statement of Scarpa's "which surface / which element?" problem.
- **Implication [I].** Scarpa's wedge is not "replace paper" or "measure the building" — it is keeping paper fast while making the desktop plan exact, with every claim
  traceable to what was seen and what was declared.

---

## 2. Handheld scanning and field capture

### 2.1 Phone / LiDAR room scanning

- **Magicplan.** Camera scan accuracy "depends on various factors, lighting conditions being the most crucial"; "if you want to ensure your room measurements are 100%
  accurate, connect a Bluetooth laser measurer" and import dimensions; LiDAR manual and auto-scan on LiDAR iPhones/iPads
  (https://help.magicplan.app/how-accurate-is-magicplan, https://help.magicplan.app/how-does-lidar-scan-work, **[Vc]**). Outputs include PDF, DXF (no dimensions), IFC,
  OBJ, USDZ, CSV (arch2o comparison, **[Vc]**).
- **Canvas (LiDAR scanner app).** With best practices "most measurements in your CAD file should be within 1–2% of what's verified manually with a tape measure, laser
  distance meter, or existing blueprint"; but "an absolute tolerance, e.g. 'all measurements ever will always be within X millimeters,' can't be provided"; a football
  field has more absolute error than a kitchen, "as will a hall of mirrors" (https://support.canvas.io/article/5-what-kind-of-accuracy-can-i-expect-from-canvas,
  **[Vc]**). Best example in the survey of relative accuracy + explicit refusal of absolute tolerance.
- **Polycam.** LiDAR point cloud → mesh → floorplan; "the reconstruction engine fills gaps by estimating… under-captured areas are interpolated rather than measured";
  wall-to-wall in typical interior rooms "roughly half an inch to two inches"; ceiling height strongest; sweet spot 3–6 ft from surfaces, reliable geometry up to ~16 ft;
  prompts to slow down if moving too fast; dark absorptive surfaces can fail. All processing except "Cloud processing" stores locally; deleting the app deletes local
  data, so sync before uninstall (https://learn.poly.cam/hc/en-us/articles/50434745985556-How-Accurate-Are-Polycam-Scans,
  https://learn.poly.cam/hc/en-us/articles/36655587097620-How-to-Use-Space-Mode-with-LiDAR-enabled-devices, **[Vc]**).
- **Apple RoomPlan.** Swift API using camera + LiDAR to detect walls, windows, openings, doors and furniture types; outputs USD/USDZ with dimensions per component;
  `isSupported` is true only on LiDAR devices (https://developer.apple.com/documentation/roomplan,
  https://developer.apple.com/documentation/roomplan/roomcapturesession/issupported, **[V]**). Runs on-device [I]; apps such as Morpholio Trace integrate it ("Scan, Set,
  Sketch").
- **SiteScape / Structure Sensor.** SiteScape requires iPhone 12–15 Pro or 2020+ iPad Pro; vendor study: "without tracking drift, measurements are accurate to within +/-
  1 inch on average" (https://www.sitescape.ai/, **[Vc]**). Independent MDPI study (iPhone 13 Pro LiDAR apps): deviations within 5 cm for 69% (3D Scanner), 77% (PolyCam),
  83% (SiteScape), 70% (Scaniverse); drift accumulates in split/uneven areas; no app met 95% within stricter classes (https://www.mdpi.com/2673-7418/3/4/30, **[P]**).
  Structure Sensor (Occipital) was the pre-LiDAR iPad depth add-on; constrained range/motion practice
  (https://support.structure.io/article/370-getting-started---how-to-use-the-scanner-sample-app, **[Vc]**).
- **Takeaway.** Scale is either hardware (LiDAR) or user-declared/measured (laser import); tracking drift is the recurring failure; guidance prompts ("slow down", scan
  route, coverage) are standard UX; accuracy is sold as a range tied to conditions.

### 2.2 360 capture, reality capture, drones

- **OpenSpace.** 360 camera mounted on a hard hat; app records a walkthrough, capturing "an image every half second"; "Spatial AI engine timestamps and maps images to
  your floor plans and BIM"; one walkthrough "ready to view in about 15 minutes" (https://www.openspace.ai/products/capture, **[Vc]**). Drone imagery via OpenSpace Air
  produces orthomosaic, point cloud, mesh; best-practice target 50–60 m for detail, ~100 m coarsens output
  (https://support.openspace.ai/hc/en-us/articles/41948807615251-Drone-Capture-Best-Practices, **[Vc]**).
- **Matterport Pro3.** Requires Professional plan or higher; claims "high accuracy" for floor plans/BIM, capture up to 100 m for E57/BIM (20 m for processed models),
  indoor/outdoor (https://support.matterport.com/s/article/Overview-of-Pro3, **[Vc]**). Practitioner pushback in §1 on surface choice and cumulative error.
- **Autodesk ReCap.** Photogrammetry "leverages cloud service on the web at Autodesk Drive"; requires overlapping photos from UAV or fixed positions
  (https://help.autodesk.com/cloudhelp/ENU/Reality-Capture/files/Getting_Started/about_reality_capture.html, **[V]**).
- **Takeaway.** Continuous capture is normal in construction because it is paired with automatic mapping to a pre-existing plan and a cloud review product; it is a
  site-record tool, not a design input. Scarpa's "speech marks the moment" addresses a different cost problem (battery, privacy, relevance) and is not contradicted — but
  OpenSpace's "maps automatically to your floor plan" is the coverage bar users will compare against.

### 2.3 Patterns to copy or avoid from capture tools

Copy: (a) **conditions-based accuracy** and explicit refusal of absolute tolerance (Canvas); (b) **named interpolation** — Polycam's own doc names the gap-filling
mechanism, so Scarpa should label it `ESTIMATE`/`not claimed` rather than hide it; (c) **live quality guidance** ("slow down", "come closer", coverage, dark-surface
warning); (d) **laser/known-dimension import as a higher-trust calibration path**; (e) **device-agnostic honesty** (tell the user what their hardware supports). Avoid:
hardware/account/plan gating of core measurement; per-seat cloud plans; a single "mm accuracy" number without target/controller/condition caveats (XYZ Atom below).

---

## 3. Plan annotation and tablet sketching apps

- **Bluebeam Revu for iPad was retired 31 Dec 2025**, replaced by Bluebeam for iOS/Android (mobile) included with subscription; Studio Projects offline checkout
  auto-syncs when online (https://www.bluebeam.com/revu-ipad-eol, https://community.bluebeam.com/discussion/6898/revu-for-ipad-to-bluebeam-mobile, **[V]**). Borson:
  annotating construction plans on site and sending them to the contractor is useful, but "I can't draw on it — which is 100% of what I want to do"; slimmed-down desktop
  feature set (https://www.lifeofanarchitect.com/ep-158-architects-and-ipads, **[O]**). Bluebeam community: interface "archaic", no Apple Pencil support, "useless
  compared to PDF Expert or Drawboard" (https://community.bluebeam.com/discussion/595/ipad-app-overhaul-desperately-needed, **[O]**); App Store review: snapshot cannot be
  pasted (https://apps.apple.com/us/app/bluebeam-revu-for-ipad/id528122602, **[O]**). **Lesson:** a desktop-class PDF markup tool does not become a design surface, and
  mobile EOL shows cloud/account products can orphan a field workflow.
- **PlanGrid / Fieldwire / Procore drawings.** Offline is a cache: PlanGrid requires downloading the project to the device; offline markups auto-sync when connection
  returns; sheets "always safe in the cloud" (https://help.plangrid.com/hc/en-us/articles/222901847-Mobile-Accessing-Projects-on-My-Device, **[V]**). Fieldwire:
  downloaded content viewable/editable offline, auto-sync next connection (https://help.fieldwire.com/hc/en-us/articles/202631944-Q-A-Can-I-use-Fieldwire-while-offline,
  **[V]**). Procore: offline shows only cached/recently viewed items and cannot fetch new data
  (https://support.procore.com/faq/can-i-use-procores-mobile-application-offline, **[V]**). Version pain is documented by practitioners: a tablet synced Monday shows
  Monday's set on Thursday; markups on superseded sheets stay behind (https://foxsantiago.com/guides/project-documents-cant-be-found, **[O]**). **Lesson:** offline-first
  must mean *the local copy is authoritative during the session*, and every capture shows age/version — Scarpa's "seen 12 s ago" and staleness rules.
- **Morpholio Trace.** Closest cultural fit: scale drawing and scale detection, dimensions/length/area (Pro/Vector tiers), AR Perspective Finder (AR guides/vanishing
  points "accurate to SCALE"), RoomPlan integration (LiDAR scan → scaled 3D model to sketch over), Drag'n'Fly live 3D models, PDF markups, DXF/PDF export; subscriptions
  $24.99–$83.88/yr (https://morpholioapps.com/trace, **[Vc]**). Borson loves it as trace paper but notes text entry and pixel limits; reviews cite raster-based output,
  perspective-mode lag/parallax, no snapping, account + subscription required (https://justuseapp.com/en/app/547274918/morpholio-trace-skizze-cad/reviews, **[O]**); a
  Japanese architect review complains a recent update removed mm scale units and constrained freehand when the ruler is shown
  (https://dx-oyakata.net/reviews/morpholio-trace, **[O]**). **Lesson:** architects accept a tablet as "trace paper" if the metaphor and scale tools are right; they
  reject forced accounts, raster exports that break downstream, and unit regressions.
- **Concepts / SketchUp iPad / Procreate / AutoCAD mobile.** Concepts: vector sketching, grids, snapping, real-world measurements, DXF/PDF export
  (https://concepts.app/en/lp/architects, **[Vc]**). SketchUp iPad: Apple Pencil, redline, "sync all changes to the cloud"
  (https://sketchup.trimble.com/en/products/sketchup-for-ipad, **[V]**); AI Render takes 13–20 s via cloud and Trimble credits
  (https://help.sketchup.com/en/using-ai-render, **[V]**). Procreate: raster, one-off ~$13, presentation sketches (techsimplest comparison, **[Vc]**). AutoCAD
  mobile: DWG viewing/editing on site, ~$9.99/month (https://www.archivinci.com/blogs/useful-mobile-apps-for-architects, **[Vc]**). **Lesson:** the tablet sketch
  ecosystem draws pixels or vectors *on a tablet*; none closes the loop back to an exact, versioned plan model from physical paper.

---

## 4. AI design / CAD tools (not paper capture)

Surveyed: **Maket, Snaptrude, Autodesk Forma, TestFit, Finch 3D, SketchUp AI, Homestyler/Planner 5D**.

- **Maket.** Guided form (rooms, area, house shape, priorities), ~90 seconds, several floor plan options, then a layout editor; "input is limited to 300 characters"; does
  not take long text briefs; residential focus (https://www.maket.ai/faqs, **[Vc]**).
- **Snaptrude Agent.** Plain-language brief or attached drawing; site analysis that "cites its sources and flags gaps", buildable envelope, massing options, program,
  rooms, "take the design to BIM"; results land in the model "where you can review and edit it"
  (https://help.snaptrude.com/en/articles/17761299-design-with-the-snaptrude-agent, **[Vc]**).
- **Autodesk Forma.** Browser early-design suite: site context/analysis/massing, Building Layout Explorer for multifamily layouts against unit mix, Building Design
  (2026), geolocated model handoff to Revit; AI rendering commercial-only (https://adsknews.autodesk.com/en/news/autodesk-forma-ai-aec-connected-workflows-2026,
  https://help.autodesk.com/cloudhelp/ENU/Forma-SD-Board/files/FormaBoard_AIRendering.html, **[V]**).
- **TestFit / Finch.** TestFit: generative site plans, parking, unit/building presets, KPI sorting, pro-forma links (https://testfit.io/product/generative-design,
  **[Vc]**). Finch: takes volumes from Rhino/Revit/Forma and generates floor plates, corridors, unit mixes from firm precedents, dimensions, daylight, circulation,
  accessibility (https://www.autodesk.com/customer-stories/finch-story, **[Vc]**).
- **SketchUp AI.** AI Render + AI Assistant; cloud credits; image generation 13–20 s (https://help.sketchup.com/en/sketchup-ai-faq, **[V]**).
- **Homestyler / Planner 5D.** Consumer home-design platforms: Homestyler's AI planner takes room counts and total area and returns an AI-badged editable 2D plan
  (https://www.homestyler.com/llms-full.txt, **[Vc]**); Planner 5D's "AI plan recognition" converts an uploaded 2D image/PDF/DWG into an editable 3D project,
  but explicitly says do not use perspective photos — use high-resolution flat scans (https://support.planner5d.com/en/articles/14434484-how-to-upload-a-floor-plan,
  **[Vc]**); its Copilot takes voice/text over an existing plan (https://planner5d.com/ai, **[Vc]**). **Lesson:** even consumer AI recognisers avoid perspective
  phone photos, so Scarpa's quad/homography rectification is the real prerequisite and the market treats photo-to-plan as a separate, harder problem.
- **What they automate / assume.** All are *brief-or-model → option generation*: inputs are explicit parameters or an existing 3D model, not a photograph of paper.
  Outputs are early-design options needing human review. Industry commentary is blunt: "Yes, for early design. No, for anything you would issue"
  (https://freecads.ai/guides/can-ai-generate-usable-floor-plans, **[O]**); "the vendor's own page says the output 'should not be treated as a substitute for professional
  review'" (https://archicoder.com/posts/ai-floor-plan-generators-what-they-can-and-cannot-do, **[O]**).
- **Lesson for Scarpa.** Do not drift into "generate a plan from a brief": that category is crowded and cloud-based. Scarpa's input is the opposite — the architect's
  **own paper** and intent — and its output must be the architect's exact model, not a plausible layout. If Scarpa ever offers options, label them `PROPOSED` sets exactly
  as the follow-me memo says.

---

## 5. Paper drawing / sketch digitisation — what is real vs marketing

- **Outsourced redraw is real and industrial.** Gsource advertises paper/blueprint/mylar/sketch → layered CAD with 1,500+ files weekly, 190+ drafters
  (https://www.gsourcedata.com/cad-conversion-services/paper-to-cad-conversion-services, **[Vc]**). The baseline competitor to Scarpa is a human drafter returning a DWG
  days later, with a list of assumptions ("delivered with a list of every assumption we had to make", https://scanm2.com/landings/pdf-to-cad-conversion-services,
  **[Vc]**).
- **AI redraw is emerging, vendor-claimed, and mostly batch.** NITACO "CAD Trace AI" (Japan, Dec 2026) claims an A3 floor plan in 6 min 24 s: 7 gridlines, 11 columns, 12
  doors/windows, 6 rooms all matched; 32 dimensions and 71 text locations all matched; wall lines within 5 mm of the source. One dimension was illegible from ink smear:
  the system derived 1,900 from the overall 10,500 minus the other dimensions, checked it against the drawn position, and **kept it with a confirmation mark**. On an A4
  reduced copy it flagged a source contradiction (sliding door pocket shorter than the door) (https://nitaco.jp/news/cad-trace-ai-launch, **[Vc]** — self-reported
  validation, Japanese). FloorDrafter: phone photo/scan/PDF → clean plan in "a minute or two", reads written measurements, puts redraw beside the original, offers a check
  sheet, PNG free / DXF subscription (https://floordrafter.com/sketch-to-floor-plan, **[Vc]**). Jinbay sells AI drafting that outputs "a list of places to confirm"
  (https://jinbay.co.jp/services/drawing/paper-to-cad, **[Vc]**).
- **The accuracy story is consistent and worth stealing.** "A good conversion matches the written figures, not the stretched paper"; old prints shrink and stretch, so
  measuring off the scan builds errors in; written dimensions let the drafter ignore paper distortion; "the finished DWG is a record of the drawing, not a survey of the
  building as it stands today" (https://www.draftora.ae/guides/scan-to-cad-accuracy, **[Vc]** drafting-firm blog, sound reasoning).
- **What is real vs marketing [I].** Real: human redraw, dimension-driven drafting, side-by-side check sheets, assumption lists, flagging illegible/contradictory source
  content. Marketing: headline speed and "all matched" counts without an independent test set; no product in the survey reports an independent error rate, and none claims
  survey-grade output. **Lesson:** NITACO's "derived and marked for confirmation" and "found a contradiction in the source" are exactly Scarpa's `ESTIMATE` + `ask_user` +
  contradiction-naming patterns, presented as trust features, not failures.

---

## 6. Voice / hands-free field tools and smart glasses

- **Procore AI Go (Oct 2026, open beta).** Voice-first mobile app: ask questions, get "instant, spoken answers from their project data", grounded in project data;
  partnering with Meta to explore AI glasses: "Hey Procore", hands-free first-person photos and answers without pulling out a phone
  (https://www.procore.com/press/procore-launches-voice-first-ai-mobile-app-built-for-the-jobsite, **[V]**). The incumbent validating voice + camera + project data —
  cloud, account, project-data bound, retrieval/QA rather than paper-to-plan.
- **Voice-to-report apps.** Field-pm: speak the daily report, AI fills fields, "You review and submit — nothing auto-submits", English/Spanish, 2–4¢ parse
  (https://field-pm.com/features/ai-voice-reports, **[Vc]**). Metrak: "ready to check and sign", 30 seconds not 30 minutes
  (https://metrak.ai/en/features/voice-daily-site-report, **[Vc]**). ArchitAI Field: "talk as you walk, photograph what matters, tag each observation directly on your own
  drawings"; structures into a report as you go; offline-first, syncs when back in range (https://architai.com/product/field, **[Vc]**). Gradelog: voice-to-structured
  daily report, claims Web Speech API on-device in Chrome/Edge (https://gradelog.com/features/daily-reports, **[Vc]**). Raken: voice-to-text recording in daily reports
  (https://www.rakenapp.com/features/daily-reports, **[Vc]**).
- **Smart glasses — XYZ Reality Atom.** "mm accuracy" from a fixed-base coordinate system anchored with reflective targets; a controller is required because hand gestures
  failed with safety gloves and for precise selection/measurement; Revit plugin, models downloaded from cloud to headset, usable online or offline; i7/16 GB/1 TB
  backpack-class compute (https://www.xyzreality.com/atom, **[Vc]**). The most honest case that precision comes from setup, not the headset.
- **Trimble XR10 with HoloLens 2.** Hard-hat-compatible, certified for safety-controlled environments; 43° FOV; 5-mic array + bone-conduction headset; 6 h continuous
  playback; voice understood up to 90 dB ambient (https://mxp-mp.trimble.com/en/products/building-construction-field-systems/xr10, **[Vc]**). Field study used voice +
  gestures to annotate during remote calls (https://rosap.ntl.bts.gov/view/dot/66370/dot_66370_DS1.pdf, **[P]**).
- **RealWear / Vuzix / Rokid.** RealWear Navigator Z1: hands-free voice OS, "local speech recognition in loud areas", 4 mics noise cancellation, 8–10 h battery,
  intrinsically safe ATEX/IECEx Zone 1, PPE-compatible
  (https://support.realwear.com/hubfs/Z1%20User%20Guides/20240403%20RealWear%20NavZ1_UserGuide%20(English).pdf?hsLang=en, **[Vc]**); Navigator 500 ~270 g, 20° FOV
  854×480, hot-swappable battery, IP66/MIL-STD-810H (https://wideum.com/news/ai-smart-glasses-in-2026-realwear-vuzix-moziware-and-rokid-compared, **[V]** secondary).
  Vuzix M400: IP67, 2 m drop, hot-swappable battery (https://www.vuzix.com/products/m400-smart-glasses, **[Vc]**). Rokid Glasses: ~49 g, "Hi Rokid", 12 MP POV camera
  (https://global.rokid.com/products/rokid-glasses, **[Vc]**). Field reality: battery "6–9 h" for consumer glasses, none "covers a ten hour shift clean"; Ray-Ban Meta not
  ANSI Z87.1 rated; camera bans on some sites (https://www.hardlineapp.com/insights/smart-glasses-on-the-job-site, **[O]**).
- **Lessons.** (1) Voice works hands-free when vocabulary is constrained, ASR local and noise-cancelled; open-ended conversation in noise is fragile. (2) Critical output
  should be reviewable ("ready to check and sign"); voice creates drafts, the human submits. (3) HUD vision is still hardware-heavy; a phone in the pocket + desktop relay
  window reaches the same field with zero new hardware. (4) Glasses need explicit active-capture indication and camera-ban awareness — Scarpa's relay window and armed-mic
  indicator follow the same ethics.

---

## 7. Smart notebooks and smart pens

- **Rocketbook.** Write with FriXion erasable pen, then scan each page with the app to a cloud destination; OCR weak on messy handwriting per reviewers ("OCR doesn't pick
  up 90%… can't search my notes") (https://getrocketbook.com/pages/how-rocketbook-works, **[Vc]**;
  https://changeagent1820.blogspot.com/2024/10/revisiting-rocketbook.html, **[O]**; https://www.techgearlab.com/topics/electronics/best-smart-pen, **[O]**). Capture is a
  separate manual step, not live.
- **Neo Smartpen.** Infrared camera under the nib reads Ncode microdots printed on the paper; pen has built-in memory (~1,000 pages) and syncs later; needs Neo notebooks
  or Ncode-printed pages (https://shop.neosmartpen.com/pages/product-service, **[Vc]**).
- **Livescribe.** Smartpen captures writing on Livescribe dot paper with an infrared camera; "smartpens only work with Livescribe dot paper"; LivePen markets
  streaming/sync to phone and AI transcription (http://www.livescribe.com/en-us/support/ls3/dot_paper.html, **[Vc]**; http://livescribe.com/smartpen, **[Vc]**).
- **Moleskine Smart Writing Set / XNote.** Smart pen + proprietary notebooks, optional plans, $199–$279 (https://xnote.ai/blogs/news/best-smart-notebooks-2026, **[Vc]**
  secondary).
- **reMarkable.** E-ink paper tablet: architects use it for as-built surveys and notes because it feels like paper and exports PDFs; weak with large PDFs; vendor
  architect story touts instant digitisation (https://chieftalk.chiefarchitect.com/topic/37185-using-remarkable-for-sketching-plans, **[O]**;
  https://communityhub.aia.org/discussion/tools-technology-question, **[O]**; https://remarkable.com/using-remarkable/at-work/architect-story-portable-partner, **[Vc]**).
  Ars Technica: best paper-feel writing, but pricey and aliasing visible
  (https://arstechnica.com/gadgets/2024/09/new-color-e-ink-remarkable-tablet-tries-to-catch-up-with-and-leapfrog-kindle-scribe, **[O]**).
- **Kindle Scribe.** PDF markup only for PDFs sent via Amazon's email conversion service, not USB side-loads; a reviewer rejected it because "I don't want that going
  through Amazon's servers" (http://alextheward.com/reviews/writing-tablet-showdown, **[O]**). A direct data point for Scarpa's local-first, no-cloud default.
- **Lessons [I].** Smart pens prove architects accept a pen-shaped sensor if it keeps real ink on paper — but dot paper is hardware lock-in and yields strokes without
  semantic meaning or plan edits. E-ink replaces paper rather than reading it. The appetite is *paper stays paper, notes end up digital*; Scarpa's camera route promises
  that with the paper the architect already owns.

---

## 8. What Scarpa should copy

1. **Calibration as a first-class, multi-path step.** Offer written dimension (highest trust — "matches written figures, not stretched paper"), known paper size +
   detected quad, tape/laser entry, and "unscaled sketch — no lengths claimed". Show which was used and the residual. Mirrors Magicplan's laser import, Canvas's
   paper/quad path, Draftora's warning.
2. **Conditions-based honesty wording.** Canvas's "within 1–2% under best practices, not an absolute tolerance" is the tone for any accuracy caption. Name failure
   conditions in camera words: glare, motion, sheet out of frame, dark surface, partial occlusion.
3. **Named interpolation / derivation.** Polycam admits gaps are estimated; NITACO derives one dimension and marks it for confirmation. Scarpa should mark any gap-fill
   `ESTIMATE` with basis and put unreadable values in `ask_user`, never `DERIVED`.
4. **Assumption list and check sheet.** Every paper import or follow-me session pauses/ends with a visible list: what was read, what was assumed, what needs confirming,
   source contradictions found (ScanM2, FloorDrafter, NITACO) — mapped to register and proposal ids.
5. **Side-by-side proof.** Put the capture (dated frame/thumbnail) next to the ghosted `PROPOSED` geometry, as FloorDrafter shows original beside redraw and Morpholio
   overlays trace on plans; selecting any proposal reveals its frame, time, residual and calibration fact.
6. **"Nothing auto-submits" voice pattern.** Voice/paper creates drafts; a human review/sign-off confirms (Field-pm, Metrak, ArchitAI). State it in the UI in the same
   plain words.
7. **Coverage and steadiness guidance.** Live quality gates and gentle prompts ("hold steady", "corners not visible", "sheet changed") from Polycam/RoomPlan, shown in the
   relay window and as one line on the phone — not a nag.
8. **Staleness always visible.** Current capture age + sheet id + calibration on every view; offline-sync failures of PlanGrid/Procore ("Monday's set on Thursday") argue
   for Scarpa's local authority plus explicit "answered from the 14:02 frame".
9. **Session start/stop + active indicator.** Scan apps and glasses make capture state obvious; follow-me and armed mic must be equally visible on phone and desktop, with
   one-tap stop.
10. **Print/export as a courtesy valve.** Teams still need PDF/DXF out; export must carry the register and not pretend to be a survey.

## 9. What Scarpa should avoid

1. **Absolute precision claims** or "mm accuracy" without setup (XYZ Atom needs reflective targets, fixed base, controller); do not put a tolerance on paper-to-plan
   unless measured.
2. **Hardware dependencies as the core loop**: LiDAR-only (RoomPlan, Polycam floorplan), dot paper (Livescribe/Neo), certified headsets (XR10), friction pens
   (Rocketbook), subscription accounts (Morpholio, Matterport Pro, Bluebeam). Phone camera + desktop are already in the room.
3. **Cloud-lock, account walls, EOL surprises**: Revu iPad retirement, Scribe requiring Amazon servers for PDF markup, PlanGrid treating cloud as source of truth,
   cloud-only AI rendering. Scarpa must never need a server to sketch; cloud provider sends are explicit, disclosed, per-session.
4. **Silent gap-filling** (Polycam interpolation) presented as measurement; silent "latest frame" substitution has no prior-art excuse either.
5. **Over-questioning / scan fatigue.** Capture tools already ask users to slow down, walk routes, rescan; adding material/layer questions mid-stroke repeats the
   annoyance pattern. Ask only what blocks the proposal, once.
6. **Feature-gating trust.** Morpholio puts dimensions/length/area in paid tiers; Scarpa's register, refusals and calibration must never be premium features.
7. **"AI traces your sketch" marketing.** Batch redraw services still need check sheets and human correction; do not imply follow-me replaces drafting judgement or
   produces issued drawings.

## 10. Where Scarpa's approach is genuinely new

Not found in the surveyed products (not claiming "no one anywhere"):

1. **A live closed loop from physical paper to an exact, versioned 2D model** where the agent translates incrementally and the architect confirms. Existing categories
   stop short: capture-to-new-model (scan), annotate-existing-PDF (Bluebeam, PlanGrid), generate-from-brief (Maket, Snaptrude, Forma), digitise-after-the-fact (smart
   pens, paper-to-CAD), consume-with-glasses (Procore AI Go).
2. **Timed speech as the pointer for paper ("look at this here").** Smart pens solve deixis with absolute page coordinates but need dot paper; AR headsets use head pose
   and targets; no surveyed phone-camera tool anchors "this/here" to the spoken moment and a deterministically sensed stroke. New and testable.
3. **An agent that asks the missing architectural questions** (scale, sheet, material, "new or replacing?") at pauses and remembers answers as declared facts. Prior art
   demands inputs up front (Maket's 300-char form), silently estimates (Polycam), or hands the check to a human later (paper-to-CAD services).
4. **Per-proposal provenance**: frame id/time + residual + calibration + declared fact ids attached to every proposed element, with `PROPOSED` never printing on an issued
   sheet. AI design tools offer review/edit, not a chain of custody.
5. **Local-first, no-account, confidential-drawing-safe paper loop.** Bluebeam Studio, PlanGrid, Procore, Morpholio accounts, Scribe, Matterport Pro and ReCap cloud all
   route paper/client drawings through a vendor cloud. Scarpa can be the one that does not.

## 11. Addendum coverage from this role — "follow me" and AV sync

- **Follow-me has no product precedent; its risk is the demo, not the market.** Closest pieces: smart pens (real-time strokes, exact page coordinates, no semantics),
  OpenSpace (continuous capture auto-mapped to an existing plan, minutes-later review), AI sketch-to-plan (one-shot, 1–2 min, silent assumptions). Prior art sets
  expectations that (a) scale comes from a declared fact or laser/written dimension, (b) results are a draft to check, (c) capture state is visible. Scarpa's "ghosted
  proposals within seconds, nothing confirmed" is a genuinely new promise; do not dilute it with batch-style hidden inference.
- **Question cadence.** Field capture already imposes a slow-down/question budget (Polycam speed prompts, RoomPlan guidance, scan routes). Add the AI redraw lesson: the
  best questions resolve a specific ambiguity in a specific stroke/dimension and are shown with the item they concern (NITACO's confirmation mark; FloorDrafter's check
  sheet). In follow-me, questions reference frame/sensed ids and arrive in pauses (`field-workflow.md`).
- **Corrections.** Paper-to-CAD practice is correction-first (assumption list, check sheet, contradiction flagging); follow-me revisions ("same proposal revised, not
  duplicated"; erase withdraws the proposal) are the live version of that loop. Use the vocabulary "check sheet", "assumptions", "needs confirmation" — architects already
  accept it.
- **AV sync / deictic anchoring.** No surveyed tool resolves a spoken "this/that" to a captured frame from speech timing; glasses resolve it by gaze/head pose, smart pens
  by dot coordinates. Closest UX: ArchitAI "tag each observation on your drawing as you walk" and Procore AI Go's voice-first Q&A — both avoid ambiguity by requiring an
  explicit tap/selection rather than inferring deixis. Therefore anchor on the deictic word's timestamp, keep the window tight (±~1 s to start), show the chosen frame and
  time in reply/preview, ask "which one?" with numbered candidates when close, and never substitute the latest frame (follow-me memo §8b). New ground; must be measured on
  a real phone.
- **Hands-free in a shared room.** Smart glasses show local/limited-vocabulary voice in noise is viable (RealWear local ASR, 90 dB) and that private/visual outputs matter
  (bone conduction, HUD). Procore AI Go speaks answers aloud; Scarpa should default to silent on-screen cards with explicit "speak aloud" (`field-workflow.md` §3.1) —
  prior art that speaks aloud is used by crews, not in a client meeting with confidential drawings.
- **Hardware independence.** The most adopted workflows here are hardware-light (iPad + Pencil for trace/Morpholio, phone + laser for magicplan, PDF + Bluebeam). Scarpa
  should win on the phone camera the architect already carries, with the desktop doing the exact work.

## 12. Limits of this survey, open questions, what to measure

- **Evidence quality.** Accuracy figures are vendor claims except the MDPI LiDAR study; NITACO's 6 min 24 s and "all matched" are self-reported; forum quotes are
  individual opinions, not representative samples. No product trial was run; no architect interviews were conducted this round.
- **Not found / not confirmed:** an independent benchmark of *phone-camera, paper-planar* measurement (as opposed to LiDAR room scanning); any tool that incrementally
  converts a paper sketch into an editable vector plan while the user draws; any consumer tool that resolves "look at this here" from speech timing; any architect-facing
  product that publicly documents error rates on hand sketches. Treat "new" as "not found in this survey".
- **Must be measured before claiming:** calibration error using a written dimension vs known paper size + quad vs no scale; residual and repeatability across skew,
  lighting, pencil vs ballpoint; phone battery/heat for preview-only vs event capture; capture-to-proposal latency on real sketches; duplicate/missed-stroke rates over a
  20–30 min follow-me session; questions per 10 minutes an architect tolerates; ASR numeric error in room/plan vocabulary; whether the "frame + ghost + residual"
  presentation actually catches wrong reads in a task-based test with the principal.
- **Open questions for the principal (architect):** (1) When a printed sheet already exists in Scarpa, should paper-import calibrate against that sheet rather than paper
  size + quad? (2) Prefer written dimensions as primary scale source, as paper-to-CAD services do, or a paper-size declaration? (3) For e-ink/tablet users, is exporting a
  PDF from Scarpa to mark up on reMarkable/iPad wanted, or is paper the only physical input? (4) Is a "check / assumptions" list after every import acceptable overhead,
  or only when assumptions exist? (5) Would you want a Procore-style spoken query over the open plan (read-only) given Scarpa's silent-by-default answer rule?
