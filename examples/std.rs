//! Std profile: control flow + IO. Sum 1..=100 with a loop, output it.
use flux_vm_core::{run, Instr, Op, Profile};
fn main() {
    // cells 0=i, 1=sum
    let prog = [
        Instr::push(0.0),
        Instr::at(Op::Store, 0),
        Instr::push(0.0),
        Instr::at(Op::Store, 1),
        Instr::at(Op::Load, 0),
        Instr::push(1.0),
        Instr::op(Op::Add),
        Instr::op(Op::Dup),
        Instr::at(Op::Store, 0),
        Instr::at(Op::Load, 1),
        Instr::op(Op::Add),
        Instr::at(Op::Store, 1),
        Instr::at(Op::Load, 0),
        Instr::push(100.0),
        Instr::op(Op::Lt),
        Instr::at(Op::Jnz, 4),
        Instr::at(Op::Load, 1),
        Instr::op(Op::Output),
        Instr::op(Op::Halt),
    ];
    let out = run(&prog, &[], Profile::STD).unwrap();
    println!(
        "std: outputs={:?} steps={} checksum={:#018x}",
        out.outputs(),
        out.steps,
        out.checksum()
    );
    assert_eq!(out.outputs(), &[5050.0]);
}
