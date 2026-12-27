# flux-vm-core

**One FLUX machine. mini / std / edge / thor are resource profiles of it, not separate VMs.**

## Why it exists

The FLUX family grew one crate per target — `flux-isa-mini` (21 opcodes,
`no_std`, Cortex-M), `flux-isa-std` (embedded Linux, jump/call/ret),
`flux-isa-edge` (34 opcodes, async + networking), `flux-isa-thor`
(batch/GPU-flavoured), `flux-vm-v3` (58 opcodes, hash-chained checks), a
Python register machine (`flux-isa`, 153 assigned slots) — plus
`cocapn-glue-core`, whose job was "unifying all FLUX ISA packages". The
glue crate's existence is the tell. The pieces even disagree on opcode
numbers: `ADD` is `0x01` in mini, `0x10` in edge/std/thor, `0x09` in v3.

Each piece asks *how does it run on my target?* The unasked question,
in the negative space between them: **what is the constraint semantics,
such that targets are just resource profiles of one machine?**

```text
state' = step(state, opcode)        under a per-profile budget
fuel_used + fuel_remaining = budget (conserved, auditable)
```

This is reinvention #4 from
[synergy-brainstorming/COMBINATIONS.md](https://github.com/SuperInstance/synergy-brainstorming/blob/main/COMBINATIONS.md):
not a facade over the nine crates, but the one core they were circling.
The originals stay published and untouched; they become parity tests
and history. (Note: `flux-algebra` is music PLR algebra, not this VM.)

## Theory

The machine state is a stack of `f64` (capacity `STACK_CAP = 256`),
memory cells (`CELL_CAP = 256`), a call stack (`CALL_CAP = 64`), and
recorded outputs (`OUTPUT_CAP = 64`); a `Profile` caps each of these
below the compiled maxima and adds a fuel budget (MINI 4,096; STD
1,000,000; EDGE 10,000,000; THOR 100,000,000). Every executed
instruction charges fuel, so `fuel_used + fuel_remaining == profile.fuel`
at every observable point, and a program that does not halt ends in a
budget-exhaustion `Error`, not a hang. Determinism: the step function
reads no clock, no randomness, and no host state, so the same program
and inputs under two profiles that both admit it produce bit-identical
stacks, violations, and checksums — the cross-profile invariant pinned
in `tests/textbook_invariants.rs`. NaN is never silently truthy:
`ASSERT` fails on NaN/0, comparisons propagate NaN, `VALIDATE`/
`TOLERANCE` count violations, branching on NaN is an `Error`. A run
succeeds only by reaching `HALT`; falling off the end is an error.

## The design

- **One opcode table, one step function.** 50 opcodes, grouped numbering
  (the std/thor majority dialect). Stack of `f64`, constraint-first —
  the semantics every original shares.
- **Profiles are data.** `Profile::MINI / STD / EDGE / THOR` = a
  capability tier + budgets (stack depth, memory cells, fuel, call
  depth, outputs). Tiers gate what actually differs per target —
  control flow, IO, host effects, batch width — not arithmetic.
  A program admitted by two profiles produces **bit-identical**
  results on both (asserted by checksum in the parity tests).
- **Fuel is conserved.** Every instruction (batch ops per element)
  charges the budget; `fuel_used + fuel_remaining == profile.fuel`
  always. This replaces mini's structural bound and std's
  `max_instructions` counter with one auditable ledger.
- **NaN never passes** (flux-isa-edge's contract): `ASSERT` fails on
  NaN/0, comparisons and logic propagate NaN, `VALIDATE`/`TOLERANCE`
  push 0 and count a violation, branching on NaN errors. Division by
  zero, bad jumps/cells, stack over/underflow are errors — no silent
  skips anywhere. A run passes only by reaching `HALT`.
- **`#![no_std]`, zero dependencies, allocation-free** in every
  configuration. The `std` *profile* is a budget, not the std library.
  Cargo features `mini`/`std`/`edge`/`thor` compile in opcode tiers;
  a mini-only build refuses control-flow opcodes at the gate.

## Use

```toml
[dependencies]
flux-vm-core = "0.1.5"
```

```rust
use flux_vm_core::{run, Instr, Op, Profile};

// 40 + 2, checked against [0, 100] — identical on all four profiles.
let program = [
    Instr::push(40.0), Instr::push(2.0), Instr::op(Op::Add),
    Instr::push(0.0), Instr::push(100.0), Instr::op(Op::Validate),
    Instr::op(Op::Assert), Instr::op(Op::Halt),
];
let out = run(&program, &[], Profile::MINI).unwrap();
assert_eq!(out.violations, 0);
```

Examples per profile: `cargo run --example mini|std|edge|thor`, and
`cargo run --release --example bench` for the proving-ground numbers
(see [PROVING.md](PROVING.md)).

## API guide

`run(program: &[Instr], inputs: &[f64], profile: Profile) ->
Result<Outcome, Error>` is the entry point; `Outcome` exposes
`violations`, `effects`, `steps`, `fuel_used`, the final stack and
outputs, and a deterministic `checksum`. `Instr::push(x)` /
`Instr::op(Op)` build programs; `encode_program` / `decode_program`
convert to and from the wire form into caller buffers, returning
`Error` on truncation or unknown opcodes rather than panicking.
`Profile::MINI / STD / EDGE / THOR` are the budgets; opcode tiers are
compile-time features (`mini`/`std`/`edge`/`thor`). All failures are
the named `Error` enum; the library is `#![no_std]`, allocation-free,
and contains no `unwrap` in library paths.

## Honest limitations

- Batch ops are CPU semantics; there is no GPU backend, and one must
  reproduce these results bit-for-bit to claim compatibility.
- Host effects (`EMIT`/`SYNC`) are recorded, never performed.
- Stack/cell/call/output capacities are compile-time constants;
  profiles can only lower them.
- `f64` stack: integer programs above 2^53 lose exactness, by design.

## What this deliberately is not

- No networking/async/HTTP (edge's axum server, PLATO sync): the VM
  *records* host effects (`EMIT`/`SYNC`); performing them is the
  host's job. Effects in the step function would break determinism.
- No GPU path (thor's was a CPU fallback with simulated timing): batch
  ops are CPU semantics; a GPU backend must reproduce them bit-for-bit.
- No register machine (the Python `flux-isa`): stack won — one
  canonical state, smaller proofs (flux-vm-v3's argument). The
  register machine's 40+2=42 is a parity test here.
- No hash-chain certificates (v3): `Outcome::checksum` is the
  deterministic fingerprint; signing it is a host concern.

## References

- Design record: [synergy-brainstorming
  COMBINATIONS.md #4](https://github.com/SuperInstance/synergy-brainstorming/blob/main/COMBINATIONS.md);
  parity against the nine original FLUX crates is pinned in `tests/parity.rs`.
- Kozen, D. (1997). *Automata and Computability.* Springer. (Stack machines
  and step semantics.)
- The fuel ledger follows the resource-accounting pattern of metering:
  every step charges a conserved budget, so non-termination is an auditable
  budget exhaustion, not a hang.

## Not this? Look next

- Need music PLR algebra? That is `flux-algebra`, a different crate with a colliding prefix — this is the FLUX constraint VM (stack of f64, 50 opcodes, profiles MINI/STD/EDGE/THOR as data).
- Need networking/async/host effects performed? The VM *records* host effects (`EMIT`/`SYNC`); performing them is the host's job, by determinism design. No GPU path, no register machine, no hash-chain certificates — `Outcome::checksum` is a fingerprint, signing is a host concern.
- Need general-purpose scripting? Constraint-first stack semantics with fuel budgets is the contract: `run(program: &[Instr], inputs: &[f64], profile: Profile) -> Result<Outcome, Error>`; budget exhaustion is an auditable `Error`, not a hang.

## Goes with

Recipe: program as `&[Instr]` → `encode_program`/`decode_program` for wire form → `run` under a `Profile` → audit fuel with [conservation-core](https://github.com/SuperInstance/conservation-core) (fuel_used + fuel_remaining = budget) → store outcomes as tiles via [plato-tile-core](https://github.com/SuperInstance/plato-tile-core) pipeline stages. Opcode numbering is the std/thor majority dialect; mini/v3 numbers differ (ADD 0x01/0x09 vs 0x10) — translate at the boundary, never assume.

## Help improve / expand

- New opcode: state stack effect, fuel cost, and profile availability; done when parity tests against the original FLUX crates still pass and encode/decode round-trips.
- GPU backend must reproduce CPU semantics bit-for-bit — checksum equality is the acceptance test.
- A program whose fuel accounting does not conserve falsifies the ledger claim — submit program + profile.

## License

MIT

## Related

- [conservation-core](https://github.com/SuperInstance/conservation-core) — sibling core from the same reinvention programme: budgets and drift
- [plato-tile-core](https://github.com/SuperInstance/plato-tile-core) — sibling core: pipeline stages as a conserved lifecycle
