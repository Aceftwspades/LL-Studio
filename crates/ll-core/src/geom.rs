//! Integer sheet-space geometry shared by the writer and (from M1) the engine.
//!
//! Coordinates are µm in **sheet space**: origin at the sheet's top-left corner,
//! x to the right, y **down** (the SVG convention), so export never flips axes.

/// A point in µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    /// x, µm (rightwards).
    pub x: i32,
    /// y, µm (downwards).
    pub y: i32,
}

impl Point {
    /// A point.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Squared distance, exact in i64.
    pub fn dist2(self, other: Point) -> i64 {
        let dx = i64::from(self.x) - i64::from(other.x);
        let dy = i64::from(self.y) - i64::from(other.y);
        dx * dx + dy * dy
    }
}

/// One segment, ending at `to` (it starts where the previous one ended).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Seg {
    /// Straight line.
    Line {
        /// End point.
        to: Point,
    },
    /// Circular arc (ADR-0007: arcs are written as SVG `A`).
    Arc {
        /// End point.
        to: Point,
        /// Radius, µm (> 0).
        radius: i32,
        /// The arc spans more than 180°.
        large: bool,
        /// Clockwise on screen (SVG sweep-flag 1, with y down).
        clockwise: bool,
    },
}

impl Seg {
    /// The segment's end point.
    pub const fn to(self) -> Point {
        match self {
            Seg::Line { to } | Seg::Arc { to, .. } => to,
        }
    }
}

/// A contour: a start point and segments. `closed` contours end at `start`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Contour {
    /// Start point.
    pub start: Point,
    /// Segments in order.
    pub segs: Vec<Seg>,
    /// Closed (cut and release paths must be).
    pub closed: bool,
}

impl Contour {
    /// A closed polygon from points.
    pub fn polygon(points: &[Point]) -> Option<Self> {
        let (&start, rest) = points.split_first()?;
        Some(Self {
            start,
            segs: rest.iter().map(|&to| Seg::Line { to }).collect(),
            closed: true,
        })
    }

    /// The contour moved by (dx, dy) µm. Moves are exact: arcs keep their radius.
    #[must_use]
    pub fn translated(&self, dx: i32, dy: i32) -> Self {
        let mv = |p: Point| Point::new(p.x + dx, p.y + dy);
        Self {
            start: mv(self.start),
            segs: self
                .segs
                .iter()
                .map(|s| match *s {
                    Seg::Line { to } => Seg::Line { to: mv(to) },
                    Seg::Arc {
                        to,
                        radius,
                        large,
                        clockwise,
                    } => Seg::Arc {
                        to: mv(to),
                        radius,
                        large,
                        clockwise,
                    },
                })
                .collect(),
            closed: self.closed,
        }
    }

    /// Every vertex (start and segment ends).
    pub fn vertices(&self) -> impl Iterator<Item = Point> + '_ {
        std::iter::once(self.start).chain(self.segs.iter().map(|s| s.to()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_and_vertices() {
        let c =
            Contour::polygon(&[Point::new(0, 0), Point::new(10, 0), Point::new(10, 10)]).unwrap();
        assert!(c.closed);
        assert_eq!(c.vertices().count(), 3);
        assert!(Contour::polygon(&[]).is_none());
        assert_eq!(Point::new(0, 0).dist2(Point::new(3, 4)), 25);
        let moved = c.translated(5, -5);
        assert_eq!(moved.start, Point::new(5, -5));
        assert_eq!(moved.segs[1].to(), Point::new(15, 5));
    }
}
