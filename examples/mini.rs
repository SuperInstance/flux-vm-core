//! Mini profile: bare-metal shape — no control flow, no IO, 32-deep stack.
use flux_vm_core::{run, Instr, Op, Profile};
fn main() {
    let prog = [
        Instr::push(123.4),
        Instr::with_arg(Op::Snap, 0.5),
        Instr::push(0.0),
        Instr::push(200.0),
        Instr::op(Op::Clamp),
        Instr::push(0.0),
        Instr::push(200.0),
        Instr::op(Op::Validate),
        Instr::op(Op::Assert),
        Instr::op(Op::Halt),
    ];
    let out = run(&prog, &[], Profile::MINI).unwrap();
    println!(
        "mini: violations={} steps={} checksum={:#018x}",
        out.violations,
        out.steps,
        out.checksum()
    );
}
