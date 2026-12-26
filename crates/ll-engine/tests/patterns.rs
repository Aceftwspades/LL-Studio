//! Every pattern the app offers for a layer (`ll_gen::words::GROUPS`), as it
//! comes when it's picked, and every style a new piece can have
//! (`ll_gen::style::Style`), in layers: on a round piece, a rectangle and a
//! drawn shape. It must draw something, and nothing may be too thin, too
//! narrow or loose; and a piece must hang by one hole through all its layers.
//! Then draws of each style's choices (`ll_gen::choice`), as Shuffle makes
//! them: a few with every test run, and many (`--ignored`) in every size, on
//! every wood.

#![expect(
    clippy::expect_used,
    reason = "test setup: the recipes and the evaluation must exist"
)]

use ll_core::flatten::flatten;
use ll_core::geom::Point;
use ll_core::ops::{Bool, boolean, clip_lines, total_area2};
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluation, Evaluator, ProfilesIn};
use ll_engine::stock::{Board, Stock, walls};
use ll_gen::choice::{self, Leap};
use ll_gen::recipe::Wood;
use ll_gen::style::Style;
use ll_model::edit::{Applied, Edit, apply};
use ll_model::issue::Severity;
use ll_model::profiles::LaserSoftware;
use ll_model::project::{JobSetup, Piece, Project};
use ll_model::recipe::{Recipe, Shape};
use ll_model::rng::Rng;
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
        made: None,
        setup: Arc::new(JobSetup {
            machine: ll_export::builtins::DEFAULT_MACHINE.into(),
            stock_by_layer: BTreeMap::new(),
            laser_software: LaserSoftware::LightBurn,
            wood: None,
            stain: None,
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
    evaluated_on("ply-3mm-20w", piece)
}

fn evaluated_on(material: &str, piece: &Piece) -> Evaluation {
    let b = ll_export::builtins::builtins().expect("built-in profiles");
    let wood = b.material(material).expect("a built-in wood");
    Evaluator::new(1 << 28)
        .evaluate(piece, ProfilesIn::new(wood, 3_000), Lod::Full)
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

/// No layer of a piece as LL Studio makes it hides behind those in front of
/// it: none gets the note that says so, with few layers or many.
#[test]
fn every_layer_of_every_style_shows() {
    let jobs: Vec<(Style, u32)> = Style::ALL
        .into_iter()
        .flat_map(|s| [3, 5, 7].map(|n| (s, n)))
        .filter(|(s, n)| s.layers().contains(n))
        .collect();
    none_wrong(3, &jobs, |&(style, n)| {
        let mut r = Recipe::new(style.id(), n, mm(260));
        if style == Style::Photo {
            r.photo = Some(ll_gen::photo::sample_portrait().encode().into());
        }
        let piece = ll_gen::style::make(&r, ll_gen::recipe::Wood::PLY).expect("it's made");
        let e = evaluated(&piece);
        let hidden = e
            .issues
            .iter()
            .filter(|i| i.finding.code == ll_model::issue::IssueCode::LayerHidden);
        hidden
            .map(|i| format!("{} of {n} layers: layer {}", style.id(), i.index + 1))
            .collect()
    });
}

/// Every sky a landscape can have, by day and lit from behind, in every
/// shape: clean, and no layer hidden.
#[test]
fn every_sky_works_in_every_shape() {
    let mut jobs = Vec::new();
    for kind in ["round", "rectangle", "drawn"] {
        for sky in ll_gen::recipe::Sky::ALL {
            for (layers, lit) in [(3, false), (6, false), (9, false), (4, true), (7, true)] {
                jobs.push((kind, sky, layers, lit));
            }
        }
    }
    none_wrong(2, &jobs, |&(kind, sky, layers, lit)| {
        let mut r = recipe(kind, "landscape", layers);
        r.backlit = lit;
        let name = ll_model::project::ParamValue::Text(sky.name().to_owned());
        r.choices.insert("sky".into(), name);
        let piece = ll_gen::style::make(&r, Wood::PLY).expect("made");
        let e = evaluated(&piece);
        let lit = if lit { ", lit from behind" } else { "" };
        let what = format!("{kind}, {sky:?} over {layers} layers{lit}");
        let mut out = faults(&what, &e);
        for i in &e.issues {
            if i.finding.code == ll_model::issue::IssueCode::LayerHidden {
                out.push(format!("{what}: layer {} hardly shows", i.index + 1));
            }
        }
        out
    });
}

/// A summit close to a drawn shape's frame pinches the sky to less than a
/// gap, and filling that leaves a wall too thin: the wall is made a full one.
#[test]
fn a_summit_close_to_a_drawn_frame_cuts_clean() {
    for (roll, size, layers) in [(7_515, 200, 9), (2_849, 120, 3)] {
        let mut r = recipe("drawn", "landscape", layers);
        r.size = mm(size);
        r.choices
            .insert("roll".into(), ll_model::project::ParamValue::Int(roll));
        let e = evaluated(&ll_gen::style::make(&r, Wood::PLY).expect("made"));
        assert_eq!(faults(&format!("roll {roll}"), &e), Vec::<String>::new());
    }
}

/// A ring of dots goes through every layer's rim at the same places, in every
/// shape: also where the pattern fills the shape (a landscape) and where the
/// layers are islands (a relief).
#[test]
fn a_ring_of_dots_goes_round_every_shape() {
    let styles = [Style::Lace, Style::Landscape, Style::Topo, Style::Knot];
    let jobs: Vec<(&str, Style)> = ["round", "rectangle", "drawn"]
        .into_iter()
        .flat_map(|k| styles.map(|s| (k, s)))
        .collect();
    none_wrong(2, &jobs, |(kind, style)| {
        let what = format!("{kind} {} with dots", style.id());
        let mut r = recipe(kind, style.id(), 4);
        r.dots = true;
        let e = evaluated(&ll_gen::style::make(&r, Wood::PLY).expect("made"));
        let mut out = faults(&what, &e);
        // Holes through all the layers: the dots and the hang hole.
        let there = |h: &Point, k: usize| small_holes(&e, k).iter().any(|p| p.dist2(*h) < 100);
        let through = small_holes(&e, 0)
            .iter()
            .filter(|h| (1..e.layers.len()).all(|k| there(h, k)))
            .count();
        if through < 13 {
            out.push(format!("{what}: {through} holes go through it"));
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

/// A rectangle's pattern is as wide as it is: the smallest is 90 mm.
#[test]
fn every_style_fits_the_smallest_rectangle() {
    let woods = ["ply-3mm-20w", "oak-3mm-20w"];
    let styles = Style::ALL.into_iter().filter(|s| *s != Style::Photo);
    let jobs: Vec<_> = styles
        .flat_map(|s| woods.map(|material| (material, s)))
        .collect();
    none_wrong(2, &jobs, |(material, style)| {
        let b = ll_export::builtins::builtins().expect("built-in profiles");
        let m = b.material(material).expect("a built-in wood");
        let wood = Wood::of(m.min_width.get(), m.min_gap.get(), m.grain_factor_milli);
        let layers = (*style.layers().end()).min(4);
        let mut r = recipe("rectangle", style.id(), layers);
        r.size = mm(if *style == Style::Ornament { 60 } else { 120 });
        let piece = ll_gen::style::make(&r, wood).expect("every style is made at every size");
        let what = format!("{material} {}", style.id());
        faults(&what, &evaluated_on(material, &piece))
    });
}

/// A front in walnut and a back in oak, on ply: each layer is made for its
/// own wood and checked for it, and they still go together.
#[test]
fn every_style_works_in_three_woods() {
    let styles: Vec<Style> = Style::ALL.into_iter().collect();
    none_wrong(2, &styles, |style| {
        let b = ll_export::builtins::builtins().expect("built-in profiles");
        let wood = |id: &str| b.material(id).expect("a built-in wood");
        let (ply, walnut) = (wood("ply-3mm-20w"), wood("walnut-3mm-20w"));
        let mut r = recipe("round", style.id(), 4.min(*style.layers().end()));
        if *style == Style::Photo {
            r.photo = Some(ll_gen::photo::sample_portrait().encode().into());
        }
        let board = Board {
            thickness: 3_000,
            along_x: true,
        };
        let asks = board.of(ply);
        let make = |wood| ll_gen::style::make(&r, wood);
        let piece = make(walls(&asks)).expect("every style is made");
        let front = piece.layers.len() - 1;
        let stock = Stock::new(
            ply,
            (0..=front).map(|i| match i {
                0 => Some(wood("oak-3mm-20w")),
                _ => (i == front).then_some(walnut),
            }),
        );
        let piece = stock.made(asks, piece, style.in_step(), make);
        let e = Evaluator::new(1 << 28)
            .evaluate(&piece, stock.profiles(asks, &piece), Lod::Full)
            .expect("evaluates");
        faults(&format!("oak, ply and walnut {}", style.id()), &e)
    });
}

/// How big the pieces are, in steps of 10 mm, and the most layers they have.
type Within = (core::ops::RangeInclusive<u32>, u32);

/// Draw number `k` of `style`'s choices on `material`, on a piece whose size,
/// layers and kind are drawn with them: the same one every time. What's wrong
/// with it.
fn draw_problems(material: &str, (sizes, most): &Within, style: Style, k: u64) -> Vec<String> {
    let b = ll_export::builtins::builtins().expect("built-in profiles");
    let m = b.material(material).expect("a built-in wood");
    let wood = Wood::of(m.min_width.get(), m.min_gap.get(), m.grain_factor_milli);
    let id = style.id();
    let nth = Style::ALL.iter().position(|s| *s == style).unwrap_or(0);
    let mut rng = Rng::new(64 * k + u64::try_from(nth).expect("a few dozen styles"));
    let mut among = |from: u32, to: u32| -> u32 {
        let more = rng.below(u64::from(to - from) + 1);
        from + u32::try_from(more).expect("no more than `to`")
    };
    let kind = match among(0, 4) {
        3 => "rectangle",
        4 => "drawn",
        _ => "round",
    };
    let layers = style.layers();
    let least = (*layers.start()).max(2).min(*layers.end());
    let n = among(least, (*layers.end()).min(*most).max(least));
    let ornament = style == Style::Ornament;
    let size = 10
        * match ornament {
            true => among(6, 15),
            false => among(*sizes.start(), *sizes.end()),
        };
    let mut own = recipe(kind, id, n);
    own.size = mm(size.into());
    own.dots = !ornament && among(0, 5) == 0;
    let (lit, more) = style.wooden_layers(true);
    if more > 0 && lit.contains(&n) && among(0, 3) == 0 {
        own.backlit = true;
        own.layers += more;
    }
    let what = format!(
        "{material} {id} {k}: {kind}, {size} mm, {} layers{}{}",
        own.layers,
        if own.backlit { ", backlit" } else { "" },
        if own.dots { ", dots" } else { "" },
    );
    let Some(r) = choice::others(&own, Leap::All, 1, rng.next_u64(), wood).pop() else {
        return vec![format!("{what}: there's nothing else to draw")];
    };
    let what = format!("{what}, {}", choice::differs(&own, &r).join(", "));
    let piece = ll_gen::style::make(&r, wood).expect("every draw is made");
    let e = evaluated_on(material, &piece);
    let mut out = faults(&what, &e);
    let open = open(&piece, &e, piece.layers.len() - 1);
    // On the smallest pieces, thick walls leave little to see.
    let roomy = piece.outline.pattern_diameter() >= 180_000 && wood == Wood::PLY;
    if roomy && open < 30 {
        out.push(format!("{what}: {open} thousandths of its front are open"));
    }
    out
}

/// Draws `from..to` of every style's choices.
fn draws(from: u64, to: u64) -> Vec<(Style, u64)> {
    let styles = Style::ALL.into_iter().filter(|s| *s != Style::Photo);
    (from..to)
        .flat_map(|k| styles.clone().map(move |s| (s, k)))
        .collect()
}

/// Whatever Shuffle comes up with can be cut as it is.
#[test]
fn draws_of_every_styles_choices_cut_clean() {
    let within = (12..=18, 4);
    none_wrong(2, &draws(0, 2), |(s, k)| {
        draw_problems("ply-3mm-20w", &within, *s, *k)
    });
}

/// Two of the many draws below that a part hung by too little on: a fern's
/// long twigs, and a paper-cut flower whose one bar met a splinter.
#[test]
fn draws_that_hung_by_too_little_are_held() {
    let within = (12..=29, 9);
    let found = [
        draw_problems("ply-3mm-20w", &within, Style::Lsystem, 22),
        draw_problems("basswood-3mm-20w", &within, Style::Folk, 27),
    ];
    assert_eq!(found.concat(), Vec::<String>::new());
}

#[test]
#[ignore = "840 draws on ply: some 15 minutes in release; run with --ignored"]
fn many_draws_cut_clean_on_ply() {
    let within = (12..=29, 9);
    none_wrong(3, &draws(2, 26), |(s, k)| {
        draw_problems("ply-3mm-20w", &within, *s, *k)
    });
}

#[test]
#[ignore = "840 draws on three hardwoods: some 15 minutes in release; run with --ignored"]
fn many_draws_cut_clean_on_hardwood() {
    let within = (12..=29, 9);
    for wood in ["basswood-3mm-20w", "walnut-3mm-20w", "oak-3mm-20w"] {
        none_wrong(3, &draws(26, 34), |(s, k)| {
            draw_problems(wood, &within, *s, *k)
        });
    }
}
