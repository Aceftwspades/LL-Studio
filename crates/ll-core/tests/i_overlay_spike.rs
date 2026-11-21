//! M0 T9: verifies the i_overlay 9.2.0 integer API that ADR-0003 relies on.
//!
//! - integer booleans (union / intersection / difference) with exact areas
//! - integer outline (grow and shrink) with round joins whose arc step is
//!   computed per radius from integers only (`Angle::atan2` + integer sqrt)
//! - per-edge provenance through `EdgeOverlay` + `OverlayEdgeData`
//! - determinism: a fixed output hash, asserted on every OS in CI

use i_overlay::core::edge_data::{EdgeDataMerge, OverlayEdgeData};
use i_overlay::core::edge_overlay::{EdgeOverlay, InputEdge};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::ShapeType;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::single::SingleIntOverlay;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::{IntLineJoin, IntOutlineStyle};
use i_overlay::mesh::math::MathMode;
use i_overlay::segm::boolean::ShapeCountBoolean;

type Pt = IntPoint<i32>;

/// A CCW axis-aligned square, µm.
fn square(x: i32, y: i32, side: i32) -> Vec<Pt> {
    vec![
        Pt::new(x, y),
        Pt::new(x + side, y),
        Pt::new(x + side, y + side),
        Pt::new(x, y + side),
    ]
}

/// Twice the signed area of a contour (i64, exact).
fn area2(c: &[Pt]) -> i64 {
    (0..c.len())
        .map(|i| {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            i64::from(a.x) * i64::from(b.y) - i64::from(b.x) * i64::from(a.y)
        })
        .sum()
}

fn shapes_area2(shapes: &[Vec<Vec<Pt>>]) -> i64 {
    shapes.iter().flatten().map(|c| area2(c)).sum()
}

fn isqrt(n: i64) -> i64 {
    // Integer square root by Newton's method (exact floor).
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// Round-join arc step for radius `r` and chord tolerance `tol` (both µm):
/// `2·acos(1 − tol/r)`, computed as `2·atan2(√(2·r·tol − tol²), r − tol)` in
/// integers, so no platform float maths is involved (PLAN §6.1, ADR-0003).
fn arc_step(r: i64, tol: i64) -> Angle {
    let y = isqrt(2 * r * tol - tol * tol);
    let half = Angle::atan2(y, r - tol).unwrap_or(ArcOptions::MAX_STEP);
    Angle::from_bits(half.bits().saturating_mul(2))
}

fn round_style(offset: i32, tol: i32) -> IntOutlineStyle<i32> {
    let step = arc_step(i64::from(offset.abs()), i64::from(tol));
    IntOutlineStyle::new(offset)
        .math(MathMode::Integer)
        .line_join(IntLineJoin::Round(ArcOptions {
            max_step: step,
            rotation_precision: 32,
        }))
}

#[test]
fn integer_booleans_have_exact_areas() {
    let a = square(0, 0, 10_000);
    let b = square(5_000, 5_000, 10_000);
    let union = a.overlay(&b, OverlayRule::Union, FillRule::NonZero);
    let inter = a.overlay(&b, OverlayRule::Intersect, FillRule::NonZero);
    let diff = a.overlay(&b, OverlayRule::Difference, FillRule::NonZero);
    let mm2 = |v: i64| v / 2; // area2 → area, µm²
    assert_eq!(mm2(shapes_area2(&union)), 175_000_000);
    assert_eq!(mm2(shapes_area2(&inter)), 25_000_000);
    assert_eq!(mm2(shapes_area2(&diff)), 75_000_000);
}

#[test]
fn default_math_mode_is_integer() {
    assert_eq!(IntOutlineStyle::<i32>::new(1).math, MathMode::Integer);
}

#[test]
fn arc_step_matches_the_chord_formula() {
    // r = 10 mm, tol = 10 µm → 2·acos(0.999) ≈ 5.125°, i.e. ≈ 0.014236 turn.
    let turn = f64::from(arc_step(10_000, 10).bits()) / 4_294_967_296.0;
    assert!((turn - 0.014_236).abs() < 0.000_05, "{turn}");
}

#[test]
fn integer_outline_grows_with_round_corners_within_tolerance() {
    let sq = square(0, 0, 20_000);
    let grown = sq.outline(&round_style(2_000, 10)).unwrap();
    assert_eq!(grown.len(), 1);
    let outer = &grown[0][0];
    // Every vertex lies within [r − tol, r] of the original square (r = 2 mm).
    for p in outer {
        let dx = (-p.x).max(p.x - 20_000).max(0);
        let dy = (-p.y).max(p.y - 20_000).max(0);
        let d = isqrt(i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy));
        let on_edge = (p.x >= 0 && p.x <= 20_000) || (p.y >= 0 && p.y <= 20_000);
        if !on_edge {
            assert!((1_985..=2_001).contains(&d), "corner vertex at {d} µm");
        }
    }
    // Area: square + 4 strips + a polygon inscribed in the r = 2 mm circle.
    // A chord with sagitta ≤ tol loses at most tol × its length, so the
    // deficit is below tol × perimeter = 10 µm × 2π·2 mm ≈ 125,664 µm².
    let area = shapes_area2(&grown) / 2;
    let full = 400_000_000 + 4 * 20_000 * 2_000 + 12_566_371;
    assert!(
        area <= full && area > full - 125_664,
        "area {area} vs {full}"
    );
}

#[test]
fn integer_outline_shrinks_exactly_for_straight_edges() {
    let sq = square(0, 0, 20_000);
    let inset = sq.outline(&round_style(-1_000, 10)).unwrap();
    assert_eq!(inset.len(), 1);
    let c = &inset[0][0];
    let (minx, maxx) = (
        c.iter().map(|p| p.x).min().unwrap(),
        c.iter().map(|p| p.x).max().unwrap(),
    );
    let (miny, maxy) = (
        c.iter().map(|p| p.y).min().unwrap(),
        c.iter().map(|p| p.y).max().unwrap(),
    );
    assert_eq!((minx, miny, maxx, maxy), (1_000, 1_000, 19_000, 19_000));
    assert_eq!(shapes_area2(&inset) / 2, 18_000 * 18_000);
}

#[test]
fn shrinking_a_thin_neck_splits_the_shape() {
    // Two 10 mm squares joined by a 1 mm neck: shrinking by 0.6 mm per side removes the neck.
    let mut dumbbell: Vec<Pt> = vec![
        Pt::new(0, 0),
        Pt::new(10_000, 0),
        Pt::new(10_000, 4_500),
        Pt::new(15_000, 4_500),
        Pt::new(15_000, 0),
        Pt::new(25_000, 0),
        Pt::new(25_000, 10_000),
        Pt::new(15_000, 10_000),
        Pt::new(15_000, 5_500),
        Pt::new(10_000, 5_500),
        Pt::new(10_000, 10_000),
        Pt::new(0, 10_000),
    ];
    assert!(area2(&dumbbell) > 0, "CCW");
    let shrunk = dumbbell.outline(&round_style(-600, 10)).unwrap();
    assert_eq!(
        shrunk.len(),
        2,
        "the 1 mm neck disappears under a 0.6 mm inset"
    );
    dumbbell.reverse();
    assert!(area2(&dumbbell) < 0);
}

/// Provenance: the id of the input element each output edge came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source(u32);

impl OverlayEdgeData for Source {
    type Store = ();
    fn merge(ctx: EdgeDataMerge<ShapeCountBoolean, Self>, _store: &mut ()) -> Self {
        // Coincident edges from two sources: keep the smaller id (deterministic).
        Source(ctx.lhs_data.0.min(ctx.rhs_data.0))
    }
}

fn edges(c: &[Pt], id: u32) -> Vec<InputEdge<i32, Source>> {
    (0..c.len())
        .map(|i| InputEdge {
            a: c[i],
            b: c[(i + 1) % c.len()],
            data: Source(id),
        })
        .collect()
}

#[test]
fn edge_overlay_keeps_provenance() {
    let mut ov: EdgeOverlay<i32, Source> = EdgeOverlay::new(16);
    ov.add_edges(edges(&square(0, 0, 10_000), 1), ShapeType::Subject);
    ov.add_edges(edges(&square(5_000, 5_000, 10_000), 2), ShapeType::Subject);
    let shapes = ov.build_vector_shapes(OverlayRule::Subject, FillRule::NonZero);
    let all: Vec<_> = shapes.iter().flatten().flatten().collect();
    assert!(!all.is_empty());
    // Edges left of x = 5 mm come only from square 1; right of x = 10 mm only from square 2.
    for e in &all {
        let midx = (i64::from(e.a.x) + i64::from(e.b.x)) / 2;
        if midx < 5_000 {
            assert_eq!(e.data, Source(1), "{e:?}");
        }
        if midx > 10_000 {
            assert_eq!(e.data, Source(2), "{e:?}");
        }
    }
    assert!(all.iter().any(|e| e.data == Source(1)) && all.iter().any(|e| e.data == Source(2)));
}

/// Hashes outline output; the constant is the Linux result, and CI asserts the
/// same value on Windows (ENGINEERING §8).
#[test]
fn outline_output_is_bitwise_deterministic() {
    let mut star: Vec<Pt> = Vec::new();
    for i in 0..10_i32 {
        // A 10-point star from integer table points (no trig).
        const PTS: [(i32, i32); 10] = [
            (50_000, 0),
            (11_756, 16_180),
            (15_451, 47_553),
            (-4_490, 13_819),
            (-40_451, 29_389),
            (-14_531, 0),
            (-40_451, -29_389),
            (-4_490, -13_819),
            (15_451, -47_553),
            (11_756, -16_180),
        ];
        let (x, y) = PTS[usize::try_from(i).unwrap()];
        star.push(Pt::new(x + 60_000, y + 60_000));
    }
    let run = || {
        let grown = star.outline(&round_style(1_500, 5)).unwrap();
        let shrunk = star.outline(&round_style(-700, 5)).unwrap();
        let mut h = blake3::Hasher::new();
        for shapes in [&grown, &shrunk] {
            for p in shapes.iter().flatten().flatten() {
                h.update(&p.x.to_le_bytes());
                h.update(&p.y.to_le_bytes());
            }
        }
        h.finalize().to_hex().to_string()
    };
    let first = run();
    assert_eq!(first, run(), "same process, same result");
    assert_eq!(first, EXPECTED_STAR_HASH, "cross-OS reference (Linux)");
}

const EXPECTED_STAR_HASH: &str = "a947aac3182e36a9b6986bb711b21f29e5ba137a4b4d11de67be505895886c91";
