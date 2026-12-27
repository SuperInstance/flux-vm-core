# Changelog

## 0.1.0 — 2026-12-26

First release. Reinvention #4 from synergy-brainstorming: the nine
FLUX ISA/VM crates (flux-isa, flux-isa-{mini,std,edge,thor}, flux-vm,
flux-vm-v3, flux-vm-tests, fluxvm, cocapn-glue-core) re-derived as one
stack VM whose mini/std/edge/thor targets are resource profiles
(capability tier + fuel/stack/cell/call/output budgets) of a single
step function. 50 opcodes, one numbering, NaN-never-passes semantics,
conserved fuel, deterministic outcome checksum, `#![no_std]`, zero
dependencies. Parity tests encode the originals' documented programs
and failure contract; see PROVING.md for cross-device numbers.
