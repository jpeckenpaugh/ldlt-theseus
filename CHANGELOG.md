# Changelog

## Unreleased

- Added the host-side `maze_replay` example, a checked-in case manifest, and
  the sealed-goal fixture `tests/fixtures/getty_sealed.maze`. The example
  checks determinism, replays autopilot moves through `apply`, and documents
  host-side outcome semantics. The `no_std` core is unchanged.
- Added a pinned Rust development container, `.devcontainer` entry, Makefile
  `example` and `container` targets, and CI jobs for the example, the
  container, and MSRV 1.70.0.

## 0.1.0 — 2026-12-11

- Extracted the `theseus-sm` core from `jpeckenpaugh/theseus` as a standalone
  `no_std`, allocation-free crate.
- Preserved the historical autopilot, action surface, maze model, observation
  tensor, and policy traits.
- Added the upstream integration suite with local maze fixtures, packaging, CI,
  and documentation.
