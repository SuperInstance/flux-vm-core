//! Proving ground: instruction throughput + deterministic checksum.
//! Loop program sums 1..=N; run repeatedly, report instr/sec.
//! Usage: cargo run --release --example bench [iterations]
use flux_vm_core::{run, Instr, Op, Profile};
use std::time::Instant;
fn main() {
    let iters: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2000);
    let n = 10_000.0;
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
        Instr::push(n),
        Instr::op(Op::Lt),
        Instr::at(Op::Jnz, 4),
        Instr::at(Op::Load, 1),
        Instr::op(Op::Halt),
    ];
    let profile = Profile::STD.with_fuel(100_000_000);
    let first = run(&prog, &[], profile).unwrap();
    assert_eq!(first.stack(), &[n * (n + 1.0) / 2.0]);
    let start = Instant::now();
    let mut checksum = 0u64;
    for _ in 0..iters {
        checksum = run(&prog, &[], profile).unwrap().checksum();
    }
    let secs = start.elapsed().as_secs_f64();
    let total_steps = first.steps * iters;
    println!(
        "steps_per_run={} iters={} total_steps={} secs={:.3} instr_per_sec={:.0} checksum={:#018x}",
        first.steps,
        iters,
        total_steps,
        secs,
        total_steps as f64 / secs,
        checksum
    );
    assert_eq!(checksum, first.checksum());
}
