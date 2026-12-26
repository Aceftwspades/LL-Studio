//! Acceptance suite (PLAN §13.1): every mandala style, at sizes across the
//! range, on the built-in acceptance materials, must evaluate with **no Hard
//! issues and no Advisory notes** (Info, such as cells too small to cut, is
//! fine). The quick set runs with every test run; the full matrix
//! (`cargo test -p ll-engine --test acceptance -- --ignored`) takes minutes.

#![expect(
    clippy::expect_used,
    reason = "test setup: built-ins and the evaluation must exist"
)]

use ll_core::hold::{Holding, weak};
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn};
use ll_engine::streetmap::Drawn;
use ll_gen::landscape::Growth;
use ll_gen::recipe::{
    Wood, aligned_piece, apollonian_piece, guilloche_piece, islamic_piece, mandala_piece,
    rosette_piece, sunflower_piece, voronoi_piece, vortex_piece,
};
use ll_model::geo::{Line, Road, Shore, Water};
use ll_model::issue::{IssueCode, Severity};
use ll_model::project::{Assembly, Piece};

const STYLES: [&str; 34] = [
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
    "maze",
    "quasicrystal",
    "reaction",
    "lsystem",
    "knot",
    "tracery",
    "deco",
    "hyperbolic",
    "growth",
    "isohedral",
    "regionfill",
    "kolam",
    "topo",
    "photo",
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
        "maze" => ll_gen::recipe::maze_piece(layers, diameter, gap, wood),
        "quasicrystal" => ll_gen::recipe::multigrid_piece(layers, diameter, gap, wood),
        "knot" => ll_gen::recipe::knot_piece(layers, diameter, gap, wood),
        "tracery" => ll_gen::recipe::tracery_piece(layers, diameter, gap, wood),
        "deco" => ll_gen::recipe::deco_piece(layers, diameter, gap, wood),
        "hyperbolic" => ll_gen::recipe::hyperbolic_piece(layers, diameter, gap, wood),
        "isohedral" => ll_gen::recipe::isohedral_piece(layers, diameter, gap, wood),
        "regionfill" => ll_gen::recipe::regionfill_piece(layers, diameter, gap, wood),
        "kolam" => ll_gen::recipe::kolam_piece(layers, diameter, gap, wood),
        "topo" => ll_gen::recipe::topo_piece(layers, diameter, gap, wood),
        "photo" => ll_gen::recipe::photo_piece(
            layers,
            ll_model::project::Outline::Circle {
                diameter: ll_model::units::Um::new_checked(i64::from(diameter))
                    .expect("a size in range"),
            },
            gap,
            wood,
            &ll_gen::photo::sample_portrait(),
        ),
        "growth" => ll_gen::recipe::growth_piece(layers, diameter, gap, wood),
        "lsystem" => ll_gen::recipe::lsystem_piece(
            layers,
            diameter,
            gap,
            wood,
            ll_gen::lsystem::Preset::ALL[(layers as usize) % 3],
        ),
        "reaction" => ll_gen::recipe::reaction_piece(
            layers,
            diameter,
            gap,
            wood,
            ll_gen::reaction::Preset::ALL[(layers as usize) % 3],
        ),
        // A seed per size and depth, so the matrix sees many skylines, and
        // every sky.
        "landscape" => ll_gen::recipe::landscape_piece(
            layers,
            diameter,
            0,
            gap,
            wood,
            ll_gen::recipe::Scene {
                faceted: layers.is_multiple_of(2),
                sky: ll_gen::recipe::Sky::ALL
                    [(layers as usize + usize::try_from(diameter / 10_000).unwrap_or(0)) % 4],
                lit: diameter / 40_000 % 2 == 1,
                trees: Some(
                    Growth::ALL[(2 * layers as usize
                        + usize::try_from(diameter / 10_000).unwrap_or(0))
                        % 6]
                    .1,
                ),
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
        .evaluate(&p, ProfilesIn::new(m, 3_000), Lod::Full)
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
    run_styles(materials, &STYLES, sizes, layers);
}

fn run_styles(materials: &[&str], styles: &[&str], sizes: &[i32], layers: &[u32]) {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut jobs = Vec::new();
    for &m in materials {
        for &s in styles {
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
/// acceptance wood, with every sky, by day and lit from behind: clean.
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
            for (seed, sky) in (0..).zip(ll_gen::recipe::Sky::ALL) {
                jobs.push((material, k, layers, w, h, (seed, sky)));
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
                    let Some(&(material, k, layers, w, h, (seed, sky))) = jobs.get(i) else {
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
                            sky,
                            lit: (k as u64 + seed) % 2 == 1,
                            trees: Some(
                                Growth::ALL[(k + usize::try_from(seed).unwrap_or(0)) % 6].1,
                            ),
                            seed,
                        },
                    );
                    let e = Evaluator::new(1 << 30)
                        .evaluate(&p, ProfilesIn::new(m, 3_000), Lod::Full)
                        .expect("evaluates");
                    let bad: Vec<String> = e
                        .issues
                        .iter()
                        .filter(|i| i.finding.code.severity() != Severity::Info)
                        .map(|i| format!("{material} {layers} layers {w}×{h} {sky:?} seed {seed}: layer {} {:?} at {:?}", i.index + 1, i.finding.code, i.finding.at))
                        .collect();
                    found.lock().expect("no worker panicked").extend(bad);
                }
            });
        }
    });
    let found = found.into_inner().expect("no worker panicked");
    assert!(found.is_empty(), "{found:#?}");
}

/// An organic town round (51.5, 0): `n` seeded wandering streets in a
/// square `half_m` metres each way, a few main roads, a railway and a motorway, all
/// meeting at any angle.
fn organic_town(seed: u64, n: u32, half_m: f64) -> Vec<(Road, Line)> {
    let (lat0, lon0) = (51.5_f64, 0.0_f64);
    let m_lat = 1.0 / 110_574.0;
    let m_lon = 1.0 / (111_320.0 * libm::cos(lat0.to_radians()));
    let mut rng = ll_model::rng::Rng::new(seed);
    let mut roads = Vec::new();
    for k in 0..n + 4 {
        let rank = match k {
            0 => Road::Major,
            1..=3 => Road::Main,
            4 => Road::Rail,
            _ => Road::Street,
        };
        let (mut x, mut y) = (
            rng.range_f64(-half_m, half_m),
            rng.range_f64(-half_m, half_m),
        );
        let mut a = rng.range_f64(0.0, core::f64::consts::TAU);
        let steps = if rank == Road::Street { 12 } else { 40 };
        // A railway turns gently.
        let turn = if rank == Road::Rail { 0.1 } else { 0.35 };
        let mut line = Vec::new();
        for _ in 0..steps {
            line.push((lat0 - y * m_lat, lon0 + x * m_lon));
            a += rng.range_f64(-turn, turn);
            x += 60.0 * libm::cos(a);
            y += 60.0 * libm::sin(a);
        }
        roads.push((rank, line));
    }
    roads
}

/// A place `x` metres east and `y` south of (51.5, 0).
fn metres(x: f64, y: f64) -> (f64, f64) {
    let (lat0, lon0) = (51.5_f64, 0.0_f64);
    let m_lon = 111_320.0 * libm::cos(lat0.to_radians());
    (lat0 - y / 110_574.0, lon0 + x / m_lon)
}

/// How a map round (51.5, 0) is cut: its window (`h` 0 for a round one), the
/// metres it reaches each way, and its layers.
#[derive(Clone, Copy, Debug)]
struct Cut {
    w: i32,
    h: i32,
    radius_m: f64,
    layers: u32,
}

/// The wood a map is made for, and what it asks of a map.
fn mapped(
    material: &str,
    cut: Cut,
) -> (
    ll_model::profiles::MaterialProfile,
    ll_engine::streetmap::Map,
) {
    let b = ll_export::builtins::builtins().expect("built-in profiles");
    let m = b.material(material).expect("material").clone();
    let wood = Wood::of(m.min_width.get(), m.min_gap.get(), m.grain_factor_milli);
    let map = ll_engine::streetmap::Map {
        w: cut.w,
        h: cut.h,
        rim: ll_engine::byo::BORDER,
        centre: metres(0.0, 0.0),
        radius_m: cut.radius_m,
        layers: cut.layers,
        wall: wood.wall,
        min_gap: wood.min_gap,
        grain: ll_gen::family::Grain {
            min_width: m.min_width.get(),
            milli: m.grain_factor_milli,
            along_x: true,
        },
    };
    (m, map)
}

/// A map of `roads` and `water` for `material`.
fn map_of(material: &str, roads: &[(Road, Line)], water: &Water, cut: Cut) -> Drawn {
    let (_, map) = mapped(material, cut);
    ll_engine::streetmap::layers(roads, water, &map).expect("a map")
}

/// What the checks find wrong with the map `drawn` in `material`, `bridge`d,
/// and any layer that hardly shows. But a road that ends half a map from
/// anything hangs too far however wide it is: that's told of, and it's as
/// wide as it gets.
fn faults_of_a_map(
    material: &str,
    drawn: &Drawn,
    cut: Cut,
    bridge: ll_engine::byo::Bridge,
) -> Vec<String> {
    let (m, map) = mapped(material, cut);
    let gap = ll_model::units::Um::new_checked(6_000).expect("6 mm");
    let opts = ll_engine::byo::Opts {
        frame: ll_engine::byo::Frame::Border,
        bridge,
        across: None,
    };
    let made = ll_engine::byo::piece(&drawn.layers, Assembly::Spaced { gap }, opts);
    let piece = made.expect("a piece").piece;
    let e = Evaluator::new(1 << 30)
        .evaluate(&piece, ProfilesIn::new(&m, 3_000), Lod::Full)
        .expect("evaluates");
    let holding = Holding {
        wall: f64::from(map.wall),
        least: f64::from(m.min_width.get()),
        grain_milli: m.grain_factor_milli,
        along_x: true,
    };
    let widest = |i: &ll_engine::pipeline::LayerIssue| {
        let written = &e.layers[i.index].written.written().material;
        i.finding.code == IssueCode::ThinBridge
            && weak(written, &holding)
                .iter()
                .all(|h| h.width > 2.3 * f64::from(map.wall))
    };
    e.issues
        .iter()
        .filter(|i| !widest(i))
        .map(|i| {
            let (layer, code, at) = (i.index + 1, i.finding.code, i.finding.at);
            format!("{material} {cut:?}, bars {bridge:?}: layer {layer} {code:?} at {at:?}")
        })
        .collect()
}

/// Street maps from an organic town, on every acceptance wood, round and
/// rectangular, 3 and 4 layers: clean.
#[test]
fn street_maps_are_clean() {
    let mut found = Vec::new();
    for material in [
        "ply-3mm-20w",
        "basswood-3mm-20w",
        "walnut-3mm-20w",
        "oak-3mm-20w",
    ] {
        for (seed, (w, h, layers)) in [(1, (200_000, 0, 3)), (2, (260_000, 180_000, 4))] {
            let roads = organic_town(seed, 45, 900.0);
            // A river right across the window and a lake: the plate is cut in
            // two and tied back by the bridger.
            let lake = (0..24).map(|k| {
                let a = core::f64::consts::TAU * f64::from(k) / 24.0;
                metres(250.0 + 120.0 * libm::cos(a), -300.0 + 90.0 * libm::sin(a))
            });
            let river = (0..20).map(|k| {
                let x = -1_000.0 + 100.0 * f64::from(k);
                metres(x, 150.0 + 80.0 * libm::sin(x / 300.0))
            });
            let water = Water {
                areas: vec![vec![
                    lake.chain(std::iter::once(metres(370.0, -300.0))).collect(),
                ]],
                rivers: vec![river.collect()],
                ..Water::default()
            };
            let cut = Cut {
                w,
                h,
                radius_m: 700.0,
                layers,
            };
            // As a map is made, and with bars among its roads as well, as a
            // drawing of one's own may ask for them.
            let drawn = map_of(material, &roads, &water, cut);
            for bridge in [ll_engine::byo::Bridge::Back, ll_engine::byo::Bridge::All] {
                found.extend(faults_of_a_map(material, &drawn, cut, bridge));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// A ring round (`x`, `y`), `r` metres from it give or take a fifth, with
/// what's inside on its left.
fn ragged(rng: &mut ll_model::rng::Rng, (x, y): (f64, f64), r: f64) -> Vec<(f64, f64)> {
    let mut ring: Vec<(f64, f64)> = (0..36)
        .map(|k| {
            let a = -core::f64::consts::TAU * f64::from(k) / 36.0;
            let r = r * rng.range_f64(0.8, 1.2);
            (x + r * libm::cos(a), y + r * libm::sin(a))
        })
        .collect();
    ring.push(ring[0]);
    ring
}

fn placed(line: &[(f64, f64)]) -> Line {
    line.iter().map(|&(x, y)| metres(x, y)).collect()
}

/// How much of a map's window is open in its back plate, in hundredths.
fn open_water(drawn: &Drawn, cut: Cut) -> f64 {
    let ring = |r: &Vec<(i32, i32)>| {
        let place = |&(x, y): &(i32, i32)| ll_core::geom::Point::new(x, y);
        r.iter().map(place).collect()
    };
    let plate: Vec<Vec<ll_core::geom::Point>> = drawn.layers[0].1.iter().map(ring).collect();
    let wood = ll_core::ops::total_area2(&ll_core::ops::even_odd(&plate).expect("a plate"));
    let half = |s: i32| f64::from(s) / 2_000.0;
    let area = |by: f64| match cut.h {
        0 => core::f64::consts::PI * (half(cut.w) - by) * (half(cut.w) - by),
        h => 4.0 * (half(cut.w) - by) * (half(h) - by),
    };
    #[expect(clippy::cast_precision_loss, reason = "mm² of a piece")]
    let wood = wood as f64 / 2e6;
    100.0 * (area(0.0) - wood) / area(f64::from(ll_engine::byo::BORDER) / 1_000.0)
}

/// Towns by the sea, with a ragged coast, moles, islands with and without
/// roads, a lake with an island and a canal, on every acceptance wood: the
/// water is there, and all of it cuts clean.
#[test]
fn street_maps_by_the_sea_are_clean() {
    let woods = [
        "ply-3mm-20w",
        "basswood-3mm-20w",
        "walnut-3mm-20w",
        "oak-3mm-20w",
    ];
    let one = |material: &str, seed: u64| -> Vec<String> {
        let mut rng = ll_model::rng::Rng::new(seed);
        // The coast, from west to east, the sea in the south of it. Now and
        // then a mole runs out into it.
        let mut coast = Vec::new();
        let mut y = 250.0;
        for k in 0..100 {
            let x = -2_000.0 + 40.0 * f64::from(k);
            y = (y + rng.range_f64(-50.0, 50.0)).clamp(150.0, 350.0);
            coast.push((x, y));
            if k % 9 == 4 {
                let out = y + rng.range_f64(100.0, 300.0);
                coast.extend([(x, out), (x + 25.0, out)]);
            }
        }
        let mut sided = vec![placed(&coast)];
        for (at, r) in [((-300.0, 480.0), 70.0), ((150.0, 560.0), 25.0)] {
            sided.push(placed(&ragged(&mut rng, at, r)));
        }
        let lake = ragged(&mut rng, (-200.0, -300.0), 170.0);
        let island = ragged(&mut rng, (-200.0, -300.0), 60.0);
        let canal = [
            (400.0, -2_000.0),
            (350.0, -100.0),
            (250.0, 0.0),
            (250.0, 400.0),
        ];
        let water = Water {
            areas: vec![vec![placed(&lake), placed(&island)]],
            shores: vec![Shore {
                sided,
                open: Vec::new(),
            }],
            rivers: vec![placed(&canal)],
        };
        let sea = Cut {
            w: 260_000,
            h: if seed.is_multiple_of(2) { 0 } else { 200_000 },
            radius_m: 600.0,
            layers: 4,
        };
        // An island in the middle, with a town of its own, not joined to
        // anything.
        let coast = ragged(&mut rng, (0.0, 0.0), 400.0);
        let mut town = organic_town(seed, 60, 500.0);
        for (_, line) in &mut town {
            let near = |p: &(f64, f64)| {
                let (o, e) = (metres(0.0, 0.0), metres(0.0, 270.0));
                let k = libm::cos(o.0.to_radians());
                libm::hypot(p.0 - o.0, (p.1 - o.1) * k) < (e.0 - o.0).abs()
            };
            *line = line.iter().copied().take_while(near).collect();
        }
        town.retain(|(_, line)| line.len() > 1);
        let around = Water {
            shores: vec![Shore {
                sided: vec![placed(&coast)],
                open: Vec::new(),
            }],
            ..Water::default()
        };
        let mut found = Vec::new();
        for (roads, water, cut, open) in [
            (organic_town(seed, 45, 900.0), &water, sea, 15.0..50.0),
            (town, &around, Cut { layers: 3, ..sea }, 40.0..75.0),
        ] {
            let drawn = map_of(material, &roads, water, cut);
            let there = open_water(&drawn, cut);
            if !open.contains(&there) {
                found.push(format!("{material} {cut:?}: {there:.0} % water"));
            }
            found.extend(faults_of_a_map(material, &drawn, cut, drawn.bridge));
        }
        found
    };
    let found = std::thread::scope(|scope| {
        let each = woods.map(|m| scope.spawn(move || [one(m, 3), one(m, 4)].concat()));
        each.map(|t| t.join().expect("no worker panicked")).concat()
    });
    assert_eq!(found, Vec::<String>::new());
}

/// Two towns where blocks nearly meet. Filling the gaps too narrow to cut
/// used to leave a sliver of road between two of them, a fifth of a
/// millimetre thick (as in the middle of Monaco).
#[test]
fn a_sliver_between_two_blocks_becomes_a_road() {
    let none = Water::default();
    let mut found = Vec::new();
    for (seed, half_m, (w, h, layers)) in [
        (8, 700.0, (220_000, 0, 4)),
        (13, 800.0, (200_000, 170_000, 3)),
    ] {
        let cut = Cut {
            w,
            h,
            radius_m: 800.0,
            layers,
        };
        let drawn = map_of("ply-3mm-20w", &organic_town(seed, 75, half_m), &none, cut);
        found.extend(faults_of_a_map("ply-3mm-20w", &drawn, cut, drawn.bridge));
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn quick_set_is_clean() {
    run(&["ply-3mm-20w"], &[120_000, 195_000, 260_000], &[3]);
    run(&["walnut-3mm-20w"], &[120_000], &[3]);
}

/// Three stacks the whole matrix found a part on that hung by too little,
/// each in its own way: by a narrow crossing in the pattern itself, by one
/// bar where rounding had let it loose, and by one bar because everything
/// else was too far off for another.
#[test]
fn what_hung_by_too_little_is_held() {
    let pieces = [
        ("chladni", 7, 250_000),
        ("reaction", 9, 260_000),
        ("photo", 7, 290_000),
    ];
    let found = std::thread::scope(|scope| {
        let each = pieces.map(|(style, layers, size)| {
            scope.spawn(move || problems("ply-3mm-20w", style, layers, size))
        });
        each.map(|t| t.join().expect("no worker panicked")).concat()
    });
    assert_eq!(found, Vec::<String>::new());
}

/// Every size of maze: its passages are full of small rounded corners, which
/// the check on narrow gaps once took for one gap at one size only (230 mm).
#[test]
fn mazes_of_every_size_are_clean() {
    let sizes: Vec<i32> = (120..=290).step_by(10).map(|d| d * 1_000).collect();
    run_styles(&["ply-3mm-20w"], &["maze"], &sizes, &[2]);
}

fn full(material: &str) {
    full_styles(material, &STYLES);
}

fn full_styles(material: &str, styles: &[&str]) {
    let sizes: Vec<i32> = (120..=290).step_by(10).map(|d| d * 1_000).collect();
    run_styles(&[material], styles, &sizes, &[2, 3, 4, 5, 6, 7, 8, 9]);
}

/// The ply matrix in two halves, each short enough to run on its own
/// (together they are `full_matrix_ply`).
const HALF: usize = STYLES.len() / 2;

#[test]
#[ignore = "half the ply matrix: run with --ignored"]
fn full_matrix_ply_first_half() {
    full_styles("ply-3mm-20w", &STYLES[..HALF]);
}

#[test]
#[ignore = "half the ply matrix: run with --ignored"]
fn full_matrix_ply_second_half() {
    full_styles("ply-3mm-20w", &STYLES[HALF..]);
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
