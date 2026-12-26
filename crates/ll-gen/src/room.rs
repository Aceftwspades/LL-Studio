//! The place there is for a figure in a piece's window: all of a round one,
//! and in a shape of one's own, or a rectangle whose pattern runs to its
//! frame, about the largest circle inside it.
//! It's what a figure is fitted to (`fit` in [`crate::sdf`]) and what its
//! steps are shared out over ([`crate::level`]).

use crate::level::spread;
use ll_model::project::Outline;

/// A place, µm, y down the piece.
type P = (f64, f64);

/// How much larger a figure's window is taken than the largest circle in a
/// shape of one's own: figures keep a fifth or more of their window clear for
/// the steps round them, and those can run on into the shape's corners.
const FURTHER: f64 = 1.25;

/// The window of a piece, and the round place in it.
#[derive(Clone, Debug)]
pub(crate) struct Room {
    /// How far out from (0, 0) patterns are drawn, µm: the radius of a round
    /// window.
    pub(crate) reach: f64,
    /// The middle of the place.
    pub(crate) at: P,
    /// Its radius, µm.
    pub(crate) r: f64,
    /// The outline, if it isn't round, and how wide its frame is, µm.
    drawn: Option<(Vec<P>, f64)>,
}

impl Room {
    /// A round window `r` µm in radius.
    pub(crate) fn round(r: f64) -> Self {
        Self {
            reach: r,
            at: (0.0, 0.0),
            r,
            drawn: None,
        }
    }

    /// The window of `outline`, inside a rim `rim` µm wide (one whose pattern
    /// runs to its frame has that).
    pub(crate) fn of(outline: &Outline, rim: i32) -> Self {
        let round = Self::round(f64::from(outline.pattern_diameter() / 2 - rim));
        let Some(frame) = outline.frame() else {
            return round;
        };
        let to = |&(x, y): &(i32, i32)| (f64::from(x), f64::from(y));
        let ring: Vec<P> = match &crate::landscape::rough(outline) {
            Outline::Silhouette { points, .. } => points.iter().map(to).collect(),
            o => corners(o.size(), 0).iter().map(to).collect(),
        };
        let frame = f64::from(frame.get());
        let (at, r) = largest(&ring);
        Self {
            at,
            r: ((r - frame) * FURTHER).clamp(1_000.0, round.reach.max(1_000.0)),
            drawn: Some((ring, frame)),
            ..round
        }
    }

    /// Places spread evenly over the window.
    pub(crate) fn places(&self) -> impl Iterator<Item = P> + '_ {
        spread(self.reach).filter(|p| {
            self.drawn
                .as_ref()
                .is_none_or(|(ring, frame)| inside_by(ring, *p) >= *frame)
        })
    }
}

/// The corners of a rectangle `size` µm wide and high, `by` µm in from its
/// sides.
pub(crate) fn corners(size: (i32, i32), by: i32) -> [(i32, i32); 4] {
    let (x, y) = (size.0 / 2 - by, size.1 / 2 - by);
    [(x, -y), (x, y), (-x, y), (-x, -y)]
}

/// How far inside `ring` the place `p` is, µm: less than 0 outside it.
fn inside_by(ring: &[P], p: P) -> f64 {
    let (mut inside, mut near) = (false, f64::MAX);
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (px, py) = (p.0 - a.0, p.1 - a.1);
        if (a.1 > p.1) != (b.1 > p.1) && px < py / dy * dx {
            inside = !inside;
        }
        let along = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
        let (ox, oy) = (px - along * dx, py - along * dy);
        near = near.min(ox * ox + oy * oy);
    }
    if inside { near.sqrt() } else { -near.sqrt() }
}

/// The middle and the radius of about the largest circle in `ring`: one
/// nearer (0, 0) rather than one a little larger, so a heart's figure isn't
/// in one of its lobes.
fn largest(ring: &[P]) -> (P, f64) {
    /// As much off the best as doesn't matter, µm.
    const NEAR: f64 = 500.0;
    /// How much smaller it may be for being this much nearer.
    const NEARER: f64 = 0.25;
    let worth = |p: P| inside_by(ring, p) - NEARER * libm::hypot(p.0, p.1);
    let half = ring
        .iter()
        .fold(0.0, |m: f64, p| m.max(p.0.abs()).max(p.1.abs()));
    // The most a place in a square may be worth, from its middle's worth.
    let most = |worth: f64, half: f64| worth + half * core::f64::consts::SQRT_2 * (1.0 + NEARER);
    let mut best = ((0.0, 0.0), worth((0.0, 0.0)));
    let mut squares = vec![(most(best.1, half), best.0, half)];
    // The most promising square is looked at closer, in quarters.
    while let Some(k) = (0..squares.len()).max_by(|a, b| squares[*a].0.total_cmp(&squares[*b].0)) {
        let (promise, (x, y), half) = squares.swap_remove(k);
        if promise <= best.1 + NEAR {
            break;
        }
        let half = half / 2.0;
        for (dx, dy) in [(-half, -half), (half, -half), (-half, half), (half, half)] {
            let p = (x + dx, y + dy);
            let w = worth(p);
            if w > best.1 {
                best = (p, w);
            }
            squares.push((most(w, half), p, half));
        }
    }
    (best.0, inside_by(ring, best.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::units::Um;
    use std::sync::Arc;

    fn drawn(points: Vec<(i32, i32)>, frame: i64) -> Room {
        let um = |v: i64| Um::new_checked(v).unwrap();
        let span = |f: fn(&(i32, i32)) -> i32| {
            let of = points.iter().map(f);
            i64::from(of.clone().max().unwrap() - of.min().unwrap())
        };
        let outline = Outline::Silhouette {
            w: um(span(|p| p.0)),
            h: um(span(|p| p.1)),
            frame: um(frame),
            points: Arc::new(points),
            regions: Arc::default(),
        };
        Room::of(&outline, 18_000)
    }

    #[test]
    fn a_figure_has_the_largest_circle_in_a_shape_of_ones_own() {
        // A right-angled triangle with legs of 200 mm: its inscribed circle is
        // 200·(1 − 1/√2) = 58.6 mm in radius, as far from both legs.
        let t = drawn(
            vec![
                (-100_000, 100_000),
                (100_000, 100_000),
                (-100_000, -100_000),
            ],
            18_000,
        );
        let r = t.r / FURTHER + 18_000.0;
        // One a little nearer the middle will do.
        assert!((55_000.0..58_700.0).contains(&r), "{r}");
        assert!(t.at.0 < -35_000.0 && t.at.1 > 35_000.0, "{:?}", t.at);
        // Half the triangle's inside its frame, or so, and nothing else.
        let places: Vec<P> = t.places().collect();
        assert!(places.iter().all(|p| p.0 > -82_000.0 && p.1 < 82_000.0));
        assert!(places.len() > 300, "{}", places.len());
    }

    #[test]
    fn a_figure_stands_in_the_middle_of_a_rectangle() {
        let um = |v: i64| Um::new_checked(v).unwrap();
        let rect = |frame| Outline::RoundedRect {
            w: um(280_000),
            h: um(200_000),
            r: um(12_000),
            frame,
        };
        // Up to its frame: 244 × 164 mm of it.
        let all = Room::of(&rect(Some(um(18_000))), 18_000);
        assert_eq!(all.at, (0.0, 0.0));
        assert!((all.r - 82_000.0 * FURTHER).abs() < 1.0, "{}", all.r);
        let places: Vec<P> = all.places().collect();
        let far = |f: fn(&P) -> f64| places.iter().map(f).fold(0.0, f64::max);
        let (x, y) = (far(|p| p.0.abs()), far(|p| p.1.abs()));
        assert!((115_000.0..=122_000.0).contains(&x), "{x}");
        assert!((75_000.0..=82_000.0).contains(&y), "{y}");
        // In a circle: as a round piece 200 mm across.
        let round = Room::of(&rect(None), 18_000);
        assert!((round.reach - 82_000.0).abs() < 1.0 && round.drawn.is_none());
    }

    #[test]
    fn a_figure_stays_in_the_middle_of_two_lobes() {
        // Two squares of 100 mm joined by a bridge 80 mm high.
        let lobes = [
            (-110, -50),
            (-10, -50),
            (-10, -40),
            (10, -40),
            (10, -50),
            (110, -50),
            (110, 50),
            (10, 50),
            (10, 40),
            (-10, 40),
            (-10, 50),
            (-110, 50),
        ];
        let two = drawn(lobes.map(|(x, y)| (x * 1_000, y * 1_000)).to_vec(), 10_000);
        assert!(two.at.0.abs() < 2_000.0, "{:?}", two.at);
        // A round piece has all of its window.
        let round = Room::of(
            &Outline::Circle {
                diameter: Um::new_checked(200_000).unwrap(),
            },
            18_000,
        );
        assert_eq!(round.at, (0.0, 0.0));
        assert!((round.r - 82_000.0).abs() < 1.0 && (round.reach - round.r).abs() < 1.0);
    }
}
