# Literature review: HCI, cybernetics, sketch understanding and human-in-the-loop AI for the paper↔plan loop

**Scope.** This review grounds Scarpa's paper↔plan loop (`docs/paper-loop/README.md`, `v0-contract.md`): agent as translator, architect as controller; machine proposes, architect confirms; `PROPOSED` never issued; deterministic geometry as sensor, not a vision LLM; paper as world frame. The River Pilot briefs (`cc86cddd`, `d5969d65`) frame this cybernetically: design as conversation (Pask), variety (Ashby), the observer inside the system (von Foerster), the interface as two-way sensor/actuator whose "honesty is the coupling", and a custom interface grown from a shared ontology. Verified by web search, Dec 2026; URLs below.

## 1. Cybernetics and HCI foundations: the architect as controller

| Idea | Source | Reading for Scarpa |
|---|---|---|
| Design as conversation | Pask (1969) | A mark returns, surprises, is answered. `PAPER OUT` is the other half; honest, fast answers beat flourish. |
| Requisite variety | Ashby (1956) | A regulator answers only distinctions it can represent. What the plan cannot hold vanishes from counts: say `not claimed`, don't flatten. |
| Second-order cybernetics | von Foerster (1974); Scott (2004) | The observer is inside; the drawing re-makes the idea. Keep the translation scrutable inside the loop. |
| Single/double-loop learning | Argyris & Schön (1978) | Single loop fixes a value (move a line); double loop changes the rule or goal (layer mapping, what "wall" means). Both first-class. |
| Reflection-in-action | Schön (1983) | A visible proposal differing from the mark is a reflective surface if cheap to reject. |
| Direct manipulation | Shneiderman (1983) | Visible objects, reversible actions, immediate feedback: accept/move/undo act on drawing entities, not an opaque assistant. |
| Mixed-initiative interfaces | Horvitz (1999) | Act only when it adds value over direct manipulation; weigh cost, uncertainty, attention; ask when uncertain; minimise poor guesses; scope precision to uncertainty. |
| Distributed cognition | Hollan, Hutchins & Kirsh (2000) | Paper + plan + sensor + agent + register is one unit; provenance and register are shared memory. |
| Instrumental interaction | Beaudouin-Lafon (2000) | Instruments (`accept`, `reject`, `move`, `trim`) act on domain objects; the ghost reifies uncertainty; keep them polymorphic across kinds. |
| Human-centred AI and scrutability | Shneiderman (2020); Jeromela & Conlan (2024) | High automation with high human control; the user can study the model: plan, provenance, register. |

## 2. Sketch understanding, sketch-to-CAD and paper-digital interfaces

| System / paper | Approach | Lesson for Scarpa |
|---|---|---|
| Herot (1976); Johnson et al. (2009) | Sketch recognition; survey | Recognition needs the user; ambiguity is intrinsic. `PROPOSED` → `accept` is the modern form. |
| *QuickDraw* (Cheema et al., 2012); *SketchGraphs* (Seff et al., 2020) | Constraint inference; 15M sketches as constraint graphs | Constraints are proposal material: show consequences; learned constraints need confirmation. |
| *Sketch2CAD* (Li et al., 2020) | Edits interpreted in context of the partial CAD model | Interpret redlines against the confirmed model: meaning depends on the plan. |
| *Free2CAD* (Li et al., 2022); *DeepCAD* (Wu et al., 2021) | Drawings parsed to CAD commands; CAD as operation sequences | Sketch understanding yields commands, not frozen geometry: replayable, with provenance. |
| *PapierCraft* (Liao et al., 2008); Anoto | Gesture commands on dot-pattern paper | Paper becomes a command surface only with explicit gesture vocabulary and feedback. |
| *DigitalDesk* (Wellner, 1993); *PaperWindows* (Holman et al., 2005) | Camera/projector over a desk; projection and tracking on paper | Paper stays; computation is added around it. Instrumented setups are heavy; prefer a camera relay. |
| *BrightBoard* (Stafford-Fraser & Robinson, 1996) | Camera on an ordinary whiteboard; marks as commands | Camera capture works; commands need an explicit mark vocabulary. |
| *PaperCAD* (Lee & Stahovich, 2014) | Interactive paper and a mobile device query printed CAD drawings | Paper as an interrogative surface over an exact model, returning measured answers. |
| Rationale: Rittel & Webber (1973); gIBIS (Conklin & Begeman, 1988); MacLean et al. (1989) | IBIS/QOC: issues, options, criteria; rationale rides along with design | Provenance and register should be a by-product of accept/move, not a chore. |
| MR design review: Liu et al. (2019); Osorto Carrasco & Chen (2021); Kent et al. (2021) | VR vs drawings (13 meetings); MR vs 2D (85% vs 70%); 108-paper review | VR alone was not necessarily better than drawings; MR complements 2D; applications remain ad hoc. |

## 3. Tangible, paper and pen+digital design research

| Finding | Source | Implication |
|---|---|---|
| Designers *read* new things from their marks | Goldschmidt (1991) | Paper is a thinking medium; the print-back must invite drawing over. |
| Prototype fidelity does not change issues found | Walker et al. (2002) | The sketch is a legitimate source, not a degraded DXF. |
| Pen writes, touch manipulates; notes capture rationale in place | Hinckley et al. (2010); Klemmer et al. (2001) | Keep mark-making distinct from accepting; rationale capture is in-place, not a form. |

## 4. Human-in-the-loop AI: guidelines, trust and agent safety

| Evidence | Source | Reading for Scarpa |
|---|---|---|
| 18 validated guidelines for human-AI interaction | Amershi et al. (2019) | State capabilities and limits; support invocation, dismissal, correction; explain why. |
| Trust should be *appropriate*, calibrated to capability | Lee & See (2004) | Report `calibration`, `residual_um`, `PROPOSED` vs `DERIVED`; measure over-trust and under-trust. |
| Imperfect aids induce omission and commission errors | Skitka et al. (1999) | Wrong suggested geometry is worse than none unless inspection is forced. |
| Cognitive forcing reduces over-reliance but users rate it lower | Buçinca et al. (2021) | Friction that slows blind acceptance lowers satisfaction: do not optimise comfort alone. |
| Explainability starts from users' questions; state knowledge limits | Liao et al. (2020); NIST IR 8312 (2021) | The register line answers what is not claimed; show provenance (sensor, calibration, command). |
| Status visibility, user control, error recovery; undo signals problems; prefer undo to warnings | Nielsen (1994); Akers et al. (2012); Raskin (2007) | Always-visible register; accept/reject/undo from the journal; confirm only irreversible commitments. |
| Agentic coding shifts creation to verification; proactive agents raise efficiency but disrupt; presence helps | Vella & Blincoe (2026); Pu et al. (2025) | Design the review surface first; keep proposals ambient, non-interrupting, with visible state. |
| Small action spaces and guardrails help agents; tool-returned data can hijack them | SWE-agent (Yang et al., 2024); AgentDojo (Debenedetti et al., 2024); Greshake et al. (2023); OWASP | Small typed verbs; scanned text is untrusted data, never instructions; read-only default; permissions outside the model. |
| Tool-augmented CAD agents plan, execute and inspect geometry | CAD-Assistant (Mallis et al., 2025) | Generated CAD still enters as `PROPOSED` with deterministic validation. |

## 5. Lessons distilled for Scarpa

1. **L1 · Human controller, machine proposer** (Horvitz; Shneiderman) — No auto-accept; machine-originated entities enter `proposed`; rejection is one action.
2. **L2 · Separate offices** (Herot; Rudin) — Rust measures, Blood computes; an LLM only names over exact ids, never supplies numbers.
3. **L3 · Uncertainty is visible** (Ashby; Lee & See; NIST) — Carry `residual_um`, `confidence`, `calibration`, register into every surface; degrade the claim, never guess.
4. **L4 · Cheap rejection, cheap undo, rare confirmation** (Horvitz; Raskin) — Ghost overlay; per-entity accept/reject; undo journal; confirm only irreversible commitments.
5. **L5 · Proposals are commands** (DeepCAD; Beaudouin-Lafon) — Typed operations with target ids, parameters and exact consequences (what moved, count delta).
6. **L6 · Context is the plan** (Sketch2CAD) — Interpret a redline against the confirmed model; show which entities it touches.
7. **L7 · Print-back is the reflective surface** (Pask; Schön; Goldschmidt) — Plot at scale, confirmed solid, `PROPOSED` ghost; never collapse paper into a preview pane.
8. **L8 · Provenance is shared memory** (Hollan et al.; IBIS) — Register and provenance update as a by-product of accept/move.
9. **L9 · Instruments are polymorphic** (Beaudouin-Lafon) — One accept/reject/move/diff works on any entity kind; the overlay is uncertainty's instrument.
10. **L10 · Proactivity is budgeted** (Horvitz; Pu et al.) — Act on invocation, or when cheap and non-interrupting; show agent state; never seize the canvas.
11. **L11 · Lock the tool surface; paper is untrusted** (OWASP; AgentDojo; SWE-agent) — Typed verb API with capabilities and budgets; no instruction-following from scanned content.
12. **L12 · Double-loop is first-class** (Argyris & Schön) — Let the architect change the interpretation rule (layer mapping, threshold, what "wall" means) and re-run.
13. **L13 · Ontology-driven panels, generic fallback** (*Ornament in Scarpa*, `d5969d65`) — Project handles ("archivolt splay", "girih spacing") lower to typed, previewable, undoable commands; unknown drawings keep line/text/layer.

**Avoiding gimmicks.** Horvitz's test: automation must add genuine value over direct manipulation. Reject chat hiding the exact command, auto-accepted geometry, "AI vision" numbers in the measurement path, unrequested additions, and novelty not earned by measured gain over paper plus deterministic geometry. Mixed reality helps alongside drawings, not instead of them.

**Measuring the loop.** With SUS (Brooke) and NASA-TLX (Hart & Staveland), report success, time, proposals accepted vs corrected, undo rate, seeded-wrong-proposal detection, trust, workload, and "did it feel like drawing?". Measure calibration, not comfort (Buçinca et al.).

## Annotated bibliography

**Cybernetics and HCI**

- Pask (1969). *The Architectural Relevance of Cybernetics.* Design as conversation. https://arl.human.cornell.edu/879Readings/GordonPask_Architectural%20Relevance%20of%20Cybernetics.pdf
- Ashby (1956). *An Introduction to Cybernetics.* Only variety can destroy variety. https://ashby.info/Ashby-Introduction-to-Cybernetics.pdf
- von Foerster, ed. (1974). *Cybernetics of Cybernetics.* Second-order cybernetics: the observer is inside (see Scott, 2004). https://cepa.info/fulltexts/1798.pdf
- Argyris & Schön (1978). *Organizational Learning: A Theory of Action Perspective.* Single- and double-loop learning. https://catalog.hathitrust.org/Record/004495005
- Schön (1983). *The Reflective Practitioner.* Reflection-in-action. https://www.basicbooks.com/titles/donald-a-schon/the-reflective-practitioner/9780465068784
- Shneiderman (1983). *Direct Manipulation: A Step Beyond Programming Languages.* Visible objects, reversible actions. https://dl.acm.org/doi/10.1109/MC.1983.1654471
- Horvitz (1999). *Principles of Mixed-Initiative User Interfaces.* Cost-benefit rules for initiative. https://dl.acm.org/doi/10.1145/302979.303030
- Hollan, Hutchins & Kirsh (2000). *Distributed cognition: toward a new foundation for HCI research.* System as unit. https://dl.acm.org/doi/10.1145/353485.353487
- Beaudouin-Lafon (2000). *Instrumental Interaction.* Instruments act on domain objects. https://dl.acm.org/doi/10.1145/332040.332473
- Shneiderman (2020). *Human-Centered Artificial Intelligence: Reliable, Safe & Trustworthy.* High automation, high human control. https://www.tandfonline.com/doi/full/10.1080/10447318.2020.1741118
- Jeromela & Conlan (2024). *Devising Scrutable User Models for Time Management Assistants.* The user can study the model. https://dl.acm.org/doi/10.1145/3631700.3665182

**Sketch understanding, CAD and paper-digital interfaces**

- Herot (1976). *Graphical Input Through Machine Recognition of Sketches.* Recognition needs the user. https://dl.acm.org/doi/10.1145/965143.563294
- Johnson, Gross, Hong & Do (2009). *Computational Support for Sketching in Design: A Review.* Ambiguity is intrinsic. https://www.emerald.com/fthci/article/2/1/1/1321643/Computational-Support-for-Sketching-in-Design-A
- Cheema, Gulwani & LaViola (2012). *QuickDraw: Improving Drawing Experience for Geometric Diagrams.* Constraint inference, beautification. https://dl.acm.org/doi/10.1145/2207676.2208550
- Li, Pan, Bousseau & Mitra (2020). *Sketch2CAD: Sequential CAD Modeling by Sketching in Context.* Contextual, sequential interpretation. https://dl.acm.org/doi/10.1145/3414685.3417807
- Li, Pan, Bousseau & Mitra (2022). *Free2CAD: Parsing Freehand Drawings into CAD Commands.* Sketch output as commands. https://dl.acm.org/doi/10.1145/3528223.3530133
- Wu, Xiao & Zheng (2021). *DeepCAD: A Deep Generative Network for Computer-Aided Design Models.* CAD as operation sequences. https://openaccess.thecvf.com/content/ICCV2021/html/Wu_DeepCAD_A_Deep_Generative_Network_for_Computer-Aided_Design_Models_ICCV_2021_paper.html
- Seff, Ovadia, Zhou & Adams (2020). *SketchGraphs: A Large-Scale Dataset for Modeling Relational Geometry in CAD.* Sketches as constraint graphs. https://arxiv.org/abs/2007.08506
- Wellner (1993). *Interacting with paper on the DigitalDesk.* Camera and projector over paper. https://dl.acm.org/doi/10.1145/159544.159630
- Holman et al. (2005). *PaperWindows: Interaction Techniques for Digital Paper.* Borrowing paper's affordances. https://dl.acm.org/doi/10.1145/1054972.1055054
- Stafford-Fraser & Robinson (1996). *BrightBoard: A Video-Augmented Environment.* Whiteboard marks as commands. https://quentinsf.com/research/phd/chi96.pdf
- Liao, Guimbretière, Hinckley & Hollan (2008). *PapierCraft: A Gesture-Based Command System for Interactive Paper.* Gestures on Anoto dot paper. https://dl.acm.org/doi/10.1145/1314683.1314686 · Anoto: https://www.wired.com/2001/04/anoto
- Lee & Stahovich (2014). *PaperCAD: A System for Interrogating CAD Drawings Using Small Mobile Computing Devices Combined with Interactive Paper.* Paper queries CAD. https://onlinelibrary.wiley.com/doi/10.1155/2014/908690
- Rittel & Webber (1973). *Dilemmas in a General Theory of Planning.* Wicked problems. https://link.springer.com/article/10.1007/BF01405730
- Conklin & Begeman (1988). *gIBIS: A Hypertext Tool for Exploratory Policy Discussion.* Issues, positions, arguments. https://dl.acm.org/doi/10.1145/62266.62278
- MacLean, Young & Moran (1989). *Design rationale: the argument behind the artifact.* Rationale with the artifact. https://dl.acm.org/doi/10.1145/67450.67497
- Klemmer et al. (2001). *The Designers' Outpost: A Tangible Interface for Collaborative Web Site Design.* Tangible notes capture rationale. https://dl.acm.org/doi/10.1145/502348.502350
- Liu, Castronovo, Messner & Leicht (2019). *Evaluating the Impact of Virtual Reality on Design Review Meetings.* VR orchestrated with drawings. https://ascelibrary.org/doi/10.1061/(ASCE)CP.1943-5487.0000856
- Osorto Carrasco & Chen (2021). *Application of mixed reality for improving architectural design comprehension effectiveness.* MR 85% vs 2D 70%. https://www.sciencedirect.com/science/article/abs/pii/S092658052100128X
- Kent, Snider, Gopsill & Hicks (2021). *Mixed reality in design prototyping: A systematic review.* 108 papers; applications ad hoc. https://www.sciencedirect.com/science/article/pii/S0142694X21000570

**Design thinking, prototypes and pen+touch**

- Goldschmidt (1991). *The dialectics of sketching.* Seeing-as through one's own marks. https://www.tandfonline.com/doi/full/10.1080/10400419109534381
- Walker, Takayama & Landay (2002). *High-Fidelity or Low-Fidelity, Paper or Computer?* Fidelity levels find similar issues. https://journals.sagepub.com/doi/10.1177/154193120204600513
- Hinckley et al. (2010). *Pen + Touch = New Tools.* Pen writes, touch manipulates. https://dl.acm.org/doi/10.1145/1866029.1866036

**Human-AI interaction, trust, agents and evaluation**

- Amershi et al. (2019). *Guidelines for Human-AI Interaction.* 18 validated guidelines. https://dl.acm.org/doi/fullHtml/10.1145/3290605.3300233
- Lee & See (2004). *Trust in Automation: Designing for Appropriate Reliance.* Calibrated trust. https://journals.sagepub.com/doi/10.1518/hfes.46.1.50_30392
- Skitka, Mosier & Burdick (1999). *Does automation bias decision-making?* Omission and commission errors. https://www.sciencedirect.com/science/article/pii/S1071581999902525
- Buçinca, Malaya & Gajos (2021). *To Trust or to Think: Cognitive Forcing Functions Can Reduce Overreliance on AI.* Less over-reliance, lower satisfaction. https://dl.acm.org/doi/10.1145/3449287
- Liao, Gruen & Miller (2020). *Questioning the AI: Informing Design Practices for Explainable AI User Experiences.* XAI answers users' questions. https://dl.acm.org/doi/10.1145/3313831.3376590
- Phillips et al. (2021). *Four Principles of Explainable Artificial Intelligence.* Knowledge limits. https://nvlpubs.nist.gov/nistpubs/ir/2021/NIST.IR.8312.pdf
- Rudin (2019). *Stop explaining black box machine learning models for high stakes decisions and use interpretable models instead.* Interpretable models first. https://www.nature.com/articles/s42256-019-0048-x
- Nielsen (1994). *10 Usability Heuristics for User Interface Design.* https://www.nngroup.com/articles/ten-usability-heuristics
- Akers, Jeffries, Simpson & Winograd (2012). *Backtracking Events as Indicators of Usability Problems in Creation-Oriented Applications.* Undo signals trouble. https://dl.acm.org/doi/10.1145/2240156.2240164
- Raskin (2007). *Never Use a Warning When You Mean Undo.* Prefer undo to warnings. https://alistapart.com/article/neveruseawarning/
- Brooke (1996). *SUS: A "Quick and Dirty" Usability Scale.* https://www.taylorfrancis.com/chapters/edit/10.1201/9781498710411-35/sus-quick-dirty-usability-scale-john-brooke
- Hart & Staveland (1988). *Development of NASA-TLX (Task Load Index).* https://www.sciencedirect.com/science/chapter/bookseries/pii/S0166411508623869
- Vella & Blincoe (2026). *The Impact of AI Coding Assistants on Software Engineering: A Longitudinal Study.* Creation shifts to verification. https://dl.acm.org/doi/10.1145/3861343
- Pu et al. (2025). *Assistance or Disruption? Exploring and Evaluating the Design and Trade-offs of Proactive AI Programming Support.* Proactivity trades efficiency against disruption. https://dl.acm.org/doi/full/10.1145/3706598.3713357
- Yang et al. (2024). *SWE-agent: Agent-Computer Interfaces Enable Automated Software Engineering.* Interface design for agents. https://proceedings.neurips.cc/paper_files/paper/2024/file/5a7c947568c1b1328ccc5230172e1e7c-Paper-Conference.pdf
- Debenedetti et al. (2024). *AgentDojo: A Dynamic Environment to Evaluate Prompt Injection Attacks and Defenses for LLM Agents.* Tool-returned data can hijack. https://proceedings.neurips.cc/paper_files/paper/2024/file/97091a5177d8dc64b1da8bf3e1f6fb54-Paper-Datasets_and_Benchmarks_Track.pdf
- Greshake et al. (2023). *Not What You've Signed Up For: Compromising Real-World LLM-Integrated Applications with Indirect Prompt Injection.* https://dl.acm.org/doi/10.1145/3605764.3623985
- OWASP. *AI Agent Security Cheat Sheet.* Least privilege; permissions outside the model. https://cheatsheetseries.owasp.org/cheatsheets/AI_Agent_Security_Cheat_Sheet.html
- Mallis et al. (2025). *CAD-Assistant: Tool-Augmented VLLMs as Generic CAD Task Solvers.* Tool-augmented CAD agent. https://cadassistant.github.io/

*Note on sources.* Books (Argyris & Schön 1978; Schön 1983; von Foerster 1974) are cited via catalogue or publisher pages (and Scott 2004 for von Foerster). Other links were found by web search, December 2026.
