//! **Openings in orders**, set back the way a Gothic doorway or an Art Deco
//! one is: the front layer has the bold openings, every layer behind it comes
//! in a step inside them, and what divides them (a window's tracery, a ray's
//! zigzags) stands on the layers farther back, the finer the deeper.
//!
//! One opening can go down in many ways: on which layers it's divided, and
//! which layer's wood is its floor. [`sunk`] tries them all and deals them out
//! ([`crate::deal`]), so that every layer has about as much to show as the
//! next.

use crate::deal::{Part, Way, deal};
use crate::relief::{LEDGE, Place};
use ll_core::geom::Point;
use ll_core::ops::{OpError, Shape, offset, total_area2};
use std::cmp::Ordering;
use std::sync::Arc;

/// How finely the steps' outlines are drawn, µm: a quick look has the same
/// ones as the cut.
const TOL: i32 = 10;

type P = (f64, f64);

/// Something open, and what it's divided into farther back.
#[derive(Clone, Debug)]
pub(crate) struct Light<F> {
    /// Its outline.
    pub(crate) shape: Vec<Shape>,
    /// How wide it is, µm, where it's narrower.
    pub(crate) width: f64,
    /// What divides it, if anything does.
    pub(crate) figure: Option<F>,
}

impl<F> Light<F> {
    /// One that's never divided, `width` µm wide where it's narrower.
    pub(crate) fn plain(shape: Vec<Shape>, width: f64) -> Self {
        Self {
            shape,
            width,
            figure: None,
        }
    }

    /// How far the next layer comes in, µm: a tenth of its width, so that a
    /// bold one has bold steps and a narrow one stays open, or `fine` of that.
    fn step(&self, fine: f64) -> f64 {
        (self.width / 10.0).clamp(1_000.0, 2_500.0) * fine
    }
}

/// How fine the steps can be: with more than three layers to go down, there
/// isn't room for bold ones everywhere, and with more than five there's little
/// for any.
const FINE: [f64; 3] = [1.0, 0.7, 0.45];

/// Half the narrowest opening that's worth a layer of its own, µm. (The same
/// for every wood: the layers of one piece can be cut from several.)
const WORTH: f64 = 2_000.0;

/// What divides a light.
pub(crate) trait Figure: Clone {
    /// The same in a light that has come in by `by` µm all round.
    fn set_back(&self, by: f64) -> Self;

    /// The lights that stand in `light`; none where there's no room for them.
    ///
    /// # Errors
    /// A geometry failure.
    fn parts(&self, light: &[Shape]) -> Result<Vec<Light<Self>>, OpError>;
}

/// Lights alike, turned about the middle.
#[derive(Clone, Debug)]
pub(crate) struct Kind<F> {
    /// One of them; two kinds of the same can share it.
    pub(crate) light: Arc<Light<F>>,
    /// How far each of them is turned from that one, radians.
    pub(crate) turns: Vec<f64>,
    /// The kinds beside it; one of two that are beside each other can say so
    /// for both.
    pub(crate) beside: Vec<usize>,
    /// How much worse it looks for every time it could have been divided and
    /// isn't: a layer with nothing to show costs 9.
    pub(crate) bare: f64,
}

/// Lights alike, and how they go down.
#[derive(Clone, Debug)]
pub(crate) struct Sunk {
    turns: Vec<f64>,
    /// What's open of one of them on each layer down to its floor, the front
    /// one first.
    open: Vec<Vec<Shape>>,
    /// What the floor leaves open where light comes through it.
    lit: Vec<Shape>,
}

/// One of the ways down: what's open on a layer, and the layer before it.
struct Node<F> {
    lights: Vec<Light<F>>,
    before: Option<usize>,
    layer: u32,
    /// How often they've been divided, and the layer that was last on.
    divided: u32,
    since: u32,
    fine: f64,
}

/// Whether a circle of radius `r` µm fits in one of `shapes`. An outline that
/// closes when it's moved in by that much crosses itself all over, and takes
/// a hundred times as long to move as to ask.
pub(crate) fn fits(shapes: &[Shape], r: f64) -> bool {
    shapes.iter().any(|s| fits_one(s, r))
}

fn fits_one(shape: &Shape, r: f64) -> bool {
    let sides: Vec<(P, P)> = shape
        .iter()
        .flat_map(|ring| {
            let at = |p: Point| (f64::from(p.x), f64::from(p.y));
            let next = ring.iter().cycle().skip(1);
            ring.iter().zip(next).map(move |(a, b)| (at(*a), at(*b)))
        })
        .collect();
    // How far `p` is from the outline, less than nothing outside it.
    let room = |p: P| {
        let mut near = f64::MAX;
        let mut inside = false;
        for &(a, b) in &sides {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let along = (p.0 - a.0) * dx + (p.1 - a.1) * dy;
            let t = (along / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
            let (x, y) = (p.0 - a.0 - t * dx, p.1 - a.1 - t * dy);
            near = near.min(x * x + y * y);
            if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + dx * (p.1 - a.1) / dy {
                inside = !inside;
            }
        }
        if inside { near.sqrt() } else { -near.sqrt() }
    };
    let ends = |of: fn(&P) -> f64| {
        let all = sides.iter().map(|s| of(&s.0));
        all.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    let ((x0, x1), (y0, y1)) = (ends(|p| p.0), ends(|p| p.1));
    if (x1 - x0).min(y1 - y0) < 2.0 * r {
        return false;
    }
    // Squares its middle may be in, each split in four until it's found or
    // they're too small to matter.
    let half = (x1 - x0).max(y1 - y0) / 2.0;
    let mut squares = vec![((x0 + half, y0 + half), half)];
    while let Some((at, half)) = squares.pop() {
        let has = room(at);
        if has >= r {
            return true;
        }
        if has + half * core::f64::consts::SQRT_2 < r || half < 25.0 {
            continue;
        }
        let q = half / 2.0;
        for (dx, dy) in [(-q, -q), (q, -q), (-q, q), (q, q)] {
            squares.push(((at.0 + dx, at.1 + dy), q));
        }
    }
    false
}

/// What's open of `lights`.
fn open<F>(lights: &[Light<F>]) -> Vec<Shape> {
    lights
        .iter()
        .flat_map(|l| l.shape.iter().cloned())
        .collect()
}

/// `lights` on the next layer, without those that come out so narrow that
/// they're better with their floor on that one.
fn set_back<F: Figure>(lights: &[Light<F>], fine: f64) -> Result<Vec<Light<F>>, OpError> {
    let mut all = Vec::new();
    for l in lights {
        let step = l.step(fine);
        if fits(&l.shape, step + WORTH) {
            all.push(Light {
                shape: offset(&l.shape, -crate::lace::round(step), TOL)?,
                width: l.width - 2.0 * step,
                figure: l.figure.as_ref().map(|f| f.set_back(step)),
            });
        }
    }
    Ok(all)
}

/// `lights` divided as far as the next order goes; none if nothing's left to
/// divide.
fn divided<F: Figure>(lights: &[Light<F>]) -> Result<Option<Vec<Light<F>>>, OpError> {
    let mut all = Vec::new();
    let mut any = false;
    for l in lights {
        let parts = match &l.figure {
            Some(f) => f.parts(&l.shape)?,
            None => Vec::new(),
        };
        if parts.is_empty() {
            all.push(Light {
                figure: None,
                ..l.clone()
            });
        } else {
            any = true;
            all.extend(parts);
        }
    }
    Ok(any.then_some(all))
}

/// Every way down that `kind` has on the layers that share it with the one at
/// `place`. (Lit from behind, the steps are the fine ones, to leave the light
/// more room.)
fn ways<F: Figure>(kind: &Kind<F>, Place { of, lit, .. }: Place) -> Result<Vec<Node<F>>, OpError> {
    let mut first = vec![Light::clone(&kind.light)];
    // With one layer to cut, that's the one with the tracery.
    if of < 2
        && let Some(finer) = divided(&first)?
    {
        first = finer;
    }
    let node = |fine| Node {
        lights: first.clone(),
        before: None,
        layer: 0,
        divided: 0,
        since: 0,
        fine,
    };
    let fine = match (lit, of) {
        (true, 0..=5) => &FINE[1..2],
        (true, _) => &FINE[1..],
        (false, 0..=3) => &FINE[..1],
        (false, 4..=5) => &FINE[..2],
        (false, _) => &FINE[..],
    };
    let mut nodes: Vec<Node<F>> = fine.iter().copied().map(node).collect();
    let mut i = 0;
    while i < nodes.len() {
        let layer = nodes[i].layer + 1;
        let Node {
            divided: cuts,
            since,
            fine,
            ..
        } = nodes[i];
        if layer < of {
            let back = set_back(&nodes[i].lights, fine)?;
            // Bold for half the layers at the most, and divided again soon if
            // at all: what divides it is there to be seen.
            let soon = if cuts == 0 {
                (of / 2).max(1)
            } else {
                since + 3
            };
            let finer = if layer <= soon { divided(&back)? } else { None };
            let next = [(Some(back), cuts, since), (finer, cuts + 1, layer)];
            for (lights, cuts, since) in next {
                if let Some(lights) = lights.filter(|l| !l.is_empty()) {
                    nodes.push(Node {
                        lights,
                        before: Some(i),
                        layer,
                        divided: cuts,
                        since,
                        fine,
                    });
                }
            }
        }
        i += 1;
    }
    Ok(nodes)
}

/// What the floor of `light` leaves open for the light that comes from behind:
/// all but a ledge, a narrower one or none where that would shut it.
fn ledged<F>(light: &Light<F>) -> Result<Vec<Shape>, OpError> {
    let wide = (2.0 * light.step(1.0)).min(LEDGE);
    let ledge = [wide, wide / 2.0]
        .into_iter()
        .find(|l| fits(&light.shape, l + WORTH));
    match ledge {
        Some(ledge) => offset(&light.shape, -crate::lace::round(ledge), TOL),
        None => Ok(light.shape.clone()),
    }
}

/// Deals the `kinds` out to the layers that share them with the one at
/// `place`.
///
/// # Errors
/// A geometry failure.
pub(crate) fn sunk<F: Figure>(kinds: Vec<Kind<F>>, place: Place) -> Result<Vec<Sunk>, OpError> {
    let layers = usize::try_from(place.of).unwrap_or(1).max(1);
    let mut all: Vec<Arc<Vec<Node<F>>>> = Vec::new();
    let mut parts = Vec::new();
    for (i, kind) in kinds.iter().enumerate() {
        let same = kinds[..i]
            .iter()
            .position(|k| Arc::ptr_eq(&k.light, &kind.light));
        let nodes = match same {
            Some(j) => Arc::clone(&all[j]),
            None => Arc::new(ways(kind, place)?),
        };
        #[expect(clippy::cast_precision_loss, reason = "µm² of a piece, and few copies")]
        let areas: Vec<f64> = nodes
            .iter()
            .map(|n| total_area2(&open(&n.lights)) as f64 / 2.0 * kind.turns.len() as f64)
            .collect();
        let most = nodes.iter().map(|n| n.divided).max().unwrap_or(0);
        let way = |(k, n): (usize, &Node<F>)| {
            // Its floor, and a step round it on each layer in front of that.
            let mut shows = vec![0.0; layers];
            let (mut at, mut behind) = (Some(k), 0.0);
            while let Some(k) = at {
                let on = usize::try_from(nodes[k].layer).unwrap_or(0);
                if let Some(s) = shows.get_mut(on) {
                    *s = areas[k] - behind;
                }
                behind = areas[k];
                at = nodes[k].before;
            }
            Way {
                on: usize::try_from(n.layer).unwrap_or(0),
                shows,
                worse: kind.bare * f64::from(most - n.divided),
            }
        };
        let near = |j: usize| j != i && (kind.beside.contains(&j) || kinds[j].beside.contains(&i));
        parts.push(Part {
            ways: nodes.iter().enumerate().map(way).collect(),
            beside: (0..kinds.len()).filter(|&j| near(j)).collect(),
        });
        all.push(nodes);
    }
    let dealt = deal(&parts, 1);
    kinds
        .into_iter()
        .zip(all)
        .zip(dealt)
        .map(|((kind, nodes), way)| {
            let mut down = Vec::new();
            let mut at = way;
            while let Some(k) = at {
                down.push(open(&nodes[k].lights));
                at = nodes[k].before;
            }
            down.reverse();
            let mut lit = Vec::new();
            for l in way.iter().flat_map(|&k| &nodes[k].lights) {
                lit.extend(ledged(l)?);
            }
            Ok(Sunk {
                turns: kind.turns,
                open: down,
                lit,
            })
        })
        .collect()
}

/// `shapes` turned by `by` radians about the middle.
pub(crate) fn turned(shapes: &[Shape], by: f64) -> Vec<Shape> {
    let (c, s) = (libm::cos(by), libm::sin(by));
    let turn = |p: &Point| {
        let (x, y) = (f64::from(p.x), f64::from(p.y));
        Point::new(
            crate::lace::round(x * c - y * s),
            crate::lace::round(x * s + y * c),
        )
    };
    let ring = |r: &Vec<Point>| r.iter().map(turn).collect();
    shapes
        .iter()
        .map(|s| s.iter().map(ring).collect())
        .collect()
}

/// What's open on the layer at `place`.
pub(crate) fn glass(all: &[Sunk], place: Place) -> Vec<Shape> {
    let behind = usize::try_from(place.behind).unwrap_or(0);
    let one = |s: &'_ Sunk| -> Vec<Shape> {
        match behind.cmp(&s.open.len()) {
            Ordering::Less => s.open[behind].clone(),
            Ordering::Equal if place.lit => s.lit.clone(),
            // Behind the ledge it's as open as in front, for light from the
            // side.
            Ordering::Greater if place.lit => s.open.first().cloned().unwrap_or_default(),
            _ => Vec::new(),
        }
    };
    all.iter()
        .flat_map(|s| {
            let shapes = one(s);
            s.turns.iter().flat_map(move |&t| turned(&shapes, t))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ll_core::ops::{Bool, boolean};

    fn sized(side: i32, tall: i32) -> Vec<Point> {
        vec![
            Point::new(0, 0),
            Point::new(side, 0),
            Point::new(side, tall),
            Point::new(0, tall),
        ]
    }

    #[test]
    fn a_circle_fits_where_there_is_room_for_it() {
        let strip = [vec![sized(50_000, 10_000)]];
        assert!(fits(&strip, 4_960.0) && !fits(&strip, 5_001.0));
        // Round a hole in the middle, the corners have the most room: there
        // the circle touches two sides and the hole's corner.
        let mut hole = sized(20_000, 20_000);
        hole.reverse();
        for p in &mut hole {
            (p.x, p.y) = (p.x + 10_000, p.y + 10_000);
        }
        let frame = [vec![sized(40_000, 40_000), hole]];
        assert!(fits(&frame, 5_820.0) && !fits(&frame, 5_860.0));
        // One of several is enough, and nothing has no room.
        let both = [strip[0].clone(), frame[0].clone()];
        assert!(fits(&both, 5_820.0));
        assert!(!fits(&[], 1.0));
    }

    /// What's open on each of `of` layers, the front one first: every
    /// opening inside one of the layer in front, and every layer with some
    /// wood to show in it.
    pub(crate) fn go_down<E: core::fmt::Debug>(
        sunk: impl Fn(Place) -> Result<Arc<Vec<Sunk>>, E>,
        (of, lit): (u32, bool),
    ) -> Vec<Vec<Shape>> {
        let area = |s: &[Shape]| total_area2(s) / 2;
        let open: Vec<Vec<Shape>> = (0..of)
            .map(|behind| {
                let place = Place { behind, of, lit };
                glass(&sunk(place).unwrap(), place)
            })
            .collect();
        let all = sunk(Place { behind: 0, of, lit }).unwrap();
        for s in all.iter() {
            assert!((1..=usize::try_from(of).unwrap()).contains(&s.open.len()));
            // Its floor lets light through each of its openings.
            for one in s.open.last().unwrap() {
                let one = std::slice::from_ref(one);
                let through = boolean(one, &s.lit, Bool::Intersect).unwrap();
                assert!(area(&through) > 0 && area(&through) <= area(one));
            }
            for (front, back) in s.open.iter().zip(&s.open[1..]) {
                let front = offset(front, 5, TOL).unwrap();
                let beyond = boolean(back, &front, Bool::Difference).unwrap();
                assert!(area(&beyond) < 1_000, "{} µm² beyond", area(&beyond));
            }
        }
        for k in 0..open.len() {
            let floors = all.iter().filter(|s| s.open.len() == k);
            let steps = all.iter().filter(|s| s.open.len() > k);
            let shown = floors.map(|s| area(s.open.last().unwrap())).chain(
                steps
                    .filter(|_| k > 0)
                    .map(|s| area(&s.open[k - 1]) - area(&s.open[k])),
            );
            assert!(k == 0 || shown.sum::<i64>() > 0, "nothing of layer {k}");
        }
        open
    }
}
