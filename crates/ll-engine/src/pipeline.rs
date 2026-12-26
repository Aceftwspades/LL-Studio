//! The stage pipeline, M1 v1 (ARCHITECTURE §4): synchronous evaluation of a
//! piece through the cache. The coordinator and worker pools schedule the
//! same stage functions later; the keys, inputs and outputs here are final.
//!
//! Implemented stages: S1 ResolveProfiles, S3 Compose (bands → holes → hole
//! rule; S2 Arrange and S4 Clean arrive with the arrangement), S6 Construct
//! (spacers, labels, pins), S7 Finalize; at Full LOD the checks S5 Cover, S8
//! Reveal, S10b ValidateLayer and S11 Glue (glued pairs). S13 Export is
//! [`crate::export`].
//!
//! - **One struct per stage:** each stage function takes its `*In` struct, and
//!   its key is computed from that same struct, with upstream outputs written
//!   as their keys ([`Up`]). A stage can't read anything its key omits.
//! - **Order:** layer index grows toward the front. No layer's cut waits for
//!   another's, except that bars holding loose pieces and back textures keep
//!   behind the layer in front (S3). Checks that look through the stack read
//!   the layers in front: S5 their S7, S8 what the next one leaves open.
//! - Geometry is designed centred on (0, 0); export places it on the sheet.

use crate::cache::Cache;
use crate::key::{Lod, StageInputs, StageKey, stage_key};
use crate::places::{self, hang_hole, places};
use ll_core::compose::cut_holes;
use ll_core::flatten::{area2, flatten};
use ll_core::geom::{Contour, Point};
use ll_core::hold::Holding;
use ll_core::ops::{Bool, OpError, Shape, boolean, clip_lines, offset, tidied};
use ll_core::validate::{
    Finding, connectivity, glue_coverage, glue_zone, hidden, min_gap, min_width_grain, thin_bridges,
};
use ll_gen::family::{Ctx, Setting, holes_and_settings};
use ll_mesh::face::{Face, burnt};
use ll_mesh::{Mesh2D, triangulate};
use ll_model::canon::{Canon, CanonError, Encoder};
use ll_model::ids::{ElementPath, LayerId, PathSeg, StageId};
use ll_model::issue::{IssueCode, IssueId, Subject};
use ll_model::profiles::{AxisKerf, MaterialProfile};
use ll_model::project::{Assembly, Band, Outline, ParamKey, ParamValue, Piece};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Flattening tolerance at Full LOD, µm.
pub const TOL_FULL: i32 = 10;
/// Flattening tolerance at Coarse LOD (while dragging), µm.
pub const TOL_COARSE: i32 = 50;

/// Spacer disc diameter and inset from the outline's edge to its centre, µm
/// (the stack's defaults; spacer kits become configurable in M2a).
pub const SPACER: (i32, i32) = (8_000, 9_000);

const fn tol(lod: Lod) -> i32 {
    match lod {
        Lod::Coarse => TOL_COARSE,
        Lod::Full => TOL_FULL,
    }
}

/// Why a piece couldn't be evaluated at all (design problems are issues, not errors).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EvalError {
    /// Canonical encoding failed (a length or count out of range).
    #[error(transparent)]
    Canon(#[from] CanonError),
    /// Geometry left the working range.
    #[error(transparent)]
    Geometry(#[from] OpError),
    /// The piece has no layers.
    #[error("the piece has no layers")]
    NoLayers,
    /// A stage panicked (a bug; reported, never shown as a design issue).
    #[error("a pipeline stage failed unexpectedly")]
    Panicked,
    /// The job was cancelled before it started (a newer edit made it moot).
    #[error("cancelled")]
    Cancelled,
}

/// S1 output: what the rest of the pipeline needs from the profiles, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedSetup {
    /// Kerf for inner cuts (mean of top/bottom and x/y).
    pub kerf_inner: i32,
    /// Kerf for release cuts.
    pub kerf_release: i32,
    /// Kerf per axis (mean of top and bottom), for the anisotropic
    /// compensation at export: a diode's spot isn't round.
    pub kerf: Kerf,
    /// Minimum solid width w.
    pub min_width: i32,
    /// Minimum gap g.
    pub min_gap: i32,
    /// Stock thickness (spacer counts, cover depths).
    pub thickness: i32,
    /// Grain factor a, thousandths (1000 = no grain rule: ply).
    pub grain_milli: u32,
    /// The grain runs along the bed's X axis (left ↔ right).
    pub grain_along_x: bool,
}

/// Kerf per operation class and axis, µm (each the mean of top and bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kerf {
    /// Inner cuts: (across X, across Y).
    pub inner: (i32, i32),
    /// Release cuts: (across X, across Y).
    pub release: (i32, i32),
}

impl Kerf {
    /// The same kerf everywhere (tests, overrides).
    pub const fn uniform(k: i32) -> Self {
        Self {
            inner: (k, k),
            release: (k, k),
        }
    }
}

/// S1 inputs: the geometric fields of the material and stock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfilesIn {
    /// Kerf for inner cuts.
    pub inner: AxisKerf,
    /// Kerf for release cuts.
    pub release: AxisKerf,
    /// Minimum width.
    pub min_width: i32,
    /// Minimum gap.
    pub min_gap: i32,
    /// Measured stock thickness.
    pub thickness: i32,
    /// Grain factor a, thousandths.
    pub grain_milli: u32,
    /// The grain runs left ↔ right on the bed (the test cut's convention).
    pub grain_along_x: bool,
}

impl ProfilesIn {
    /// From a material profile and the measured stock thickness (µm).
    pub fn new(material: &MaterialProfile, thickness: i32) -> Self {
        Self {
            inner: material.kerf.inner,
            release: material.kerf.release,
            min_width: material.min_width.get(),
            min_gap: material.min_gap.get(),
            thickness,
            grain_milli: material.grain_factor_milli,
            grain_along_x: true,
        }
    }

    /// The kerf these profiles cut with.
    pub fn kerf(&self) -> Kerf {
        Kerf {
            inner: axis_kerf(&self.inner),
            release: axis_kerf(&self.release),
        }
    }

    /// Rules no looser than either: the larger minimum width and gap and
    /// grain factor (for a piece cut from more than one wood, so every
    /// layer is checked for its own wood or harder). Kerf and thickness
    /// stay `self`'s.
    pub fn strictest(&self, other: &Self) -> Self {
        Self {
            min_width: self.min_width.max(other.min_width),
            min_gap: self.min_gap.max(other.min_gap),
            grain_milli: self.grain_milli.max(other.grain_milli),
            ..*self
        }
    }
}

fn canon_axis(k: &AxisKerf, e: &mut Encoder) -> Result<(), CanonError> {
    for f in [k.x, k.y] {
        e.field(&f.top)?;
        e.field(&f.bottom)?;
    }
    Ok(())
}

impl Canon for ProfilesIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.framed(|e| canon_axis(&self.inner, e))?;
        e.framed(|e| canon_axis(&self.release, e))?;
        e.field(&self.min_width)?;
        e.field(&self.min_gap)?;
        e.field(&self.thickness)?;
        e.field(&self.grain_milli)?;
        e.field(&self.grain_along_x)
    }
}

impl StageInputs for ProfilesIn {
    const STAGE: StageId = StageId::ResolveProfiles;
}

/// What each layer of a piece is worked out for: what the wood it's cut
/// from asks for. For a piece of one wood that's its [`ProfilesIn`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profiles {
    /// The piece's own wood's; the kerf and the thickness are always these.
    pub own: ProfilesIn,
    /// Those of the layers that are cut from another.
    pub of_layer: BTreeMap<LayerId, ProfilesIn>,
}

impl Profiles {
    /// What `layer` is worked out for.
    pub fn of(&self, layer: LayerId) -> &ProfilesIn {
        self.of_layer.get(&layer).unwrap_or(&self.own)
    }
}

impl From<ProfilesIn> for Profiles {
    fn from(own: ProfilesIn) -> Self {
        Self {
            own,
            of_layer: BTreeMap::new(),
        }
    }
}

impl From<&ProfilesIn> for Profiles {
    fn from(own: &ProfilesIn) -> Self {
        (*own).into()
    }
}

impl From<&Self> for Profiles {
    fn from(all: &Self) -> Self {
        all.clone()
    }
}

fn mean_kerf(k: &AxisKerf) -> i32 {
    let sum = i64::from(k.x.top.get())
        + i64::from(k.x.bottom.get())
        + i64::from(k.y.top.get())
        + i64::from(k.y.bottom.get());
    // The mean of four i32 values fits in i32.
    i32::try_from(sum / 4).unwrap_or(i32::MAX)
}

fn axis_kerf(k: &AxisKerf) -> (i32, i32) {
    let m = |f: &ll_model::profiles::FaceKerf| {
        i32::try_from((i64::from(f.top.get()) + i64::from(f.bottom.get())) / 2).unwrap_or(i32::MAX)
    };
    (m(&k.x), m(&k.y))
}

fn resolve_profiles(i: &ProfilesIn) -> ResolvedSetup {
    ResolvedSetup {
        kerf_inner: mean_kerf(&i.inner),
        kerf_release: mean_kerf(&i.release),
        kerf: Kerf {
            inner: axis_kerf(&i.inner),
            release: axis_kerf(&i.release),
        },
        min_width: i.min_width,
        min_gap: i.min_gap,
        thickness: i.thickness,
        grain_milli: i.grain_milli,
        grain_along_x: i.grain_along_x,
    }
}

/// S3 output: one layer's composed material.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerGeom {
    /// Material shapes (outer contour + holes each).
    pub material: Vec<Shape>,
    /// Holes the hole rule left solid (a point on each; Info).
    pub filled: Vec<Point>,
    /// Bands that couldn't be generated, in plain words (Hard).
    pub failures: Vec<String>,
    /// Lines the bands score on the face rather than cut (a family's
    /// engraved curve), at design size.
    pub score: Vec<Contour>,
    /// Areas the bands engrave on the face (engrave textures), kept 0.5 mm
    /// clear of every cut edge and off wood the layer in front hides.
    pub engrave: Vec<Shape>,
    /// What each band's family read as it drew it, for an editor: the
    /// layer's bands in order. Nothing cut depends on it.
    pub read: Vec<BandRead>,
}

/// The settings a band's family read ([`ll_gen::family::settings`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BandRead {
    /// The band.
    pub band: ll_model::ids::BandId,
    /// Its family then.
    pub family: String,
    /// Each setting with the value in use and its limits; none for a band
    /// that's drawn another way (a window, an imported layer).
    pub settings: Vec<ll_gen::family::Setting>,
}

/// S6 output: what the piece is built with that goes on one layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Construction {
    /// Spacer centres (design coordinates); scored as locators on this layer.
    pub spacers: Vec<Point>,
    /// The layer number's strokes (open score lines).
    pub labels: Vec<Contour>,
    /// The number's box: its least and its greatest corner.
    pub label_box: Option<(Point, Point)>,
    /// Registration pin hole centres.
    pub pins: Vec<Point>,
}

/// S7 output: M_i, the written geometry (before kerf, which is per op at export).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Material.
    pub material: Vec<Shape>,
    /// Score lines on the top face (spacer locators).
    pub score: Vec<Contour>,
    /// Areas engraved on the top face (filled; engrave textures).
    pub engrave: Vec<Shape>,
}

/// S11 output for a glued pair (layer i and the layer glued on it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlueGeom {
    /// G_i: where glue goes on layer i's top face.
    pub zone: Vec<Shape>,
    /// Coverage findings, about the layer glued on top (i + 1).
    pub findings: Vec<Finding>,
}

/// Every stage output, as the cache stores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    /// S1.
    Setup(ResolvedSetup),
    /// S3.
    Layer(LayerGeom),
    /// S6.
    Construct(Construction),
    /// S7.
    Written(Written),
    /// S8.
    Reveal(Reveal),
    /// S5 and S10b.
    Findings(Vec<Finding>),
    /// S11.
    Glue(GlueGeom),
    /// S14.
    Face(Face),
}

fn shape_bytes(shapes: &[Shape]) -> u64 {
    let points: usize = shapes.iter().flatten().map(Vec::len).sum();
    u64::try_from(points * 8 + shapes.len() * 24).unwrap_or(u64::MAX)
}

impl Output {
    /// Bytes owned, for the cache's byte budget (an estimate: points × 8).
    pub fn bytes(&self) -> u64 {
        64 + match self {
            Output::Setup(_) => 0,
            Output::Layer(l) => shape_bytes(&l.material) + shape_bytes(&l.engrave),
            Output::Construct(c) => u64::try_from(c.spacers.len() * 8).unwrap_or(0),
            Output::Written(w) => {
                shape_bytes(&w.material)
                    + shape_bytes(&w.engrave)
                    + u64::try_from(w.score.iter().map(|c| c.segs.len() * 32).sum::<usize>())
                        .unwrap_or(0)
            }
            Output::Findings(f) => u64::try_from(f.len() * 32).unwrap_or(0),
            Output::Glue(g) => shape_bytes(&g.zone),
            Output::Reveal(r) => shape_bytes(&r.open),
            Output::Face(f) => f.bytes(),
        }
    }
}

/// An upstream output inside an `*In` struct: the stage reads the value, the
/// key encodes only the upstream key.
#[derive(Clone, Debug)]
pub struct Up {
    /// The upstream key.
    pub key: StageKey,
    /// The upstream value.
    pub value: Arc<Output>,
}

impl Canon for Up {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.key)
    }
}

impl Up {
    fn setup(&self) -> ResolvedSetup {
        match &*self.value {
            Output::Setup(s) => *s,
            _ => unreachable_output(),
        }
    }
    /// The S3 output (panics on a wiring bug).
    pub fn layer(&self) -> &LayerGeom {
        match &*self.value {
            Output::Layer(l) => l,
            _ => unreachable_output(),
        }
    }
    fn construct(&self) -> &Construction {
        match &*self.value {
            Output::Construct(c) => c,
            _ => unreachable_output(),
        }
    }
    fn findings(&self) -> &[Finding] {
        match &*self.value {
            Output::Findings(f) => f,
            _ => unreachable_output(),
        }
    }
    fn revealed(&self) -> &Reveal {
        match &*self.value {
            Output::Reveal(r) => r,
            _ => unreachable_output(),
        }
    }
    /// The S14 output (panics on a wiring bug).
    pub fn face(&self) -> &Face {
        match &*self.value {
            Output::Face(f) => f,
            _ => unreachable_output(),
        }
    }
    /// The layer's wood in the S14 output (panics on a wiring bug).
    pub fn mesh(&self) -> &Mesh2D {
        &self.face().wood
    }

    /// The S11 output (panics on a wiring bug).
    pub fn glue(&self) -> &GlueGeom {
        match &*self.value {
            Output::Glue(g) => g,
            _ => unreachable_output(),
        }
    }

    /// The S7 output (panics on a wiring bug).
    pub fn written(&self) -> &Written {
        match &*self.value {
            Output::Written(w) => w,
            _ => unreachable_output(),
        }
    }
}

/// Upstream outputs are wired by this module only, so a wrong variant is a
/// programming error in the wiring.
#[expect(
    clippy::panic,
    reason = "stage wiring invariant; caught by the coordinator's catch_unwind"
)]
fn unreachable_output() -> ! {
    panic!("stage wiring bug: upstream output of the wrong kind")
}

/// S3 inputs.
pub struct ComposeIn {
    /// S1.
    pub setup: Up,
    /// The piece outline.
    pub outline: Outline,
    /// This layer's bands, outermost first.
    pub bands: Vec<Arc<Band>>,
    /// S3 of the layer in front, for a layer whose bands bridge loose
    /// pieces ([`ll_gen::family::BRIDGED`]): their bars hide behind its
    /// wood where they can.
    pub front: Option<Up>,
}

impl Canon for ComposeIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.setup)?;
        e.field(&self.outline)?;
        e.u32(Encoder::len_u32(self.bands.len())?);
        self.bands.iter().try_for_each(|b| e.field(&**b))?;
        // Written only when present, so other layers' keys don't change.
        if let Some(f) = &self.front {
            e.tag(2);
            e.field(f)?;
        }
        Ok(())
    }
}

/// Whether a layer reads the layer in front's S3 (its bridges hide behind
/// that wood): it has bands that bridge loose pieces
/// ([`ll_gen::family::BRIDGED`]), and isn't a step of a nested tunnel. A
/// tunnel's step has one band the same as the front's but for the setting
/// that opens the front wider (a shape's level higher, a ripple's lower, or
/// more of the window opened): its holes lie inside the front's, so the
/// front's wood never covers them and waiting for it would only slow the
/// layers down.
fn reads_front(bands: &[Arc<Band>], front: &[Arc<Band>]) -> bool {
    // An engrave texture is kept to what the layer in front leaves in view.
    if bands.iter().any(|b| b.family == "texture") {
        return true;
    }
    if bands.iter().any(|b| ll_model::imported::bridged(b)) {
        return true;
    }
    if !bands
        .iter()
        .any(|b| ll_gen::family::BRIDGED.contains(&b.family.as_str()))
    {
        return false;
    }
    let ([b], [f]) = (bands, front) else {
        return true;
    };
    let steps: &[&str] = match b.family.as_str() {
        "shape" => &["level"],
        "interference" => &["level", "open"],
        _ => return true,
    };
    let without = |x: &Band| {
        let mut p = x.params.clone();
        p.retain(|k, _| !steps.contains(&k.0.as_str()));
        p
    };
    if b.family != f.family || without(b) != without(f) {
        return true;
    }
    let at = |x: &Band, key: &str| {
        let key = ll_model::project::ParamKey(key.to_owned());
        match x.params.get(&key) {
            Some(ll_model::project::ParamValue::Int(v)) => *v,
            Some(ll_model::project::ParamValue::Len(v)) => i64::from(v.get()),
            _ => 0,
        }
    };
    match (at(b, "open"), at(f, "open")) {
        (0, 0) if b.family == "shape" => at(f, "level") < at(b, "level"),
        (0, 0) => at(f, "level") > at(b, "level"),
        // One cut at a level and one by its share: which is wider?
        (0, _) | (_, 0) => true,
        (behind, front) => front < behind,
    }
}

impl StageInputs for ComposeIn {
    const STAGE: StageId = StageId::Compose;
}

/// The outline as a contour (clockwise on screen, like every outline).
pub fn outline_contour(outline: &Outline) -> Option<Contour> {
    let diameter = match outline {
        Outline::Circle { diameter } => *diameter,
        Outline::RoundedRect { w, h, r, .. } => {
            return Some(rounded_rect(w.get(), h.get(), r.get()));
        }
        Outline::Silhouette { points, .. } => return silhouette_contour(points),
    };
    let r = diameter.get() / 2;
    let arc = |to| ll_core::geom::Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: true,
    };
    Some(Contour {
        start: Point::new(r, 0),
        segs: vec![arc(Point::new(-r, 0)), arc(Point::new(r, 0))],
        closed: true,
    })
}

/// A silhouette's polygon as a contour, oriented like every outline
/// (clockwise on screen: the same sign as the circle's).
fn silhouette_contour(points: &[(i32, i32)]) -> Option<Contour> {
    if points.len() < 3 {
        return None;
    }
    let mut pts: Vec<Point> = points.iter().map(|&(x, y)| Point::new(x, y)).collect();
    let reference = flatten(&rounded_rect(2_000, 2_000, 0), TOL_FULL);
    if (area2(&pts) < 0) != (area2(&reference) < 0) {
        pts.reverse();
    }
    let segs = pts[1..]
        .iter()
        .chain(std::iter::once(&pts[0]))
        .map(|&to| ll_core::geom::Seg::Line { to })
        .collect();
    Some(Contour {
        start: pts[0],
        segs,
        closed: true,
    })
}

/// The silhouette inset by `by` µm, as one polygon (the largest piece).
pub(crate) fn silhouette_inset(outline: &Outline, by: i32) -> Option<Vec<Point>> {
    let c = outline_contour(outline)?;
    let mut ring = flatten(&c, TOL_FULL);
    if area2(&ring) < 0 {
        ring.reverse();
    }
    ll_core::ops::offset(&[vec![ring]], -by, TOL_FULL)
        .ok()?
        .into_iter()
        .filter_map(|s| s.into_iter().next())
        .max_by_key(|r| area2(r).abs())
}

/// The vertex of `ring` furthest along direction `d`.
pub(crate) fn extreme(ring: &[Point], d: (i64, i64)) -> Option<Point> {
    ring.iter()
        .copied()
        .max_by_key(|p| i64::from(p.x) * d.0 + i64::from(p.y) * d.1)
}

/// A `w` × `h` rectangle with corner radius `r`, centred on the origin,
/// clockwise on screen (y down): right edge → bottom → left → top.
fn rounded_rect(w: i32, h: i32, r: i32) -> Contour {
    use ll_core::geom::Seg;
    let r = r.clamp(0, w.min(h) / 2);
    let (x, y) = (w / 2, h / 2);
    let line = |to| Seg::Line { to };
    let arc = |to| Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: true,
    };
    let mut segs = Vec::new();
    let corner = |a: Point, b: Point, segs: &mut Vec<Seg>| {
        segs.push(line(a));
        if r > 0 {
            segs.push(arc(b));
        }
    };
    corner(Point::new(x, y - r), Point::new(x - r, y), &mut segs);
    corner(Point::new(-x + r, y), Point::new(-x, y - r), &mut segs);
    corner(Point::new(-x, -y + r), Point::new(-x + r, -y), &mut segs);
    corner(Point::new(x - r, -y), Point::new(x, -y + r), &mut segs);
    segs.push(line(Point::new(x, 0)));
    // Drop zero-length lines (r = h/2 or w/2).
    let mut cur = Point::new(x, 0);
    segs.retain(|s| {
        let keep = s.to() != cur;
        if keep {
            cur = s.to();
        }
        keep
    });
    Contour {
        start: Point::new(x, 0),
        segs,
        closed: true,
    }
}

/// Hang hole diameter for rectangular outlines, µm.
pub const RECT_HANG_HOLE: i32 = 4_000;

/// A rectangle's hang hole (counter-clockwise), centred `SPACER.1` below the
/// top edge of an outline `h` µm tall.
fn rect_hang_hole(h: i32) -> Contour {
    disc(Point::new(0, -(h / 2 - SPACER.1)), RECT_HANG_HOLE / 2)
}

/// The holes of a `dots` band on a piece that isn't round, from its
/// `settings`: along the rim ([`places::rim_dots`]).
fn rim_dots(outline: &Outline, settings: &[ll_gen::family::Setting]) -> Vec<Contour> {
    use ll_model::project::ParamValue;
    let number = |key: &str| {
        let s = settings.iter().find(|s| s.key.0 == key)?;
        match s.value {
            ParamValue::Len(v) => Some(v.get()),
            ParamValue::Int(v) => i32::try_from(v).ok(),
            _ => None,
        }
    };
    let (Some(inset), Some(dot), Some(count)) = (number("inset"), number("dot"), number("count"))
    else {
        return Vec::new();
    };
    places::rim_dots(outline, inset, dot, u32::try_from(count).unwrap_or(0))
        .into_iter()
        .map(|c| disc(c, dot / 2))
        .collect()
}

/// What one band puts in a layer whose pattern runs to its frame.
enum Fill {
    /// The family's holes.
    Lace(Vec<Shape>),
    /// Holes in the frame, cut as they are.
    Rim(Vec<Shape>),
    /// The region left fully open (a window onto the layers behind).
    Window,
    /// The region left solid.
    Solid,
}

/// One band of such a layer: what it fills, and where (`None`: the
/// base pattern, everywhere this layer's tagged regions aren't), with the
/// lines and areas it marks on the wood there.
struct BandFill {
    region: Option<String>,
    fill: Fill,
    score: Vec<Contour>,
    engrave: Vec<Shape>,
}

/// Clips `holes` to `area`. Holes inside it stay as they are. A hole its
/// edge cuts is cleaned up like any arrangement cell: grown back to its
/// cell (by wall/2), clipped to the area grown the same, and opened again,
/// so a clipped tip or sliver is never narrower than g, a split leaves no
/// thin wall, and a piece too small to cut stays solid. A hole that wraps
/// round walls of its own (a maze's passages) can't be grown without losing
/// them, so it's clipped and rounded as it is. Returns the holes and the
/// solid points.
fn clip_to(
    holes: &[Shape],
    area: &[Shape],
    wall: i32,
    setup: ResolvedSetup,
    t: i32,
) -> Result<(Vec<Shape>, Vec<Point>), EvalError> {
    let g = setup.min_gap;
    let off = |s: &[Shape], by: i32| ll_core::ops::offset(s, by, t);
    let mut solid = Vec::new();
    let grown_area = off(area, wall / 2)?;
    let mut opened: Vec<Shape> = Vec::new();
    let mut faces: Vec<ll_core::arrange::faces::Face> = Vec::new();
    let mut walled: Vec<ll_core::arrange::faces::Face> = Vec::new();
    let face = |mut c: Shape| {
        let outer = c.first()?.clone();
        Some(ll_core::arrange::faces::Face {
            outer,
            holes: c.drain(1..).collect(),
        })
    };
    for h in boolean(holes, &[], Bool::Union)? {
        let one = std::slice::from_ref(&h);
        if boolean(one, area, Bool::Difference)?.is_empty() {
            opened.push(h);
            continue;
        }
        if has_own_walls(one, wall, t)? {
            walled.extend(
                boolean(one, area, Bool::Intersect)?
                    .into_iter()
                    .filter_map(face),
            );
        } else {
            let cells = boolean(&off(one, wall / 2)?, &grown_area, Bool::Intersect)?;
            faces.extend(cells.into_iter().filter_map(face));
        }
    }
    // All at once, so two clipped cells can't end up closer than a wall.
    let mut res = ll_core::arrange::open_faces(&faces, wall, g / 2, g, ll_gen::web::HOLE_MIN, t)?;
    solid.extend(res.solid);
    // Guard: a reopened hole stays inside its cell less half a wall. The
    // offsets can, rarely, leave a lobe outside it (a cloud's frame cutting
    // a rosette ring); such a hole stays solid, like any cell that can't be
    // opened cleanly.
    if !res.holes.is_empty() {
        let shapes: Vec<Shape> = faces
            .iter()
            .map(ll_core::arrange::faces::Face::shape)
            .collect();
        let bound = off(&shapes, -(wall / 2 - 2 * t))?;
        let mut inside = Vec::with_capacity(res.holes.len());
        for h in std::mem::take(&mut res.holes) {
            let out = boolean(std::slice::from_ref(&h), &bound, Bool::Difference)?;
            if ll_core::ops::total_area2(&out) / 2 > i64::from(t) * i64::from(t) * 100 {
                if let Some(p) = h.first().and_then(|r| r.first()) {
                    solid.push(*p);
                }
            } else {
                inside.push(h);
            }
        }
        res.holes = inside;
    }
    // The holes with walls of their own, only rounded: what's left of the
    // walls still meets the frame. Rounding can part a passage at a narrow
    // place, with next to no wall between the two halves: the smaller half
    // stays solid.
    let mut cut = ll_core::arrange::open_faces(&walled, 0, g / 2, g, ll_gen::web::HOLE_MIN, t)?;
    solid.extend(cut.solid);
    cut.holes
        .sort_by_key(|h| std::cmp::Reverse(ll_core::ops::total_area2(std::slice::from_ref(h))));
    let mut near: Vec<Shape> = Vec::new();
    for h in cut.holes {
        let grown = off(std::slice::from_ref(&h), setup.min_width / 2 - 2 * t)?;
        if boolean(&grown, &near, Bool::Intersect)?.is_empty() {
            near.extend(grown);
            res.holes.push(h);
        } else if let Some(p) = h.first().and_then(|r| r.first()) {
            solid.push(*p);
        }
    }
    // A reopened piece closer than the minimum width to a hole kept as it
    // was (a sliver of a cell cut where it meets its neighbour) stays solid.
    let kept = off(&opened, setup.min_width / 2)?;
    for h in res.holes {
        let one = std::slice::from_ref(&h);
        let grown = off(one, setup.min_width / 2)?;
        if boolean(&grown, &kept, Bool::Intersect)?.is_empty() {
            opened.push(h);
        } else if let Some(p) = h.first().and_then(|r| r.first()) {
            solid.push(*p);
        }
    }
    Ok((opened, solid))
}

/// Whether hole `one` wraps round walls no wider than `wall`: grown by half
/// a wall, it swallows them, and shrinking it back doesn't bring them back. A
/// thin tip of wood reaching into a hole goes too, but that's less than half
/// a wall's square, and unlike a short bar it holds nothing: with the bar
/// gone, what hung from it is an island.
///
/// It's grown a hair more than half a wall: of a bar just a wall wide,
/// growing by half would leave a crack a µm or two across, enough to bring
/// the bar back here but not to come through the clipping.
fn has_own_walls(one: &[Shape], wall: i32, t: i32) -> Result<bool, EvalError> {
    let by = wall / 2 + 2 * t;
    let closed = ll_core::ops::offset(&ll_core::ops::offset(one, by, t)?, -by, t)?;
    let speck = i64::from(wall) * i64::from(wall);
    let islands = |s: &[Shape]| {
        let inner = s.iter().flat_map(|s| s.iter().skip(1));
        inner.filter(|r| area2(r).abs() / 2 >= speck).count()
    };
    if islands(&closed) > islands(one) {
        return Ok(true);
    }
    let lost = boolean(&closed, one, Bool::Difference)?;
    let thick = ll_core::ops::offset(&lost, -(wall / 4), t)?;
    let least = i64::from(wall) * i64::from(wall) / 2;
    Ok(ll_core::ops::total_area2(&thick) / 2 > least)
}

/// Compose for a pattern that runs to a solid frame, in a silhouette (PLAN
/// §8) or a rectangle: each band's holes (drawn in a circle covering the
/// shape) clipped to its area inside the frame, and a hang hole at the top of
/// the shape inside the frame. The lines a band scores and the areas it
/// engraves are clipped the same.
///
/// - **Base bands** (no region) fill the frame's inside, except the regions
///   this layer's other bands are tagged with (grown by half a wall).
/// - **Region bands** fill their region (shrunk by half a wall), so a full
///   wall always separates two areas. A `window` band leaves its region
///   open (to see a deeper layer's lace), a `solid` one leaves it whole
///   (with no region: a plain layer).
#[expect(
    clippy::too_many_arguments,
    reason = "one call site, all of compose's state"
)]
fn compose_framed(
    outline: &Contour,
    bands: Vec<BandFill>,
    mut solid: Vec<Point>,
    mut failures: Vec<String>,
    frame: i32,
    o: &Outline,
    lod: Lod,
    setup: ResolvedSetup,
    cover: Option<&[Shape]>,
) -> Result<LayerGeom, EvalError> {
    let t = tol(lod);
    let g = setup.min_gap;
    let mut ring = flatten(outline, t);
    if area2(&ring) < 0 {
        ring.reverse();
    }
    // Close the shape by g/2 so no notch in it (a heart's cleft) is
    // narrower than the minimum gap, and open it by w/2 so no point of it
    // (a star's tip) is thinner than the minimum width. (A rectangle has
    // neither.)
    let close = g / 2 + 2 * t;
    let open = setup.min_width / 2 + 2 * t;
    let off = |s: &[Shape], by: i32| ll_core::ops::offset(s, by, t);
    let mut body = vec![vec![ring]];
    if matches!(o, Outline::Silhouette { .. }) {
        for by in [close, -close, -open, open] {
            body = off(&body, by)?;
        }
    }
    let wall = ll_gen::recipe::Wood::of(setup.min_width, g, setup.grain_milli).wall;
    // Hang hole: a wall inside the top of the shape, above its middle
    // (deeper if the frame allows), with the pattern kept a wall away from
    // it.
    let hang = hang_hole(o, (frame / 2).max(RECT_HANG_HOLE / 2 + wall));
    let ring_of = |c: &Contour| {
        let mut p = flatten(c, t);
        if area2(&p) < 0 {
            p.reverse();
        }
        vec![p]
    };
    // The pattern's area, closed by a wall so the frame never pokes into
    // the pattern with a point thinner than a wall (a star's inner corners).
    let fillet = wall / 2 + 2 * t;
    let mut inner = off(&off(&off(&body, -frame)?, fillet)?, -fillet)?;
    if let Some(c) = hang {
        let keep_out = ring_of(&disc(c, RECT_HANG_HOLE / 2 + wall));
        inner = boolean(&inner, &[keep_out], Bool::Difference)?;
    }
    // The regions this layer's bands are tagged with, as shapes.
    let all_regions: &[ll_model::project::Region] = match o {
        Outline::Silhouette { regions, .. } => regions,
        _ => &[],
    };
    let region = |name: &str| -> Result<Vec<Shape>, EvalError> {
        let polys: Vec<Shape> = all_regions
            .iter()
            .filter(|(id, _)| id == name)
            .map(|(_, pts)| {
                let mut p: Vec<Point> = pts.iter().map(|&(x, y)| Point::new(x, y)).collect();
                if area2(&p) < 0 {
                    p.reverse();
                }
                vec![p]
            })
            .collect();
        Ok(boolean(&polys, &[], Bool::Union)?)
    };
    let mut tagged: Vec<String> = Vec::new();
    for b in &bands {
        if let Some(r) = &b.region
            && !tagged.contains(r)
        {
            tagged.push(r.clone());
        }
    }
    let mut taken: Vec<Shape> = Vec::new();
    for r in &tagged {
        let shape = region(r)?;
        if shape.is_empty() {
            failures.push(format!("the shape has no region `{r}`"));
        }
        taken.extend(off(&shape, wall / 2)?);
    }
    let base = if taken.is_empty() {
        inner.clone()
    } else {
        boolean(&inner, &taken, Bool::Difference)?
    };
    // Lace bands on the same area are clipped together, so their holes
    // keep a full wall between them.
    let mut merged: Vec<BandFill> = Vec::new();
    for b in bands {
        if let Fill::Lace(h) = &b.fill
            && let Some(m) = merged
                .iter_mut()
                .find(|m| m.region == b.region && matches!(m.fill, Fill::Lace(_)))
            && let Fill::Lace(into) = &mut m.fill
        {
            into.extend(h.iter().cloned());
            m.score.extend(b.score);
            m.engrave.extend(b.engrave);
            continue;
        }
        merged.push(b);
    }
    let rmin = g / 2 + 2 * t;
    let mut opened: Vec<Shape> = Vec::new();
    let mut rim: Vec<Shape> = hang
        .map(|c| ring_of(&disc(c, RECT_HANG_HOLE / 2)))
        .into_iter()
        .collect();
    let mut lines: Vec<Vec<Point>> = Vec::new();
    let mut engrave: Vec<Shape> = Vec::new();
    // Overlapping regions: a later one wins over an earlier (an eye over a
    // head), so a region's area leaves out the later ones, grown by half a
    // wall. Windows don't leave out later windows: nested windows open as
    // one, with no loose ring between them.
    let kinds: Vec<(Option<String>, bool)> = merged
        .iter()
        .map(|b| (b.region.clone(), matches!(b.fill, Fill::Window)))
        .collect();
    for (k, b) in merged.into_iter().enumerate() {
        let area = match &b.region {
            None => base.clone(),
            Some(r) => {
                let mut a = boolean(&inner, &off(&region(r)?, -(wall / 2))?, Bool::Intersect)?;
                let window = matches!(b.fill, Fill::Window);
                for (later, later_window) in &kinds[k + 1..] {
                    if let Some(l) = later
                        && l != r
                        && !(window && *later_window)
                    {
                        a = boolean(&a, &off(&region(l)?, wall / 2)?, Bool::Difference)?;
                    }
                }
                a
            }
        };
        if area.is_empty() {
            continue;
        }
        if !b.score.is_empty() {
            let drawn: Vec<Vec<Point>> = b.score.iter().map(|c| polyline(c, t)).collect();
            lines.extend(clip_lines(&drawn, &area)?);
        }
        // A texture covers the frame too, as on a round piece's rim.
        engrave.extend(if b.region.is_some() {
            boolean(&b.engrave, &area, Bool::Intersect)?
        } else {
            b.engrave
        });
        match b.fill {
            Fill::Lace(holes) => {
                let (h, sol) = clip_to(&holes, &area, wall, setup, t)?;
                opened.extend(h);
                solid.extend(sol);
            }
            // Rounded by g/2 so no corner of the window is a narrow gap.
            Fill::Window => opened.extend(off(&off(&area, -rmin)?, rmin)?),
            Fill::Rim(holes) => rim.extend(holes),
            Fill::Solid => {}
        }
    }
    let mut material = boolean(&body, &opened, Bool::Difference)?;
    if !rim.is_empty() {
        material = boolean(&material, &rim, Bool::Difference)?;
    }
    // Only on wood that's left; what's too short to see goes.
    let score = clip_lines(&lines, &material)?
        .iter()
        .filter(|l| length(l) >= SCORE_LEAST)
        .filter_map(|l| open_contour(l))
        .collect();
    Ok(LayerGeom {
        engrave: engraved(engrave, &material, cover, t)?,
        material,
        filled: solid,
        failures,
        score,
        read: Vec::new(),
    })
}

/// The shortest scored line kept where a drawn shape cuts a pattern's lines
/// off, µm.
const SCORE_LEAST: f64 = 1_000.0;

/// `c` as points, a closed one ending where it begins.
fn polyline(c: &Contour, t: i32) -> Vec<Point> {
    let mut line = flatten(c, t);
    if c.closed
        && let Some(&first) = line.first()
    {
        line.push(first);
    }
    line
}

/// How long the line through `points` is, µm.
fn length(points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|w| libm::hypot(f64::from(w[1].x - w[0].x), f64::from(w[1].y - w[0].y)))
        .sum()
}

/// The open line through `points`.
fn open_contour(points: &[Point]) -> Option<Contour> {
    let (&start, rest) = points.split_first()?;
    Some(Contour {
        start,
        segs: rest
            .iter()
            .map(|&to| ll_core::geom::Seg::Line { to })
            .collect(),
        closed: false,
    })
}

/// The part of `engrave` that's on the wood only, 0.5 mm clear of every cut
/// edge (a burn at the edge chars it), and not where the layer in front
/// (`cover`) hides it.
fn engraved(
    engrave: Vec<Shape>,
    material: &[Shape],
    cover: Option<&[Shape]>,
    t: i32,
) -> Result<Vec<Shape>, EvalError> {
    if engrave.is_empty() {
        return Ok(engrave);
    }
    let inset = offset(material, -ENGRAVE_CLEAR, t)?;
    let on_wood = boolean(&engrave, &inset, Bool::Intersect)?;
    Ok(match cover {
        Some(front) => boolean(&on_wood, front, Bool::Difference)?,
        None => on_wood,
    })
}

fn compose(i: &ComposeIn, lod: Lod) -> Result<LayerGeom, EvalError> {
    let setup = i.setup.setup();
    let mut failures = Vec::new();
    let Some(outline) = outline_contour(&i.outline) else {
        return Ok(LayerGeom {
            material: Vec::new(),
            filled: Vec::new(),
            failures: vec!["only round outlines are supported for now".to_owned()],
            score: Vec::new(),
            engrave: Vec::new(),
            read: Vec::new(),
        });
    };
    let ctx = Ctx {
        min_gap: setup.min_gap,
        tol: tol(lod),
        cover: i.front.as_ref().map(|f| f.layer().material.as_slice()),
        grain: ll_gen::family::Grain {
            min_width: setup.min_width,
            milli: setup.grain_milli,
            along_x: setup.grain_along_x,
        },
    };
    // A layer drawn elsewhere (PLAN M6): its rings read even–odd, clipped
    // to the outline, as drawn: nothing bridged, grown or cleaned, so the
    // checks report what's there (report-only clean). A silhouette frame
    // (the drawn frame replaced, `byo::Frame::Border`) adds a solid border
    // of that width inside the outline.
    if let Some(rings) = i.bands.iter().find_map(|b| ll_model::imported::rings(b)) {
        let rings: Vec<Vec<ll_core::geom::Point>> = rings
            .into_iter()
            .map(|r| {
                r.into_iter()
                    .map(|(x, y)| ll_core::geom::Point::new(x, y))
                    .collect()
            })
            .collect();
        let drawn = ll_core::ops::even_odd(&rings)?;
        let mut o = flatten(&outline, tol(lod));
        if area2(&o) < 0 {
            o.reverse();
        }
        let mut material = boolean(&[vec![o.clone()]], &drawn, Bool::Intersect)?;
        if let Outline::Silhouette { frame, .. } = &i.outline
            && frame.get() > 0
        {
            let w = frame.get();
            let inner = ll_core::ops::offset(&[vec![o.clone()]], -w, tol(lod))?;
            let border = boolean(&[vec![o.clone()]], &inner, Bool::Difference)?;
            material = boolean(&material, &border, Bool::Union)?;
        }
        // Bridged (by choice): the loose pieces tied back by bars a wall
        // wide, behind the layer in front's wood where they can hide, and
        // what hangs by too little held by more, or by a wider wall. Only
        // the holes those take from change, their new corners barely
        // rounded, so the rest stays as drawn.
        if i.bands.iter().any(|b| ll_model::imported::bridged(b)) {
            let t = tol(lod);
            let sheet = vec![vec![o]];
            let holes = boolean(&sheet, &material, Bool::Difference)?;
            let wall =
                ll_gen::recipe::Wood::of(setup.min_width, setup.min_gap, setup.grain_milli).wall;
            let (w, h) = i.outline.size();
            let reach = f64::from(w.max(h));
            let bridged = ll_core::bridge::bridge_holes(
                &sheet,
                &holes,
                wall,
                2 * t,
                ll_gen::web::HOLE_MIN,
                reach,
                ctx.cover.map(|c| (c, setup.min_gap)),
                t,
            )?;
            let added = [bridged.bars, bridged.thick].concat();
            if !added.is_empty() {
                // Where a bar meets a line of the drawing at a slant, the
                // wedge between them is too narrow to cut: it stays wood,
                // no farther than a gap from the bar. Grown a little, or the
                // rounding along its edge could part it from the wood by a
                // hair: a speck that would fall out.
                let (gap, half) = (setup.min_gap + 2 * t, setup.min_gap / 2 + 2 * t);
                let opened = offset(&offset(&bridged.holes, -half, t)?, half, t)?;
                let narrow = boolean(&bridged.holes, &opened, Bool::Difference)?;
                let near = offset(&added, gap, t)?;
                let wedges = offset(&boolean(&narrow, &near, Bool::Intersect)?, t, t)?;
                let cut = boolean(&sheet, &bridged.holes, Bool::Difference)?;
                material = boolean(&cut, &wedges, Bool::Union)?;
            }
        }
        // A title (a street map's place name) scored along the bottom of
        // the frame.
        let mut score = Vec::new();
        if let (Some((text, arc)), Outline::Silhouette { frame, .. }) = (
            i.bands.iter().find_map(|b| ll_model::imported::title(b)),
            &i.outline,
        ) && frame.get() > 0
        {
            match frame_title(&i.outline, frame.get(), &text, arc, tol(lod)) {
                Ok(c) => score = c,
                Err(e) => failures.push(e),
            }
        }
        // The names along a street map's roads.
        let names = i.bands.iter().filter_map(|b| ll_model::imported::names(b));
        score.extend(names.flatten().filter_map(|line| stroke(&line, tol(lod))));
        let read = i
            .bands
            .iter()
            .filter(|b| b.family == ll_model::imported::FAMILY);
        let read = read.map(|b| BandRead {
            band: b.id,
            family: b.family.clone(),
            settings: imported_settings(b),
        });
        return Ok(LayerGeom {
            material,
            filled: Vec::new(),
            failures,
            score,
            engrave: Vec::new(),
            read: read.collect(),
        });
    }
    let mut read = Vec::with_capacity(i.bands.len());
    let round = matches!(i.outline, Outline::Circle { .. });
    let mut draw = |b: &Band| {
        let (mut drawn, settings) = holes_and_settings(b, &i.outline, &ctx);
        if let Ok(h) = &mut drawn
            && b.family == "dots"
            && !round
        {
            h.contours = rim_dots(&i.outline, &settings);
        }
        read.push(BandRead {
            band: b.id,
            family: b.family.clone(),
            settings,
        });
        drawn.map_err(|e| ll_gen::words::problem(&b.family, &e))
    };
    if let Some(frame) = i.outline.frame() {
        let t = tol(lod);
        let (mut fills, mut solid) = (Vec::new(), Vec::new());
        for b in &i.bands {
            let region = match b
                .params
                .get(&ll_model::project::ParamKey("region".to_owned()))
            {
                Some(ll_model::project::ParamValue::Text(r)) => Some(r.clone()),
                _ => None,
            };
            let (mut score, mut engrave) = (Vec::new(), Vec::new());
            let fill = match b.family.as_str() {
                "window" => Fill::Window,
                "solid" => Fill::Solid,
                _ => match draw(b) {
                    Ok(h) => {
                        (score, engrave) = (h.score, h.engrave);
                        let mut shapes = h.shapes;
                        for c in &h.contours {
                            let mut p = flatten(c, t);
                            if area2(&p) < 0 {
                                p.reverse();
                            }
                            shapes.push(vec![p]);
                        }
                        solid.extend(h.solid);
                        if b.family == "dots" {
                            Fill::Rim(shapes)
                        } else {
                            Fill::Lace(shapes)
                        }
                    }
                    Err(e) => {
                        failures.push(e);
                        continue;
                    }
                },
            };
            if matches!(fill, Fill::Window) && region.is_none() {
                failures.push("a window band needs a region".to_owned());
                continue;
            }
            fills.push(BandFill {
                region,
                fill,
                score,
                engrave,
            });
        }
        let mut layer = compose_framed(
            &outline,
            fills,
            solid,
            failures,
            frame.get(),
            &i.outline,
            lod,
            setup,
            ctx.cover,
        )?;
        layer.read = read;
        return Ok(layer);
    }
    let (mut all, mut shapes, mut solid) = (Vec::new(), Vec::new(), Vec::new());
    let mut score = Vec::new();
    let mut engrave = Vec::new();
    for b in &i.bands {
        match draw(b) {
            Ok(h) => {
                all.extend(h.contours);
                shapes.extend(h.shapes);
                solid.extend(h.solid);
                score.extend(h.score);
                engrave.extend(h.engrave);
            }
            Err(e) => failures.push(e),
        }
    }
    if let Outline::RoundedRect { h, .. } = i.outline {
        // A rectangle hangs from the middle of its top edge, inset like the
        // label at the bottom (the families' own hang holes sit at the top of
        // the pattern circle, so the rectangle builders turn those off).
        all.push(rect_hang_hole(h.get()));
    }
    let mut c = cut_holes(&[outline], &all, tol(lod), setup.min_gap)?;
    if !shapes.is_empty() {
        // Arrangement cells are already filtered (PLAN §3.1a): cut as they are.
        c.material = boolean(&c.material, &shapes, Bool::Difference)?;
    }
    c.filled.extend(solid);
    Ok(LayerGeom {
        engrave: engraved(engrave, &c.material, ctx.cover, tol(lod))?,
        material: c.material,
        filled: c.filled,
        failures,
        score,
        read,
    })
}

/// How far engraving keeps from a cut edge, µm.
const ENGRAVE_CLEAR: i32 = 500;

/// A line to score through `places`, µm: closed where it ends where it begins.
fn stroke(places: &[(i32, i32)], tol: i32) -> Option<Contour> {
    let mut at: Vec<Point> = places.iter().map(|&(x, y)| Point::new(x, y)).collect();
    let closed = at.len() > 3 && at.first() == at.last();
    if closed {
        at.pop();
    }
    ll_core::finalize::refit(&at, closed, tol.max(10))
}

/// What can be changed about an imported band: whether its loose pieces are
/// bridged, and its title and the names along its roads where it has them.
/// (Not its rings.)
fn imported_settings(b: &Band) -> Vec<Setting> {
    use ll_model::imported::{BRIDGE, NAMES, TITLE, bridged, named};
    let setting = |key: &str, value| Setting {
        key: ParamKey(key.to_owned()),
        value,
        range: None,
    };
    let title = b.params.get(&ParamKey(TITLE.to_owned()));
    let title = title.map(|t| setting(TITLE, t.clone()));
    let bridge = setting(BRIDGE, ParamValue::Bool(bridged(b)));
    let names = named(b).map(|on| setting(NAMES, ParamValue::Bool(on)));
    let all = core::iter::once(bridge).chain(title).chain(names);
    all.collect()
}

/// `text` as scored outlines along the bottom of a `frame` µm frame round
/// `outline`, capitals 35% of the frame (2.5–6 mm, smaller to fit): round
/// the circle if `arc`, else straight along the bottom edge.
fn frame_title(
    outline: &Outline,
    frame: i32,
    text: &str,
    arc: bool,
    tol: i32,
) -> Result<Vec<Contour>, String> {
    let (w, h) = outline.size();
    let mut cap = (frame * 35 / 100).clamp(2_500, 6_000);
    loop {
        let l = ll_gen::text::line(text, cap)?;
        let fits = if arc {
            ll_gen::text::arc_half_angle(&l, w / 2 - (frame - cap) / 2) <= 1.2
        } else {
            l.width <= w - 2 * frame
        };
        if fits {
            let shapes = if arc {
                ll_gen::text::on_arc(&l, w / 2 - (frame - cap) / 2)
            } else {
                let (half, base) = (l.width / 2, h / 2 - (frame - cap) / 2);
                l.shapes
                    .iter()
                    .map(|s| {
                        s.iter()
                            .map(|r| {
                                r.iter()
                                    .map(|p| Point::new(p.x - half, base - p.y))
                                    .collect()
                            })
                            .collect()
                    })
                    .collect()
            };
            return Ok(shapes
                .iter()
                .flatten()
                .filter_map(|r| ll_core::finalize::refit(r, true, tol.max(10)))
                .collect());
        }
        if cap <= 2_500 {
            return Err(format!(
                "the title “{text}” is too long for the frame: shorten it"
            ));
        }
        cap = (cap - 500).max(2_500);
    }
}

/// S5 inputs: what's put on a layer, and the wood in front of it.
pub struct CoverIn {
    /// S6 of this layer.
    pub on: Up,
    /// S3 of this layer (before its pin holes are cut).
    pub layer: Up,
    /// S7 of each layer in front, the nearest first, and how far in front it
    /// is, µm (0 when glued).
    pub fronts: Vec<(Up, i32)>,
}

impl Canon for CoverIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.on)?;
        e.field(&self.layer)?;
        e.u32(Encoder::len_u32(self.fronts.len())?);
        self.fronts.iter().try_for_each(|(front, depth)| {
            e.field(front)?;
            e.field(depth)
        })
    }
}

impl StageInputs for CoverIn {
    const STAGE: StageId = StageId::Cover;
}

/// S5: a note for each spacer, pin and number of a layer that isn't on its
/// wood, or shows past the layers in front.
fn cover(i: &CoverIn) -> Result<Vec<Finding>, EvalError> {
    let on = i.on.construct();
    let disc_at = |c: Point, r: i32| -> Shape {
        let mut ring = flatten(&disc(c, r), TOL_FULL);
        if area2(&ring) < 0 {
            ring.reverse();
        }
        vec![ring]
    };
    let mut features: Vec<Shape> = on
        .spacers
        .iter()
        .map(|&c| disc_at(c, SPACER.0 / 2))
        .collect();
    // The dowel ends show if there's less than 0.5 mm of wood round a hole.
    features.extend(on.pins.iter().map(|&c| disc_at(c, PIN_HOLE / 2 + 500)));
    if let Some((lo, hi)) = on.label_box {
        // 0.5 mm round the strokes too.
        let m = 500;
        features.push(vec![vec![
            Point::new(lo.x - m, lo.y - m),
            Point::new(hi.x + m, lo.y - m),
            Point::new(hi.x + m, hi.y + m),
            Point::new(lo.x - m, hi.y + m),
        ]]);
    }
    let covers: Vec<(&[Shape], i32)> = i
        .fronts
        .iter()
        .map(|(front, depth)| (front.written().material.as_slice(), *depth))
        .collect();
    let wood = &i.layer.layer().material;
    Ok(hidden(&features, wood, &covers, TOL_FULL)?)
}

/// S6 inputs: what goes on a layer to build the piece with. Where it goes
/// follows from the outline alone.
pub struct ConstructIn {
    /// The outline.
    pub outline: Outline,
    /// Spacers go on this layer (spaced assembly, not the front).
    pub spacers: bool,
    /// This layer's number label (1 = back), if labels are on and it isn't the front.
    pub label: Option<u32>,
    /// Registration pin holes on this layer (glued assembly, pins on, not the front).
    pub pins: bool,
}

impl Canon for ConstructIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.outline)?;
        e.field(&self.spacers)?;
        e.field(&SPACER.0)?;
        e.field(&SPACER.1)?;
        e.field(&self.label)?;
        e.field(&self.pins)?;
        e.field(&PIN_HOLE)
    }
}

/// Registration pin hole diameter, µm: a 3.0 mm dowel or brass rod with
/// 0.1 mm clearance (seed until the test cut's peg-fit slots set it).
pub const PIN_HOLE: i32 = 3_100;

/// Registration pin centres: two in the rim, 150° apart (right, and lower
/// left), so the stack only fits together one way round (the rotational key,
/// PLAN §6.5), clear of the hang hole at the top and the label at the bottom.
pub fn pin_centres(outline: &Outline) -> Vec<Point> {
    match outline {
        Outline::Silhouette { .. } => return places(outline).pins,
        // In its frame: on the right, and on the left as far down as at 150°
        // but well clear of the corner.
        Outline::RoundedRect {
            w,
            h,
            frame: Some(_),
            ..
        } => {
            let (x, y) = (w.get() / 2 - SPACER.1, h.get() / 2 - SPACER.1);
            #[expect(clippy::cast_possible_truncation, reason = "inside the outline")]
            let down = (f64::from(x) / libm::sqrt(3.0)).round_ties_even() as i32;
            return vec![Point::new(x, 0), Point::new(-x, down.min(y / 2))];
        }
        _ => {}
    }
    // In the pattern circle's rim (inside a rectangle's corners too).
    let r = f64::from(outline.pattern_diameter() / 2 - SPACER.1);
    // Exact unit vectors for 0° and 150° (y points down: 150° is lower left).
    let at = |cos: f64, sin: f64| {
        #[expect(clippy::cast_possible_truncation, reason = "inside the outline")]
        let p = Point::new(
            (r * cos).round_ties_even() as i32,
            (r * sin).round_ties_even() as i32,
        );
        p
    };
    vec![at(1.0, 0.0), at(-0.866_025_403_784_438_6, 0.5)]
}

/// A pin hole (counter-clockwise) centred at `c`.
pub fn pin_hole(c: Point) -> Contour {
    disc(c, PIN_HOLE / 2)
}

/// A counter-clockwise circle of radius `r` centred at `c`.
pub(crate) fn disc(c: Point, r: i32) -> Contour {
    let arc = |to| ll_core::geom::Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: false,
    };
    Contour {
        start: Point::new(c.x + r, c.y),
        segs: vec![arc(Point::new(c.x - r, c.y)), arc(Point::new(c.x + r, c.y))],
        closed: true,
    }
}

/// Where a layer's label goes: the bottom of the rim, opposite the hang hole
/// and between the spacers, inset like the spacers.
pub fn label_centre(outline: &Outline) -> Option<Point> {
    if matches!(outline, Outline::Silhouette { .. }) {
        return places(outline).label;
    }
    Some(Point::new(0, outline.size().1 / 2 - SPACER.1))
}

impl StageInputs for ConstructIn {
    const STAGE: StageId = StageId::Construct;
}

/// Spacer centres: 4 at 45°, 135°, 225° and 315° from the top on a round
/// outline; in the four corners of a rounded rectangle, the inset clear of
/// the rounded edge.
pub fn spacer_centres(outline: &Outline) -> Vec<Point> {
    let inset = SPACER.1;
    if matches!(outline, Outline::Silhouette { .. }) {
        return places(outline).spacers;
    }
    let (x, y) = match *outline {
        Outline::Circle { diameter } => {
            let r = f64::from(diameter.get() / 2 - inset) * core::f64::consts::FRAC_1_SQRT_2;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "within the outline, far inside i32"
            )]
            let r = r.round_ties_even() as i32;
            (r, r)
        }
        Outline::RoundedRect { w, h, r, .. } => {
            let (w, h) = (w.get() / 2, h.get() / 2);
            let r = r.get().clamp(0, w.min(h));
            if r > inset {
                // On the corner arc's bisector, `inset` inside the arc.
                #[expect(clippy::cast_possible_truncation, reason = "within the outline")]
                let o = (f64::from(r - inset) * core::f64::consts::FRAC_1_SQRT_2).round_ties_even()
                    as i32;
                (w - r + o, h - r + o)
            } else {
                (w - inset, h - inset)
            }
        }
        Outline::Silhouette { .. } => return Vec::new(),
    };
    vec![
        Point::new(x, -y),
        Point::new(x, y),
        Point::new(-x, y),
        Point::new(-x, -y),
    ]
}

/// A spacer disc (clockwise) centred at `c`.
pub fn spacer_disc(c: Point) -> Contour {
    let r = SPACER.0 / 2;
    let arc = |to| ll_core::geom::Seg::Arc {
        to,
        radius: r,
        large: false,
        clockwise: true,
    };
    Contour {
        start: Point::new(c.x + r, c.y),
        segs: vec![arc(Point::new(c.x - r, c.y)), arc(Point::new(c.x + r, c.y))],
        closed: true,
    }
}

fn construct(i: &ConstructIn) -> Construction {
    let on = |yes: bool, at: fn(&Outline) -> Vec<Point>| {
        if yes { at(&i.outline) } else { Vec::new() }
    };
    let label = i.label.zip(label_centre(&i.outline));
    Construction {
        spacers: on(i.spacers, spacer_centres),
        labels: label.map_or_else(Vec::new, |(n, c)| ll_gen::label::number(n, c)),
        label_box: label.map(|(n, c)| ll_gen::label::bounds(n, c)),
        pins: on(i.pins, pin_centres),
    }
}

/// S7 inputs.
pub struct FinalizeIn {
    /// S3 of this layer.
    pub layer: Up,
    /// S6 of this layer.
    pub on: Up,
}

impl Canon for FinalizeIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.layer)?;
        e.field(&self.on)
    }
}

impl StageInputs for FinalizeIn {
    const STAGE: StageId = StageId::Finalize;
}

fn finalize(i: &FinalizeIn, lod: Lod) -> Result<Written, EvalError> {
    // Arc refit happens on the kerf-offset polylines at export (ADR-0007), so
    // M_i keeps the composed material; snapping arrives with the arrangement.
    // Pin holes are cut out of the material: they become inner cuts.
    let on = i.on.construct();
    let mut material = i.layer.layer().material.clone();
    let mut engrave = i.layer.layer().engrave.clone();
    if !on.pins.is_empty() {
        let holes: Vec<Shape> = on
            .pins
            .iter()
            .map(|&c| vec![flatten(&pin_hole(c), tol(lod))])
            .collect();
        material = boolean(&material, &holes, Bool::Difference)?;
        if !engrave.is_empty() {
            let clear = offset(&holes, ENGRAVE_CLEAR, tol(lod))?;
            engrave = boolean(&engrave, &clear, Bool::Difference)?;
        }
    }
    Ok(Written {
        material,
        engrave,
        score: on
            .spacers
            .iter()
            .map(|&c| spacer_disc(c))
            .chain(on.labels.iter().cloned())
            .chain(i.layer.layer().score.iter().cloned())
            .collect(),
    })
}

/// S10b inputs.
pub struct ValidateLayerIn {
    /// S7 of this layer.
    pub written: Up,
    /// S1.
    pub setup: Up,
    /// The layer may be several pieces, each resting on the layer below
    /// (a glued topographic relief's islands): not checked for loose
    /// pieces (the glue stage checks each is held).
    pub islands: bool,
}

impl Canon for ValidateLayerIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.written)?;
        e.field(&self.setup)?;
        e.field(&self.islands)
    }
}

/// Whether `layer` of `piece` may be islands: a glued piece whose layer is
/// topographic, with nothing else but dots in its rim or a texture.
fn islands(piece: &Piece, layer: usize) -> bool {
    piece.assembly == ll_model::project::Assembly::Glued
        && piece.layers.get(layer).is_some_and(|l| {
            let mut of = l.bands.iter().map(|b| b.family.as_str());
            of.clone().any(|f| f == "topo") && of.all(|f| matches!(f, "topo" | "dots" | "texture"))
        })
}

impl StageInputs for ValidateLayerIn {
    const STAGE: StageId = StageId::ValidateLayer;
}

fn validate_layer(i: &ValidateLayerIn) -> Result<Vec<Finding>, EvalError> {
    let m = &i.written.written().material;
    let s = i.setup.setup();
    let mut f = if i.islands {
        Vec::new()
    } else {
        connectivity(m)
    };
    // Grain-aware: walls bridging across the grain need a × w on solid wood.
    f.extend(min_width_grain(
        m,
        s.min_width,
        s.grain_milli,
        s.grain_along_x,
        TOL_FULL,
    )?);
    f.extend(min_gap(m, s.min_gap, TOL_FULL)?);
    // Islands lie on the layer below.
    if !i.islands {
        let wall = ll_gen::recipe::Wood::of(s.min_width, s.min_gap, s.grain_milli).wall;
        let wood = Holding {
            wall: f64::from(wall),
            least: f64::from(s.min_width),
            grain_milli: s.grain_milli,
            along_x: s.grain_along_x,
        };
        f.extend(thin_bridges(m, &wood));
    }
    Ok(f)
}

/// S11 inputs: a glued pair.
pub struct GlueIn {
    /// S7 of layer i.
    pub back: Up,
    /// S7 of layer i + 1.
    pub front: Up,
}

impl Canon for GlueIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.back)?;
        e.field(&self.front)?;
        e.field(&ll_core::validate::GLUE_SQUEEZE)?;
        e.field(&ll_core::validate::GLUE_REACH)?;
        e.field(&ll_core::validate::GLUE_SHARE_PPM)
    }
}

impl StageInputs for GlueIn {
    const STAGE: StageId = StageId::Glue;
}

fn glue(i: &GlueIn) -> Result<GlueGeom, EvalError> {
    let front = &i.front.written().material;
    let zone = glue_zone(&i.back.written().material, front, TOL_FULL)?;
    let findings = glue_coverage(&zone, front)?;
    Ok(GlueGeom { zone, findings })
}

/// S8 inputs: a layer, and what the layers in front of it leave open.
pub struct RevealIn {
    /// S7 of this layer.
    pub layer: Up,
    /// S8 of the next layer in front (none in front of the front).
    pub next: Option<Up>,
    /// S8 of the front layer (none for the front itself).
    pub front: Option<Up>,
    /// The piece outline.
    pub outline: Outline,
}

impl Canon for RevealIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.layer)?;
        e.field(&self.next)?;
        e.field(&self.front)?;
        e.field(&self.outline)?;
        e.field(&REVEAL_MIN_PPM)?;
        e.field(&REVEAL_OWN_PPM)?;
        e.field(&REVEAL_LEAST_PPM)
    }
}

impl StageInputs for RevealIn {
    const STAGE: StageId = StageId::Reveal;
}

/// S8 output: what one can still see through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reveal {
    /// The piece's outline less this layer's wood and that of every layer in
    /// front of it.
    pub open: Vec<Shape>,
    /// The area open in the front layer, µm².
    pub window: i64,
    /// The note, if the layer hardly shows.
    pub findings: Vec<Finding>,
}

/// A layer showing less than this share of the front window, parts per
/// million, may be hidden (v2.1 §8.3: 5%)...
pub const REVEAL_MIN_PPM: i64 = 50_000;

/// ...and is if that's less than this share of the wood it has in that
/// window, the rest being behind the layers between: one in thin lines, like
/// a map's roads, shows little of the window and much of itself...
pub const REVEAL_OWN_PPM: i64 = 100_000;

/// ...or if next to nothing shows, this share of the window.
pub const REVEAL_LEAST_PPM: i64 = 10_000;

/// S8: what the layers from the front to this one leave open. What this one
/// covers of it is what shows of it: a note if that's hardly anything
/// ([`REVEAL_MIN_PPM`]).
fn reveal(i: &RevealIn) -> Result<Reveal, EvalError> {
    let area = |shapes: &[Shape]| ll_core::ops::total_area2(shapes) / 2;
    let mine = &i.layer.written().material;
    let ahead = i.next.as_ref().zip(i.front.as_ref());
    let Some((next, front)) = ahead.map(|(n, f)| (n.revealed(), f.revealed())) else {
        let mut ring = outline_contour(&i.outline).map_or_else(Vec::new, |c| flatten(&c, TOL_FULL));
        if area2(&ring) < 0 {
            ring.reverse();
        }
        let open = boolean(&[vec![ring]], mine, Bool::Difference)?;
        return Ok(Reveal {
            window: area(&open),
            open,
            findings: Vec::new(),
        });
    };
    let open = boolean(&next.open, mine, Bool::Difference)?;
    let shows = area(&next.open) - area(&open);
    let under =
        |ppm: i64, of: i64| i128::from(shows) * 1_000_000 < i128::from(ppm) * i128::from(of);
    let mut hidden = under(REVEAL_MIN_PPM, next.window);
    if hidden && !under(REVEAL_LEAST_PPM, next.window) {
        let own = boolean(mine, &front.open, Bool::Intersect)?;
        hidden = under(REVEAL_OWN_PPM, area(&own));
    }
    let mut findings = Vec::new();
    if hidden {
        // Where it shows at all, else anywhere on it.
        let visible = boolean(mine, &next.open, Bool::Intersect)?;
        let mut points = visible.iter().chain(mine).flatten().flatten();
        findings.push(Finding {
            code: IssueCode::LayerHidden,
            at: points.next().copied().unwrap_or(Point::new(0, 0)),
            area: shows,
        });
    }
    Ok(Reveal {
        open,
        window: next.window,
        findings,
    })
}

/// Whether layer `i` is there to make the one in front deeper, as those
/// behind a kumiko lattice are, which have its main lines alone: it's meant
/// that they don't show.
fn deepens(piece: &Piece, i: usize) -> bool {
    let kumiko = |l: &Arc<ll_model::project::Layer>| l.bands.iter().any(|b| b.family == "kumiko");
    let two = piece.layers.get(i..=i + 1);
    two.is_some_and(|two| two.iter().all(kumiko))
}

/// S14 inputs.
pub struct Mesh2DIn {
    /// S7 of this layer.
    pub written: Up,
    /// S11 of this layer and the one glued on it, when where the glue goes
    /// is engraved.
    pub glue: Option<Up>,
}

impl Canon for Mesh2DIn {
    fn canon(&self, e: &mut Encoder) -> Result<(), CanonError> {
        e.field(&self.written)?;
        // Written only when present, so other layers' keys don't change.
        if let Some(g) = &self.glue {
            e.tag(1);
            e.field(g)?;
        }
        Ok(())
    }
}

impl StageInputs for Mesh2DIn {
    const STAGE: StageId = StageId::Mesh2D;
}

/// One issue on one layer, with its stable id (acks are keyed by it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerIssue {
    /// The layer.
    pub layer: LayerId,
    /// Index of the layer, back = 0.
    pub index: usize,
    /// What and where (design coordinates).
    pub finding: Finding,
    /// Stable id.
    pub id: IssueId,
}

/// One layer's results.
#[derive(Clone, Debug)]
pub struct LayerResult {
    /// The layer.
    pub id: LayerId,
    /// S1 of the wood it's cut from: what it was worked out for.
    pub setup: ResolvedSetup,
    /// S3 (composition; holes left solid and band failures).
    pub geom: Up,
    /// S7 (written geometry).
    pub written: Up,
    /// S14 (the layer to draw, with what's burnt into it), when the
    /// evaluator makes meshes.
    pub mesh: Option<Up>,
    /// S11 (glue zone on this layer's top face): glued pieces at Full LOD,
    /// every layer but the front.
    pub glue: Option<Up>,
}

/// A piece evaluated at one LOD.
#[derive(Clone, Debug)]
pub struct Evaluation {
    /// The LOD it was evaluated at.
    pub lod: Lod,
    /// S1 of the piece's own wood.
    pub setup: ResolvedSetup,
    /// Layers, back (0) to front.
    pub layers: Vec<LayerResult>,
    /// Every issue: S6 at any LOD, S10b at Full only. Band failures are Hard
    /// `FeatureFailed` issues.
    pub issues: Vec<LayerIssue>,
    /// Stages actually computed (not served from the cache), for tests and tracing.
    pub computed: Vec<StageId>,
    /// Every stage key this evaluation used (key-completeness test, tracing).
    pub keys: Vec<StageRef>,
}

impl Evaluation {
    /// The complete Full-LOD issue set is in (an export precondition).
    pub fn complete(&self) -> bool {
        self.lod == Lod::Full
    }

    /// Whether it was worked out for `profiles`: these woods, this thick.
    pub fn is_for(&self, profiles: &Profiles) -> bool {
        let mut layers = self.layers.iter();
        self.setup == resolve_profiles(&profiles.own)
            && layers.all(|l| l.setup == resolve_profiles(profiles.of(l.id)))
    }
}

// Stage functions with one shape, so a job can carry any of them.
fn s_profiles(i: &ProfilesIn, _: Lod) -> Result<Output, EvalError> {
    Ok(Output::Setup(resolve_profiles(i)))
}
fn s_compose(i: &ComposeIn, lod: Lod) -> Result<Output, EvalError> {
    let mut layer = compose(i, lod)?;
    // A window's edge and the hills on it, say, all but coincide: no hair
    // between them reaches the laser.
    layer.material = tidied(layer.material, tol(lod));
    Ok(Output::Layer(layer))
}
fn s_cover(i: &CoverIn, _: Lod) -> Result<Output, EvalError> {
    cover(i).map(Output::Findings)
}
fn s_construct(i: &ConstructIn, _: Lod) -> Result<Output, EvalError> {
    Ok(Output::Construct(construct(i)))
}
fn s_finalize(i: &FinalizeIn, lod: Lod) -> Result<Output, EvalError> {
    Ok(Output::Written(finalize(i, lod)?))
}
fn s_validate_layer(i: &ValidateLayerIn, _: Lod) -> Result<Output, EvalError> {
    validate_layer(i).map(Output::Findings)
}
fn s_reveal(i: &RevealIn, _: Lod) -> Result<Output, EvalError> {
    reveal(i).map(Output::Reveal)
}
fn s_glue(i: &GlueIn, _: Lod) -> Result<Output, EvalError> {
    glue(i).map(Output::Glue)
}
fn s_mesh(i: &Mesh2DIn, _: Lod) -> Result<Output, EvalError> {
    let w = i.written.written();
    let mut areas = w.engrave.clone();
    if let Some(g) = &i.glue {
        areas.extend_from_slice(&g.glue().zone);
    }
    Ok(Output::Face(Face {
        wood: triangulate(&w.material),
        burnt: burnt(&areas, &w.score),
    }))
}

/// One stage computation whose inputs are all present, ready for a worker.
/// It owns its inputs (upstream outputs as `Arc`s) and never touches the cache.
pub struct Job {
    /// The output's key.
    pub key: StageKey,
    /// Which stage.
    pub stage: StageId,
    /// Set by the coordinator when the result is no longer demanded.
    pub cancel: Arc<AtomicBool>,
    work: Box<dyn FnOnce() -> Result<Output, EvalError> + Send>,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Job({:?} {})", self.stage, self.key)
    }
}

/// A finished job, sent back to the coordinator.
#[derive(Clone, Debug)]
pub struct Done {
    /// The output's key.
    pub key: StageKey,
    /// Which stage.
    pub stage: StageId,
    /// The output, or why there is none.
    pub result: Result<Arc<Output>, EvalError>,
}

impl Job {
    /// Runs the stage. A panic becomes `EvalError::Panicked` (ARCHITECTURE §5:
    /// `catch_unwind` inside every job).
    pub fn run(self) -> Done {
        // Cancellation granularity is one stage unit: checked before starting.
        if self.cancel.load(Ordering::Relaxed) {
            return Done {
                key: self.key,
                stage: self.stage,
                result: Err(EvalError::Cancelled),
            };
        }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(self.work));
        Done {
            key: self.key,
            stage: self.stage,
            result: match r {
                Ok(Ok(o)) => Ok(Arc::new(o)),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(EvalError::Panicked),
            },
        }
    }
}

/// The result of one scheduling step.
#[derive(Debug)]
pub enum Step {
    /// Everything is in: the evaluation.
    Ready(Evaluation),
    /// These stages are ready to run (others wait on them or on keys already
    /// in flight). Empty when everything outstanding is already in flight.
    Pending(Vec<Job>),
}

/// Schedules stages through the cache. The coordinator owns it: workers run
/// [`Job`]s and their [`Done`]s come back through [`Evaluator::complete`].
pub struct Evaluator {
    cache: Cache<Output>,
    computed: Vec<StageId>,
    meshes: bool,
    demand: BTreeSet<StageKey>,
    unmade: usize,
}

struct Walk<'a> {
    lod: Lod,
    in_flight: &'a BTreeSet<StageKey>,
    jobs: Vec<Job>,
    emitted: BTreeSet<StageKey>,
    demand: BTreeSet<StageKey>,
    keys: Vec<StageRef>,
}

/// What a stage instance is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// The whole piece.
    Piece,
    /// One layer (index, back = 0).
    Layer(usize),
    /// A layer and the one glued on it.
    Pair(usize, usize),
}

/// Which stage instance a key belongs to.
pub type StageRef = (StageId, Scope, StageKey);

impl Evaluator {
    /// An evaluator with a cache of `budget` bytes for unpinned entries.
    pub fn new(budget: u64) -> Self {
        Self {
            cache: Cache::new(budget),
            computed: Vec::new(),
            meshes: false,
            demand: BTreeSet::new(),
            unmade: 0,
        }
    }

    /// The **demand set** of the last step: every key the current piece needs
    /// that the walk could compute. In-flight keys outside it can be
    /// cancelled (ARCHITECTURE §5); keys behind a pending stage aren't known
    /// yet, but nothing behind a pending stage can be in flight either.
    pub fn demand(&self) -> &BTreeSet<StageKey> {
        &self.demand
    }

    /// How many layers' patterns (S3) the last step found still to make:
    /// what the evaluation will take, near enough.
    pub fn unmade(&self) -> usize {
        self.unmade
    }

    /// Also makes S14 for every layer (the app and pictures; cut files don't need it).
    #[must_use]
    pub fn with_meshes(mut self) -> Self {
        self.meshes = true;
        self
    }

    /// Cached entries (tests and the memory panel).
    pub fn cached(&self) -> usize {
        self.cache.len()
    }

    /// Drops every cached entry (after a coordinator panic; content-addressed,
    /// so only time is lost).
    pub fn clear(&mut self) {
        drop(self.cache.clear());
    }

    /// The cached output for `inputs`, or a job for it (once per key).
    fn need<I: StageInputs + Send + 'static>(
        &mut self,
        w: &mut Walk<'_>,
        scope: Scope,
        inputs: I,
        f: fn(&I, Lod) -> Result<Output, EvalError>,
    ) -> Result<Option<Up>, EvalError> {
        let key = stage_key(&inputs, w.lod)?;
        w.demand.insert(key);
        w.keys.push((I::STAGE, scope, key));
        if let Some(value) = self.cache.get(&key) {
            return Ok(Some(Up { key, value }));
        }
        if !w.in_flight.contains(&key) && w.emitted.insert(key) {
            let lod = w.lod;
            w.jobs.push(Job {
                key,
                stage: I::STAGE,
                cancel: Arc::new(AtomicBool::new(false)),
                work: Box::new(move || f(&inputs, lod)),
            });
        }
        Ok(None)
    }

    /// Stores a finished job's output.
    pub fn complete(&mut self, done: Done) -> Result<(), EvalError> {
        let value = done.result?;
        self.computed.push(done.stage);
        // Evicted values are dropped here; the coordinator hands them to the drop thread.
        drop(
            self.cache
                .insert(done.key, Arc::clone(&value), value.bytes()),
        );
        Ok(())
    }

    /// One scheduling step: walks the stage graph for `piece` at `lod`,
    /// serving what the cache has and returning jobs for stages whose inputs
    /// are all present. Keys in `in_flight` are not scheduled again.
    pub fn step(
        &mut self,
        piece: &Piece,
        profiles: &Profiles,
        lod: Lod,
        in_flight: &BTreeSet<StageKey>,
    ) -> Result<Step, EvalError> {
        if piece.layers.is_empty() {
            return Err(EvalError::NoLayers);
        }
        let mut w = Walk {
            lod,
            in_flight,
            jobs: Vec::new(),
            emitted: BTreeSet::new(),
            demand: BTreeSet::new(),
            keys: Vec::new(),
        };
        let mut step = self.walk(piece, profiles, lod, &mut w);
        self.demand = std::mem::take(&mut w.demand);
        if let Ok(Step::Ready(e)) = &mut step {
            e.keys = std::mem::take(&mut w.keys);
        }
        step
    }

    fn walk(
        &mut self,
        piece: &Piece,
        profiles: &Profiles,
        lod: Lod,
        w: &mut Walk<'_>,
    ) -> Result<Step, EvalError> {
        let n = piece.layers.len();
        self.unmade = n;
        let own = self.need(w, Scope::Piece, profiles.own, s_profiles)?;
        // Each layer goes by its own wood's: mostly the piece's.
        let mut setups = Vec::with_capacity(n);
        for (i, layer) in piece.layers.iter().enumerate() {
            let its = *profiles.of(layer.id);
            setups.push(if its == profiles.own {
                own.clone()
            } else {
                self.need(w, Scope::Layer(i), its, s_profiles)?
            });
        }
        let setups: Option<Vec<Up>> = setups.into_iter().collect();
        let (Some(own), Some(setups)) = (own, setups) else {
            return Ok(Step::Pending(std::mem::take(&mut w.jobs)));
        };
        let s = own.setup();

        // Front to back too: a layer that bridges loose pieces reads the
        // layer in front's S3, so it waits for it.
        let mut geoms: Vec<Option<Up>> = vec![None; n];
        for (i, layer) in piece.layers.iter().enumerate().rev() {
            let front = if i + 1 < n && reads_front(&layer.bands, &piece.layers[i + 1].bands) {
                match &geoms[i + 1] {
                    Some(f) => Some(f.clone()),
                    None => continue,
                }
            } else {
                None
            };
            let input = ComposeIn {
                setup: setups[i].clone(),
                outline: piece.outline.clone(),
                bands: layer.bands.clone(),
                front,
            };
            geoms[i] = self.need(w, Scope::Layer(i), input, s_compose)?;
        }
        self.unmade = geoms.iter().filter(|g| g.is_none()).count();

        // Each layer on its own from here to what's written.
        let gap = match piece.assembly {
            Assembly::Glued => None,
            Assembly::Spaced { gap } => Some(gap.get()),
        };
        let mut written: Vec<Option<Up>> = vec![None; n];
        let mut constructs: Vec<Option<Up>> = vec![None; n];
        for i in 0..n {
            let behind = i + 1 < n;
            let con_in = ConstructIn {
                outline: piece.outline.clone(),
                // With combs, only a backlit piece's back layer keeps its
                // circles: the diffuser's spacer stacks go behind them.
                spacers: gap.is_some()
                    && behind
                    && (!piece.make.combs || (piece.make.backlit && i == 0)),
                label: (piece.make.labels && behind).then(|| u32::try_from(i + 1).unwrap_or(0)),
                pins: gap.is_none() && piece.make.pins && behind,
            };
            constructs[i] = self.need(w, Scope::Layer(i), con_in, s_construct)?;
            if let (Some(layer), Some(on)) = (geoms[i].clone(), constructs[i].clone()) {
                let fin_in = FinalizeIn { layer, on };
                written[i] = self.need(w, Scope::Layer(i), fin_in, s_finalize)?;
            }
        }

        // S5: whether what's put on each layer is out of sight, Full LOD.
        let mut covers: Vec<Option<Up>> = vec![None; n];
        if lod == Lod::Full {
            for i in 0..n.saturating_sub(1) {
                let (Some(layer), Some(on)) = (geoms[i].clone(), constructs[i].clone()) else {
                    continue;
                };
                let fronts: Vec<(Up, i32)> = (i + 1..n)
                    .map_while(|j| {
                        // The gaps between plus the sheets in between.
                        let between = i32::try_from(j - i - 1).unwrap_or(0);
                        let sheets = s.thickness * between;
                        let depth = gap.map_or(0, |_| piece.gaps_between(i, j) + sheets);
                        written[j].clone().map(|front| (front, depth))
                    })
                    .collect();
                if fronts.len() == n - i - 1 {
                    let input = CoverIn { on, layer, fronts };
                    covers[i] = self.need(w, Scope::Layer(i), input, s_cover)?;
                }
            }
        }

        let mut validated: Vec<Option<Up>> = vec![None; n];
        if lod == Lod::Full {
            for i in 0..n {
                if let Some(wr) = written[i].clone() {
                    let input = ValidateLayerIn {
                        written: wr,
                        setup: setups[i].clone(),
                        islands: islands(piece, i),
                    };
                    validated[i] = self.need(w, Scope::Layer(i), input, s_validate_layer)?;
                }
            }
        }
        // S8: what each layer shows past the layers in front, from the front
        // one back, Full LOD.
        let mut reveals: Vec<Option<Up>> = vec![None; n];
        if lod == Lod::Full && n > 1 {
            for i in (0..n).rev() {
                let Some(layer) = written[i].clone() else {
                    break;
                };
                let input = RevealIn {
                    layer,
                    next: reveals.get(i + 1).cloned().flatten(),
                    front: reveals[n - 1].clone(),
                    outline: piece.outline.clone(),
                };
                reveals[i] = self.need(w, Scope::Layer(i), input, s_reveal)?;
                if reveals[i].is_none() {
                    break;
                }
            }
        }
        // S11: glued pairs, Full LOD (background checks and the glue engrave).
        let glued = gap.is_none() && lod == Lod::Full;
        let mut glues: Vec<Option<Up>> = vec![None; n];
        if glued {
            for i in 0..n.saturating_sub(1) {
                if let (Some(b), Some(f)) = (written[i].clone(), written[i + 1].clone()) {
                    let input = GlueIn { back: b, front: f };
                    glues[i] = self.need(w, Scope::Pair(i, i + 1), input, s_glue)?;
                }
            }
        }
        let mut meshes: Vec<Option<Up>> = vec![None; n];
        if self.meshes {
            for i in 0..n {
                // Where the glue goes is seen too, once it's worked out.
                let glue = glues[i].clone().filter(|_| piece.make.glue_map);
                let waits = glued && piece.make.glue_map && i + 1 < n && glue.is_none();
                if let Some(written) = written[i].clone().filter(|_| !waits) {
                    let input = Mesh2DIn { written, glue };
                    meshes[i] = self.need(w, Scope::Layer(i), input, s_mesh)?;
                }
            }
        }
        let missing = (0..n).any(|i| {
            geoms[i].is_none()
                || written[i].is_none()
                || (lod == Lod::Full && validated[i].is_none())
                || (self.meshes && meshes[i].is_none())
                || (glued && i + 1 < n && glues[i].is_none())
                || (lod == Lod::Full && i + 1 < n && (reveals[i].is_none() || covers[i].is_none()))
        });
        if missing {
            return Ok(Step::Pending(std::mem::take(&mut w.jobs)));
        }

        let mut issues = Vec::new();
        let mut layers = Vec::with_capacity(n);
        let mut pins = Vec::new();
        for (index, layer) in piece.layers.iter().enumerate() {
            let (Some(geom), Some(wr)) = (geoms[index].clone(), written[index].clone()) else {
                continue;
            };
            let mut findings: Vec<Finding> = covers[index]
                .as_ref()
                .map_or_else(Vec::new, |c| c.findings().to_vec());
            for _ in &geom.layer().failures {
                findings.push(Finding {
                    code: IssueCode::FeatureFailed,
                    at: Point::new(0, 0),
                    area: 0,
                });
            }
            // Glue coverage is about the layer glued on top of the one below.
            if let Some(g) = index.checked_sub(1).and_then(|b| glues[b].as_ref()) {
                findings.extend(g.glue().findings.iter().cloned());
            }
            if let Some(r) = reveals[index].as_ref().filter(|_| !deepens(piece, index)) {
                findings.extend(r.revealed().findings.iter().cloned());
            }
            if let Some(v) = &validated[index] {
                findings.extend(v.findings().iter().cloned());
                pins.extend([geom.key, wr.key]);
            }
            for finding in findings {
                issues.push(LayerIssue {
                    layer: layer.id,
                    index,
                    id: issue_id(layer.id, &finding)?,
                    finding,
                });
            }
            if let Some(m) = &meshes[index] {
                pins.push(m.key);
            }
            layers.push(LayerResult {
                id: layer.id,
                setup: setups[index].setup(),
                geom,
                written: wr,
                mesh: meshes[index].clone(),
                glue: glues[index].clone(),
            });
        }
        if lod == Lod::Full {
            // Pin the current rev's S3 and S7 at Full LOD (ARCHITECTURE §7).
            drop(self.cache.set_pinned(pins));
        }
        drop(self.cache.evict_to_budget());
        Ok(Step::Ready(Evaluation {
            lod,
            setup: s,
            layers,
            issues,
            computed: std::mem::take(&mut self.computed),
            keys: Vec::new(),
        }))
    }

    /// Evaluates `piece` at `lod` on this thread, running every job inline
    /// (the CLI; tests). The coordinator uses [`Evaluator::step`] instead.
    /// `profiles`: one wood's ([`ProfilesIn`]) or each layer's ([`Profiles`]).
    pub fn evaluate(
        &mut self,
        piece: &Piece,
        profiles: impl Into<Profiles>,
        lod: Lod,
    ) -> Result<Evaluation, EvalError> {
        self.computed.clear();
        let none = BTreeSet::new();
        let profiles = profiles.into();
        loop {
            match self.step(piece, &profiles, lod, &none)? {
                Step::Ready(e) => return Ok(e),
                Step::Pending(jobs) => {
                    for job in jobs {
                        self.complete(job.run())?;
                    }
                }
            }
        }
    }
}

fn issue_id(layer: LayerId, f: &Finding) -> Result<IssueId, CanonError> {
    let subject = Subject {
        layer: Some(layer),
        part: None,
        path: ElementPath::root().child(PathSeg::Layer(layer)),
    };
    // Value bucket: area in whole mm².
    IssueId::derive(
        f.code,
        &[subject],
        Some((f.at.x, f.at.y)),
        f.area / 1_000_000,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn a_title_is_scored_along_the_bottom_of_the_frame() {
        let um = |v: i32| Um::new_checked(i64::from(v)).unwrap();
        let round = Outline::Silhouette {
            w: um(200_000),
            h: um(200_000),
            frame: um(18_000),
            points: Arc::new(vec![
                (-100_000, -100_000),
                (100_000, -100_000),
                (100_000, 100_000),
                (-100_000, 100_000),
            ]),
            regions: Arc::new(Vec::new()),
        };
        // Round: the letters in the bottom of the 18 mm frame, inside the
        // outline and outside the window.
        let c = super::frame_title(&round, 18_000, "Hackney", true, 10).unwrap();
        assert!(c.len() >= 7, "{}", c.len());
        for k in &c {
            let p = k.start;
            let r = libm::hypot(f64::from(p.x), f64::from(p.y));
            assert!(
                p.y > 0 && (82_000.0..=100_000.0).contains(&r),
                "{p:?} at {r}"
            );
        }
        // Straight on a rectangle; too long for the frame is said.
        let s = super::frame_title(&round, 18_000, "Hackney", false, 10).unwrap();
        assert!(s.iter().all(|k| (82_000..=100_000).contains(&k.start.y)));
        // Even at the smallest capitals (2.5 mm) this won't go round.
        let long = "A very long place name that goes on and on round the frame ".repeat(3);
        assert!(super::frame_title(&round, 18_000, &long, true, 10).is_err());
    }

    use super::*;
    use ll_model::ids::BandId;
    use ll_model::profiles::FaceKerf;
    use ll_model::project::{Form, Layer, LayerRole, MakeOptions, ParamKey, ParamValue};
    use ll_model::units::Um;
    use std::collections::{BTreeMap, BTreeSet};

    pub(crate) fn um(v: i32) -> Um {
        Um::new_checked(i64::from(v)).unwrap()
    }

    pub(crate) fn profiles() -> ProfilesIn {
        let f = FaceKerf {
            top: um(220),
            bottom: um(120),
        };
        let k = AxisKerf { x: f, y: f };
        ProfilesIn {
            inner: k,
            release: k,
            min_width: 2_000,
            min_gap: 2_500,
            thickness: 3_000,
            grain_milli: 1_000,
            grain_along_x: true,
        }
    }

    fn band(id: u32, family: &str, params: &[(&str, i32)]) -> Arc<Band> {
        Arc::new(Band {
            id: BandId::new(id),
            family: family.to_owned(),
            params: params
                .iter()
                .map(|(k, v)| (ParamKey((*k).to_owned()), ParamValue::Len(um(*v))))
                .collect::<BTreeMap<_, _>>(),
            seed: 0,
        })
    }

    pub(crate) fn stack_piece(gap: i32) -> Piece {
        let spec = ll_gen::stack::StackSpec::test_120();
        let b = spec.back_lace();
        Piece {
            form: Form::ShadowBox,
            assembly: Assembly::Spaced { gap: um(gap) },
            gaps: Vec::new(),
            outline: Outline::Circle {
                diameter: um(spec.diameter),
            },
            layers: vec![
                Arc::new(Layer {
                    id: LayerId::new(1),
                    role: LayerRole::Back,
                    name: None,
                    bands: vec![band(
                        10,
                        "lace",
                        &[
                            ("petal_len", b.petal_len),
                            ("petal_width", b.petal_width),
                            ("ring_radius", b.ring_radius),
                            ("centre_hole", b.centre_hole),
                            ("hang_hole", b.hang_hole),
                            ("rim", b.rim),
                        ],
                    )],
                }),
                Arc::new(Layer {
                    id: LayerId::new(2),
                    role: LayerRole::Front,
                    name: None,
                    bands: vec![band(11, "frame", &[])],
                }),
            ],
            make: MakeOptions::default(),
            locks: BTreeSet::new(),
            next_id: 20,
        }
    }

    #[test]
    fn independent_stages_are_handed_out_together_and_never_twice() {
        let mut ev = Evaluator::new(64 << 20);
        let p = stack_piece(6_000);
        let none = BTreeSet::new();
        let Step::Pending(jobs) = ev.step(&p, &profiles().into(), Lod::Full, &none).unwrap() else {
            panic!("nothing is cached")
        };
        assert_eq!(jobs.len(), 1, "profiles first");
        for j in jobs {
            ev.complete(j.run()).unwrap();
        }
        let Step::Pending(jobs) = ev.step(&p, &profiles().into(), Lod::Full, &none).unwrap() else {
            panic!("compose is next")
        };
        let stages: Vec<StageId> = jobs.iter().map(|j| j.stage).collect();
        // Both layers compose at once, and what goes on them (which only
        // the outline says) is ready too.
        let (compose, construct) = (StageId::Compose, StageId::Construct);
        assert_eq!(stages, vec![compose, compose, construct, construct]);
        // In flight: not handed out again.
        let flying: BTreeSet<StageKey> = jobs.iter().map(|j| j.key).collect();
        let Step::Pending(again) = ev.step(&p, &profiles().into(), Lod::Full, &flying).unwrap()
        else {
            panic!("still waiting")
        };
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn a_panicking_job_reports_instead_of_unwinding() {
        let job = Job {
            key: StageKey([0; 32]),
            stage: StageId::Compose,
            cancel: Arc::new(AtomicBool::new(false)),
            work: Box::new(|| panic!("boom")),
        };
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let done = job.run();
        std::panic::set_hook(hook);
        assert_eq!(done.result.unwrap_err(), EvalError::Panicked);
    }

    #[test]
    fn meshes_cover_each_layer_exactly_when_asked_for() {
        let p = stack_piece(6_000);
        let plain = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        assert!(plain.layers.iter().all(|l| l.mesh.is_none()));
        let e = Evaluator::new(64 << 20)
            .with_meshes()
            .evaluate(&p, profiles(), Lod::Coarse)
            .unwrap();
        for l in &e.layers {
            let mesh = l.mesh.as_ref().unwrap().mesh();
            let material = &l.written.written().material;
            assert!(mesh.triangles() > 100);
            assert_eq!(
                mesh.area2().abs(),
                ll_core::ops::total_area2(material).abs()
            );
        }
    }

    /// What's burnt into a layer is drawn: its scored lines and engraved
    /// areas, and where the glue goes once that's worked out.
    #[test]
    fn what_is_burnt_into_a_layer_is_drawn() {
        use ll_gen::recipe::{Wood, mandala_piece, with_texture};
        let mut p = with_texture(
            mandala_piece(3, 160_000, 6_000, Wood::PLY),
            ll_gen::texture::Kind::Halftone,
            ll_gen::texture::Tone::Flat,
        );
        let faces = |p: &Piece, lod| {
            let e = Evaluator::new(64 << 20)
                .with_meshes()
                .evaluate(p, profiles(), lod)
                .unwrap();
            let burnt = |l: &LayerResult| {
                let (w, face) = (l.written.written(), l.mesh.as_ref().unwrap().face());
                assert_eq!(face.wood, triangulate(&w.material));
                (
                    face.burnt.area2().abs(),
                    burnt(&w.engrave, &w.score).area2().abs(),
                )
            };
            e.layers.iter().map(burnt).collect::<Vec<_>>()
        };
        for lod in [Lod::Coarse, Lod::Full] {
            let all = faces(&p, lod);
            assert!(all[0].0 > 0 && all[1].0 > 0, "{all:?}");
            assert!(
                all.iter().all(|(drawn, written)| drawn == written),
                "{all:?}"
            );
        }
        // Glued, with the places for the glue engraved: more on all but the
        // front, which nothing's glued to.
        p.assembly = Assembly::Glued;
        p.make.glue_map = true;
        let all = faces(&p, Lod::Full);
        let [back, middle, front] = all[..] else {
            panic!("{all:?}");
        };
        assert!(back.0 > back.1 && middle.0 > middle.1, "{all:?}");
        assert_eq!(front.0, front.1);
    }

    #[test]
    fn an_engrave_texture_shows_only_where_the_back_is_in_view() {
        use ll_gen::recipe::{Wood, mandala_piece, with_texture};
        let plain = mandala_piece(3, 160_000, 6_000, Wood::PLY);
        let p = with_texture(
            plain.clone(),
            ll_gen::texture::Kind::Halftone,
            ll_gen::texture::Tone::Flat,
        );
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let back = e.layers[0].written.written();
        let a = ll_core::ops::total_area2(&back.engrave);
        assert!(a > 0, "the back is engraved");
        // On its own wood, 0.5 mm clear of every edge.
        let inset = offset(&back.material, -ENGRAVE_CLEAR + 20, TOL_FULL).unwrap();
        let off = boolean(&back.engrave, &inset, Bool::Difference).unwrap();
        assert!(ll_core::ops::total_area2(&off) < a / 1_000);
        // Never under the wood of the layer in front.
        let front = &e.layers[1].written.written().material;
        let hidden = boolean(&back.engrave, front, Bool::Intersect).unwrap();
        assert!(ll_core::ops::total_area2(&hidden) < a / 1_000);
        // Only the back: the other layers are untouched.
        for l in &e.layers[1..] {
            assert!(l.written.written().engrave.is_empty());
        }
        let without = Evaluator::new(64 << 20)
            .evaluate(&plain, profiles(), Lod::Full)
            .unwrap();
        assert_eq!(without.layers[0].written.written().material, back.material);
    }

    /// A disc held in the middle of a hole by a bar just a wall wide, and a
    /// drawn shape's frame that cuts the bar half way: the disc still hangs
    /// on the frame, whichever way the bar runs (its sides are rounded to
    /// whole µm, so it's sometimes a hair wider than a wall).
    #[test]
    fn a_bar_a_wall_wide_still_holds_where_a_frame_cuts_it() {
        use ll_core::bridge::{Span, bar, cut_holes};
        let ring = |r: i32, t: i32| flatten(&disc(Point::new(0, 0), r), t);
        let positive = |mut r: Vec<Point>| {
            if area2(&r) < 0 {
                r.reverse();
            }
            vec![r]
        };
        for (min_width, t) in [(2_000, 10), (2_500, 10), (2_000, 50)] {
            let mut setup = resolve_profiles(&profiles());
            setup.min_width = min_width;
            let wall = min_width + 1_000;
            let rc = setup.min_gap / 2 + 2 * t;
            let area = vec![positive(ring(35_000, t))];
            let frame = vec![positive(ring(48_000, t))];
            let hole = boolean(
                &[positive(ring(50_000, t))],
                &[positive(ring(12_000, t))],
                Bool::Difference,
            )
            .unwrap();
            for deg in (0..360).step_by(7) {
                let a = f64::from(deg).to_radians();
                let at = |r: f64| (r * libm::cos(a), r * libm::sin(a));
                let span = Span {
                    a: at(11_900.0),
                    b: at(50_100.0),
                    len: 38_200.0,
                };
                let min = ll_gen::web::HOLE_MIN;
                let holes = cut_holes(&hole, &[bar(&span, wall)], wall, rc, min, t).unwrap();
                let (cut, _) = clip_to(&holes, &area, wall, setup, t).unwrap();
                let wood = boolean(&frame, &cut, Bool::Difference).unwrap();
                assert_eq!(wood.len(), 1, "{deg}°, walls {wall}, to {t} µm");
                assert!(!cut.is_empty(), "{deg}°, walls {wall}, to {t} µm");
            }
        }
    }

    #[test]
    fn the_test_stack_evaluates_clean() {
        let mut ev = Evaluator::new(64 << 20);
        let e = ev
            .evaluate(&stack_piece(6_000), profiles(), Lod::Full)
            .unwrap();
        assert!(e.issues.is_empty(), "{:?}", e.issues);
        assert_eq!(e.layers.len(), 2);
        assert_eq!(
            e.layers[0].written.written().score.len(),
            6,
            "4 spacer locators and the \"1\" label (2 strokes) on the back"
        );
        assert!(
            e.layers[1].written.written().score.is_empty(),
            "none on the front"
        );
    }

    #[test]
    fn a_second_evaluation_is_served_from_the_cache() {
        let mut ev = Evaluator::new(64 << 20);
        let p = stack_piece(6_000);
        let first = ev.evaluate(&p, profiles(), Lod::Full).unwrap();
        assert!(first.computed.len() >= 9, "{:?}", first.computed);
        let again = ev.evaluate(&p, profiles(), Lod::Full).unwrap();
        assert!(again.computed.is_empty(), "{:?}", again.computed);
    }

    #[test]
    fn editing_the_front_checks_the_back_again_but_doesnt_make_it_again() {
        let mut ev = Evaluator::new(64 << 20);
        let p = stack_piece(6_000);
        ev.evaluate(&p, profiles(), Lod::Full).unwrap();
        let mut edited = p.clone();
        edited.layers[1] = Arc::new(Layer {
            bands: vec![band(11, "frame", &[("band", 18_000)])],
            ..(*p.layers[1]).clone()
        });
        let e = ev.evaluate(&edited, profiles(), Lod::Full).unwrap();
        let count = |s| e.computed.iter().filter(|&&c| c == s).count();
        assert_eq!(count(StageId::Compose), 1, "only the front recomposes");
        assert_eq!(count(StageId::Finalize), 1, "and only it is written anew");
        let checks = (count(StageId::Cover), count(StageId::Reveal));
        assert_eq!(checks, (1, 2), "but what shows of the back may change");
        assert_eq!(count(StageId::Construct), 0, "the outline is the same");
        assert_eq!(count(StageId::ResolveProfiles), 0);
    }

    #[test]
    fn a_deep_gap_reports_visible_spacers_with_stable_ids() {
        let mut ev = Evaluator::new(64 << 20);
        let e = ev
            .evaluate(&stack_piece(24_000), profiles(), Lod::Full)
            .unwrap();
        let shows: Vec<_> = e
            .issues
            .iter()
            .filter(|i| i.finding.code == IssueCode::FeatureVisible)
            .collect();
        assert_eq!(shows.len(), 5, "4 spacers and the label");
        assert!(shows.iter().all(|i| i.index == 0));
        let again = Evaluator::new(64 << 20)
            .evaluate(&stack_piece(24_000), profiles(), Lod::Full)
            .unwrap();
        assert_eq!(
            e.issues.iter().map(|i| i.id).collect::<Vec<_>>(),
            again.issues.iter().map(|i| i.id).collect::<Vec<_>>()
        );
    }

    #[test]
    fn bridging_layers_read_the_front_unless_they_step_a_nested_tunnel() {
        use ll_gen::recipe::{Wood, chladni_piece, mandala_piece, ripple_piece, shape_piece};
        let reads = |p: &Piece| -> Vec<bool> {
            p.layers
                .windows(2)
                .map(|w| reads_front(&w[0].bands, &w[1].bands))
                .collect()
        };
        let (d, gap, wood) = (200_000, 6_000, Wood::PLY);
        // Ripples and shape tunnels open wider toward the front: nothing
        // behind can hide, so no layer waits.
        let ripples = ripple_piece(5, d, gap, wood, 6);
        assert_eq!(reads(&ripples), [false; 4]);
        // As they do in a saved piece, whose ripples are cut at a level.
        let mut levels = ripples.clone();
        for (layer, level) in levels.layers.iter_mut().zip([600, 450, 300, 150, 0]) {
            let band = Arc::make_mut(&mut Arc::make_mut(layer).bands[0]);
            let key = |k: &str| ll_model::project::ParamKey(k.to_owned());
            band.params.remove(&key("open"));
            let level = ll_model::project::ParamValue::Int(level);
            band.params.insert(key("level"), level);
        }
        assert_eq!(reads(&levels), [false; 4]);
        // One of each beside the other: there's no telling which is wider.
        levels.layers[2] = Arc::clone(&ripples.layers[2]);
        assert_eq!(reads(&levels), [false, true, true, false]);
        let mut turned = ripples;
        turned.layers.reverse();
        assert_eq!(reads(&turned), [true; 4]);
        let tunnel = shape_piece(5, d, gap, wood, None);
        assert_eq!(reads(&tunnel), [false; 4]);
        // Chladni layers are different figures: every one reads the front.
        assert_eq!(reads(&chladni_piece(5, d, gap, wood)), [true; 4]);
        // A shape tunnel turned round (windows shrinking toward the front)
        // reads it too.
        let mut back_to_front = tunnel;
        back_to_front.layers.reverse();
        assert_eq!(reads(&back_to_front), [true; 4]);
        // Families that don't bridge never wait.
        assert_eq!(reads(&mandala_piece(4, d, gap, wood)), [false; 3]);
    }

    #[test]
    fn a_bridging_layer_is_keyed_on_the_layer_in_front() {
        // Change only the front layer: a Chladni back layer (it reads the
        // front) is made again; a ripple's (a nested step, still one with
        // its front opened wider) isn't, but turned it's another figure.
        use ll_gen::recipe::{Wood, chladni_piece, ripple_piece};
        use ll_model::project::{ParamKey, ParamValue};
        let back_key = |p: &Piece| {
            let e = Evaluator::new(256 << 20)
                .evaluate(p, profiles(), Lod::Coarse)
                .unwrap();
            e.keys
                .iter()
                .find(|(s, sc, _)| *s == StageId::Compose && *sc == Scope::Layer(0))
                .map(|k| k.2)
                .unwrap()
        };
        let front = |mut p: Piece, k: &str, v: i64| {
            let layer = Arc::make_mut(&mut p.layers[1]);
            let b = Arc::make_mut(&mut layer.bands[0]);
            b.params.insert(ParamKey(k.to_owned()), ParamValue::Int(v));
            p
        };
        let chladni = chladni_piece(2, 120_000, 6_000, Wood::PLY);
        assert_ne!(
            back_key(&chladni),
            back_key(&front(chladni.clone(), "turn", 7_000))
        );
        let ripple = ripple_piece(2, 120_000, 6_000, Wood::PLY, 6);
        assert_eq!(
            back_key(&ripple),
            back_key(&front(ripple.clone(), "open", 700))
        );
        assert_ne!(
            back_key(&ripple),
            back_key(&front(ripple.clone(), "turn", 7_000))
        );
    }

    #[test]
    fn glued_stacks_get_two_hidden_pin_holes_behind_the_front() {
        let holes = |pins: bool| {
            let mut p = stack_piece(6_000);
            p.assembly = Assembly::Glued;
            p.make.pins = pins;
            let e = Evaluator::new(64 << 20)
                .evaluate(&p, profiles(), Lod::Full)
                .unwrap();
            let count = |i: usize| -> usize {
                e.layers[i]
                    .written
                    .written()
                    .material
                    .iter()
                    .map(|s| s.len() - 1)
                    .sum()
            };
            let visible = e
                .issues
                .iter()
                .filter(|i| i.finding.code == IssueCode::FeatureVisible)
                .count();
            (count(0), count(1), visible)
        };
        let (back, front, _) = holes(false);
        let (back_p, front_p, visible) = holes(true);
        assert_eq!(back_p, back + 2, "two pin holes in the back layer");
        assert_eq!(front_p, front, "none in the front");
        assert_eq!(visible, 0, "the pins hide behind the front's rim");
    }

    #[test]
    fn what_shows_of_a_layer_is_what_the_ones_in_front_leave_open() {
        // A web behind the lace and the frame.
        let mut p = stack_piece(6_000);
        p.layers.insert(
            0,
            Arc::new(Layer {
                id: LayerId::new(9),
                role: LayerRole::Back,
                name: None,
                bands: vec![band(12, "web", &[])],
            }),
        );
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        let wood = |i: usize| &e.layers[i].written.written().material;
        let (mut next, mut front): (Option<Up>, Option<Up>) = (None, None);
        for i in (0..3).rev() {
            let input = RevealIn {
                layer: e.layers[i].written.clone(),
                next: next.clone(),
                front: front.clone(),
                outline: p.outline.clone(),
            };
            let out = reveal(&input).unwrap();
            if let Some(before) = &next {
                let in_front: Vec<Shape> = (i + 1..3).flat_map(|j| wood(j).clone()).collect();
                let bare = boolean(wood(i), &in_front, Bool::Difference).unwrap();
                let area = |s: &[Shape]| ll_core::ops::total_area2(s) / 2;
                let bare = area(&bare);
                let shows = area(&before.revealed().open) - area(&out.open);
                assert!(bare > 500_000_000, "layer {i}: {bare} µm²");
                assert!((bare - shows).abs() < 1_000_000, "{bare}, {shows}");
            }
            next = Some(Up {
                key: StageKey([0; 32]),
                value: Arc::new(Output::Reveal(out)),
            });
            front = front.or_else(|| next.clone());
        }
    }

    #[test]
    fn pins_are_150_degrees_apart_inside_the_rim() {
        let o = Outline::Circle {
            diameter: um(260_000),
        };
        let c = pin_centres(&o);
        assert_eq!(c.len(), 2);
        let r = 130_000 - SPACER.1;
        assert_eq!(c[0], Point::new(r, 0));
        let r2 = i64::from(c[1].x).pow(2) + i64::from(c[1].y).pow(2);
        assert!(
            (r2 - i64::from(r).pow(2)).abs() <= 2 * i64::from(r),
            "on the circle"
        );
        assert!(c[1].x < 0 && c[1].y > 0, "lower left (y down)");
    }

    #[test]
    fn coarse_lod_skips_full_validation_and_uses_its_own_keys() {
        let mut ev = Evaluator::new(64 << 20);
        let p = stack_piece(6_000);
        let coarse = ev.evaluate(&p, profiles(), Lod::Coarse).unwrap();
        assert!(!coarse.complete());
        let checks = [StageId::Cover, StageId::Reveal, StageId::ValidateLayer];
        assert!(!checks.iter().any(|c| coarse.computed.contains(c)));
        let full = ev.evaluate(&p, profiles(), Lod::Full).unwrap();
        assert!(
            full.computed.contains(&StageId::Compose),
            "coarse results aren't reused"
        );
    }

    #[test]
    fn an_unknown_family_is_a_hard_issue() {
        let mut p = stack_piece(6_000);
        p.layers[1] = Arc::new(Layer {
            bands: vec![band(11, "spectre", &[])],
            ..(*p.layers[1]).clone()
        });
        let e = Evaluator::new(64 << 20)
            .evaluate(&p, profiles(), Lod::Full)
            .unwrap();
        assert!(
            e.issues
                .iter()
                .any(|i| i.finding.code == IssueCode::FeatureFailed && i.index == 1)
        );
    }
}

/// Key completeness (ARCHITECTURE §4): each model change changes the key of
/// exactly the stages whose inputs (transitively) contain it, and no others.
/// A missed key would serve stale geometry; an extra one wastes work.
#[cfg(test)]
mod key_completeness {
    use super::tests::{profiles, stack_piece};
    use super::*;
    use ll_model::project::{Layer, LayerRole, MakeOptions, ParamKey, ParamValue};
    use ll_model::units::Um;
    use std::collections::BTreeMap;

    type Keys = BTreeMap<(StageId, Scope), StageKey>;
    type Ref = (StageId, Scope);

    fn keys(piece: &Piece, p: impl Into<Profiles>) -> Keys {
        let e = Evaluator::new(64 << 20)
            .with_meshes()
            .evaluate(piece, p, Lod::Full)
            .unwrap();
        let mut map = Keys::new();
        for (stage, scope, key) in e.keys {
            map.insert((stage, scope), key);
        }
        map
    }

    const PER_LAYER: [StageId; 6] = [
        StageId::Compose,
        StageId::Construct,
        StageId::Finalize,
        StageId::Reveal,
        StageId::ValidateLayer,
        StageId::Mesh2D,
    ];
    const BACK: usize = 0;
    const FRONT: usize = 1;

    fn on(layer: usize, stages: &[StageId]) -> Vec<Ref> {
        stages.iter().map(|&s| (s, Scope::Layer(layer))).collect()
    }

    /// Everything from `first` on of a layer (what goes on it, or its
    /// pattern), and what looks at the back through the front.
    fn from(first: StageId, layer: usize) -> Vec<Ref> {
        let then = [
            StageId::Finalize,
            StageId::Reveal,
            StageId::ValidateLayer,
            StageId::Mesh2D,
        ];
        let through = [StageId::Cover, StageId::Reveal];
        [on(layer, &[first]), on(layer, &then), on(BACK, &through)].concat()
    }

    fn set_band_param(piece: &mut Piece, layer: usize, key: &str, v: ParamValue) {
        let l = &piece.layers[layer];
        let mut band = (*l.bands[0]).clone();
        band.params.insert(ParamKey(key.to_owned()), v);
        piece.layers[layer] = Arc::new(Layer {
            bands: vec![Arc::new(band)],
            ..(**l).clone()
        });
    }

    fn um(v: i32) -> Um {
        Um::new_checked(i64::from(v)).unwrap()
    }

    #[test]
    fn every_field_changes_exactly_the_stages_that_read_it() {
        let base_piece = stack_piece(6_000);
        let base_profiles = profiles();
        let base = keys(&base_piece, base_profiles);
        // Sanity: every stage instance is there, and no two share a key.
        // Profiles, the stages of each layer, and whether what's on the back
        // is out of sight.
        assert_eq!(base.len(), 1 + 2 * PER_LAYER.len() + 1);
        let unique: BTreeSet<&StageKey> = base.values().collect();
        assert_eq!(unique.len(), base.len(), "two stages share a key");

        // Where spacers, pins and numbers go follows from the outline alone.
        let all: Vec<_> = base
            .keys()
            .copied()
            .filter(|&(stage, _)| stage != StageId::Construct)
            .collect();
        type Mutation = Box<dyn Fn(&mut Piece, &mut ProfilesIn)>;
        type Case = (&'static str, Mutation, Vec<Ref>);
        let cases: Vec<Case> = vec![
            (
                "profile: minimum width",
                Box::new(|_, p| p.min_width += 100),
                all.clone(),
            ),
            (
                "profile: stock thickness",
                Box::new(|_, p| p.thickness += 100),
                all.clone(),
            ),
            (
                "front band parameter",
                Box::new(|pc, _| set_band_param(pc, FRONT, "band", ParamValue::Len(um(17_000)))),
                from(StageId::Compose, FRONT),
            ),
            (
                "back band parameter",
                Box::new(|pc, _| set_band_param(pc, BACK, "petals", ParamValue::Int(10))),
                from(StageId::Compose, BACK),
            ),
            (
                "back band seed",
                Box::new(|pc, _| {
                    let l = &pc.layers[BACK];
                    let mut band = (*l.bands[0]).clone();
                    band.seed += 1;
                    pc.layers[BACK] = Arc::new(Layer {
                        bands: vec![Arc::new(band)],
                        ..(**l).clone()
                    });
                }),
                from(StageId::Compose, BACK),
            ),
            (
                "spacer gap",
                Box::new(|pc, _| pc.assembly = Assembly::Spaced { gap: um(9_000) }),
                // The spacers stay put, but show from further to the side.
                on(BACK, &[StageId::Cover]),
            ),
            (
                "spaced → glued",
                Box::new(|pc, _| pc.assembly = Assembly::Glued),
                // No spacers any more: their circles go.
                from(StageId::Construct, BACK),
            ),
            (
                "outline diameter",
                Box::new(|pc, _| {
                    pc.outline = Outline::Circle {
                        diameter: um(110_000),
                    };
                }),
                base.keys()
                    .copied()
                    .filter(|&k| k != (StageId::ResolveProfiles, Scope::Piece))
                    .collect(),
            ),
            (
                "non-geometric: layer role",
                Box::new(|pc, _| {
                    pc.layers[BACK] = Arc::new(Layer {
                        role: LayerRole::Body,
                        ..(*pc.layers[BACK]).clone()
                    });
                }),
                Vec::new(),
            ),
            (
                "labels off: the back loses its \"1\"",
                Box::new(|pc, _| {
                    pc.make = MakeOptions {
                        labels: false,
                        ..pc.make.clone()
                    };
                }),
                from(StageId::Construct, BACK),
            ),
            (
                "non-geometric while spaced: pins / glue map options and ids",
                Box::new(|pc, _| {
                    pc.make = MakeOptions {
                        pins: !pc.make.pins,
                        glue_map: !pc.make.glue_map,
                        ..pc.make.clone()
                    };
                    pc.next_id += 7;
                }),
                Vec::new(),
            ),
        ];
        for (name, mutate, expected) in cases {
            let (mut pc, mut p) = (base_piece.clone(), base_profiles);
            mutate(&mut pc, &mut p);
            let after = keys(&pc, p);
            let changed: BTreeSet<_> = base
                .iter()
                .filter(|(k, v)| after.get(*k) != Some(*v))
                .map(|(k, _)| *k)
                .collect();
            let expected: BTreeSet<_> = expected.into_iter().collect();
            assert_eq!(changed, expected, "{name}");
        }
    }

    /// A layer in another wood is worked out and checked as in a piece all
    /// of that wood, and leaves the others as they are.
    #[test]
    fn a_layer_goes_by_the_rules_of_its_own_wood() {
        let piece = stack_piece(6_000);
        let ply = profiles();
        let walnut = ProfilesIn {
            min_width: 2_200,
            grain_milli: 1_500,
            ..ply
        };
        let mixed = Profiles {
            own: ply,
            of_layer: [(piece.layers[FRONT].id, walnut)].into(),
        };
        let mut all = keys(&piece, &mixed);
        assert_eq!(
            all.remove(&(StageId::ResolveProfiles, Scope::Layer(FRONT))),
            keys(&piece, walnut).remove(&(StageId::ResolveProfiles, Scope::Piece))
        );
        let (one, other) = (keys(&piece, ply), keys(&piece, walnut));
        assert_eq!(all.len(), one.len());
        // Whether what's on the back shows through the front is the business
        // of both.
        let through = [StageId::Cover, StageId::Reveal];
        for (at, key) in all {
            let (stage, scope) = at;
            let same_as = match scope {
                Scope::Layer(BACK) if through.contains(&stage) => {
                    assert!(one[&at] != key && other[&at] != key, "{at:?}");
                    continue;
                }
                Scope::Layer(FRONT) => &other,
                _ => &one,
            };
            assert_eq!(same_as[&at], key, "{at:?}");
        }
        let e = Evaluator::new(64 << 20)
            .evaluate(&piece, &mixed, Lod::Coarse)
            .unwrap();
        assert!(e.is_for(&mixed));
        assert!(!e.is_for(&ply.into()) && !e.is_for(&walnut.into()));
        assert_eq!(e.layers[FRONT].setup.min_width, 2_200);
        assert_eq!(e.layers[BACK].setup, e.setup);
    }
}
