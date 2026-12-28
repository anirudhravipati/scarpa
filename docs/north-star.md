# Scarpa north star — the direction, and when to consult it

**Status:** a direction, not a requirement. It settles choices the task does not settle; it never creates scope.

## The idea

A building is one thing in the world, described twice: on paper, in the architect's drawings and conventions, at a chosen precision; and in the model, which holds what was declared and computes it exactly. Both belong to the architect. Scarpa's job is to be the **two-way translator between the two** — today it holds the measured-drawing link of that loop.

- Paper comes in — a sketch, a dimension string, a note, a published sheet. The model answers with what it can derive, what it must refuse, and numbers the architect can draw back onto the paper.
- The model comes out — a drawing the architect can mark up again.
- **The agent is the translator; the architect is the controller.** The machine proposes; the architect confirms.
- The **honesty register is the coupling**: every statement says whether it is a cited fact (read from a named source), a value derived, an estimate, or `not claimed`; and every output names which kind of model it describes (nominal, documented reconstruction, as-built). A guess never becomes a fact.
- **Nothing appears unless it is declared.** No inferred room, no guessed thickness, no implied fact, no ornament the model did not declare.
- Critique is many-dimensional — structure, heat, air, light, sound, fire, cost, carbon, buildability, regulation, people, heritage, time, consistency, risk. Some of these the machine can compute and check; some it can only describe or flag. **Beauty, proportion and meaning are never scored by the machine**: they are the architect's to judge.
- Over time the translator grows a shared vocabulary of building elements and setting-out (wall, opening, column, level, grid, court, archivolt …) and, from it, a custom interface for the drawing in hand.

## What this document is not

- **Not a specification.** The task brief, the acceptance criteria, the tests and the typed contracts are the specification. Where they say a thing, they win.
- **Not a permission slip.** It cannot add a feature, widen a schema, change a refusal to a success, or relax a criterion.
- Not a style guide for prose in the repository.

## When to consult it

Consult this document **only when the task does not decide the choice**, and the choice is about:

1. **What an output claims** — the wording of a caption, a titleblock line, an error message, a register line (`FACTS / DERIVED / ESTIMATES / not claimed`), the register kind (nominal, documented reconstruction, as-built), or what to print when a value is missing.
2. **A default that could overstate knowledge** — infer or refuse; declare or assume; print a number or `not claimed`; what a printed precision or rounding claims; whether a printed number is a claim or `Unchecked`.
3. **What an interface offers and how it reads** — a new command, option, panel, label or caption; whether the interface proposes or decides; whether a capability is exposed as a general tool or as a bounded honest limit with a typed refusal.
4. **Words for user-visible concepts** — prefer the vocabulary of the architect's drawing (wall, layer, level, grid, opening, archivolt) over the vocabulary of the code. For example, an elevation is named by the side it looks at, and compass words need a declared north.
5. **A capability boundary** — implement a general thing, or a bounded thing that refuses outside its domain; an `Unsupported` message names the refused thing in the architect's words and what would be needed instead.
6. **Whether something earns its place** — declared, derived, or nothing at all.
7. **A tie between two valid options** whose only difference is what an output claims or what an interface offers.

If the task settles the choice — a test, the brief's acceptance criteria, a typed contract, the existing design — **do not consult it; do the task.**

## When not to consult it

- Do not use it to add scope, a feature, a field or a file the task does not ask for.
- Do not change a schema, an acceptance number, a digest or a typed refusal because the north star seems to prefer it. Raise that as a question instead.
- Do not delay the immediate work for it. The task is finished first.
- If the north star and the task disagree, **the task wins** and the disagreement is reported.

## How a worker records that it was consulted

- One line in the pull request body:
  - `North-star: consulted — <the decision> (<which bullet of “When to consult it”>).` or
  - `North-star: not consulted — every choice was forced by the task.`
- In code: nothing is required. Where a non-obvious choice was made for a north-star reason, a short `north-star: <reason>` comment is welcome.
- Reviewers may ask “what would the north star say?” about a borderline choice; they may not block on preference alone. The design bar and the drawing conventions are still blocking under the Design Consultant and the drawing-convention review.

## Source briefs (provenance, not requirements)

Four briefs by the Scarpa Explainer thread (2026-12-28, thread `148a1453`), in the principal's Briefs pane — reviewed against `d34409c8` rev 4, `d7af3eda` rev 2, `cc86cddd` rev 3 and `d5969d65` rev 9:

- `d34409c8` — Scarpa architecture: how it is built now, and what is planned
- `d7af3eda` — how a real building gets built: the full pipeline, apps, paper and contracts
- `cc86cddd` — from pencil to building: media, cybernetics and the limits that make style
- `d5969d65` — Ornament in Scarpa: paper, feedback, variation and Wright

The briefs are **proposals for discussion, not commitments** — the rungs, agent roles, protocol and worked ideas in them are vocabulary, not commissioned scope. They are background reading; this file is the binding text, and where a brief and this file disagree, this file stands.
