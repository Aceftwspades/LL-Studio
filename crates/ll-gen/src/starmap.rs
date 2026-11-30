//! Star maps (PLAN §4a, M2p): the sky over a place at a moment, stars as
//! holes sized by magnitude, the faint ones engraved.
//!
//! - **Positions:** a star's J2000 position is precessed to the date (IAU
//!   1976: Lieske's ζ, z, θ), turned by the local sidereal time (GMST, IAU
//!   1982, from UT taken as UTC) into altitude and azimuth. Nutation (≤ 20″),
//!   aberration (≤ 20″) and proper motion are left out, and so is
//!   refraction (0.5° at the horizon, under 0.1° above 10°). Against
//!   astropy's full model the fixtures are within 0.0096° (34″); the plan
//!   asks 0.5°.
//! - **Projection:** stereographic about the zenith, the horizon at the
//!   edge, north up and east on the left (the sky as seen looking up).
//! - **Holes:** a star's hole shrinks with magnitude, from `max_hole` for the
//!   brightest down to the wood's smallest hole that drops out; fainter
//!   stars are engraved dots. Where two holes would leave less than the
//!   minimum gap the fainter becomes a dot.

/// A catalogue star: J2000 position, degrees, and visual magnitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Star {
    /// Right ascension, degrees.
    pub ra: f64,
    /// Declination, degrees.
    pub dec: f64,
    /// Visual magnitude.
    pub mag: f64,
}

/// Reads the Yale Bright Star Catalogue, 5th edition (VizieR V/50,
/// `catalog`): fixed-width lines, J2000 position in bytes 76–90, V
/// magnitude in 103–107. Lines without a position (the few withdrawn
/// entries) are skipped.
#[must_use]
pub fn parse_bsc5(text: &str) -> Vec<Star> {
    let field = |l: &str, a: usize, b: usize| -> Option<f64> {
        l.get(a - 1..b).and_then(|s| s.trim().parse().ok())
    };
    text.lines()
        .filter_map(|l| {
            let (h, m, s) = (field(l, 76, 77)?, field(l, 78, 79)?, field(l, 80, 83)?);
            let sign = if l.get(83..84)? == "-" { -1.0 } else { 1.0 };
            let (d, dm, ds) = (field(l, 85, 86)?, field(l, 87, 88)?, field(l, 89, 90)?);
            let mag = field(l, 103, 107)?;
            Some(Star {
                ra: 15.0 * (h + m / 60.0 + s / 3_600.0),
                dec: sign * (d + dm / 60.0 + ds / 3_600.0),
                mag,
            })
        })
        .collect()
}

/// The Julian day of a Unix time (UTC).
#[must_use]
pub fn julian_day(unix: i64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "seconds since 1970, exact to the ms"
    )]
    let s = unix as f64;
    s / 86_400.0 + 2_440_587.5
}

/// Greenwich mean sidereal time, degrees (IAU 1982).
#[must_use]
pub fn gmst(jd: f64) -> f64 {
    let d = jd - 2_451_545.0;
    let t = d / 36_525.0;
    (280.460_618_37 + 360.985_647_366_29 * d + 0.000_387_933 * t * t - t * t * t / 38_710_000.0)
        .rem_euclid(360.0)
}

/// J2000 → mean equator and equinox of `jd` (IAU 1976 precession), degrees.
#[must_use]
pub fn precess(ra: f64, dec: f64, jd: f64) -> (f64, f64) {
    let t = (jd - 2_451_545.0) / 36_525.0;
    let arc = |a: f64| (a / 3_600.0).to_radians();
    let zeta = arc(2_306.218_1 * t + 0.301_88 * t * t + 0.017_998 * t * t * t);
    let z = arc(2_306.218_1 * t + 1.094_68 * t * t + 0.018_203 * t * t * t);
    let theta = arc(2_004.310_9 * t - 0.426_65 * t * t - 0.041_833 * t * t * t);
    let (a0, d0) = (ra.to_radians(), dec.to_radians());
    let a = libm::cos(d0) * libm::sin(a0 + zeta);
    let b =
        libm::cos(theta) * libm::cos(d0) * libm::cos(a0 + zeta) - libm::sin(theta) * libm::sin(d0);
    let c =
        libm::sin(theta) * libm::cos(d0) * libm::cos(a0 + zeta) + libm::cos(theta) * libm::sin(d0);
    (
        (libm::atan2(a, b) + z).to_degrees().rem_euclid(360.0),
        libm::asin(c.clamp(-1.0, 1.0)).to_degrees(),
    )
}

/// Altitude and azimuth (from north through east), degrees, of a J2000
/// position at `jd` (UT) from latitude `lat`, longitude `lon` (east +).
#[must_use]
pub fn alt_az(ra: f64, dec: f64, jd: f64, lat: f64, lon: f64) -> (f64, f64) {
    let (ra, dec) = precess(ra, dec, jd);
    let h = (gmst(jd) + lon - ra).to_radians();
    let (d, p) = (dec.to_radians(), lat.to_radians());
    let alt = libm::asin(
        (libm::sin(p) * libm::sin(d) + libm::cos(p) * libm::cos(d) * libm::cos(h)).clamp(-1.0, 1.0),
    );
    let az = libm::atan2(
        -libm::cos(d) * libm::sin(h),
        libm::sin(d) * libm::cos(p) - libm::cos(d) * libm::sin(p) * libm::cos(h),
    );
    (alt.to_degrees(), az.to_degrees().rem_euclid(360.0))
}

/// The map's point for (alt, az), µm from its centre, `r` the horizon's
/// radius: stereographic about the zenith, north up, east left.
#[must_use]
pub fn project(alt: f64, az: f64, r: f64) -> (f64, f64) {
    let rho = r * libm::tan((90.0 - alt).to_radians() / 2.0);
    let a = az.to_radians();
    (-rho * libm::sin(a), -rho * libm::cos(a))
}

/// The moon's phase at `jd` (UT): the lit fraction of its disc, 0…1, and
/// whether it's waxing. Meeus (Astronomical Algorithms, 47 and 48.4): the
/// phase angle from the mean elongation and anomalies, good to about 0.01
/// in the lit fraction.
#[must_use]
pub fn moon_phase(jd: f64) -> (f64, bool) {
    let t = (jd - 2_451_545.0) / 36_525.0;
    let deg = |v: f64| v.rem_euclid(360.0).to_radians();
    let d = deg(297.850_192_1 + 445_267.111_403_4 * t - 0.001_881_9 * t * t);
    let m = deg(357.529_109_2 + 35_999.050_290_9 * t - 0.000_153_6 * t * t);
    let mp = deg(134.963_396_4 + 477_198.867_505_5 * t + 0.008_741_4 * t * t);
    let i = 180.0 - d.to_degrees() - 6.289 * libm::sin(mp) + 2.100 * libm::sin(m)
        - 1.274 * libm::sin(2.0 * d - mp)
        - 0.658 * libm::sin(2.0 * d)
        - 0.214 * libm::sin(2.0 * mp)
        - 0.110 * libm::sin(d);
    let lit = (1.0 + libm::cos(i.to_radians())) / 2.0;
    // Waxing while the moon's elongation east of the sun is under 180°,
    // the phase angle then falling from 180° to 0.
    let waxing = i.rem_euclid(360.0) < 180.0 && i.rem_euclid(360.0) > 0.0;
    (lit, waxing)
}

/// The lit part of a moon `d` across at `c`, `lit` of it lit, waxing or
/// not, as a closed polygon (µm), the sky as seen from the northern
/// hemisphere (a waxing moon lit on the right). `None` when it's too thin
/// for `min_width` (or none of it is lit).
#[must_use]
pub fn moon_shape(
    c: (i32, i32),
    d: i32,
    lit: f64,
    waxing: bool,
    min_width: i32,
) -> Option<Vec<(i32, i32)>> {
    let r = f64::from(d) / 2.0;
    // The lit part's width across the middle: lit·d.
    if lit * f64::from(d) < f64::from(min_width) {
        return None;
    }
    let side = if waxing { 1.0 } else { -1.0 };
    // The terminator: a half ellipse with half-width r·(1 − 2·lit), towards
    // the lit limb for a crescent and away from it for a gibbous moon.
    let e = r * (1.0 - 2.0 * lit);
    let n = 24;
    let mut pts = Vec::new();
    #[expect(clippy::cast_possible_truncation, reason = "within the rim, µm")]
    let p = |x: f64, y: f64| (c.0 + libm::round(x) as i32, c.1 + libm::round(y) as i32);
    for k in 0..=n {
        // The limb, top to bottom on the lit side.
        let a = core::f64::consts::PI * f64::from(k) / f64::from(n) - core::f64::consts::FRAC_PI_2;
        pts.push(p(side * r * libm::cos(a), r * libm::sin(a)));
    }
    for k in (1..n).rev() {
        let a = core::f64::consts::PI * f64::from(k) / f64::from(n) - core::f64::consts::FRAC_PI_2;
        pts.push(p(side * e * libm::cos(a), r * libm::sin(a)));
    }
    pts.dedup();
    Some(pts)
}

/// A lace rim: elliptical holes round the ring from `r_in` to `r_out`
/// (µm), long way radial, each `min_width` clear of its neighbours, the
/// ring and the edge; none within `keep` (radians, either side) of the
/// angles in `skip` (from the top, clockwise), where the hang hole and the
/// moon sit. Each hole is a closed polygon, counter-clockwise.
#[must_use]
pub fn lace_rim(
    r_in: i32,
    r_out: i32,
    min_width: i32,
    min_gap: i32,
    skip: &[f64],
    keep: f64,
) -> Vec<Vec<(i32, i32)>> {
    use core::f64::consts::{FRAC_PI_2, PI};
    let w = f64::from(min_width) + 50.0;
    let (a, b) = (f64::from(r_in) + w, f64::from(r_out) - w);
    let len = b - a;
    // An ellipse twice as long as wide, at least the minimum gap wide.
    let wide = (len / 2.0).max(f64::from(min_gap) + 50.0);
    if len < wide {
        return Vec::new();
    }
    // Neighbours a minimum width apart where the ellipses are widest.
    let mid = (a + b) / 2.0;
    let n = libm::floor(2.0 * PI * mid / (wide + w));
    if n < 6.0 {
        return Vec::new();
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a hole count"
    )]
    let count = n as u32;
    let mut out = Vec::new();
    for k in 0..count {
        let t = 2.0 * PI * f64::from(k) / n;
        let near = skip.iter().any(|&s| {
            let d = (t - s).rem_euclid(2.0 * PI);
            d.min(2.0 * PI - d) < keep
        });
        if near {
            continue;
        }
        // Angle from the top, clockwise (y down).
        let ang = t - FRAC_PI_2;
        let (c, s) = (libm::cos(ang), libm::sin(ang));
        let pts: Vec<(i32, i32)> = (0..32)
            .map(|j| {
                let u = 2.0 * PI * f64::from(j) / 32.0;
                let (along, across) = (len / 2.0 * libm::cos(u), wide / 2.0 * libm::sin(u));
                let r = mid + along;
                #[expect(clippy::cast_possible_truncation, reason = "within the rim, µm")]
                let p = (
                    libm::round(r * c - across * s) as i32,
                    libm::round(r * s + across * c) as i32,
                );
                p
            })
            .collect();
        out.push(pts);
    }
    out
}

/// What to draw, µm.
#[derive(Clone, Debug, PartialEq)]
pub struct MapSpec {
    /// The sky's radius (the horizon).
    pub radius: i32,
    /// Stars brighter than this (smaller) are shown.
    pub mag_limit: f64,
    /// The brightest star's hole.
    pub max_hole: i32,
    /// The smallest hole that drops out in this wood.
    pub min_hole: i32,
    /// The wood's minimum gap between holes.
    pub min_gap: i32,
    /// Clear of the edge by this much.
    pub edge: i32,
}

/// The stars placed: holes (centre, diameter) and engraved dots (centres).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sky {
    /// Through-holes: centre and diameter, µm.
    pub holes: Vec<((i32, i32), i32)>,
    /// Engraved dots, µm.
    pub dots: Vec<(i32, i32)>,
    /// Stars above the horizon and brighter than the limit.
    pub shown: usize,
    /// Holes turned to dots for the minimum gap.
    pub crowded: usize,
}

/// Places `stars` for the moment `jd` (UT) at `lat`, `lon`.
#[must_use]
pub fn sky(stars: &[Star], jd: f64, lat: f64, lon: f64, spec: &MapSpec) -> Sky {
    let r = f64::from(spec.radius);
    let mut up: Vec<(f64, f64, f64)> = stars
        .iter()
        .filter(|s| s.mag <= spec.mag_limit)
        .filter_map(|s| {
            let (alt, az) = alt_az(s.ra, s.dec, jd, lat, lon);
            (alt > 0.0).then(|| {
                let (x, y) = project(alt, az, r);
                (x, y, s.mag)
            })
        })
        .collect();
    // Brightest first, so a crowded hole gives way to a brighter one.
    up.sort_by(|a, b| a.2.total_cmp(&b.2));
    let bright = up.first().map_or(0.0, |s| s.2.min(0.0));
    let size = |mag: f64| {
        // Linear in magnitude from max_hole (at the brightest, or 0) to
        // min_hole at the limit; below min_hole only at the very limit.
        let k = ((mag - bright) / (spec.mag_limit - bright).max(0.1)).clamp(0.0, 1.0);
        f64::from(spec.max_hole) - k * f64::from(spec.max_hole - spec.min_hole) * 1.25
    };
    let mut out = Sky {
        shown: up.len(),
        ..Sky::default()
    };
    #[expect(clippy::cast_possible_truncation, reason = "within the map, µm")]
    let um = |v: f64| libm::round(v) as i32;
    for (x, y, mag) in up {
        let d = size(mag);
        let c = (um(x), um(y));
        if d < f64::from(spec.min_hole) {
            out.dots.push(c);
            continue;
        }
        // Inside the edge, and clear of every hole so far.
        let inside = libm::hypot(x, y) + d / 2.0 <= r - f64::from(spec.edge);
        let clear = out.holes.iter().all(|&((hx, hy), hd)| {
            libm::hypot(x - f64::from(hx), y - f64::from(hy))
                >= (d + f64::from(hd)) / 2.0 + f64::from(spec.min_gap)
        });
        if inside && clear {
            out.holes.push((c, um(d)));
        } else {
            out.crowded += usize::from(inside);
            out.dots.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fixtures/starmap/reference.csv: astropy's altitude and azimuth of
    /// synthetic J2000 positions at four local times.
    #[test]
    fn positions_match_astropy_within_0_02_degrees() {
        let csv = include_str!("../../../fixtures/starmap/reference.csv");
        let (mut n, mut worst) = (0, 0.0_f64);
        for line in csv.lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            let num = |i: usize| f[i].parse::<f64>().unwrap();
            // The UTC time as a Unix time.
            let utc = f[1];
            let (date, time) = utc.split_once('T').unwrap();
            let d: Vec<i64> = date.split('-').map(|v| v.parse().unwrap()).collect();
            let t: Vec<f64> = time.split(':').map(|v| v.parse().unwrap()).collect();
            let days = days_from_civil(d[0], d[1], d[2]);
            #[expect(clippy::cast_possible_truncation, reason = "whole seconds")]
            let unix = days * 86_400 + (t[0] * 3_600.0 + t[1] * 60.0 + t[2]) as i64;
            let (lat, lon, ra, dec, alt, az) = (num(2), num(3), num(4), num(5), num(6), num(7));
            let (a, z) = alt_az(ra, dec, julian_day(unix), lat, lon);
            // Separation on the sphere (azimuth is loose near the zenith).
            let sep = libm::acos(
                (libm::sin(a.to_radians()) * libm::sin(alt.to_radians())
                    + libm::cos(a.to_radians())
                        * libm::cos(alt.to_radians())
                        * libm::cos((z - az).to_radians()))
                .clamp(-1.0, 1.0),
            )
            .to_degrees();
            assert!(sep < 0.05, "{line}: got {a:.4} {z:.4}, {sep:.4}° off");
            worst = worst.max(sep);
            n += 1;
        }
        assert_eq!(n, 96);
        // 0.0096° (34″) on the fixtures: the nutation and aberration left
        // out.
        assert!(worst < 0.02, "worst {worst:.4}°");
    }

    /// Days from 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    #[test]
    fn a_bsc5_line_parses() {
        // A line in the V/50 layout (positions in bytes 76–90, V in 103–107):
        // a made-up star at 06 45 08.9, −16 42 58, V −1.46.
        let mut l = vec![b' '; 197];
        let mut put =
            |at: usize, s: &str| l[at - 1..at - 1 + s.len()].copy_from_slice(s.as_bytes());
        put(76, "064508.9-164258");
        put(103, "-1.46");
        let star = parse_bsc5(&String::from_utf8(l).unwrap())[0];
        assert!((star.ra - 101.287_08).abs() < 1e-4, "{}", star.ra);
        assert!((star.dec + 16.716_11).abs() < 1e-4, "{}", star.dec);
        assert!((star.mag + 1.46).abs() < 1e-9);
        assert!(parse_bsc5("too short").is_empty());
    }

    #[test]
    fn holes_by_magnitude_and_crowding() {
        let spec = MapSpec {
            radius: 90_000,
            mag_limit: 5.0,
            max_hole: 4_000,
            min_hole: 1_200,
            min_gap: 1_500,
            edge: 3_000,
        };
        // Two stars side by side near the zenith from the North Pole (any
        // time): the brighter keeps its hole, the fainter is a dot.
        let stars = [
            Star {
                ra: 0.0,
                dec: 89.0,
                mag: 1.0,
            },
            Star {
                ra: 0.0,
                dec: 88.9,
                mag: 2.0,
            },
            Star {
                ra: 180.0,
                dec: 45.0,
                mag: 4.99,
            },
            Star {
                ra: 90.0,
                dec: -10.0,
                mag: 1.0,
            },
        ];
        let s = sky(&stars, 2_451_545.0, 90.0, 0.0, &spec);
        // The southern star is below the horizon.
        assert_eq!(s.shown, 3);
        assert_eq!((s.holes.len(), s.crowded), (1, 1));
        assert_eq!(s.dots.len(), 2, "the crowded one and the faintest");
        assert!(s.holes[0].1 > 3_000);
    }

    #[test]
    fn moon_phases_match_astropy() {
        let csv = include_str!("../../../fixtures/starmap/moon.csv");
        let mut worst = 0.0_f64;
        for line in csv.lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            let (date, time) = f[0].split_once('T').unwrap();
            let d: Vec<i64> = date.split('-').map(|v| v.parse().unwrap()).collect();
            let t: Vec<f64> = time.split(':').map(|v| v.parse().unwrap()).collect();
            #[expect(clippy::cast_possible_truncation, reason = "whole seconds")]
            let unix = days_from_civil(d[0], d[1], d[2]) * 86_400
                + (t[0] * 3_600.0 + t[1] * 60.0 + t[2]) as i64;
            let (lit, waxing) = moon_phase(julian_day(unix));
            let want: f64 = f[1].parse().unwrap();
            worst = worst.max((lit - want).abs());
            assert!((lit - want).abs() < 0.02, "{line}: {lit:.4}");
            // Waxing or waning is only clear away from new and full moon.
            if want > 0.03 && want < 0.97 {
                assert_eq!(waxing, f[2] == "1", "{line}");
            }
        }
        assert!(worst < 0.02, "{worst}");
    }

    #[test]
    fn a_crescent_and_a_gibbous_moon() {
        // The points on the centre line: the limb and the terminator.
        let mid = |s: &[(i32, i32)]| {
            let mut x: Vec<i32> = s.iter().filter(|p| p.1 == 0).map(|p| p.0).collect();
            x.sort_unstable();
            x
        };
        // A waxing crescent: lit on the right, 0.3 of the width.
        let c = moon_shape((0, 0), 8_000, 0.3, true, 1_500).unwrap();
        assert_eq!(mid(&c), [1_600, 4_000]);
        // A waning gibbous: lit on the left, 0.8 of the width.
        let g = moon_shape((0, 0), 8_000, 0.8, false, 1_500).unwrap();
        assert_eq!(mid(&g), [-4_000, 2_400]);
        // A sliver too thin to cut.
        assert!(moon_shape((0, 0), 8_000, 0.1, true, 1_500).is_none());
    }

    #[test]
    fn a_lace_rim_keeps_its_bridges() {
        use ll_core::geom::Point;
        use ll_core::ops::{Bool, boolean};
        use ll_core::validate::{connectivity, min_gap, min_width};
        // A 200 mm disc with a 22 mm rim: holes between 78 and 100 mm.
        let holes = lace_rim(
            78_000,
            100_000,
            2_000,
            2_000,
            &[0.0, core::f64::consts::PI],
            0.12,
        );
        assert!(holes.len() > 40, "{}", holes.len());
        let disc: Vec<Point> = (0..256)
            .map(|k| {
                let t = 2.0 * core::f64::consts::PI * f64::from(k) / 256.0;
                #[expect(clippy::cast_possible_truncation, reason = "a test disc")]
                let p = Point::new(
                    libm::round(100_000.0 * libm::cos(t)) as i32,
                    libm::round(100_000.0 * libm::sin(t)) as i32,
                );
                p
            })
            .collect();
        let sky: Vec<Point> = disc
            .iter()
            .map(|p| Point::new(p.x * 78 / 100, p.y * 78 / 100))
            .collect();
        let cut: Vec<Vec<Vec<Point>>> = holes
            .iter()
            .map(|h| vec![h.iter().map(|&(x, y)| Point::new(x, y)).collect()])
            .collect();
        let rim = boolean(&[vec![disc]], &[vec![sky]], Bool::Difference).unwrap();
        let m = boolean(&rim, &cut, Bool::Difference).unwrap();
        assert!(connectivity(&m).is_empty());
        assert!(min_width(&m, 2_000, 10).unwrap().is_empty());
        assert!(min_gap(&m, 2_000, 10).unwrap().is_empty());
        // The top and bottom (hang hole, moon) stay solid.
        assert!(
            holes
                .iter()
                .all(|h| h.iter().all(|&(x, _)| x.abs() > 2_000))
        );
        // Too narrow a rim: none.
        // A 6 mm rim leaves 1.9 mm, under the minimum gap.
        assert!(lace_rim(94_000, 100_000, 2_000, 2_000, &[], 0.1).is_empty());
    }
}
