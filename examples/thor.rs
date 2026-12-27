//! Thor profile: batch width. Validate + reduce 8 channels at once.
use flux_vm_core::{run, Instr, Op, Profile};
fn main() {
    let mut prog: Vec<Instr> = (1..=8).map(|i| Instr::push(i as f64)).collect();
    prog.push(Instr::push(8.0));
    prog.push(Instr::op(Op::ReduceSum)); // 36
    prog.push(Instr::push(0.0));
    prog.push(Instr::push(100.0));
    prog.push(Instr::op(Op::Validate));
    prog.push(Instr::op(Op::Assert));
    prog.push(Instr::op(Op::Halt));
    let out = run(&prog, &[], Profile::THOR).unwrap();
    println!(
        "thor: violations={} steps={} fuel_used={} checksum={:#018x}",
        out.violations,
        out.steps,
        out.fuel_used,
        out.checksum()
    );
}
