//! **Which side is water** (PLAN M7): a coast, or a river or lake that the
//! map file has only part of ([`ll_model::geo::Shore`]), is lines that
//! needn't close. Across a street map's window they part land from water.
//!
//! - **Two kinds of place:** each line is cut off at a circle round the
//!   window, and each stretch of it, edge to edge, is closed along that
//!   circle, whichever way round. Read even–odd together, these outlines
//!   tell the places with an odd number of lines round them from the rest,
//!   and every line has the one kind on one side and the other on the other,
//!   whatever the lines' number, order and direction. No line needs to find
//!   the next one along the edge, so nothing spills when one is missing or
//!   crosses another: there's a patch the wrong way round, no more.
//! - **A line that ends inside** (the file stops there) goes on straight
//!   outward, away from the middle.
//! - **Which kind is water:** the lines mapped with the water on their right
//!   say. Their longest sides vote, so one drawn the wrong way round is
//!   outvoted. Where there's no such line, as with one bank of a river, it's
//!   the kind with fewer roads for its size.
//! - **When a line is missing** that should part a town from the sea, the
//!   town would be under water. So the share of the roads there is told too.

use ll_core::geom::Point;
use ll_core::ops::{Bool, OpError, Shape, boolean, even_odd, total_area2};

type P = (f64, f64);

/// How many sides vote, the longest.
const VOTES: usize = 100;

/// How far to the right of a side its vote looks, µm.
const BESIDE: f64 = 30.0;

/// Roads are felt for water every so far, µm.
const STEP: f64 = 1_000.0;

/// A shore on the piece, µm, y down.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lines {
    /// Lines with the water on their right.
    pub(crate) sided: Vec<Vec<P>>,
    /// Lines with the water on one side of them, it isn't known which.
    pub(crate) open: Vec<Vec<P>>,
}

/// What a shore makes of the circle round the window.
#[derive(Clone, Debug, Default)]
pub(crate) struct Side {
    /// Its water.
    pub(crate) water: Vec<Shape>,
    /// How much of the length of the roads there lies in it, 0 to 1.
    pub(crate) under: f64,
    /// Where its lines end inside.
    pub(crate) ends: Vec<P>,
}

#[expect(clippy::cast_possible_truncation, reason = "µm on a piece")]
fn pt((x, y): P) -> Point {
    Point::new(x.round() as i32, y.round() as i32)
}

fn far((x, y): P) -> f64 {
    libm::hypot(x, y)
}

/// The stretches of `line` inside the circle `r` round (0, 0), each from
/// edge to edge. One that ends inside goes on straight outward from there,
/// and its end is added to `ends`.
fn across(line: &[P], r: f64, ends: &mut Vec<P>) -> Vec<Vec<P>> {
    let outward = |p: P| {
        let l = far(p).max(1.0);
        (p.0 * r / l, p.1 * r / l)
    };
    let mut out = Vec::new();
    // The stretch so far; none outside the circle.
    let mut at: Vec<P> = Vec::new();
    if let Some(&p) = line.first()
        && far(p) < r
    {
        ends.push(p);
        at = vec![outward(p), p];
    }
    for s in line.windows(2) {
        let (p, q) = (s[0], s[1]);
        let d = (q.0 - p.0, q.1 - p.1);
        let a = d.0 * d.0 + d.1 * d.1;
        if a < 1e-6 {
            continue;
        }
        // Where the side's own straight line comes in and goes out, from 0
        // at `p` to 1 at `q`.
        let b = p.0 * d.0 + p.1 * d.1;
        let under = b * b - a * (p.0 * p.0 + p.1 * p.1 - r * r);
        let (comes, goes) = if under > 0.0 {
            ((-b - under.sqrt()) / a, (-b + under.sqrt()) / a)
        } else {
            (1.0, 0.0)
        };
        let on = |t: f64| (p.0 + t * d.0, p.1 + t * d.1);
        if at.is_empty() {
            if comes >= 1.0 || goes <= 0.0 {
                continue;
            }
            at.push(on(comes.max(0.0)));
        }
        if goes < 1.0 {
            at.push(on(goes.max(0.0)));
            out.push(std::mem::take(&mut at));
        } else {
            at.push(q);
        }
    }
    if let Some(&p) = at.last() {
        ends.push(p);
        at.push(outward(p));
        out.push(at);
    }
    out
}

/// Corners along the circle `r` round (0, 0) from the angle `a` on to `b`.
fn arc(r: f64, a: f64, b: f64) -> impl Iterator<Item = Point> {
    let step = core::f64::consts::TAU / 180.0;
    let first = (a / step).floor() + 1.0;
    (0..=180)
        .map(move |k| (first + f64::from(k)) * step)
        .take_while(move |&t| t < b)
        .map(move |t| pt((r * libm::cos(t), r * libm::sin(t))))
}

/// `stretch`, from edge to edge of the circle `r`, closed along it.
fn closed(stretch: &[P], r: f64) -> Vec<Point> {
    let mut ring: Vec<Point> = stretch.iter().map(|&p| pt(p)).collect();
    if let (Some(first), Some(last)) = (stretch.first(), stretch.last()) {
        let (a, mut b) = (libm::atan2(last.1, last.0), libm::atan2(first.1, first.0));
        if b <= a {
            b += core::f64::consts::TAU;
        }
        ring.extend(arc(r, a, b));
    }
    ring.dedup();
    ring
}

/// Whether `p` is in `shapes`.
pub(crate) fn holds(shapes: &[Shape], p: P) -> bool {
    let crossed = shapes.iter().flatten().map(|ring| {
        let sides = ring.iter().zip(ring.iter().cycle().skip(1));
        sides
            .filter(|&(a, b)| {
                let (a, b) = (
                    (f64::from(a.x), f64::from(a.y)),
                    (f64::from(b.x), f64::from(b.y)),
                );
                (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)
            })
            .count()
    });
    crossed.sum::<usize>() % 2 == 1
}

/// Places along `line`, a [`STEP`] apart.
fn along(line: &[P]) -> impl Iterator<Item = P> + '_ {
    line.windows(2).flat_map(|s| {
        let (p, q) = (s[0], s[1]);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a road's length in steps"
        )]
        let n = (far((q.0 - p.0, q.1 - p.1)) / STEP).ceil() as u32;
        (0..n).map(move |k| {
            let t = (f64::from(k) + 0.5) / f64::from(n);
            (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1))
        })
    })
}

/// The water that `shore` is the edge of, inside the circle `r` round
/// (0, 0). `roads` are the place's, on the piece as the shore is.
pub(crate) fn water(shore: &Lines, r: f64, roads: &[Vec<P>]) -> Result<Side, OpError> {
    let mut ends = Vec::new();
    let mut rings: Vec<Vec<Point>> = Vec::new();
    // Each side with the water on its right: its length, and a place there.
    let mut votes: Vec<(f64, P)> = Vec::new();
    let sided = shore.sided.iter().map(|l| (l, true));
    for (line, known) in sided.chain(shore.open.iter().map(|l| (l, false))) {
        let round = line.len() >= 4 && line.first() == line.last();
        let start = line.iter().position(|&p| far(p) >= r);
        let mut vote = |stretch: &[P]| {
            for s in stretch.windows(2).filter(|_| known) {
                let d = (s[1].0 - s[0].0, s[1].1 - s[0].1);
                let l = far(d);
                if l > 0.0 {
                    let mid = ((s[0].0 + s[1].0) / 2.0, (s[0].1 + s[1].1) / 2.0);
                    let right = (mid.0 - BESIDE * d.1 / l, mid.1 + BESIDE * d.0 / l);
                    votes.push((l, right));
                }
            }
        };
        let stretches = match start {
            // Round something, all of it inside.
            None if round => {
                vote(line);
                let mut ring: Vec<Point> = line.iter().skip(1).map(|&p| pt(p)).collect();
                ring.dedup();
                rings.push(ring);
                continue;
            }
            // Round something, begun again where it's outside.
            Some(k) if round => {
                let again = [&line[k..line.len() - 1], &line[..=k]].concat();
                across(&again, r, &mut ends)
            }
            _ => across(line, r, &mut ends),
        };
        for s in &stretches {
            vote(s);
            rings.push(closed(s, r));
        }
    }
    rings.retain(|ring| ring.len() >= 3);
    if rings.is_empty() {
        return Ok(Side {
            ends,
            ..Side::default()
        });
    }
    let disc: Vec<Shape> = vec![vec![arc(r, 0.0, core::f64::consts::TAU + 1e-9).collect()]];
    let odd = boolean(&even_odd(&rings)?, &disc, Bool::Intersect)?;
    let even = boolean(&disc, &odd, Bool::Difference)?;
    let on_roads: Vec<P> = roads
        .iter()
        .flat_map(|l| along(l))
        .filter(|&p| far(p) < r)
        .collect();
    let in_odd = on_roads.iter().filter(|&&p| holds(&odd, p)).count();
    let in_even = on_roads.len() - in_odd;
    let odd_is_wet = if votes.is_empty() {
        // Fewer for its size, in whole numbers: places × area.
        let roads_in = |n: usize, area: i64| n as u128 * u128::from(area.unsigned_abs());
        roads_in(in_odd, total_area2(&even)) <= roads_in(in_even, total_area2(&odd))
    } else {
        votes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let said = votes.iter().take(VOTES);
        said.map(|&(l, p)| if holds(&odd, p) { l } else { -l })
            .sum::<f64>()
            > 0.0
    };
    let (water, under) = if odd_is_wet {
        (odd, in_odd)
    } else {
        (even, in_even)
    };
    #[expect(clippy::cast_precision_loss, reason = "a share")]
    let under = under as f64 / on_roads.len().max(1) as f64;
    Ok(Side { water, under, ends })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::rng::Rng;

    const R: f64 = 100_000.0;

    fn only(sided: &[Vec<P>], open: &[Vec<P>], roads: &[Vec<P>]) -> Vec<Shape> {
        let shore = Lines {
            sided: sided.to_vec(),
            open: open.to_vec(),
        };
        let side = water(&shore, R, roads).unwrap();
        assert_eq!(side.ends, Vec::new());
        side.water
    }

    /// Whether each of the places is water.
    fn wet(water: &[Shape], at: &[(i32, i32)]) -> Vec<bool> {
        at.iter()
            .map(|&(x, y)| holds(water, (f64::from(x) * 1e3, f64::from(y) * 1e3)))
            .collect()
    }

    fn turned(line: &[P]) -> Vec<P> {
        line.iter().rev().copied().collect()
    }

    /// A ring round (x, y), clockwise as seen (y down).
    fn ring(x: f64, y: f64, r: f64) -> Vec<P> {
        (0..=60)
            .map(|k| {
                let a = core::f64::consts::TAU * f64::from(k % 60) / 60.0;
                (x + r * libm::cos(a), y + r * libm::sin(a))
            })
            .collect()
    }

    /// (west, middle, east) of the window.
    const PLACES: [(i32, i32); 3] = [(-80, 0), (0, 0), (80, 0)];

    #[test]
    fn a_coast_has_the_sea_on_its_right() {
        // Going north (up, so −y) past the middle's east.
        let coast = vec![(40e3, 150e3), (45e3, 10e3), (40e3, -150e3)];
        let sea = only(std::slice::from_ref(&coast), &[], &[]);
        assert_eq!(wet(&sea, &PLACES), [false, false, true]);
        let sea = only(&[turned(&coast)], &[], &[]);
        assert_eq!(wet(&sea, &PLACES), [true, true, false]);
        // A strait between two coasts, and a neck of land between two seas.
        let west = vec![(-45e3, -150e3), (-40e3, 150e3)];
        let strait = [turned(&coast), turned(&west)];
        assert_eq!(wet(&only(&strait, &[], &[]), &PLACES), [false, true, false]);
        let neck = [coast.clone(), west];
        assert_eq!(wet(&only(&neck, &[], &[]), &PLACES), [true, false, true]);
    }

    #[test]
    fn an_island_has_the_sea_all_round_it() {
        // Anticlockwise as seen, and a coast far off that says nothing here.
        let island = turned(&ring(0.0, 0.0, 30e3));
        let off = vec![(500e3, 500e3), (500e3, -500e3)];
        let sea = only(&[island.clone(), off], &[], &[]);
        assert_eq!(wet(&sea, &PLACES), [true, false, true]);
        // A lake in a wide land, mapped as a coast is.
        assert_eq!(
            wet(&only(&[turned(&island)], &[], &[]), &PLACES),
            [false, true, false]
        );
        // An island half off the map, and another, off a coast.
        let half = turned(&ring(100e3, 0.0, 40e3));
        let coast = vec![(-60e3, 150e3), (-60e3, -150e3)];
        let all = [half, coast, island];
        let places = [(-80, 0), (-45, 0), (0, 0), (45, 0), (80, 0)];
        let sea = [false, true, false, true, false];
        assert_eq!(wet(&only(&all, &[], &[]), &places), sea);
        // One of them drawn the wrong way round is outvoted.
        let [half, coast, island] = all;
        let wrong = [half, coast, turned(&island)];
        assert_eq!(wet(&only(&wrong, &[], &[]), &places), sea);
    }

    #[test]
    fn roads_say_which_side_of_a_bank_is_dry() {
        // A river across the middle, its banks mapped any way round.
        let bank = |y: f64| vec![(-150e3, y), (0.0, y + 5e3), (150e3, y)];
        let streets: Vec<Vec<P>> = [-70e3, -50e3, 50e3, 70e3]
            .map(|y| vec![(-90e3, y), (90e3, y)])
            .to_vec();
        let bridge = vec![(0.0, -90e3), (0.0, 90e3)];
        let roads = [streets.clone(), vec![bridge.clone()]].concat();
        let river = only(&[], &[bank(-20e3), turned(&bank(20e3))], &roads);
        let down = [(0, -80), (30, 0), (0, 80)];
        assert_eq!(wet(&river, &down), [false, true, false]);
        // Only its north bank is in the file, and the streets on that side.
        let north = [streets[..2].to_vec(), vec![bridge]].concat();
        let river = only(&[], &[bank(-20e3)], &north);
        assert_eq!(wet(&river, &down), [false, true, true]);
        // A coast that has them all on its wet side says so.
        let coast = Lines {
            sided: vec![vec![(-150e3, 80e3), (150e3, 80e3)]],
            open: Vec::new(),
        };
        assert!(water(&coast, R, &north).unwrap().under < 0.1);
        let wrong = Lines {
            sided: vec![vec![(150e3, 80e3), (-150e3, 80e3)]],
            open: Vec::new(),
        };
        assert!(water(&wrong, R, &north).unwrap().under > 0.9);
        // An island in it says so by itself, without any road.
        let island = turned(&ring(30e3, 0.0, 8e3));
        let river = only(&[island], &[bank(-20e3), bank(20e3)], &[]);
        assert_eq!(
            wet(&river, &[(0, -80), (0, 0), (30, 0)]),
            [false, true, false]
        );
    }

    #[test]
    fn a_line_that_ends_inside_goes_on_outward() {
        // A coast from the north that stops short of the middle.
        let coast = Lines {
            sided: vec![vec![(10e3, -150e3), (10e3, -20e3), (0.0, 0.0), (0.0, 30e3)]],
            open: Vec::new(),
        };
        let side = water(&coast, R, &[]).unwrap();
        assert_eq!(side.ends.len(), 1);
        assert!((side.ends[0].1 - 30e3).abs() < 1.0);
        // Southward, so the sea is in the west.
        assert_eq!(
            wet(&side.water, &[(-50, -50), (-10, 90), (10, 90), (50, 0)]),
            [true, true, false, false]
        );
    }

    /// Made-up lands: islands anywhere, over one another and off the map.
    /// Their outlines are cut into ways, and those that stay off the map
    /// aren't in the file. The sea must be all that isn't land.
    #[test]
    fn the_sea_is_what_no_land_covers() {
        for seed in 0..60 {
            let mut rng = Rng::new(seed);
            let lands: Vec<Shape> = (0..1 + rng.below(9))
                .map(|_| {
                    let (x, y) = (rng.range_f64(-1.3, 1.3) * R, rng.range_f64(-1.3, 1.3) * R);
                    let size = rng.range_f64(0.05, 0.9) * R;
                    let bumps: Vec<f64> = (0..24).map(|_| rng.range_f64(0.6, 1.0)).collect();
                    let corner = |k: usize| {
                        #[expect(clippy::cast_precision_loss, reason = "24 corners")]
                        let a = core::f64::consts::TAU * k as f64 / 24.0;
                        let r = size * bumps[k];
                        pt((x + r * libm::cos(a), y + r * libm::sin(a)))
                    };
                    vec![(0..24).map(corner).collect()]
                })
                .collect();
            let land = boolean(&lands, &[], Bool::Union).unwrap();
            // The land is inside a ring that's clockwise as seen (positive,
            // y down), and a coast has it on the left: turned round.
            let mut sided: Vec<Vec<P>> = Vec::new();
            for ring in land.iter().flatten() {
                let n = ring.len();
                let mut line: Vec<P> = (0..=n)
                    .map(|k| ring[(n - k) % n])
                    .map(|p| (f64::from(p.x), f64::from(p.y)))
                    .collect();
                let start = line.iter().position(|&p| far(p) > 1.2 * R);
                if let Some(k) = start {
                    // Cut where it's off the map, and what's off it left out.
                    line = [&line[k..n], &line[..=k]].concat();
                    let mut way: Vec<P> = Vec::new();
                    for (k, &p) in line.iter().enumerate() {
                        way.push(p);
                        if far(p) > 1.2 * R {
                            let was = std::mem::take(&mut way);
                            if was.len() > 1 {
                                sided.push(was);
                            }
                            if k + 1 < line.len() {
                                way.push(p);
                            }
                        }
                    }
                } else {
                    sided.push(line);
                }
            }
            let known = sided.iter().any(|l| {
                let mut ends = Vec::new();
                let round = l.first() == l.last();
                round && l.iter().all(|&p| far(p) < R) || !across(l, R, &mut ends).is_empty()
            });
            let shore = Lines {
                sided,
                open: Vec::new(),
            };
            let side = water(&shore, R, &[]).unwrap();
            assert_eq!(side.ends, Vec::new(), "seed {seed}");
            let sea = side.water;
            if !known {
                assert_eq!(sea, Vec::<Shape>::new(), "seed {seed}");
                continue;
            }
            let disc: Vec<Shape> = vec![vec![arc(R, 0.0, core::f64::consts::TAU + 1e-9).collect()]];
            let want = boolean(&disc, &land, Bool::Difference).unwrap();
            let off = total_area2(&boolean(&want, &sea, Bool::Difference).unwrap())
                + total_area2(&boolean(&sea, &want, Bool::Difference).unwrap());
            // Rounding to whole µm along the edges, no more: 1 mm² in 31,000.
            assert!(off < 2_000_000, "seed {seed}: {off}");
        }
    }
}
