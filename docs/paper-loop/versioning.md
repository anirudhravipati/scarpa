# Versioning, changelog and releases

Status: normative contract (2027-01-01). Companion to
`docs/paper-loop/install-update.md` (updater manifest and packaging).

## One product version

- **Single source of truth:** the repository-root `VERSION` file, SemVer 2.0.0:
  `MAJOR.MINOR.PATCH` with an optional pre-release suffix
  `-(alpha|beta|rc).N` (N ≥ 1, no leading zeros). Build metadata (`+...`) is never used
  in `VERSION` or manifests.
- **What it covers:** the whole shipped product — `scarpa-ui`, `scarpa-loop` (Blood core),
  `scarpa-speech`, `scarpa-bridge`, `scarpa-relay`, `scarpa-agent`, `scarpa-update`.
  Every shipped binary accepts `--version` / `-V` and prints
  `<bin-name> <version> (<target-triple>)` where `<version>` comes from `VERSION`
  (build scripts read the root file; fallback `0.1.0` only when the file is absent in a
  standalone checkout). `scarpa-loop --version` matches.
- Rust crate package versions stay `0.1.0` as build metadata only; they are not the
  product version. `tools/xtask` and CI verify the binary `--version` output equals
  `VERSION`.
- **Tags:** annotated git tag `v<version>` (e.g. `v0.1.0`, `v0.2.0-beta.1`). The release
  workflow refuses to publish when the tag does not equal `v$(cat VERSION)`, when
  `CHANGELOG.md` has no section for that version, or when the gate is red.

## 0.x rules (current)

Scarpa is pre-1.0. While `MAJOR == 0`:
- **MINOR** (`0.1.0 → 0.2.0`) — new capabilities and any breaking change; breaking changes
  must be named under **Changed**/**Removed** in the changelog.
- **PATCH** (`0.1.0 → 0.1.1`) — backwards-compatible fixes and small safe improvements.
- **Pre-release** (`0.2.0-beta.1`) — release candidates; published as GitHub prereleases;
  only the beta update channel accepts them. Stable channel refuses pre-release versions.
- At `1.0.0` and later: strict SemVer (breaking → MAJOR).

SemVer precedence is used by `scarpa-update` (`1.0.0-alpha.1 < 1.0.0-beta.1 < 1.0.0-rc.1 <
1.0.0`). The updater refuses downgrades (unless an explicit override is requested by the
user) and refuses a manifest whose `channel` does not match the requested channel.

## Format versions are independent

Product version is not a file-format version. Internal formats keep their own schema
strings and are bumped only for breaking changes:

| Format | Current | Notes |
|---|---|---|
| `.scarpa` plan (SCMB) | `schema 10` | Blood core migrates older plan schemas 8/9 → 10 on open; newer schema than the build supports is refused typed. Downgrading the app below the plan schema is not allowed. |
| `scarpa.sensed/1` | 1 | sensor interchange |
| `scarpa.agent/1` | 1 | agent specs/proposals/audit |
| `scarpa.settings/1` | 1 | additive optional fields keep the schema string |
| `scarpa.phone/1`, `scarpa.phone.audio/1` | 1 | relay ↔ phone/bridge wire |
| `scarpa.update/1`, `scarpa.gallery/1` | 1 | update manifest, bundled examples |

Breaking a format bumps its own version string and requires an explicit migration/refusal
path plus a changelog entry; additive fields with tolerant readers do not bump.

## Changelog

- Root `CHANGELOG.md` follows [Keep a Changelog](https://keepachangelog.com/) headings:
  `Added`, `Changed`, `Fixed`, `Removed`, `Security`.
- **Every user-visible change** lands as a bullet under `## [Unreleased]` in the same
  change (or attached docs commit). Tests/internal-only changes don't need entries.
- At release: rename `## [Unreleased]` to `## [X.Y.Z] - YYYY-MM-DD`, add a fresh empty
  `## [Unreleased]` above it. The GitHub Release notes are the section text for that
  version (the release workflow extracts it; no hand-written second copy).
- Entries state what actually changed and what remains deferred — no inflated claims.

## Release flow (tag-driven)

1. Gate green on `main`, reviews passed, `oracle-guard` CLEAN.
2. `cargo xtask version bump minor|patch|major|pre` (or edit `VERSION`) sets the release
   version; edit `CHANGELOG.md` (move Unreleased → version section with date).
3. Commit as `Release vX.Y.Z`; create annotated tag `vX.Y.Z`; push commit and tag.
4. `.github/workflows/release.yml` runs `cargo xtask version check --tag "$GITHUB_REF_NAME"`
   (VERSION == tag, changelog section exists, SemVer valid), the full gate, builds and
   packages all three targets, writes `SHA256SUMS.txt` + signed `scarpa-update.json`, and
   publishes the GitHub Release (prerelease for `-alpha/-beta/-rc` tags, with the manifest
   `channel` set to `beta` for prereleases and `stable` otherwise).
5. Immediately after a stable release, bump `VERSION` on `main` to the next planned
   `MINOR` (0.x) so builds from `main` do not claim the released number until it is tagged.
   `cargo xtask version bump` prints the reminder; no auto-bump is pushed by CI.
6. Hotfix: branch from the release tag, bump PATCH in `VERSION`, changelog `## [Unreleased]`
   → patch section, tag `vX.Y.Z`, release from that branch; main keeps its next version.

## xtask version tooling

`cargo xtask version` subcommands (cross-platform, pure Rust):
- `cargo xtask version` / `version show` — print `VERSION` (and git commit if available).
- `cargo xtask version check [--tag TAG]` — validate SemVer shape; if `--tag` given, assert
  `TAG == v<version>`; assert `CHANGELOG.md` has a `## [<version>]` heading.
- `cargo xtask version bump <major|minor|patch|pre>` — rewrite `VERSION` atomically and
  print the old → new version plus the changelog reminder. `pre` increments the numeric
  pre-release suffix (creating `-beta.1` when moving from a stable version is chosen via
  `pre beta|alpha|rc`).
- `cargo xtask ci` includes the version smoke test (all shipped `--version` outputs equal
  `VERSION`).

## Deferred

- Signed git tags / commit signing; automated changelog generation from commits;
  long-term support branches; MSI/AppImage channel feeds beyond the manifest URL.
- Renaming historical 0.1.0 crate package versions (cosmetic only).
