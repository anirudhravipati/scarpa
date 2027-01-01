# Prior art & research literature — speech-anchored frames, deixis, paper capture, visual sensors and the intern agent

Literature researcher memo, 2027-01-01. Design-only. Complements `vision-events.md`, `speech-agent.md` (§3, §12), `media-streaming.md` §10,
`follow-me.md` (§8b) and `_addendum-visual-sensors.md` (§10). **Tags:** web search 2027-01-01; title/venue/link checked against
publisher/arXiv/ACL/CVF/ACM pages; `[preprint]` = arXiv/tech report only, `[industry]` = vendor blog/benchmark; numbers are as reported by
authors, not reproduced; literature through Dec 2026.

---

## 1. Bottom line — what the literature confirms, changes, or rules out

1. **Timestamped frames + word-timed ASR is the right interface — evidence, not taste.** EcoG-Bench (2026): replacing native video-audio
  input with timestamped frames + verified ASR word timing lifted the same model 17.0% → 42.9% on deictic what/where/when grounding (humans
  96.9%; `§2`). Supports "desktop ASR + selected frames, never video".
2. **Two real gaps.** Deixis research (`§2`) targets objects in egocentric scenes, not pointing at a paper drawing or pencil-tip→line;
  paper→plan research (`§6`) is offline/mechanical, not live phone-capture into a plan kernel with an agent (`§13`). We build and evaluate
  both.
3. **Building blocks exist.** Long-video work (`§4`): cheap always-on edge index, then query-time retrieval of a few frames under a token
  budget. Clarification (`§8`): ReferClaw's evidence-weighted candidates → cost-aware information-gain questions (options + "other/none") →
  claims labelled "video" vs "user".
4. **Timing is solvable; measure the residual.** Word-level timestamps exist in open ASR stacks; sub-ms software clock offset is achievable
  on commodity Wi-Fi (<250 µs; `§5`). ≤1 frame period is conservative for clocks; open risks are ASR word-boundary error and our browser/WS
  path.
5. **Numbers stay in the kernel.** VLMs are weak at spatial reasoning and pointing intent (`§2`, `§7`). **Tool-augmented perception works**
  (V*, Sketchpad, DeepEyes; `§10.3`): let the model ask for crops/zoom/OCR/enhanced views; every derived image is a *view* with provenance,
  never a measurement.
6. **Visual sensors are a well-supplied toolbox, none plan-specific** (`§10.1–10.2`: OCR/HTR, binarization, shadow/glare removal, line
  detectors, quality metrics). **Self-correction without external feedback is unreliable** (Huang 2024; Kamoi 2024; `§10.4`): diagnose with
  sensor checks and tool outputs; log tool gaps locally. Frontier systems (`§3`: Gemini Live Duplex 1, Realtime-Venus, LiveAV-Bench) are
  cloud/streaming/full-duplex — borrow their evaluation axes and dual-loop shape, not their transport.

---

## 2. Multimodal deixis and pointing ("look at this here")

- **Listening with the Eyes: Benchmarking Egocentric Co-Speech Grounding across Space and Time** (EcoG; Zhou et al.; `[preprint]`
  arXiv:2603.07966, Mar 2026; <https://arxiv.org/abs/2603.07966>): grounding "pass me *that*" needs What/Where/When from speech plus a brief
  pointing stroke; 811 egocentric clips, **ms-level stroke supervision**; humans 96.9% vs Gemini-3-Pro 17.0% natively, but **timestamped
  frame samples + verified ASR with word-level timing** lifted the same model to 42.9%. *Idea:* anchor on ASR word timestamps + the pointing
  moment; pass frames with timestamps and the utterance window; never ask a VLM to "listen" for *when* "this" was said.
- **Beyond Language: Grounding Referring Expressions with Hand Pointing in Egocentric Vision** (EgoPoint-Ground + SV-CoT; Li et al.;
  `[preprint]` arXiv:2603.26646, Mar 2026; <https://arxiv.org/abs/2603.26646>): >15k hand-pointing grounding samples; SV-CoT, a structured
  visual chain-of-thought fusing gesture and language, reports +11.7% absolute. *Idea:* prompt a VLM to separate pointing cue from
  linguistic cue; accept only coarse region words ("near the pencil tip") as `ESTIMATES` — a VLM box is still a pixel-derived number.
  **EgoPointVQA** (Choi et al., CVPR 2026): GPT-4o and Qwen3-VL-32B fail to resolve pointing — select frames deterministically and clarify
  on disagreement. **MICA** (Sarch et al., Findings of ACL 2025) shows keyframes + captions + gaze/speech cues beat frame-only retrieval —
  keep captioned observations as follow-me memory.
- **Classic pointer + speech prior.** **QuickSet** (ACM Multimedia 1997) fused speech with pen gestures on a map; **Co-reference via
  Pointing and Haptics** (ACL 2012 short; <https://aclanthology.org/N12-1058/>) found about two-thirds of referring expressions in their
  corpus had antecedents introduced by pointing/haptic acts, and pointing interacts with locatives ("this corner", "here"); **What's This?**
  (ICMI 2021) resolves spoken ambiguity with a touch — **tap-on-viewfinder** is the explicit complementary channel (already `camera_mark`).
- **Gap (`§2.2`).** **"What are you referring to?"** (SIGDIAL 2023; <https://aclanthology.org/2023.sigdial-1.16/>) treats referential
  ambiguity as clarification/repair — a first-class turn type, not an error. No benchmark exists for deictic reference to 2D drawing
  entities (wall, corner, dimension, grid line) on paper, pencil-tip→drawn-line association, or pre/post-roll windows and ambiguity
  thresholds.

---

## 3. Egocentric / wearable assistants and current real-time audio-visual systems

- **Ego4D** (Grauman et al., CVPR 2022; <https://ego4d.github.io/>; 3,670 h, 923 participants), **EgoSchema** (Mangalam et al., NeurIPS 2023
  D&B; 5,000+ MCQ pairs over minutes-long videos), **EgoLife** (Yang et al., CVPR 2025; 300 h multi-view video + EgoLifeQA): a drawing
  session is long-horizon memory over paper observations; none contains architectural drawing/paper data.
- **VisionClaw: Always-On AI Agents through Smart Glasses** (Liu et al.; `[preprint]` arXiv:2604.03486, Apr 2026;
  <https://arxiv.org/abs/2604.03486>): Meta Ray-Ban always-on perception + speech-driven delegation to OpenClaw agents; N=12 lab + 5-person
  deployment; 13–37% faster task completion — validates "speak a request → agent uses tools → result returns to the conversation"; cloud
  always-on capture is the opposite of our privacy default. **SuperGlasses** (CVPR 2026 Findings) and **Egocentric Co-Pilot** (WWW 2026)
  show egocentric assistants need tool/search trajectories.
- **Project Astra** (`[industry]` DeepMind; <https://deepmind.google/models/project-astra>), **Gemini Live 1 / Duplex 1** (`[industry]`
  DeepMind blog, 16 Dec 2026; Duplex "sees, listens and talks at once" and narrates while executing multi-step calls) and **LiveAV-Bench**
  (`[industry]` Google, Dec 2026;
  <https://storage.googleapis.com/gweb-uniblog-publish-prod/documents/liveav-bench__evaluating_real-time_audio-visual_full-duplex_assistants.pdf>):
  4 live systems (861 tapes, 1,944 moments), Natural/Smart/Fast index 47.1–72.8, median TTFA 0.6–2.2 s, visual abstention 82.0–91.4,
  **proactivity the largest bottleneck for every system**. *Idea:* adopt those axes (fast, smart, honest abstention, *not* over-asking);
  cloud video streaming is a user-expectation benchmark, not our architecture.
- **Realtime-Venus** (`[preprint]` Ant Group & Tsinghua; <https://realtime-venus.github.io/>, arXiv:2609.13814, Sep 2026): full-duplex
  speech with **asynchronous delegation** — a live perception/speech loop plus a delegated-task "Harness" capturing a **frozen request
  snapshot**, routing to capabilities and returning a reply to the same session. *Idea:* the two-loop shape we need (bridge's live voice
  loop + agent's long-running tool loop returning a proposal to the same phone thread); borrow the frozen snapshot for agent turns
  (transcript + frame refs at the deictic instant) and "frontend controls when the reply is spoken" (TTS only after proposal/status).

---

## 4. Query-driven frame/keyframe selection and agentic video understanding

- **Moment-DETR / QVHighlights: Detecting Moments and Highlights in Videos via Natural Language Queries** (Lei, Berg & Bansal, NeurIPS 2021;
  <https://proceedings.neurips.cc/paper/2021/hash/62e0973455fd26eb03e91d5741a4a3bb-Abstract.html>): end-to-end moment boundaries + saliency
  from a text query; QVHighlights is the multi-moment benchmark. Surveys: **Video Moment Localization** (ACM CSUR 2023), **Temporal Sentence
  Grounding in Videos** (arXiv:2201.08071). *Not applicable* as a model to train, but the formulation — a query scores temporal windows for
  relevance/saliency — is our `frames.resolve` ranking problem; candidates are pinned around `voice_start..voice_stop`.
- **VideoAgent** (Wang et al., ECCV 2024; <https://link.springer.com/chapter/10.1007/978-3-031-72989-8_4>): an LLM iteratively localizes
  segments and inspects frames via tools with structured memory instead of ingesting all frames. **DrVideo** (Ma et al., CVPR 2025): coarse
  text document → retrieval → multi-stage agent loop to find missing information. *Idea:* the agent loop `frames.resolve(ref) → metadata +
  few frames → inspect → ask again`; our coarse "document" is the event/observation index (vision-events §3) — read it first, pull pixels
  only when insufficient; keep retrieval deterministic and loggable.
- **Q-Frame** (Zhang et al., ICCV 2025) and **FOCUS** (ICLR 2026): query-relevant frames under a token budget; Q-Frame adapts per-frame
  resolution; FOCUS is training-free and avoids pre-filtering that misses informative moments — our attachment budget (≤768 px derivative,
  2–3 images/turn, ≤6 per look) is a token-allocation decision; make resolution adaptive (full derivative for the judged target frame).
  **Venus** (Ye et al., IEEE INFOCOM 2026) and **Muse** (`[preprint]` arXiv:2612.01295, Dec 2026) are edge–cloud splits: Venus sinks
  segmentation, keyframe memory and query-time selection to the edge (15×–131× latency reduction reported); Muse answers from compact cloud
  memory and uploads extra frames only when needed. *Idea:* support for vision-events' relay-side index + query-time promotion; keep
  memory/retrieval local; their edge is a GPU node, not a phone browser — measure our decode budget.
- **Surveys / backdrop**: **Agentic Video Understanding: A Survey** (`[preprint]` Deng et al., arXiv:2609.31713, 2026) and **Towards Online
  Interactors** (`[preprint]` 2026): context bottleneck → hierarchical evidence memory; evidence sparsity → active acquisition; streaming =
  proactive vs reactive. **Streaming video LLMs** (VideoLLM-online, CVPR 2024; StreamingEval, Findings of ACL 2026; Video-LLaMA, EMNLP 2023
  Demo; LLaVA-Video; Qwen2-VL) are *not applicable* for v1 (many tokens/query, GPU, video streamed into a model); Qwen2-VL confirms token
  cost scales with pixels.

---

## 5. Speech timing, forced alignment, and A/V clock sync

- **Whisper** (Radford et al., ICML 2023, PMLR 202; <https://proceedings.mlr.press/v202/radford23a.html>): weakly supervised multitask ASR;
  its repo offers word timestamps via **DTW over decoder cross-attention** (implementation feature) — cheap but coarse/jittery;
  **CrisperWhisper** (Zusag et al., Interspeech 2024) improves DTW precision via tokenizer changes. *Idea:* if Whisper DTW is the only
  source, tag `timing_source:"asr_words"`, expect tens-of-ms jitter, widen the anchor window. **WhisperX** (Bain et al., Interspeech 2023;
  <https://www.isca-archive.org/interspeech_2023/bain23_interspeech.pdf>): VAD-cut utterances, ~30 s chunks at minimally active boundaries,
  then **phoneme-level forced alignment (wav2vec2)** — the reference desktop-ASR design, and its boundary rule gives clean trim provenance
  (vision-events §4 notes `trim_silence` offsets are lost today).
- **CTC-Segmentation** (Kürzinger et al., SPECOM 2020), **NeMo Forced Aligner** (Rastorgueva et al., Interspeech 2023), **Nemotron 3.5
  Transcribe** (NVIDIA, Oct 2026; <https://research.nvidia.com/labs/nemotron/files/NVIDIA-Nemotron-3.5-Transcribe-Technical-Report.pdf>):
  CTC alignment gives token/word/segment times with or without reference text; Nemotron's checkpoint adds a **CTC adapter** aligning its
  transcript without changing text. *Idea:* prefer an ASR with a native CTC/alignment head (or a small forced-alignment pass on the
  committed utterance); keep `timing_source` explicit; never silently upgrade "estimated". **VAD** (Silero/WebRTC): keep push-to-talk
  boundaries as ground truth for capture-window opening; VAD only trims silence and preserves offsets.
- **Clock standards**: NTPv4 (RFC 5905; <https://www.rfc-editor.org/rfc/rfc5905>) — offset = ((t2−t1)+(t3−t4))/2 with RTT plus drift;
  RTP/RTCP (RFC 3550) — sender reports/reference-clock timestamps for A/V alignment; IEEE 1588-2019 PTP (sub-µs hardware sync, overkill).
  *Idea:* NTP-style exchange (phone `t0`; relay `t1` receive, `t2` send; offset + RTT on a timer; fit drift linearly). `capture_ts_us` on
  the phone's monotonic clock (`performance.now()`/VideoFrame timestamp), not `Date.now()` wall time at send (today's page).
- **Wireless Software Synchronization of Multiple Distributed Cameras** (Ansari et al., Google, `[preprint]` arXiv:1812.09366, 2018;
  <https://arxiv.org/abs/1812.09366>): pure-software smartphone-camera sync over Wi-Fi, **<250 µs on unmodified commodity hardware**, before
  capture, no image content. *Idea:* tight offset sync is achievable in software; residual error will be dominated by audio-vs-video capture
  scheduling inside the phone and ASR word boundaries — measure both; re-sync in-session. **Syncalize** (Zendel et al., ICCV 2025
  Workshops): crafted video embeds visual+audio timecodes — a lab-only clapper fixture for `qa-oracle` sync tests.

---

## 6. Sketch, diagram, paper and paper→plan understanding

- **IMISketch** (Pattern Recognition Letters 2014) and **Interactive Interpretation of Structured Documents: Handwritten Architectural
  Plans** (Pattern Recognition 2015; <https://www.sciencedirect.com/science/article/abs/pii/S0031320315000473>): the analyzer solicits the
  user when interpretation is ambiguous; evaluated on handwritten architectural plans. *Idea:* direct 2014–15 precedent for "the agent asks
  when a stroke/annotation is ambiguous": clarify inside sense→observation ("door or note?") and record the answer as declared provenance.
- **Learned vectorization / drawing text**: **Raster-to-Vector** (Liu et al., ICCV 2017), **CubiCasa5K** (Kalervo et al., SCIA 2019), **Deep
  Vectorization of Technical Drawings** (Egiazarian et al., ECCV 2020), **Deep Sketch Vectorization via Implicit Surface Extraction** (ACM
  TOG 2024), **Structural Analysis of Hand-Drawn Engineering Sketches** (Sensors 2024), **Text Detection and Recognition on Architectural
  Floor Plans** (Automation in Construction 2024): work on printed/CAD-rendered floorplans, need large datasets; hand-drawn sketches get
  dedicated small pipelines. *Idea:* the learned "clean then vectorize" split mirrors sense→kernel; borrow text/region detection as a
  refusal/ask trigger and corner/junction detection as a deterministic candidate generator; do not let learned output be plan geometry
  without calibration + residual checks. **Classical baseline:** Potrace and RDP on rectified frames — threshold/skeleton → line fit →
  simplify with residual; cheap in Rust, testable on synthetic sheets.
- **Sketch-to-CAD** (Sketch2CAD, ACM TOG 2020; SketchGraphs; Vitruvion; DeepCAD, ICCV 2021): "sketch edit → CAD operation" mapping and
  constraint-graph representations — the constraint graph (entities + relations) is the right mental model for an observation diff, and
  Sketch2CAD's edit→operation loop is the mechanical analogue of "new strokes → proposed edits"; not applicable as a generator (3-D
  mechanical CAD; plan geometry never model-made). **Document capture:** DocUNet (CVPR 2018), DewarpNet (ICCV 2019), UVDoc (ACM TOG 2023),
  Zhang calibration (TPAMI 2000), AprilTag (Olson, ICRA 2011): for a flat sheet, planar homography from a detected paper quad (+ declared
  sheet size or printed fiducial) is the appropriate, explainable calibration; learned dewarping is for curved pages and adds unexplainable
  distortion. Keep `calibration:"unclaimed"` until quad + size exist.

---

## 7. Spatial and plan reasoning with multimodal LLMs (why numbers stay in the kernel)

- **Thinking in Space / VSI-Bench** (Yang et al., CVPR 2025), **SpatialVLM** (Chen et al., CVPR 2024), **Visual Spatial Reasoning** (Liu et
  al., TACL 2023): spatial reasoning must be trained/data-augmented; off-the-shelf MLLMs remain weak on multi-view/3D and metric questions.
  **FloorplanQA** (Rodionov et al., ICML 2026) tests LLMs on structured symbolic layouts; **Blueprint-Bench** (Petersson et al.,
  `[preprint]` arXiv:2509.25229, 2025) asks models to turn ~20 apartment photos into a floorplan — most at or below random baseline. *Idea:*
  a VLM must not answer "how long / how far / does it intersect" from pixels; query exact entities/relations from the kernel.

---

## 8. Agent systems: clarifying questions, voice loops, proposals and tool safety

- **ClarifyGPT** (Mu et al., FSE 2024; <https://dl.acm.org/doi/full/10.1145/3660810>) asks targeted questions before generating code;
  **AmbigQA** (Min et al., EMNLP 2020) established that ambiguous questions have multiple answers — domain version: "detect missing
  scale/material/annotation/layer before proposing". **ReferClaw: Disambiguating User Intent for Egocentric Assistance** (`[preprint]`
  arXiv:2611.07683, 2026; <https://arxiv.org/abs/2611.07683>): **Intention Grounding Agent** builds candidate interpretations with visual
  evidence and scores; **Cost-Aware Clarification Agent** generates ≤6 questions contrasting candidates by
  identity/occurrence/location/action as **option partitions with "other/none"**, selecting by expected information gain vs respondent
  effort; **Evidence-Fused Answering Agent** separates video-observed from user-stated claims. Disabling asking dropped accuracy 74.3% →
  66.9%; ungrounded candidate evidence cost 11.3 points. *Idea for Scarpa:* template for `ask_user` — short evidence-weighted candidate
  list; ask only if the top two are close and the answer changes the action; offer 2–3 concrete options plus "neither" ("100 mm or 200 mm —
  or tell me the scale"); tag every answer/claim provenance.
- **Ask or Assume?** (Edwards & Schuster, Findings of EMNLP 2026; <https://aclanthology.org/2026.findings-emnlp.15/>): on underspecified
  SWE-bench Verified, a **Main Agent** + an **Intent Agent** monitoring state history for missing information reaches resolve rates
  comparable to a fully specified issue — decouple "is anything missing?" from "do the tool call". **CIGAsk** (Findings of EMNLP 2026),
  **Structured Uncertainty Guided Clarification** (Findings of ACL 2026), **Uncertainty-Aware Clarification ... with Information Gain**
  (Deng et al., ICML 2026), **AMBIG-SWE** (ICLR 2026): prompting alone asks every time or rarely; an explicit information-gain/cost
  criterion improves when to ask. *Idea:* make the ask policy a small deterministic scorer over candidate interpretations and missing slots
  (not "the model felt unsure"); cap asks/min; report unnecessary-ask rate.
- **Teaching Vision-Language Models to Ask** (ClearVQA / Ask-LLaVA; Jian et al., ACL 2025; <https://aclanthology.org/2025.acl-long.182/>):
  visual-question ambiguity categories + SFT/DPO so models recognise ambiguity and ask; map categories onto ours — unclear referent, unclear
  drawing content, unclear intended action — as clarification test scenarios. **Voice loops**: **Moshi** (`[preprint]` arXiv:2410.00037,
  2024) models both audio streams for full duplex; **τ-bench** (Yao et al., ICLR 2025; tool-agent-user interaction with simulated users +
  rules); **τ-Voice** (Ray et al., ICML 2026), **FD-ToolBench** (`[preprint]` arXiv:2612.50110, Dec 2026; 1,420 scenarios, seven decisions
  across live tool calling and asynchronous result delivery), **Full-Duplex-Bench-v2** (ACL 2026 Short). *Idea:* push-to-talk is a
  deliberate v1 simplification (architect holds a pencil); full duplex not required, but async tool-result delivery during an ongoing
  conversation is (follow-me); FD-ToolBench's decision list and τ-bench's simulated-user-with-rules are templates for QA-pod follow-me
  scenarios.
- **Mixed initiative & tool safety**: **Horvitz** (CHI 1999) and **Amershi et al.** (CHI 2019) — weigh uncertainty and costs, minimize error
  cost, support correction; the honesty register and `PROPOSED → confirm` are a principled instance. **ToolEmu** (ICLR 2024), **AgentDojo**
  (NeurIPS 2024 D&B), **Agent-SafetyBench** (arXiv:2412.14470, 2024), **CaMeL** (IEEE 2026;
  <https://ieeexplore.ieee.org/document/11691650>), **IPIGuard** (EMNLP 2025), **AttriGuard** (USENIX Security 2026): tool-returned content
  can hijack agents; defenses = capability-separated control/data flow (CaMeL), tool-dependency graphs (IPIGuard), causal attribution of a
  call to user intent vs untrusted observation (AttriGuard). *Idea:* transcript and paper text/annotations are untrusted data; a spoken
  sentence or note on the sheet that reads like an instruction must never authorise a tool call; provider requests carry only the turn's
  tools; AgentDojo-style injection fixtures offline.

---

## 9. Latency, edge–cloud split, on-device limits, privacy

- **OpenGlass** (Li & Yao, ACL 2026 Demo; <https://aclanthology.org/2026.acl-demo.82/>): ESP32 glasses capture + nearby consumer device
  running a local MLLM and local TTS; **993 ms median user-to-audio** (resized payload), **1,625 ms** raw 1280×720, 97.5%/93.3% of trials <2
  s, local-first by default. Also **VaVLM** (IEEE 2025), **UniOVA** (IMWUT 2026), Venus/Muse (§4). *Idea:* closest local-first architecture
  (sensor + nearby compute + single on-demand frame + ASR + TTS) and a credibility anchor for a ~1 s "user-to-audio" target; phone = sensor,
  desktop = compute over the Wi-Fi relay.
- **On-device VLM reality check**: **BlinkAgent** (`[preprint]` arXiv:2612.26032, Dec 2026): 26.1–32.5 s for two-step tasks (up to 95.2 s)
  on a flagship phone NPU, ≥79.6% inference, cut to 2.05 s/step on a Galaxy S26 Ultra only with a co-designed system; **How Far Are We From
  On-Device VLM Inference?** (arXiv:2610.40039, 2026) confirms prefill/decode costs and phase-dependent NPU behaviour. *Idea:* do not run
  the VLM on the phone in v1 (vision-events §6: v1 can ship without any VLM). **Privacy-preserving visual assistants**: **EgoVeil**
  (`[preprint]` arXiv:2611.10578, 2026; <https://arxiv.org/abs/2611.10578>) converts localized visual regions into structured semantic
  observations and decides what to obscure from user preferences; **VisGuardian** (CHI 2026), **SITARA** (IEEE 2026), **Privacy-Preserving
  Agentic AR** (Expert Systems 2026) — on-device redaction at capture, data-never-leaves-device. *Idea:* EgoVeil's "structured observations,
  not pixels, where possible" is our sensor→agent boundary; send pixels only when naming/describing requires them, and disclose it.

---

## 10. Addendum 4 — visual sensor toolbox, tool-augmented perception and agent self-diagnosis

### 10.1 OCR and handwriting / diagram text recognition

- **TrOCR** (Li et al., AAAI 2023; <https://ojs.aaai.org/index.php/AAAI/article/view/26538>): image Transformer encoder + text Transformer
  decoder, pre-trained then fine-tuned end-to-end for printed and handwritten line recognition. **CRNN** (Shi et al., IEEE TPAMI 2017): CNN
  + BiLSTM + CTC recognizer backbone. **DBNet** (Liao et al., AAAI 2020): differentiable-binarization text detector. **Handwritten Text
  Recognition: A Survey** (IEEE TPAMI 2026; <https://ieeexplore.ieee.org/document/11303599>): HTR has matured on benchmarks but remains
  sensitive to domain shift, layout and low-resource styles. *Idea for Scarpa:* OCR = detect text regions → per-box recognizer → `{text,
  box, confidence}` as observed text, never a measurement: a recognised "3600" is not a length; it becomes a plan value only if the
  architect confirms. Label "OCR not installed" if no local model is bundled in v1.
- **Handwriting on drawings is the weak spot.** **Online Handwritten Diagram Recognition with Graph Attention Networks** (2019;
  <https://dl.acm.org/doi/10.1007/978-3-030-34120-6_19>) shows diagram text + structure is harder than plain HTR because of 2-D layout;
  engineering-drawing text papers (IEEE 2020 P&ID text; Automation in Construction 2024 floor plans; Frontiers in Built Environment 2026
  rebar annotations) address printed/CAD drawings, not pencil notes. *Idea:* invert the trust order — printed text higher confidence,
  handwritten notes low confidence with explicit "unread" → "is this what it says?" clarification (IMISketch-style asking, `§6`); never let
  a language model guess unreadable text. OCR of "3600" or "1:100" is an observation about ink; scale must still be declared or calibrated
  from sheet size (vision-events §7).

### 10.2 Line detection, vectorization, preprocessing and quality sensors

- **Line detection**: **LSD** (Grompone von Gioi et al., IEEE TPAMI 2010; <https://ieeexplore.ieee.org/document/4731268>) — parameter-free
  linear-time segment detector; review in **A Comprehensive Review of Image Line Segment Detection and Description** (`[preprint]`
  arXiv:2305.00264); learned variants **Deep Hough Transform for Semantic Line Detection** (IEEE TPAMI 2022) and **DeepLSD** (Pautrat et
  al., CVPR 2023). *Idea:* classical LSD/Hough on the rectified frame gives candidate wall/axis segments cheaply and deterministically; the
  kernel still fits exact geometry and reports residuals.
- **Binarization and enhancement**: **A Comprehensive Review on Document Image Binarization** (J. Imaging 2025;
  <https://www.mdpi.com/2313-433X/11/5/133>) covers Otsu global thresholding (1979) and adaptive local methods (Niblack/Sauvola-style), plus
  learned binarizers; **A Survey on Deep Learning Based Document Image Enhancement** (`[preprint]` arXiv:2112.02719) catalogues
  binarization, deblurring, denoising, dewarping. *Idea for Scarpa:* offer a small fixed menu of derived views computed deterministically in
  Rust on a rectified crop — grayscale, contrast/gamma, adaptive threshold, inverted ink mask (pencil/blue-channel emphasis) — each with
  parameters + provenance and never as a measurement input.
- **Shadow, glare, illumination**: **A Comprehensive Survey on Shadow Removal from Document Images** (Vicinagearth 2025;
  <https://link.springer.com/article/10.1007/s44336-024-00010-9>), **Removing Shadows from Images of Documents** (ACCV 2016), **Document
  Image Shadow Removal Guided by Color-Aware Background** (CVPR 2023); glare: **SHDocs** (NeurIPS 2024 D&B). *Idea:* treat shadow/glare as
  quality findings + optional illumination-flattened view (divide by a blurred background estimate; mask saturated pixels), not truth:
  record "shadow detected in region R", suggest re-angle/re-capture before trusting ink there. Learned removal can hallucinate strokes — a
  view only, never the measurement frame.
- **Skew, sharpness, quality**: **An Overview of Existing Literature on Document Skew Detection** (MJCS 2023); **Analysis of Focus Measure
  Operators for Shape-from-Focus** (Pertuz et al., Pattern Recognition 2013) surveys Laplacian/variance/tenengrad sharpness (basis of
  vision-events' sharpness score); **BRISQUE** (Mittal et al., IEEE TIP 2012) — no-reference quality score. *Idea:* quality sensors return
  named diagnostics + fix: `motion_blur`, `defocus`, `low_effective_dpi` (paper px ÷ paper mm), `glare_saturation`, `shadow_gradient`,
  `paper_quad_low_conf`, `occluded_by_hand`, `uncalibrated` — each with score, provenance and suggested fix ("hold still", "move from lamp",
  "show full sheet"). Hand/pencil occlusion has no dedicated paper we found — deterministic skin/ink seed or a coarse VLM "hand covering
  lower-left" `ESTIMATES` only.

### 10.3 Multimodal agents that use visual tools (zoom/crop/OCR/sketch)

- **V*: Guided Visual Search as a Core Mechanism in Multimodal LLMs** (Wu & Xie, CVPR 2024;
  <https://openaccess.thecvf.com/content/CVPR2024/papers/Wu_V_Guided_Visual_Search_as_a_Core_Mechanism_in_Multimodal_CVPR_2024_paper.pdf>):
  the MLLM generates a visual search (grounding + crop/zoom) for small/occluded details, then answers from the focused region; introduces
  V*Bench. *Idea for Scarpa:* a `view` tool that crops/zooms a frame or a rectified paper region and attaches the crop with provenance — a
  view, not a measurement; high-res detail (dimension note, hatch) becomes legible without sending the whole sheet at full resolution.
- **Visual Sketchpad** (Hu et al., NeurIPS 2024) gives the model a drawable sketchpad + tools for auxiliary lines it then reasons over;
  **VISPROG** (Gupta & Kembhavi, CVPR 2023) and **ViperGPT** (Surís et al., ICCV 2023) treat compositional visual reasoning as executable
  programs over vision modules. *Idea:* a sensor-overlay view (detected stroke/line mask on the image) is the honest analogue of the
  sketchpad; program-like chains (crop → OCR → overlay) are bounded and logged, and never emit numbers.
- **Learning to use vision tools**: **DeepEyes** (ICLR 2026) trains crop/zoom tool use end-to-end with RL without SFT cold-start; **What
  Does Vision Tool-Use RL Really Learn?** (Ma et al., ICML 2026; <https://proceedings.mlr.press/v306/ma26as.html>) disentangles tool-induced
  vs intrinsic effects of crop-and-zoom (gains may come from the image transformation, not reasoning); **VisualToolBench** (EMNLP 2026),
  **VTool** (Springer 2026) and **Don't Show Pixels, Show Cues: ... Perception Programs** (CVPR 2026) benchmark / argue for returning
  tool-generated cues and programs rather than raw pixels. *Idea:* do not assume the provider VLM has RL-trained zoom; expose tools through
  the agent runtime (schema + loop budget) and return structured cue payloads ("OCR: …; quality: blur 0.82") alongside a small image.

### 10.4 Self-reflection, failure diagnosis, and tool-gap feedback

- **Self-correction needs external signal**: **Reflexion** (NeurIPS 2023), **Self-Refine** (NeurIPS 2023), **Self-Debug** (ICLR 2024),
  **CRITIC** (ICLR 2024) improve outputs when reflection is grounded in task feedback / unit tests / tool critiquing. But **LLMs Cannot
  Self-Correct Reasoning Yet** (Huang et al., ICLR 2024;
  <https://proceedings.iclr.cc/paper_files/paper/2024/file/8b4add8b0aa8749d80a34ca5d941c355-Paper-Conference.pdf>) finds self-correction
  without external feedback often degrades reasoning, and **When Can LLMs Actually Correct Their Own Mistakes?** (Kamoi et al., TACL 2024)
  concludes prompted-LLM feedback rarely yields reliable self-correction. *Idea for Scarpa:* the "not up to the mark" diagnosis must run
  deterministic checks first (sharpness/blur, glare, paper-quad, effective dpi, occlusion, calibration, sensed residual, OCR confidence) and
  feed those results to the model — never ask it to "reflect" on pixels alone; label the diagnosis as an estimate.
- **Diagnosing agent/tool failures**: **Tools Fail: Detecting Silent Errors in Faulty Tools** (EMNLP 2024) — models struggle to notice tools
  returning wrong results silently; **Benchmarking Failures in Tool-Augmented Language Models** (NAACL 2025) and **Can Tool-Augmented LLMs
  Be Aware of Incomplete Conditions?** (arXiv:2406.12307) probe missing preconditions; **Why Do Multi-Agent LLM Systems Fail?** (Cemri et
  al., NeurIPS 2025 D&B) gives a failure taxonomy (specification, inter-agent misalignment, verification/termination). Recent diagnosis
  work: **ReflecTool-Bench** (ACL Findings 2026), **Towards Self-Improving Error Diagnosis in Multi-Agent Systems** (ACL Findings 2026),
  **AgentDebugX** (EMNLP 2026 Demo; <https://aclanthology.org/2026.emnlp-demos.52/>; Detect → Attribute → Recover → Rerun with root-cause
  diagnosis). *Idea for Scarpa:* each diagnosis is a record `{turn, frame_ids, checks:{...scores}, suspected_cause:
  "image_quality|sensor_gap|calibration|ambiguity|model_limitation", evidence_refs, suggested_action, confidence}`; bounded "Detect →
  Attribute → Retry once → Ask or stop" loop.
- **Tool-gap feedback and tool creation**: **CRAFT** (ICLR 2024) and **CREATOR** (EMNLP Findings 2023) let models create and retrieve new
  tools when existing ones are insufficient; **ToolBeHonest** (EMNLP 2024) and **ToolFailBench** (`[preprint]` arXiv:2607.04686, 2026)
  benchmark tool-use hallucination/failures. *Idea for Scarpa:* an agent's "I wished I had OCR / shadow removal / a zoom crop" is a
  structured sensor wishlist record (task, missing capability, frame/moment ref, why current tools failed, suggested sensor,
  model_id/capability flags) in the local audit log and Error Inbox — never executed automatically, never telemetry. CRAFT's create-tool
  loop is the long-term growth path (a reviewed Rust sensor slice), not something the runtime synthesizes.
- **Honest uncertainty and abstention**: **Know Your Limits: A Survey of Abstention in LLMs** (TACL 2025), **BeHonest**, **Can LLMs Express
  Their Uncertainty?** (Xiong et al., ICLR 2024) — LLMs are overconfident when verbalising confidence. *Idea:* never trust free-form "I'm
  80% sure"; store model-reported confidence as an `ESTIMATE` alongside deterministic check scores that justify a retry or refusal.
  Model-capability differences are large across backbones (EcoG's interface effect, VTool/VisualToolBench rankings): store `model_id` +
  `capabilities_used` on every diagnosis/wishlist record so "this model cannot read handwriting" is learnable from the local log.

---

## 11. Synthesized shortlist — 15 methods worth piloting (with effort/risk)

Effort: S ≤ ~1 slice-week for a first prototype; M = a slice with measurement; L = multi-slice/research. Risk = chance it fails our
constraints or measurement bar.

| # | Method | Source | First concrete use in Scarpa | Effort | Risk / caveat |
|---|---|---|---|---|---|
| 1 | Timestamped frames + word-timed ASR as the agent interface (never feed video) | EcoG (§2) | Turn context: `[moment m-… at t=…; words from/to ms]` + 1–3 frames | S | Low; exposing word times in provider messages |
| 2 | NTP-style sync + pin on `voice_start` (pre-roll) / close on `voice_stop` + post-roll; deictic word anchor | RFC 5905; Ansari <250 µs; vision-events §3/§5 | `clock_sync`, monotonic `capture_ts_us`, pinned ring window | M | Low–med; phone A/V scheduling skew; pre/post-roll unstudied |
| 3 | Forced-alignment fallback (wav2vec2/CTC or ASR with CTC head), preserve VAD trim offsets | WhisperX; CTC-Seg.; NeMo FA; Nemotron (§5) | `timing_source` + `words[...]`; `estimated_linear` labelled | M | Med; dependency size/licence/CPU; trim offsets lost today |
| 4 | Deterministic frame ranking + contact sheet + explicit `ambiguous` flag → ask | vision-events §5; EcoG/EgoPointVQA | `frames.resolve` → best frame + ≤4 candidates + provenance | S–M | Low–med; heuristic weights; must be deterministic |
| 5 | Two-tier relay store + local-first split + agent retrieval loop with budgeted resolution | FilterForward/NoScope; Venus/Muse; VideoAgent; FOCUS; OpenGlass | Short ring, low-res index, moments; digest first, ≤6 images/look | M | Low–med; relay JPEG decode cost; context bloat |
| 6 | Clarification policy: evidence-weighted candidates + cost-aware expected information gain; options + "other/none" | ReferClaw; CIGAsk; Ask or Assume? (§8) | `ask_user` for scale/material/annotation/referent; cap asks/min | M | Med; needs slot/ambiguity model + eval; over-asking fails UX |
| 7 | Evidence-labelled answers/observations ("seen in frame" / "you said" / "sensor computed") | ReferClaw EFA; honesty register | Provenance on observation/clarification records; VLM notes `ESTIMATES` | S | Low; prompt + schema discipline |
| 8 | Visual sensor toolbox: crop/zoom + OCR (text/box/conf) + fixed deterministic enhancement views, provenance per view | V*; Sketchpad; TrOCR; CRNN; DBNet; binarization/shadow reviews (§10.1–10.3) | `view`/`ocr` on frame or rectified region; OCR = observation, not measurement; "unread" → ask | M | Med; handwriting accuracy poor; no model → "OCR unavailable" |
| 9 | Quality/diagnostic sensors + suggested fix (sharpness, glare/shadow, dpi, paper-quad, occlusion, calibration) | Pertuz 2013; BRISQUE; shadow/glare surveys; vision-events §5 | `quality.check(frame/region)` → named diagnostics + fix text | S–M | Low; thresholds need calibration; hand/pencil occlusion detector to build |
| 10 | Self-diagnosis + tool-gap wishlist loop (checks first, labelled cause, bounded retry, local audit) | Huang 2024; Kamoi 2024; Tools Fail; AgentDebugX; CRAFT (§10.4) | On "not up to the mark": checks → cause → retry once → record; wishlist in Error Inbox | M | Med; no invented causes; no auto tool creation |
| 11 | Calibration gate: paper-quad homography + declared size (optional fiducial); no mm claims when unclaimed | Zhang; AprilTag; vision-events §7 | `calibration:{state,paper_mm?}`; agent offers calibration | S–M | Low; homography standard; curvature/blur limits accuracy |
| 12 | Capability-scoped tool calls + mixed-initiative proposal/confirm + injection fixtures | Horvitz; CaMeL; AgentDojo; AttriGuard; ToolEmu (§8) | Tools whitelisted per turn; confirm before proposal; transcript/paper untrusted | M | Med; architecture, not a prompt — keep v1 simple |
| 13 | Interactive sketch interpretation + deterministic vectorization (LSD/Hough, Potrace/RDP, ask on ambiguity) | IMISketch; Pattern Rec. 2015; LSD (§6, §10.2) | When sense can't decide (door vs note), ask; residuals reported | M–L | Med; no benchmark for hand-drawn plans; synthetic-sheet tests |
| 14 | Pixel minimisation + structured observations + capture-time redaction option | EgoVeil; VisGuardian; SITARA (§9) | Prefer sensed entities/transcript to pixels; downscaled derivative; disclosure | S–M | Low–med; non-paper redaction needs deterministic mask |
| 15 | Evaluation harness from research axes: deictic accuracy, abstention, unnecessary-ask, TTFA, sync error, diagnosis accuracy | EcoG; ReferClaw; LiveAV-Bench; FD-ToolBench; VisualToolBench | Scripted follow-me/bad-image scenarios; p50/p95 sync + ask/abstain/diagnosis rates | M | Low; test pod owns oracle and fixtures |

**Suggested pilot order (proposal):** 1, 2, 4 → 3, 5, 6, 7, 9, 15 → 8, 10, 11, 12, 14 → 13. Items 1–2 answer addendum 3 ("look at this
here"); items 8–10 answer addendum 4 (sensor toolbox + self-diagnosis).

---

## 12. Alternatives the literature says **not** to lead with

- **Streaming video/audio into a video-native LLM** (VideoLLM-online, Gemini Live Duplex, Project Astra): cloud, continuous pixels,
  token-heavy; EcoG's ablation says timestamped frames + word timing is better observed for deixis, not merely cheaper. Revisit only as
  explicit opt-in.
- **Training Moment-DETR-style models or gesture encoders in-house** (`§2`, `§4`): labelled data we lack; deterministic windowing + ranking
  + clarification first. **Running the VLM on the phone** (`§9`): seconds per step even on flagships. **Learned lip-sync / A-V offset
  estimation** (`§5`): no face in view, unexplainable number.
- **Learned generators or learned shadow/glare removal as the measurement image** (`§6`, `§10.2`): enhancement outputs are views, never
  measurement inputs; plan geometry never model-generated.
- **Prompted LLM "self-reflection" as the diagnosis method** (`§10.4`): unreliable without external feedback; use sensor checks, tool
  outputs and architect answers. **Full-duplex always-listening voice** (`§8`): push-to-talk fits a pencil-holding architect; we need async
  tool-result delivery and barge-in on TTS, not continuous duplex.

---

## 13. Honest gaps — where no good research exists

1. **Live phone-camera paper-plan capture → incremental plan kernel with a voice agent.** No paper found; closest are offline floorplan
  vectorization (`§6`), 2014–15 interactive sketch interpretation, and mechanical sketch-to-CAD. Scarpa's sense→observation→diff→proposal
  loop with `FACTS/DERIVED/ESTIMATES/PROPOSED` labels would be novel — write it up rather than cite a method.
2. **Deixis on a static 2-D drawing + word-window policy.** No benchmark for "this corner / this wall / this dimension" against paper-plan
  entities, or pencil-tip/finger→drawn-line association under hand-held blur/occlusion; no study of optimal pre/post-roll, deictic-word vs
  whole-utterance timing, or ambiguity thresholds.
3. **Architecture-domain clarification.** No study of which questions an architect tolerates while drawing (scale, material, annotation,
  layer) or of cadence; annoyance is answerable only by field trials.
4. **Handwritten annotations on architectural sketches.** HTR benchmarks assume text lines, not sparse pencil notes, arrows and dimension
  strings over a drawing (`§10.1`); OCR confidence there is unvalidated.
5. **Plan-specific visual sensor toolbox.** Crop/zoom VLM tools are trained mostly on natural images/GUI; binarization/shadow/glare research
  is document-text-centric. No paper says which enhancement views help a VLM read a hand-drawn plan, or which quality threshold predicts
  agent error — measure it.
6. **Self-diagnosis of "not up to the mark" in vision agents + tool-gap wishlist.** Failure-attribution work is for text/code/multi-agent
  traces; no study of an agent diagnosing sensorially why an interpretation missed (blur vs glare vs occlusion vs resolution vs calibration
  vs model), and no benchmark for tool-gap wishlist records.
7. **On-device/local VLM quality for sketches/plans, and prompt injection in voice + paper capture.** No reported small-local-VLM results on
  architectural line drawings or handwriting; no study of a spoken/printed instruction on a sheet, injected ASR transcript or provider image
  text hijacking a drafting agent.
8. **Evaluation of "the agent as an intern" in a CAD/plan tool world.** No public benchmark combining paper frames, a deterministic geometry
  kernel, clarifying questions and plan-edit proposals; τ-bench/FD-ToolBench/ReferClaw/VisualToolBench give shapes, not a baseline. Define
  our own (qa-oracle memo).

---

## 14. Citation notes and uncertainty

- **Venue corrections found while verifying:** Moment-DETR + QVHighlights is NeurIPS 2021 (one paper); WhisperX is Interspeech 2023;
  CTC-Segmentation is SPECOM 2020; LSD is IEEE TPAMI 2010 (early access 2008); DeepEyes is ICLR 2026.
- **Venues not expanded:** `[preprint]` 2026 items (EcoG, EgoPoint-Ground, ReferClaw, Realtime-Venus, Muse, VisionClaw, BlinkAgent, edge-NPU
  study, EgoVeil, Blueprint-Bench, ToolFailBench, agentic-video survey, streaming survey, line-segment review, document-enhancement survey)
  are arXiv/tech-report only as of 2027-01-01 — do not cite as peer-reviewed without re-checking.
- **Industry claims** (Project Astra page, Gemini Live blog, LiveAV-Bench PDF) are vendor-published; treat as context/user expectation, not
  design evidence.
- **Items seen only via search snippets** (full text not fetched): SPARK, From Paper to Machine, HTR survey, some engineering-drawing text
  papers, second-tier survey references in §4 — summaries restricted to snippet content; titles/links checked.
- **Numbers not reproduced:** every percentage/latency here is as reported by the cited authors; Scarpa's own claims must come from our
  Slice 0 measurements.
