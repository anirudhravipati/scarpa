# Addendum 4 (principal, same day) — visual sensor toolbox and agent feedback/self-diagnosis

The principal asks for two connected things:

## 1. Visual processing sensors for the agent

The agent needs a **sensor toolbox** for visual processing — not only the current
`scarpa-sense image` stroke trace. Simple starting example: **zoom/crop into a section of the
image**. Beyond that, likely useful:
- **OCR** (printed and handwritten text/numbers/notes; with confidence/boxes; honest about
  handwriting limits; numbers read by OCR are never measurements).
- **Line detection / vectorisation / sketch understanding** beyond or alongside the existing
  `scarpa-sense image` (stroke tracing, line fitting, junctions, corrections/diffs, paper
  detection/rectification).
- **Image clearing/enhancement filters** so the LLM can understand the plan better: inversion,
  contrast/brightness/gamma, adaptive binarisation/threshold, grayscale/channel selection
  (e.g. blue ink), denoise/sharpen, shadow/glare/illumination flattening, deskew/rotate,
  perspective rectification (paper flat view), crop/upscale, overlays (show what the sensor
  detected), etc. The principal is not sure which are needed — design the right set.
- **Quality/diagnostic sensors**: sharpness/motion blur, exposure/glare, paper-quad confidence,
  occlusion (hand/pencil), resolution/effective dpi, calibration state, drift; suggested fix.
- All must stay deterministic local Rust (no LLM/VLM in the measurement path; licences
  AGPL-compatible; offline; bounded; provenance for every derived image/result; numbers still
  from kernel/sensed geometry with calibration/residual; OCR text/description labelled
  observation/`ESTIMATES`, not `FACTS` measurements; derived images are views for the model,
  not replacements for measurement).

## 2. Feedback from the agent + self-diagnosis when things go wrong

- There must be a way to **collect feedback from the agent about tools/sensors it wished it
  had** for a task (e.g. "I needed OCR for the handwritten note", "I couldn't separate the
  pencil line from the shadow", "a high-contrast crop would help"), stored locally/audited and
  surfaced (Error Inbox / sensor requests / diagnostics) — no telemetry/cloud by default.
- When the user gives feedback that the result is **"not up to the mark / not similar to what
  is being drawn"**, the agent should be able to **deduce why it couldn't do it — at least
  sensorially**: inspect the frames/quality metrics/enhanced variants/sensed primitives and
  distinguish image quality, sensor/tool coverage, calibration/scale, ambiguity, and model
  limitation; record a diagnosis (labelled estimate, not fact), suggest/retry with a better
  sensor path (crop/filter/rectify/re-capture/ask), or say honestly when the current sensors
  or the model cannot tell.
- Model capability differs (e.g. one model may be better than another); the design should not
  assume a single model and should record which capabilities were missing.
- Think about **how sensor tools are exposed to the agent**, how the agent can request/crop/
  filter/zoom a frame, how results/images are returned and attached, how retries are bounded,
  and how we learn from wishlist/diagnosis data locally.
