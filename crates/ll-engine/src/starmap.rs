//! Star-map pieces (PLAN §4a, M2p): `ll_gen::starmap`'s sky made into a
//! cut disc: star holes, engraved faint stars, the horizon scored, a hang
//! hole, and optionally the moon's phase and a lace rim.

use crate::pipeline::ProfilesIn;
use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean};
use ll_export::shapes::circle;
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_gen::starmap::{MapSpec, Star, julian_day, lace_rim, moon_phase, moon_shape, sky};

/// How to make the map, µm (magnitudes plain).
#[derive(Clone, Debug, PartialEq)]
pub struct MapOptions {
    /// The disc's diameter.
    pub diameter: i32,
    /// The solid rim round the sky.
    pub rim: i32,
    /// The faintest star shown.
    pub mag: f64,
    /// The brightest star's hole.
    pub max_hole: i32,
    /// The smallest hole that drops out.
    pub min_hole: i32,
    /// The moon's phase in the rim.
    pub moon: bool,
    /// A lace rim.
    pub lace: bool,
    /// Words engraved along the bottom of the rim (a name, a date).
    pub label: Option<String>,
}

/// The disc for the moment `unix` (UTC) at `lat`, `lon`, cut from wood `p`:
/// the document and lines about it.
///
/// # Errors
/// A geometry failure.
pub fn piece(
    stars: &[Star],
    unix: i64,
    (lat, lon): (f64, f64),
    o: &MapOptions,
    p: &ProfilesIn,
) -> Result<(Document, Vec<String>), String> {
    let radius = o.diameter / 2 - o.rim;
    let map = sky(
        stars,
        julian_day(unix),
        lat,
        lon,
        &MapSpec {
            radius,
            mag_limit: o.mag,
            max_hole: o.max_hole,
            min_hole: o.min_hole,
            min_gap: p.min_gap,
            edge: p.min_width,
        },
    );
    // The disc, less the star holes and the hang hole in the rim.
    let ring = |c: (i32, i32), d: i32, n: u32| -> Shape {
        vec![
            (0..n)
                .map(|k| {
                    let t = 2.0 * core::f64::consts::PI * f64::from(k) / f64::from(n);
                    #[expect(clippy::cast_possible_truncation, reason = "within the disc, µm")]
                    let q = Point::new(
                        c.0 + libm::round(f64::from(d / 2) * libm::cos(t)) as i32,
                        c.1 + libm::round(f64::from(d / 2) * libm::sin(t)) as i32,
                    );
                    q
                })
                .collect(),
        ]
    };
    let mut holes: Vec<Shape> = map.holes.iter().map(|&(c, d)| ring(c, d, 32)).collect();
    holes.push(ring((0, -(o.diameter / 2 - o.rim / 2)), 4_000, 32));
    // The moon's phase in the rim at the bottom, opposite the hang hole:
    // its lit part cut through, or its outline scored when too thin.
    let (lit, waxing) = moon_phase(julian_day(unix));
    // The label along the bottom of the rim; the moon then moves up beside
    // the hang hole (20° clockwise from the top).
    let label = match o.label.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => {
            let cap = (o.rim * 45 / 100).min(5_000);
            let baseline = o.diameter / 2 - (o.rim - cap) / 2;
            let l = ll_gen::text::line(t, cap)?;
            let half = ll_gen::text::arc_half_angle(&l, baseline);
            if half > 1.2 {
                return Err(format!(
                    "the label is too long for the rim ({} mm of text)",
                    mm(l.width)
                ));
            }
            Some((ll_gen::text::on_arc(&l, baseline), half))
        }
        None => None,
    };
    let moon_angle = if label.is_some() {
        20f64.to_radians()
    } else {
        core::f64::consts::PI
    };
    let moon_r = f64::from(o.diameter / 2 - o.rim / 2);
    #[expect(clippy::cast_possible_truncation, reason = "within the rim, µm")]
    let moon_at = (
        libm::round(moon_r * libm::sin(moon_angle)) as i32,
        libm::round(-moon_r * libm::cos(moon_angle)) as i32,
    );
    let moon_d = (o.rim - 4_000).min(10_000);
    let mut moon_scored = Vec::new();
    let mut moon_line = None;
    if o.moon {
        // Seen from the southern hemisphere the lit side flips.
        let right = waxing == (lat >= 0.0);
        match moon_shape(moon_at, moon_d, lit, right, p.min_width) {
            Some(pts) => holes.push(vec![
                pts.into_iter().map(|(x, y)| Point::new(x, y)).collect(),
            ]),
            None => moon_scored.push(circle(moon_at.0, moon_at.1, moon_d)),
        }
        moon_line = Some(format!(
            "The moon: {:.0}% lit, {} ({}).",
            lit * 100.0,
            if waxing { "waxing" } else { "waning" },
            if moon_scored.is_empty() {
                "its lit part cut through in the rim"
            } else {
                "too thin to cut: its outline is scored"
            }
        ));
    }
    // The lace rim's holes, clear of the hang hole and the moon.
    let mut lace_holes = 0;
    if o.lace {
        let mid = f64::from(radius + o.diameter / 2) / 2.0;
        let keep =
            (f64::from(moon_d.max(4_000)) / 2.0 + 2.0 * f64::from(p.min_width) + 2_000.0) / mid;
        let mut skip = vec![0.0];
        if o.moon {
            skip.push(moon_angle);
        }
        // The label's span, in steps no wider than `keep`.
        if let Some((_, half)) = &label {
            let n = libm::ceil(half / keep).max(1.0);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a few steps"
            )]
            for k in 0..=(2 * n as u32) {
                skip.push(core::f64::consts::PI - half + half * f64::from(k) / n);
            }
        }
        for h in lace_rim(radius, o.diameter / 2, p.min_width, p.min_gap, &skip, keep) {
            holes.push(vec![h.into_iter().map(|(x, y)| Point::new(x, y)).collect()]);
            lace_holes += 1;
        }
    }
    let disc = vec![ring((0, 0), o.diameter, 256)];
    let material = boolean(&disc, &holes, Bool::Difference).map_err(|e| e.to_string())?;
    let (cut, release) = crate::export::kerfed(&material, p.kerf())?;
    let off = o.diameter / 2 + 5_000;
    let mv = |cs: Vec<ll_core::geom::Contour>| -> Vec<ll_core::geom::Contour> {
        cs.into_iter().map(|c| c.translated(off, off)).collect()
    };
    // Faint stars engraved as 1 mm dots; the horizon scored.
    let dots: Vec<_> = map
        .dots
        .iter()
        .map(|&(x, y)| circle(x + off, y + off, 1_000))
        .collect();
    let mut dots = dots;
    if let Some((shapes, _)) = &label {
        for ring in shapes.iter().flatten() {
            let pts: Vec<Point> = ring
                .iter()
                .map(|q| Point::new(q.x + off, q.y + off))
                .collect();
            if let Some(c) = ll_core::finalize::refit(&pts, true, 10) {
                dots.push(c);
            }
        }
    }
    let mut horizon = vec![circle(off, off, 2 * radius)];
    horizon.extend(moon_scored.into_iter().map(|c| c.translated(off, off)));
    let doc = Document {
        width_um: 2 * off,
        height_um: 2 * off,
        paths: [
            (Op::Engrave, dots),
            (Op::Score, horizon),
            (Op::Cut, mv(cut)),
            (Op::Release, mv(release)),
        ]
        .into_iter()
        .filter(|(_, c)| !c.is_empty())
        .map(|(op, contours)| PathItem { op, contours })
        .collect(),
    };
    let mut lines = vec![
        format!(
            "{} stars brighter than magnitude {} above the horizon.",
            map.shown, o.mag
        ),
        format!(
            "{} holes ({}–{} mm), {} engraved dots{}; north up, east on the left (as seen looking up). {} mm across.",
            map.holes.len(),
            mm(o.min_hole),
            mm(o.max_hole),
            map.dots.len(),
            if map.crowded > 0 {
                format!(
                    " ({} of them too close to a brighter star for a hole)",
                    map.crowded
                )
            } else {
                String::new()
            },
            mm(o.diameter)
        ),
        format!(
            "note: holes down to {} mm: lower the smallest hole to the one that dropped out on your extras sheet's tiny-hole patch for more holes.",
            mm(o.min_hole)
        ),
    ];
    if o.lace {
        lines.push(if lace_holes > 0 {
            format!("A lace rim of {lace_holes} holes, {} mm wide.", mm(o.rim))
        } else {
            format!(
                "note: the {} mm rim is too narrow for lace: try 22 mm",
                mm(o.rim)
            )
        });
    }
    if let Some(m) = moon_line {
        lines.insert(2, m);
    }
    Ok((doc, lines))
}
