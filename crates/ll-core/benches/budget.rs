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

criterion_group!(benches, inset_lace);
criterion_main!(benches);
