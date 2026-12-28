# Scarpa north star — the direction, and when to consult it

**Status:** a direction, not a requirement. It settles choices the task does not settle; it never creates scope.

## The idea

A building exists twice: on paper (free, inexact, the architect's) and in the model (exact, closed, the machine's). Scarpa's job is to be the **two-way translator between the two**.

- Paper comes in — a sketch, a dimension string, a note, a published sheet. The model answers with what it can derive, what it must refuse, and numbers the architect can draw back onto the paper.
- The model comes out — a drawing the architect can mark up again.
- **The agent is the translator; the architect is the controller.** The machine proposes; the architect confirms.
- The **honesty register is the coupling**: every statement says whether it is a fact read, a value derived, an estimate, or `not claimed`. A guess never becomes a fact.
- **Nothing appears unless it is declared.** No inferred room, no guessed thickness, no implied fact, no ornament the model did not declare.
- Critique is many-dimensional — structure, heat, air, light, sound, fire, cost, carbon, buildability, regulation, people, heritage, time, consistency, risk — and **beauty is never routed to the machine**: it is the architect's.
- Over time the translator grows a shared vocabulary of plan elements (wall, opening, column, level, grid, court, archivolt …) and, from it, a custom interface for the drawing in hand.

## What this document is not

- **Not a specification.** The task brief, the acceptance criteria, the tests and the typed contracts are the specification. Where they say a thing, they win.
- **Not a permission slip.** It cannot add a feature, widen a schema, change a refusal to a success, or relax a criterion.
- Not a style guide for prose in the repository.

## When to consult it

Consult this document **only when the task does not decide the choice**, and the choice is about:

1. **What an output claims** — the wording of a caption, a titleblock line, an error message, a register line (`FACTS / DERIVED / ESTIMATES / not claimed`), or what to print when a value is missing.
2. **A default that could overstate knowledge** — infer or refuse; declare or assume; print a number or `not claimed`.
3. **What an interface offers and how it reads** — a new command, option, panel, label or caption; whether a capability is exposed as a general tool or as a bounded honest limit with a typed refusal.
4. **Words for user-visible concepts** — prefer the vocabulary of the architect's drawing (wall, layer, level, grid, opening, archivolt) over the vocabulary of the code.
5. **A capability boundary** — implement a general thing, or a bounded thing that refuses outside its domain; what an `Unsupported` message names.
6. **Whether something earns its place** — declared, derived, or nothing at all.
7. **A tie between two valid engineering options** of similar cost and risk.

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
- Reviewers may ask “what would the north star say?” about a borderline choice; they may not block on taste.

## Source briefs (provenance, not requirements)

Four briefs by the Scarpa Explainer thread (2026-12-28), in the principal's Briefs pane:

- `d34409c8` — Scarpa architecture: how it is built now, and what is planned
- `d7af3eda` — how a real building gets built: the full pipeline, apps, paper and contracts
- `cc86cddd` — from pencil to building: media, cybernetics and the limits that make style
- `d5969d65` — Ornament in Scarpa: paper, feedback, variation and Wright

They are background reading. This file is the binding text; where a brief and this file disagree, this file stands.
