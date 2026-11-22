//! M0 T3 exit: the writer's output for the T5 geometry passes the linter and
//! matches the shapes LightBurn imported correctly in T5; the bytes are fixed
//! (CI asserts the same hash on Windows); the T5 fixtures themselves pass.

use ll_core::geom::{Contour, Point, Seg};
use ll_export::svg::Op;
use ll_export::svg::lint::lint;
use ll_export::svg::write::{Document, PathItem, write};

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

/// The T5 shapes: Ø50 circle at (35, 40) and a 40 × 30 rectangle with r = 5 corners.
fn t5_shapes() -> Vec<Contour> {
    let arc = |to: Point, radius: i32| Seg::Arc {
        to,
        radius,
        large: false,
        clockwise: true,
    };
    let circle = Contour {
        start: p(60_000, 40_000),
        segs: vec![
            arc(p(10_000, 40_000), 25_000),
            arc(p(60_000, 40_000), 25_000),
        ],
        closed: true,
    };
    let line = |x, y| Seg::Line { to: p(x, y) };
    let rrect = Contour {
        start: p(75_000, 25_000),
        segs: vec![
            line(105_000, 25_000),
            arc(p(110_000, 30_000), 5_000),
            line(110_000, 50_000),
            arc(p(105_000, 55_000), 5_000),
            line(75_000, 55_000),
            arc(p(70_000, 50_000), 5_000),
            line(70_000, 30_000),
            arc(p(75_000, 25_000), 5_000),
        ],
        closed: true,
    };
    vec![circle, rrect]
}

fn t5_doc() -> Document {
    Document {
        width_um: 120_000,
        height_um: 80_000,
        paths: t5_shapes()
            .into_iter()
            .map(|c| PathItem {
                op: Op::Cut,
                contours: vec![c],
            })
            .collect(),
    }
}

#[test]
fn writer_output_passes_the_linter() {
    let svg = write(&t5_doc());
    let errors = lint(&svg);
    assert!(errors.is_empty(), "{errors:?}\n{svg}");
}

#[test]
fn writer_reproduces_the_t5_arc_fixture_path_data() {
    // Same geometry as the file LightBurn imported at exact size in T5.
    let svg = write(&t5_doc());
    let fixture = include_str!("../../../fixtures/lightburn-t5/t5-arcs.svg");
    let d_values = |s: &str| -> Vec<String> {
        s.split("d=\"")
            .skip(1)
            .map(|r| r.split('"').next().unwrap_or("").to_owned())
            .collect()
    };
    assert_eq!(d_values(&svg), d_values(fixture));
}

#[test]
fn writer_output_is_byte_identical_to_the_t5_arc_fixture() {
    // The exact bytes LightBurn imported at exact size in T5 (ADR-0007).
    assert_eq!(
        write(&t5_doc()),
        include_str!("../../../fixtures/lightburn-t5/t5-arcs.svg")
    );
}

#[test]
fn all_ops_and_multi_contour_paths_lint_clean() {
    let square = |x: i32| {
        Contour::polygon(&[
            p(x, 10_000),
            p(x + 20_000, 10_000),
            p(x + 20_000, 30_000),
            p(x, 30_000),
        ])
        .unwrap()
    };
    let doc = Document {
        width_um: 120_000,
        height_um: 80_000,
        paths: vec![
            PathItem {
                op: Op::Engrave,
                contours: vec![square(5_000)],
            },
            PathItem {
                op: Op::Score,
                contours: vec![square(30_000)],
            },
            PathItem {
                op: Op::Cut,
                contours: vec![square(55_000), square(80_000)],
            },
            PathItem {
                op: Op::Release,
                contours: t5_shapes(),
            },
        ],
    };
    let svg = write(&doc);
    assert!(lint(&svg).is_empty(), "{:?}", lint(&svg));
    // File order is the cut order (ADR-0007): engrave, score, cut, release.
    let order: Vec<usize> = ["#000000", "#0000FF", "#FF0000", "#00E000"]
        .iter()
        .map(|c| svg.find(c).unwrap())
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn t5_fixtures_pass_the_linter() {
    for (name, text) in [
        (
            "t5-arcs.svg",
            include_str!("../../../fixtures/lightburn-t5/t5-arcs.svg"),
        ),
        (
            "t5-cubics.svg",
            include_str!("../../../fixtures/lightburn-t5/t5-cubics.svg"),
        ),
        (
            "t5-polylines.svg",
            include_str!("../../../fixtures/lightburn-t5/t5-polylines.svg"),
        ),
        (
            "t5-layers-order.svg",
            include_str!("../../../fixtures/lightburn-t5/t5-layers-order.svg"),
        ),
    ] {
        let errors = lint(text);
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
}

#[test]
fn output_bytes_are_fixed_across_platforms() {
    let hash = blake3::hash(write(&t5_doc()).as_bytes())
        .to_hex()
        .to_string();
    assert_eq!(hash, EXPECTED_T5_HASH);
}

const EXPECTED_T5_HASH: &str = "4b0c0fd40d067bc168ec421f9d11ecd587209ea1483fd69ec5b29fbda53f6373";
