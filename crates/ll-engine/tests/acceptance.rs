//! Acceptance suite (PLAN §13.1): every mandala style, at sizes across the
//! range, on the built-in acceptance materials, must evaluate with **no Hard
//! issues and no Advisory notes** (Info, such as cells too small to cut, is
//! fine). The quick set runs with every test run; the full matrix
//! (`cargo test -p ll-engine --test acceptance -- --ignored`) takes minutes.

#![expect(
    clippy::expect_used,
    reason = "test setup: built-ins and the evaluation must exist"
)]

use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn};
use ll_gen::recipe::{
    Wood, aligned_piece, apollonian_piece, guilloche_piece, islamic_piece, mandala_piece,
    rosette_piece, sunflower_piece, voronoi_piece, vortex_piece,
};
use ll_model::issue::Severity;
use ll_model::project::{Assembly, Piece};

const STYLES: [&str; 20] = [
    "lace",
    "rosette",
    "vortex",
    "aligned",
    "islamic",
    "voronoi",
    "sunflower",
    "guilloche",
    "apollonian",
    "kumiko",
    "moire",
    "fractal",
    "opart",
    "doyle",
    "bokeh",
    "julia",
    "chladni",
    "ripple",
    "shape",
    "landscape",
];

fn piece(style: &str, layers: u32, diameter: i32, wood: Wood) -> Piece {
    let gap = 6_000;
    match style {
        "rosette" => rosette_piece(layers, diameter, gap, wood),
        "islamic" => islamic_piece(layers, diameter, gap, wood),
        "voronoi" => voronoi_piece(layers, diameter, gap, wood),
        "sunflower" => sunflower_piece(layers, diameter, gap, wood),
        "guilloche" => guilloche_piece(layers, diameter, gap, wood),
        "apollonian" => apollonian_piece(layers, diameter, gap, wood),
        "opart" => ll_gen::recipe::opart_piece(diameter, gap, wood),
        "doyle" => ll_gen::recipe::doyle_piece(layers, diameter, gap, wood),
        "bokeh" => ll_gen::recipe::bokeh_piece(layers, diameter, gap, wood),
        "julia" => ll_gen::recipe::julia_piece(layers, diameter, gap, wood, "rabbit")
            .expect("the rabbit plans at every size"),
        "chladni" => ll_gen::recipe::chladni_piece(layers, diameter, gap, wood),
        "ripple" => ll_gen::recipe::ripple_piece(layers, diameter, gap, wood, 6),
        "shape" => ll_gen::recipe::shape_piece(layers, diameter, gap, wood, None),
        // A seed per size and depth, so the matrix sees many skylines.
        "landscape" => ll_gen::recipe::landscape_piece(
            layers,
            diameter,
            0,
            gap,
            wood,
            ll_gen::recipe::Scene {
                faceted: layers.is_multiple_of(2),
                sun: true,
                trees: true,
                seed: u64::from(layers) * 1_000 + u64::try_from(diameter).unwrap_or(0),
            },
        ),
        "fractal" => ll_gen::recipe::fractal_piece(
            layers,
            diameter,
            gap,
            wood,
            ll_gen::fractal::Kind::Carpet,
        ),
        "moire" => {
            ll_gen::recipe::moire_piece(layers, diameter, gap, wood, ll_gen::moire::Form::Lines)
        }
        "kumiko" => ll_gen::recipe::kumiko_piece(
            layers,
            diameter,
            gap,
            wood,
            ll_gen::kumiko::Pattern::Asanoha,
        ),
        "vortex" => vortex_piece(layers, diameter, gap, wood),
        "aligned" => {
            let mut p = aligned_piece(layers, diameter, gap, wood);
            p.assembly = Assembly::Glued;
            p
        }
        _ => mandala_piece(layers, diameter, gap, wood),
    }
}

/// Problems (Hard or Advisory) for one combination, in words.
fn problems(material: &str, style: &str, layers: u32, diameter: i32) -> Vec<String> {
    let b = ll_export::builtins::builtins().expect("built-in profiles");
    let m = b.material(material).expect("material");
    let wood = Wood::of(m.min_width.get(), m.min_gap.get(), m.grain_factor_milli);
    let p = piece(style, layers, diameter, wood);
    let e = Evaluator::new(1 << 30)
        .evaluate(&p, &ProfilesIn::new(m, 3_000), Lod::Full)
        .expect("evaluates");
    e.issues
        .iter()
        .filter(|i| i.finding.code.severity() != Severity::Info)
        .map(|i| {
            format!(
                "{material} {style} {layers}×{} mm: layer {} {:?} at {:?}",
                diameter / 1_000,
                i.index + 1,
                i.finding.code,
                i.finding.at
            )
        })
        .collect()
}

/// Worker threads for the matrix: one fewer than the cores (at least one),
/// at most three. Each evaluation holds its own cache, so more threads cost
/// memory as well as speed.
fn threads() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get().saturating_sub(1))
        .clamp(1, 3)
}

fn run(materials: &[&str], sizes: &[i32], layers: &[u32]) {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut jobs = Vec::new();
    for &m in materials {
        for s in STYLES {
            for &d in sizes {
                for &n in layers {
                    jobs.push((m, s, n, d));
                }
            }
        }
    }
    // Every combination is checked exactly once; the threads only share the
    // queue. Results are put back in job order so the report reads the same
    // as a one-thread run.
    let next = AtomicUsize::new(0);
    let found: Mutex<Vec<(usize, Vec<String>)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads().min(jobs.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(m, s, n, d)) = jobs.get(i) else {
                        break;
                    };
                    let p = problems(m, s, n, d);
                    if !p.is_empty() {
                        found.lock().expect("no worker panicked").push((i, p));
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no worker panicked");
    found.sort_by_key(|(i, _)| *i);
    let bad: Vec<String> = found.into_iter().flat_map(|(_, p)| p).collect();
    assert!(
        bad.is_empty(),
        "{} problem(s):\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// Landscape scenes, round and rectangular, organic and faceted, on every
/// acceptance wood, two seeds each: clean.
#[test]
fn landscape_scenes_are_clean() {
    let b = ll_export::builtins::builtins().expect("built-in profiles");
    let mut jobs = Vec::new();
    for material in [
        "ply-3mm-20w",
        "basswood-3mm-20w",
        "walnut-3mm-20w",
        "oak-3mm-20w",
    ] {
        for (k, (layers, w, h)) in [
            (3, 160_000, 0),
            (5, 240_000, 180_000),
            (7, 280_000, 0),
            (4, 200_000, 260_000),
            (6, 300_000, 200_000),
        ]
        .into_iter()
        .enumerate()
        {
            for seed in 0..2_u64 {
                jobs.push((material, k, layers, w, h, seed));
            }
        }
    }
    let found = std::sync::Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads() {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&(material, k, layers, w, h, seed)) = jobs.get(i) else {
                        break;
                    };
                    let m = b.material(material).expect("material");
                    let wood = Wood::of(m.min_width.get(), m.min_gap.get(), m.grain_factor_milli);
                    let p = ll_gen::recipe::landscape_piece(
                        layers,
                        w,
                        h,
                        6_000,
                        wood,
                        ll_gen::recipe::Scene {
                            faceted: k % 2 == 1,
                            sun: seed % 2 == 0,
                            trees: true,
                            seed,
                        },
                    );
                    let e = Evaluator::new(1 << 30)
                        .evaluate(&p, &ProfilesIn::new(m, 3_000), Lod::Full)
                        .expect("evaluates");
                    let bad: Vec<String> = e
                        .issues
                        .iter()
                        .filter(|i| i.finding.code.severity() != Severity::Info)
                        .map(|i| format!("{material} {layers} layers {w}×{h} seed {seed}: layer {} {:?} at {:?}", i.index + 1, i.finding.code, i.finding.at))
                        .collect();
                    found.lock().expect("no worker panicked").extend(bad);
                }
            });
        }
    });
    let found = found.into_inner().expect("no worker panicked");
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn quick_set_is_clean() {
    run(&["ply-3mm-20w"], &[120_000, 195_000, 260_000], &[3]);
    run(&["walnut-3mm-20w"], &[120_000], &[3]);
}

fn full(material: &str) {
    let sizes: Vec<i32> = (120..=290).step_by(10).map(|d| d * 1_000).collect();
    run(&[material], &sizes, &[2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
#[ignore = "full matrix: minutes; run with --ignored"]
fn full_matrix_ply() {
    full("ply-3mm-20w");
}

#[test]
#[ignore = "full matrix: minutes; run with --ignored"]
fn full_matrix_basswood() {
    full("basswood-3mm-20w");
}

#[test]
#[ignore = "full matrix: minutes; run with --ignored"]
fn full_matrix_walnut() {
    full("walnut-3mm-20w");
}

#[test]
#[ignore = "full matrix: minutes; run with --ignored"]
fn full_matrix_oak() {
    full("oak-3mm-20w");
}
