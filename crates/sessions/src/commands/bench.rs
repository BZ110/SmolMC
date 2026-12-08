//! Microbenchmarks for the command core (ignored; run with
//! `cargo test --release -p smolmc-sessions --lib commands::bench -- --ignored --nocapture`).
//!
//! Wall-clock medians of 9 runs; each run times a fixed number of
//! iterations after a warm-up. Results are CPU-time estimates on the host
//! that runs them, not targets.
use super::dispatch::Parser;
use super::tree;
use std::hint::black_box;
use std::time::Instant;

fn median_ns(iters: u32, mut f: impl FnMut()) -> f64 {
    for _ in 0..iters / 10 {
        f();
    }
    let mut runs: Vec<f64> = (0..9)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..iters {
                f();
            }
            t.elapsed().as_nanos() as f64 / f64::from(iters)
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    runs[4]
}

const TYPICAL: &[(&str, u8)] = &[
    ("gamemode creative", 4),
    ("gamemode survival @a[limit=1]", 4),
    ("tp @s ~1.5 66 ~", 4),
    ("give @s minecraft:diamond 3", 4),
    ("time set noon", 4),
    ("effect give @a minecraft:speed 30 1", 4),
    ("help", 0),
    ("xyzzy", 0),
];

#[test]
#[ignore = "microbenchmark"]
fn bench_command_core() {
    tree::graph();
    for &(cmd, level) in TYPICAL {
        let ns = median_ns(20_000, || {
            let p = Parser { level }.parse(black_box(cmd));
            black_box(p.finish(cmd).is_ok());
        });
        println!("parse+finish {cmd:?} (level {level}): {ns:.0} ns");
    }
    let ns = median_ns(200_000, || {
        let event = super::permission_event(black_box(7), black_box(4));
        let tree = super::tree_packet(black_box(4), &[]);
        black_box((event.len(), tree.len()));
    });
    println!("join permission packets (level 4, no bridge commands): {ns:.1} ns");
    let extras = vec!["arena".to_owned(), "hub".to_owned()];
    let ns = median_ns(2_000, || {
        let tree = super::tree_packet(black_box(4), &extras);
        black_box(tree.len());
    });
    println!("join tree with 2 bridge commands spliced (level 4): {ns:.0} ns");
    let ns = median_ns(20, || {
        black_box(tree::decode_fresh());
    });
    println!(
        "one-time decode of the 5 embedded trees into the graph: {:.0} us",
        ns / 1000.0
    );
}
