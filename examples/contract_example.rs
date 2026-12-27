// Compile-verified copy of the CONTRACT.md example.
fn main() {
    use flux_vm_core::{run, Instr, Op, Profile};
    let prog = [Instr::push(2.0), Instr::push(3.0), Instr::op(Op::Halt)];
    let out = run(&prog, &[], Profile::MINI).unwrap();
    println!("stack {:?} steps {}", out.stack(), out.steps);
}
