//! Cut-time estimate (PLAN §7.3), from a written document in cut order.
//!
//! `t = Σ planned motion of each cut (accel + junction-speed corners, per
//! pass) + per-shape laser on/off + [segment-rate floor, GRBL-like] +
//! trapezoidal travel between shapes + a raster model for engrave (op 00)`.
//!
//! The motion constants are **defaults until a coupon run is timed with a
//! stopwatch** (PLAN §7.3): an estimate to plan a session with, not a promise.
//! Floating point is fine here: the result is shown to a person and never
//! written into cut files.

use crate::svg::Op;
use crate::svg::write::Document;
use ll_core::geom::{Contour, Point, Seg};
use ll_model::profiles::{Controller, MaterialProfile};

/// Motion constants for one controller (mm, s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Acceleration, mm/s².
    pub accel: f64,
    /// Travel (laser off) speed, mm/s.
    pub travel: f64,
    /// GRBL junction deviation, mm (corner speed).
    pub junction: f64,
    /// Segment-rate floor, segments/s (`None`: buffered, no floor).
    pub segments_per_s: Option<f64>,
    /// Laser on/off and lead-in per shape, s.
    pub per_shape: f64,
    /// Score (op 01) speed as a multiple of the cut speed.
    pub score_factor: f64,
    /// Engrave (op 00) speed, mm/s, and line interval, mm.
    pub engrave: (f64, f64),
    /// Correction from timing a sheet: real ÷ estimated (1 = none yet).
    pub factor: f64,
}

impl Motion {
    /// Defaults per controller (PLAN §7.3 table; seeds until calibrated).
    pub fn for_controller(c: Controller) -> Self {
        let grbl = Self {
            accel: 1_000.0,
            travel: 150.0,
            junction: 0.01,
            segments_per_s: Some(200.0),
            per_shape: 0.05,
            score_factor: 4.0,
            engrave: (100.0, 0.1),
            factor: 1.0,
        };
        match c {
            Controller::Ruida | Controller::Trocen => Self {
                accel: 3_000.0,
                travel: 300.0,
                junction: 0.05,
                segments_per_s: None,
                per_shape: 0.03,
                ..grbl
            },
            _ => grbl,
        }
    }
}

impl Motion {
    /// For a machine profile: its controller's defaults with its timing
    /// correction.
    pub fn for_machine(m: &ll_model::profiles::MachineProfile) -> Self {
        Self {
            factor: f64::from(m.time_factor_milli.max(1)) / 1000.0,
            ..Self::for_controller(m.controller)
        }
    }
}

/// The new timing correction (thousandths) after a sheet estimated at
/// `estimated_min` took `actual_min`, starting from `old_milli`. Clamped to
/// 0.25–4, so one mistyped number can't wreck the estimates.
pub fn recalibrate(old_milli: u32, estimated_min: f64, actual_min: f64) -> Option<u32> {
    if !(estimated_min > 0.0 && actual_min > 0.0) {
        return None;
    }
    let f = (f64::from(old_milli) * actual_min / estimated_min).clamp(250.0, 4_000.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped above"
    )]
    let v = libm::round(f) as u32;
    Some(v)
}

/// Speed and passes for the cuts (from the material).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutSettings {
    /// Through-cut speed, µm/s.
    pub speed_um_s: u32,
    /// Inner-cut passes (release cuts get one more).
    pub passes: u8,
}

impl CutSettings {
    /// The material's through-cut speed and passes.
    pub fn of(m: &MaterialProfile) -> Self {
        Self {
            speed_um_s: m.speed_um_s,
            passes: m.passes,
        }
    }
}

/// Adds sheet estimates.
pub fn sum(es: &[Estimate]) -> Estimate {
    es.iter().fold(Estimate::default(), |a, e| Estimate {
        engrave: a.engrave + e.engrave,
        score: a.score + e.score,
        cut: a.cut + e.cut,
        release: a.release + e.release,
        travel: a.travel + e.travel,
        cut_mm: a.cut_mm + e.cut_mm,
    })
}

/// The estimate for one sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estimate {
    /// Engrave, s.
    pub engrave: f64,
    /// Score, s.
    pub score: f64,
    /// Inner cuts (all passes), s.
    pub cut: f64,
    /// Release cuts (all passes), s.
    pub release: f64,
    /// Travel between shapes, s.
    pub travel: f64,
    /// Total cut length, all passes, mm.
    pub cut_mm: f64,
}

impl Estimate {
    /// Total seconds.
    pub fn total(&self) -> f64 {
        self.engrave + self.score + self.cut + self.release + self.travel
    }

    fn scaled(self, f: f64) -> Self {
        Self {
            engrave: self.engrave * f,
            score: self.score * f,
            cut: self.cut * f,
            release: self.release * f,
            travel: self.travel * f,
            cut_mm: self.cut_mm,
        }
    }

    /// "about 14 min" (rounded up to whole minutes; "under a minute").
    pub fn words(&self) -> String {
        let m = libm::ceil(self.total() / 60.0);
        if m <= 1.0 {
            "under a minute".to_owned()
        } else if m < 90.0 {
            format!("about {m:.0} min")
        } else {
            format!("about {:.1} h", m / 60.0)
        }
    }
}

fn mm(p: Point) -> (f64, f64) {
    (f64::from(p.x) / 1000.0, f64::from(p.y) / 1000.0)
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    libm::hypot(b.0 - a.0, b.1 - a.1)
}

/// One planner move: length, unit direction in, unit direction out.
struct Move {
    len: f64,
    dir_in: (f64, f64),
    dir_out: (f64, f64),
}

/// The contour as planner moves (arcs keep their true length; their ends
/// carry the tangent directions).
fn moves(c: &Contour) -> Vec<Move> {
    let mut out = Vec::new();
    let mut cur = mm(c.start);
    for s in &c.segs {
        let to = mm(s.to());
        let chord = dist(cur, to);
        if chord <= 0.0 {
            continue;
        }
        let d = ((to.0 - cur.0) / chord, (to.1 - cur.1) / chord);
        match *s {
            Seg::Line { .. } => out.push(Move {
                len: chord,
                dir_in: d,
                dir_out: d,
            }),
            Seg::Arc {
                radius,
                large,
                clockwise,
                ..
            } => {
                let r = f64::from(radius) / 1000.0;
                let sweep = sweep(chord, radius, large);
                // Tangents turn by ±sweep/2 from the chord at each end.
                let turn = if clockwise { 1.0 } else { -1.0 } * sweep / 2.0;
                let rot = |v: (f64, f64), a: f64| {
                    let (s, c) = (libm::sin(a), libm::cos(a));
                    (v.0 * c - v.1 * s, v.0 * s + v.1 * c)
                };
                out.push(Move {
                    len: r * sweep,
                    dir_in: rot(d, -turn),
                    dir_out: rot(d, turn),
                });
            }
        }
        cur = to;
    }
    out
}

/// GRBL junction speed² between two unit directions.
fn junction_v2(a: (f64, f64), b: (f64, f64), m: &Motion) -> f64 {
    // cos θ between the reversed incoming and the outgoing direction.
    let cos = (-(a.0 * b.0 + a.1 * b.1)).clamp(-1.0, 1.0);
    if cos <= -0.999_999 {
        return f64::INFINITY; // straight on
    }
    let sin_half = libm::sqrt(0.5 * (1.0 - cos));
    m.accel * m.junction * sin_half / (1.0 - sin_half)
}

/// Time to run `moves` at feed `v` with accel `a`, starting and ending at rest.
fn plan(ms: &[Move], v: f64, m: &Motion) -> f64 {
    let n = ms.len();
    if n == 0 || v <= 0.0 {
        return 0.0;
    }
    let a = m.accel;
    let vmax2 = v * v;
    // Junction limits (entry speed² of each move); the first starts at rest.
    let mut entry: Vec<f64> = (0..n)
        .map(|i| {
            if i == 0 {
                0.0
            } else {
                junction_v2(ms[i - 1].dir_out, ms[i].dir_in, m).min(vmax2)
            }
        })
        .collect();
    // Backward pass: each move must be able to stop by the end of the cut.
    let mut next = 0.0;
    for i in (0..n).rev() {
        entry[i] = entry[i].min(next + 2.0 * a * ms[i].len);
        next = entry[i];
    }
    // Forward pass and per-move trapezoid time.
    let mut t = 0.0;
    let mut v0_2 = 0.0_f64;
    for i in 0..n {
        let v1_2 = if i + 1 < n { entry[i + 1] } else { 0.0 };
        let v0_2_here = v0_2.min(entry[i]);
        let l = ms[i].len;
        // Peak reachable speed² within this move.
        let peak2 = ((2.0 * a * l + v0_2_here + v1_2) / 2.0).min(vmax2);
        let (v0, v1, vp) = (
            libm::sqrt(v0_2_here),
            libm::sqrt(v1_2.min(peak2)),
            libm::sqrt(peak2),
        );
        let acc_d = (peak2 - v0_2_here).max(0.0) / (2.0 * a);
        let dec_d = (peak2 - v1_2.min(peak2)).max(0.0) / (2.0 * a);
        let cruise = (l - acc_d - dec_d).max(0.0);
        t += (vp - v0).max(0.0) / a + (vp - v1).max(0.0) / a + cruise / vp.max(1e-9);
        v0_2 = v1_2.min(peak2);
    }
    t
}

/// The swept angle of an arc of `radius` µm over `chord` mm.
fn sweep(chord: f64, radius: i32, large: bool) -> f64 {
    let r = f64::from(radius) / 1000.0;
    let half = libm::asin((chord / (2.0 * r)).min(1.0));
    if large {
        2.0 * core::f64::consts::PI - 2.0 * half
    } else {
        2.0 * half
    }
}

/// Segments the controller has to stream for a contour (arcs as 5° chords).
fn segments(c: &Contour) -> f64 {
    let mut cur = mm(c.start);
    let mut n = 0.0;
    for s in &c.segs {
        let to = mm(s.to());
        n += match *s {
            Seg::Line { .. } => 1.0,
            Seg::Arc { radius, large, .. } => {
                libm::ceil(sweep(dist(cur, to), radius, large) / (5.0_f64).to_radians()).max(1.0)
            }
        };
        cur = to;
    }
    n
}

/// Rapid travel time over `d` mm (trapezoid at the travel speed).
fn travel(d: f64, m: &Motion) -> f64 {
    if d <= 0.0 {
        return 0.0;
    }
    let ramp = m.travel * m.travel / m.accel; // accel + decel distance
    if d < ramp {
        2.0 * libm::sqrt(d / m.accel)
    } else {
        2.0 * m.travel / m.accel + (d - ramp) / m.travel
    }
}

/// Estimates one sheet (`doc` in cut order).
pub fn estimate(doc: &Document, cut: CutSettings, m: &Motion) -> Estimate {
    let mut e = Estimate::default();
    let v_cut = f64::from(cut.speed_um_s) / 1000.0;
    let mut at = (0.0, 0.0);
    for p in &doc.paths {
        if p.op == Op::Engrave {
            // Raster: lines across each shape's box at the line interval,
            // with 5% overscan and a turnaround per line.
            let (v, interval) = m.engrave;
            for c in &p.contours {
                let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for q in c.vertices().map(mm) {
                    x0 = x0.min(q.0);
                    y0 = y0.min(q.1);
                    x1 = x1.max(q.0);
                    y1 = y1.max(q.1);
                }
                if x1 > x0 && y1 > y0 {
                    let lines = libm::ceil((y1 - y0) / interval);
                    e.engrave += lines * ((x1 - x0) * 1.05 / v + 2.0 * v / m.accel);
                }
            }
            continue;
        }
        let (v, passes) = match p.op {
            Op::Score => (v_cut * m.score_factor, 1.0),
            Op::Release => (v_cut, f64::from(cut.passes) + 1.0),
            _ => (v_cut, f64::from(cut.passes)),
        };
        for c in &p.contours {
            let start = mm(c.start);
            e.travel += travel(dist(at, start), m);
            at = c.segs.last().map_or(start, |s| mm(s.to()));
            let ms = moves(c);
            let mut t = plan(&ms, v, m);
            if let Some(rate) = m.segments_per_s {
                t = t.max(segments(c) / rate);
            }
            let t = passes * (t + m.per_shape);
            match p.op {
                Op::Score => e.score += t,
                Op::Release => e.release += t,
                _ => e.cut += t,
            }
            if p.op != Op::Score {
                e.cut_mm += passes * ms.iter().map(|mv| mv.len).sum::<f64>();
            }
        }
    }
    e.scaled(m.factor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{circle, rect};
    use crate::svg::write::PathItem;

    fn doc(op: Op, contours: Vec<Contour>) -> Document {
        Document {
            width_um: 300_000,
            height_um: 300_000,
            paths: vec![PathItem { op, contours }],
        }
    }

    const PLY: CutSettings = CutSettings {
        speed_um_s: 8_000,
        passes: 2,
    };

    #[test]
    fn a_long_straight_cut_runs_at_feed_speed() {
        let m = Motion::for_controller(Controller::Grbl);
        let line = Contour {
            start: Point::new(0, 0),
            segs: vec![Seg::Line {
                to: Point::new(200_000, 0),
            }],
            closed: false,
        };
        let e = estimate(&doc(Op::Cut, vec![line]), PLY, &m);
        // 200 mm at 8 mm/s × 2 passes = 50 s, plus tiny ramps and on/off.
        assert!((e.cut - 50.0).abs() < 0.3, "{}", e.cut);
        assert!((e.cut_mm - 400.0).abs() < 1e-6);
    }

    #[test]
    fn a_circle_is_its_circumference_and_corners_cost_time() {
        let m = Motion::for_controller(Controller::Grbl);
        let c = estimate(&doc(Op::Cut, vec![circle(50_000, 50_000, 20_000)]), PLY, &m);
        let want = 2.0 * core::f64::consts::PI * 10.0 * 2.0; // mm, 2 passes
        assert!((c.cut_mm - want).abs() < 0.01, "{}", c.cut_mm);
        // The two arcs join smoothly: no stop halfway, even at a fast feed.
        let quick = CutSettings {
            speed_um_s: 60_000,
            passes: 1,
        };
        for cw in [true, false] {
            let mut circ = circle(50_000, 50_000, 20_000);
            for sg in &mut circ.segs {
                if let Seg::Arc { clockwise, .. } = sg {
                    *clockwise = cw;
                }
            }
            let t = estimate(&doc(Op::Cut, vec![circ]), quick, &m).cut;
            let ideal = want / 2.0 / 60.0 + 2.0 * 60.0 / 1_000.0 + 0.05;
            assert!(t < ideal + 0.01, "cw {cw}: {t} vs {ideal}");
        }
        // A fast feed on a square: four stops make it slower than its length
        // at feed speed.
        let fast = CutSettings {
            speed_um_s: 100_000,
            passes: 1,
        };
        let sq = estimate(&doc(Op::Cut, vec![rect(0, 0, 20_000, 20_000)]), fast, &m);
        assert!(sq.cut > 80.0 / 100.0 + 0.05 + 0.2, "{}", sq.cut);
    }

    #[test]
    fn release_adds_a_pass_and_travel_counts() {
        let m = Motion::for_controller(Controller::Grbl);
        let a = rect(10_000, 10_000, 10_000, 10_000);
        let b = rect(200_000, 10_000, 10_000, 10_000);
        let cut = estimate(&doc(Op::Cut, vec![a.clone()]), PLY, &m);
        let rel = estimate(&doc(Op::Release, vec![a.clone()]), PLY, &m);
        assert!((rel.release / cut.cut - 1.5).abs() < 0.01, "3 passes vs 2");
        let two = estimate(&doc(Op::Cut, vec![a, b]), PLY, &m);
        assert!(two.travel > 190.0 / 150.0, "{}", two.travel);
    }

    #[test]
    fn timing_a_sheet_corrects_the_estimates() {
        assert_eq!(recalibrate(1_000, 30.0, 39.0), Some(1_300));
        assert_eq!(recalibrate(1_300, 39.0, 39.0), Some(1_300), "already right");
        assert_eq!(recalibrate(1_000, 10.0, 100.0), Some(4_000), "clamped");
        assert_eq!(recalibrate(1_000, 0.0, 10.0), None);
        let mut m = Motion::for_controller(Controller::Grbl);
        let line = Contour {
            start: Point::new(0, 0),
            segs: vec![Seg::Line {
                to: Point::new(100_000, 0),
            }],
            closed: false,
        };
        let base = estimate(&doc(Op::Cut, vec![line.clone()]), PLY, &m).total();
        m.factor = 1.5;
        let slow = estimate(&doc(Op::Cut, vec![line]), PLY, &m).total();
        assert!((slow / base - 1.5).abs() < 1e-9);
    }

    #[test]
    fn words() {
        let e = |s: f64| Estimate {
            cut: s,
            ..Estimate::default()
        };
        assert_eq!(e(30.0).words(), "under a minute");
        assert_eq!(e(14.0 * 60.0 - 5.0).words(), "about 14 min");
        assert_eq!(e(150.0 * 60.0).words(), "about 2.5 h");
    }
}
