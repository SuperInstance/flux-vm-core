//! Edge profile: inputs in, effects recorded for the host to perform.
use flux_vm_core::{run, Instr, Op, Profile};
fn main() {
    // Two sensor readings: validate each against [0, 50], emit the mean.
    let prog = [
        Instr::op(Op::Input),
        Instr::op(Op::Dup),
        Instr::push(0.0),
        Instr::push(50.0),
        Instr::op(Op::Validate),
        Instr::op(Op::Assert),
        Instr::op(Op::Input),
        Instr::op(Op::Dup),
        Instr::push(0.0),
        Instr::push(50.0),
        Instr::op(Op::Validate),
        Instr::op(Op::Assert),
        Instr::op(Op::Add),
        Instr::push(2.0),
        Instr::op(Op::Div),
        Instr::op(Op::Emit),
        Instr::op(Op::Sync),
        Instr::op(Op::Halt),
    ];
    let out = run(&prog, &[21.5, 22.5], Profile::EDGE).unwrap();
    println!(
        "edge: outputs={:?} effects={} violations={} checksum={:#018x}",
        out.outputs(),
        out.effects,
        out.violations,
        out.checksum()
    );
    assert_eq!(out.outputs(), &[22.0]);
}
