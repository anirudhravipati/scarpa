# Agent notes for this repository

Scarpa is a Blood-language architecture core. [README.md](README.md) says what is built; [BUILD.md](BUILD.md) gives the exact commands (check, lint, tests, build).

## North star

- **Read [docs/north-star.md](docs/north-star.md) before any decision the task does not force** — what an output claims, defaults that could overstate knowledge, what an interface offers, user-visible vocabulary, capability boundaries, ties between comparable options.
- **The task, the acceptance criteria, the tests and the typed contracts come first.** The north star never adds scope, changes a schema, relaxes a criterion, or delays the work; if it and the task disagree, the task wins and the disagreement is reported.
- In a pull request body, state whether it was consulted and for what: `North-star: consulted — <decision>` or `North-star: not consulted — every choice was forced by the task`.
