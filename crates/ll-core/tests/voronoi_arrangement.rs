//! The bench's Voronoi workload is also a correctness check: noding a
//! Voronoi diagram must give a planar edge set and about one face per site.

#[path = "../benches/common/mod.rs"]
#[expect(
    dead_code,
    reason = "shared bench helpers; only the Voronoi one is used here"
)]
mod common;

use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{edges_cross, node};

#[test]
fn a_voronoi_of_n_sites_has_about_n_faces_and_no_crossings() {
    let n = 600;
    let paths = common::voronoi(60_000, n, 3);
    let edges = node(&paths);
    for (i, e) in edges.iter().enumerate() {
        for f in &edges[i + 1..] {
            assert!(!edges_cross(e, f));
        }
    }
    let f = faces(&edges);
    // Border cells are clipped by the square; only cells bounded by edges to
    // infinity (none, for sites well inside) or sub-pixel slivers can go.
    assert!(
        (n * 99 / 100..=n).contains(&f.len()),
        "{} faces for {n} sites",
        f.len()
    );
    let total: i64 = f.iter().map(ll_core::arrange::faces::Face::area2).sum();
    assert_eq!(total, 2 * 60_000 * 60_000, "faces tile the square");
}
