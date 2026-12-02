//! `moire`: gratings for physical moiré in spaced stacks (PLAN §3.2 "pitch
//! / rotation offset" and §4 "moiré stacks", M3a). One layer's grating seen
//! through another's, a spacer gap behind it, beats into broad fringes that
//! sweep as the viewer moves (the gap's parallax shifts one grating against
//! the other by a fraction of a pitch).
//!
//! - **Forms:** `lines` (bars at pitch p; a turn θ between layers beats at
//!   P = p / (2·sin(θ/2)), 79 mm at 5.5 mm and 4°), `rings` (concentric
//!   bars; a pitch offset beats at P = p₁p₂ / |p₁ − p₂|, and an offset
//!   centre gives hyperbolic fringes) and `spokes` (radial bars; n and n + k
//!   spokes beat into k lobes).
//! - **Ties:** no bar runs unsupported further than `span` (60 mm): short
//!   ties across each slot, staggered slot to slot like bricks so they never
//!   line up into a grating of their own; spokes get tie rings instead.
//! - Each slot is an arrangement cell opened with the bar as its wall and
//!   rounded corners, so slots cut by the rim end cleanly and slivers stay
//!   solid.
//!
//! Lengths are µm; the piece is centred on (0, 0).

use crate::lace::{circle, round};
use crate::web::HOLE_MIN;
use ll_core::arrange::faces::faces;
use ll_core::arrange::snap::{Path, node};
use ll_core::arrange::{Opened, open_faces};
use ll_core::flatten::flatten;
use ll_core::geom::{Contour, Point};
use ll_core::ops::OpError;

/// Flattening tolerance for arrangement input, µm (PLAN §3.1a).
const EPS_F: i32 = 5;
/// Curves run this far past what they end on, µm, so every meeting is a
/// proper crossing.
const OVER: f64 = 200.0;

/// A grating's form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Parallel bars.
    Lines,
    /// Concentric bars.
    Rings,
    /// Radial bars.
    Spokes,
    /// Parallel bars in waves (after Bridget Riley).
    Waves,
}

impl Form {
    /// Every form.
    pub const ALL: [Form; 4] = [Form::Lines, Form::Rings, Form::Spokes, Form::Waves];

    /// The form's name.
    pub const fn name(self) -> &'static str {
        match self {
            Form::Lines => "lines",
            Form::Rings => "rings",
            Form::Spokes => "spokes",
            Form::Waves => "waves",
        }
    }

    /// Parses a form name.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == s.trim())
    }
}

/// Parameters, lengths in µm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoireSpec {
    /// Outer diameter.
    pub diameter: i32,
    /// Solid rim at the edge.
    pub rim: i32,
    /// The grating's form.
    pub form: Form,
    /// Bar plus slot (lines and rings).
    pub pitch: i32,
    /// Bar width: the wall between slots.
    pub bar: i32,
    /// Rotation, millidegrees (lines: the bars' direction).
    pub angle_mdeg: i32,
    /// Rings: the centre's offset along x; waves: the waves' shift along
    /// the bars.
    pub shift: i32,
    /// Waves: amplitude (clamped so the slots stay open).
    pub wave: i32,
    /// Waves: wavelength.
    pub wavelength: i32,
    /// Spokes: how many.
    pub spokes: u32,
    /// Longest unsupported bar.
    pub span: i32,
    /// Slot corner radius.
    pub corner: i32,
    /// Hang hole diameter (0 = none), centred in the rim at the top.
    pub hang_hole: i32,
}

impl MoireSpec {
    /// A 240 mm line grating: 5.5 mm pitch, 2.5 mm bars (3 mm slots), ties
    /// every 60 mm.
    pub fn lines_240() -> Self {
        Self {
            diameter: 240_000,
            rim: 18_000,
            form: Form::Lines,
            pitch: 5_500,
            bar: 2_500,
            angle_mdeg: 0,
            shift: 0,
            wave: 8_000,
            wavelength: 60_000,
            spokes: 60,
            span: 60_000,
            corner: 1_000,
            hang_hole: 4_000,
        }
    }

    /// The wave warp for `waves` (none for the other forms): its amplitude
    /// halved until bars a pitch apart stay a bar plus the minimum gap apart
    /// square to themselves where they slope most.
    pub fn wave_warp(&self, min_gap: i32) -> crate::warp::Warp {
        if self.form != Form::Waves || self.wave <= 0 {
            return crate::warp::Warp::None;
        }
        let mut w = crate::warp::Warp::Wave {
            a: f64::from(self.wave),
            lambda: f64::from(self.wavelength.max(10_000)),
            angle: f64::from(self.angle_mdeg) / 1000.0 * core::f64::consts::PI / 180.0,
            phase: f64::from(self.shift),
        };
        for _ in 0..20 {
            if f64::from(self.pitch) * w.bar_factor() >= f64::from(self.bar + min_gap) {
                return w;
            }
            if let crate::warp::Warp::Wave {
                a,
                lambda,
                angle,
                phase,
            } = w
            {
                w = crate::warp::Warp::Wave {
                    a: a / 2.0,
                    lambda,
                    angle,
                    phase,
                };
            }
        }
        crate::warp::Warp::None
    }

    /// The beat period of two line gratings of this pitch turned `deg`
    /// apart, µm: p / (2·sin(θ/2)).
    pub fn beat_turn(&self, deg: f64) -> f64 {
        f64::from(self.pitch) / (2.0 * libm::sin(deg.to_radians() / 2.0))
    }

    /// The beat period of this pitch against `other`, µm: p₁p₂ / |p₁ − p₂|.
    pub fn beat_pitch(&self, other: i32) -> f64 {
        let (a, b) = (f64::from(self.pitch), f64::from(other));
        a * b / (a - b).abs()
    }
}

fn pt(x: f64, y: f64) -> Point {
    Point::new(round(x), round(y))
}

/// The grating's curves and ties, with the rim circle (waves warped
/// before noding, densified so the warp follows them).
fn curves(spec: &MoireSpec, min_gap: i32) -> Vec<Path> {
    let warp = spec.wave_warp(min_gap);
    let mut paths = straight_curves(spec);
    if warp != crate::warp::Warp::None {
        for path in &mut paths {
            if path.closed {
                continue; // the rim
            }
            let mut pts = Vec::new();
            for w in path.points.windows(2) {
                let (a, b) = (w[0], w[1]);
                let len = libm::hypot(f64::from(b.x - a.x), f64::from(b.y - a.y));
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "samples along a segment"
                )]
                let n = (libm::ceil(len / 500.0) as u32).max(1);
                for i in 0..n {
                    let t = f64::from(i) / f64::from(n);
                    let p = (
                        f64::from(a.x) + t * f64::from(b.x - a.x),
                        f64::from(a.y) + t * f64::from(b.y - a.y),
                    );
                    let q = warp.apply(p);
                    pts.push(pt(q.0, q.1));
                }
            }
            if let Some(&last) = path.points.last() {
                let q = warp.apply((f64::from(last.x), f64::from(last.y)));
                pts.push(pt(q.0, q.1));
            }
            pts.dedup();
            path.points = pts;
        }
    }
    paths
}

/// The grating's curves and ties before any warp, with the rim circle.
fn straight_curves(spec: &MoireSpec) -> Vec<Path> {
    let r_out = f64::from(spec.diameter / 2 - spec.rim);
    let reach = r_out + 1_000.0;
    let p = f64::from(spec.pitch);
    let span = f64::from(spec.span);
    let mut paths = Vec::new();
    let mut source = 0;
    let mut push = |points: Vec<Point>, closed: bool, paths: &mut Vec<Path>| {
        let mut points = points;
        points.dedup();
        if points.len() >= 2 {
            source += 1;
            paths.push(Path {
                source,
                points,
                closed,
            });
        }
    };
    let ring = |cx: f64, r: f64| {
        let mut pts = flatten(&circle(round(cx), 0, 2 * round(r), true), EPS_F);
        pts.dedup();
        pts
    };
    push(ring(0.0, r_out), true, &mut paths);
    match spec.form {
        Form::Lines | Form::Waves => {
            let t = f64::from(spec.angle_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
            let (c, s) = (libm::cos(t), libm::sin(t));
            // (u along the bars, v across), turned by t.
            let at = |u: f64, v: f64| pt(c * u - s * v, s * u + c * v);
            #[expect(clippy::cast_possible_truncation, reason = "a line count")]
            let k_max = libm::ceil(reach / p) as i32;
            for k in -k_max..=k_max {
                let v = f64::from(k) * p;
                if v.abs() >= reach {
                    continue;
                }
                let half = libm::sqrt(reach * reach - v * v);
                push(vec![at(-half, v), at(half, v)], false, &mut paths);
                // Ties across the slot above this bar, staggered by half a
                // span from the slot below.
                let v2 = v + p;
                let far = v.abs().max(v2.abs());
                let chord = libm::sqrt((reach * reach - far * far).max(0.0));
                let stagger = if k.rem_euclid(2) == 0 {
                    0.0
                } else {
                    span / 2.0
                };
                #[expect(clippy::cast_possible_truncation, reason = "a tie count")]
                let j_max = libm::ceil(chord / span) as i32 + 1;
                for j in -j_max..=j_max {
                    let u = f64::from(j) * span + stagger;
                    if u.abs() < chord {
                        push(vec![at(u, v - OVER), at(u, v2 + OVER)], false, &mut paths);
                    }
                }
            }
        }
        Form::Rings => {
            let cx = f64::from(spec.shift);
            // A solid hub of about a pitch, then a bar circle every pitch out
            // past the rim (offset rings reach further on one side).
            let r_hub = p;
            let r_max = r_out + cx.abs() + p;
            let mut k = 0;
            loop {
                let r = r_hub + f64::from(k) * p;
                if r > r_max {
                    break;
                }
                push(ring(cx, r), true, &mut paths);
                // Ties across the slot outside this circle, about a span
                // apart round it, staggered by half a step from the slot
                // inside.
                let r2 = r + p;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a tie count"
                )]
                let n = (libm::ceil(core::f64::consts::TAU * r2 / span) as u32).max(3);
                let step = core::f64::consts::TAU / f64::from(n);
                let stagger = if k % 2 == 0 { 0.0 } else { step / 2.0 };
                for j in 0..n {
                    let a = stagger + step * f64::from(j);
                    let (ca, sa) = (libm::cos(a), libm::sin(a));
                    push(
                        vec![
                            pt(cx + (r - OVER) * ca, (r - OVER) * sa),
                            pt(cx + (r2 + OVER) * ca, (r2 + OVER) * sa),
                        ],
                        false,
                        &mut paths,
                    );
                }
                k += 1;
            }
        }
        Form::Spokes => {
            let n = spec.spokes.max(6);
            // The hub where the slots between spokes narrow to the minimum:
            // spokes a bar plus a 3 mm slot apart.
            let r_hub = f64::from(n) * (f64::from(spec.bar) + 3_000.0) / core::f64::consts::TAU;
            push(ring(0.0, r_hub), true, &mut paths);
            let t0 = f64::from(spec.angle_mdeg) / 1000.0 * core::f64::consts::PI / 180.0;
            for j in 0..n {
                let a = t0 + core::f64::consts::TAU * f64::from(j) / f64::from(n);
                let (ca, sa) = (libm::cos(a), libm::sin(a));
                push(
                    vec![
                        pt((r_hub - OVER) * ca, (r_hub - OVER) * sa),
                        pt(reach * ca, reach * sa),
                    ],
                    false,
                    &mut paths,
                );
            }
            // Tie rings so no spoke runs further than a span unsupported.
            #[expect(clippy::cast_possible_truncation, reason = "a tie ring count")]
            let rings = (libm::ceil((r_out - r_hub) / span) as i32 - 1).max(0);
            for m in 1..=rings {
                let r = r_hub + (r_out - r_hub) * f64::from(m) / f64::from(rings + 1);
                push(ring(0.0, r), true, &mut paths);
            }
        }
    }
    paths
}

/// The holes: (round holes, opened slots).
pub fn moire(spec: &MoireSpec, min_gap: i32, tol: i32) -> Result<(Vec<Contour>, Opened), OpError> {
    let all = faces(&node(&curves(spec, min_gap)));
    let hi = f64::from(spec.diameter / 2 - spec.rim);
    let lo = if spec.form == Form::Spokes {
        f64::from(spec.spokes.max(6)) * (f64::from(spec.bar) + 3_000.0) / core::f64::consts::TAU
    } else {
        0.0
    };
    let cells: Vec<_> = all
        .into_iter()
        .filter(|f| {
            // The centre of the face's area: inside the rim, and outside
            // the spokes' hub.
            let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
            for (p, q) in f.outer.iter().zip(f.outer.iter().cycle().skip(1)) {
                let (px, py, qx, qy) = (
                    f64::from(p.x),
                    f64::from(p.y),
                    f64::from(q.x),
                    f64::from(q.y),
                );
                let k = px * qy - qx * py;
                (a, cx, cy) = (a + k, cx + (px + qx) * k, cy + (py + qy) * k);
            }
            if a.abs() < 1.0 {
                return false;
            }
            let r = libm::hypot(cx / (3.0 * a), cy / (3.0 * a));
            r > lo && r < hi
        })
        .collect();
    let opened = open_faces(&cells, spec.bar, spec.corner, min_gap, HOLE_MIN, tol)?;
    let mut round_holes = Vec::new();
    if spec.hang_hole > 0 {
        round_holes.push(circle(
            0,
            -(spec.diameter / 2 - spec.rim / 2),
            spec.hang_hole,
            false,
        ));
    }
    Ok((round_holes, opened))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::compose::cut_holes;
    use ll_core::ops::{Bool, boolean};
    use ll_core::validate::{connectivity, min_gap, min_width};

    fn material(spec: &MoireSpec) -> (Vec<ll_core::ops::Shape>, Opened) {
        let (round, opened) = moire(spec, 2_500, 10).unwrap();
        let outline = circle(0, 0, spec.diameter, true);
        let m = cut_holes(&[outline], &round, 10, 2_500).unwrap().material;
        (
            boolean(&m, &opened.holes, Bool::Difference).unwrap(),
            opened,
        )
    }

    #[test]
    fn every_form_cuts_one_clean_connected_sheet() {
        for spec in [
            MoireSpec::lines_240(),
            MoireSpec {
                angle_mdeg: 4_000,
                ..MoireSpec::lines_240()
            },
            MoireSpec {
                form: Form::Rings,
                ..MoireSpec::lines_240()
            },
            MoireSpec {
                form: Form::Rings,
                shift: 8_000,
                ..MoireSpec::lines_240()
            },
            MoireSpec {
                form: Form::Spokes,
                ..MoireSpec::lines_240()
            },
        ] {
            let (m, opened) = material(&spec);
            let what = format!("{:?} {} {}", spec.form, spec.angle_mdeg, spec.shift);
            assert!(
                opened.holes.len() > 40,
                "{what}: {} slots",
                opened.holes.len()
            );
            assert!(connectivity(&m).is_empty(), "{what} falls apart");
            assert!(
                min_width(&m, 2_400, 10).unwrap().is_empty(),
                "{what}: thin bars"
            );
            assert!(
                min_gap(&m, 2_500, 10).unwrap().is_empty(),
                "{what}: narrow slots"
            );
        }
    }

    /// The longest straight run of a slot's outline, µm: a slot's long side
    /// is a bar's unsupported length.
    fn longest_side(shape: &ll_core::ops::Shape) -> f64 {
        let ring = &shape[0];
        let (mut best, mut run) = (0.0_f64, 0.0_f64);
        let mut dir: Option<(f64, f64)> = None;
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
            let len = libm::hypot(dx, dy);
            if len < 1.0 {
                continue;
            }
            let d = (dx / len, dy / len);
            run = match dir {
                Some(p) if p.0 * d.0 + p.1 * d.1 > 0.999 => run + len,
                _ => len,
            };
            dir = Some(d);
            best = best.max(run);
        }
        best
    }

    #[test]
    fn ties_keep_every_bar_within_the_span() {
        for form in [Form::Lines, Form::Rings] {
            let spec = MoireSpec {
                form,
                ..MoireSpec::lines_240()
            };
            let (_, opened) = moire(&spec, 2_500, 10).unwrap();
            for h in &opened.holes {
                // A slot's long side is at most a span (less a bar): an arc
                // slot's chord runs a little straighter than its arc.
                let side = longest_side(h);
                assert!(side <= f64::from(spec.span), "{form:?}: a {side:.0} µm bar");
            }
        }
    }

    #[test]
    fn beat_periods_follow_the_formulas() {
        let s = MoireSpec::lines_240();
        // 5.5 mm at 4°: 78.8 mm; 5.5 against 5.775 mm (5% more): 115.5 mm.
        assert!(
            (s.beat_turn(4.0) - 78_798.0).abs() < 1.0,
            "{}",
            s.beat_turn(4.0)
        );
        assert!(
            (s.beat_pitch(5_775) - 115_500.0).abs() < 1.0,
            "{}",
            s.beat_pitch(5_775)
        );
    }

    #[test]
    fn waves_cut_clean_and_clamp_to_open_slots() {
        let spec = MoireSpec {
            form: Form::Waves,
            pitch: 7_500,
            ..MoireSpec::lines_240()
        };
        let w = spec.wave_warp(2_500);
        assert!(f64::from(spec.pitch) * w.bar_factor() >= 5_000.0);
        assert!(matches!(w, crate::warp::Warp::Wave { a, .. } if a > 0.0));
        let (m, opened) = material(&spec);
        assert!(opened.holes.len() > 30);
        assert!(connectivity(&m).is_empty(), "waves fall apart");
        assert!(min_width(&m, 2_400, 10).unwrap().is_empty(), "thin bars");
        assert!(min_gap(&m, 2_500, 10).unwrap().is_empty(), "narrow slots");
        // A big wave on a fine pitch is clamped.
        let fine = MoireSpec {
            form: Form::Waves,
            wave: 20_000,
            ..MoireSpec::lines_240()
        };
        assert!(matches!(fine.wave_warp(2_500), crate::warp::Warp::Wave { a, .. } if a < 20_000.0));
    }

    #[test]
    fn a_turn_turns_the_lines() {
        let a = moire(&MoireSpec::lines_240(), 2_500, 10).unwrap();
        let b = moire(
            &MoireSpec {
                angle_mdeg: 4_000,
                ..MoireSpec::lines_240()
            },
            2_500,
            10,
        )
        .unwrap();
        assert_ne!(a, b);
    }
}
