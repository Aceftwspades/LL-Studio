//! `ll-cli lamp` (PLAN §5.0, M2f): a cylinder lamp shade from flat
//! flexure panels.
//!
//! - **Panels:** the shade's circumference (at the ply's mid-plane, where
//!   it neither stretches nor squeezes) split into the fewest panels that
//!   fit the sheet's width. Each panel's middle is a living hinge: columns
//!   of staggered vertical slots (the T8b bend test's pattern and link
//!   width), so it bends round the shade; solid bands top and bottom glue
//!   to the rings, and solid ends glue to the seam strips.
//! - **Rings:** a top ring and a bottom ring, their outer edge the shade's
//!   inside, hold it round. The bottom ring has a 3-spoke spider round the
//!   socket hole for an E26 lamp holder.
//! - **Seam strips:** one behind each joint between panels.
//! - **Bulb clearance (HARD):** at least 40 mm from the bulb to the wood,
//!   all round (PLAN §5.0); a shade too narrow for its bulb is refused.

use ll_core::compose::cut_holes;
use ll_core::geom::{Contour, Point, Seg};
use ll_core::ops::Shape;
use ll_export::shapes::{circle, rect};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem, mm};
use ll_model::words::{count, tenths};

/// Solid band at the top and bottom of a panel (glued to the rings), µm.
const BAND: i32 = 14_000;
/// Solid strip at each end of a panel (glued to a seam strip), µm.
const END: i32 = 7_000;
/// Slot width, length and the bridge between slots, µm (the bend test's).
const SLOT_W: i32 = 400;
const SLOT_LEN: i32 = 12_000;
const BRIDGE: i32 = 3_000;
/// Ring width, µm.
const RING: i32 = 10_000;
/// The shadow preview's wall distance, µm.
const SHADOW_WALL: i32 = 500_000;
/// A window's clearance to a flat's folds and bands.
const WIN_MARGIN: i32 = 6_000;
/// Sheet margin and part spacing, µm.
const MARGIN: i32 = 5_000;
const SPACING: i32 = 4_000;
/// Wood-to-bulb clearance, µm (PLAN §5.0 HARD check).
pub const CLEARANCE: i32 = 40_000;
/// A low-voltage LED puck's clearance to the shade's wall.
const PUCK_CLEARANCE: i32 = 10_000;

/// A bulb's diameter, µm, by its code (A19, A21, G25, G40) or in mm.
pub fn bulb(v: &str) -> Option<i32> {
    Some(match v.to_ascii_uppercase().as_str() {
        "A19" => 60_000,
        "A21" => 67_000,
        "G25" => 80_000,
        "G30" => 95_000,
        "G40" => 125_000,
        other => {
            let mm: f64 = other.parse().ok()?;
            #[expect(clippy::cast_possible_truncation, reason = "a bulb, under 300 mm")]
            let d = (mm * 1_000.0).round() as i32;
            return (20_000..=300_000).contains(&d).then_some(d);
        }
    })
}

/// How a shade is held (PLAN §5.0's mounts).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mount {
    /// A table lamp: an E26 socket's shade ring (UNO fitter) through the
    /// bottom ring's spider.
    Uno,
    /// A table lamp on a harp: the spider at the top, on the harp's finial
    /// stud (1/4-27).
    Harp,
    /// Hung from a pendant cord set's socket ring: the spider at the top.
    Pendant,
    /// A low-voltage LED puck of this diameter, µm, seated on the bottom
    /// ring's hub.
    Puck(i32),
}

impl Mount {
    /// Parses `uno`, `harp`, `pendant` or `puck[:MM]` (default 70 mm).
    pub fn parse(v: &str) -> Option<Self> {
        match v {
            "uno" => Some(Self::Uno),
            "harp" => Some(Self::Harp),
            "pendant" => Some(Self::Pendant),
            "puck" => Some(Self::Puck(70_000)),
            _ => {
                let mm: f64 = v.strip_prefix("puck:")?.parse().ok()?;
                #[expect(clippy::cast_possible_truncation, reason = "a puck's size")]
                let d = (mm * 1_000.0).round() as i32;
                (20_000..=200_000).contains(&d).then_some(Self::Puck(d))
            }
        }
    }

    /// The spider goes on the top ring.
    const fn spider_on_top(self) -> bool {
        matches!(self, Self::Harp | Self::Pendant)
    }

    /// The spider's centre hole by default, µm: a socket's shade ring,
    /// the harp's 1/4" stud with clearance, or a puck's cable.
    const fn hole(self) -> i32 {
        match self {
            Self::Uno | Self::Pendant => 30_000,
            Self::Harp => 7_000,
            Self::Puck(_) => 8_000,
        }
    }
}

/// A motif's closed shapes, µm, centred.
pub type Motif = Vec<Vec<(i32, i32)>>;

/// What to make, µm.
pub struct Lamp {
    /// The bottom diameter (the whole shade's, for a cylinder).
    pub diameter: i32,
    /// A different top diameter: a frustum (cone cut flat).
    pub top: Option<i32>,
    /// A prism of this many flat sides (`diameter` across its corners),
    /// folding on hinge zones at the corners.
    pub sides: Option<u32>,
    /// The corners' fold radius at the ply's middle (prisms).
    pub fold: i32,
    /// A motif cut through each whole flat (prisms), and its longer side
    /// (0: as large as fits).
    pub window: Option<(Motif, i32)>,
    /// How it's held, and so which ring carries the spider.
    pub mount: Mount,
    /// The shade's height (slant height for a frustum's panels: its
    /// vertical height).
    pub height: i32,
    /// The ply's measured thickness.
    pub thickness: i32,
    /// Hinge link width (from the T8b bend test).
    pub link: i32,
    /// The bulb's diameter (its glass or diffuser envelope).
    pub bulb: i32,
    /// The spider's centre hole; `None` for the mount's default.
    pub socket_hole: Option<i32>,
    /// The sheet the panels and rings are cut from.
    pub sheet: (i32, i32),
    /// Kerf (release, inner), µm.
    pub kerf: (i32, i32),
    /// The wood the panels are cut from (PLAN §5.0's flexure stock rules).
    pub stock: Stock,
    /// The panels' ends interlock in a finger joint instead of meeting
    /// over seam strips (cylinders and prisms).
    pub fingers: bool,
}

/// The panels' wood, for the flexure stock rules.
#[derive(Clone, Debug, Default)]
pub struct Stock {
    /// Its display name.
    pub name: String,
    /// Solid wood (a board), not ply.
    pub solid: bool,
    /// Oak, padauk or purpleheart: brittle in a flexure.
    pub brittle: bool,
    /// Cut on a diode laser (its char takes more of a link).
    pub diode: bool,
    /// The brittle wood's hard warning acknowledged, after its bend test
    /// passed.
    pub accepted: bool,
}

impl Stock {
    /// From a material profile on its machine.
    #[must_use]
    pub fn of(m: &ll_model::profiles::MaterialProfile, diode: bool) -> Self {
        let id = m.id.to_ascii_lowercase();
        Self {
            name: m.name.clone(),
            solid: m.grain_factor_milli > 1_000,
            brittle: ["oak", "padauk", "purpleheart"]
                .iter()
                .any(|w| id.contains(w)),
            diode,
            accepted: false,
        }
    }
}

/// The files, the panel count and the lines to print; `Err` for a shade
/// that can't be made.
pub struct Made {
    /// The cut files: (name, document).
    pub sheets: Vec<(String, Document)>,
    /// The wrap preview (an SVG to look at, not to cut).
    pub preview: String,
    /// The shadow-lantern preview: the light the openings throw on a wall
    /// (an SVG to look at, not to cut).
    pub shadow: String,
    /// The same preview as styled polylines, mm, y down.
    pub drawn: Vec<Stroke>,
    /// The assembled shade, for the 3D view.
    pub shade: Shade,
    /// The summary, steps and notes.
    pub lines: Vec<String>,
}

/// The assembled shade, for the 3D view (PLAN §9.1: the wrapped lamp-shade
/// view and its shadow): each panel's material flat in its development
/// and how it bends round the shade, the rings flat at their ends, and the
/// light. Lengths are µm; the shade's frame is the wrap preview's: x
/// across, z toward the viewer, v down from the top edge.
#[derive(Clone, Debug, Default)]
pub struct Shade {
    /// Each panel's material (its outline less its slots and windows) in
    /// the development, and its turn about the cone's apex (frustums; 0
    /// otherwise).
    pub panels: Vec<(Vec<Shape>, f64)>,
    /// How the panels bend.
    pub bend: Bend,
    /// Each ring's material, centred and flat as cut (x across, y away
    /// from the viewer), the v of its top face, and its turn about the
    /// shade's axis (radians from +z toward +x).
    pub rings: Vec<(Vec<Shape>, f64, f64)>,
    /// The shade's height.
    pub height: f64,
    /// The ply's thickness.
    pub thickness: f64,
    /// The light: its diameter (the bulb's glass envelope, or the puck)
    /// and the v of its centre.
    pub light: (f64, f64),
}

/// How a flat panel bends into the shade (the wrap preview's mappings).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bend {
    /// Round a cylinder of mid-surface radius `r`; u runs along the strip
    /// of panels.
    Cylinder {
        /// The mid-surface radius.
        r: f64,
    },
    /// Round a cone: a panel's development has the apex at the origin and
    /// its axis down +y, between radii `r_small` and `r_big`; `rb` is the
    /// shade's mid-surface radius at its big end.
    Frustum {
        /// The development's outer radius.
        r_big: f64,
        /// Its inner radius.
        r_small: f64,
        /// The big end's mid-surface radius in the shade.
        rb: f64,
        /// The slant height.
        slant: f64,
        /// The height.
        h: f64,
        /// The narrow end is the top.
        narrow_top: bool,
    },
    /// Folded into a prism of `n` sides; u runs along the unrolled
    /// mid-surface from the middle of the flat facing the viewer.
    Prism {
        /// Sides.
        n: u32,
        /// The mid-surface's apothem.
        a_mid: f64,
        /// One flat between folds, and one fold, unrolled.
        flat: f64,
        /// One fold, unrolled.
        arc: f64,
    },
}

impl Default for Bend {
    fn default() -> Self {
        Self::Cylinder { r: 1.0 }
    }
}

impl Bend {
    /// Development point (u, v) of a panel turned by `turn` on the shade's
    /// mid-surface: (x, z, v).
    #[must_use]
    pub fn at(&self, u: f64, v: f64, turn: f64) -> [f64; 3] {
        match *self {
            Self::Cylinder { r } => {
                let t = u / r;
                [r * libm::sin(t), r * libm::cos(t), v]
            }
            Self::Frustum {
                r_big,
                r_small,
                rb,
                slant,
                h,
                narrow_top,
            } => {
                let rho = libm::hypot(u, v);
                let t = (libm::atan2(u, v) + turn) * r_big / rb;
                let r = rho * rb / r_big;
                let down = (rho - r_small) / slant * h;
                [
                    r * libm::sin(t),
                    r * libm::cos(t),
                    if narrow_top { down } else { h - down },
                ]
            }
            Self::Prism {
                n,
                a_mid,
                flat,
                arc,
            } => prism_at(n, a_mid, flat, arc, u, v),
        }
    }

    /// A frustum's panels are split along rays from the apex for meshing,
    /// the rest along u.
    #[must_use]
    pub const fn radial(&self) -> bool {
        matches!(self, Self::Frustum { .. })
    }

    /// The development's largest radius of curvature in the bend's
    /// direction across (for how finely to split it): a cone's big end.
    #[must_use]
    pub const fn reach(&self) -> f64 {
        match *self {
            Self::Cylinder { r } => r,
            Self::Frustum { r_big, .. } => r_big,
            Self::Prism { a_mid, .. } => a_mid,
        }
    }
}

/// How far a strip's chord may stray from the true curve, µm.
const SAG: f64 = 5.0;

/// The assembled shade as slabs for the 3D view, in the renderer's frame
/// (mm; y up, the shade's bottom edge at y = 0 and its axis on y).
#[derive(Clone, Debug, Default)]
pub struct Shade3d {
    /// The slabs: the panels bent, the rings flat, the bulb's glass.
    pub slabs: Vec<ll_mesh::Slab>,
    /// Each slab's part.
    pub parts: Vec<ShadePart>,
    /// The light's centre and its glowing radius, mm.
    pub light: ([f32; 3], f32),
    /// The panels' nearest distance from the light's centre, mm (they
    /// shape the light on the room; the shadows blur with the light's size
    /// seen from there).
    pub near: f32,
    /// The shade's height and its widest radius, mm.
    pub size: (f32, f32),
}

/// One part of [`Shade3d`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadePart {
    /// Index into [`Shade3d::slabs`].
    pub slab: usize,
    /// What it is.
    pub kind: ShadeKind,
    /// Where it sits (the bulb's centre; 0 for the rest), mm.
    pub at: [f32; 3],
    /// Where its flat lies in the wood's grain, mm: each panel and ring
    /// its own piece of board.
    pub grain: [f32; 2],
}

/// What a [`ShadePart`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadeKind {
    /// A panel, bent round.
    Panel,
    /// A ring (the open end's, or the spider's).
    Ring,
    /// The bulb's (or puck's) glass.
    Bulb,
}

impl Shade {
    /// The shade's slabs (PLAN §9.1's wrapped lamp-shade view): each panel
    /// bent along its development, split so no strip's chord strays more
    /// than 5 µm from the curve; the rings flat at their ends; the glass.
    #[must_use]
    pub fn to_3d(&self) -> Shade3d {
        let h = self.height;
        let t = self.thickness;
        #[expect(clippy::cast_possible_truncation, reason = "mm, well within f32")]
        let mm = |v: f64| (v / 1_000.0) as f32;
        let strips = match self.bend {
            Bend::Cylinder { r } => ll_mesh::Strips::Across(libm::sqrt(8.0 * r * SAG)),
            Bend::Prism { n, arc, .. } => {
                let rc = arc / (2.0 * core::f64::consts::PI / f64::from(n));
                ll_mesh::Strips::Across(libm::sqrt(8.0 * rc.max(1_000.0) * SAG))
            }
            Bend::Frustum { r_big, rb, .. } => {
                ll_mesh::Strips::Rays(libm::sqrt(8.0 * rb * SAG) / r_big)
            }
        };
        let out = |p: [f64; 3]| [p[0], 0.0, p[2]];
        let mut d = Shade3d {
            size: (mm(h), 0.0),
            ..Shade3d::default()
        };
        let bend = self.bend;
        for (k, (material, turn)) in self.panels.iter().enumerate() {
            let turn = *turn;
            let map = move |u: f64, v: f64| {
                let q = bend.at(u, v, turn);
                [q[0] / 1_000.0, (h - q[2]) / 1_000.0, q[1] / 1_000.0]
            };
            d.slabs
                .push(ll_mesh::bent(material, strips, mm(t), &map, &out));
            #[expect(clippy::cast_precision_loss, reason = "a few panels")]
            let grain = [400.0 * k as f32, 0.0];
            d.parts.push(ShadePart {
                slab: d.slabs.len() - 1,
                kind: ShadeKind::Panel,
                at: [0.0; 3],
                grain,
            });
        }
        for (k, (material, v, turn)) in self.rings.iter().enumerate() {
            let (c, sn) = (libm::cos(*turn), libm::sin(*turn));
            let y = (h - v - t / 2.0) / 1_000.0;
            // As cut: x across, y away from the viewer; turned about the axis.
            let map = move |xs: f64, ys: f64| {
                let (x, z) = (xs, -ys);
                [(x * c + z * sn) / 1_000.0, y, (-x * sn + z * c) / 1_000.0]
            };
            let up = |_: [f64; 3]| [0.0, 1.0, 0.0];
            d.slabs.push(ll_mesh::bent(
                material,
                ll_mesh::Strips::Across(1e12),
                mm(t),
                &map,
                &up,
            ));
            #[expect(clippy::cast_precision_loss, reason = "two rings")]
            let grain = [400.0 * (self.panels.len() + k) as f32, 300.0];
            d.parts.push(ShadePart {
                slab: d.slabs.len() - 1,
                kind: ShadeKind::Ring,
                at: [0.0; 3],
                grain,
            });
        }
        let (dia, lv) = self.light;
        let centre = [0.0, mm(h - lv), 0.0];
        d.light = (centre, mm(dia / 2.0));
        let mut near = f32::INFINITY;
        let mut widest = 0.0_f32;
        for (k, s) in d.slabs.iter().enumerate() {
            for v in &s.vertices {
                widest = widest.max(libm::hypotf(v.p[0], v.p[2]));
                if k < self.panels.len() {
                    let q = [v.p[0] - centre[0], v.p[1] - centre[1], v.p[2] - centre[2]];
                    near = near.min(libm::sqrtf(q[0] * q[0] + q[1] * q[1] + q[2] * q[2]));
                }
            }
        }
        d.near = if near.is_finite() { near } else { 1.0 };
        d.size.1 = widest;
        d.slabs.push(ll_mesh::sphere(mm(dia / 2.0).max(1.0), 32));
        d.parts.push(ShadePart {
            slab: d.slabs.len() - 1,
            kind: ShadeKind::Bulb,
            at: centre,
            grain: [0.0; 2],
        });
        d
    }
}

/// A prism's mid-surface point `u` along the unroll (from the middle of
/// the flat facing the viewer), `v` down: (x, z, v).
fn prism_at(n: u32, a_mid: f64, flat: f64, arc: f64, u: f64, v: f64) -> [f64; 3] {
    use core::f64::consts::PI;
    let half = PI / f64::from(n);
    let rc = arc / (2.0 * half);
    let nrm = |b: f64| (libm::sin(b), libm::cos(b));
    let unit = flat + arc;
    let j = libm::floor(u / unit);
    let w = u - j * unit;
    let b = j * 2.0 * half;
    let (x, z) = if w < flat / 2.0 {
        let (nn, tt) = (nrm(b), (libm::cos(b), -libm::sin(b)));
        (a_mid * nn.0 + w * tt.0, a_mid * nn.1 + w * tt.1)
    } else if w < flat / 2.0 + arc {
        let c = (a_mid - rc) / libm::cos(half);
        let cn = nrm(b + half);
        let pn = nrm(b + (w - flat / 2.0) / rc);
        (c * cn.0 + rc * pn.0, c * cn.1 + rc * pn.1)
    } else {
        let b = b + 2.0 * half;
        let s = w - flat / 2.0 - arc - flat / 2.0;
        let (nn, tt) = (nrm(b), (libm::cos(b), -libm::sin(b)));
        (a_mid * nn.0 + s * tt.0, a_mid * nn.1 + s * tt.1)
    };
    [x, z, v]
}

/// Material: `outline` less `holes` (for the 3D view; the cut files keep
/// their own kerf-grown contours).
fn material(outline: &[Contour], holes: &[Contour]) -> Vec<Shape> {
    cut_holes(outline, holes, 10, 0)
        .map(|c| c.material)
        .unwrap_or_default()
}

/// What a preview line is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StrokeKind {
    /// An outline in view (rims, sides).
    Edge,
    /// A rim's hidden back half.
    Hidden,
    /// A panel joint.
    Seam,
    /// A slot or window.
    Cut,
}

/// One preview polyline, mm.
#[derive(Clone, Debug)]
pub struct Stroke {
    /// What it is.
    pub kind: StrokeKind,
    /// Its points (x right, y down), mm.
    pub points: Vec<(f64, f64)>,
    /// Closed (a cut's outline).
    pub closed: bool,
}

/// How far a seam's fingers reach into the next panel.
const FINGER: i32 = 4_000;

/// A panel's outline at (x, y), `w` × `h` grown by `kr`: a rectangle, or
/// with `fingers` its right end's fingers reaching `FINGER` past `w` and its
/// left end notched to take the previous panel's (an odd count, about
/// 12 mm each, so both ends start and finish alike).
fn panel_outline(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    kr: i32,
    fingers: bool,
) -> Result<Contour, String> {
    if !fingers {
        return Ok(grown_rect(x, y, w, h, kr));
    }
    let mut n = (h / 12_000).max(3);
    if n % 2 == 0 {
        n += 1;
    }
    let ys: Vec<i32> = (0..=n).map(|k| y + h * k / n).collect();
    let mut pts = Vec::new();
    for k in 0..n {
        let xr = x + w + if k % 2 == 0 { FINGER } else { 0 };
        let i = usize::try_from(k).unwrap_or(0);
        pts.push((xr, ys[i]));
        pts.push((xr, ys[i + 1]));
    }
    for k in (0..n).rev() {
        let xl = x + if k % 2 == 0 { FINGER } else { 0 };
        let i = usize::try_from(k).unwrap_or(0);
        pts.push((xl, ys[i + 1]));
        pts.push((xl, ys[i]));
    }
    pts.dedup();
    crate::inlay::grown(&pts, kr)?
        .into_iter()
        .next()
        .ok_or_else(|| "a panel's finger joint came out empty".to_owned())
}

fn grown_rect(x: i32, y: i32, w: i32, h: i32, by: i32) -> Contour {
    rect(x - by, y - by, w + 2 * by, h + 2 * by)
}

/// The hinge slots of one panel at (x, y), `w` × `h`.
fn slots(x: i32, y: i32, w: i32, h: i32, link: i32) -> Vec<Contour> {
    let pitch = link + SLOT_W;
    let field = w - 2 * END;
    let cols = field / pitch;
    let x0 = x + END + (field - cols * pitch) / 2;
    let (top, bottom) = (y + BAND, y + h - BAND);
    let period = SLOT_LEN + BRIDGE;
    let mut out = Vec::new();
    for c in 0..cols {
        let offset = if c % 2 == 0 { 0 } else { period / 2 };
        let mut s = top - offset;
        while s < bottom {
            let (a, b) = (s.max(top), (s + SLOT_LEN).min(bottom));
            if b - a >= 2_000 {
                out.push(rect(x0 + c * pitch, a, SLOT_W, b - a));
            }
            s += period;
        }
    }
    out
}

/// A ring (annulus) centred at (cx, cy): outer and inner circles.
/// A prism shade's sizes, µm.
struct Prism {
    n: u32,
    /// The outside's apothem (centre to a flat).
    a_out: i32,
    /// The inside's apothem, and its corner radius.
    a_in: i32,
    rc_in: i32,
    /// Unrolled at the ply's middle: one flat between folds, one fold.
    flat: i32,
    arc: i32,
}

impl Prism {
    fn new(l: &Lamp, n: u32) -> Result<Self, String> {
        use core::f64::consts::PI;
        let half = PI / f64::from(n);
        #[expect(clippy::cast_possible_truncation, reason = "under a metre")]
        let a_out = (f64::from(l.diameter) / 2.0 * libm::cos(half)).round() as i32;
        let a_mid = a_out - l.thickness / 2;
        #[expect(clippy::cast_possible_truncation, reason = "under a metre")]
        let (flat, arc) = (
            (2.0 * f64::from(a_mid - l.fold) * libm::tan(half)).round() as i32,
            (f64::from(l.fold) * 2.0 * half).round() as i32,
        );
        if l.fold < l.thickness {
            return Err("the fold radius must be at least the ply's thickness".to_owned());
        }
        // A seam strip glues behind each panel joint, mid-flat.
        if flat < 2 * END + 2 * SPACING {
            return Err(format!(
                "{n} sides at {} mm across leave flats of only {} mm between the folds: use fewer sides, a larger shade or a smaller fold radius",
                mm(l.diameter),
                mm(flat)
            ));
        }
        Ok(Self {
            n,
            a_out,
            a_in: a_out - l.thickness,
            rc_in: l.fold - l.thickness / 2,
            flat,
            arc,
        })
    }

    /// The bounding size across a rounded polygon of apothem `a`, corner
    /// radius `rc` (its corners' circle: an upper bound).
    fn across(&self, a: i32, rc: i32) -> i32 {
        let k = libm::cos(core::f64::consts::PI / f64::from(self.n));
        #[expect(clippy::cast_possible_truncation, reason = "under a metre")]
        let r = (f64::from(a - rc) / k).ceil() as i32 + rc;
        2 * r
    }

    /// A point `u` along the unrolled mid-surface (from the middle of the
    /// flat facing the viewer), `v` down from the top: (x, z, v).
    fn at(&self, u: f64, v: f64) -> [f64; 3] {
        let b = self.bend();
        b.at(u, v, 0.0)
    }

    /// Its bend: the mid-surface is half the ply in from the outside.
    fn bend(&self) -> Bend {
        Bend::Prism {
            n: self.n,
            a_mid: f64::from(self.a_in + self.a_out) / 2.0,
            flat: f64::from(self.flat),
            arc: f64::from(self.arc),
        }
    }

    /// The panels: each starts and ends mid-flat, holding as many corners
    /// as fit the sheet, shared out evenly.
    fn panels(
        &self,
        l: &Lamp,
        usable: (i32, i32),
        (kr, ki): (i32, i32),
        sheets: &mut Vec<(String, Document)>,
        wrap: &mut Wrap,
        shade: &mut Shade,
    ) -> Result<(i32, i32, String), String> {
        shade.bend = self.bend();
        // The window: within each whole flat, WIN_MARGIN clear of the folds
        // and the bands.
        let room = (self.flat - 2 * WIN_MARGIN).min(l.height - 2 * BAND - 2 * WIN_MARGIN);
        let window = match &l.window {
            Some((m, size)) => {
                let size = if *size == 0 { room } else { *size };
                if size > room {
                    return Err(format!(
                        "the window ({} mm) doesn't fit a flat: at most {} mm",
                        mm(size),
                        mm(room)
                    ));
                }
                let scaled: Vec<Vec<(i32, i32)>> = scale_motif(m, size);
                Some(crate::inlay::windows(&scaled, ki)?)
            }
            None => None,
        };
        let unit = self.flat + self.arc;
        let n = i32::try_from(self.n).unwrap_or(3);
        let max_k = usable.0 / unit;
        if max_k < 1 {
            return Err("a single side doesn't fit the sheet".to_owned());
        }
        let panels = (n + max_k - 1) / max_k;
        let ks: Vec<i32> = (0..panels)
            .map(|p| n / panels + i32::from(p < n % panels))
            .collect();
        let boxes: Vec<(i32, i32)> = ks
            .iter()
            .map(|k| {
                (
                    k * unit + 2 * kr + if l.fingers { FINGER } else { 0 },
                    l.height + 2 * kr,
                )
            })
            .collect();
        let placed = ll_gen::nest::shelf(
            &boxes,
            (usable.0 + 2 * MARGIN, usable.1 + 2 * MARGIN),
            MARGIN,
            SPACING,
        )
        .map_err(|e| e.to_string())?;
        let n_sheets = placed.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
        for s in 0..n_sheets {
            let (mut cut, mut release) = (Vec::new(), Vec::new());
            for (i, (p, k)) in placed
                .iter()
                .zip(&ks)
                .enumerate()
                .filter(|(_, (p, _))| p.sheet == s)
            {
                let (x, y) = (p.x + kr, p.y + kr);
                let u0 = ks[..i].iter().sum::<i32>() * unit;
                let feat_start = cut.len();
                release.push(panel_outline(x, y, k * unit, l.height, kr, l.fingers)?);
                for j in 0..*k {
                    // The fold zone: after half a flat, then a unit apart.
                    let zx = x + self.flat / 2 + j * unit;
                    cut.extend(slots(zx - END, y, self.arc + 2 * END, l.height, l.link));
                    // A whole flat follows every fold but the last.
                    if let Some((w, _)) = &window
                        && j + 1 < *k
                    {
                        let cx = zx + self.arc + self.flat / 2;
                        cut.extend(crate::inlay::place(w, cx, y + l.height / 2));
                    }
                }
                // The 3D view: this panel's material in the development.
                let holes: Vec<Contour> = cut[feat_start..]
                    .iter()
                    .map(|c| c.translated(u0 - x, -y))
                    .collect();
                shade
                    .panels
                    .push((material(&[rect(u0, 0, k * unit, l.height)], &holes), 0.0));
                // The preview: this panel's cuts round the prism.
                for c in &cut[feat_start..] {
                    wrap.feature(
                        c.vertices()
                            .map(|q| self.at(f64::from(q.x - x + u0), f64::from(q.y - y)))
                            .collect(),
                    );
                }
                let u = f64::from(u0);
                wrap.seam(vec![self.at(u, 0.0), self.at(u, f64::from(l.height))]);
            }
            sheets.push((
                format!("{:02}_lamp_panels.svg", sheets.len() + 1),
                doc(l.sheet, cut, release),
            ));
        }
        let total = f64::from(n * unit);
        for v in [0.0, f64::from(l.height)] {
            wrap.rim(
                (0..=240)
                    .map(|j| self.at(total * f64::from(j) / 240.0, v))
                    .collect(),
            );
        }
        let longest = ks.iter().max().copied().unwrap_or(1) * unit;
        let whole: i32 = ks.iter().map(|k| k - 1).sum();
        let window_note = match &window {
            Some((_, islands)) => format!(
                "; a window in {whole} of the {} flats (the rest hold the seams){}",
                self.n,
                if *islands > 0 {
                    format!(", {} dropped (they'd fall out)", count(*islands, "island"))
                } else {
                    String::new()
                }
            ),
            None => String::new(),
        };
        Ok((
            panels,
            l.height,
            format!(
                "{} for a {}-sided prism, {} mm across the flats (the longest {} × {} mm: flats {} mm, folds {} mm at the ply's middle)",
                count(panels, "panel"),
                self.n,
                tenths(2 * self.a_out),
                tenths(longest),
                tenths(l.height),
                tenths(self.flat),
                tenths(self.arc)
            ) + &window_note,
        ))
    }
}

/// A motif rescaled so its longer side is `size` (it arrives centred).
fn scale_motif(m: &[Vec<(i32, i32)>], size: i32) -> Vec<Vec<(i32, i32)>> {
    let span = m
        .iter()
        .flatten()
        .fold((i32::MAX, i32::MIN, i32::MAX, i32::MIN), |b, p| {
            (b.0.min(p.0), b.1.max(p.0), b.2.min(p.1), b.3.max(p.1))
        });
    let long = i64::from((span.1 - span.0).max(span.3 - span.2).max(1));
    let k = |v: i32| i32::try_from(i64::from(v) * i64::from(size) / long).unwrap_or(0);
    m.iter()
        .map(|s| s.iter().map(|&(x, y)| (k(x), k(y))).collect())
        .collect()
}

/// A regular `n`-gon of apothem `a` about `c`, a corner straight up, its
/// corners rounded to radius `rc` (sharp at 0).
fn rounded_polygon(c: (i32, i32), n: u32, a: i32, rc: i32) -> Contour {
    use core::f64::consts::PI;
    let half = PI / f64::from(n);
    let to_corner = f64::from(a - rc) / libm::cos(half);
    let at = |r: f64, ang: f64| {
        #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
        let p = Point::new(
            c.0 + (r * libm::cos(ang)).round() as i32,
            c.1 + (r * libm::sin(ang)).round() as i32,
        );
        p
    };
    let mut pts: Vec<(Point, Point)> = Vec::new();
    for k in 0..n {
        let ang = -PI / 2.0 + 2.0 * half * f64::from(k);
        let (cx, cy) = (to_corner * libm::cos(ang), to_corner * libm::sin(ang));
        // Tangent points on the flats either side (normals ang ∓ half).
        let tan = |na: f64| {
            #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
            let p = Point::new(
                c.0 + (cx + f64::from(rc) * libm::cos(na)).round() as i32,
                c.1 + (cy + f64::from(rc) * libm::sin(na)).round() as i32,
            );
            p
        };
        pts.push(if rc == 0 {
            let p = at(to_corner, ang);
            (p, p)
        } else {
            (tan(ang - half), tan(ang + half))
        });
    }
    let mut segs = Vec::new();
    for k in 0..pts.len() {
        if rc > 0 {
            segs.push(Seg::Arc {
                to: pts[k].1,
                radius: rc,
                large: false,
                clockwise: true,
            });
        }
        segs.push(Seg::Line {
            to: pts[(k + 1) % pts.len()].0,
        });
    }
    Contour {
        start: pts[0].0,
        segs,
        closed: true,
    }
}

/// Makes the shade.
pub fn make(l: &Lamp) -> Result<Made, String> {
    // HARD (an Advisory needing acknowledgement): brittle species.
    if l.stock.brittle && !l.stock.accepted {
        return Err(format!(
            "{} cracks in a flexure: cut the T8b bend test in it first, and only if it passes acknowledge the risk (--accept-flexure-risk, or the tick in the app); ply is the safe choice",
            l.stock.name
        ));
    }
    let top = l.top.unwrap_or(l.diameter);
    let prism = match l.sides {
        Some(n) if !(3..=16).contains(&n) => return Err("--sides is 3 to 16".to_owned()),
        Some(_) if top != l.diameter => {
            return Err("a prism shade has one diameter (no --top-diameter)".to_owned());
        }
        Some(n) => Some(Prism::new(l, n)?),
        None => None,
    };
    // The inside's radius at each end (a prism's: to its flats).
    let inside = |d: i32| prism.as_ref().map_or(d / 2 - l.thickness, |p| p.a_in);
    // The bulb's clearance at the shade's narrower end.
    let r_min = inside(top.min(l.diameter));
    // HARD: the bulb's clearance (a puck: 10 mm to the wall).
    let (light, need_clear) = match l.mount {
        Mount::Puck(d) => (d, PUCK_CLEARANCE),
        _ => (l.bulb, CLEARANCE),
    };
    let clear = r_min - light / 2;
    if let Mount::Puck(_) = l.mount
        && clear < need_clear
    {
        return Err(format!(
            "the puck ({} mm) needs {} mm to the wood all round: the shade must be at least {} mm across at its narrower end",
            mm(light),
            mm(need_clear),
            mm(light + 2 * need_clear + 2 * l.thickness)
        ));
    }
    if clear < need_clear {
        return Err(format!(
            "the bulb ({} mm) would be only {} mm from the wood: it needs {} mm all round, so the shade must be at least {} mm across at its narrower end",
            mm(l.bulb),
            mm(clear),
            mm(CLEARANCE),
            mm(l.bulb + 2 * CLEARANCE + 2 * l.thickness)
        ));
    }
    if l.height < 2 * BAND + SLOT_LEN {
        return Err(format!(
            "the shade must be at least {} mm tall",
            mm(2 * BAND + SLOT_LEN)
        ));
    }
    let usable = (l.sheet.0 - 2 * MARGIN, l.sheet.1 - 2 * MARGIN);
    if l.height > usable.1 {
        return Err(format!(
            "a {} mm tall panel doesn't fit the {} mm sheet",
            mm(l.height),
            mm(l.sheet.1)
        ));
    }
    let (kr, ki) = (l.kerf.0 / 2, l.kerf.1 / 2);
    let mut sheets: Vec<(String, Document)> = Vec::new();
    if l.fingers && top != l.diameter {
        return Err(
            "a frustum's panels meet over seam strips (finger seams are for cylinders and prisms)"
                .to_owned(),
        );
    }
    let mut wrap = Wrap::default();
    let mut shade = Shade {
        height: f64::from(l.height),
        thickness: f64::from(l.thickness),
        ..Shade::default()
    };
    let (panels, slant, info) = if let Some(p) = &prism {
        p.panels(l, usable, (kr, ki), &mut sheets, &mut wrap, &mut shade)?
    } else if top == l.diameter {
        // Circumference at the ply's mid-plane.
        #[expect(clippy::cast_possible_truncation, reason = "under a metre")]
        let circ = (core::f64::consts::PI * f64::from(l.diameter - l.thickness)).round() as i32;
        let panels = (circ + usable.0 - 1) / usable.0;
        let pw = circ / panels;
        // The preview: the strip of panels round the mid-surface.
        let r = f64::from(panels * pw) / (2.0 * core::f64::consts::PI);
        shade.bend = Bend::Cylinder { r };
        let at = |u: f64, v: f64| shade.bend.at(u, v, 0.0);
        for k in 0..panels {
            let holes = slots(
                k * pw + if l.fingers { FINGER } else { 0 },
                0,
                pw - if l.fingers { FINGER } else { 0 },
                l.height,
                l.link,
            );
            shade
                .panels
                .push((material(&[rect(k * pw, 0, pw, l.height)], &holes), 0.0));
            for c in holes {
                wrap.feature(
                    c.vertices()
                        .map(|p| at(f64::from(p.x), f64::from(p.y)))
                        .collect(),
                );
            }
            let u = f64::from(k * pw);
            wrap.seam(vec![at(u, 0.0), at(u, f64::from(l.height))]);
        }
        for v in [0.0, f64::from(l.height)] {
            wrap.rim(
                (0..=96)
                    .map(|j| at(f64::from(panels * pw) * f64::from(j) / 96.0, v))
                    .collect(),
            );
        }
        // Panels: shelf-packed by hand (all the same size).
        let reach = if l.fingers { FINGER } else { 0 };
        let per_row = ((usable.0 + SPACING) / (pw + reach + SPACING)).max(1);
        let per_sheet = per_row * ((usable.1 + SPACING) / (l.height + SPACING)).max(1);
        let mut k = 0;
        while k < panels {
            let (mut cut, mut release) = (Vec::new(), Vec::new());
            for j in 0..per_sheet.min(panels - k) {
                let (x, y) = (
                    MARGIN + (j % per_row) * (pw + reach + SPACING),
                    MARGIN + (j / per_row) * (l.height + SPACING),
                );
                cut.extend(slots(x + reach, y, pw - reach, l.height, l.link));
                release.push(panel_outline(x, y, pw, l.height, kr, l.fingers)?);
            }
            k += per_sheet.min(panels - k);
            sheets.push((
                format!("{:02}_lamp_panels.svg", sheets.len() + 1),
                doc(l.sheet, cut, release),
            ));
        }
        (
            panels,
            l.height,
            format!(
                "{} of {} × {} mm (circumference {} mm at the ply's middle)",
                count(panels, "panel"),
                tenths(pw),
                tenths(l.height),
                tenths(circ)
            ),
        )
    } else {
        frustum(l, top, usable, kr, &mut sheets, &mut wrap, &mut shade)?
    };
    // The top ring on one sheet, with the seam strips beside it; the
    // bottom ring (spider and socket hole) on the next. Each ring's outer
    // edge is the shade's inside at its end.
    // An end's outline at the shade's inside, grown by `g` (negative
    // shrinks), centred on `c`; and its size across.
    let outline = |d: i32, g: i32, c: (i32, i32)| -> (Contour, i32) {
        let r = inside(d) + g;
        match &prism {
            Some(p) => {
                let rc = (p.rc_in + g).max(0);
                (rounded_polygon(c, p.n, r, rc), p.across(r, rc))
            }
            None => (circle(c.0, c.1, 2 * r), 2 * r),
        }
    };
    // The open end's ring (with the seam strips) and the spider's end:
    // the bottom for a table lamp, the top for a pendant.
    let socket_hole = l.socket_hole.unwrap_or_else(|| l.mount.hole());
    let spider_top = l.mount.spider_on_top();
    let (open_d, spider_d, open_name, spider_name) = if spider_top {
        (l.diameter, top, "bottom", "top")
    } else {
        (top, l.diameter, "top", "bottom")
    };
    let (_, outer_t) = outline(open_d, kr, (0, 0));
    let (_, outer_b) = outline(spider_d, kr, (0, 0));
    let rb = inside(spider_d);
    // The hub: round the socket hole, or the puck's seat.
    let hub = match l.mount {
        Mount::Puck(d) => d + 2 * 3_000,
        _ => socket_hole + 2 * RING,
    };
    // Room for the spider's windows; a puck runs cool, so without room
    // its ring is a solid disc.
    let solid = rb - RING - hub / 2 < 15_000;
    if solid && !matches!(l.mount, Mount::Puck(_)) {
        return Err(format!(
            "the {spider_name} ring's spider has no room for its windows: the hub is {} mm across in a {} mm ring",
            mm(hub),
            mm(2 * rb)
        ));
    }
    if outer_t.max(outer_b) > usable.0.min(usable.1) {
        return Err(format!(
            "the rings ({} mm) don't fit the sheet",
            mm(outer_t.max(outer_b))
        ));
    }
    let c = (MARGIN + outer_t / 2, MARGIN + outer_t / 2);
    let (cut, mut release) = (
        vec![outline(open_d, -RING - ki, c).0],
        vec![outline(open_d, kr, c).0],
    );
    let strip_h = slant - 2 * BAND;
    let x_strips = MARGIN + outer_t + SPACING;
    let (mut x, mut y) = (x_strips, MARGIN);
    let mut placed = 0;
    for _ in 0..if l.fingers { 0 } else { panels } {
        if y + strip_h > l.sheet.1 - MARGIN || x + 2 * END > l.sheet.0 - MARGIN {
            break;
        }
        release.push(grown_rect(x, y, 2 * END, strip_h, kr));
        placed += 1;
        x += 2 * END + SPACING;
        if x + 2 * END > l.sheet.0 - MARGIN {
            x = x_strips;
            y += strip_h + SPACING;
        }
    }
    let overflow = !l.fingers && placed < panels;
    sheets.push((
        format!("{:02}_lamp_{open_name}-ring.svg", sheets.len() + 1),
        doc(l.sheet, cut, release),
    ));
    let c = (MARGIN + outer_b / 2, MARGIN + outer_b / 2);
    let mut cut = if solid {
        Vec::new()
    } else {
        windows(c, rb - RING, hub / 2, RING, ki)
    };
    cut.push(circle(c.0, c.1, socket_hole - 2 * ki));
    sheets.push((
        format!("{:02}_lamp_{spider_name}-ring.svg", sheets.len() + 1),
        doc(l.sheet, cut, vec![outline(spider_d, kr, c).0]),
    ));
    let mut lines = vec![
        format!(
            "{info}, 2 rings, {}; link {} mm.",
            if l.fingers {
                count(panels, "finger-jointed seam")
            } else {
                count(panels, "seam strip")
            },
            mm(l.link)
        ),
        format!(
            "{}: {} mm across, {} mm from the wood all round (at least {} mm).",
            if matches!(l.mount, Mount::Puck(_)) {
                "Puck"
            } else {
                "Bulb"
            },
            tenths(light),
            tenths(clear),
            tenths(need_clear)
        ),
        if prism.is_some() {
            format!(
                "1. Fold each panel slowly at its hinge zones (a {} mm radius at the ply's middle); a link that cracked in your T8b bend test at that radius needs a wider link or a larger fold radius.",
                mm(l.fold)
            )
        } else {
            "1. Bend each panel slowly round a former near the shade's size; a link that cracked in your T8b bend test at this radius needs a wider link.".to_owned()
        },
        if l.fingers {
            "2. Glue the panels to the two rings (outer edges inside the panels' solid bands), pressing each panel's fingers into the next one's notches with a little glue; tape round while the glue sets.".to_owned()
        } else {
            "2. Glue the panels to the two rings (outer edges inside the panels' solid bands), joining their ends over the seam strips behind each joint; tape round while the glue sets.".to_owned()
        },
        match l.mount {
            Mount::Uno | Mount::Pendant => format!(
                "3. The {spider_name} ring's centre hole ({} mm) takes an E26 lamp holder's shade ring (measure yours first){}. LED bulbs only, at most 10 W; don't leave it on unattended the first times; a lamp for sale needs certified electrical parts (a UL-listed {} and socket).",
                mm(socket_hole),
                if l.mount == Mount::Pendant {
                    ": the shade hangs from it, the bulb hanging inside and the light falling out of the open bottom; the ring's windows let the heat out at the top"
                } else {
                    ""
                },
                if l.mount == Mount::Pendant {
                    "pendant cord set"
                } else {
                    "cord set"
                }
            ),
            Mount::Harp => {
                // The shade's top rests on the harp's finial; its bottom
                // edge should just hide the harp's saddle, 10 mm below it.
                let harp = l.height - 10_000;
                format!(
                    "3. The top ring's centre hole ({} mm) drops over the harp's 1/4-27 finial stud; screw the finial down onto it. Use a harp about {} mm ({:.1} in; harps come in half-inch steps) so the shade's bottom edge just hides the saddle. LED bulbs only, at most 10 W; don't leave it on unattended the first times; a lamp for sale needs certified electrical parts (a UL-listed cord set, socket and harp).",
                    mm(socket_hole),
                    mm(harp),
                    f64::from(harp) / 25_400.0
                )
            }
            Mount::Puck(_) => format!(
                "3. Seat the puck on the bottom ring's hub (glue or its screws) and feed its cable through the centre hole ({} mm). Low-voltage LED only (5 V USB or 12 V), from a listed adapter.",
                mm(socket_hole)
            ),
        },
    ];
    // ADVISORY (PLAN §5.0): ventilation. The open top must be at least
    // the bulb + 20 mm across: a table lamp's top ring hole, or for a
    // pendant the spider's windows' area as a disc.
    let need = l.bulb + 20_000;
    let open_top = if spider_top {
        let (ro, rh) = (f64::from(rb - RING), f64::from(hub / 2));
        let area = core::f64::consts::PI * (ro * ro - rh * rh) - 3.0 * f64::from(RING) * (ro - rh);
        #[expect(clippy::cast_possible_truncation, reason = "under a metre")]
        let d = (2.0 * libm::sqrt(area.max(0.0) / core::f64::consts::PI)) as i32;
        d
    } else {
        2 * (inside(top) - RING)
    };
    lines.insert(
        2,
        format!(
            "Ventilation: the top opens {} mm across{} (at least the bulb + 20 mm, {} mm).",
            tenths(open_top),
            if spider_top {
                " through the spider's windows, as one disc"
            } else {
                ""
            },
            mm(need)
        ),
    );
    if open_top < need {
        lines.push(format!(
            "advisory: the top opens only {} mm across{}; for ventilation it should be at least {} mm (the bulb + 20 mm): a wider top, or a smaller bulb",
            tenths(open_top),
            if spider_top { " (the spider's windows, as one disc)" } else { "" },
            mm(need)
        ));
    }
    if l.stock.solid {
        lines.push(format!(
            "note: {} is solid wood: cut the T8b bend test in it first, and lay the board with its grain running along the panels (left to right), so it runs round the shade; never bend across the grain.{}",
            l.stock.name,
            if prism.is_none() {
                " A prism (fewer, sharper folds; flat faces) is the better shade for solid wood."
            } else {
                ""
            }
        ));
    }
    if l.stock.brittle {
        lines.push(format!(
            "warning: {} flexures are brittle; you've accepted the risk after a passing bend test. Bend slowly, and warm the panels if they resist.",
            l.stock.name
        ));
    }
    if l.stock.diode && l.link < 1_500 {
        lines.push(format!(
            "warning: a {} mm link on a diode laser: its char takes about a quarter of a 1 mm link, so links under 1.5 mm crack more easily",
            mm(l.link)
        ));
    }
    if solid {
        lines.push("note: the bottom ring is a solid disc (no room for the spider's windows round the puck); the shade vents through its open top.".to_owned());
    }
    if overflow {
        lines.push("note: not every seam strip fits the rings' sheet: cut the rest from an offcut, 14 mm wide.".to_owned());
    }
    if prism.is_none() && r_min < 75_000 {
        lines.push(format!(
            "note: a {} mm radius is a tight bend for 3 mm ply: check it against your T8b bend test",
            tenths(r_min)
        ));
    }
    // The 3D view's rings, centred, without kerf: the open end's and the
    // spider's, each flush with its end of the shade. A prism's ring turns
    // half a side so its corners sit in the folds.
    let ring_turn = prism
        .as_ref()
        .map_or(0.0, |p| core::f64::consts::PI / f64::from(p.n));
    let open = material(
        &[outline(open_d, 0, (0, 0)).0],
        &[outline(open_d, -RING, (0, 0)).0],
    );
    let mut holes = if solid {
        Vec::new()
    } else {
        windows((0, 0), rb - RING, hub / 2, RING, 0)
    };
    holes.push(circle(0, 0, socket_hole));
    let spider = material(&[outline(spider_d, 0, (0, 0)).0], &holes);
    let (top_v, bottom_v) = (0.0, f64::from(l.height - l.thickness));
    let (spider_v, open_v) = if spider_top {
        (top_v, bottom_v)
    } else {
        (bottom_v, top_v)
    };
    shade.rings = vec![(open, open_v, ring_turn), (spider, spider_v, ring_turn)];
    // The light at the shade's middle (as the shadow preview has it); a
    // puck on the bottom ring's hub.
    shade.light = match l.mount {
        Mount::Puck(d) => (f64::from(d), f64::from(l.height - l.thickness - 5_000)),
        _ => (f64::from(l.bulb), f64::from(l.height) / 2.0),
    };
    Ok(Made {
        sheets,
        preview: wrap.svg(l.height),
        shadow: wrap.shadow(l.height, SHADOW_WALL),
        drawn: wrap.strokes(),
        shade,
        lines,
    })
}

/// A frustum's panels: annular sectors of its development (at the ply's
/// mid-plane), the fewest whose box fits the sheet, with radial hinge
/// slots spaced for the link at the narrow end. Returns (panels, slant
/// height, a summary), the panel sheets pushed onto `sheets`.
fn frustum(
    l: &Lamp,
    top: i32,
    usable: (i32, i32),
    kr: i32,
    sheets: &mut Vec<(String, Document)>,
    wrap: &mut Wrap,
    shade: &mut Shade,
) -> Result<(i32, i32, String), String> {
    use core::f64::consts::PI;
    let h = f64::from(l.height);
    // Mid-surface radii (PLAN §5.0): the inside radius (the rings' edge)
    // plus half the ply measured square to the wall, t/(2·cos α) across
    // at the cone's half-angle α.
    let (rs, rb) = {
        let t = f64::from(l.thickness);
        let (a, b) = (f64::from(top) / 2.0 - t, f64::from(l.diameter) / 2.0 - t);
        let cos_a = libm::cos(libm::atan((a - b).abs() / h));
        let half = t / (2.0 * cos_a);
        (a.min(b) + half, a.max(b) + half)
    };
    let slant = libm::hypot(h, rb - rs);
    let r_big = slant * rb / (rb - rs);
    let r_small = r_big - slant;
    let total = 2.0 * PI * rb / r_big;
    // The fewest panels whose box fits.
    let fits = |n: i32| {
        let phi = total / f64::from(n);
        let w = if phi < PI {
            2.0 * r_big * libm::sin(phi / 2.0)
        } else {
            2.0 * r_big
        };
        let ht = r_big - r_small * libm::cos(phi / 2.0).min(1.0);
        w <= f64::from(usable.0) && ht <= f64::from(usable.1)
    };
    let panels = (1..=24)
        .find(|&n| fits(n))
        .ok_or("the panels don't fit the sheet")?;
    let phi = total / f64::from(panels);
    let pt = |r: f64, a: f64| (r * libm::sin(a), r * libm::cos(a));
    // One panel, its axis down (+y), apex at the origin; then its box.
    let mut outline: Vec<(f64, f64)> = Vec::new();
    let steps = 48;
    for k in 0..=steps {
        let a = -phi / 2.0 + phi * f64::from(k) / f64::from(steps);
        outline.push(pt(r_big + f64::from(kr), a));
    }
    for k in (0..=steps).rev() {
        let a = -phi / 2.0 + phi * f64::from(k) / f64::from(steps);
        outline.push(pt(r_small - f64::from(kr), a));
    }
    // Radial slots: columns `link + slot` apart at the narrow end, the
    // solid ends and bands kept clear.
    let pitch = f64::from(l.link + SLOT_W) / r_small;
    let end = f64::from(END) / r_small;
    #[expect(clippy::cast_possible_truncation, reason = "a few hundred columns")]
    let cols = libm::floor((phi - 2.0 * end) / pitch) as i32;
    let a0 = -phi / 2.0 + (phi - f64::from(cols) * pitch) / 2.0;
    let (r0, r1) = (r_small + f64::from(BAND), r_big - f64::from(BAND));
    let period = f64::from(SLOT_LEN + BRIDGE);
    let half_w = f64::from(SLOT_W) / 2.0;
    let mut slots_f: Vec<Vec<(f64, f64)>> = Vec::new();
    for c in 0..cols {
        let a = a0 + (f64::from(c) + 0.5) * pitch;
        let offset = if c % 2 == 0 { 0.0 } else { period / 2.0 };
        let (sa, ca) = (libm::sin(a), libm::cos(a));
        let mut s0 = r0 - offset;
        while s0 < r1 {
            let (p, q) = (s0.max(r0), (s0 + f64::from(SLOT_LEN)).min(r1));
            if q - p >= 2_000.0 {
                // A thin rectangle along the radius at angle a.
                let along = |r: f64, side: f64| (r * sa + side * ca, r * ca - side * sa);
                slots_f.push(vec![
                    along(p, -half_w),
                    along(q, -half_w),
                    along(q, half_w),
                    along(p, half_w),
                ]);
            }
            s0 += period;
        }
    }
    let (minx, miny) = outline
        .iter()
        .fold((f64::MAX, f64::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
    let (maxx, maxy) = outline
        .iter()
        .fold((f64::MIN, f64::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
    #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
    let (bw, bh) = ((maxx - minx).ceil() as i32, (maxy - miny).ceil() as i32);
    let poly = |pts: &[(f64, f64)], x: i32, y: i32| -> Contour {
        #[expect(clippy::cast_possible_truncation, reason = "within the sheet")]
        let p: Vec<Point> = pts
            .iter()
            .map(|q| {
                Point::new(
                    x + (q.0 - minx).round() as i32,
                    y + (q.1 - miny).round() as i32,
                )
            })
            .collect();
        Contour {
            start: p[0],
            segs: p[1..]
                .iter()
                .chain(std::iter::once(&p[0]))
                .map(|&to| Seg::Line { to })
                .collect(),
            closed: true,
        }
    };
    let boxes = vec![(bw, bh); usize::try_from(panels).unwrap_or(1)];
    let placed = ll_gen::nest::shelf(
        &boxes,
        (usable.0 + 2 * MARGIN, usable.1 + 2 * MARGIN),
        MARGIN,
        SPACING,
    )
    .map_err(|e| e.to_string())?;
    let n_sheets = placed.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
    for k in 0..n_sheets {
        let (mut cut, mut release) = (Vec::new(), Vec::new());
        for p in placed.iter().filter(|p| p.sheet == k) {
            release.push(poly(&outline, p.x, p.y));
            cut.extend(slots_f.iter().map(|s| poly(s, p.x, p.y)));
        }
        sheets.push((
            format!("{:02}_lamp_panels.svg", sheets.len() + 1),
            doc(l.sheet, cut, release),
        ));
    }
    // The preview: each panel's slots round the cone, panel k turned by
    // k·φ in the development; θ = φ·R/r round the shade.
    let narrow_top = top < l.diameter;
    shade.bend = Bend::Frustum {
        r_big,
        r_small,
        rb,
        slant,
        h,
        narrow_top,
    };
    let bend = shade.bend;
    let at = |x: f64, y: f64, turn: f64| bend.at(x, y, turn);
    // The 3D view's panel: the sector (no kerf) less its slots, in its own
    // development (apex at the origin); every panel is the same, turned.
    let ring_pts = |pts: &[(f64, f64)]| -> Option<Contour> {
        #[expect(clippy::cast_possible_truncation, reason = "within a metre")]
        let p: Vec<Point> = pts
            .iter()
            .map(|q| Point::new(q.0.round() as i32, q.1.round() as i32))
            .collect();
        Contour::polygon(&p)
    };
    let sector: Vec<(f64, f64)> = (0..=steps)
        .map(|k| pt(r_big, -phi / 2.0 + phi * f64::from(k) / f64::from(steps)))
        .chain(
            (0..=steps)
                .rev()
                .map(|k| pt(r_small, -phi / 2.0 + phi * f64::from(k) / f64::from(steps))),
        )
        .collect();
    let one = material(
        &ring_pts(&sector).into_iter().collect::<Vec<_>>(),
        &slots_f
            .iter()
            .filter_map(|q| ring_pts(q))
            .collect::<Vec<_>>(),
    );
    for k in 0..panels {
        shade.panels.push((one.clone(), f64::from(k) * phi));
    }
    for k in 0..panels {
        let turn = f64::from(k) * phi;
        for sl in &slots_f {
            wrap.feature(sl.iter().map(|q| at(q.0, q.1, turn)).collect());
        }
        wrap.seam(vec![
            at(
                r_small * libm::sin(-phi / 2.0),
                r_small * libm::cos(-phi / 2.0),
                turn,
            ),
            at(
                r_big * libm::sin(-phi / 2.0),
                r_big * libm::cos(-phi / 2.0),
                turn,
            ),
        ]);
    }
    for rr in [r_small, r_big] {
        wrap.rim(
            (0..=96)
                .map(|j| {
                    let a = -phi / 2.0 + total * f64::from(j) / 96.0;
                    at(rr * libm::sin(a), rr * libm::cos(a), 0.0)
                })
                .collect(),
        );
    }
    #[expect(clippy::cast_possible_truncation, reason = "under a metre")]
    let (slant_um, rs_um, rb_um) = (
        slant.round() as i32,
        r_small.round() as i32,
        r_big.round() as i32,
    );
    Ok((
        panels,
        slant_um,
        format!(
            "{} (each {:.1}° of the unrolled cone, slant {} mm, radii {} and {} mm from the apex)",
            count(panels, "frustum panel"),
            phi.to_degrees(),
            tenths(slant_um),
            tenths(rs_um),
            tenths(rb_um)
        ),
    ))
}

/// The bottom ring's three windows between the spokes: each the annulus
/// between the hub and the ring's inside, less a spoke's width at each
/// side, as a polygon.
fn windows(c: (i32, i32), r_out: i32, r_hub: i32, spoke: i32, ki: i32) -> Vec<Contour> {
    let mut out = Vec::new();
    let steps = 24;
    for k in 0..3 {
        let base = f64::from(k) * 2.0 * core::f64::consts::PI / 3.0 - core::f64::consts::FRAC_PI_2;
        // Angular half-width the spoke takes at radius r.
        let half = |r: i32| f64::from(spoke / 2 + ki) / f64::from(r.max(1));
        let (a_out0, a_out1) = (
            base + half(r_out),
            base + 2.0 * core::f64::consts::PI / 3.0 - half(r_out),
        );
        let (a_in0, a_in1) = (
            base + half(r_hub),
            base + 2.0 * core::f64::consts::PI / 3.0 - half(r_hub),
        );
        let mut pts = Vec::new();
        let p = |r: i32, a: f64| {
            let (x, y) = polar(r, a);
            Point::new(c.0 + x, c.1 + y)
        };
        for j in 0..=steps {
            let a = a_out0 + (a_out1 - a_out0) * f64::from(j) / f64::from(steps);
            pts.push(p(r_out - ki, a));
        }
        for j in (0..=steps).rev() {
            let a = a_in0 + (a_in1 - a_in0) * f64::from(j) / f64::from(steps);
            pts.push(p(r_hub + ki, a));
        }
        out.push(Contour {
            start: pts[0],
            segs: pts[1..]
                .iter()
                .chain(std::iter::once(&pts[0]))
                .map(|&to| Seg::Line { to })
                .collect(),
            closed: true,
        });
    }
    out
}

fn polar(r: i32, a: f64) -> (i32, i32) {
    #[expect(clippy::cast_possible_truncation, reason = "within the ring")]
    let p = (
        (f64::from(r) * libm::cos(a)).round() as i32,
        (f64::from(r) * libm::sin(a)).round() as i32,
    );
    p
}

fn doc(size: (i32, i32), cut: Vec<Contour>, release: Vec<Contour>) -> Document {
    Document {
        width_um: size.0,
        height_um: size.1,
        paths: [(Op::Cut, cut), (Op::Release, release)]
            .into_iter()
            .filter(|(_, c)| !c.is_empty())
            .map(|(op, contours)| PathItem { op, contours })
            .collect(),
    }
}

/// The CPU 2D wrap preview (PLAN §5.0): the assembled shade seen from
/// 25° above, its cuts mapped round it from the flat panels. Points are
/// (x, z, v): across, toward the viewer, and down from the top, µm.
#[derive(Default)]
pub struct Wrap {
    features: Vec<Vec<[f64; 3]>>,
    seams: Vec<Vec<[f64; 3]>>,
    rims: Vec<Vec<[f64; 3]>>,
}

impl Wrap {
    fn feature(&mut self, p: Vec<[f64; 3]>) {
        self.features.push(p);
    }
    fn seam(&mut self, p: Vec<[f64; 3]>) {
        self.seams.push(p);
    }
    fn rim(&mut self, p: Vec<[f64; 3]>) {
        self.rims.push(p);
    }

    /// The preview's polylines, mm, seen from 25° above: the top rim whole,
    /// the bottom rim's back half hidden, the sides from the rims'
    /// extremes, and the seams and cuts on the front half.
    fn strokes(&self) -> Vec<Stroke> {
        let e = 25f64.to_radians();
        let (ce, se) = (libm::cos(e), libm::sin(e));
        let pr = |p: &[f64; 3]| (p[0] / 1_000.0, (p[2] * ce + p[1] * se) / 1_000.0);
        let mut out = Vec::new();
        let mut push = |kind, points: Vec<(f64, f64)>, closed| {
            if points.len() > 1 {
                out.push(Stroke {
                    kind,
                    points,
                    closed,
                });
            }
        };
        for rim in &self.rims {
            if rim.first().is_some_and(|p| p[2] < 1.0) {
                push(StrokeKind::Edge, rim.iter().map(pr).collect(), false);
                continue;
            }
            for front in [true, false] {
                let mut run: Vec<(f64, f64)> = Vec::new();
                for p in rim {
                    if (p[1] >= 0.0) == front {
                        run.push(pr(p));
                    } else if !run.is_empty() {
                        let kind = if front {
                            StrokeKind::Edge
                        } else {
                            StrokeKind::Hidden
                        };
                        push(kind, core::mem::take(&mut run), false);
                    }
                }
                let kind = if front {
                    StrokeKind::Edge
                } else {
                    StrokeKind::Hidden
                };
                push(kind, run, false);
            }
        }
        if let [a, b] = &self.rims[..] {
            let ext = |r: &Vec<[f64; 3]>| {
                let lo = r
                    .iter()
                    .copied()
                    .fold([f64::MAX, 0.0, 0.0], |m, p| if p[0] < m[0] { p } else { m });
                let hi = r
                    .iter()
                    .copied()
                    .fold([f64::MIN, 0.0, 0.0], |m, p| if p[0] > m[0] { p } else { m });
                (pr(&lo), pr(&hi))
            };
            let ((al, ah), (bl, bh)) = (ext(a), ext(b));
            push(StrokeKind::Edge, vec![al, bl], false);
            push(StrokeKind::Edge, vec![ah, bh], false);
        }
        for f in self.seams.iter().filter(|f| f.iter().all(|p| p[1] > 0.0)) {
            push(StrokeKind::Seam, f.iter().map(pr).collect(), false);
        }
        for f in self
            .features
            .iter()
            .filter(|f| f.iter().all(|p| p[1] > 0.0))
        {
            push(StrokeKind::Cut, f.iter().map(pr).collect(), true);
        }
        out
    }

    /// The preview as an SVG, mm.
    /// The shadow-lantern preview: light from a point at the shade's
    /// middle (centre, half height) through each opening facing the wall,
    /// `wall` µm away, drawn as it lands: light on dark, mm, the wall's
    /// height level with the bulb at the middle. Openings nearly edge-on to
    /// the wall (under 25° from it) are left out: their light runs off.
    fn shadow(&self, height: i32, wall: i32) -> String {
        use std::fmt::Write as _;
        let (vb, d) = (f64::from(height) / 2.0, f64::from(wall));
        // The wall shown: ±0.9 of the distance either way.
        let half = 0.9 * d / 1_000.0;
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}mm\" height=\"{w:.0}mm\" viewBox=\"{:.1} {:.1} {w:.1} {w:.1}\">\n<title>Lamp shadow preview (not a cut file)</title>\n<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"{w:.1}\" fill=\"#1d1a17\"/>\n",
            -half,
            -half,
            -half,
            -half,
            w = 2.0 * half
        );
        // Turn the shade so its largest opening (a window, if any) faces
        // the wall.
        let span = |f: &Vec<[f64; 3]>| {
            let (mut a, mut b) = (f64::MAX, f64::MIN);
            for p in f {
                (a, b) = (
                    a.min(libm::hypot(p[0], p[1]) * libm::atan2(p[0], p[1])),
                    b.max(libm::hypot(p[0], p[1]) * libm::atan2(p[0], p[1])),
                );
            }
            b - a
        };
        let turn = self
            .features
            .iter()
            .max_by(|x, y| span(x).total_cmp(&span(y)))
            .map_or(0.0, |f| {
                let n = f64::from(u32::try_from(f.len()).unwrap_or(1).max(1));
                let (cx, cz) = f
                    .iter()
                    .fold((0.0, 0.0), |m, p| (m.0 + p[0] / n, m.1 + p[1] / n));
                libm::atan2(cx, cz)
            });
        let (ct, st) = (libm::cos(-turn), libm::sin(-turn));
        let turned: Vec<Vec<[f64; 3]>> = self
            .features
            .iter()
            .map(|f| {
                f.iter()
                    .map(|p| [p[0] * ct + p[1] * st, -p[0] * st + p[1] * ct, p[2]])
                    .collect()
            })
            .collect();
        let mut d_attr = String::new();
        for f in &turned {
            // Facing the wall: every point well in front of the bulb.
            let r = f
                .iter()
                .map(|p| libm::hypot(p[0], p[1]))
                .fold(0.0, f64::max);
            if r <= 0.0 || f.iter().any(|p| p[1] < r * libm::sin(25f64.to_radians())) {
                continue;
            }
            for (i, p) in f.iter().enumerate() {
                let t = d / p[1];
                // As seen from the room, behind the lamp, facing the wall.
                let (x, y) = (-p[0] * t / 1_000.0, (p[2] - vb) * t / 1_000.0);
                let _ = write!(d_attr, "{}{x:.2},{y:.2} ", if i == 0 { "M" } else { "L" });
            }
            d_attr.push('Z');
        }
        if !d_attr.is_empty() {
            let _ = writeln!(
                out,
                "<clipPath id=\"wall\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"{w:.1}\"/></clipPath>\n<path d=\"{d_attr}\" fill=\"#f4d9a0\" clip-path=\"url(#wall)\"/>",
                -half,
                -half,
                w = 2.0 * half
            );
        }
        let _ = writeln!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"{:.0}\" fill=\"#8a8077\">Light on a wall {} mm away, seen from behind the lamp, bulb at the shade's middle: not a cut file</text>\n</svg>",
            -half + half * 0.05,
            half - half * 0.05,
            half * 0.04,
            mm(wall)
        );
        out
    }

    fn svg(&self, height: i32) -> String {
        use std::fmt::Write as _;
        let strokes = self.strokes();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in strokes
            .iter()
            .filter(|s| s.kind != StrokeKind::Cut)
            .flat_map(|s| &s.points)
        {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let m = 10.0;
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.1}mm\" height=\"{h:.1}mm\" viewBox=\"{:.2} {:.2} {w:.2} {h:.2}\" fill=\"none\" stroke-linecap=\"round\">\n<title>Lamp shade wrap preview (not a cut file)</title>\n",
            x0 - m,
            y0 - m,
            w = x1 - x0 + 2.0 * m,
            h = y1 - y0 + 2.0 * m + 8.0,
        );
        for kind in [
            StrokeKind::Hidden,
            StrokeKind::Edge,
            StrokeKind::Seam,
            StrokeKind::Cut,
        ] {
            let mut d = String::new();
            for st in strokes.iter().filter(|s| s.kind == kind) {
                for (i, (x, y)) in st.points.iter().enumerate() {
                    let _ = write!(d, "{}{x:.2},{y:.2} ", if i == 0 { "M" } else { "L" });
                }
                if st.closed {
                    d.push('Z');
                }
            }
            if d.is_empty() {
                continue;
            }
            let style = match kind {
                StrokeKind::Hidden => {
                    "stroke=\"#aaa\" stroke-width=\"0.5\" stroke-dasharray=\"2 1.5\""
                }
                StrokeKind::Edge => "stroke=\"#333\" stroke-width=\"0.5\"",
                StrokeKind::Seam => "stroke=\"#c80\" stroke-width=\"0.35\"",
                StrokeKind::Cut => "stroke=\"#222\" stroke-width=\"0.25\"",
            };
            let _ = writeln!(out, "<path d=\"{d}\" {style}/>");
        }
        let _ = writeln!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"4\" fill=\"#666\">Wrap preview, {} mm tall: not a cut file</text>\n</svg>",
            x0,
            y1 + m + 4.0,
            mm(height)
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    fn lamp() -> Lamp {
        Lamp {
            diameter: 200_000,
            top: None,
            sides: None,
            fold: 20_000,
            window: None,
            mount: Mount::Uno,
            height: 180_000,
            thickness: 3_000,
            link: 1_500,
            bulb: 60_000,
            socket_hole: None,
            stock: Stock::default(),
            fingers: false,
            sheet: (304_800, 304_800),
            kerf: (170, 170),
        }
    }

    #[test]
    fn panels_wrap_the_circumference_and_every_sheet_lints() {
        let m = make(&lamp()).unwrap();
        let names: Vec<&str> = m.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "01_lamp_panels.svg",
                "02_lamp_panels.svg",
                "03_lamp_panels.svg",
                "04_lamp_top-ring.svg",
                "05_lamp_bottom-ring.svg"
            ]
        );
        for (_, d) in &m.sheets {
            assert!(lint(&write(d)).is_empty(), "{:?}", lint(&write(d)));
        }
        // 3 panels round a 197 mm mid-plane: π · 197 ≈ 618.9 mm.
        assert!(
            m.lines[0].starts_with("3 panels of 206.3 × 180 mm"),
            "{}",
            m.lines[0]
        );
        // The panel's outline is its width plus a kerf.
        let w = |d: &Document| {
            let c = &d
                .paths
                .iter()
                .find(|p| p.op == Op::Release)
                .unwrap()
                .contours[0];
            let xs: Vec<i32> = c.vertices().map(|v| v.x).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        assert_eq!(w(&m.sheets[0].1), 206_298 + 170);
    }

    #[test]
    fn a_shade_too_close_to_its_bulb_is_refused() {
        let e = make(&Lamp {
            diameter: 150_000,
            bulb: 125_000,
            ..lamp()
        })
        .err()
        .unwrap();
        assert!(e.contains("at least 211 mm across"), "{e}");
        assert_eq!(bulb("A19"), Some(60_000));
        assert_eq!(bulb("72"), Some(72_000));
        assert_eq!(bulb("Z9"), None);
        // A 140 mm shade with a small bulb: allowed, with the tight-bend note.
        let small = make(&Lamp {
            diameter: 140_000,
            bulb: 30_000,
            ..lamp()
        })
        .unwrap();
        assert!(small.lines.iter().any(|l| l.contains("tight bend")));
    }

    #[test]
    fn a_frustum_unrolls_to_sectors_that_fit_and_lint() {
        let m = make(&Lamp {
            diameter: 260_000,
            top: Some(160_000),
            ..lamp()
        })
        .unwrap();
        let names: Vec<&str> = m.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names.last(), Some(&"05_lamp_bottom-ring.svg"));
        assert!(m.lines[0].contains("3 frustum panels"), "{}", m.lines[0]);
        // Slant √(180² + 50²) mm (mid-plane radii 78.5 and 128.5 mm).
        assert!(m.lines[0].contains("slant 186.8 mm"), "{}", m.lines[0]);
        for (_, d) in &m.sheets {
            let svg = ll_export::svg::write::write(d);
            assert!(ll_export::svg::lint::lint(&svg).is_empty());
            for p in &d.paths {
                for c in &p.contours {
                    for v in c.vertices() {
                        assert!(
                            (0..=d.width_um).contains(&v.x) && (0..=d.height_um).contains(&v.y)
                        );
                    }
                }
            }
        }
        // The narrow end sets the bulb's clearance: a 120 mm top is refused
        // for a G40 globe even though the 260 mm bottom would clear it.
        let e = make(&Lamp {
            diameter: 260_000,
            top: Some(120_000),
            bulb: 125_000,
            ..lamp()
        })
        .err()
        .unwrap();
        assert!(e.contains("narrower end"), "{e}");
    }

    #[test]
    fn a_hex_prism_folds_at_its_corners() {
        let l = Lamp {
            diameter: 220_000,
            sides: Some(6),
            ..lamp()
        };
        let p = Prism::new(&l, 6).unwrap();
        // Across the flats 220·cos 30° = 190.53 mm; at the ply's middle the
        // apothem is 93.76 mm, so a flat between 20 mm folds is
        // 2·73.76·tan 30° = 85.17 mm, a fold 20·π/3 = 20.94 mm.
        assert_eq!((p.a_out, p.flat, p.arc), (95_263, 85_174, 20_944));
        let m = make(&l).unwrap();
        assert!(
            m.lines[0].contains("3 panels for a 6-sided prism"),
            "{}",
            m.lines[0]
        );
        // Bulb clearance measured to the flats: 95.26 − 3 − 30 mm.
        assert!(
            m.lines[1].contains("62.3 mm from the wood"),
            "{}",
            m.lines[1]
        );
        let panels: usize = m
            .sheets
            .iter()
            .filter(|(n, _)| n.contains("panels"))
            .map(|(_, d)| {
                d.paths
                    .iter()
                    .find(|p| p.op == Op::Release)
                    .unwrap()
                    .contours
                    .len()
            })
            .sum();
        assert_eq!(panels, 3);
        for (_, d) in &m.sheets {
            let svg = ll_export::svg::write::write(d);
            assert!(ll_export::svg::lint::lint(&svg).is_empty());
        }
        // Too many sides for the size, and the option clashes.
        let e = make(&Lamp {
            diameter: 140_000,
            sides: Some(16),
            bulb: 30_000,
            ..lamp()
        })
        .err()
        .unwrap();
        assert!(e.contains("use fewer sides"), "{e}");
        assert!(
            make(&Lamp {
                top: Some(150_000),
                ..l
            })
            .is_err()
        );
    }

    #[test]
    fn a_prism_carries_windows_in_its_whole_flats() {
        // A 40 mm square window with a square island (dropped).
        let sq = |h: i32| vec![(-h, -h), (h, -h), (h, h), (-h, h)];
        let l = Lamp {
            diameter: 220_000,
            sides: Some(6),
            window: Some((vec![sq(20_000), sq(8_000)], 40_000)),
            ..lamp()
        };
        let m = make(&l).unwrap();
        assert!(
            m.lines[0].contains("a window in 3 of the 6 flats")
                && m.lines[0].contains("1 island dropped"),
            "{}",
            m.lines[0]
        );
        // Each panel sheet: two fold fields of slots plus one window, cut
        // smaller by half the inner kerf.
        let (_, d) = &m.sheets[0];
        let cut = &d.paths.iter().find(|p| p.op == Op::Cut).unwrap().contours;
        let big: Vec<_> = cut
            .iter()
            .filter(|c| {
                let xs: Vec<i32> = c.vertices().map(|p| p.x).collect();
                xs.iter().max().unwrap() - xs.iter().min().unwrap() > 30_000
            })
            .collect();
        assert_eq!(big.len(), 1);
        let too_big = make(&Lamp {
            window: Some((vec![sq(20_000)], 90_000)),
            ..l
        });
        assert!(too_big.err().unwrap().contains("doesn't fit a flat"));
    }

    #[test]
    fn a_pendant_carries_its_spider_on_the_top_ring() {
        // A frustum pendant, narrow end up.
        let m = make(&Lamp {
            diameter: 260_000,
            top: Some(180_000),
            mount: Mount::Pendant,
            ..lamp()
        })
        .unwrap();
        let names: Vec<&str> = m.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert!(
            names.ends_with(&["04_lamp_bottom-ring.svg", "05_lamp_top-ring.svg"]),
            "{names:?}"
        );
        // The spider ring (top) is the narrow end's size: 180 − 2·3 mm
        // plus the release kerf.
        let (_, top) = &m.sheets[4];
        let release = &top
            .paths
            .iter()
            .find(|p| p.op == Op::Release)
            .unwrap()
            .contours[0];
        let xs: Vec<i32> = release.vertices().map(|p| p.x).collect();
        let w = xs.iter().max().unwrap() - xs.iter().min().unwrap();
        assert!((w - 174_000).abs() <= 1_000, "{w}");
        assert!(m.lines.iter().any(|l| l.contains("pendant cord set")));
    }

    #[test]
    fn the_top_opening_is_reported_for_ventilation() {
        // 200 mm cylinder: the top ring's hole is 2·(97 − 10) = 174 mm.
        let m = make(&lamp()).unwrap();
        assert!(
            m.lines
                .iter()
                .any(|l| l.contains("Ventilation: the top opens 174 mm")),
            "{:?}",
            m.lines
        );
        // A pendant's spider windows: ro = 87, hub radius 25 mm, as a disc.
        let m = make(&Lamp {
            mount: Mount::Pendant,
            ..lamp()
        })
        .unwrap();
        let line = m
            .lines
            .iter()
            .find(|l| l.starts_with("Ventilation"))
            .unwrap();
        assert!(line.contains("spider's windows"), "{line}");
        assert!(!m.lines.iter().any(|l| l.starts_with("advisory: the top")));
    }

    #[test]
    fn the_wrap_preview_shows_the_assembled_shade() {
        for l in [
            lamp(),
            Lamp {
                top: Some(150_000),
                diameter: 260_000,
                ..lamp()
            },
            Lamp {
                sides: Some(6),
                diameter: 220_000,
                ..lamp()
            },
        ] {
            let m = make(&l).unwrap();
            let svg = &m.preview;
            assert!(svg.starts_with("<svg") && svg.contains("not a cut file"));
            // Two rims (one with a hidden back half), two sides, seams and cuts.
            assert!(svg.contains("stroke-dasharray"));
            // One path per kind: hidden, edges, seams, cuts.
            assert_eq!(svg.matches("<path").count(), 4);
            let n = |k: StrokeKind| m.drawn.iter().filter(|s| s.kind == k).count();
            // The top rim, the bottom's front half, two sides.
            assert!(n(StrokeKind::Edge) >= 4 && n(StrokeKind::Hidden) >= 1);
            assert!(n(StrokeKind::Cut) > 10 && n(StrokeKind::Seam) >= 1);
            // Some cuts face the viewer: the cut path is drawn.
            assert!(svg.contains("stroke=\"#222\""));
        }
        // A 200 mm cylinder is ≈ 197 mm across at the mid-surface: the view
        // box is that plus the margins.
        let svg = make(&lamp()).unwrap().preview;
        let w: f64 = svg
            .split("viewBox=\"")
            .nth(1)
            .unwrap()
            .split(' ')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        assert!((w - 217.0).abs() < 1.0, "{w}");
    }

    #[test]
    fn harp_and_puck_mounts() {
        assert_eq!(Mount::parse("puck:60"), Some(Mount::Puck(60_000)));
        assert_eq!(Mount::parse("puck"), Some(Mount::Puck(70_000)));
        assert_eq!(Mount::parse("socket"), None);
        // A harp: the spider on top, with the 7 mm stud hole.
        let m = make(&Lamp {
            mount: Mount::Harp,
            ..lamp()
        })
        .unwrap();
        let names: Vec<&str> = m.sheets.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names.last(), Some(&"05_lamp_top-ring.svg"));
        assert!(
            m.lines
                .iter()
                .any(|l| l.contains("1/4-27") && l.contains("harp about 170 mm (6.7 in")),
            "{:?}",
            m.lines
        );
        let (_, top) = m.sheets.last().unwrap();
        let cut = &top.paths.iter().find(|p| p.op == Op::Cut).unwrap().contours;
        // 3 windows and the stud hole (7 mm less the inner kerf).
        assert_eq!(cut.len(), 4);
        // A puck: 10 mm clearance instead of the bulb's 40, so a 120 mm
        // shade takes a 70 mm puck (inside radius 57 − 35 = 22 mm).
        let m = make(&Lamp {
            diameter: 120_000,
            mount: Mount::Puck(70_000),
            ..lamp()
        })
        .unwrap();
        assert!(
            m.lines[1].starts_with("Puck: 70 mm across, 22 mm"),
            "{}",
            m.lines[1]
        );
        assert!(m.lines.iter().any(|l| l.contains("Low-voltage")));
        assert!(m.lines.iter().any(|l| l.contains("solid disc")));
        let (_, bottom) = m.sheets.last().unwrap();
        let cut = &bottom
            .paths
            .iter()
            .find(|p| p.op == Op::Cut)
            .unwrap()
            .contours;
        assert_eq!(cut.len(), 1, "just the cable hole");
        let e = make(&Lamp {
            diameter: 90_000,
            mount: Mount::Puck(70_000),
            ..lamp()
        })
        .err()
        .unwrap();
        assert!(e.contains("puck"), "{e}");
    }

    #[test]
    fn flexure_stock_rules() {
        let oak = Stock {
            name: "Oak 3 mm".to_owned(),
            solid: true,
            brittle: true,
            diode: true,
            accepted: false,
        };
        let e = make(&Lamp {
            stock: oak.clone(),
            ..lamp()
        })
        .err()
        .unwrap();
        assert!(e.contains("Oak 3 mm cracks in a flexure"), "{e}");
        let m = make(&Lamp {
            stock: Stock {
                accepted: true,
                ..oak
            },
            link: 1_000,
            ..lamp()
        })
        .unwrap();
        let has = |s: &str| m.lines.iter().any(|l| l.contains(s));
        assert!(has("grain running along the panels") && has("A prism"));
        assert!(has("accepted the risk") && has("a 1 mm link on a diode"));
        // Ply on a diode at 1.5 mm: no stock notes.
        let m = make(&Lamp {
            stock: Stock {
                name: "Ply".to_owned(),
                diode: true,
                ..Stock::default()
            },
            ..lamp()
        })
        .unwrap();
        assert!(
            !m.lines
                .iter()
                .any(|l| l.starts_with("warning") || l.contains("solid wood"))
        );
    }

    #[test]
    fn finger_seams_interlock() {
        let m = make(&Lamp {
            fingers: true,
            ..lamp()
        })
        .unwrap();
        assert!(
            m.lines[0].contains("3 finger-jointed seams"),
            "{}",
            m.lines[0]
        );
        // The panel: 180 mm tall → 15 alternations; its right fingers
        // reach 4 mm past 206.3 mm, its left notches 4 mm in.
        let (_, d) = &m.sheets[0];
        let rel = &d
            .paths
            .iter()
            .find(|p| p.op == Op::Release)
            .unwrap()
            .contours[0];
        let xs: Vec<i32> = rel.vertices().map(|p| p.x).collect();
        let w = xs.iter().max().unwrap() - xs.iter().min().unwrap();
        assert!((w - (206_298 + FINGER)).abs() < 200, "{w}");
        // No seam strips on the ring sheet: just the ring.
        let (_, ring) = &m.sheets[m.sheets.len() - 2];
        let r = &ring
            .paths
            .iter()
            .find(|p| p.op == Op::Release)
            .unwrap()
            .contours;
        assert_eq!(r.len(), 1);
        for (_, d) in &m.sheets {
            assert!(ll_export::svg::lint::lint(&ll_export::svg::write::write(d)).is_empty());
        }
        assert!(
            make(&Lamp {
                fingers: true,
                sides: Some(6),
                diameter: 220_000,
                ..lamp()
            })
            .is_ok()
        );
        assert!(
            make(&Lamp {
                fingers: true,
                top: Some(150_000),
                ..lamp()
            })
            .is_err()
        );
    }

    /// The shade's material area, µm².
    fn area(m: &[Shape]) -> f64 {
        ll_core::ops::total_area2(m) as f64 / 2.0
    }

    #[test]
    fn the_shade_for_the_3d_view_is_its_panels_bent_and_its_rings() {
        let l = lamp();
        let m = make(&l).unwrap();
        let s = &m.shade;
        // 3 panels round the mid-surface radius (197 mm across): every
        // development corner lands on it.
        assert_eq!(s.panels.len(), 3);
        let Bend::Cylinder { r } = s.bend else {
            panic!("{:?}", s.bend)
        };
        assert!((r - 98_500.0).abs() < 50.0, "{r}");
        for (shape, turn) in &s.panels {
            assert!(turn.abs() < 1e-12);
            for p in shape.iter().flatten().flatten() {
                let q = s.bend.at(f64::from(p.x), f64::from(p.y), 0.0);
                assert!((libm::hypot(q[0], q[1]) - r).abs() < 1.0);
                assert!((0.0..=f64::from(l.height)).contains(&q[2]));
            }
        }
        // Each panel: its 206 × 180 mm less the hinge slots (0.4 mm wide).
        let full = 206_298.0 * 180_000.0;
        for (shape, _) in &s.panels {
            let a = area(shape);
            assert!(a < full && a > full * 0.85, "{a} of {full}");
        }
        // The strip closes: its two ends meet.
        let (a, b) = (
            s.bend.at(0.0, 0.0, 0.0),
            s.bend.at(3.0 * 206_298.0, 0.0, 0.0),
        );
        assert!(libm::hypot(a[0] - b[0], a[1] - b[1]) < 1.0);
        // Two rings: the open one at the top, flush; the spider (with its
        // socket hole) at the bottom, an uno mount's.
        assert_eq!(s.rings.len(), 2);
        assert!((s.rings[0].1 - 0.0).abs() < 1e-9);
        assert!((s.rings[1].1 - f64::from(l.height - l.thickness)).abs() < 1e-9);
        assert!(s.rings.iter().all(|r| area(&r.0) > 0.0));
        assert!(area(&s.rings[1].0) > area(&s.rings[0].0));
        // The bulb at the shade's middle.
        assert_eq!(s.light, (60_000.0, 90_000.0));
    }

    #[test]
    fn a_frustums_panels_bend_onto_the_cone_and_a_prisms_rings_sit_in_its_folds() {
        let l = Lamp {
            top: Some(160_000),
            ..lamp()
        };
        let m = make(&l).unwrap();
        let s = &m.shade;
        assert!(s.bend.radial());
        // Every point on the cone: its radius runs straight from the top's
        // (narrow) to the bottom's mid-surface radius.
        let (r_top, r_bot) = (80_000.0 - 3_000.0, 100_000.0 - 3_000.0);
        for (shape, turn) in &s.panels {
            for p in shape.iter().flatten().flatten() {
                let q = s.bend.at(f64::from(p.x), f64::from(p.y), *turn);
                let f = q[2] / f64::from(l.height);
                let want = r_top + (r_bot - r_top) * f;
                // The mid-surface sits half the ply out, measured square.
                let r = libm::hypot(q[0], q[1]);
                assert!((r - want - 1_500.0).abs() < 200.0, "{r} at {f}, {want}");
            }
        }
        // The panels go all the way round: turned evenly.
        let n = s.panels.len();
        assert!(n >= 2);
        let first = s.panels[0].0.iter().flatten().flatten().next().unwrap();
        let q0 = s
            .bend
            .at(f64::from(first.x), f64::from(first.y), s.panels[0].1);
        let qn = s
            .bend
            .at(f64::from(first.x), f64::from(first.y), s.panels[n - 1].1);
        assert!(libm::hypot(q0[0] - qn[0], q0[1] - qn[1]) > 1_000.0);
        // A hexagonal prism: the rings' corners turn half a side, onto the
        // folds.
        let p = make(&Lamp {
            sides: Some(6),
            diameter: 220_000,
            ..lamp()
        })
        .unwrap();
        assert!(matches!(p.shade.bend, Bend::Prism { n: 6, .. }));
        assert!((p.shade.rings[0].2 - core::f64::consts::PI / 6.0).abs() < 1e-12);
        // u = 0 is a flat's middle, facing the viewer (+z).
        let q = p.shade.bend.at(0.0, 0.0, 0.0);
        assert!(q[0].abs() < 1e-6 && q[1] > 0.0);
    }

    #[test]
    fn the_shade_in_3d_is_true_to_its_size_and_closed_round_the_bulb() {
        let m = make(&lamp()).unwrap();
        let d = m.shade.to_3d();
        // 3 panels, 2 rings, the bulb.
        let kinds: Vec<ShadeKind> = d.parts.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                ShadeKind::Panel,
                ShadeKind::Panel,
                ShadeKind::Panel,
                ShadeKind::Ring,
                ShadeKind::Ring,
                ShadeKind::Bulb
            ]
        );
        // The panels' outer faces 1.5 mm outside the 98.5 mm mid-surface,
        // from the bottom edge (y = 0) to the top (180 mm).
        for p in d.parts.iter().filter(|p| p.kind == ShadeKind::Panel) {
            let s = &d.slabs[p.slab];
            let outer = &s.vertices[..s.cap_n as usize];
            assert!(
                outer
                    .iter()
                    .all(|v| (libm::hypotf(v.p[0], v.p[2]) - 100.0).abs() < 0.01)
            );
            assert!(outer.iter().all(|v| (-0.01..=180.01).contains(&v.p[1])));
        }
        // The rings flat at the ends: the top one's top face at 180 mm.
        let top = &d.slabs[d.parts[3].slab];
        let ys: Vec<f32> = top.vertices.iter().map(|v| v.p[1]).collect();
        let hi = ys.iter().copied().fold(f32::MIN, f32::max);
        assert!((hi - 180.0).abs() < 0.01, "{hi}");
        // The bulb at the middle; the panels' inner face (the 200 mm shade
        // less the 3 mm ply) 97 mm from its centre at the nearest, level
        // with it.
        assert_eq!(d.light, ([0.0, 90.0, 0.0], 30.0));
        assert!((d.near - 97.0).abs() < 0.05, "{}", d.near);
        assert!((d.size.1 - 100.0).abs() < 0.1);
    }

    #[test]
    fn a_prism_with_windows_throws_their_light_on_the_wall() {
        let sq = |h: i32| vec![(-h, -h), (h, -h), (h, h), (-h, h)];
        let m = make(&Lamp {
            diameter: 220_000,
            sides: Some(6),
            window: Some((vec![sq(15_000)], 30_000)),
            ..lamp()
        })
        .unwrap();
        assert!(m.shadow.starts_with("<svg") && m.shadow.contains("not a cut file"));
        // Light shapes land on the wall: a filled path.
        assert!(m.shadow.contains("fill=\"#f4d9a0\""));
        // A 30 mm window ~95 mm from the bulb casts ~160 mm on a wall 500 mm
        // away: coordinates out to tens of mm.
        assert!(m.shadow.contains('M'));
    }
}
