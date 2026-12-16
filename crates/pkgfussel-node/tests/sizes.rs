//! Sizes of this repository's own node_modules (installed with pnpm); compare with `du`.
//! Run with `cargo test -p pkgfussel-node --test sizes -- --ignored --nocapture`; set
//! `PKGFUSSEL_SIZES_ROOT` to measure another project instead.

use pkgfussel_core::Ecosystem;
use pkgfussel_node::NodeEcosystem;
use std::path::Path;
use std::time::Instant;

#[test]
#[ignore = "needs this repository's node_modules"]
fn this_project() {
    let root = match std::env::var("PKGFUSSEL_SIZES_ROOT") {
        Ok(dir) => dunce::canonicalize(dir).unwrap(),
        Err(_) => dunce::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap(),
    };
    let workspace = NodeEcosystem.workspaces(&root).unwrap().remove(0);
    let start = Instant::now();
    let report = NodeEcosystem.sizes(&root, &workspace, &|_, _| {}).unwrap();
    println!("{} packages, {} bytes in {:?}", report.count, report.total, start.elapsed());
    for p in &report.packages {
        println!(
            "{:<32} own {:>10} installed {:>10} exclusive {}",
            p.entry.name,
            p.entry.size,
            p.installed,
            p.exclusive.len()
        );
    }
    println!("shared: {}", report.shared.len());
    // The same name and version can be installed more than once (pnpm: once per set of peers).
    let mut seen = std::collections::HashMap::new();
    for e in report.shared.iter().chain(report.packages.iter().flat_map(|p| &p.exclusive)) {
        *seen.entry((e.name.clone(), e.version.clone())).or_insert(0) += 1;
    }
    let twice: Vec<_> = seen.iter().filter(|(_, n)| **n > 1).collect();
    println!("installed more than once: {twice:?}");
    // The parts add up to the total: every package is in exactly one place.
    let parts: u64 =
        report.packages.iter().map(|p| p.entry.size + p.exclusive.iter().map(|e| e.size).sum::<u64>()).sum::<u64>()
            + report.shared.iter().map(|e| e.size).sum::<u64>();
    assert_eq!(parts, report.total);
    let du = std::process::Command::new("du").args(["-s", "-B1"]).arg(root.join("node_modules")).output().unwrap();
    let du: u64 = String::from_utf8_lossy(&du.stdout).split_whitespace().next().unwrap().parse().unwrap();
    println!("du: {du}, ours: {} ({:.1} %)", report.total, report.total as f64 * 100.0 / du as f64);
    assert!(report.total <= du, "counted more than is on disk");
}
