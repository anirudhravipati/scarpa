# Third-party components and notices

Scarpa itself is licensed under **AGPL-3.0-or-later** (see [LICENSE](LICENSE)). Third-party
components retain their own licences; the list below is a summary, not a substitute for the
licence texts shipped with each component or resolved by Cargo in each crate's `Cargo.lock`.

| Component | Licence | Notes / location |
|---|---|---|
| IBM Plex Sans / IBM Plex Mono fonts | SIL Open Font License 1.1 | Bundled under `loop/ui/assets/fonts/`; licence text in `loop/ui/assets/fonts/IBM-Plex-LICENSE.txt`. |
| gpui / gpui_platform (Zed) | Apache-2.0 | Desktop shell UI framework (Rust dependency, pinned in `loop/ui/Cargo.lock`). |
| Rust crates | MIT / Apache-2.0 / BSD-style (per crate) | Resolved with pinned versions and checksums in the `Cargo.lock` beside each crate under `loop/` and `tools/xtask/`; `cargo metadata` / `cargo deny` lists exact licences. |
| transcribe.cpp | MIT | Optional ASR engine CLI; not bundled — downloaded/configured separately by the user. |
| whisper.cpp / whisper-rs (optional feature) | MIT | Optional fallback ASR engine (`--features whisper`); not enabled in default builds. |
| Speech models (GGUF) | Per-model licences/attribution | Never bundled or silently downloaded; the catalog records attribution and NOTICE links; downloaded files carry their own terms. |
| HABS measured drawings under `examples/paper/` | Public domain (US NPS HABS) | See the corpus manifest/README and NOTICE accompanying the sheets. |
| Architect studies under `examples/architects/` | Original authored geometry by this project | Nominal studies; not surveys or the named architects' drawings (see `examples/architects/README.md`). |

Blood compiler/toolchain (used at build time only, not distributed with Scarpa) and the pinned
Git test dependency `hemostat` (test-only, not linked into shipped binaries) are governed by
their own licences in their repositories.
