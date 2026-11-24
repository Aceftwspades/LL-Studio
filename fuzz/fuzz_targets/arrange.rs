//! Fuzzes the arrangement (PLAN §3.1a): any set of segments must node
//! without panicking into edges that never cross, and the traced faces must
//! never have negative area.
#![no_main]

use libfuzzer_sys::fuzz_target;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, edges_cross, node};
use ll_core::geom::Point;

fuzz_target!(|data: &[u8]| {
    // Each 8 bytes: one segment, coordinates in a 65 mm box (u16 µm).
    let paths: Vec<Path> = data
        .chunks_exact(8)
        .take(24)
        .enumerate()
        .map(|(i, c)| {
            let v = |k: usize| i32::from(u16::from_le_bytes([c[k], c[k + 1]]));
            Path {
                source: u32::try_from(i).unwrap_or(0),
                points: vec![Point::new(v(0), v(2)), Point::new(v(4), v(6))],
                closed: false,
            }
        })
        .collect();
    let edges = node(&paths);
    for (i, e) in edges.iter().enumerate() {
        for f in &edges[i + 1..] {
            assert!(!edges_cross(e, f), "{e:?} crosses {f:?}");
        }
    }
    for f in faces(&edges) {
        assert!(f.area2() >= 0, "negative face {f:?}");
    }
});
