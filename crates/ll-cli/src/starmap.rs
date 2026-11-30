//! `ll-cli starmap` (PLAN §4a, M2p): the night sky over a place at a
//! moment, stars as holes by magnitude and the faint ones engraved, in a
//! disc with a solid rim and a hang hole.

use crate::piece::{Rules, um};
use ll_core::geom::Point;
use ll_core::ops::{Bool, Shape, boolean};
use ll_export::shapes::circle;
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_gen::starmap::{MapSpec, julian_day, lace_rim, moon_phase, moon_shape, parse_bsc5, sky};

/// What to make.
pub(crate) struct Options {
    catalog: String,
    date: String,
    time: String,
    zone: String,
    lat: Option<f64>,
    lon: Option<f64>,
    diameter: i32,
    rim: i32,
    mag: f64,
    max_hole: i32,
    min_hole: i32,
    moon: bool,
    lace: bool,
    rim_set: bool,
    pub(crate) rules: Rules,
    thickness: i32,
    pub(crate) out: String,
}

/// Parses the options.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        catalog: String::new(),
        date: String::new(),
        time: "21:00".to_owned(),
        zone: String::new(),
        lat: None,
        lon: None,
        diameter: 200_000,
        rim: 12_000,
        mag: 5.0,
        max_hole: 5_000,
        // ll-gen's HOLE_MIN (6 mm²), until the extras sheet's tiny holes
        // are measured.
        min_hole: 2_800,
        moon: false,
        lace: false,
        rim_set: false,
        rules: Rules::default(),
        thickness: 3_000,
        out: "ll-starmap.svg".to_owned(),
    };
    let deg = |v: Option<&String>, name: &str, lim: f64| -> Result<f64, String> {
        v.and_then(|v| v.parse::<f64>().ok())
            .filter(|d| d.abs() <= lim)
            .ok_or_else(|| format!("{name} needs degrees, −{lim} to {lim}"))
    };
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        let text = || val.cloned().ok_or_else(|| format!("{name} needs a value"));
        match name {
            "--catalog" => o.catalog = text()?,
            "--date" => o.date = text()?,
            "--time" => o.time = text()?,
            "--tz" => o.zone = text()?,
            "--lat" => o.lat = Some(deg(val, name, 90.0)?),
            "--lon" => o.lon = Some(deg(val, name, 180.0)?),
            "--diameter" => o.diameter = um(val, name)?,
            "--rim" => {
                o.rim = um(val, name)?;
                o.rim_set = true;
            }
            "--lace-rim" => {
                o.lace = true;
                i += 1;
                continue;
            }
            "--mag" => {
                o.mag = val
                    .and_then(|v| v.parse().ok())
                    .filter(|m: &f64| (1.0..=6.5).contains(m))
                    .ok_or("--mag is 1 to 6.5 (the faintest star shown)")?;
            }
            "--max-hole" => o.max_hole = um(val, name)?,
            "--moon" => {
                o.moon = true;
                i += 1;
                continue;
            }
            "--min-hole" => o.min_hole = um(val, name)?,
            "--material" => o.rules.material = text()?,
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--thickness" => o.thickness = um(val, name)?,
            "--out" => o.out = text()?,
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    // A lace rim needs room: 22 mm unless asked otherwise.
    if o.lace && !o.rim_set {
        o.rim = 22_000;
    }
    if o.catalog.is_empty() {
        return Err("starmap needs --catalog FILE: the Yale Bright Star Catalogue's `catalog` file from VizieR (V/50)".to_owned());
    }
    if o.date.is_empty() || o.zone.is_empty() || o.lat.is_none() || o.lon.is_none() {
        return Err(
            "starmap needs --date YYYY-MM-DD, --tz ZONE (e.g. Europe/London), --lat and --lon"
                .to_owned(),
        );
    }
    Ok(o)
}

/// Builds the map: its document and the lines to print.
pub(crate) fn run(o: &Options) -> Result<(Document, Vec<String>), String> {
    let text = crate::out::read_file(&o.catalog)
        .map_err(|e| format!("couldn't read {}: {e}", o.catalog))?;
    let stars = parse_bsc5(&text);
    if stars.len() < 1_000 {
        return Err(format!(
            "{} has only {} stars with positions: it isn't the BSC5 `catalog` file",
            o.catalog,
            stars.len()
        ));
    }
    let when = ll_io::when::local(&o.date, &o.time, &o.zone)?;
    let (lat, lon) = (o.lat.unwrap_or(0.0), o.lon.unwrap_or(0.0));
    let p = o.rules.profiles(o.thickness)?;
    let radius = o.diameter / 2 - o.rim;
    let map = sky(
        &stars,
        julian_day(when.unix),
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
    let (lit, waxing) = moon_phase(julian_day(when.unix));
    let moon_at = (0, o.diameter / 2 - o.rim / 2);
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
        let skip: Vec<f64> = if o.moon {
            vec![0.0, core::f64::consts::PI]
        } else {
            vec![0.0]
        };
        for h in lace_rim(radius, o.diameter / 2, p.min_width, p.min_gap, &skip, keep) {
            holes.push(vec![h.into_iter().map(|(x, y)| Point::new(x, y)).collect()]);
            lace_holes += 1;
        }
    }
    let disc = vec![ring((0, 0), o.diameter, 256)];
    let material = boolean(&disc, &holes, Bool::Difference).map_err(|e| e.to_string())?;
    let (cut, release) = ll_engine::export::kerfed(&material, p.kerf())?;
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
            "The sky over {lat:.4}°, {lon:.4}° at {} {} {} (UTC {}, offset {}): {} stars brighter than magnitude {} above the horizon.",
            o.date, o.time, o.zone, when.utc, when.offset, map.shown, o.mag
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
            "note: holes down to {} mm: lower --min-hole to the smallest that dropped out on your extras sheet's tiny-hole patch for more holes.",
            mm(o.min_hole)
        ),
    ];
    if o.lace {
        lines.push(if lace_holes > 0 {
            format!("A lace rim of {lace_holes} holes, {} mm wide.", mm(o.rim))
        } else {
            format!(
                "note: the {} mm rim is too narrow for lace: try --rim 22",
                mm(o.rim)
            )
        });
    }
    if let Some(m) = moon_line {
        lines.insert(2, m);
    }
    if let Some(n) = when.note {
        lines.insert(1, format!("note: {n}"));
    }
    Ok((doc, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the BSC5 file: 1,200 stars on a spiral over the
    /// sky, magnitudes −1 to 6, in the V/50 layout.
    fn catalogue() -> String {
        let mut out = String::new();
        for k in 0..1_200_u32 {
            let f = f64::from(k) / 1_200.0;
            let dec = libm::asin(2.0 * f - 1.0).to_degrees();
            let ra = (f64::from(k) * 137.508) % 360.0;
            let mag = -1.0 + 7.0 * ((f64::from(k) * 0.618_034) % 1.0);
            let h = ra / 15.0;
            let (hh, mm_) = (libm::floor(h), libm::floor((h - libm::floor(h)) * 60.0));
            let ss = ((h - hh) * 60.0 - mm_) * 60.0;
            let a = dec.abs();
            let (dd, dm) = (libm::floor(a), libm::floor((a - libm::floor(a)) * 60.0));
            let ds = libm::floor(((a - dd) * 60.0 - dm) * 60.0);
            let mut l = vec![b' '; 197];
            let pos = format!(
                "{hh:02.0}{mm_:02.0}{ss:04.1}{}{dd:02.0}{dm:02.0}{ds:02.0}",
                if dec < 0.0 { '-' } else { '+' }
            );
            l[75..75 + pos.len()].copy_from_slice(pos.as_bytes());
            let m = format!("{mag:5.2}");
            l[102..107].copy_from_slice(m.as_bytes());
            out.push_str(&String::from_utf8(l).unwrap_or_default());
            out.push('\n');
        }
        out
    }

    #[test]
    fn a_sky_over_london_lints_and_is_one_piece() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/ll-test-bsc5.dat").to_owned();
        crate::out::write_file(&path, &catalogue()).unwrap();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let o = parse(&args(&[
            "--catalog",
            &path,
            "--date",
            "2024-06-21",
            "--time",
            "22:30",
            "--tz",
            "Europe/London",
            "--lat",
            "51.5074",
            "--lon",
            "-0.1278",
            "--moon",
            "--lace-rim",
        ]))
        .unwrap();
        let (doc, lines) = run(&o).unwrap();
        assert!(
            lines.iter().any(|l| l.starts_with("A lace rim of")),
            "{lines:?}"
        );
        // The full moon of 21–22 June 2024.
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("The moon: 100% lit") || l.starts_with("The moon: 99% lit")),
            "{lines:?}"
        );
        assert!(
            lines[0].contains("UTC 2024-06-21T21:30:00Z"),
            "{}",
            lines[0]
        );
        let svg = ll_export::svg::write::write(&doc);
        assert!(ll_export::svg::lint::lint(&svg).is_empty());
        let n = |op: Op| {
            doc.paths
                .iter()
                .find(|p| p.op == op)
                .map_or(0, |p| p.contours.len())
        };
        // One disc; star holes plus the hang hole; some dots; the horizon.
        assert_eq!(n(Op::Release), 1);
        assert!(
            n(Op::Cut) > 20 && n(Op::Engrave) > 20 && n(Op::Score) == 1,
            "{lines:?}"
        );
        assert!(
            parse(&args(&["--catalog", &path])).is_err(),
            "needs a time and place"
        );
    }
}
