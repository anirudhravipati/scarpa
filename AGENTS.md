# Agent notes for this repository

Scarpa is a Blood-language architecture core. [README.md](README.md) says what is built; [BUILD.md](BUILD.md) gives the exact commands (check, lint, tests, build).

## North star

- **Read [docs/north-star.md](docs/north-star.md) before any decision the task does not force** — what an output claims, defaults that could overstate knowledge, what an interface offers, user-visible vocabulary, capability boundaries, ties between comparable options.
- **The task, the acceptance criteria, the tests and the typed contracts come first.** The north star never adds scope, changes a schema, relaxes a criterion, or delays the work; if it and the task disagree, the task wins and the disagreement is reported.
- In a pull request body, state whether it was consulted and for what: `North-star: consulted — <decision>` or `North-star: not consulted — every choice was forced by the task`.

## Frozen oracle

The test oracle is frozen against the agent that writes the code: a change that touches product code may not change, delete, loosen or re-pin a check, golden, budget, tolerance or expectation in the same diff, and workers may add checks and scenarios. Any change to an existing oracle is its own reviewed change by someone other than the author, and loosening a threshold to get past a failure is forbidden.

Run `python scripts/oracle-guard.py --base origin/main --head HEAD` before pushing (exit 0 CLEAN, 1 FLAGGED, 2 error). A change to an existing oracle needs a declaration: a commit message line starting `Oracle-change:` naming the check id or requirement and the reason, or a `## Oracle change` section in the PR body; it may not share a diff with product code. Rules, the oracle file list and what the guard cannot see: [docs/testing/oracle-guard.md](docs/testing/oracle-guard.md).
