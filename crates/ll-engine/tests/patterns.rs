//! Every pattern the app offers for a layer (`ll_gen::words::GROUPS`), as it
//! comes when it's picked, and every style a new piece can have
//! (`ll_gen::style::Style`), in layers: on a round piece, a rectangle and a
//! drawn shape. It must draw something, and nothing may be too thin, too
//! narrow or loose; and a piece must hang by one hole through all its layers.

#![expect(
    clippy::expect_used,
    reason = "test setup: the recipes and the evaluation must exist"
)]

use ll_core::flatten::flatten;
use ll_core::geom::Point;
use ll_core::ops::{Bool, boolean, clip_lines, total_area2};
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluation, Evaluator, ProfilesIn};
use ll_gen::recipe::Wood;
use ll_gen::style::Style;
use ll_model::edit::{Applied, Edit, apply};
use ll_model::issue::Severity;
use ll_model::profiles::LaserSoftware;
use ll_model::project::{JobSetup, Piece, Project};
use ll_model::recipe::{Recipe, Shape};
use ll_model::units::Um;
use std::collections::BTreeMap;
use std::sync::Arc;

fn mm(v: i64) -> Um {
    Um::new_checked(v * 1_000).expect("a size in range")
}

/// A recipe for `style` in `layers` layers: round, a rectangle, or a drawn
/// shape (an egg with two dents in it).
fn recipe(kind: &str, style: &str, layers: u32) -> Recipe {
    let mut r = Recipe::new(style, layers, mm(200));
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
    r
}

/// One layer of lace.
fn piece(kind: &str) -> Piece {
    let r = recipe(kind, "lace", 3);
    let mut piece = ll_gen::style::make(&r, Wood::PLY).expect("lace is made in every shape");
    piece.layers.truncate(2);
    piece.layers.remove(0);
    piece
}

fn project(piece: Piece) -> Arc<Project> {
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
    let what = format!("{kind} {family}");
    let e = evaluated(&made.piece);
    let mut out = faults(&what, &e);
    let open = open(&made.piece, &e, 0);
    if (open >= 40) == (family == "solid") {
        out.push(format!("{what}: {open} thousandths of it are open"));
    }
    out
}

fn evaluated(piece: &Piece) -> Evaluation {
    let b = ll_export::builtins::builtins().expect("built-in profiles");
    let ply = b.material("ply-3mm-20w").expect("the default wood");
    Evaluator::new(1 << 28)
        .evaluate(piece, &ProfilesIn::new(ply, 3_000), Lod::Full)
        .expect("evaluates")
}

/// All that would stop a piece from being cut as it is.
fn faults(what: &str, e: &Evaluation) -> Vec<String> {
    let found = e
        .issues
        .iter()
        .filter(|i| i.finding.code.severity() != Severity::Info)
        .map(|i| {
            let (layer, f) = (i.index + 1, &i.finding);
            format!("{what}: layer {layer} {:?} at {:?}", f.code, f.at)
        });
    let failed = e.layers.iter().enumerate().flat_map(|(k, l)| {
        let failures = &l.geom.layer().failures;
        failures
            .iter()
            .map(move |w| format!("{what}: layer {}: {w}", k + 1))
    });
    found.chain(failed).collect()
}

/// How much of layer `k` is open, in thousandths: a hang hole alone is under
/// one.
fn open(piece: &Piece, e: &Evaluation, k: usize) -> i64 {
    let whole = ll_engine::scene::outline_shape(piece).expect("an outline");
    let whole = total_area2(&whole);
    (whole - total_area2(&e.layers[k].geom.layer().material)) * 1_000 / whole
}

/// The middles of layer `k`'s holes as small as a hang hole, from the top.
fn small_holes(e: &Evaluation, k: usize) -> Vec<Point> {
    let shapes = &e.layers[k].geom.layer().material;
    let mut holes: Vec<Point> = shapes
        .iter()
        .flat_map(|s| s.iter().skip(1))
        .filter_map(|ring| {
            let (x, y) = (ring.iter().map(|p| p.x), ring.iter().map(|p| p.y));
            let (x0, x1) = (x.clone().min()?, x.max()?);
            let (y0, y1) = (y.clone().min()?, y.max()?);
            ((x1 - x0).max(y1 - y0) < 6_000).then(|| Point::new((x0 + x1) / 2, (y0 + y1) / 2))
        })
        .collect();
    holes.sort_by_key(|p| p.y);
    holes
}

/// What's wrong with `style` as it comes, three layers of it.
fn style_problems(kind: &str, style: Style) -> Vec<String> {
    let what = format!("{kind} {}", style.id());
    let mut r = recipe(kind, style.id(), 3);
    if style == Style::Photo {
        r.photo = Some(ll_gen::photo::sample_portrait().encode().into());
    }
    let piece = ll_gen::style::make(&r, Wood::PLY).expect("every style is made in every shape");
    let e = evaluated(&piece);
    let mut out = faults(&what, &e);
    let front = piece.layers.len() - 1;
    let open = open(&piece, &e, front);
    if open < 40 {
        out.push(format!("{what}: {open} thousandths of its front are open"));
    }
    // The nail goes through every layer.
    let hang = small_holes(&e, 0).first().copied();
    for k in 0..=front {
        let through = |h: Point| small_holes(&e, k).iter().any(|p| p.dist2(h) < 100 * 100);
        if !hang.is_some_and(through) {
            out.push(format!("{what}: layer {} has no hang hole", k + 1));
        }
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

/// Runs `check` on every job, `threads` at a time, and fails with all it
/// found.
fn none_wrong<J: Sync>(threads: usize, jobs: &[J], check: impl Fn(&J) -> Vec<String> + Sync) {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(j) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let bad = check(j);
                    found.lock().expect("no worker panicked").extend(bad);
                }
            });
        }
    });
    let mut found = found.into_inner().expect("no worker panicked");
    found.sort();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Fractals and Doyle spirals are bowls you look down into: every hole lies
/// inside one of the layer in front, however many layers there are.
#[test]
fn stepped_styles_step_down() {
    let jobs: Vec<(Style, u32)> = [Style::Fractal, Style::Doyle]
        .into_iter()
        .flat_map(|s| s.layers().map(move |n| (s, n)))
        .collect();
    none_wrong(1, &jobs, |(style, n)| {
        let r = recipe("round", style.id(), *n);
        let e = evaluated(&ll_gen::style::make(&r, Wood::PLY).expect("made"));
        let wood = |k: usize| &e.layers[k].geom.layer().material;
        let mut out = Vec::new();
        for k in 1..e.layers.len() {
            let what = format!("{} in {n} layers: layer {k}", style.id());
            let over = boolean(wood(k), wood(k - 1), Bool::Difference).expect("in range");
            let over = total_area2(&over) / 2;
            if over > 1_000_000 {
                out.push(format!("{what} is cut back by {over} µm² under the next"));
            }
            // And a step to see all round: a good deal more wood than that.
            let more = (total_area2(wood(k - 1)) - total_area2(wood(k))) / 2;
            if more < 100_000_000 {
                out.push(format!("{what} shows only {more} µm² more than the next"));
            }
        }
        out
    });
}

/// What a pattern scores or engraves is there on a drawn shape too (a knot's
/// overs and unders, a texture), all of it on the wood and nothing outside.
#[test]
fn marks_are_made_on_drawn_shapes() {
    for (style, texture) in [("knot", None), ("lace", Some("hatch"))] {
        let marks = |kind: &str| {
            let mut r = recipe(kind, style, 3);
            r.texture = texture.map(Into::into);
            let e = evaluated(&ll_gen::style::make(&r, Wood::PLY).expect("made"));
            let mut marked = 0;
            for (k, l) in e.layers.iter().enumerate() {
                let l = l.geom.layer();
                let what = format!("{kind} {style}, layer {}", k + 1);
                let lines: Vec<Vec<Point>> = l.score.iter().map(|c| flatten(c, 10)).collect();
                let on = clip_lines(&lines, &l.material).expect("in range");
                let (on, all) = (length(&on), length(&lines));
                assert!(on >= all - 1.0, "{what}: {on} of {all} µm scored on wood");
                let off = boolean(&l.engrave, &l.material, Bool::Difference).expect("in range");
                assert_eq!(total_area2(&off), 0, "{what} is engraved beside the wood");
                marked += usize::from(!lines.is_empty() || !l.engrave.is_empty());
            }
            marked
        };
        assert!(
            marks("round") > 0,
            "a round {style} has no marks to compare with"
        );
        assert!(marks("drawn") > 0, "the marks of a drawn {style} are gone");
    }
}

/// How long all the lines are, µm.
fn length(lines: &[Vec<Point>]) -> f64 {
    let side = |w: &[Point]| libm::hypot(f64::from(w[1].x - w[0].x), f64::from(w[1].y - w[0].y));
    lines.iter().flat_map(|l| l.windows(2)).map(side).sum()
}

#[test]
fn every_pattern_works_as_it_comes() {
    none_wrong(2, &every(), |(k, f)| problems(k, &project(piece(k)), f));
}

#[test]
fn every_style_works_on_a_round_piece() {
    none_wrong(1, &Style::ALL, |s| style_problems("round", *s));
}

#[test]
fn every_style_works_on_a_rectangle() {
    none_wrong(1, &Style::ALL, |s| style_problems("rectangle", *s));
}

#[test]
fn every_style_works_in_a_drawn_shape() {
    none_wrong(1, &Style::ALL, |s| style_problems("drawn", *s));
}
