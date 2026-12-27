//! # flux-vm-core — one FLUX machine, four resource profiles
//!
//! The FLUX family grew as separate crates per target — `flux-isa-mini`
//! (21 opcodes, `no_std`, Cortex-M), `flux-isa-std` (embedded Linux,
//! jump/call/ret), `flux-isa-edge` (34 opcodes, async + networking),
//! `flux-isa-thor` (batch/GPU-flavoured), `flux-vm-v3` (58 opcodes,
//! hash-chained checks), a Python register machine (`flux-isa`,
//! 153 assigned slots) — plus `cocapn-glue-core`, whose job was
//! "unifying all FLUX ISA packages". The glue crate's existence is the
//! tell: the pieces were never different machines. They were one
//! constraint-checking stack machine re-derived per target, down to
//! disagreeing on opcode numbers (`ADD` is `0x01` in mini, `0x10` in
//! edge/std/thor, `0x09` in v3).
//!
//! Each piece asks: *how does it run on my target?* The unasked
//! question, visible in the negative space between them: **what is the
//! constraint semantics, such that targets are just resource profiles
//! of one machine?**
//!
//! The equation this crate is built around:
//!
//! ```text
//! state' = step(state, opcode)        under a per-profile budget
//! fuel_used + fuel_remaining = budget (conserved, auditable)
//! ```
//!
//! So there is exactly one opcode table and one step function.
//! `mini` / `std` / `edge` / `thor` are [`Profile`] values — a
//! capability tier plus budgets (stack depth, memory cells, fuel,
//! call depth, outputs). Arithmetic and constraint ops cost no
//! resource beyond fuel, so they exist in every profile; what a
//! profile gates is what actually differs per target: control flow,
//! IO, host effects, and batch width. The same program therefore
//! produces bit-identical results on every profile that admits it,
//! which the parity tests assert via [`Outcome::checksum`].
//!
//! ## Semantics inherited from the originals
//!
//! - Stack of `f64`, constraint-first (mini/edge/std/thor all agree).
//! - NaN is a broken sensor, never a pass: `ASSERT` fails on NaN and
//!   on 0; comparisons and logic propagate NaN (so `NOT` cannot turn
//!   NaN into "true"); `VALIDATE`/`TOLERANCE` push 0 and count a
//!   violation instead of stopping; branching on NaN is an error.
//!   (flux-isa-edge's documented "What Fails" contract.)
//! - Division/modulo by zero, bad jump/cell, stack under/overflow,
//!   `CLAMP` with min > max: errors, never silent skips.
//! - Bounded execution: fuel replaces both mini's structural bound
//!   (no jumps ⇒ steps ≤ program length) and std's `max_instructions`
//!   counter (default 1,000,000, kept as the std profile's budget).
//! - A run passes only if it reaches `HALT`; falling off the end is
//!   [`Error::MissingHalt`] (flux-vm-v3's rule).
//!
//! The core is `#![no_std]`, allocation-free, and dependency-free in
//! every feature configuration. The `std` *profile* is a budget, not
//! the standard library.
//!
//! ## Example
//!
//! ```
//! use flux_vm_core::{run, Instr, Op, Profile};
//!
//! // 40 + 2, checked against [0, 100] — runs identically on all profiles.
//! let program = [
//!     Instr::push(40.0), Instr::push(2.0), Instr::op(Op::Add),
//!     Instr::push(0.0), Instr::push(100.0), Instr::op(Op::Validate),
//!     Instr::op(Op::Assert), Instr::op(Op::Halt),
//! ];
//! for profile in [Profile::MINI, Profile::STD, Profile::EDGE, Profile::THOR] {
//!     let out = run(&program, &[], profile).unwrap();
//!     assert_eq!(out.violations, 0);
//! }
//! ```

#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]
/// Compile-time capacity caps. A [`Profile`] may budget less, never more.
pub const STACK_CAP: usize = 256;
/// See [`STACK_CAP`].
pub const CELL_CAP: usize = 256;
/// See [`STACK_CAP`].
pub const CALL_CAP: usize = 64;
/// See [`STACK_CAP`].
pub const OUTPUT_CAP: usize = 64;

/// Capability tier. Ordered: a profile admits every opcode whose
/// [`Op::min_tier`] is `<=` its tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// No control flow, no IO, no host effects. Steps are structurally
    /// bounded by program length, as in flux-isa-mini.
    Mini,
    /// Control flow (jump/call/ret) and input/output.
    Std,
    /// Host effects (`EMIT`, `SYNC`) for networked edge nodes. The VM
    /// records effects; performing them is the host's job.
    Edge,
    /// Batch/reduce ops over many stack values at once.
    Thor,
}

/// The one opcode table. Numbering follows the std/thor grouping
/// (the majority dialect); mini's and v3's numberings are history.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Nop = 0x00,
    // Stack
    Push = 0x01,
    Pop = 0x02,
    Dup = 0x03,
    Swap = 0x04,
    Over = 0x05,
    Rot = 0x06,
    Depth = 0x07,
    Load = 0x08,
    Store = 0x09,
    // Arithmetic
    Add = 0x10,
    Sub = 0x11,
    Mul = 0x12,
    Div = 0x13,
    Mod = 0x14,
    Neg = 0x15,
    Abs = 0x16,
    Min = 0x17,
    Max = 0x18,
    // Logic (NaN-propagating)
    And = 0x20,
    Or = 0x21,
    Not = 0x22,
    Xor = 0x23,
    // Comparison (NaN-propagating)
    Eq = 0x30,
    Ne = 0x31,
    Lt = 0x32,
    Le = 0x33,
    Gt = 0x34,
    Ge = 0x35,
    // Control
    Jmp = 0x40,
    Jz = 0x41,
    Jnz = 0x42,
    Call = 0x43,
    Ret = 0x44,
    Halt = 0x45,
    // Constraint
    Assert = 0x50,
    Validate = 0x51,
    Check = 0x52,
    Tolerance = 0x53,
    Clamp = 0x54,
    Snap = 0x55,
    Quantize = 0x56,
    // IO / host effects
    Input = 0x60,
    Output = 0x61,
    Emit = 0x62,
    Sync = 0x63,
    // Batch (thor)
    BatchAssert = 0x80,
    ReduceSum = 0x81,
    ReduceMin = 0x82,
    ReduceMax = 0x83,
}

impl Op {
    /// Decode one opcode byte.
    pub const fn from_u8(byte: u8) -> Option<Self> {
        Some(match byte {
            0x00 => Self::Nop,
            0x01 => Self::Push,
            0x02 => Self::Pop,
            0x03 => Self::Dup,
            0x04 => Self::Swap,
            0x05 => Self::Over,
            0x06 => Self::Rot,
            0x07 => Self::Depth,
            0x08 => Self::Load,
            0x09 => Self::Store,
            0x10 => Self::Add,
            0x11 => Self::Sub,
            0x12 => Self::Mul,
            0x13 => Self::Div,
            0x14 => Self::Mod,
            0x15 => Self::Neg,
            0x16 => Self::Abs,
            0x17 => Self::Min,
            0x18 => Self::Max,
            0x20 => Self::And,
            0x21 => Self::Or,
            0x22 => Self::Not,
            0x23 => Self::Xor,
            0x30 => Self::Eq,
            0x31 => Self::Ne,
            0x32 => Self::Lt,
            0x33 => Self::Le,
            0x34 => Self::Gt,
            0x35 => Self::Ge,
            0x40 => Self::Jmp,
            0x41 => Self::Jz,
            0x42 => Self::Jnz,
            0x43 => Self::Call,
            0x44 => Self::Ret,
            0x45 => Self::Halt,
            0x50 => Self::Assert,
            0x51 => Self::Validate,
            0x52 => Self::Check,
            0x53 => Self::Tolerance,
            0x54 => Self::Clamp,
            0x55 => Self::Snap,
            0x56 => Self::Quantize,
            0x60 => Self::Input,
            0x61 => Self::Output,
            0x62 => Self::Emit,
            0x63 => Self::Sync,
            0x80 => Self::BatchAssert,
            0x81 => Self::ReduceSum,
            0x82 => Self::ReduceMin,
            0x83 => Self::ReduceMax,
            _ => return None,
        })
    }

    /// The lowest profile tier that admits this opcode. Tiers gate
    /// resources and effects, not arithmetic.
    pub const fn min_tier(self) -> Tier {
        match self {
            Op::Over
            | Op::Rot
            | Op::Depth
            | Op::Min
            | Op::Max
            | Op::Jmp
            | Op::Jz
            | Op::Jnz
            | Op::Call
            | Op::Ret
            | Op::Input
            | Op::Output => Tier::Std,
            Op::Emit | Op::Sync => Tier::Edge,
            Op::BatchAssert | Op::ReduceSum | Op::ReduceMin | Op::ReduceMax => Tier::Thor,
            _ => Tier::Mini,
        }
    }

    /// Fuel cost of one execution. Batch ops cost per element touched,
    /// so a wide op cannot launder work past the budget.
    const fn base_cost(self) -> u64 {
        1
    }
}

/// Highest tier compiled in by cargo features. A mini-only build
/// refuses higher-tier opcodes even if handed a larger profile.
pub const COMPILED_TIER: Tier = if cfg!(feature = "thor") {
    Tier::Thor
} else if cfg!(feature = "edge") {
    Tier::Edge
} else if cfg!(feature = "std") {
    Tier::Std
} else {
    Tier::Mini
};

/// One instruction: opcode, an `f64` immediate (PUSH value, SNAP /
/// QUANTIZE step), and an address operand (LOAD/STORE cell, jump /
/// call target). Fixed-size, like mini's instruction buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Instr {
    pub op: Op,
    pub arg: f64,
    pub addr: u32,
}

impl Instr {
    pub const fn op(op: Op) -> Self {
        Self {
            op,
            arg: 0.0,
            addr: 0,
        }
    }
    pub const fn push(value: f64) -> Self {
        Self {
            op: Op::Push,
            arg: value,
            addr: 0,
        }
    }
    pub const fn at(op: Op, addr: u32) -> Self {
        Self { op, arg: 0.0, addr }
    }
    pub const fn with_arg(op: Op, arg: f64) -> Self {
        Self { op, arg, addr: 0 }
    }

    /// Wire size of one encoded instruction: op byte + f64 LE + u32 LE.
    pub const ENCODED_LEN: usize = 13;

    /// Encode into `out`; returns bytes written.
    pub fn encode(self, out: &mut [u8]) -> Result<usize, Error> {
        if out.len() < Self::ENCODED_LEN {
            return Err(Error::BufferTooSmall);
        }
        out[0] = self.op as u8;
        out[1..9].copy_from_slice(&self.arg.to_le_bytes());
        out[9..13].copy_from_slice(&self.addr.to_le_bytes());
        Ok(Self::ENCODED_LEN)
    }

    /// Decode one instruction from the front of `bytes`.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < Self::ENCODED_LEN {
            return Err(Error::TruncatedBytecode);
        }
        let op = Op::from_u8(bytes[0]).ok_or(Error::UnknownOpcode(bytes[0]))?;
        let mut arg = [0u8; 8];
        arg.copy_from_slice(&bytes[1..9]);
        let mut addr = [0u8; 4];
        addr.copy_from_slice(&bytes[9..13]);
        Ok(Self {
            op,
            arg: f64::from_le_bytes(arg),
            addr: u32::from_le_bytes(addr),
        })
    }
}

/// Encode a whole program; returns bytes written.
pub fn encode_program(program: &[Instr], out: &mut [u8]) -> Result<usize, Error> {
    let mut n = 0;
    for instr in program {
        n += instr.encode(&mut out[n..])?;
    }
    Ok(n)
}

/// Decode a whole program into `out`; returns instruction count.
pub fn decode_program(bytes: &[u8], out: &mut [Instr]) -> Result<usize, Error> {
    // `is_multiple_of` would silently raise the effective MSRV to 1.87.
    #[allow(clippy::manual_is_multiple_of)]
    if bytes.len() % Instr::ENCODED_LEN != 0 {
        return Err(Error::TruncatedBytecode);
    }
    let count = bytes.len() / Instr::ENCODED_LEN;
    if count > out.len() {
        return Err(Error::BufferTooSmall);
    }
    for i in 0..count {
        out[i] = Instr::decode(&bytes[i * Instr::ENCODED_LEN..])?;
    }
    Ok(count)
}

/// A resource profile: the same machine under a different budget.
/// Budgets above the compile-time caps are clamped by [`run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub tier: Tier,
    pub max_stack: usize,
    pub max_cells: usize,
    /// Total fuel. `steps` charged + `fuel_remaining` = this, always.
    pub fuel: u64,
    pub max_call_depth: usize,
    pub max_outputs: usize,
}

impl Profile {
    /// Bare-metal sensor node (flux-isa-mini): 32-deep stack, no
    /// control flow, no IO. Fuel is a backstop; without jumps the
    /// program length already bounds execution.
    pub const MINI: Self = Self {
        tier: Tier::Mini,
        max_stack: 32,
        max_cells: 16,
        fuel: 4_096,
        max_call_depth: 0,
        max_outputs: 0,
    };
    /// Embedded Linux (flux-isa-std): full control flow and IO,
    /// 1,000,000-step budget as in the original.
    pub const STD: Self = Self {
        tier: Tier::Std,
        max_stack: STACK_CAP,
        max_cells: CELL_CAP,
        fuel: 1_000_000,
        max_call_depth: CALL_CAP,
        max_outputs: OUTPUT_CAP,
    };
    /// Networked edge node (flux-isa-edge): std plus host effects.
    pub const EDGE: Self = Self {
        tier: Tier::Edge,
        max_stack: STACK_CAP,
        max_cells: CELL_CAP,
        fuel: 10_000_000,
        max_call_depth: CALL_CAP,
        max_outputs: OUTPUT_CAP,
    };
    /// Batch node (flux-isa-thor): edge plus batch/reduce width and
    /// a large fuel budget. Batch ops are CPU semantics here; a GPU
    /// backend must reproduce them bit-for-bit or not exist.
    pub const THOR: Self = Self {
        tier: Tier::Thor,
        max_stack: STACK_CAP,
        max_cells: CELL_CAP,
        fuel: 100_000_000,
        max_call_depth: CALL_CAP,
        max_outputs: OUTPUT_CAP,
    };

    /// Same tier and budgets, different fuel — the budget is data.
    pub const fn with_fuel(mut self, fuel: u64) -> Self {
        self.fuel = fuel;
        self
    }
}

/// Profile selected by cargo features (highest enabled tier).
pub const DEFAULT_PROFILE: Profile = match COMPILED_TIER {
    Tier::Mini => Profile::MINI,
    Tier::Std => Profile::STD,
    Tier::Edge => Profile::EDGE,
    Tier::Thor => Profile::THOR,
};

/// Everything that can stop a run. No silent skips, anywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Opcode above the profile's (or the build's) capability tier.
    Capability {
        op: Op,
        tier: Tier,
    },
    FuelExhausted,
    StackUnderflow,
    StackOverflow,
    DivisionByZero,
    BadJump {
        target: u32,
    },
    BadCell {
        cell: u32,
    },
    CallOverflow,
    ReturnWithoutCall,
    InputExhausted,
    OutputFull,
    /// ASSERT / CHECK / BATCH_ASSERT saw 0 or NaN.
    AssertFailed,
    /// Branch condition was NaN.
    NanBranch,
    /// CLAMP with min > max, or SNAP/QUANTIZE with a bad step.
    BadBounds,
    /// Batch count was negative, fractional, NaN, or beyond the stack.
    BadCount,
    MissingHalt,
    UnknownOpcode(u8),
    TruncatedBytecode,
    BufferTooSmall,
}

/// Result of a halted run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    stack: [f64; STACK_CAP],
    stack_len: usize,
    outputs: [f64; OUTPUT_CAP],
    outputs_len: usize,
    /// VALIDATE/TOLERANCE failures that did not stop the run.
    pub violations: u32,
    /// Host effects recorded (EMIT + SYNC), for the host to perform.
    pub effects: u32,
    /// Instructions executed (HALT included).
    pub steps: u64,
    /// Fuel charged. `fuel_used + fuel_remaining == profile.fuel`.
    pub fuel_used: u64,
    pub fuel_remaining: u64,
}

impl Outcome {
    pub fn stack(&self) -> &[f64] {
        &self.stack[..self.stack_len]
    }
    pub fn outputs(&self) -> &[f64] {
        &self.outputs[..self.outputs_len]
    }
    /// Deterministic FNV-1a checksum over stack bits, outputs,
    /// violations and steps. Identical program + inputs ⇒ identical
    /// checksum on every profile and every architecture (only
    /// `+ - * / %` and comparisons are used, all IEEE-exact ops).
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |word: u64| {
            for byte in word.to_le_bytes() {
                h ^= byte as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for v in self.stack() {
            mix(v.to_bits());
        }
        mix(0x5eed);
        for v in self.outputs() {
            mix(v.to_bits());
        }
        mix(self.violations as u64);
        mix(self.steps);
        h
    }
}

struct Vm<'a> {
    stack: [f64; STACK_CAP],
    sp: usize,
    cells: [f64; CELL_CAP],
    calls: [usize; CALL_CAP],
    call_sp: usize,
    outputs: [f64; OUTPUT_CAP],
    outputs_len: usize,
    inputs: &'a [f64],
    input_pos: usize,
    profile: Profile,
    violations: u32,
    effects: u32,
    steps: u64,
    fuel_remaining: u64,
}

impl Vm<'_> {
    fn push(&mut self, v: f64) -> Result<(), Error> {
        if self.sp >= self.profile.max_stack.min(STACK_CAP) {
            return Err(Error::StackOverflow);
        }
        self.stack[self.sp] = v;
        self.sp += 1;
        Ok(())
    }
    fn pop(&mut self) -> Result<f64, Error> {
        if self.sp == 0 {
            return Err(Error::StackUnderflow);
        }
        self.sp -= 1;
        Ok(self.stack[self.sp])
    }
    fn peek(&self, depth: usize) -> Result<f64, Error> {
        if self.sp <= depth {
            return Err(Error::StackUnderflow);
        }
        Ok(self.stack[self.sp - 1 - depth])
    }
    fn binop(&mut self, f: impl Fn(f64, f64) -> f64) -> Result<(), Error> {
        let b = self.pop()?;
        let a = self.pop()?;
        self.push(f(a, b))
    }
    fn charge(&mut self, cost: u64) -> Result<(), Error> {
        if cost > self.fuel_remaining {
            return Err(Error::FuelExhausted);
        }
        self.fuel_remaining -= cost;
        Ok(())
    }
    fn count(&mut self) -> Result<usize, Error> {
        let n = self.pop()?;
        if n.is_nan() || n < 0.0 || n > self.sp as f64 || n != (n as usize) as f64 {
            return Err(Error::BadCount);
        }
        Ok(n as usize)
    }
}

fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}

/// Logic/comparison with NaN propagation: NaN in ⇒ NaN out, so a
/// broken sensor can never be laundered into a pass.
fn logic2(a: f64, b: f64, f: impl Fn(bool, bool) -> bool) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if f(truthy(a), truthy(b)) {
        1.0
    } else {
        0.0
    }
}

fn cmp2(a: f64, b: f64, f: impl Fn(f64, f64) -> bool) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if f(a, b) {
        1.0
    } else {
        0.0
    }
}

/// Round to nearest multiple of `step` (half away from zero), using
/// only core arithmetic — no libm, no std float methods.
fn snap(v: f64, step: f64) -> Result<f64, Error> {
    if step.is_nan() || step <= 0.0 || !step.is_finite() {
        return Err(Error::BadBounds);
    }
    if v.is_nan() || !v.is_finite() {
        return Ok(v);
    }
    let q = v / step;
    if q.abs() >= 9.0e15 {
        return Ok(v);
    }
    let floor = (q as i64) as f64; // truncates toward zero
    let frac = q - floor;
    let rounded = if q >= 0.0 {
        if frac >= 0.5 {
            floor + 1.0
        } else {
            floor
        }
    } else if frac <= -0.5 {
        floor - 1.0
    } else {
        floor
    };
    Ok(rounded * step)
}

/// Truncate toward zero to a multiple of `step`.
fn quantize(v: f64, step: f64) -> Result<f64, Error> {
    if step.is_nan() || step <= 0.0 || !step.is_finite() {
        return Err(Error::BadBounds);
    }
    if v.is_nan() || !v.is_finite() {
        return Ok(v);
    }
    let q = v / step;
    if q.abs() >= 9.0e15 {
        return Ok(v);
    }
    Ok((q as i64) as f64 * step)
}

/// Run `program` under `profile`, feeding `INPUT` from `inputs`.
///
/// This is the single step function every profile shares:
/// `state' = step(state, opcode)`, gated by tier and charged
/// against the fuel budget.
pub fn run(program: &[Instr], inputs: &[f64], profile: Profile) -> Result<Outcome, Error> {
    let tier = if profile.tier < COMPILED_TIER {
        profile.tier
    } else {
        COMPILED_TIER
    };
    let mut vm = Vm {
        stack: [0.0; STACK_CAP],
        sp: 0,
        cells: [0.0; CELL_CAP],
        calls: [0; CALL_CAP],
        call_sp: 0,
        outputs: [0.0; OUTPUT_CAP],
        outputs_len: 0,
        inputs,
        input_pos: 0,
        profile,
        violations: 0,
        effects: 0,
        steps: 0,
        fuel_remaining: profile.fuel,
    };
    let mut pc: usize = 0;
    loop {
        let instr = *program.get(pc).ok_or(Error::MissingHalt)?;
        if instr.op.min_tier() > tier {
            return Err(Error::Capability { op: instr.op, tier });
        }
        vm.charge(instr.op.base_cost())?;
        vm.steps += 1;
        pc += 1;
        match instr.op {
            Op::Nop => {}
            Op::Push => vm.push(instr.arg)?,
            Op::Pop => {
                vm.pop()?;
            }
            Op::Dup => {
                let v = vm.peek(0)?;
                vm.push(v)?;
            }
            Op::Swap => {
                let b = vm.pop()?;
                let a = vm.pop()?;
                vm.push(b)?;
                vm.push(a)?;
            }
            Op::Over => {
                let v = vm.peek(1)?;
                vm.push(v)?;
            }
            Op::Rot => {
                let c = vm.pop()?;
                let b = vm.pop()?;
                let a = vm.pop()?;
                vm.push(b)?;
                vm.push(c)?;
                vm.push(a)?;
            }
            Op::Depth => vm.push(vm.sp as f64)?,
            Op::Load => {
                let cell = instr.addr as usize;
                if cell >= profile.max_cells.min(CELL_CAP) {
                    return Err(Error::BadCell { cell: instr.addr });
                }
                vm.push(vm.cells[cell])?;
            }
            Op::Store => {
                let cell = instr.addr as usize;
                if cell >= profile.max_cells.min(CELL_CAP) {
                    return Err(Error::BadCell { cell: instr.addr });
                }
                vm.cells[cell] = vm.pop()?;
            }
            Op::Add => vm.binop(|a, b| a + b)?,
            Op::Sub => vm.binop(|a, b| a - b)?,
            Op::Mul => vm.binop(|a, b| a * b)?,
            Op::Div => {
                let b = vm.peek(0)?;
                if b == 0.0 {
                    return Err(Error::DivisionByZero);
                }
                vm.binop(|a, b| a / b)?;
            }
            Op::Mod => {
                let b = vm.peek(0)?;
                if b == 0.0 {
                    return Err(Error::DivisionByZero);
                }
                vm.binop(|a, b| a % b)?;
            }
            Op::Neg => {
                let a = vm.pop()?;
                vm.push(-a)?;
            }
            Op::Abs => {
                let a = vm.pop()?;
                vm.push(a.abs())?;
            }
            Op::Min => vm.binop(|a, b| {
                if a.is_nan() || b.is_nan() {
                    f64::NAN
                } else if a < b {
                    a
                } else {
                    b
                }
            })?,
            Op::Max => vm.binop(|a, b| {
                if a.is_nan() || b.is_nan() {
                    f64::NAN
                } else if a > b {
                    a
                } else {
                    b
                }
            })?,
            Op::And => vm.binop(|a, b| logic2(a, b, |x, y| x && y))?,
            Op::Or => vm.binop(|a, b| logic2(a, b, |x, y| x || y))?,
            Op::Xor => vm.binop(|a, b| logic2(a, b, |x, y| x != y))?,
            Op::Not => {
                let a = vm.pop()?;
                vm.push(if a.is_nan() {
                    f64::NAN
                } else if truthy(a) {
                    0.0
                } else {
                    1.0
                })?;
            }
            Op::Eq => vm.binop(|a, b| cmp2(a, b, |x, y| x == y))?,
            Op::Ne => vm.binop(|a, b| cmp2(a, b, |x, y| x != y))?,
            Op::Lt => vm.binop(|a, b| cmp2(a, b, |x, y| x < y))?,
            Op::Le => vm.binop(|a, b| cmp2(a, b, |x, y| x <= y))?,
            Op::Gt => vm.binop(|a, b| cmp2(a, b, |x, y| x > y))?,
            Op::Ge => vm.binop(|a, b| cmp2(a, b, |x, y| x >= y))?,
            Op::Jmp | Op::Jz | Op::Jnz | Op::Call => {
                let take = match instr.op {
                    Op::Jmp | Op::Call => true,
                    _ => {
                        let cond = vm.pop()?;
                        if cond.is_nan() {
                            return Err(Error::NanBranch);
                        }
                        if instr.op == Op::Jz {
                            !truthy(cond)
                        } else {
                            truthy(cond)
                        }
                    }
                };
                if take {
                    let target = instr.addr as usize;
                    if target >= program.len() {
                        return Err(Error::BadJump { target: instr.addr });
                    }
                    if instr.op == Op::Call {
                        if vm.call_sp >= profile.max_call_depth.min(CALL_CAP) {
                            return Err(Error::CallOverflow);
                        }
                        vm.calls[vm.call_sp] = pc;
                        vm.call_sp += 1;
                    }
                    pc = target;
                }
            }
            Op::Ret => {
                if vm.call_sp == 0 {
                    return Err(Error::ReturnWithoutCall);
                }
                vm.call_sp -= 1;
                pc = vm.calls[vm.call_sp];
            }
            Op::Halt => {
                return Ok(Outcome {
                    stack: vm.stack,
                    stack_len: vm.sp,
                    outputs: vm.outputs,
                    outputs_len: vm.outputs_len,
                    violations: vm.violations,
                    effects: vm.effects,
                    steps: vm.steps,
                    fuel_used: profile.fuel - vm.fuel_remaining,
                    fuel_remaining: vm.fuel_remaining,
                });
            }
            Op::Assert => {
                if !truthy(vm.pop()?) {
                    return Err(Error::AssertFailed);
                }
            }
            Op::Validate | Op::Check => {
                // [..., value, lo, hi] -> [1.0 | 0.0]
                let hi = vm.pop()?;
                let lo = vm.pop()?;
                let v = vm.pop()?;
                let ok = !v.is_nan() && !lo.is_nan() && !hi.is_nan() && v >= lo && v <= hi;
                if !ok {
                    vm.violations += 1;
                    if instr.op == Op::Check {
                        return Err(Error::AssertFailed);
                    }
                }
                vm.push(if ok { 1.0 } else { 0.0 })?;
            }
            Op::Tolerance => {
                // [..., value, target, tol] -> [1.0 | 0.0]
                let tol = vm.pop()?;
                let target = vm.pop()?;
                let v = vm.pop()?;
                let ok = !v.is_nan()
                    && !target.is_nan()
                    && !tol.is_nan()
                    && tol >= 0.0
                    && (v - target).abs() <= tol;
                if !ok {
                    vm.violations += 1;
                }
                vm.push(if ok { 1.0 } else { 0.0 })?;
            }
            Op::Clamp => {
                // [..., value, lo, hi] -> [clamped]
                let hi = vm.pop()?;
                let lo = vm.pop()?;
                let v = vm.pop()?;
                if lo.is_nan() || hi.is_nan() || lo > hi {
                    return Err(Error::BadBounds);
                }
                vm.push(if v.is_nan() {
                    f64::NAN
                } else if v < lo {
                    lo
                } else if v > hi {
                    hi
                } else {
                    v
                })?;
            }
            Op::Snap => {
                let v = vm.pop()?;
                vm.push(snap(v, instr.arg)?)?;
            }
            Op::Quantize => {
                let v = vm.pop()?;
                vm.push(quantize(v, instr.arg)?)?;
            }
            Op::Input => {
                let v = *vm.inputs.get(vm.input_pos).ok_or(Error::InputExhausted)?;
                vm.input_pos += 1;
                vm.push(v)?;
            }
            Op::Output | Op::Emit => {
                if vm.outputs_len >= profile.max_outputs.min(OUTPUT_CAP) {
                    return Err(Error::OutputFull);
                }
                let v = vm.pop()?;
                vm.outputs[vm.outputs_len] = v;
                vm.outputs_len += 1;
                if instr.op == Op::Emit {
                    vm.effects += 1;
                }
            }
            Op::Sync => vm.effects += 1,
            Op::BatchAssert => {
                let n = vm.count()?;
                vm.charge(n as u64)?;
                for i in 0..n {
                    if !truthy(vm.stack[vm.sp - 1 - i]) {
                        return Err(Error::AssertFailed);
                    }
                }
                vm.sp -= n;
                vm.push(1.0)?;
            }
            Op::ReduceSum | Op::ReduceMin | Op::ReduceMax => {
                let n = vm.count()?;
                if n == 0 && instr.op != Op::ReduceSum {
                    return Err(Error::BadCount);
                }
                vm.charge(n as u64)?;
                let base = vm.sp - n;
                let mut acc = if instr.op == Op::ReduceSum {
                    0.0
                } else {
                    vm.stack[base]
                };
                for i in 0..n {
                    let v = vm.stack[base + i];
                    acc = match instr.op {
                        Op::ReduceSum => acc + v,
                        Op::ReduceMin => {
                            if acc.is_nan() || v.is_nan() {
                                f64::NAN
                            } else if v < acc {
                                v
                            } else {
                                acc
                            }
                        }
                        _ => {
                            if acc.is_nan() || v.is_nan() {
                                f64::NAN
                            } else if v > acc {
                                v
                            } else {
                                acc
                            }
                        }
                    };
                }
                vm.sp = base;
                vm.push(acc)?;
            }
        }
    }
}

impl Outcome {
    /// Lego stud: recorded constraint violations as a scalar error.
    pub fn max_constraint_error(&self) -> f64 {
        self.violations as f64
    }
}
