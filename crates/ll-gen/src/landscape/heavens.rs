//! What's cut through a scene's sky: the sun, on its own or with rings round
//! it; a crescent moon and stars; birds ([`super::birds`]).
//!
//! - **Rings:** the sky is several layers deep there. Each has the sun's
//!   opening, a ring's width wider than the one behind it, so it goes down to
//!   the sun in steps. Where a wide one reaches the window's edge it stops.
//! - **Moon:** a crescent, lit from below and from the near side of the
//!   window, as the moon is after sunset.
//! - **Stars:** round holes of two sizes, and one in five a spark with four
//!   points, spread by dart throwing over the sky down to a height, clear of
//!   the moon, the birds, the window's edge and each other.

use super::{
    FINE, Flock, Hilltops, P2, Plan, ROUGH, Room, Sun, Window, birds_in, crossing, nearest_on,
    stretches, window,
};
use crate::lace::circle;
use crate::tidy::past;
use ll_core::flatten::{area2, flatten};
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, OpError, Shape, boolean, offset};
use ll_model::project::Outline;
use ll_model::rng::Rng;

/// One layer of a scene's sky.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heavens {
    /// Solid frame round the window, µm.
    pub rim: i32,
    /// The wood kept between one hole and the next, µm.
    pub wall: i32,
    /// The sun's radius, or the moon's, µm (0: neither).
    pub sun: i32,
    /// Where it is, ‰ of the window across and down.
    pub at: (i32, i32),
    /// Across the whole window, as [`super::Spec::whole`] says.
    pub whole: bool,
    /// It's a crescent moon.
    pub crescent: bool,
    /// How much wider than the sun its opening is on this layer, all round,
    /// µm.
    pub ring: i32,
    /// The same on the sky's front layer.
    pub widest: i32,
    /// The stars.
    pub stars: Stars,
    /// The birds.
    pub flock: Flock,
}

/// Stars in a scene's sky.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stars {
    /// How many there are, if there's room for them.
    pub count: u32,
    /// The largest from point to point, µm.
    pub size: i32,
    /// How far down the window they go, ‰.
    pub down: i32,
}

/// The holes of a layer of the sky.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Openings {
    /// The round ones.
    pub round: Vec<Contour>,
    /// The others.
    pub shapes: Vec<Shape>,
}

/// `sun`'s disc as a polygon.
fn disc(sun: Sun, tol: i32) -> Shape {
    let mut ring = flatten(&sun.disc(), tol);
    if area2(&ring) < 0 {
        ring.reverse();
    }
    vec![ring]
}

/// `holes` without what's narrower than a gap.
fn opened(holes: &[Shape], min_gap: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    let half = min_gap / 2 + past(tol);
    offset(&offset(holes, -half, tol)?, half, tol)
}

impl Heavens {
    /// What this layer has cut through it; `None` if the sun has no room.
    ///
    /// # Errors
    /// A geometry failure.
    pub fn cut(
        &self,
        outline: &Outline,
        min_gap: i32,
        tol: i32,
    ) -> Result<Option<Openings>, OpError> {
        let win = window(outline, self.rim, tol).map(|w| w.measured(self.whole));
        let sun = win
            .as_ref()
            .and_then(|w| w.sun(self.at, self.sun, self.wall, tol));
        if self.sun > 0 && sun.is_none() {
            return Ok(None);
        }
        let Some(win) = win else {
            return Ok(Some(Openings::default()));
        };
        let mut out = Openings::default();
        if let Some(sun) = sun {
            let open = Sun {
                r: sun.r + self.ring,
                ..sun
            };
            if self.crescent {
                out.shapes = crescent(&win, open, min_gap, tol)?;
            } else if self.ring == 0 || win.clear_of_edge(open) {
                out.round.push(open.disc());
            } else {
                let kept = boolean(&[disc(open, tol)], &win.shapes, Bool::Intersect)?;
                out.shapes = opened(&kept, min_gap, tol)?;
            }
        }
        // The same birds and stars on every layer of the sky, clear of the
        // widest opening, so one can look through all of them.
        let widest = sun.map(|s| Sun {
            r: s.r + self.widest.max(self.ring),
            ..s
        });
        let birds = birds_in(&win, widest, &self.flock, min_gap, self.wall, tol)?;
        self.stars(&win, widest, &birds, min_gap, &mut out);
        out.shapes.extend(birds);
        Ok(Some(out))
    }

    /// Puts the stars in `out`.
    fn stars(
        &self,
        win: &Window,
        sun: Option<Sun>,
        birds: &[Shape],
        min_gap: i32,
        out: &mut Openings,
    ) {
        let Stars { count, size, down } = self.stars;
        if count == 0 || size <= 0 {
            return;
        }
        let (x0, x1, top) = (f64::from(win.x0), f64::from(win.x1), f64::from(win.y0));
        let low = win.level(down);
        let wall = f64::from(self.wall);
        let mut rng = Rng::new(self.flock.seed ^ 0x7374_6172);
        // As far apart as leaves room for all of them.
        let apart = 0.55 * ((x1 - x0) * (low - top) / f64::from(count)).max(0.0).sqrt();
        // Birds with a wall round them.
        let boxes: Vec<(P2, P2)> = birds
            .iter()
            .filter_map(|b| {
                let mut points = b.first()?.iter().map(|p| (f64::from(p.x), f64::from(p.y)));
                let first = points.next()?;
                Some(points.fold((first, first), |(a, b), (x, y)| {
                    ((a.0.min(x), a.1.min(y)), (b.0.max(x), b.1.max(y)))
                }))
            })
            .collect();
        let mut set: Vec<(P2, f64)> = Vec::new();
        for _ in 0..60 * count {
            if set.len() == count as usize {
                break;
            }
            let (x, y) = (
                rng.range_f64(x0, x1),
                rng.range_f64(top, low.max(top + 1.0)),
            );
            let spark = set.len() % 5 == 2;
            let most = f64::from(size) / 2.0;
            let r = if spark {
                most
            } else {
                let part = if set.len().is_multiple_of(2) {
                    0.42
                } else {
                    0.33
                };
                (part * most).max(f64::from(min_gap) / 2.0 + 50.0)
            };
            let clear = r + wall;
            let from = |(ox, oy): P2| libm::hypot(ox - x, oy - y);
            let free = win.holds((x - clear, y - clear, x + clear, y + clear))
                && sun.is_none_or(|s| {
                    from((f64::from(s.at.x), f64::from(s.at.y))) >= f64::from(s.r) + clear + wall
                })
                && boxes.iter().all(|(a, b)| {
                    let near = (x.clamp(a.0, b.0), y.clamp(a.1, b.1));
                    from(near) >= clear
                })
                && set.iter().all(|(p, o)| from(*p) >= (o + clear).max(apart));
            if !free {
                continue;
            }
            set.push(((x, y), r));
            let at = |x: f64, y: f64| Point::new(crate::lace::round(x), crate::lace::round(y));
            let c = at(x, y);
            if spark {
                // Its points are a little under a right angle: narrower ones
                // couldn't be cut.
                let waist = 0.41 * r;
                let corner = |k: i32| {
                    let (sx, sy) = [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)]
                        [usize::try_from(k).unwrap_or(0)];
                    at(x + sx * waist, y + sy * waist)
                };
                out.shapes.push(vec![vec![
                    at(x, y - r),
                    corner(0),
                    at(x + r, y),
                    corner(1),
                    at(x, y + r),
                    corner(2),
                    at(x - r, y),
                    corner(3),
                ]]);
            } else {
                out.round
                    .push(circle(c.x, c.y, crate::lace::round(2.0 * r), false));
            }
        }
    }
}

/// A crescent in `moon`'s disc, its horns up and towards the middle of the
/// window.
fn crescent(win: &Window, moon: Sun, min_gap: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    let r = f64::from(moon.r);
    let middle = f64::midpoint(f64::from(win.x0), f64::from(win.x1));
    let side = if f64::from(moon.at.x) < middle {
        1.0
    } else {
        -1.0
    };
    let dark = Sun {
        at: Point::new(
            moon.at.x + crate::lace::round(0.38 * side * r),
            moon.at.y - crate::lace::round(0.2 * r),
        ),
        r: crate::lace::round(0.8 * r),
    };
    let lit = boolean(&[disc(moon, tol)], &[disc(dark, tol)], Bool::Difference)?;
    opened(&lit, min_gap, tol)
}

/// Where the birds of a flock fly, the nearest first: how far on from it and
/// how far down, in shares of its own width and a wall ([`WALL`]), and how wide
/// they are, in shares of its width. None is in another's way.
const FLOCK: [(f64, f64, f64); 9] = [
    (0.0, 0.0, 1.0),
    (1.25, -0.55, 0.84),
    (1.35, 0.45, 0.7),
    (2.6, -0.1, 0.76),
    (2.5, -1.1, 0.6),
    (3.85, -0.6, 0.64),
    (3.85, 0.4, 0.56),
    (5.1, 0.0, 0.52),
    (5.1, -1.0, 0.48),
];

/// Room for a wall of any wood, µm: birds are in the same places whatever it
/// is.
const WALL: f64 = 5_000.0;

/// The narrowest that still looks like a bird, µm.
pub(crate) const BIRD: i32 = 16_800;

/// The gulls of `flock`, the nearest first: a loose flock beside `sun`, on the
/// side with more room, or where it's asked to be, each with its wings held a
/// little differently. `None` for each that doesn't fit in `win`.
pub(super) fn flock(
    win: &Window,
    sun: Option<Sun>,
    flock: &Flock,
    min_gap: i32,
    wall: i32,
) -> impl Iterator<Item = Option<Shape>> {
    let mut rng = Rng::new(flock.seed ^ 0x6775_6c6c);
    let (size, gap, wall) = (f64::from(flock.size), f64::from(min_gap), f64::from(wall));
    let (w, h) = win.size();
    let left = f64::from(win.x0);
    let many = usize::try_from(flock.count).unwrap_or(0).min(FLOCK.len());
    let side = match sun {
        Some(s) if f64::from(s.at.x) < left + 0.5 * w => 1.0,
        _ => -1.0,
    };
    let x = match sun {
        Some(s) if flock.across == 0 => {
            let beside = f64::from(s.r) + 2.0 * WALL + 0.75 * size;
            f64::from(s.at.x) + side * beside.max(0.18 * w)
        }
        // The middle of the flock there.
        _ => {
            let far = FLOCK.iter().take(many).map(|b| b.0).fold(0.0, f64::max);
            let across = if flock.across > 0 { flock.across } else { 500 };
            left + f64::from(across) / 1_000.0 * w - 0.5 * side * far * (size + WALL)
        }
    };
    let y = match sun {
        Some(s) if flock.down == 0 => f64::from(s.at.y) - 0.06 * h,
        _ => win.level(if flock.down > 0 { flock.down } else { 330 }),
    };
    // The next one flies over the first or under it.
    let over = if rng.below(2) == 0 { 1.0 } else { -1.0 };
    let mut taken: Vec<(P2, P2)> = Vec::new();
    FLOCK.into_iter().take(many).map(move |(on, down, part)| {
        let at = (
            x + side * (size + WALL) * (on + rng.range_f64(-0.05, 0.05)),
            y + (size + WALL) * (over * down + rng.range_f64(-0.05, 0.05)),
        );
        let wide = (size * part * rng.range_f64(0.94, 1.06)).max(size.min(f64::from(BIRD)));
        let ring = gull(
            at,
            wide,
            gap,
            rng.range_f64(0.75, 1.2),
            rng.range_f64(-10.0, 10.0).to_radians(),
        );
        let (mut a, mut b) = (at, at);
        for (px, py) in &ring {
            (a.0, a.1) = (a.0.min(*px), a.1.min(*py));
            (b.0, b.1) = (b.0.max(*px), b.1.max(*py));
        }
        let bare = (a, b);
        let (a, b) = ((a.0 - wall, a.1 - wall), (b.0 + wall, b.1 + wall));
        let off_sun = sun.is_none_or(|s| {
            let (sx, sy) = (f64::from(s.at.x), f64::from(s.at.y));
            let near = (sx.clamp(a.0, b.0), sy.clamp(a.1, b.1));
            libm::hypot(near.0 - sx, near.1 - sy) >= f64::from(s.r)
        });
        let alone = taken
            .iter()
            .all(|(p, q)| b.0 <= p.0 || q.0 <= a.0 || b.1 <= p.1 || q.1 <= a.1);
        let fits = wide >= 3.0 * gap && off_sun && alone && win.holds((a.0, a.1, b.0, b.1));
        fits.then(|| {
            taken.push(bare);
            let point = |&(px, py): &P2| Point::new(crate::lace::round(px), crate::lace::round(py));
            vec![ring.iter().map(point).collect()]
        })
    })
}

/// A gull with curved wings, `wide` from tip to tip, its body at `at`: both
/// wings rise from it to the shoulder, `lift` times as high as they usually
/// do, and droop to the tip, thickest at the body and a gap thick at the tips.
/// It banks by `bank` radians.
fn gull(at: P2, wide: f64, gap: f64, lift: f64, bank: f64) -> Vec<P2> {
    const STEPS: u32 = 12;
    // The right wing's middle line, from the body out, in shares of `wide`.
    let bones: [P2; 4] = [
        (0.0, 0.0),
        (0.09, -0.24 * lift),
        (0.29, -0.33 * lift),
        (0.5, -0.03),
    ];
    let wing: Vec<(P2, P2)> = (0..=STEPS)
        .map(|k| {
            let t = f64::from(k) / f64::from(STEPS);
            let u = 1.0 - t;
            let along = |c: fn(&P2) -> f64| {
                let [a, b, d, e] = [c(&bones[0]), c(&bones[1]), c(&bones[2]), c(&bones[3])];
                let place =
                    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * d + t * t * t * e;
                let slope = 3.0 * (u * u * (b - a) + 2.0 * u * t * (d - b) + t * t * (e - d));
                (place * wide, slope)
            };
            let ((x, dx), (y, dy)) = (along(|p| p.0), along(|p| p.1));
            let half = gap * (0.74 - 0.22 * t) / libm::hypot(dx, dy).max(1e-9);
            // Its upper and its lower edge.
            (
                (x + dy * half, y - dx * half),
                (x - dy * half, y + dx * half),
            )
        })
        .collect();
    let mirrored = |(x, y): P2| (-x, y);
    // Round it: over the left wing from its tip, over the right one, and back
    // under both.
    let over = wing.iter().rev().map(|w| mirrored(w.0));
    let under = wing.iter().rev().map(|w| w.1);
    let (sin, cos) = (libm::sin(bank), libm::cos(bank));
    over.chain(wing.iter().map(|w| w.0))
        .chain(under)
        .chain(wing.iter().map(|w| mirrored(w.1)))
        .map(|(x, y)| (at.0 + x * cos - y * sin, at.1 + x * sin + y * cos))
        .collect()
}

impl Window {
    /// Whether `sun` lies in the window without touching its edge.
    fn clear_of_edge(&self, sun: Sun) -> bool {
        let (x, y, r) = (f64::from(sun.at.x), f64::from(sun.at.y), f64::from(sun.r));
        self.contains(x, y) && self.edges().all(|e| nearest_on(e, x, y).0 >= r * r)
    }

    /// How much of it there is, µm².
    fn area(&self) -> f64 {
        let (_, h) = self.size();
        self.widths().iter().sum::<f64>() * h / f64::from(Self::STEPS)
    }
}

/// The sky over a scene's hills, in columns.
struct Air {
    /// Where each is across the window, its top and its foot, µm.
    columns: Vec<(f64, f64, f64)>,
    /// How wide they are, µm.
    wide: f64,
}

impl Air {
    fn new(win: &Window, hills: &Hilltops) -> Self {
        let over = |&(x, hill): &(f64, f64)| {
            let turned = |(a, b): (Point, Point)| (Point::new(a.y, a.x), Point::new(b.y, b.x));
            let crossed = win.edges().filter_map(|e| crossing(turned(e), x)).collect();
            stretches(crossed).map(move |(top, foot)| (x, top, foot.min(hill)))
        };
        Self {
            columns: hills.iter().flat_map(over).collect(),
            wide: match hills.as_slice() {
                [a, b, ..] => b.0 - a.0,
                _ => 0.0,
            },
        }
    }

    /// How much of `sun` shows in it, µm².
    fn shows(&self, sun: Sun) -> f64 {
        let (cx, cy, r) = (f64::from(sun.at.x), f64::from(sun.at.y), f64::from(sun.r));
        let over = |&(x, top, foot): &(f64, f64, f64)| {
            let half = (r * r - (x - cx) * (x - cx)).max(0.0).sqrt();
            (foot.min(cy + half) - top.max(cy - half)).max(0.0)
        };
        self.columns.iter().map(over).sum::<f64>() * self.wide
    }
}

impl Plan {
    /// The size a scene goes by: the radius of a sun that's a hundredth of the
    /// window, µm.
    pub(crate) fn sun_size(&self) -> f64 {
        self.seen.as_ref().map_or(0.0, |(win, _)| {
            (win.area() / (100.0 * core::f64::consts::PI)).sqrt()
        })
    }

    /// Where `sun` is, ‰ of the window across and down.
    pub(crate) fn told(&self, sun: Sun) -> (i32, i32) {
        self.seen.as_ref().map_or((500, 330), |(win, _)| {
            let y = f64::from(sun.at.y);
            let (l, r) = (win.across(0, y), win.across(1_000, y));
            let x = 1_000.0 * (f64::from(sun.at.x) - l) / (r - l).max(1.0);
            (crate::lace::round(x).clamp(0, 1_000), win.share(y))
        })
    }

    /// Where a sun `r` µm in radius sets, `x` ‰ of the way across, and how far
    /// down the window that is, ‰. `None` if the only room for it is so low
    /// that the hills in front hide much of it.
    fn sets(&self, air: &Air, x: i32, r: i32, wall: i32) -> Option<(i32, Sun)> {
        let down = self.sunset(x, r, wall);
        let sun = self.sun(x, down, r, wall)?;
        let all = core::f64::consts::PI * f64::from(r) * f64::from(r);
        (air.shows(sun) >= 0.6 * all).then_some((down, sun))
    }

    /// The first of `sizes` (radii, µm) there's room for in a setting sun `x`
    /// ‰ of the way across, and how far down the window it is, ‰.
    pub(crate) fn setting(
        &self,
        x: i32,
        wall: i32,
        sizes: impl IntoIterator<Item = i32>,
    ) -> Option<(i32, i32)> {
        let (win, hills) = self.seen.as_ref()?;
        let air = Air::new(win, hills);
        let mut sizes = sizes.into_iter();
        sizes.find_map(|r| Some((r, self.sets(&air, x, r, wall)?.0)))
    }

    /// A setting sun `x` ‰ of the way across with `rings` round it, all as
    /// wide, so that each shows past the hills and the window's edge: the
    /// sun's radius, how far down the window it is, ‰, and a ring's width. One
    /// that's `lit` from behind is as large as it can be. `None` where the sky
    /// has no room for so many.
    pub(crate) fn ringed(
        &self,
        x: i32,
        wall: i32,
        rings: i32,
        lit: bool,
    ) -> Option<(i32, i32, i32)> {
        /// The share of the window each ring has to show: a layer that shows
        /// under a twentieth of what the front one leaves open is told of.
        const LEAST: f64 = 0.055;
        let (win, hills) = self.seen.as_ref()?;
        let (least, air) = (LEAST * win.area(), Air::new(win, hills));
        // The sun's radius in tenths of its usual size, and a ring's width in
        // tenths of that.
        let (suns, wide) = if lit {
            ([27, 24, 21, 18, 15], 5..=15)
        } else {
            ([13, 15, 17, 19, 21], 10..=15)
        };
        suns.into_iter().find_map(|size| {
            let r = crate::lace::round(f64::from(size) / 10.0 * self.sun_size());
            let (down, sun) = self.sets(&air, x, r, wall)?;
            let shows = |r: i32| air.shows(Sun { r, ..sun });
            let ring = wide.clone().map(|part| r * part / 10).find(|w| {
                (1..=rings).all(|k| shows(r + k * w) - shows(r + (k - 1) * w) >= least)
            })?;
            Some((r, down, ring))
        })
    }

    /// Where a moon `r` µm in radius stands clear of the hills, ‰ across and
    /// down: `x` across, or elsewhere if there's no room for it there. `None`
    /// where there's none at all.
    pub(crate) fn moonrise(&self, x: i32, r: i32, wall: i32) -> Option<(i32, i32)> {
        let (win, hills) = self.seen.as_ref()?;
        let room = Room::new(win, r + wall + ROUGH, FINE);
        let reach = 1.25 * f64::from(r);
        let over = |x: i32, down: i32| {
            let (cx, cy) = room.nearest(win.place(x, down))?;
            let clear = hills
                .iter()
                .filter(|(x, _)| (x - cx).abs() <= reach)
                .all(|(_, hill)| cy + reach <= *hill);
            clear.then_some((x, down))
        };
        // Higher than the sun sets, and as low as it has to be.
        let mut places = [x, 1_000 - x, 250, 750, 500].into_iter();
        places.find_map(|x| (2..=11).rev().find_map(|k| over(x, 20 * k)))
    }

    /// How many stars there's room for over the hills, about one for each
    /// `apart` µm each way, and how far down the window they go, ‰.
    pub(crate) fn starry(&self, apart: f64) -> (u32, i32) {
        let Some((win, hills)) = &self.seen else {
            return (0, 0);
        };
        // A few of the hills reach above the lowest ones.
        let mut tops: Vec<f64> = hills.iter().map(|(_, y)| *y).collect();
        tops.sort_by(f64::total_cmp);
        let low = tops.get(tops.len() / 4).copied().unwrap_or(0.0);
        let down = win.share(low);
        let (_, h) = win.size();
        let share = |(k, w): (u32, &f64)| {
            let y = f64::from(win.y0) + (f64::from(k) + 0.5) * h / f64::from(Window::STEPS);
            if y < low { *w } else { 0.0 }
        };
        let sky = (0..Window::STEPS).zip(win.widths()).map(share).sum::<f64>() * h
            / f64::from(Window::STEPS);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "some dozens"
        )]
        let count = (sky / (apart * apart)).clamp(0.0, 60.0) as u32;
        (count, down)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{drawn, kind_of, open_past, windows};
    use super::super::{Growth, plan};
    use super::*;
    use ll_core::ops::total_area2;

    /// A shape with two lobes, each as wide as the other.
    fn heart() -> Outline {
        drawn(200, |a| {
            let up = (-libm::sin(a)).max(0.0);
            100_000.0 * (1.0 - 0.45 * libm::pow(up, 12.0))
        })
    }

    fn outlines() -> [Outline; 4] {
        let [round, upright, triangle] = windows();
        [round, upright, triangle, heart()]
    }

    /// A layer of a sky with a few stars and birds beside `sun`.
    fn heavens(plan: &Plan, sun: Sun) -> Heavens {
        Heavens {
            rim: 18_000,
            wall: 2_500,
            sun: sun.r,
            at: plan.told(sun),
            whole: true,
            stars: Stars {
                count: 9,
                size: 9_000,
                down: 300,
            },
            flock: Flock {
                count: 3,
                size: 20_000,
                curved: true,
                seed: 5,
                ..Flock::default()
            },
            ..Heavens::default()
        }
    }

    fn cut(sky: &Heavens, outline: &Outline, tol: i32) -> Openings {
        let cut = sky.cut(outline, 2_500, tol);
        cut.unwrap().unwrap_or_else(|| unreachable!("no room"))
    }

    /// The holes of a layer of the sky, as polygons.
    fn holes(sky: &Openings) -> Vec<Shape> {
        let round = sky.round.iter().map(|c| {
            let mut ring = flatten(c, 20);
            if area2(&ring) < 0 {
                ring.reverse();
            }
            vec![ring]
        });
        round.chain(sky.shapes.iter().cloned()).collect()
    }

    #[test]
    fn every_ring_round_a_sun_shows() {
        for outline in outlines() {
            let win = window(&outline, 18_000, 20).unwrap().shapes;
            for (layers, rings, lit) in [(3, 1, false), (6, 2, false), (9, 3, false), (6, 2, true)]
            {
                let of = format!("{rings} of {layers} layers, {:?}", outline.size());
                let deep = u32::try_from(rings).unwrap();
                let plan = plan(
                    layers - deep,
                    &outline,
                    18_000,
                    2_500,
                    false,
                    Growth::named("firs"),
                    5,
                );
                let focal = plan.layers[1].unwrap().focal;
                let (r, down, ring) = plan
                    .ringed(focal, 4_700, rings, lit)
                    .unwrap_or_else(|| unreachable!("{of}: no room"));
                let sun = plan.sun(focal, down, r, 4_700).unwrap();
                let past = open_past(&outline, &plan).pop().unwrap();
                let mut before = 0;
                for k in 0..=rings {
                    let layer = Heavens {
                        ring: ring * k,
                        widest: ring * rings,
                        ..heavens(&plan, sun)
                    };
                    let sky = cut(&layer, &outline, 20);
                    // Round the same place as the sun.
                    let round = Sun {
                        r: r + ring * k,
                        ..sun
                    };
                    let off = |c: &Contour| c.start.dist2(round.disc().start);
                    assert!(k > 0 || off(&sky.round[0]) < 300 * 300, "{of}: {sky:?}");
                    // Thousandths of the window it's open in.
                    let seen = boolean(&holes(&sky), &past, Bool::Intersect).unwrap();
                    let open = total_area2(&seen) * 1_000 / total_area2(&win);
                    assert!(
                        k == 0 || open - before >= 50,
                        "{of}: {before} and then {open}"
                    );
                    before = open;
                }
            }
        }
    }

    #[test]
    fn a_setting_sun_isnt_behind_the_hills() {
        // In the lobes of a small heart there's room for a small one only. A
        // large one had some lower down, where the hills hide it.
        let small = drawn(200, |a| {
            let up = (-libm::sin(a)).max(0.0);
            60_000.0 * (1.0 - 0.45 * libm::pow(up, 12.0))
        });
        let mut smaller = 0;
        for outline in outlines().iter().chain([&small]) {
            for seed in 1..=4 {
                let plan = plan(
                    4,
                    outline,
                    18_000,
                    2_500,
                    seed % 2 == 0,
                    kind_of(seed),
                    seed,
                );
                let focal = plan.layers[1].unwrap().focal;
                let largest = crate::lace::round(3.2 * plan.sun_size());
                let sizes = (0..8).map(|k| largest * (10 - k) / 10);
                let (r, down) = plan.setting(focal, 4_700, sizes).unwrap();
                smaller += i32::from(r < largest);
                let sun = plan.sun(focal, down, r, 4_700).unwrap();
                let past = open_past(outline, &plan).pop().unwrap();
                let seen = boolean(&[disc(sun, 20)], &past, Bool::Intersect).unwrap();
                let part = total_area2(&seen) * 100 / total_area2(&[disc(sun, 20)]);
                let size = outline.size();
                assert!(part >= 55, "{size:?}, {seed}: {part} % of {sun:?} shows");
            }
        }
        assert!(smaller > 0);
    }

    #[test]
    fn a_sun_is_where_its_planned_at_every_tolerance() {
        // In a heart either lobe can be the wider one by a hair.
        let heart = heart();
        for seed in 1..=12 {
            let plan = plan(5, &heart, 18_000, 2_500, false, kind_of(seed), seed);
            let focal = plan.layers[1].unwrap().focal;
            let down = plan.sunset(focal, 11_000, 4_700);
            let sun = plan.sun(focal, down, 11_000, 4_700).unwrap();
            for tol in [10, 50] {
                let at = cut(&heavens(&plan, sun), &heart, tol).round[0].start;
                let off = f64::from(i32::try_from(at.dist2(sun.disc().start)).unwrap()).sqrt();
                assert!(off < 300.0, "{seed}: {off} µm off at {tol}");
            }
            // On the side it's asked to be.
            assert_eq!(sun.at.x > 0, focal > 500, "{seed}: {focal} ‰, {sun:?}");
        }
    }

    #[test]
    fn a_crescent_is_lit_from_below_and_from_outside() {
        let [round, ..] = windows();
        for side in [-1, 1] {
            let moon = Sun {
                at: Point::new(side * 40_000, -40_000),
                r: 16_000,
            };
            let win = window(&round, 18_000, 20).unwrap();
            let lit = crescent(&win, moon, 2_500, 20).unwrap();
            assert_eq!(lit.len(), 1);
            let share = total_area2(&lit) * 100 / total_area2(&[disc(moon, 20)]);
            assert!((30..=60).contains(&share), "{share} % of it");
            let beyond = |ahead: fn(Point, Point) -> bool| {
                let p = lit[0][0].iter().filter(|p| ahead(**p, moon.at));
                p.count() * 100 / lit[0][0].len()
            };
            assert!(beyond(|p, m| p.y > m.y) > 55, "mostly below its middle");
            assert!(
                beyond(|p, m| p.x.abs() > m.x.abs()) > 55,
                "mostly on the side away from the window's middle"
            );
        }
    }

    #[test]
    fn stars_and_birds_keep_a_wall_from_all_the_rest() {
        for outline in outlines() {
            let win = window(&outline, 18_000, 20).unwrap();
            let plan = plan(5, &outline, 18_000, 2_500, false, kind_of(3), 3);
            let (across, down) = plan.moonrise(333, 9_000, 4_700).unwrap();
            let moon = plan.sun(across, down, 9_000, 4_700).unwrap();
            let (count, low) = plan.starry(15_000.0);
            assert!(count > 5, "room for {count}");
            let sky = Heavens {
                crescent: true,
                stars: Stars {
                    count,
                    size: 9_000,
                    down: low,
                },
                ..heavens(&plan, moon)
            };
            let all = holes(&cut(&sky, &outline, 20));
            let of = format!("{:?}, {count} stars", outline.size());
            assert!(all.len() > 5 && all.len() <= 4 + count as usize, "{of}");
            // Grown by half a wall none of them touch.
            let wide = offset(&all, 2_500 / 2 - 40, 20).unwrap();
            assert_eq!(wide.len(), all.len(), "{of}");
            // And they're a wall from the window's edge.
            let room = offset(&win.shapes, -2_500 + 80, 20).unwrap();
            let out = boolean(&all, &room, Bool::Difference).unwrap();
            assert!(out.is_empty(), "{of}: {out:?}");
        }
    }

    #[test]
    fn no_bird_is_in_anothers_way() {
        let wide = Outline::RoundedRect {
            w: ll_model::units::Um::new_checked(560_000).unwrap(),
            h: ll_model::units::Um::new_checked(300_000).unwrap(),
            r: ll_model::units::Um::new_checked(6_000).unwrap(),
            frame: None,
        };
        let win = window(&wide, 18_000, 20).unwrap();
        for seed in 0..200 {
            for size in [BIRD, 20_000, 33_000] {
                let all = Flock {
                    count: 9,
                    size,
                    down: 500,
                    across: 500,
                    curved: true,
                    seed,
                };
                let missing: Vec<usize> = flock(&win, None, &all, 2_800, 4_800)
                    .enumerate()
                    .filter(|(_, g)| g.is_none())
                    .map(|(k, _)| k)
                    .collect();
                assert!(missing.is_empty(), "{seed}, {size}: {missing:?}");
            }
        }
    }

    #[test]
    fn birds_and_stars_go_through_every_layer_of_a_sky() {
        for outline in outlines() {
            let plan = plan(4, &outline, 18_000, 2_500, false, kind_of(1), 5);
            let focal = plan.layers[1].unwrap().focal;
            let (r, down, ring) = plan.ringed(focal, 4_700, 2, false).unwrap();
            let sun = plan.sun(focal, down, r, 4_700).unwrap();
            let layer = |k: i32| Heavens {
                ring: ring * k,
                widest: ring * 2,
                ..heavens(&plan, sun)
            };
            let [back, next, front] = [0, 1, 2].map(|k| holes(&cut(&layer(k), &outline, 20)));
            // All but the sun, which is the first.
            assert!(back.len() > 5, "{} holes", back.len());
            for other in [next, front] {
                assert_eq!(other.len(), back.len());
                assert!(back.iter().filter(|h| !other.contains(h)).count() <= 1);
            }
        }
    }
}
