//! Every pattern the app offers for a layer (`ll_gen::words::GROUPS`), as it
//! comes when it's picked: at its defaults, on a round piece, a rectangle and
//! a drawn shape. It must draw something, and nothing may be too thin, too
//! narrow or loose.

#![expect(
    clippy::expect_used,
    reason = "test setup: the recipes and the evaluation must exist"
)]

use ll_core::ops::total_area2;
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn};
use ll_gen::recipe::Wood;
use ll_model::edit::{Applied, Edit, apply};
use ll_model::issue::Severity;
use ll_model::profiles::LaserSoftware;
use ll_model::project::{JobSetup, Project};
use ll_model::recipe::{Recipe, Shape};
use ll_model::units::Um;
use std::collections::BTreeMap;
use std::sync::Arc;

fn mm(v: i64) -> Um {
    Um::new_checked(v * 1_000).expect("a size in range")
}

/// One layer of lace: round, a rectangle, or a drawn shape (an egg with two
/// dents in it).
fn piece(kind: &str) -> ll_model::project::Piece {
    let mut r = Recipe::new("lace", 3, mm(200));
    match kind {
        "rectangle" => r.rect = true,
        "drawn" => {
            let at = |k: i32| {
                let a = f64::from(k) * core::f64::consts::TAU / 72.0;
                let far = 100_000.0 - 14_000.0 * libm::cos(2.0 * a) - 9_000.0 * libm::sin(3.0 * a);
                #[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
                let v = |v: f64| libm::round(v * far) as i32;
                (v(libm::cos(a)), v(0.8 * libm::sin(a)))
            };
            r.shape = Some(Arc::new(Shape {
                points: (0..72).map(at).collect(),
                w: mm(200),
                h: mm(170),
                regions: Vec::new(),
                at: mm(200),
            }));
        }
        _ => {}
    }
    let mut piece = ll_gen::style::make(&r, Wood::PLY).expect("lace is made in every shape");
    piece.layers.truncate(2);
    piece.layers.remove(0);
    piece
}

fn project(piece: ll_model::project::Piece) -> Arc<Project> {
    Arc::new(Project {
        format: ll_model::format::FileKind::Project.current(),
        name: "Any pattern".into(),
        piece: Arc::new(piece),
        recipe: None,
        setup: Arc::new(JobSetup {
            machine: ll_export::builtins::DEFAULT_MACHINE.into(),
            stock_by_layer: BTreeMap::new(),
            laser_software: LaserSoftware::LightBurn,
        }),
    })
}

/// What's wrong with `family` picked for the layer of `base`.
fn problems(kind: &str, base: &Arc<Project>, family: &str) -> Vec<String> {
    let layer = &base.piece.layers[0];
    let edit = Edit::SetFamily {
        layer: layer.id,
        band: layer.bands[0].id,
        family: family.to_owned(),
    };
    let made = match apply(base, &edit).expect("the layer is there") {
        Applied::Changed(p) => p,
        Applied::NoOp => Arc::clone(base),
    };
    let b = ll_export::builtins::builtins().expect("built-in profiles");
    let ply = b.material("ply-3mm-20w").expect("the default wood");
    let e = Evaluator::new(1 << 28)
        .evaluate(&made.piece, &ProfilesIn::new(ply, 3_000), Lod::Full)
        .expect("evaluates");
    let mut out: Vec<String> = e
        .issues
        .iter()
        .filter(|i| i.finding.code.severity() != Severity::Info)
        .map(|i| {
            format!(
                "{kind} {family}: {:?} at {:?}",
                i.finding.code, i.finding.at
            )
        })
        .collect();
    // How much of the layer is open, in thousandths: its hang hole alone is
    // under one.
    let whole = ll_engine::scene::outline_shape(&made.piece).expect("an outline");
    let whole = total_area2(&whole);
    let open = (whole - total_area2(&e.layers[0].geom.layer().material)) * 1_000 / whole;
    if (open >= 40) == (family == "solid") {
        out.push(format!(
            "{kind} {family}: {open} thousandths of it are open"
        ));
    }
    out
}

/// The kinds of piece, each with every pattern: (kind, family) in order.
fn every() -> Vec<(&'static str, &'static str)> {
    let families = ll_gen::words::GROUPS.iter().flat_map(|(_, list)| *list);
    let families: Vec<&str> = families.map(|(f, _)| *f).collect();
    ["round", "rectangle", "drawn"]
        .into_iter()
        .flat_map(|k| families.iter().map(move |f| (k, *f)))
        .collect()
}

#[test]
fn every_pattern_works_as_it_comes() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let jobs = every();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while let Some((k, f)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let base = project(piece(k));
                    let bad = problems(k, &base, f);
                    found.lock().expect("no worker panicked").extend(bad);
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no worker panicked");
    found.sort();
    assert!(found.is_empty(), "{}", found.join("\n"));
}
