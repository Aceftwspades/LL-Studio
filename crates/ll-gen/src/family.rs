//! Band families by name (M1 minimal set): a band's `family` and parameters
//! become hole contours inside the piece outline.
//!
//! - `lace`: a ring of petal holes (`motif`: `lens` or `drop`), an optional
//!   centre hole and a hang hole in the rim (the ornament and the stack's
//!   back layer).
//! - `frame`: a round window with petal notches and a hang hole in the band
//!   (the stack's front layer).
//! - `web`: rings crossed by (twisted) spokes as a face arrangement, every
//!   cell opened with rounded corners (`rings`, `spokes`, `twist` in
//!   millidegrees, `wall`, `corner`, `hub`, `rim`, `centre_hole`, `hang_hole`).
//! - `flower`: Seed / Flower of Life (`generations` 1–4, `fill` petals | all,
//!   `wall`, `corner`, `rim`, `hang_hole`); refuses circles too small for
//!   their petals to open.
//! - `vortex`: a frame with a regular-polygon window (`sides` 3–12, `window`
//!   circumradius, `rotation` in millidegrees, `corner` ≥ g/2, `rim`,
//!   `hang_hole`); stacked with rotation steps it makes a spiral tunnel.
//!
//! Missing parameters take defaults that scale with the outline, so a band
//! with no parameters is a sensible design. Lengths are `Len`, counts `Int`.
//! The outline is centred on (0, 0).

use crate::flower::{Fill, FlowerSpec, flower};
use crate::lace::{LaceSpec, Motif, lace};
use crate::recipe::Wood;
use crate::stack::{StackSpec, front};
use crate::vortex::{VortexSpec, holes as vortex_holes};
use crate::web::{WebSpec, web};
use ll_core::geom::Contour;
use ll_core::geom::Point;
use ll_core::ops::{OpError, Shape};
use ll_model::project::{Band, Outline, ParamKey, ParamValue};
use std::collections::BTreeMap;

/// Why a band couldn't be generated.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FamilyError {
    /// No family by that name.
    #[error("unknown pattern family `{0}`")]
    Unknown(String),
    /// A parameter has the wrong type or is out of range.
    #[error("`{key}`: {why}")]
    BadParam {
        /// The parameter.
        key: String,
        /// What is wrong, in plain words.
        why: String,
    },
    /// The geometry couldn't be built.
    #[error("couldn't build the pattern: {0}")]
    Geometry(String),
    /// The family doesn't support this outline yet.
    #[error("`{0}` supports round outlines only (for now)")]
    Outline(String),
}

/// Family names, for help text and tests.
pub const FAMILIES: [&str; 42] = [
    "lace",
    "photo",
    "topo",
    "kolam",
    "texture",
    "regionfill",
    "isohedral",
    "growth",
    "hyperbolic",
    "deco",
    "tracery",
    "knot",
    "lsystem",
    "reaction",
    "multigrid",
    "maze",
    "landscape",
    "frame",
    "web",
    "flower",
    "vortex",
    "rosette",
    "islamic",
    "voronoi",
    "sunflower",
    "apollonian",
    "doyle",
    "dotfield",
    "kumiko",
    "moire",
    "fractal",
    "curve",
    "julia",
    "chladni",
    "interference",
    "shape",
    "flow",
    "checker",
    "truchet",
    "penrose",
    "dots",
    "solid",
];

/// The families whose pattern is drawn by chance: another seed is another
/// drawing. The others are the same whatever the seed.
const BY_CHANCE: [&str; 13] = [
    "topo",
    "kolam",
    "texture",
    "regionfill",
    "isohedral",
    "growth",
    "reaction",
    "multigrid",
    "maze",
    "landscape",
    "voronoi",
    "dotfield",
    "truchet",
];

/// Whether another seed gives `family` another drawing.
#[must_use]
pub fn by_chance(family: &str) -> bool {
    BY_CHANCE.contains(&family)
}

/// A setting a family read while it drew a band.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// Which.
    pub key: ParamKey,
    /// The value in use: the band's own, or the family's default.
    pub value: ParamValue,
    /// A number's least and most (a length's in µm); `None` for a name.
    pub range: Option<(i64, i64)>,
}

/// The least there is of a pattern between its window and its rim, µm.
const LEAST: i32 = 6_001;

/// A band's settings as a family reads them; with a recorder, every
/// setting read, for [`settings`].
struct Params<'a>(
    &'a BTreeMap<ParamKey, ParamValue>,
    Option<&'a core::cell::RefCell<Vec<Setting>>>,
);

impl Params<'_> {
    fn note(&self, key: &str, value: ParamValue, range: Option<(i64, i64)>) {
        if let Some(seen) = self.1 {
            let mut seen = seen.borrow_mut();
            if !seen.iter().any(|s| s.key.0 == key) {
                seen.push(Setting {
                    key: ParamKey(key.to_owned()),
                    value,
                    range,
                });
            }
        }
    }

    /// A choice by name; `read` finds what the name stands for, and `why`
    /// is said when there's nothing.
    fn choice<T>(
        &self,
        key: &str,
        default: &str,
        why: &str,
        read: impl Fn(&str) -> Option<T>,
    ) -> Result<T, FamilyError> {
        let name = match self.0.get(&ParamKey(key.to_owned())) {
            None => default,
            Some(ParamValue::Text(t)) => t.as_str(),
            Some(_) => return Err(bad(key, why)),
        };
        self.note(key, ParamValue::Text(name.to_owned()), None);
        read(name).ok_or_else(|| bad(key, why))
    }

    fn len(&self, key: &str, default: i32, range: (i32, i32)) -> Result<i32, FamilyError> {
        let v = match self.0.get(&ParamKey(key.to_owned())) {
            None => default,
            Some(ParamValue::Len(v)) => v.get(),
            Some(_) => return Err(bad(key, "needs a length")),
        };
        if let Ok(u) = ll_model::units::Um::new_checked(i64::from(v)) {
            let range = (i64::from(range.0), i64::from(range.1));
            self.note(key, ParamValue::Len(u), Some(range));
        }
        if (range.0..=range.1).contains(&v) {
            Ok(v)
        } else {
            Err(bad(
                key,
                &format!(
                    "{} mm is outside {}–{} mm",
                    f64::from(v) / 1000.0,
                    f64::from(range.0) / 1000.0,
                    f64::from(range.1) / 1000.0
                ),
            ))
        }
    }

    /// The length a band gives for `key`, or `default`: not read yet.
    fn given(&self, key: &str, default: i32) -> i32 {
        match self.0.get(&ParamKey(key.to_owned())) {
            Some(ParamValue::Len(v)) => v.get(),
            _ => default,
        }
    }

    /// How wide the window in the middle of a pattern is that reaches `inner`
    /// from there: no wider than leaves [`LEAST`] of the pattern round it
    /// and the `hub` it has.
    fn window(&self, inner: i32, hub: i32) -> Result<i32, FamilyError> {
        let most = inner - hub.max(0) - LEAST;
        if most < 0 {
            return Err(bad("rim", "leaves no room for the pattern"));
        }
        self.len("centre_hole", 0, (0, 2 * most + 1))
    }

    /// How wide the ring round that window is, as far as there's room.
    fn hub(&self, inner: i32, default: i32) -> Result<i32, FamilyError> {
        let most = inner - self.given("centre_hole", 0) / 2 - LEAST;
        self.len("hub", default, (0, most))
    }

    fn int(&self, key: &str, default: i64, range: (i64, i64)) -> Result<i32, FamilyError> {
        let v = match self.0.get(&ParamKey(key.to_owned())) {
            None => default,
            Some(ParamValue::Int(v)) => *v,
            Some(_) => return Err(bad(key, "needs a whole number")),
        };
        self.note(key, ParamValue::Int(v), Some(range));
        if (range.0..=range.1).contains(&v) {
            i32::try_from(v).map_err(|_| bad(key, "out of range"))
        } else {
            Err(bad(key, &format!("{v} is outside {}–{}", range.0, range.1)))
        }
    }

    fn count(&self, key: &str, default: u32, range: (u32, u32)) -> Result<u32, FamilyError> {
        let v = match self.0.get(&ParamKey(key.to_owned())) {
            None => i64::from(default),
            Some(ParamValue::Int(v)) => *v,
            Some(_) => return Err(bad(key, "needs a whole number")),
        };
        let limits = (i64::from(range.0), i64::from(range.1));
        self.note(key, ParamValue::Int(v), Some(limits));
        u32::try_from(v)
            .ok()
            .filter(|n| (range.0..=range.1).contains(n))
            .ok_or_else(|| bad(key, &format!("{v} is outside {}–{}", range.0, range.1)))
    }

    /// Where the layer stands among those that share their tiles or regions;
    /// none if it has its own.
    fn place(&self) -> Result<Option<crate::relief::Place>, FamilyError> {
        let of = self.count("levels", 0, (0, 8))?;
        if of == 0 {
            return Ok(None);
        }
        Ok(Some(crate::relief::Place {
            behind: of - self.count("level", of, (1, of))?,
            of,
            lit: self.count("lit", 0, (0, 1))? > 0,
        }))
    }
}

fn bad(key: &str, why: &str) -> FamilyError {
    FamilyError::BadParam {
        key: key.to_owned(),
        why: why.to_owned(),
    }
}

/// What a landscape's sky has in it, in a piece `h` µm high. What only counts
/// for a sun, stars or birds is read when there are some.
fn heavens(p: &Params<'_>, h: i32, seed: u64) -> Result<crate::landscape::Heavens, FamilyError> {
    let mut sky = crate::landscape::Heavens {
        rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, h / 3))?,
        wall: p.len("wall", 2_500, (500, 20_000))?,
        sun: p.len("sun", 0, (0, h / 2))?,
        ..crate::landscape::Heavens::default()
    };
    if sky.sun > 0 {
        sky.at = (
            p.int("sun_x", 500, (0, 1_000))?,
            p.int("sun_y", 300, (0, 1_000))?,
        );
        sky.whole = p.count("whole", 0, (0, 1))? == 1;
        sky.crescent = p.count("moon", 0, (0, 1))? == 1;
        let deep = p.int("levels", 0, (0, 5))?;
        if deep > 0 {
            let level = p.int("level", deep.into(), (1, deep.into()))?;
            let ring = p.len("ring", h / 12, (0, h / 2))?;
            (sky.ring, sky.widest) = (ring * (level - 1), ring * (deep - 1));
        }
    }
    sky.stars.count = p.count("stars", 0, (0, 60))?;
    if sky.stars.count > 0 {
        sky.stars.size = p.len("star", 8_000, (3_000, 20_000))?;
        sky.stars.down = p.int("star_y", 400, (0, 1_000))?;
    }
    sky.flock.count = p.count("birds", 0, (0, 9))?;
    sky.flock.seed = seed;
    if sky.flock.count > 0 {
        sky.flock.size = p.len("bird", h / 16, (0, h / 4))?;
        sky.flock.down = p.int("bird_y", 0, (0, 1_000))?;
        sky.flock.curved = p.count("curved", 0, (0, 1))? == 1;
        if sky.flock.curved {
            sky.flock.across = p.int("bird_x", 0, (0, 1_000))?;
        }
    }
    Ok(sky)
}

fn one_of(names: &[&str]) -> String {
    format!("must be one of: {}", names.join(", "))
}

pub(crate) fn scaled(v: i32, num: i32, den: i32) -> i32 {
    i32::try_from(i64::from(v) * i64::from(num) / i64::from(den)).unwrap_or(v)
}

/// What a band cuts: round/curved holes as contours (the composer applies the
/// hole rule), opened arrangement cells as shapes (already filtered), and
/// cells the face filter left solid (Info).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BandHoles {
    /// Contour holes.
    pub contours: Vec<Contour>,
    /// Arrangement holes.
    pub shapes: Vec<Shape>,
    /// Cells left solid (a point on each).
    pub solid: Vec<Point>,
    /// Lines to score on the face, not cut (an engraved curve).
    pub score: Vec<Contour>,
    /// Areas to engrave on the face (filled), not cut: engrave textures.
    pub engrave: Vec<Shape>,
}

/// Rules a band needs from the profiles, and what it may know of the
/// layer in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ctx<'a> {
    /// Minimum gap g, µm.
    pub min_gap: i32,
    /// Flattening tolerance, µm.
    pub tol: i32,
    /// The wood of the layer in front (same frame), for the families that
    /// bridge loose pieces ([`BRIDGED`]): their bars prefer to hide behind
    /// it.
    pub cover: Option<&'a [Shape]>,
    /// Minimum width w, µm, and the grain rule: a wall across the grain
    /// needs `grain_milli`/1000 × w (1000 on ply), the grain along x or y.
    /// For families that shape their own walls freely (landscapes).
    pub grain: Grain,
}

/// The wood's width rule (PLAN §6.3), as the checks apply it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grain {
    /// Minimum width w, µm.
    pub min_width: i32,
    /// Grain factor a, thousandths (ply 1000).
    pub milli: u32,
    /// The grain runs along x (else y).
    pub along_x: bool,
}

impl Grain {
    /// Ply: 2.5 mm, no grain.
    pub const PLY: Self = Self {
        min_width: 2_500,
        milli: 1_000,
        along_x: true,
    };
}

/// The families whose bars tie loose pieces back ([`ll_core::bridge`]):
/// given the layer in front's wood, they hide them behind it.
pub const BRIDGED: [&str; 5] = ["chladni", "interference", "shape", "reaction", "photo"];

fn contours(c: Vec<Contour>) -> BandHoles {
    BandHoles {
        contours: c,
        ..BandHoles::default()
    }
}

/// The settings `band`'s family reads in `outline`, in the order it reads
/// them: what an editor offers for that family. Draws the band once to find
/// them (a family reads some settings only where it needs them).
pub fn settings(band: &Band, outline: &Outline, ctx: &Ctx<'_>) -> Vec<Setting> {
    holes_and_settings(band, outline, ctx).1
}

/// The holes `band` cuts into `outline` (centred on (0, 0)).
pub fn holes(band: &Band, outline: &Outline, ctx: &Ctx<'_>) -> Result<BandHoles, FamilyError> {
    holes_read(band, outline, ctx, None)
}

/// [`holes`], and the [`settings`] read on the way (when it can't be drawn,
/// up to the one that's wrong).
pub fn holes_and_settings(
    band: &Band,
    outline: &Outline,
    ctx: &Ctx<'_>,
) -> (Result<BandHoles, FamilyError>, Vec<Setting>) {
    let seen = core::cell::RefCell::new(Vec::new());
    let drawn = holes_read(band, outline, ctx, Some(&seen));
    (drawn, seen.into_inner())
}

/// The families whose hang hole is made here, after they've drawn what's
/// inside their rim. None unless it's asked for, as every other family makes
/// one unless it's told not to: pieces saved before these had one keep their
/// cut.
pub const HUNG_HERE: [&str; 16] = [
    "photo",
    "topo",
    "kolam",
    "regionfill",
    "isohedral",
    "growth",
    "hyperbolic",
    "deco",
    "tracery",
    "knot",
    "lsystem",
    "reaction",
    "multigrid",
    "maze",
    "landscape",
    "flow",
];

fn holes_read(
    band: &Band,
    outline: &Outline,
    ctx: &Ctx<'_>,
    seen: Option<&core::cell::RefCell<Vec<Setting>>>,
) -> Result<BandHoles, FamilyError> {
    let p = Params(&band.params, seen);
    let mut out = drawn(band, outline, ctx, &p)?;
    if HUNG_HERE.contains(&band.family.as_str()) {
        // A landscape fills a rectangle to its top; the rest draw in its
        // pattern circle.
        let d = if band.family == "landscape" {
            outline.size().1
        } else {
            outline.pattern_diameter()
        };
        let rim = p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?;
        let hole = p.len("hang_hole", 0, (0, rim))?;
        out.contours.extend(crate::julia::hang(d, rim, hole));
    }
    Ok(out)
}

/// What `band`'s family draws, reading its settings from `p`.
fn drawn(
    band: &Band,
    outline: &Outline,
    ctx: &Ctx<'_>,
    p: &Params<'_>,
) -> Result<BandHoles, FamilyError> {
    // Families draw in the outline's pattern circle (a rounded rectangle's
    // inscribed circle; its corners stay solid frame).
    let d = outline.pattern_diameter();
    let any = (0, d);
    match band.family.as_str() {
        "lace" => {
            let base = LaceSpec::ornament_70();
            let spec = LaceSpec {
                motif: p.choice("motif", Motif::Lens.name(), "must be lens or drop", |t| {
                    Motif::ALL.into_iter().find(|m| m.name() == t)
                })?,
                diameter: d,
                petals: p.count("petals", base.petals, (3, 72))?,
                petal_len: p.len("petal_len", scaled(base.petal_len, d, 70_000), any)?,
                petal_width: p.len("petal_width", scaled(base.petal_width, d, 70_000), any)?,
                ring_radius: p.len("ring_radius", scaled(base.ring_radius, d, 70_000), any)?,
                centre_hole: p.len("centre_hole", scaled(base.centre_hole, d, 70_000), any)?,
                hang_hole: p.len("hang_hole", base.hang_hole, any)?,
                rim: p.len("rim", base.rim, (1_000, d / 2))?,
            };
            Ok(contours(lace(&spec, 0, 0).1))
        }
        // A whole sheet but for its hang hole: a plain back.
        "solid" => {
            let rim = p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?;
            let hang_hole = p.len("hang_hole", 4_000.min(rim - 5_000).max(0), any)?;
            Ok(contours(crate::julia::hang(d, rim, hang_hole)))
        }
        "frame" => {
            let base = StackSpec::test_120();
            let spec = StackSpec {
                diameter: d,
                band: p.len("band", base.band, (1_000, d / 2 - 1_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole, any)?,
                petals: p.count("petals", base.petals, (3, 72))?,
                ..base
            };
            Ok(contours(front(&spec, 0, 0).1))
        }
        "web" => {
            let base = WebSpec::ornament_70();
            let spec = WebSpec {
                diameter: d,
                rim: p.len("rim", base.rim, (1_000, d / 2))?,
                hub: p.len("hub", scaled(base.hub, d, 70_000), (0, d / 2))?,
                rings: p.count("rings", base.rings, (0, 12))?,
                spokes: p.count("spokes", base.spokes, (3, 96))?,
                twist_mdeg: p.int("twist", i64::from(base.twist_mdeg), (-180_000, 180_000))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                centre_hole: p.len("centre_hole", scaled(base.centre_hole, d, 70_000), any)?,
                hang_hole: p.len("hang_hole", base.hang_hole, any)?,
            };
            let (c, opened) = web(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "dots" => {
            // A ring of round holes on the rim's centre line, the same on
            // every layer, so light passes straight through (the backlit
            // through-hole motif). Angles near the spacers (45°, 135°,
            // 225°, 315°), the pins (0°, 150°), the layer number (90°,
            // bottom) and the hang hole (270°, top) are skipped.
            let inset = p.len("inset", 9_000, (2_000, d / 4))?;
            let dot = p.len("dot", 4_000, (ctx.min_gap.max(1_000), 12_000))?;
            let count = p.count("count", 24, (4, 96))?;
            let r = f64::from(d / 2 - inset);
            let reserved = [0.0, 45.0, 90.0, 135.0, 150.0, 225.0, 270.0, 315.0, 360.0];
            let clear = 14.0;
            let step = 360.0 / f64::from(count);
            let mut out = Vec::new();
            // In each gap between reserved spots, dots spread evenly and
            // centred, about `step` apart, at least `clear` from either end.
            for w in reserved.windows(2) {
                let span = w[1] - w[0] - 2.0 * clear;
                if span < 0.0 {
                    continue;
                }
                let nf = libm::floor(span / step) + 1.0;
                let gap = if nf > 1.0 { span / (nf - 1.0) } else { 0.0 };
                let first = w[0] + clear + if nf > 1.0 { 0.0 } else { span / 2.0 };
                let n = nf;
                let n = u32::try_from(crate::lace::round(n)).unwrap_or(0);
                for k in 0..n {
                    let a = (first + gap * f64::from(k)).to_radians();
                    out.push(crate::lace::circle(
                        crate::lace::round(r * libm::cos(a)),
                        crate::lace::round(r * libm::sin(a)),
                        dot,
                        false,
                    ));
                }
            }
            Ok(contours(out))
        }
        "truchet" => {
            let base = crate::truchet::TruchetSpec::lace_160();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 160_000).max(8_000),
                (1_000, d / 2),
            )?;
            let two_colour = p.choice(
                "fill",
                if base.two_colour { "two-colour" } else { "all" },
                "must be all or two-colour",
                |t| match t {
                    "all" => Some(false),
                    "two-colour" => Some(true),
                    _ => None,
                },
            )?;
            let corner_bridges = p.choice(
                "bridges",
                if base.corner_bridges {
                    "corners"
                } else {
                    "grid"
                },
                "must be grid or corners",
                |t| match t {
                    "grid" => Some(false),
                    "corners" => Some(true),
                    _ => None,
                },
            )?;
            let spec = crate::truchet::TruchetSpec {
                diameter: d,
                rim,
                tile: p.len("tile", base.tile, (8_000, d / 3))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                two_colour,
                corner_bridges,
                centre_hole: p.window(d / 2 - rim, 0)?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
                seed: band.seed,
            };
            let (c, opened) = crate::truchet::truchet(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "penrose" => {
            let base = crate::penrose::PenroseSpec::lace_160();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 160_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::penrose::PenroseSpec {
                diameter: d,
                rim,
                edge: p.len(
                    "edge",
                    scaled(base.edge, d, 160_000).max(10_000),
                    (6_000, d / 3),
                )?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                centre_hole: p.window(d / 2 - rim, 0)?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (c, opened) = crate::penrose::penrose(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "kumiko" => {
            let base = crate::kumiko::KumikoSpec::asanoha_200();
            let pattern = p.choice(
                "pattern",
                base.pattern.name(),
                &one_of(&crate::kumiko::Pattern::NAMES),
                crate::kumiko::Pattern::parse,
            )?;
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 200_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::kumiko::KumikoSpec {
                diameter: d,
                rim,
                pattern,
                edge: p.len("edge", pattern.default_edge(), (10_000, d))?,
                frame_only: p.count("frame", 0, (0, 1))? == 1,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                frame_wall: 0,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                turn_mdeg: p.int("turn", 0, (-360_000, 360_000))?,
                centre_hole: p.window(d / 2 - rim, 0)?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            // The frame lines 1.8 × the infill's wall unless set.
            let spec = crate::kumiko::KumikoSpec {
                frame_wall: p.len("frame_wall", spec.wall * 9 / 5, (spec.wall, 30_000))?,
                ..spec
            };
            let (c, opened) = crate::kumiko::kumiko(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "checker" => {
            let base = crate::opart::CheckerSpec::vega_260();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 260_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::opart::CheckerSpec {
                diameter: d,
                rim,
                pitch: p.len(
                    "pitch",
                    scaled(base.pitch, d, 260_000).max(10_000),
                    (8_000, d / 4),
                )?,
                bulge_milli: p.int("bulge", i64::from(base.bulge_milli), (0, 10_000))?,
                sigma: p.len("sigma", scaled(base.sigma, d, 260_000), (5_000, d))?,
                parity: p.count("parity", 0, (0, 1))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (c, opened) = crate::opart::checker(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "curve" => {
            let base = crate::curve::CurveSpec::hilbert_160();
            let kind = p.choice(
                "kind",
                base.kind.name(),
                "must be hilbert or gosper",
                crate::curve::Kind::parse,
            )?;
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 160_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::curve::CurveSpec {
                diameter: d,
                rim,
                kind,
                order: p.count("order", base.order, (1, 8))?,
                spacing: p.len("spacing", base.spacing, (1_000, 20_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (score, cut) = crate::curve::curve(&spec);
            Ok(BandHoles {
                contours: cut,
                score,
                ..BandHoles::default()
            })
        }
        "fractal" => {
            let base = crate::fractal::FractalSpec::carpet_260();
            let kind = p.choice(
                "kind",
                base.kind.name(),
                "must be carpet or triangle",
                crate::fractal::Kind::parse,
            )?;
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 260_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::fractal::FractalSpec {
                diameter: d,
                rim,
                kind,
                depth: p.count("depth", base.depth, (1, 6))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                min_hole: p.len("min_hole", base.min_hole, (1_000, d / 4))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                inset: p.len("inset", base.inset, (0, 20_000))?,
                turn_mdeg: p.int("turn", 0, (-360_000, 360_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (contours, shapes, _) = crate::fractal::fractal(&spec, ctx.min_gap, ctx.tol);
            Ok(BandHoles {
                contours,
                shapes,
                solid: Vec::new(),
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "moire" => {
            let base = crate::moire::MoireSpec::lines_240();
            let form = p.choice(
                "form",
                base.form.name(),
                "must be lines, rings, spokes or waves",
                crate::moire::Form::parse,
            )?;
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 240_000).max(8_000),
                (1_000, d / 2),
            )?;
            let wall = p.len("wall", base.bar, (500, 20_000))?;
            let shift = p.len("shift", 0, (0, d / 4))?;
            let spec = crate::moire::MoireSpec {
                diameter: d,
                rim,
                form,
                pitch: p.len(
                    "pitch",
                    base.pitch.max(wall + ctx.min_gap),
                    (wall + ctx.min_gap, 40_000),
                )?,
                bar: wall,
                angle_mdeg: p.int("angle", 0, (-360_000, 360_000))?,
                shift: if p.count("shift_left", 0, (0, 1))? == 1 {
                    -shift
                } else {
                    shift
                },
                wave: p.len("wave", base.wave, (0, 40_000))?,
                wavelength: p.len("wavelength", base.wavelength, (10_000, 400_000))?,
                spokes: p.count("spokes", base.spokes, (6, 240))?,
                span: p.len("span", base.span, (20_000, 120_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (c, opened) = crate::moire::moire(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "dotfield" => {
            let base = crate::dotfield::DotSpec::field_200();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 200_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::dotfield::DotSpec {
                diameter: d,
                rim,
                dot: p.len("dot", base.dot, (2_800, 40_000))?,
                small: p.len("small", 0, (0, 40_000))?,
                dot_edge: match p.given("small", 0) {
                    0 => p.len("dot_edge", base.dot_edge, (2_800, 40_000))?,
                    _ => base.dot_edge,
                },
                wall: p.len("wall", base.wall, (500, 20_000))?,
                centre_hole: p.window(d / 2 - rim, p.given("hub", base.hub))?,
                hub: p.hub(d / 2 - rim, base.hub)?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
                seed: band.seed,
            };
            Ok(contours(crate::dotfield::dotfield(&spec, ctx.min_gap)))
        }
        "julia" => {
            let c = p.choice(
                "c",
                "rabbit",
                &format!("{}, or x,y (each within ±2)", one_of(&crate::julia::NAMES)),
                crate::julia::parse_c,
            )?;
            if !crate::julia::connected(c) {
                return Err(bad(
                    "c",
                    "its Julia set is dust (c is outside the Mandelbrot set), so its \
                     windows would fall apart: pick c inside it, or a preset",
                ));
            }
            let form = p.choice("form", "web", "must be web, window or set", |t| {
                ["web", "window", "set"].into_iter().find(|f| *f == t)
            })?;
            let rim = p.len("rim", scaled(12_000, d, 200_000).max(8_000), (1_000, d / 2))?;
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let corner = p.len("corner", 0, (0, 20_000))?;
            let depth = p.len("depth", 4_000, (1_000, 50_000))?;
            let turn = p.int("turn", 0, (-360_000, 360_000))?;
            let scale = p.len("scale", 0, (0, 10_000_000))?;
            let hang_hole = p.len("hang_hole", 4_000.min(rim - 5_000).max(0), any)?;
            let r_win = f64::from(d / 2 - rim);
            let rings = p.count("rings", 4, (1, 12))?;
            let level = p.int("level", 0, (0, 2_000_000_000))?;
            // The scale and a default level, when not given: the plan for
            // a stack (the web's rings are its levels after the front).
            let windows = if form == "web" { rings as usize + 1 } else { 7 };
            /// How far the steps go for an even width: half way.
            const EVEN: f64 = 0.5;
            let planned = if scale == 0 || (form != "set" && level == 0) {
                Some(
                    crate::julia::plan(c, windows, r_win, f64::from(depth), EVEN).ok_or_else(
                        || {
                            FamilyError::Geometry(
                                "the piece is too small to keep that depth clear of the set"
                                    .to_owned(),
                            )
                        },
                    )?,
                )
            } else {
                None
            };
            let unit = if scale > 0 {
                f64::from(scale)
            } else {
                planned.as_ref().map_or(1.0, |p| p.unit)
            };
            let view = crate::julia::View::new(c, unit, turn);
            let geometry = |e: ll_core::ops::OpError| FamilyError::Geometry(e.to_string());
            let mut out = BandHoles {
                contours: crate::julia::hang(d, rim, hang_hole),
                ..BandHoles::default()
            };
            match form {
                "window" => {
                    let t = if level > 0 {
                        f64::from(level) / 1.0e9
                    } else {
                        planned.as_ref().map_or(0.05, |p| p.levels[3])
                    };
                    out.shapes = crate::julia::window(&view, t, r_win, wall, ctx.min_gap, ctx.tol)
                        .map_err(geometry)?;
                }
                "set" => {
                    let opened =
                        crate::julia::set_holes(&view, r_win, wall, corner, ctx.min_gap, ctx.tol)
                            .map_err(geometry)?;
                    out.shapes = opened.holes;
                    out.solid = opened.solid;
                }
                _ => {
                    let levels = match &planned {
                        Some(p) => p.levels[1..].to_vec(),
                        // A given scale: plan the levels for it all the same
                        // (the plan's own scale is set aside).
                        None => crate::julia::plan(c, windows, r_win, f64::from(depth), EVEN)
                            .map(|p| p.levels[1..].to_vec())
                            .unwrap_or_default(),
                    };
                    let spec = crate::julia::Web {
                        levels,
                        spokes: p.count("spokes", 24, (0, 96))?,
                        spoke_turn: f64::from(p.int("spoke_turn", 0, (-360_000, 360_000))?)
                            / 360_000.0,
                        set: p.count("set", 1, (0, 1))? == 1,
                    };
                    let opened =
                        crate::julia::web(&view, &spec, r_win, wall, corner, ctx.min_gap, ctx.tol)
                            .map_err(geometry)?;
                    out.shapes = opened.holes;
                    out.solid = opened.solid;
                }
            }
            Ok(out)
        }
        "flow" => {
            let base = crate::flow::FlowSpec::scales();
            let spec = crate::flow::FlowSpec {
                pitch: p.len("pitch", base.pitch, (4_000, 40_000))?,
                stretch_milli: p.count("stretch", base.stretch_milli, (400, 4_000))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
            };
            // The shape it follows: its region of a silhouette, else what's
            // inside the piece's frame, else the pattern circle inside the
            // rim.
            let ring = |mut r: Vec<Point>| -> ll_core::ops::Shape {
                if ll_core::flatten::area2(&r) < 0 {
                    r.reverse();
                }
                vec![r]
            };
            let of = |pts: &[(i32, i32)]| {
                let r = pts.iter().map(|&(x, y)| Point::new(x, y)).collect();
                ring(r)
            };
            let geometry = |e: ll_core::ops::OpError| FamilyError::Geometry(e.to_string());
            let shape: Vec<ll_core::ops::Shape> = match outline {
                Outline::Silhouette {
                    points,
                    regions,
                    frame,
                    ..
                } => {
                    let wanted = match band.params.get(&ParamKey("region".to_owned())) {
                        Some(ParamValue::Text(t)) => regions.iter().find(|(id, _)| id == t),
                        _ => None,
                    };
                    match wanted {
                        Some((_, pts)) => vec![of(pts)],
                        None => ll_core::ops::offset(&[of(points)], -frame.get(), ctx.tol)
                            .map_err(geometry)?,
                    }
                }
                Outline::RoundedRect {
                    frame: Some(frame), ..
                } => vec![of(&crate::room::corners(outline.size(), frame.get()))],
                _ => {
                    let rim =
                        p.len("rim", scaled(12_000, d, 200_000).max(8_000), (1_000, d / 2))?;
                    vec![ring(ll_core::flatten::flatten(
                        &crate::lace::circle(0, 0, d - 2 * rim, false),
                        ctx.tol,
                    ))]
                }
            };
            let opened =
                crate::flow::flow(&shape, &spec, ctx.min_gap, ctx.tol).map_err(geometry)?;
            Ok(BandHoles {
                shapes: opened.holes,
                solid: opened.solid,
                ..BandHoles::default()
            })
        }
        "shape" => {
            // A shape of your own keeps its mm; the default and a folk
            // preset scale with the piece.
            let set = |key: &str| band.params.contains_key(&ParamKey(key.to_owned()));
            let text = if set("folk") {
                let folk = p.choice("folk", "", &one_of(&crate::folk::NAMES), |f| {
                    crate::folk::expression(f, d)
                })?;
                if set("shape") {
                    return Err(bad(
                        "folk",
                        "takes the place of a shape: give one or the other",
                    ));
                }
                folk
            } else {
                let own = format!(
                    "scale({}, {})",
                    f64::from(d) / 200_000.0,
                    crate::sdf::DEFAULT
                );
                p.choice("shape", &own, "needs an expression, e.g. circle(40)", |t| {
                    Some(t.to_owned())
                })?
            };
            let shape = crate::sdf::parse(&text).map_err(|e| bad("shape", &e.0))?;
            let rim = p.len("rim", scaled(12_000, d, 200_000).max(8_000), (1_000, d / 2))?;
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let level = p.len("level", 0, (-120_000, 120_000))?;
            let hang_hole = p.len("hang_hole", 4_000.min(rim - 5_000).max(0), any)?;
            let holes = crate::sdf::windows(
                &shape,
                f64::from(level),
                &crate::room::Room::of(outline, rim),
                d,
                wall,
                ctx.min_gap,
                ctx.tol,
                ctx.cover,
            )
            .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: crate::julia::hang(d, rim, hang_hole),
                shapes: holes,
                ..BandHoles::default()
            })
        }
        "chladni" => {
            let base = crate::chladni::ChladniSpec::plate_200();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 200_000).max(8_000),
                (1_000, d / 2),
            )?;
            let n = p.count("n", base.n, (1, 16))?;
            let m = p.count("m", base.m, (1, 16))?;
            if n == m {
                return Err(bad(
                    "m",
                    "must differ from n (equal modes cancel or just double)",
                ));
            }
            let spec = crate::chladni::ChladniSpec {
                diameter: d,
                rim,
                n,
                m,
                sign: if p.int("sign", i64::from(base.sign), (-1, 1))? < 0 {
                    -1
                } else {
                    1
                },
                turn_mdeg: p.int("turn", 0, (-360_000, 360_000))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (c, opened) = crate::chladni::chladni(&spec, ctx.min_gap, ctx.tol, ctx.cover)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "interference" => {
            let base = crate::chladni::WaveSpec::ripple_200();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 200_000).max(8_000),
                (1_000, d / 2),
            )?;
            // Cut at a level, or down to a share of the window.
            let open = p.int("open", 0, (0, 900))?;
            let spec = crate::chladni::WaveSpec {
                diameter: d,
                rim,
                sources: p.count("sources", base.sources, (1, 12))?,
                spread: p.len("spread", scaled(base.spread, d, 200_000), (0, d / 2))?,
                wavelength: p.len(
                    "wavelength",
                    scaled(base.wavelength, d, 200_000).max(8_000),
                    (5_000, d),
                )?,
                level_milli: if open > 0 {
                    base.level_milli
                } else {
                    p.int("level", i64::from(base.level_milli), (-900, 900))?
                },
                open_milli: open,
                turn_mdeg: p.int("turn", 0, (-360_000, 360_000))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (c, opened) = crate::chladni::interference(&spec, ctx.min_gap, ctx.tol, ctx.cover)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "doyle" => {
            let base = crate::doyle::DoyleSpec::spiral_200();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 200_000).max(8_000),
                (1_000, d / 2),
            )?;
            // Only whole circles are drawn: where a rectangle's frame cuts
            // them off they go on beyond it, or its corners would be bare.
            let beyond = match outline {
                Outline::RoundedRect { frame: Some(_), .. } => d / 2,
                _ => 0,
            };
            let spec = crate::doyle::DoyleSpec {
                diameter: d + beyond,
                rim,
                p: p.count("p", base.p, (2, 40))?,
                q: p.count("q", base.q, (2, 40))?,
                scale_milli: p.count("scale", base.scale_milli, (200, 5_000))?,
                turn_mdeg: p.int("turn", 0, (-360_000, 360_000))?,
                centre_hole: p.window(d / 2 - rim, p.given("hub", base.hub))?,
                hub: p.hub(d / 2 - rim, base.hub)?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                open_milli: p.count("open", base.open_milli, (100, 1_000))?,
                min_hole: p
                    .len("min_hole", base.min_hole, (1_000, d / 4))?
                    .max(ctx.min_gap)
                    .max(2_800),
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            crate::doyle::doyle(&spec).map(contours).ok_or_else(|| {
                FamilyError::Geometry(format!("no ({}, {}) Doyle spiral", spec.p, spec.q))
            })
        }
        "apollonian" => {
            let base = crate::packing::PackingSpec::gasket_160();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 160_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::packing::PackingSpec {
                diameter: d,
                rim,
                centre_hole: p.window(d / 2 - rim, p.given("hub", base.hub))?,
                hub: p.hub(d / 2 - rim, base.hub)?,
                circles: p.count("circles", base.circles, (3, 12))?,
                depth: p.count("depth", base.depth, (0, 12))?,
                // Never under the minimum gap, nor under 6 mm² (2.8 mm).
                min_hole: p
                    .len("min_hole", base.min_hole, (1_000, d / 4))?
                    .max(ctx.min_gap)
                    .max(2_800),
                wall: p.len("wall", base.wall, (500, 20_000))?,
                turn_mdeg: p.int("turn", 0, (-360_000, 360_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            Ok(contours(crate::packing::packing(&spec)))
        }
        "voronoi" | "sunflower" => {
            let base = crate::voronoi::VoronoiSpec::lace_160();
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 160_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::voronoi::VoronoiSpec {
                diameter: d,
                rim,
                // A sunflower's spirals show best in smaller cells.
                cell: p.len(
                    "cell",
                    if band.family == "sunflower" {
                        base.cell * 3 / 4
                    } else {
                        base.cell
                    },
                    (5_000, d / 4),
                )?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                centre_hole: p.window(d / 2 - rim, 0)?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
                seed: band.seed,
                sunflower: band.family == "sunflower",
                turn: p.int("turn", 0, (-360_000, 360_000))?,
            };
            let (c, opened) = crate::voronoi::voronoi(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "islamic" => {
            let base = crate::islamic::IslamicSpec::star_160();
            let tiling = p.choice(
                "tiling",
                base.tiling.name(),
                &one_of(&crate::islamic::Tiling::NAMES),
                crate::islamic::Tiling::parse,
            )?;
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 160_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::islamic::IslamicSpec {
                diameter: d,
                rim,
                tiling,
                // Each tiling's edge scaled for stars of a similar size
                // (Cairo pentagons half again the octagons' edge, 3⁶
                // triangles twice, dodecagon tilings 0.8).
                edge: p.len(
                    "edge",
                    scaled(base.edge, d, 160_000) * tiling.edge_tenths() / 10,
                    (4_000, d / 2),
                )?,
                angle_mdeg: p.int("angle", i64::from(tiling.classic_mdeg()), (10_000, 85_000))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                centre_hole: p.window(d / 2 - rim, 0)?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            let (c, opened) = crate::islamic::islamic(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "rosette" => {
            let base = crate::rosette::RosetteSpec::rosette_160();
            let own: Vec<&str> = base.motifs.iter().map(|m| m.name()).collect();
            let motifs = p.choice(
                "motifs",
                &own.join(","),
                &format!(
                    "list 1–6 of {}, separated by commas",
                    crate::rosette::Motif::NAMES.join(", ")
                ),
                |t| {
                    let m: Option<Vec<_>> =
                        t.split(',').map(crate::rosette::Motif::parse).collect();
                    m.filter(|m| (1..=6).contains(&m.len()))
                },
            )?;
            // Small rosettes keep an 8 mm rim, and the default hang hole
            // leaves 2.5 mm of wood either side of it.
            let rim = p.len(
                "rim",
                scaled(base.rim, d, 160_000).max(8_000),
                (1_000, d / 2),
            )?;
            let spec = crate::rosette::RosetteSpec {
                diameter: d,
                rim,
                hub: p.len("hub", scaled(base.hub, d, 160_000), (0, d / 2))?,
                motifs,
                ratio_milli: p.count("ratio", base.ratio_milli, (1_000, 2_000))?,
                folds: p.count("folds", base.folds, (3, 96))?,
                phase_mdeg: p.int("phase", 0, (-360_000, 360_000))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                centre_hole: p.len("centre_hole", scaled(base.centre_hole, d, 160_000), any)?,
                hang_hole: p.len("hang_hole", base.hang_hole.min(rim - 5_000).max(0), any)?,
            };
            if spec.hub >= spec.diameter / 2 - spec.rim {
                return Err(bad("hub", "must be inside the rim"));
            }
            let (c, opened) = crate::rosette::rosette(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "flower" => {
            let base = FlowerSpec::flower_120();
            let own = match base.fill {
                Fill::Petals => "petals",
                Fill::All => "all",
            };
            let fill = p.choice("fill", own, "must be petals or all", |t| match t {
                "petals" => Some(Fill::Petals),
                "all" => Some(Fill::All),
                _ => None,
            })?;
            let spec = FlowerSpec {
                fill,
                diameter: d,
                rim: p.len("rim", base.rim, (1_000, d / 2))?,
                generations: p.count("generations", base.generations, (1, 4))?,
                wall: p.len("wall", base.wall, (500, 20_000))?,
                corner: p.len("corner", base.corner, (0, 20_000))?,
                hang_hole: p.len("hang_hole", base.hang_hole, any)?,
            };
            let (r, need) = (spec.radius(), spec.min_radius(ctx.min_gap));
            if r < need {
                return Err(bad(
                    "generations",
                    &format!(
                        "{} rings make circles of {} mm, but petals need ≥ {} mm with these walls; use fewer rings, thinner walls or a bigger piece",
                        spec.generations,
                        f64::from(r) / 1000.0,
                        f64::from(need) / 1000.0
                    ),
                ));
            }
            let (c, opened) = flower(&spec, ctx.min_gap, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                contours: c,
                shapes: opened.holes,
                solid: opened.solid,
                score: Vec::new(),
                engrave: Vec::new(),
            })
        }
        "vortex" => {
            let base = VortexSpec::frame_120();
            let rim = p.len("rim", base.rim, (1_000, d / 2))?;
            let spec = VortexSpec {
                diameter: d,
                sides: p.count("sides", base.sides, (3, 12))?,
                window: p.len(
                    "window",
                    scaled(base.window, d, 120_000),
                    (5_000, d / 2 - rim),
                )?,
                rotation: p.int("rotation", 0, (-360_000, 360_000))?,
                corner: p
                    .len("corner", base.corner, (0, 50_000))?
                    .max(ctx.min_gap / 2),
                hang_hole: p.len("hang_hole", base.hang_hole, any)?,
                rim,
            };
            Ok(contours(vortex_holes(&spec, 0, 0)))
        }
        "photo" => {
            let level = p.int("level", 500, (0, 1_000))?;
            // No level: a plain backer behind the photo's layers.
            if level == 0 {
                return Ok(BandHoles::default());
            }
            let photo = match band.params.get(&ParamKey("photo".to_owned())) {
                Some(ParamValue::Text(t)) => crate::topo::Heights::decode(t)
                    .ok_or_else(|| bad("photo", "isn't a photo's brightness"))?,
                _ => return Err(bad("photo", "needs a photo")),
            };
            let spec = crate::photo::Spec {
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                level_milli: level,
                wall: p.len("wall", 2_500, (500, 20_000))?,
                corner: p.len("corner", 1_500, (0, 20_000))?.max(ctx.min_gap / 2),
            };
            let opened =
                crate::photo::lace(&spec, outline, &photo, ctx.min_gap, ctx.tol, ctx.cover)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                shapes: opened.holes,
                solid: opened.solid,
                ..BandHoles::default()
            })
        }
        "reaction" => {
            let preset = p.choice(
                "preset",
                crate::reaction::Preset::Coral.name(),
                "must be coral, spots or labyrinth",
                crate::reaction::Preset::parse,
            )?;
            let spec = crate::reaction::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                preset,
                level_milli: p.int("level", 200, (50, 450))?,
                wall: p.len("wall", 2_500, (500, 20_000))?,
                corner: p.len("corner", 1_500, (0, 20_000))?.max(ctx.min_gap / 2),
                seed: band.seed,
            };
            let opened = crate::reaction::lace(&spec, ctx.min_gap, ctx.tol, ctx.cover)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                shapes: opened.holes,
                solid: opened.solid,
                ..BandHoles::default()
            })
        }
        "multigrid" => {
            let place = p.place()?;
            let rim = p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?;
            let n = p.count("n", 5, (3, 12))?;
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let corner = p.len("corner", 1_500, (0, 20_000))?.max(ctx.min_gap / 2);
            let opened = if let Some(place) = place {
                let spec = crate::multigrid::Tiles {
                    diameter: d,
                    rim,
                    n,
                    side: p.len("side", scaled(26_000, d, 260_000), (8_000, d / 2))?,
                    wall,
                    corner,
                    place,
                    seed: band.seed,
                };
                crate::multigrid::relief(&spec, ctx.min_gap, ctx.tol)
            } else {
                let spec = crate::multigrid::Spec {
                    diameter: d,
                    rim,
                    n,
                    spacing: p.len("spacing", scaled(22_000, d, 200_000), (6_000, d / 2))?,
                    wall,
                    corner,
                    turn_mdeg: p.int("turn", 0, (-360_000, 360_000))?,
                    seed: band.seed,
                };
                crate::multigrid::lace(&spec, ctx.min_gap, ctx.tol)
            };
            let opened = opened.map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                shapes: opened.holes,
                solid: opened.solid,
                ..BandHoles::default()
            })
        }
        "growth" => {
            let spacing = p.len("spacing", 10_000, (0, 40_000))?;
            // No spacing: a plain backer behind the venations.
            if spacing == 0 {
                return Ok(BandHoles::default());
            }
            let spec = crate::growth::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                roots: p.count("roots", 6, (1, 24))?,
                spacing: spacing.max(5_000),
                turn: p.int("turn", 0, (-360_000, 360_000))?,
                wall: p.len("wall", 2_500, (500, 20_000))?,
                seed: band.seed,
            };
            Ok(BandHoles {
                shapes: crate::growth::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "topo" => {
            let levels = p.count("levels", 6, (1, 12))?;
            let level = p.count("level", 1, (0, 12))?;
            let spec = crate::topo::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                level: level.max(1),
                levels,
                even: p.count("even", 0, (0, 1_000))?,
                seed: band.seed,
                wall: p.len("wall", 2_500, (500, 20_000))?,
            };
            let geometry = |e: OpError| FamilyError::Geometry(e.to_string());
            // Real ground, if the band carries a heightmap.
            let heights = match band.params.get(&ParamKey("heights".to_owned())) {
                None => None,
                Some(ParamValue::Text(t)) => Some(
                    crate::topo::Heights::decode(t)
                        .ok_or_else(|| bad("heights", "isn't a heightmap"))?,
                ),
                Some(_) => return Err(bad("heights", "needs a heightmap's text")),
            };
            // In a frame of the outline's own, it covers what's inside that.
            let heights = match (heights, crate::photo::window(outline)) {
                (Some(h), Some(half)) => Some(h.laid(half, f64::from(d / 2 - spec.rim))),
                (h, _) => h,
            };
            if level == 0 {
                // The backer: whole, scored with the first level's outline.
                return Ok(BandHoles {
                    score: crate::topo::guides(
                        &spec,
                        heights.as_ref(),
                        ctx.min_gap,
                        &ctx.grain,
                        ctx.tol,
                    )
                    .map_err(geometry)?,
                    ..BandHoles::default()
                });
            }
            let (holes, guides) =
                crate::topo::layer(&spec, heights.as_ref(), ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(geometry)?;
            Ok(BandHoles {
                shapes: holes,
                score: guides,
                ..BandHoles::default()
            })
        }
        "kolam" => {
            let dots = p.count("dots", 5, (0, 15))?;
            // No dots: a plain backer behind the kolams.
            if dots == 0 {
                return Ok(BandHoles::default());
            }
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let spec = crate::kolam::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                dots: dots.max(2),
                mirrors: p.int("mirrors", 300, (0, 900))?,
                strand: p.len("strand", wall + wall / 8, (wall, 20_000))?,
                turn: p.int("turn", 0, (-360_000, 360_000))?,
                seed: band.seed,
                wall,
            };
            Ok(BandHoles {
                shapes: crate::kolam::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "texture" => {
            let kind = p.choice(
                "kind",
                crate::texture::Kind::Stipple.name(),
                "must be stipple, halftone or hatch",
                crate::texture::Kind::parse,
            )?;
            let tone = p.choice(
                "tone",
                crate::texture::Tone::Sun.name(),
                "must be sun, rim, rings or flat",
                crate::texture::Tone::parse,
            )?;
            let m = crate::texture::marks(&crate::texture::Spec {
                radius: d / 2,
                kind,
                tone,
                spacing: p.len("spacing", 1_500, (500, 20_000))?,
                dot: p.len("dot", 500, (250, 5_000))?,
                seed: band.seed,
            });
            Ok(BandHoles {
                engrave: m,
                ..BandHoles::default()
            })
        }
        "regionfill" => {
            let strings = p.count("strings", 3, (0, 9))?;
            // No strings: a plain backer behind the region fills.
            if strings == 0 {
                return Ok(BandHoles::default());
            }
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let place = p.place()?;
            let spec = crate::regionfill::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                strings,
                cell: p.len("cell", 9_000, (4_000, 60_000))?,
                seed: band.seed,
                bar: p.len("bar", (wall * 7 / 5).max(3_500), (wall, 30_000))?,
                wall,
                place,
            };
            Ok(BandHoles {
                shapes: crate::regionfill::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "isohedral" => {
            let size = p.len("size", 30_000, (0, 120_000))?;
            // No size: a plain backer behind the tessellations.
            if size == 0 {
                return Ok(BandHoles::default());
            }
            let kind = p.choice(
                "group",
                crate::isohedral::Kind::P4.name(),
                "must be p1, p2, pg, pgg, cm, p3, p31m, p4, p4g or p6",
                crate::isohedral::Kind::parse,
            )?;
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let spec = crate::isohedral::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                kind,
                size: size.max(8_000),
                bend: p.int("bend", 220, (0, 300))?,
                turn: p.int("turn", 0, (-360_000, 360_000))?,
                seed: band.seed,
                bar: p.len("bar", (wall * 7 / 5).max(3_500), (wall, 30_000))?,
                wall,
                place: p.place()?,
            };
            Ok(BandHoles {
                shapes: crate::isohedral::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "hyperbolic" => {
            let p_sides = p.count("p", 5, (0, 12))?;
            // No tiles: a plain backer behind the tilings.
            if p_sides == 0 {
                return Ok(BandHoles::default());
            }
            let q = p.count("q", 4, (3, 12))?;
            if !crate::hyperbolic::Spec::hyperbolic(p_sides, q) {
                return Err(bad(
                    "q",
                    "{p, q} must have (p − 2)(q − 2) > 4 to tile the disc",
                ));
            }
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let spec = crate::hyperbolic::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                p: p_sides,
                q,
                bar: p.len("bar", (wall * 7 / 5).max(3_500), (wall, 30_000))?,
                corner: p.count("middle", 0, (0, 1))? > 0,
                turn: p.int("turn", 0, (-360_000, 360_000))?,
                wall,
                place: p.place()?,
            };
            Ok(BandHoles {
                shapes: crate::hyperbolic::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "deco" => {
            let rays = p.count("rays", 12, (0, 48))?;
            // No rays: a plain backer behind the sunbursts.
            if rays == 0 {
                return Ok(BandHoles::default());
            }
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let spec = crate::deco::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                rays: rays.max(4),
                sun: p.int("sun", 220, (50, 600))?,
                tier: p.int("tier", 600, (200, 900))?,
                bar: p.len("bar", (wall * 7 / 5).max(3_500), (wall, 30_000))?,
                turn: p.int("turn", 0, (-360_000, 360_000))?,
                wall,
                place: p.place()?,
            };
            Ok(BandHoles {
                shapes: crate::deco::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "tracery" => {
            let lancets = p.count("lancets", 8, (0, 32))?;
            // No lancets: a plain backer behind the roses.
            if lancets == 0 {
                return Ok(BandHoles::default());
            }
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let spec = crate::tracery::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                lancets: lancets.max(3),
                foils: p.count("foils", 0, (0, 12))?,
                centre: p.int("centre", 280, (50, 700))?,
                bar: p.len("bar", (wall * 8 / 5).max(4_000), (wall, 30_000))?,
                turn: p.int("turn", 0, (-360_000, 360_000))?,
                wall,
                place: p.place()?,
            };
            Ok(BandHoles {
                shapes: crate::tracery::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "knot" => {
            let lobes = p.count("lobes", 12, (0, 40))?;
            // No lobes: a plain backer behind the knots.
            if lobes == 0 {
                return Ok(BandHoles::default());
            }
            let wall = p.len("wall", 2_500, (500, 20_000))?;
            let spec = crate::knot::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                lobes: lobes.max(3),
                turns: p.count("turns", 0, (0, 40))?,
                inner: p.int("inner", 400, (100, 900))?,
                strand: p.len("strand", (wall * 12 / 5).max(5_000), (wall, 30_000))?,
                turn: p.int("turn", 0, (-360_000, 360_000))?,
                wall,
            };
            let k = crate::knot::knot(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                .map_err(|e| FamilyError::Geometry(e.to_string()))?;
            Ok(BandHoles {
                shapes: k.holes,
                score: k.score,
                ..BandHoles::default()
            })
        }
        "lsystem" => {
            let copies = p.count("copies", 6, (0, 16))?;
            // No plants: a plain backer behind the wreaths.
            if copies == 0 {
                return Ok(BandHoles::default());
            }
            let preset = p.choice(
                "preset",
                crate::lsystem::Preset::Tree.name(),
                "must be tree, fern or bush",
                crate::lsystem::Preset::parse,
            )?;
            let spec = crate::lsystem::Spec {
                diameter: d,
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?,
                preset,
                copies: copies.max(3),
                turn: f64::from(p.int("turn", 0, (-360_000, 360_000))?) / 1_000.0,
                reach: p.int("reach", 550, (100, 950))?,
                wall: p.len("wall", 2_500, (500, 20_000))?,
            };
            Ok(BandHoles {
                shapes: crate::lsystem::holes(&spec, ctx.min_gap, &ctx.grain, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?,
                ..BandHoles::default()
            })
        }
        "maze" => {
            let rim = p.len("rim", crate::recipe::MANDALA_RIM, (1_000, d / 2))?;
            let rings = p.count("rings", 6, (0, 40))?;
            // No rings: a plain backer behind the mazes.
            if rings == 0 {
                return Ok(BandHoles::default());
            }
            let spec = crate::maze::Spec {
                radius: d / 2 - rim,
                centre: p.len("centre", (d * 6 / 100).max(6_000), (2_000, d / 4))?,
                rings,
                wall: p.len("wall", 2_500, (500, 20_000))?,
                least: Wood::of(ctx.grain.min_width, ctx.min_gap, ctx.grain.milli).wall,
                seed: band.seed,
            };
            Ok(BandHoles {
                shapes: crate::maze::holes(&spec, ctx.min_gap).map_err(FamilyError::Geometry)?,
                ..BandHoles::default()
            })
        }
        "landscape" => {
            use crate::landscape::Trees;
            let (_, h) = outline.size();
            // The back of a scene is its sky: a backdrop, with a sun or a
            // moon, stars and birds cut through it if asked. It can be a few
            // layers deep, for rings round the sun.
            if p.count("backdrop", 0, (0, 1))? == 1 {
                let cut = heavens(p, h, band.seed)?
                    .cut(outline, ctx.min_gap, ctx.tol)
                    .map_err(|e| FamilyError::Geometry(e.to_string()))?
                    .ok_or_else(|| bad("sun", "is too big for the window"))?;
                return Ok(BandHoles {
                    contours: cut.round,
                    shapes: cut.shapes,
                    ..BandHoles::default()
                });
            }
            // What stands on it first, then the ridge itself. What there's
            // none of has no more to set.
            let trees = p.count("trees", 0, (0, 12))?;
            let tall = h / 6;
            let (kind, tree) = if trees > 0 {
                let about = "must be firs, broadleaf, cypresses, mixed or plain";
                // Plain for a project saved before there were any others.
                (
                    p.choice("kind", "plain", about, Trees::named)?,
                    p.len("tree", tall, (0, h))?,
                )
            } else {
                // (A cabin keeps clear of them even so.)
                (Trees::Plain, p.given("tree", tall))
            };
            let rocks = p.count("rocks", 0, (0, 8))?;
            let rock = if rocks > 0 {
                p.len("rock", h / 14, (2_000, h / 4))?
            } else {
                0
            };
            let cabin = p.len("cabin", 0, (0, h / 3))?;
            let chimney = cabin > 0 && p.count("chimney", 0, (0, 1))? == 1;
            let spec = crate::landscape::Spec {
                rim: p.len("rim", crate::recipe::MANDALA_RIM, (1_000, h / 3))?,
                horizon: p.int("horizon", 500, (0, 1_000))?,
                amp: p.len("amp", h / 10, (0, h))?,
                hills: p.int("hills", 2_000, (100, 40_000))?,
                octaves: p.count("octaves", 3, (1, 6))?,
                lean: p.int("lean", 0, (-1_000, 1_000))?,
                focal: p.int("focal", 500, (0, 1_000))?,
                dip: p.len("dip", 0, (0, h))?,
                faceted: p.count("faceted", 0, (0, 1))? == 1,
                ridged: p.count("ridged", 0, (0, 1))? == 1,
                wall: p.len("wall", 2_500, (500, 20_000))?,
                seed: band.seed,
                trees,
                kind,
                tree,
                rocks,
                rock,
                cabin,
                chimney,
                whole: p.count("whole", 0, (0, 1))? == 1,
            };
            let sky = crate::landscape::sky(outline, &spec, ctx.min_gap, &ctx.grain, ctx.tol)
                .map_err(FamilyError::Geometry)?;
            Ok(BandHoles {
                shapes: sky,
                ..BandHoles::default()
            })
        }
        other => Err(FamilyError::Unknown(other.to_owned())),
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn dots_ring_the_rim_clear_of_spacers_pins_label_and_hang_hole() {
        let h = holes(&band("dots", &[]), &circle(260), &CTX).unwrap();
        let n = h.contours.len();
        assert!((14..=24).contains(&n), "{n}");
        for c in &h.contours {
            // A dot's centre: its start point less the radius along x.
            let (x, y) = (f64::from(c.start.x - 2_000), f64::from(c.start.y));
            let r = libm::hypot(x, y);
            assert!((r - 121_000.0).abs() < 50.0, "{r}");
            let deg = libm::atan2(y, x).to_degrees().rem_euclid(360.0);
            for a in [0.0, 45.0, 90.0, 135.0, 150.0, 225.0, 270.0, 315.0, 360.0] {
                assert!((deg - a).abs() >= 13.9, "a dot at {deg}° is near {a}°");
            }
        }
        // Mirror pairs about the vertical axis, except around the pins.
        assert!(
            holes(
                &band("dots", &[("count", ParamValue::Int(200))]),
                &circle(260),
                &CTX
            )
            .is_err()
        );
    }
    use super::*;
    use ll_model::ids::BandId;
    use ll_model::units::Um;

    fn band(family: &str, params: &[(&str, ParamValue)]) -> Band {
        Band {
            id: BandId::new(1),
            family: family.to_owned(),
            params: params
                .iter()
                .map(|(k, v)| (ParamKey((*k).to_owned()), v.clone()))
                .collect(),
            seed: 0,
        }
    }

    const CTX: Ctx<'static> = Ctx {
        min_gap: 2_500,
        tol: 10,
        cover: None,
        grain: crate::family::Grain::PLY,
    };

    /// What's shown for a layer of a sky is what counts there.
    #[test]
    fn a_skys_settings_are_those_of_whats_in_it() {
        let read = |params: &[(&str, ParamValue)]| -> Vec<String> {
            let mut params = params.to_vec();
            params.push(("backdrop", ParamValue::Int(1)));
            let band = band("landscape", &params);
            let settings = settings(&band, &circle(260), &CTX);
            settings.into_iter().map(|s| s.key.0).collect()
        };
        let plain = [
            "backdrop",
            "rim",
            "wall",
            "sun",
            "stars",
            "birds",
            "hang_hole",
        ];
        assert_eq!(read(&[]), plain);
        let sun = ("sun", ParamValue::Len(Um::new_checked(12_000).unwrap()));
        let with = |after: &str, more: &[&str], of: &[&str]| -> Vec<String> {
            let at = of.iter().position(|k| *k == after).unwrap() + 1;
            let all = of[..at].iter().chain(more).chain(&of[at..]);
            all.map(|k| (*k).to_owned()).collect()
        };
        let place = ["sun_x", "sun_y", "whole", "moon", "levels"];
        let sunny = with("sun", &place, &plain);
        assert_eq!(read(std::slice::from_ref(&sun)), sunny);
        let sunny: Vec<&str> = sunny.iter().map(String::as_str).collect();
        // Rings round it, and which of them this is.
        assert_eq!(
            read(&[sun.clone(), ("levels", ParamValue::Int(3))]),
            with("levels", &["level", "ring"], &sunny)
        );
        // Birds with straight wings, as they were, go by the sun.
        let bird = ["bird", "bird_y", "curved"];
        assert_eq!(
            read(&[sun, ("birds", ParamValue::Int(3))]),
            with("birds", &bird, &sunny)
        );
        let curved = ("curved", ParamValue::Int(1));
        assert_eq!(
            read(&[("birds", ParamValue::Int(3)), curved]),
            with("birds", &[&bird[..], &["bird_x"]].concat(), &plain)
        );
        assert_eq!(
            read(&[("stars", ParamValue::Int(9))]),
            with("stars", &["star", "star_y"], &plain)
        );
    }

    /// Once blank on every round piece: the ring it fills ran backwards.
    #[test]
    fn scales_fill_a_round_piece() {
        for d in [70, 120, 260] {
            let h = holes(&band("flow", &[]), &circle(d), &CTX).unwrap();
            let cut: i64 = h
                .shapes
                .iter()
                .flatten()
                .map(|r| ll_core::flatten::area2(r) / 2_000_000)
                .sum();
            // About half of the pattern's circle.
            let r = d / 2 - 12;
            assert!(cut > r * r, "{d} mm: {cut} mm² cut");
        }
    }

    /// The dice beside a pattern is only there where it does something.
    #[test]
    fn another_seed_is_another_drawing_where_chance_draws_it() {
        for family in FAMILIES {
            // The one at the back: the front has every tile open.
            let levels = [
                ("levels", ParamValue::Int(4)),
                ("level", ParamValue::Int(1)),
            ];
            let shares = crate::words::setting(family, "levels").is_some() && family != "topo";
            for of in [&[][..], &levels].iter().take(1 + usize::from(shares)) {
                let with = |seed: u64| Band {
                    seed,
                    ..band(family, of)
                };
                let draw = |seed: u64| holes(&with(seed), &circle(200), &CTX).ok();
                let one = draw(3);
                assert_eq!(one.is_some(), family != "photo", "{family}");
                // Two rolls may deal the same tiles alike: one of a few won't.
                let differs = (4..8).any(|seed| draw(seed) != one);
                assert_eq!(differs, by_chance(family), "{family} {of:?}");
            }
        }
    }

    #[test]
    fn settings_lists_what_a_family_reads_with_its_defaults() {
        let set = |b: &Band| {
            settings(b, &circle(260), &CTX)
                .into_iter()
                .map(|s| (s.key.0, s.value))
                .collect::<BTreeMap<_, _>>()
        };
        let web = set(&band("web", &[("spokes", ParamValue::Int(24))]));
        for k in ["rim", "hub", "rings", "spokes", "twist", "wall", "corner"] {
            assert!(web.contains_key(k), "web reads {k}: {web:?}");
        }
        assert_eq!(web["spokes"], ParamValue::Int(24), "a value set is kept");
        let base = WebSpec::ornament_70();
        assert_eq!(
            web["rings"],
            ParamValue::Int(i64::from(base.rings)),
            "an unset one at its default"
        );
        // Settings the band sets but the family never reads aren't offered.
        let lace = set(&band("lace", &[("spokes", ParamValue::Int(24))]));
        assert!(lace.contains_key("petals") && !lace.contains_key("spokes"));
        // A named choice read straight from the band is offered too.
        let k = set(&band(
            "kumiko",
            &[("pattern", ParamValue::Text("asanoha".into()))],
        ));
        assert!(k.contains_key("pattern"));
    }

    #[test]
    fn a_shapes_bars_hide_behind_the_wood_in_front() {
        // A ring of windows leaves its middle loose: tied back by bars, one
        // to hold it and another so it doesn't hang by that alone. With the
        // layer in front's wood a strip across the piece, they go behind it.
        use ll_core::ops::{Bool, boolean, total_area2};
        let b = band(
            "shape",
            &[("shape", ParamValue::Text("ring(8, circle(30))".to_owned()))],
        );
        let outline = circle(200);
        let disc = vec![vec![ll_core::flatten::flatten(
            &crate::lace::circle(0, 0, 200_000, false),
            10,
        )]];
        let wood = |cover: Option<&[Shape]>| {
            let h = holes(&b, &outline, &Ctx { cover, ..CTX }).unwrap();
            boolean(&disc, &h.shapes, Bool::Difference).unwrap()
        };
        let strip = vec![vec![vec![
            Point::new(-100_000, -8_000),
            Point::new(100_000, -8_000),
            Point::new(100_000, 8_000),
            Point::new(-100_000, 8_000),
        ]]];
        let (plain, hiding) = (wood(None), wood(Some(&strip)));
        assert_eq!(hiding.len(), 1, "the middle came loose");
        let area = |s: &[Shape]| total_area2(s) / 2;
        // Bars moved: wood the hiding cut has that the plain one hasn't,
        // all of it behind the strip.
        let added = boolean(&hiding, &plain, Bool::Difference).unwrap();
        assert!(area(&added) > 30_000_000, "{} µm² moved", area(&added));
        let shows = boolean(&added, &strip, Bool::Difference).unwrap();
        assert!(
            area(&shows) < 1_000_000,
            "{} µm² of bar shows",
            area(&shows)
        );
    }

    #[test]
    fn web_defaults_open_every_cell() {
        let h = holes(&band("web", &[]), &circle(70), &CTX).unwrap();
        assert_eq!(h.shapes.len(), 32);
        assert!(h.solid.is_empty());
        assert_eq!(h.contours.len(), 2, "centre and hang hole");
        let crowded = holes(
            &band("web", &[("spokes", ParamValue::Int(80))]),
            &circle(70),
            &CTX,
        )
        .unwrap();
        assert!(!crowded.solid.is_empty());
    }

    #[test]
    fn flower_checks_the_circle_size() {
        let ok = holes(&band("flower", &[]), &circle(120), &CTX).unwrap();
        assert!(ok.shapes.len() >= 12);
        let e = holes(
            &band("flower", &[("generations", ParamValue::Int(3))]),
            &circle(120),
            &CTX,
        );
        assert!(
            matches!(&e, Err(FamilyError::BadParam { key, .. }) if key == "generations"),
            "{e:?}"
        );
    }

    fn circle(mm: i64) -> Outline {
        Outline::Circle {
            diameter: Um::new_checked(mm * 1000).unwrap(),
        }
    }

    #[test]
    fn lace_defaults_match_the_ornament() {
        let h = holes(&band("lace", &[]), &circle(70), &CTX)
            .unwrap()
            .contours;
        assert_eq!(h, lace(&LaceSpec::ornament_70(), 0, 0).1);
    }

    #[test]
    fn frame_defaults_match_the_stack_front() {
        let h = holes(&band("frame", &[]), &circle(120), &CTX)
            .unwrap()
            .contours;
        assert_eq!(h, front(&StackSpec::test_120(), 0, 0).1);
    }

    #[test]
    fn parameters_are_checked() {
        let e = holes(
            &band("lace", &[("petals", ParamValue::Int(2))]),
            &circle(70),
            &CTX,
        );
        assert!(matches!(e, Err(FamilyError::BadParam { .. })), "{e:?}");
        let e = holes(
            &band("lace", &[("rim", ParamValue::Int(8))]),
            &circle(70),
            &CTX,
        );
        assert!(matches!(e, Err(FamilyError::BadParam { .. })), "{e:?}");
        let e = holes(
            &band("lace", &[("motif", ParamValue::Text("star".into()))]),
            &circle(70),
            &CTX,
        );
        assert!(matches!(e, Err(FamilyError::BadParam { .. })), "{e:?}");
        let drop = holes(
            &band("lace", &[("motif", ParamValue::Text("drop".into()))]),
            &circle(70),
            &CTX,
        )
        .unwrap();
        assert_ne!(drop, holes(&band("lace", &[]), &circle(70), &CTX).unwrap());
        assert!(matches!(
            holes(&band("spectre", &[]), &circle(70), &CTX),
            Err(FamilyError::Unknown(_))
        ));
        // A rectangle draws in its inscribed circle: a 70 × 90 rect makes
        // the 70 mm circle's pattern (its corners stay solid frame).
        let rect = Outline::RoundedRect {
            w: Um::new_checked(70_000).unwrap(),
            h: Um::new_checked(90_000).unwrap(),
            r: Um::new_checked(5_000).unwrap(),
            frame: None,
        };
        assert_eq!(
            holes(&band("lace", &[]), &rect, &CTX).unwrap(),
            holes(&band("lace", &[]), &circle(70), &CTX).unwrap()
        );
    }
}
