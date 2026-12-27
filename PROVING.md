# Proving ground — flux-vm-core 0.1.0 (2026-12-26)

The claim: one step function, four budgets — so the same program must
produce bit-identical results on every profile and every architecture,
and throughput is a property of the interpreter loop, not the target.

## Parity (tests/parity.rs, 10 tests + 1 doctest)

Originals are not dependencies; their *documented* programs and
failure contract are the vectors:

| Vector | Source | Result |
|---|---|---|
| 40 + 2 = 42, validated in [0,100] | flux-isa (Python) quick start; flux-vm-v3 PUSH 42 / RANGE_CHECK | identical checksum `0x52fb2277b9d90c2a` on mini/std/edge/thor |
| Mini-shaped program (snap/clamp/validate/tolerance, no jumps) | flux-isa-mini opcode set | bit-identical checksum + step count on all 4 profiles |
| NaN contract (assert fails, NOT/cmp propagate, validate counts, clamp ∞, div/mod 0 errors, clamp min>max) | flux-isa-edge "What Fails" | all asserted |
| Loop + subroutine sum 1..=10 = 55 | flux-isa-std jump/call/ret | std/edge/thor agree; mini refuses with `Capability` |
| Infinite loop | std `max_instructions` | `FuelExhausted` at budget on std/edge/thor |
| Edge effects recorded; thor batch sum 1..=8 = 36 = scalar | flux-isa-edge IO; flux-isa-thor batch | asserted; lower profiles refuse |
| Mini budgets (32 stack, 16 cells) | flux-isa-mini memory layout | `StackOverflow` / `BadCell` at the boundary |
| Halt-less program never passes | flux-vm-v3 0.2.0 rule | `MissingHalt` |
| Bytecode round-trip, one wire format | cocapn-glue-core's reason to exist | decoded program checksums = original |

Feature builds verified: default (all tiers), `--no-default-features
--features mini`, and `--no-default-features` all compile; the core is
`#![no_std]` with zero dependencies in each.

## Throughput + determinism (examples/bench.rs)

Loop program summing 1..=10,000 (120,006 steps/run), 2,000 runs,
release build, `CARGO_BUILD_JOBS=2`:

| Device | Arch | instr/sec | checksum |
|---|---|---|---|
| ProArt (eileen) | x86_64 | 556,819,134 | `0x97783aa5a82d3731` |
| Jetson AGX Thor | aarch64 | 316,686,063 | `0x97783aa5a82d3731` |
| Muse VM (build host) | x86_64 | 306,035,837 | `0x97783aa5a82d3731` |

All 10 parity tests + doctest pass on ProArt and Thor; every example
(mini/std/edge/thor) prints identical checksums on both
(mini `0x15059465a3fa77e8`, std `0x86f0e5a8b523dc54`,
edge `0x3ee8718c30fe27d6`, thor `0xafeb7792daa6ea8`).

Determinism rests on using only IEEE-exact ops (`+ - * / %`,
comparisons) in the step function — no transcendentals, no libm,
snap/quantize implemented in core arithmetic.

## Deficits / not proven

- No bare-metal target build (thumbv6m) was run; `no_std` + zero deps +
  fixed arrays is the evidence, not a Cortex-M link.
- Thor profile batch ops are CPU semantics; no GPU backend exists
  (the original's was simulated timing — not reproduced).
- Edge networking/async/HTTP and PLATO sync are host concerns by
  design, not implemented here.
- Originals were read, not executed, for parity vectors; semantics
  are their documented contract, not differential fuzzing.
