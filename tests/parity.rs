//! Parity: the same programs the originals document, the same answers,
//! on every profile that admits them. Originals are not dependencies —
//! their documented semantics are the test vectors.

use flux_vm_core::{decode_program, encode_program, run, Error, Instr, Op, Profile};

const ALL: [Profile; 4] = [Profile::MINI, Profile::STD, Profile::EDGE, Profile::THOR];

fn p(v: f64) -> Instr {
    Instr::push(v)
}
fn o(op: Op) -> Instr {
    Instr::op(op)
}

/// flux-isa (Python register machine) quick start: 40 + 2 = 42.
/// flux-vm-v3 quick start: PUSH 42, RANGE_CHECK [0,100], HALT passes.
#[test]
fn forty_two_everywhere() {
    let prog = [
        p(40.0),
        p(2.0),
        o(Op::Add),
        p(0.0),
        p(100.0),
        o(Op::Validate),
        o(Op::Assert),
        o(Op::Halt),
    ];
    let mut checksums = Vec::new();
    for profile in ALL {
        let out = run(&prog, &[], profile).unwrap();
        assert_eq!(out.violations, 0);
        assert!(out.stack().is_empty());
        assert_eq!(out.fuel_used + out.fuel_remaining, profile.fuel);
        checksums.push(out.checksum());
    }
    assert!(
        checksums.windows(2).all(|w| w[0] == w[1]),
        "profiles diverge: {checksums:?}"
    );
}

/// A mini-shaped constraint program (arithmetic + validate + clamp +
/// snap, no control flow) must be bit-identical on all four profiles.
#[test]
fn mini_program_identical_on_all_profiles() {
    // sonar-ish: depth 123.4 snapped to 0.5 grid, clamped to [0, 200],
    // validated, plus (3*7 - 1) / 2 = 10 checked against tolerance.
    let prog = [
        p(123.4),
        Instr::with_arg(Op::Snap, 0.5),
        p(0.0),
        p(200.0),
        o(Op::Clamp),
        p(0.0),
        p(200.0),
        o(Op::Validate),
        o(Op::Assert),
        p(3.0),
        p(7.0),
        o(Op::Mul),
        p(1.0),
        o(Op::Sub),
        p(2.0),
        o(Op::Div),
        p(10.0),
        p(0.001),
        o(Op::Tolerance),
        o(Op::Assert),
        o(Op::Halt),
    ];
    let reference = run(&prog, &[], Profile::MINI).unwrap();
    assert_eq!(reference.violations, 0);
    for profile in ALL {
        let out = run(&prog, &[], profile).unwrap();
        assert_eq!(out.checksum(), reference.checksum());
        assert_eq!(out.steps, reference.steps);
    }
}

/// flux-isa-edge's documented NaN contract.
#[test]
fn nan_never_passes() {
    // ASSERT fails on NaN.
    assert_eq!(
        run(
            &[p(f64::NAN), o(Op::Assert), o(Op::Halt)],
            &[],
            Profile::EDGE
        ),
        Err(Error::AssertFailed)
    );
    // NOT cannot launder NaN into true; comparisons propagate NaN.
    let out = run(
        &[
            p(f64::NAN),
            o(Op::Not),
            p(1.0),
            p(f64::NAN),
            o(Op::Lt),
            o(Op::Halt),
        ],
        &[],
        Profile::EDGE,
    )
    .unwrap();
    assert!(out.stack().iter().all(|v| v.is_nan()));
    // VALIDATE on NaN pushes 0 and counts a violation, does not stop.
    let out = run(
        &[p(f64::NAN), p(0.0), p(1.0), o(Op::Validate), o(Op::Halt)],
        &[],
        Profile::EDGE,
    )
    .unwrap();
    assert_eq!(out.stack(), &[0.0]);
    assert_eq!(out.violations, 1);
    // CLAMP pulls infinity to the bound; DIV/MOD by zero are errors.
    let out = run(
        &[p(f64::INFINITY), p(0.0), p(5.0), o(Op::Clamp), o(Op::Halt)],
        &[],
        Profile::EDGE,
    )
    .unwrap();
    assert_eq!(out.stack(), &[5.0]);
    assert_eq!(
        run(
            &[p(1.0), p(0.0), o(Op::Div), o(Op::Halt)],
            &[],
            Profile::EDGE
        ),
        Err(Error::DivisionByZero)
    );
    assert_eq!(
        run(
            &[p(1.0), p(0.0), o(Op::Mod), o(Op::Halt)],
            &[],
            Profile::EDGE
        ),
        Err(Error::DivisionByZero)
    );
    // CLAMP min > max is an error.
    assert_eq!(
        run(
            &[p(1.0), p(5.0), p(0.0), o(Op::Clamp), o(Op::Halt)],
            &[],
            Profile::EDGE
        ),
        Err(Error::BadBounds)
    );
}

/// std's jump/call/ret: sum 1..=10 = 55 with a loop and a subroutine.
/// The same program is refused by mini (capability), proving the gate
/// is the profile, not a different machine.
#[test]
fn std_loop_and_call() {
    // cells: 0 = i, 1 = sum. Loop: i+=1; sum+=i; if i<10 repeat.
    let prog = [
        p(0.0),
        Instr::at(Op::Store, 0), // 0,1
        p(0.0),
        Instr::at(Op::Store, 1), // 2,3
        Instr::at(Op::Call, 7),  // 4
        Instr::at(Op::Load, 1),  // 5
        o(Op::Halt),             // 6
        // subroutine at 7:
        Instr::at(Op::Load, 0),
        p(1.0),
        o(Op::Add),
        o(Op::Dup),
        Instr::at(Op::Store, 0), // 7..11
        Instr::at(Op::Load, 1),
        o(Op::Add),
        Instr::at(Op::Store, 1), // 12..14
        Instr::at(Op::Load, 0),
        p(10.0),
        o(Op::Lt),
        Instr::at(Op::Jnz, 7), // 15..18
        o(Op::Ret),            // 19
    ];
    for profile in [Profile::STD, Profile::EDGE, Profile::THOR] {
        let out = run(&prog, &[], profile).unwrap();
        assert_eq!(out.stack(), &[55.0]);
    }
    assert!(matches!(
        run(&prog, &[], Profile::MINI),
        Err(Error::Capability { op: Op::Call, .. })
    ));
}

/// Fuel is conserved and binding: an infinite loop dies by budget,
/// identically on every profile that admits jumps.
#[test]
fn fuel_bounds_loops() {
    let prog = [Instr::at(Op::Jmp, 0)];
    for profile in [Profile::STD, Profile::EDGE, Profile::THOR] {
        assert_eq!(
            run(&prog, &[], profile.with_fuel(1000)),
            Err(Error::FuelExhausted)
        );
    }
}

/// Edge effects are recorded, not performed; thor batch ops agree
/// with the scalar program they replace.
#[test]
fn edge_effects_and_thor_batch() {
    let prog = [
        o(Op::Input),
        o(Op::Input),
        o(Op::Add),
        o(Op::Emit),
        o(Op::Sync),
        o(Op::Halt),
    ];
    let out = run(&prog, &[20.0, 22.0], Profile::EDGE).unwrap();
    assert_eq!(out.outputs(), &[42.0]);
    assert_eq!(out.effects, 2);
    assert!(matches!(
        run(&prog, &[1.0, 2.0], Profile::STD),
        Err(Error::Capability { .. })
    ));

    // Batch sum of 1..=8 = 36, same answer as scalar adds.
    let mut batch = Vec::new();
    for i in 1..=8 {
        batch.push(p(i as f64));
    }
    batch.push(p(8.0));
    batch.push(o(Op::ReduceSum));
    batch.push(o(Op::Halt));
    let out = run(&batch, &[], Profile::THOR).unwrap();
    assert_eq!(out.stack(), &[36.0]);
    assert!(matches!(
        run(&batch, &[], Profile::EDGE),
        Err(Error::Capability { .. })
    ));

    // BatchAssert with one NaN fails; all-true passes.
    let bad = [p(1.0), p(f64::NAN), p(2.0), o(Op::BatchAssert), o(Op::Halt)];
    assert_eq!(run(&bad, &[], Profile::THOR), Err(Error::AssertFailed));
    let good = [p(1.0), p(2.0), p(2.0), o(Op::BatchAssert), o(Op::Halt)];
    assert_eq!(run(&good, &[], Profile::THOR).unwrap().stack(), &[1.0]);
}

/// Profile budgets bite: mini's 32-deep stack, cell count, no outputs.
#[test]
fn mini_budgets() {
    let mut prog: Vec<Instr> = (0..33).map(|i| p(i as f64)).collect();
    prog.push(o(Op::Halt));
    assert_eq!(run(&prog, &[], Profile::MINI), Err(Error::StackOverflow));
    assert!(run(&prog, &[], Profile::STD).is_ok());

    let bad_cell = [p(1.0), Instr::at(Op::Store, 16), o(Op::Halt)];
    assert_eq!(
        run(&bad_cell, &[], Profile::MINI),
        Err(Error::BadCell { cell: 16 })
    );
}

/// Truncated / halt-less programs never pass (flux-vm-v3's rule).
#[test]
fn missing_halt_is_error() {
    assert_eq!(run(&[p(1.0)], &[], Profile::STD), Err(Error::MissingHalt));
    assert_eq!(run(&[], &[], Profile::STD), Err(Error::MissingHalt));
}

/// One wire format for every profile: encode/decode round-trips and
/// the decoded program checksums identically.
#[test]
fn bytecode_round_trip() {
    let prog = [
        p(40.0),
        p(2.0),
        o(Op::Add),
        Instr::at(Op::Store, 3),
        o(Op::Halt),
    ];
    let mut bytes = [0u8; 13 * 8];
    let n = encode_program(&prog, &mut bytes).unwrap();
    let mut decoded = [Instr::op(Op::Nop); 8];
    let count = decode_program(&bytes[..n], &mut decoded).unwrap();
    assert_eq!(&decoded[..count], &prog[..]);
    assert_eq!(
        run(&decoded[..count], &[], Profile::MINI)
            .unwrap()
            .checksum(),
        run(&prog, &[], Profile::THOR).unwrap().checksum()
    );
    assert_eq!(
        decode_program(&bytes[..n - 1], &mut decoded),
        Err(Error::TruncatedBytecode)
    );
    let mut bad = bytes;
    bad[0] = 0xFE;
    assert_eq!(
        decode_program(&bad[..n], &mut decoded),
        Err(Error::UnknownOpcode(0xFE))
    );
}

/// Deterministic checksum vector — the proving-ground constant.
/// If this changes, semantics changed; update PROVING.md deliberately.
#[test]
fn checksum_vector() {
    let prog = [
        p(40.0),
        p(2.0),
        o(Op::Add),
        p(0.0),
        p(100.0),
        o(Op::Validate),
        o(Op::Assert),
        o(Op::Halt),
    ];
    let out = run(&prog, &[], Profile::MINI).unwrap();
    assert_eq!(out.steps, 8);
    assert_eq!(out.checksum(), CHECKSUM_42);
}

const CHECKSUM_42: u64 = 0x52fb_2277_b9d9_0c2a;
