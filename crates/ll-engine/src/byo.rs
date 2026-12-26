//! Bring-your-own layers (PLAN M6, v2.1 §6.4): a piece made of layers
//! drawn in another program, read by `ll_io::svg_layers`.
//!
//! - **Outline:** the drawing's largest ring, the outer edge of its back
//!   layer as a rule, becomes the piece's outline (a silhouette), and the
//!   layers are clipped to it. When every layer's own largest ring matches
//!   it (within [`SAME`]), the drawing has a frame line in common: it's
//!   said, and kept as each layer's edge.
//! - **Frame:** kept as drawn ([`Frame::Drawn`]), or replaced with LL
//!   Studio's own ([`Frame::Border`]): a solid border inside the outline,
//!   [`BORDER`] wide on a layered piece (it hides the spacers, as the
//!   mandalas' rim does) and [`BORDER_ORNAMENT`] on one layer, over
//!   whatever the drawing has at its edge, so the frame, combs and spacer
//!   stacks have wood to sit on.
//! - **Place:** everything moves together so the outline's box is centred
//!   on the origin, as silhouettes are; layers drawn on one page stay
//!   registered.
//! - **Order:** as given, back first. Each layer keeps its name.
//! - **As drawn:** nothing is bridged, grown or cleaned; the checks report
//!   what's thin or loose (report-only clean), and the user fixes it in the
//!   drawing or accepts it.

use ll_model::ids::{BandId, LayerId};
use ll_model::project::{Assembly, Form, Layer, LayerRole, MakeOptions, Outline, Piece};
use ll_model::units::Um;
use ll_model::words::tenths;
use std::sync::Arc;

/// How near two outlines' boxes and areas must be to count as the same
/// line, µm and parts per thousand.
pub const SAME: (i32, i64) = (500, 10);

/// A layered piece's border when the drawn frame is replaced, µm: the
/// app's silhouette rim, which hides the spacers.
pub const BORDER: i32 = 18_000;

/// A one-layer piece's (an ornament's) border, µm.
pub const BORDER_ORNAMENT: i32 = 6_000;

/// How the drawing is made into a piece.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opts {
    /// The piece's edge.
    pub frame: Frame,
    /// Where loose pieces (an island in a hole, wood cut off by a ring of
    /// holes) are tied back with bars, and what hangs by too little is held
    /// by more, behind the layer in front where they can hide. Elsewhere
    /// they're reported, and a loose piece stops the export.
    pub bridge: Bridge,
    /// The piece's wider side, µm: the drawing is made larger or smaller to
    /// suit. None: as drawn.
    pub across: Option<i32>,
}

/// Which layers get bars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bridge {
    /// None: each is cut as drawn.
    #[default]
    None,
    /// The back plate alone: a street map's, which a river may cut in two.
    /// (Among its roads a bar would be a street that isn't there.)
    Back,
    /// Every layer.
    All,
}

/// What the piece's edge is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frame {
    /// The drawing's own edge, as drawn.
    #[default]
    Drawn,
    /// LL Studio's: a solid border inside the outline.
    Border,
}

/// One drawn layer: its name and its rings (µm, as drawn, y down).
pub type DrawnLayer = (String, Vec<Vec<(i32, i32)>>);

/// A piece made from imported layers, and what was found or assumed.
#[derive(Clone, Debug)]
pub struct Built {
    /// The piece.
    pub piece: Piece,
    /// In words.
    pub notes: Vec<String>,
    /// The layer whose edge is the piece's, where they don't all have the
    /// same: the others are clipped to it.
    pub edge: Option<usize>,
}

fn area2(r: &[(i32, i32)]) -> i64 {
    let n = r.len();
    (0..n)
        .map(|k| {
            let (a, b) = (r[k], r[(k + 1) % n]);
            i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1)
        })
        .sum()
}

fn bbox(r: &[(i32, i32)]) -> (i32, i32, i32, i32) {
    r.iter()
        .fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, &(x, y)| {
            (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
        })
}

/// Whether two rings are the same line, near enough.
fn same(a: &[(i32, i32)], b: &[(i32, i32)]) -> bool {
    let (ba, bb) = (bbox(a), bbox(b));
    let close = [ba.0 - bb.0, ba.1 - bb.1, ba.2 - bb.2, ba.3 - bb.3]
        .iter()
        .all(|d| d.abs() <= SAME.0);
    let (aa, ab) = (area2(a).abs(), area2(b).abs());
    close && (aa - ab).abs() * 1_000 <= aa.max(1) * SAME.1
}

/// How large the piece of these layers is drawn (width and height, µm): its
/// outline is the largest ring of all.
pub fn drawn_size(layers: &[DrawnLayer]) -> Option<(i32, i32)> {
    let rings = layers.iter().flat_map(|(_, rings)| rings);
    let (x0, y0, x1, y1) = bbox(rings.max_by_key(|r| area2(r).abs())?);
    Some((x1 - x0, y1 - y0))
}

/// A piece of `layers` (name, rings in µm as drawn, y down; back first),
/// assembled `assembly`, made as `opts` say.
///
/// # Errors
/// Fewer than 1 layer, or a layer with no ring.
pub fn piece(layers: &[DrawnLayer], assembly: Assembly, opts: Opts) -> Result<Built, String> {
    let frame = opts.frame;
    if layers.is_empty() {
        return Err("no layers to make a piece of".to_owned());
    }
    let mut notes = Vec::new();
    // The outline: the largest ring of all.
    let largest = |rings: &[Vec<(i32, i32)>]| rings.iter().max_by_key(|r| area2(r).abs()).cloned();
    let mut outline: Option<(usize, Vec<(i32, i32)>)> = None;
    for (k, (name, rings)) in layers.iter().enumerate() {
        let Some(r) = largest(rings) else {
            return Err(format!("layer {} ({name}) has no closed shape", k + 1));
        };
        if outline
            .as_ref()
            .is_none_or(|(_, o)| area2(&r).abs() > area2(o).abs())
        {
            outline = Some((k, r));
        }
    }
    let Some((from, mut ring)) = outline else {
        return Err("no closed shape".to_owned());
    };
    let shared = layers
        .iter()
        .all(|(_, rings)| largest(rings).is_some_and(|r| same(&r, &ring)));
    let n = layers.len();
    let border = match frame {
        Frame::Drawn => 0,
        Frame::Border if n == 1 => BORDER_ORNAMENT,
        Frame::Border => BORDER,
    };
    if border > 0 {
        notes.push(format!(
            "The edge is LL Studio's: a solid border {} mm wide inside the outline, over the drawing's own edge.",
            border / 1_000
        ));
    } else if shared {
        notes.push(
            "Every layer shares the same outer line: it's the piece's outline (and frame edge)."
                .to_owned(),
        );
    } else {
        notes.push(format!(
            "The piece's outline is the largest shape, in layer {} ({}); the other layers are clipped to it.",
            from + 1,
            layers[from].0
        ));
    }
    // Centre on the outline's box, and to size.
    let (x0, y0, x1, y1) = bbox(&ring);
    let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
    let own = (x1 - x0).max(y1 - y0);
    let k = opts
        .across
        .map_or(1.0, |across| f64::from(across) / f64::from(own.max(1)));
    #[expect(clippy::cast_possible_truncation, reason = "a piece's size, in µm")]
    let to = |v: i32, middle: i32| (f64::from(v - middle) * k).round() as i32;
    for p in &mut ring {
        *p = (to(p.0, cx), to(p.1, cy));
    }
    let (x0, y0, x1, y1) = bbox(&ring);
    if let Some(across) = opts.across.filter(|a| *a != own) {
        notes.push(format!(
            "Made {} mm across; it's drawn {}.",
            tenths(across),
            tenths(own)
        ));
    }
    if area2(&ring) < 0 {
        ring.reverse();
    }
    let um = |v: i32| Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO);
    let mut next = 1;
    let mut built = Vec::with_capacity(n);
    for (k, (name, rings)) in layers.iter().enumerate() {
        let moved: Vec<Vec<(i32, i32)>> = rings
            .iter()
            .map(|r| r.iter().map(|&(x, y)| (to(x, cx), to(y, cy))).collect())
            .collect();
        let role = if k + 1 == n {
            LayerRole::Front
        } else if k == 0 {
            LayerRole::Back
        } else {
            LayerRole::Body
        };
        let mut band = ll_model::imported::band(BandId::new(next + 1), &moved);
        let bridged = match opts.bridge {
            Bridge::None => false,
            Bridge::Back => k == 0,
            Bridge::All => true,
        };
        if bridged {
            band = ll_model::imported::with_bridge(&band, true);
        }
        built.push(Arc::new(Layer {
            id: LayerId::new(next),
            role,
            name: Layer::named(name),
            bands: vec![band],
        }));
        next += 2;
    }
    let piece = Piece {
        form: if n == 1 {
            Form::Ornament
        } else {
            Form::ShadowBox
        },
        assembly,
        gaps: Vec::new(),
        outline: Outline::Silhouette {
            w: um(x1 - x0),
            h: um(y1 - y0),
            frame: um(border),
            points: Arc::new(ring),
            regions: Arc::new(Vec::new()),
        },
        layers: built,
        make: MakeOptions::default(),
        locks: std::collections::BTreeSet::new(),
        next_id: next + 100,
    };
    if opts.bridge == Bridge::All {
        notes.push(
            "Loose pieces are tied back with bars a wall wide, behind the layer in front where they can hide."
                .to_owned(),
        );
    }
    Ok(Built {
        piece,
        notes,
        edge: (!shared).then_some(from),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::Lod;
    use crate::pipeline::Evaluator;
    use crate::pipeline::tests::profiles;

    fn square(x: i32, y: i32, s: i32) -> Vec<(i32, i32)> {
        vec![(x, y), (x + s, y), (x + s, y + s), (x, y + s)]
    }

    #[test]
    fn drawn_layers_become_a_piece_cut_as_drawn() {
        // Two layers drawn on one page at (100, 100): a 120 mm square
        // frame line each; the back has a 40 mm window, the front an 80 mm
        // one with a 20 mm island in it.
        let back = vec![
            square(100_000, 100_000, 120_000),
            square(140_000, 140_000, 40_000),
        ];
        let front = vec![
            square(100_000, 100_000, 120_000),
            square(120_000, 120_000, 80_000),
            square(150_000, 150_000, 20_000),
        ];
        let layers = [("back".to_owned(), back), ("front".to_owned(), front)];
        let spaced = Assembly::Spaced {
            gap: Um::new_checked(6_000).unwrap_or(Um::ZERO),
        };
        let b = piece(&layers, spaced, Opts::default()).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(
            b.notes[0].contains("shares the same outer line"),
            "{:?}",
            b.notes
        );
        assert_eq!(b.piece.outline.size(), (120_000, 120_000));
        let names: Vec<_> = b.piece.layers.iter().map(|l| l.name.as_deref()).collect();
        assert_eq!(names, [Some("back"), Some("front")]);
        let e = Evaluator::new(1 << 28)
            .evaluate(&b.piece, profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e:?}"));
        let area =
            |i: usize| ll_core::ops::total_area2(&e.layers[i].written.written().material) / 2;
        // As drawn: the outline less the windows, plus the island.
        let mm2 = |a: i64| a / 1_000_000;
        assert_eq!(mm2(area(0)), 120 * 120 - 40 * 40);
        assert_eq!(mm2(area(1)), 120 * 120 - 80 * 80 + 20 * 20);
        // LL Studio's frame instead, on a drawing with a thin 5 mm rim (a
        // 110 mm window, a 20 mm island in it): the 18 mm border fills the
        // rim, leaving an 84 mm window round the island.
        let thin = vec![
            square(100_000, 100_000, 120_000),
            square(105_000, 105_000, 110_000),
            square(150_000, 150_000, 20_000),
        ];
        let layers = [
            ("back".to_owned(), layers[0].1.clone()),
            ("front".to_owned(), thin),
        ];
        let b = piece(
            &layers,
            spaced,
            Opts {
                frame: Frame::Border,
                ..Opts::default()
            },
        )
        .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(b.notes[0].contains("18 mm"), "{:?}", b.notes);
        let e = Evaluator::new(1 << 28)
            .evaluate(&b.piece, profiles(), Lod::Full)
            .unwrap_or_else(|e| unreachable!("{e:?}"));
        let area =
            |i: usize| ll_core::ops::total_area2(&e.layers[i].written.written().material) / 2;
        assert_eq!(mm2(area(0)), 120 * 120 - 40 * 40);
        assert_eq!(mm2(area(1)), 120 * 120 - 84 * 84 + 20 * 20);
    }

    #[test]
    fn a_drawing_is_made_to_the_size_asked_for() {
        // An outline 120 by 60 mm away from the page's corner, a window in
        // it, and a smaller layer in front.
        let ring =
            |x: i32, y: i32, w: i32, h: i32| vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        let back = vec![
            ring(50_000, 20_000, 120_000, 60_000),
            ring(60_000, 30_000, 30_000, 40_000),
        ];
        let layers = [
            ("back".to_owned(), back),
            (
                "front".to_owned(),
                vec![ring(50_000, 20_000, 60_000, 60_000)],
            ),
        ];
        assert_eq!(drawn_size(&layers), Some((120_000, 60_000)));
        let made = |across| {
            let opts = Opts {
                across,
                ..Opts::default()
            };
            piece(&layers, Assembly::Glued, opts).unwrap_or_else(|e| unreachable!("{e}"))
        };
        let of = |b: &Built, i: usize| {
            let band = &b.piece.layers[i].bands[0];
            ll_model::imported::rings(band).unwrap_or_default()
        };
        let (own, large) = (made(None), made(Some(240_000)));
        assert_eq!(own.piece.outline.size(), (120_000, 60_000));
        assert_eq!(large.piece.outline.size(), (240_000, 120_000));
        assert_eq!(
            large.notes.last().map(String::as_str),
            Some("Made 240 mm across; it's drawn 120.")
        );
        assert_eq!(made(Some(120_000)).notes, own.notes);
        // Everything on it moves out from the middle alike.
        for i in 0..2 {
            let twice: Vec<Vec<(i32, i32)>> = of(&own, i)
                .iter()
                .map(|r| r.iter().map(|&(x, y)| (2 * x, 2 * y)).collect())
                .collect();
            assert_eq!(of(&large, i), twice);
        }
    }

    #[test]
    fn loose_pieces_are_bridged_when_asked() {
        // A 120 mm square with an 80 mm window and a 20 mm island in it,
        // behind a front with a 100 mm window: as drawn the island falls
        // out; bridged, it's tied back and the layer is one piece.
        let square = |x: i32, s: i32| vec![(x, x), (x + s, x), (x + s, x + s), (x, x + s)];
        let back = vec![
            square(0, 120_000),
            square(20_000, 80_000),
            square(50_000, 20_000),
        ];
        let front = vec![square(0, 120_000), square(10_000, 100_000)];
        let layers = [("back".to_owned(), back), ("front".to_owned(), front)];
        let spaced = Assembly::Spaced {
            gap: Um::new_checked(6_000).unwrap_or(Um::ZERO),
        };
        let pieces = |on: bool| {
            let bridge = if on { Bridge::All } else { Bridge::None };
            let b = piece(
                &layers,
                spaced,
                Opts {
                    bridge,
                    ..Opts::default()
                },
            )
            .unwrap_or_else(|e| unreachable!("{e}"));
            let e = Evaluator::new(1 << 28)
                .evaluate(&b.piece, profiles(), Lod::Full)
                .unwrap_or_else(|e| unreachable!("{e:?}"));
            let m = e.layers[0].written.written().material.clone();
            (m.len(), ll_core::ops::total_area2(&m) / 2_000_000)
        };
        assert_eq!(pieces(false), (2, 120 * 120 - 80 * 80 + 20 * 20));
        let (n, area) = pieces(true);
        assert_eq!(n, 1);
        // A bar or two a wall wide across the 30 mm between island and
        // frame: a few tens of mm² more wood, the rest as drawn.
        let drawn = 120 * 120 - 80 * 80 + 20 * 20;
        assert!(area > drawn && area < drawn + 300, "{area}");
    }

    #[test]
    fn a_bar_at_a_slant_leaves_no_speck_beside_it() {
        // Islands with ragged edges in ragged holes, which their bars meet
        // at every slant. The wedge between a bar and an edge stays wood,
        // and rounding used to part it from the rest in one drawing of
        // fifty: these, then.
        for seed in [26, 72, 87, 119, 177, 249, 301, 413, 431, 536, 593] {
            let mut rng = ll_model::rng::Rng::new(seed);
            let n = 14 + u32::try_from(rng.below(20)).unwrap_or(0);
            let mut ragged = |r: f64, by: f64, n: u32| -> Vec<(i32, i32)> {
                let mut at = |k: u32| {
                    let a = core::f64::consts::TAU * f64::from(k) / f64::from(n);
                    let r = r + rng.range_f64(-by, by);
                    #[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
                    let on = |v: f64| (r * v).round() as i32;
                    (on(libm::cos(a)), on(libm::sin(a)))
                };
                (0..n).map(&mut at).collect()
            };
            let h = 50_000;
            let square = vec![(-h, -h), (h, -h), (h, h), (-h, h)];
            let hole = ragged(34_000.0, 5_000.0, n);
            let island = ragged(21_000.0, 4_000.0, n + 3);
            let layers = [
                ("Back".to_owned(), vec![square.clone(), hole, island]),
                ("Front".to_owned(), vec![square]),
            ];
            let gap = Um::new_checked(6_000).unwrap_or(Um::ZERO);
            let opts = Opts {
                frame: Frame::Drawn,
                bridge: Bridge::Back,
                across: None,
            };
            let made = piece(&layers, Assembly::Spaced { gap }, opts);
            let made = made.unwrap_or_else(|e| unreachable!("{e}"));
            let e = Evaluator::new(1 << 28).evaluate(&made.piece, profiles(), Lod::Full);
            let e = e.unwrap_or_else(|e| unreachable!("{e:?}"));
            let material = &e.layers[0].written.written().material;
            assert_eq!(material.len(), 1, "drawing {seed}");
        }
    }

    #[test]
    fn a_big_part_on_one_thin_bar_is_told_of_and_held_by_choice() {
        use ll_model::issue::IssueCode;
        // A 140 mm square with a 100 mm window, and in it an 80 mm square
        // on a bar `wide` in the middle of its top edge: one ring, down one
        // side of the bar and up the other.
        let drawn = |wide: i32| {
            let (l, r) = (170_000 - wide / 2, 170_000 + wide / 2);
            let window = vec![
                (r, 120_000),
                (220_000, 120_000),
                (220_000, 220_000),
                (120_000, 220_000),
                (120_000, 120_000),
                (l, 120_000),
                (l, 130_000),
                (130_000, 130_000),
                (130_000, 210_000),
                (210_000, 210_000),
                (210_000, 130_000),
                (r, 130_000),
            ];
            let rings = vec![square(100_000, 100_000, 140_000), window];
            [("medallion".to_owned(), rings)]
        };
        let made = |wide: i32, on: bool| {
            let frame = Frame::Drawn;
            let bridge = if on { Bridge::All } else { Bridge::None };
            let b = piece(
                &drawn(wide),
                Assembly::Glued,
                Opts {
                    frame,
                    bridge,
                    across: None,
                },
            );
            let b = b.unwrap_or_else(|e| unreachable!("{e}"));
            let e = Evaluator::new(1 << 28).evaluate(&b.piece, profiles(), Lod::Full);
            let e = e.unwrap_or_else(|e| unreachable!("{e:?}"));
            let area = ll_core::ops::total_area2(&e.layers[0].written.written().material);
            (e, area / 2_000_000)
        };
        let codes = |e: &crate::pipeline::Evaluation| {
            let codes = e.issues.iter().map(|i| i.finding.code);
            codes.collect::<Vec<_>>()
        };
        // 91 mm of reach on 3 mm of wood: too far. The part is the square and
        // its bar.
        let (weak, bare) = made(3_000, false);
        assert_eq!(codes(&weak), [IssueCode::ThinBridge]);
        let f = &weak.issues[0].finding;
        assert!((6_350..6_500).contains(&(f.area / 1_000_000)), "{f:?}");
        assert!(f.at.x.abs() < 1_000, "{f:?}");
        assert!((-51_000..-49_000).contains(&f.at.y), "{f:?}");
        // Bridged, it gets bars where it had none; the check has nothing to
        // say then.
        let (held, wood) = made(3_000, true);
        assert_eq!(codes(&held), []);
        assert!(wood > bare + 20, "{bare} {wood}");
        // A wide one holds it as it is, and nothing changes.
        let (wide, bare) = made(7_000, false);
        assert_eq!(codes(&wide), []);
        let (same, wood) = made(7_000, true);
        assert_eq!((codes(&same), wood), (Vec::new(), bare));
        // Its layer says whether it's bridged, for changing it.
        for (e, on) in [(&weak, false), (&held, true)] {
            let read = &e.layers[0].geom.layer().read;
            let bridge = read[0].settings.iter().find(|s| s.key.0 == "bridge");
            let value = bridge.map(|s| s.value.clone());
            assert_eq!(value, Some(ll_model::project::ParamValue::Bool(on)));
        }
    }

    #[test]
    fn a_layer_hidden_behind_the_ones_in_front_gets_a_note() {
        // A landscape whose farthest ridge sits wholly behind a taller one in
        // front: the reveal stage notes it (Info); the scene as made shows
        // every layer.
        use ll_model::project::{ParamKey, ParamValue};
        let wood = ll_gen::recipe::Wood::PLY;
        let p = ll_gen::recipe::landscape_piece(
            4,
            200_000,
            160_000,
            6_000,
            wood,
            ll_gen::recipe::Scene {
                sky: ll_gen::recipe::Sky::Sun,
                ..ll_gen::recipe::Scene::default()
            },
        );
        let hidden = |p: &Piece| -> Vec<usize> {
            let e = Evaluator::new(1 << 28)
                .evaluate(p, profiles(), Lod::Full)
                .unwrap_or_else(|e| unreachable!("{e:?}"));
            e.issues
                .iter()
                .filter(|i| i.finding.code == ll_model::issue::IssueCode::LayerHidden)
                .map(|i| i.index)
                .collect()
        };
        assert!(hidden(&p).is_empty());
        let mut q = p.clone();
        // That ridge low and flat, the next one high: it hides it.
        let set = |q: &mut Piece, k: usize, key: &str, v: ParamValue| {
            let l = Arc::make_mut(&mut q.layers[k]);
            let b = Arc::make_mut(&mut l.bands[0]);
            b.params.insert(ParamKey(key.to_owned()), v);
        };
        set(&mut q, 1, "horizon", ParamValue::Int(900));
        set(&mut q, 1, "amp", ParamValue::Len(Um::ZERO));
        set(&mut q, 1, "trees", ParamValue::Int(0));
        set(&mut q, 2, "horizon", ParamValue::Int(300));
        assert_eq!(hidden(&q), vec![1]);
        // A kumiko lattice's frame runs on behind it, to make it deep: none
        // of it shows, and that's as it should be.
        let kumiko = ll_gen::kumiko::Pattern::Asanoha;
        let k = ll_gen::recipe::kumiko_piece(4, 200_000, 6_000, wood, kumiko);
        assert!(hidden(&k).is_empty());
    }

    #[test]
    fn a_layer_hardly_shows_when_most_of_it_is_behind_wood() {
        // A frame round a window 100 mm square; behind it a bar 40 mm wide
        // across that, from 50 mm down; and behind that another, `wide` µm,
        // from `top` down.
        let square = |a: i32, b: i32| vec![(a, a), (b, a), (b, b), (a, b)];
        let bar = |top: i32, wide: i32| -> Vec<Vec<(i32, i32)>> {
            let hole = |y0: i32, y1: i32| {
                let (x0, x1) = (20_000, 120_000);
                vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            };
            let (above, below) = (hole(20_000, top), hole(top + wide, 120_000));
            vec![square(0, 140_000), above, below]
        };
        let told = |top: i32, wide: i32| -> Vec<(usize, i64)> {
            let front = vec![square(0, 140_000), square(20_000, 120_000)];
            let layers = [bar(top, wide), bar(50_000, 40_000), front];
            let layers = layers.map(|rings| (String::new(), rings));
            let piece = piece(&layers, Assembly::Glued, Opts::default());
            let piece = piece.unwrap_or_else(|e| unreachable!("{e}")).piece;
            let e = Evaluator::new(1 << 28)
                .evaluate(&piece, profiles(), Lod::Full)
                .unwrap_or_else(|e| unreachable!("{e:?}"));
            let hidden = e
                .issues
                .iter()
                .filter(|i| i.finding.code == ll_model::issue::IssueCode::LayerHidden);
            // (To the nearest square millimetre.)
            let area = |a: i64| (a + 500_000) / 1_000_000;
            hidden.map(|i| (i.index, area(i.finding.area))).collect()
        };
        // 1.5 mm of one 30 mm wide: 1.5% of the window, a twentieth of it.
        assert_eq!(told(48_500, 30_000), [(0, 150)]);
        // As much of one 3 mm wide is half of it.
        assert_eq!(told(48_500, 3_000), []);
        // 6 mm of the wide one is a fifth of it, and 6% of the window.
        assert_eq!(told(44_000, 30_000), []);
        // 0.5 mm of the narrow one is a sixth of it, but next to nothing.
        assert_eq!(told(49_500, 3_000), [(0, 50)]);
        // And here there's nothing at all.
        assert_eq!(told(60_000, 3_000), [(0, 0)]);
    }

    #[test]
    fn a_layer_with_no_shape_is_refused() {
        assert!(
            piece(
                &[("x".to_owned(), Vec::new())],
                Assembly::Glued,
                Opts::default()
            )
            .is_err()
        );
        assert!(piece(&[], Assembly::Glued, Opts::default()).is_err());
    }
}
