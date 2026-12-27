use flux_vm_core::{run, Instr, Op, Profile};
fn prog() -> [Instr; 8] {
    [
        Instr::push(40.0),
        Instr::push(2.0),
        Instr::op(Op::Add),
        Instr::push(0.0),
        Instr::push(100.0),
        Instr::op(Op::Validate),
        Instr::op(Op::Assert),
        Instr::op(Op::Halt),
    ]
}
#[test]
fn cross_profile_bit_identical_and_fuel_conserved() {
    let a = run(&prog(), &[], Profile::MINI).unwrap();
    let b = run(&prog(), &[], Profile::THOR).unwrap();
    assert_eq!(a.checksum(), b.checksum());
    assert_eq!(a.violations, 0);
    assert!(a.fuel_used <= Profile::MINI.fuel);
    assert_eq!(a.steps, 8);
}
#[test]
fn falling_off_end_is_error_not_success() {
    let p = [Instr::push(1.0)];
    assert!(run(&p, &[], Profile::STD).is_err());
}
