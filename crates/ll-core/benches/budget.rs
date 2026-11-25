//! Wall-clock budget benches (criterion; ENGINEERING §7.1). Budgets are checked
//! on the reference machine (docs/REFERENCE_MACHINE.md) at milestone exit, not
//! per PR. M1 replaces this scaffold with the real stage budgets.

mod common;

use criterion::{Criterion, criterion_group, criterion_main};
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::IntOutlineStyle;
use std::hint::black_box;

fn inset_lace(c: &mut Criterion) {
    // ≈ 2,000 holes on a 260 mm layer: a dense lace front layer's scale.
    let layer = common::lace(260_000, 50, 40);
    c.bench_function("inset_lace_2000_holes", |b| {
        b.iter(|| {
            black_box(&layer)
                .outline(&IntOutlineStyle::new(-1_000))
                .map(|s| s.len())
        });
    });
}

fn node_lattice(c: &mut Criterion) {
    // ≈ 15,000 crossings with three-way vertices: noding + face trace at the
    // scale of a dense 260 mm arrangement layer.
    let paths = common::lattice(260_000, 100);
    c.bench_function("node_lattice_100", |b| {
        b.iter(|| {
            let edges = ll_core::arrange::snap::node(black_box(&paths));
            ll_core::arrange::faces::faces(&edges).len()
        });
    });
}

fn node_voronoi(c: &mut Criterion) {
    // The M1 gate workload (PLAN §3.1a step 6): a 20k-cell Voronoi lace on a
    // 260 mm layer, noded and face-traced.
    let paths = common::voronoi(260_000, 20_000, 7);
    c.bench_function("node_voronoi_20k", |b| {
        b.iter(|| {
            let edges = ll_core::arrange::snap::node(black_box(&paths));
            ll_core::arrange::faces::faces(&edges).len()
        });
    });
}

criterion_group!(benches, inset_lace, node_lattice, node_voronoi);
criterion_main!(benches);
