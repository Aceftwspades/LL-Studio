//! The styles a new piece can start from, and the piece each makes
//! ([`make`]) from a [`Recipe`]: the New piece window's choices, kept with
//! the project so the piece can be made again live.
//!
//! A recipe names its style by [`Style::id`]. The ids are in saved
//! projects: never change one, and never give an old one to a new style.

use crate::choice::Chosen;
use crate::recipe::{self, Wood};
use ll_model::project::{Assembly, Outline, Piece, Region};
use ll_model::recipe::{Choices, Layout, Recipe};
use ll_model::units::Um;
use std::sync::Arc;

/// The gap between a new piece's layers, µm: two 3 mm spacers.
pub const GAP: i32 = 6_000;
/// The largest circle a style's settings are for, µm (a 12 in sheet's).
const LARGEST: i32 = 290_000;
/// A rectangle's corner radius, µm.
const CORNER: i32 = 12_000;

/// A new piece's design style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Flower of Life back, twisted web laces.
    Lace,
    /// Polygon windows turning layer by layer.
    Vortex,
    /// Straight spokes shared by every layer (made for gluing).
    Aligned,
    /// Banded rosettes, motifs changing layer to layer.
    Rosette,
    /// A one-layer rosette ornament (cut as a set).
    Ornament,
    /// Islamic star lace layers.
    Islamic,
    /// Organic Voronoi lace layers.
    Voronoi,
    /// Voronoi lace on a sunflower's spiral.
    Sunflower,
    /// Rosette layers with crossing curve (guilloché and spiral) bands.
    Guilloche,
    /// Apollonian circle packings.
    Apollonian,
    /// Doyle spirals.
    Doyle,
    /// Dot fields, fine at the back, large at the front.
    Bokeh,
    /// A kumiko lattice: the pattern on the front, its frame behind.
    Kumiko,
    /// Moiré: gratings offset layer to layer.
    Moire,
    /// A Sierpinski carpet, a level deeper per layer back.
    Fractal,
    /// Two complementary bulged checkerboards.
    OpArt,
    /// A tunnel of escape-time windows down onto a Julia set.
    Julia,
    /// A Chladni figure per layer, coarse to fine.
    Chladni,
    /// Interference crests cut to a level per layer.
    Ripple,
    /// An SDF shape's iso-level windows, growing toward the front.
    Shape,
    /// A folk paper-cut preset's windows, growing toward the front.
    Folk,
    /// A landscape scene: mountains and hills under seeded skylines.
    Landscape,
    /// Theta mazes, coarse in front of fine.
    Maze,
    /// De Bruijn's rhomb tilings (quasicrystals), one on every layer.
    Quasicrystal,
    /// A coral pattern grown by reaction–diffusion.
    Reaction,
    /// Wreaths of L-system trees round the rim.
    Lsystem,
    /// Celtic interlace: Turk's-head knots.
    Knot,
    /// Gothic tracery: rose windows.
    Tracery,
    /// Art deco sunbursts.
    Deco,
    /// Hyperbolic {p, q} tilings.
    Hyperbolic,
    /// Organic growth: leaf venations.
    Growth,
    /// Isohedral tessellations.
    Isohedral,
    /// Region fills.
    RegionFill,
    /// Single-line kolams.
    Kolam,
    /// A glued topographic relief.
    Topo,
    /// A photo's light and shade.
    Photo,
}

impl Style {
    /// Every style, in the New piece window's order.
    pub const ALL: [Style; 36] = [
        Style::Lace,
        Style::Rosette,
        Style::Islamic,
        Style::Voronoi,
        Style::Sunflower,
        Style::Guilloche,
        Style::Apollonian,
        Style::Doyle,
        Style::Bokeh,
        Style::Kumiko,
        Style::Moire,
        Style::Fractal,
        Style::Julia,
        Style::Chladni,
        Style::Ripple,
        Style::Shape,
        Style::Folk,
        Style::Landscape,
        Style::Maze,
        Style::Quasicrystal,
        Style::Reaction,
        Style::Lsystem,
        Style::Knot,
        Style::Tracery,
        Style::Deco,
        Style::Hyperbolic,
        Style::Growth,
        Style::Isohedral,
        Style::RegionFill,
        Style::Kolam,
        Style::Topo,
        Style::Photo,
        Style::OpArt,
        Style::Vortex,
        Style::Aligned,
        Style::Ornament,
    ];

    /// Its id in saved projects (and `ll-cli mandala --style`, where the
    /// command line has it).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Style::Lace => "lace",
            Style::Vortex => "vortex",
            Style::Aligned => "aligned",
            Style::Rosette => "rosette",
            Style::Ornament => "ornament",
            Style::Islamic => "islamic",
            Style::Voronoi => "voronoi",
            Style::Sunflower => "sunflower",
            Style::Guilloche => "guilloche",
            Style::Apollonian => "apollonian",
            Style::Doyle => "doyle",
            Style::Bokeh => "bokeh",
            Style::Kumiko => "kumiko",
            Style::Moire => "moire",
            Style::Fractal => "fractal",
            Style::OpArt => "opart",
            Style::Julia => "julia",
            Style::Chladni => "chladni",
            Style::Ripple => "ripple",
            Style::Shape => "shape",
            Style::Folk => "folk",
            Style::Landscape => "landscape",
            Style::Maze => "maze",
            Style::Quasicrystal => "quasicrystal",
            Style::Reaction => "reaction",
            Style::Lsystem => "lsystem",
            Style::Knot => "knot",
            Style::Tracery => "tracery",
            Style::Deco => "deco",
            Style::Hyperbolic => "hyperbolic",
            Style::Growth => "growth",
            Style::Isohedral => "isohedral",
            Style::RegionFill => "regionfill",
            Style::Kolam => "kolam",
            Style::Topo => "topo",
            Style::Photo => "photo",
        }
    }

    /// The style with this id.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Its name in the app.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Style::Lace => "Lace mandala",
            Style::Vortex => "Vortex",
            Style::Aligned => "Aligned spokes",
            Style::Rosette => "Rosette",
            Style::Ornament => "Ornament",
            Style::Islamic => "Islamic stars",
            Style::Voronoi => "Voronoi",
            Style::Sunflower => "Sunflower",
            Style::Guilloche => "Guilloché",
            Style::Apollonian => "Apollonian",
            Style::Doyle => "Doyle spirals",
            Style::Bokeh => "Bokeh",
            Style::Kumiko => "Kumiko",
            Style::Moire => "Moiré",
            Style::Fractal => "Fractal",
            Style::OpArt => "Op art",
            Style::Julia => "Julia tunnel",
            Style::Chladni => "Chladni figures",
            Style::Ripple => "Ripples",
            Style::Shape => "Shape contours",
            Style::Folk => "Folk paper-cut",
            Style::Landscape => "Landscape",
            Style::Maze => "Maze",
            Style::Quasicrystal => "Quasicrystal",
            Style::Reaction => "Reaction–diffusion",
            Style::Lsystem => "L-system wreath",
            Style::Knot => "Celtic knot",
            Style::Tracery => "Rose window",
            Style::Deco => "Art deco sunburst",
            Style::Hyperbolic => "Hyperbolic tiling",
            Style::Growth => "Leaf veins",
            Style::Isohedral => "Isohedral tiling",
            Style::RegionFill => "Region fills",
            Style::Kolam => "Kolam",
            Style::Topo => "Topographic relief",
            Style::Photo => "Photo",
        }
    }

    /// What it looks like, in a line.
    #[must_use]
    pub const fn about(self) -> &'static str {
        match self {
            Style::Lace => {
                "Rings of fine twisted webbing, deeper toward the middle, with a Flower of Life at the back."
            }
            Style::Rosette => {
                "Bands of petals, stars and arches, with another motif on every layer."
            }
            Style::Islamic => "Interlaced star patterns, as on tiled walls and carved screens.",
            Style::Voronoi => {
                "An organic net, like cells under a microscope or a dragonfly's wing."
            }
            Style::Sunflower => "A net laid out along the spirals of a sunflower's head.",
            Style::Guilloche => {
                "Crossing waves and spirals, as engraved on banknotes and watch dials."
            }
            Style::Apollonian => "Circles packed between circles, smaller and smaller.",
            Style::Doyle => {
                "Spirals of round holes growing outwards, each a stepped bowl you look down into."
            }
            Style::Bokeh => {
                "Discs large and small, one layer behind another, like lights out of focus."
            }
            Style::Kumiko => "The hemp-leaf lattice of Japanese screens, on its frame.",
            Style::Moire => "Fine gratings one behind another: the bands move as you walk past.",
            Style::Fractal => {
                "Squares within squares: the smallest are shallow, the largest go deepest."
            }
            Style::OpArt => {
                "A checkerboard that seems to bulge, on two layers that fill each other's gaps."
            }
            Style::Julia => "Smooth windows, one inside another, down onto a Julia set.",
            Style::Chladni => {
                "The lines that sand gathers in on a ringing plate, a higher note on every layer."
            }
            Style::Ripple => {
                "Rings from drops in still water, each layer cut at another height of the waves."
            }
            Style::Shape => "One shape's outline, growing step by step toward the front.",
            Style::Folk => "Petals and dots, as in Polish paper-cuts, opening toward the front.",
            Style::Landscape => {
                "A sun and birds over mountains and wooded hills, stained darker toward the front."
            }
            Style::Maze => "Round mazes one behind another, the coarse one in front.",
            Style::Quasicrystal => {
                "A star of diamonds that never quite repeats, each ring sunk to its own depth."
            }
            Style::Reaction => {
                "Winding shapes like brain coral, grown in a simulated chemical reaction."
            }
            Style::Lsystem => "A ring of little trees, grown branch by branch from a rule.",
            Style::Knot => "Celtic ribbons woven over and under each other, ring inside ring.",
            Style::Tracery => {
                "The stone tracery of a gothic rose window. Lit from behind, it glows like one."
            }
            Style::Deco => "Fans and chevrons from the 1920s, spread like a sunburst.",
            Style::Hyperbolic => {
                "Tiles that shrink toward the edge, endlessly many in one circle, each ring at its own depth."
            }
            Style::Growth => "Veins branching out to the edge, as in a leaf held up to the light.",
            Style::Isohedral => {
                "One curved tile that fits copies of itself without a gap, sunk to different depths."
            }
            Style::RegionFill => {
                "The piece split into parts, each with its own pattern at its own depth."
            }
            Style::Kolam => {
                "Looping lines round a grid of dots, as drawn on South Indian doorsteps."
            }
            Style::Topo => "Land cut along its contour lines, higher toward the front.",
            Style::Photo => {
                "Your own photo in layers: its light parts come forward, its shadows lie deep."
            }
            Style::Vortex => {
                "Polygon windows, each turned a little from the last: a twisting shaft to the back."
            }
            Style::Aligned => {
                "Straight spokes that line up through every layer, made for gluing flat."
            }
            Style::Ornament => {
                "One lacy layer, small: for a tree, a window or a gift. Cut a whole set from one sheet."
            }
        }
    }

    /// How many layers it makes: asked for more or fewer, it makes the
    /// nearest it can.
    #[must_use]
    pub const fn layers(self) -> core::ops::RangeInclusive<u32> {
        match self {
            Style::Ornament => 1..=1,
            Style::OpArt => 2..=2,
            Style::Moire => 2..=4,
            Style::Fractal | Style::Bokeh => 2..=6,
            _ => 2..=9,
        }
    }

    /// The layers of wood it can have, and how many more to ask for: a
    /// `backlit` piece of three or more has a diffuser in its back layer's
    /// place.
    #[must_use]
    pub const fn wooden_layers(self, backlit: bool) -> (core::ops::RangeInclusive<u32>, u32) {
        let (least, most) = (*self.layers().start(), *self.layers().end());
        if backlit && most > 2 {
            (least..=most - 1, 1)
        } else {
            (least..=most, 0)
        }
    }

    /// Whether its layers are one pattern together, so that all of them have
    /// to be drawn for the same wood: a moiré's gratings are a hair apart, a
    /// kumiko lattice runs on from layer to layer, and a rose window's or a
    /// sunburst's openings are set back step by step. In every other style a
    /// layer drawn for another wood fits among the rest.
    #[must_use]
    pub const fn in_step(self) -> bool {
        matches!(
            self,
            Style::Moire | Style::Kumiko | Style::Tracery | Style::Deco
        )
    }

    /// How its pattern can lie on a rectangle, its own way first.
    #[must_use]
    pub const fn layouts(self) -> &'static [Layout] {
        match self {
            // Drawn for the rectangle itself.
            Style::Landscape | Style::Shape | Style::Photo => &[Layout::Edge],
            // Whole as they are: cut off, a maze has no way through it, and
            // the line of a knot or a kolam doesn't close.
            Style::Maze | Style::Knot | Style::Kolam => &[Layout::Circle, Layout::Edge],
            _ => &[Layout::Edge, Layout::Circle],
        }
    }
}

/// An SVG outline and its regions, scaled from the size it was read at.
type Scaled = (Vec<(i32, i32)>, i32, i32, Vec<Region>);

/// The recipe's shape at `size` µm.
fn scaled(r: &Recipe, size: i32) -> Option<Scaled> {
    let s = r.shape.as_ref()?;
    let k = |v: i32| -> i32 {
        i32::try_from(i64::from(v) * i64::from(size) / i64::from(s.at.get().max(1))).unwrap_or(v)
    };
    let all =
        |p: &[(i32, i32)]| -> Vec<(i32, i32)> { p.iter().map(|&(x, y)| (k(x), k(y))).collect() };
    let regions = s.regions.iter().map(|(n, p)| (n.clone(), all(p))).collect();
    Some((all(&s.points), k(s.w.get()), k(s.h.get()), regions))
}

/// A style's piece: `layers` layers in a circle `d` µm across, as `made`
/// chose; a landscape fills the whole piece, `outline`, its sun as large as
/// one that's `lit` from behind. `None` for a photo, which needs its picture.
fn styled(
    style: Style,
    (layers, lit): (u32, bool),
    d: i32,
    outline: &Outline,
    wood: Wood,
    made: &Choices,
) -> Option<Piece> {
    let pick = Chosen(made);
    let plan = match style {
        Style::Lace => recipe::lace(layers, d, wood, pick),
        Style::Vortex => recipe::vortex(layers, d, wood, pick),
        Style::Aligned => recipe::aligned(layers, d, wood, pick),
        Style::Rosette => recipe::rosette(layers, d, wood, pick),
        Style::Guilloche => recipe::guilloche(layers, d, wood, pick),
        Style::Islamic => recipe::islamic(layers, d, wood, pick),
        Style::Voronoi => recipe::voronoi(layers, d, wood, pick),
        Style::Sunflower => recipe::sunflower(layers, d, wood, pick),
        Style::Apollonian => recipe::apollonian(layers, d, wood, pick),
        Style::Doyle => recipe::doyle(layers, wood, pick),
        Style::Bokeh => recipe::bokeh(layers, d, wood, pick),
        Style::Kumiko => recipe::kumiko(layers, d, wood, pick),
        Style::Moire => recipe::moire(layers, d, wood, pick),
        Style::Fractal => recipe::fractal(layers, d, wood, pick),
        Style::OpArt => recipe::opart(d, wood, pick),
        // The style's own set plans at every size the app offers; one of
        // your own may not be in one piece.
        Style::Julia => recipe::julia(layers, d, wood, pick)
            .or_else(|| recipe::julia(layers, d, wood, Chosen::OWN))
            .unwrap_or_else(|| recipe::lace(layers, d, wood, Chosen::OWN)),
        Style::Chladni => recipe::chladni(layers, wood, pick),
        Style::Ripple => recipe::ripple(layers, d, wood, pick),
        Style::Shape => recipe::shape(layers, outline, wood, pick),
        Style::Folk => recipe::folk(layers, wood, pick),
        Style::Maze => recipe::maze(layers, d, wood, pick),
        Style::Quasicrystal => recipe::multigrid(layers, d, wood, pick),
        Style::Reaction => recipe::reaction(layers, wood, pick),
        Style::Knot => recipe::knot(layers, wood, pick),
        Style::Tracery => recipe::tracery(layers, wood, pick),
        Style::Deco => recipe::deco(layers, wood, pick),
        Style::Hyperbolic => recipe::hyperbolic(layers, wood, pick),
        Style::Growth => recipe::growth(layers, wood, pick),
        Style::Isohedral => recipe::isohedral(layers, d, wood, pick),
        Style::RegionFill => recipe::regionfill(layers, d, wood, pick),
        Style::Kolam => recipe::kolam(layers, d, wood, pick),
        Style::Topo => recipe::topo(layers, wood, None, pick),
        Style::Lsystem => recipe::lsystem(layers, wood, pick),
        Style::Ornament => return Some(recipe::ornament(d, wood, pick)),
        Style::Landscape => {
            let scene = recipe::Scene {
                lit,
                ..recipe::Scene::chosen(pick)
            };
            return Some(recipe::landscape(layers, outline.clone(), GAP, wood, scene));
        }
        // (`make` has its picture.)
        Style::Photo => return None,
    };
    let mut piece = recipe::piece_from(plan, d, GAP);
    if style == Style::Topo {
        piece.assembly = Assembly::Glued;
    }
    Some(piece)
}

/// Whether `r` makes a rectangle. (A photo laid out in a circle is round:
/// that's all there was before it could lie edge to edge.)
#[must_use]
pub fn is_rect(r: &Recipe) -> bool {
    r.rect && r.shape.is_none() && (r.style != Style::Photo.id() || r.layout == Layout::Edge)
}

/// The outline of the piece `r` describes, in `style`, unless it's round.
fn outline(r: &Recipe, style: Style) -> Option<Outline> {
    let um = |v: i32| Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO);
    // It hides the spacers on a layered piece (the mandalas' rim).
    let frame = um(if style == Style::Ornament {
        6_000
    } else {
        recipe::MANDALA_RIM
    });
    if is_rect(r) {
        return Some(Outline::RoundedRect {
            w: r.wide(),
            h: r.size,
            r: um(CORNER),
            frame: (r.layout == Layout::Edge).then_some(frame),
        });
    }
    if style == Style::Photo && r.layout == Layout::Circle {
        return None;
    }
    let (points, w, h, regions) = scaled(r, r.size.get())?;
    Some(Outline::Silhouette {
        w: um(w),
        h: um(h),
        frame,
        points: Arc::new(points),
        regions: Arc::new(regions),
    })
}

/// The piece `r` describes, in `wood`: its style in its outline, then its
/// texture, light and region fills. A rectangle's height is the size, its
/// pattern as its layout says: in the circle inside it, or, as a shape's, in
/// one that covers it and cut off at its frame.
///
/// `None` when the style isn't one this version knows, or a photo's
/// picture is missing or doesn't read.
#[must_use]
pub fn make(r: &Recipe, wood: Wood) -> Option<Piece> {
    let style = Style::from_id(&r.style)?;
    let own = outline(r, style);
    // The circle its settings are for.
    let d = own.as_ref().map_or(r.size.get(), |o| {
        let (w, h) = o.size();
        if o.frame().is_none() {
            return w.min(h);
        }
        let (w, h) = (i64::from(w), i64::from(h));
        i32::try_from((w * w + h * h).isqrt())
            .unwrap_or(LARGEST)
            .min(LARGEST)
    });
    // The layers of a landscape whose sky lights up.
    let lit = (style == Style::Landscape && r.backlit)
        .then(|| recipe::Scene::chosen(Chosen(&r.choices)).sky.lit(r.layers))
        .flatten();
    let within = own.clone().unwrap_or(Outline::Circle { diameter: r.size });
    let mut piece = if style == Style::Photo {
        let photo = crate::topo::Heights::decode(r.photo.as_deref()?)?;
        recipe::photo_piece(r.layers, within, GAP, wood, &photo)
    } else {
        let layers = (lit.unwrap_or(r.layers), lit.is_some());
        styled(style, layers, d, &within, wood, &r.choices)?
    };
    if let Some(outline) = own {
        piece.outline = outline;
        recipe::without_hang_holes(&mut piece);
    }
    if style != Style::Ornament {
        if let Some(kind) = r.texture.as_deref().and_then(crate::texture::Kind::parse) {
            piece = recipe::with_texture(piece, kind, crate::texture::Tone::Sun);
        }
        if lit.is_some() {
            piece.make.backlit = true;
        } else if r.backlit {
            recipe::backlit(&mut piece);
        }
        if r.dots {
            recipe::with_through_dots(&mut piece);
        }
    }
    if !r.fills.is_empty() && r.shape.is_some() {
        let n = piece.layers.len();
        let fills: Vec<(String, String, usize)> = r
            .fills
            .iter()
            .map(|f| {
                let layer = usize::try_from(f.layer).unwrap_or(n).clamp(1, n);
                (f.region.clone(), f.family.clone(), layer - 1)
            })
            .collect();
        recipe::with_regions(&mut piece, &fills);
    }
    Some(piece)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn mm(v: i64) -> Um {
        Um::new_checked(v * 1_000).unwrap()
    }

    #[test]
    fn every_id_is_its_own_and_finds_its_style() {
        let ids: BTreeSet<&str> = Style::ALL.iter().map(|s| s.id()).collect();
        assert_eq!(ids.len(), Style::ALL.len());
        for s in Style::ALL {
            assert_eq!(Style::from_id(s.id()), Some(s));
        }
        assert_eq!(Style::from_id("hologram"), None);
    }

    #[test]
    fn a_landscape_lit_from_behind_keeps_its_sun_or_its_moon() {
        let has = |p: &Piece, k: &str| {
            let sky = &p.layers[0].bands[0].params;
            sky.contains_key(&ll_model::project::ParamKey(k.to_owned()))
        };
        for sky in recipe::Sky::ALL {
            for layers in 2..=9 {
                let mut r = Recipe::new("landscape", layers, mm(260));
                r.backlit = true;
                let name = ll_model::project::ParamValue::Text(sky.name().to_owned());
                r.choices.insert("sky".to_owned(), name);
                let p = make(&r, Wood::PLY).unwrap();
                assert!(p.make.backlit);
                // As many of wood as any other style has.
                r.style = "lace".to_owned();
                let lace = make(&r, Wood::PLY).unwrap();
                assert_eq!(p.layers.len(), lace.layers.len(), "{sky:?}, {layers}");
                // The light comes through the sky, or that's the diffuser.
                let empty = sky == recipe::Sky::Empty;
                assert_eq!(
                    has(&p, "backdrop"),
                    !empty || layers == 2,
                    "{sky:?}, {layers}"
                );
                assert_eq!(has(&p, "sun"), !empty, "{sky:?}, {layers}");
                assert_eq!(has(&p, "moon"), sky == recipe::Sky::Moon);
            }
        }
    }

    #[test]
    fn every_style_is_told_in_a_line() {
        let all: BTreeSet<&str> = Style::ALL.iter().map(|s| s.about()).collect();
        assert_eq!(all.len(), Style::ALL.len());
        for a in all {
            assert!((40..=100).contains(&a.len()) && a.ends_with('.'), "{a}");
        }
    }

    /// The ids are in saved projects: a changed one would leave those
    /// projects without their Piece controls.
    #[test]
    fn the_ids_never_change() {
        let ids: Vec<&str> = Style::ALL.iter().map(|s| s.id()).collect();
        assert_eq!(
            ids.join(" "),
            "lace rosette islamic voronoi sunflower guilloche apollonian doyle bokeh kumiko \
             moire fractal julia chladni ripple shape folk landscape maze quasicrystal reaction \
             lsystem knot tracery deco hyperbolic growth isohedral regionfill kolam topo photo \
             opart vortex aligned ornament"
        );
    }

    #[test]
    fn a_piece_has_as_many_layers_of_wood_as_were_picked() {
        for s in Style::ALL.into_iter().filter(|s| *s != Style::Photo) {
            for backlit in [false, true] {
                let (range, more) = s.wooden_layers(backlit);
                for n in [*range.start(), *range.end()] {
                    let mut r = Recipe::new(s.id(), n + more, mm(200));
                    r.backlit = backlit;
                    let made = make(&r, Wood::PLY).unwrap().layers.len();
                    assert_eq!(made, usize::try_from(n).unwrap(), "{s:?} {backlit}");
                }
            }
        }
    }

    #[test]
    fn a_style_makes_as_many_layers_as_it_says_it_can() {
        for s in Style::ALL {
            let made = |n: u32| {
                make(&Recipe::new(s.id(), n, mm(200)), Wood::PLY)
                    .map(|p| u32::try_from(p.layers.len()).unwrap())
            };
            if s == Style::Photo {
                assert_eq!(made(5), None, "a photo needs its picture");
                continue;
            }
            let range = s.layers();
            for n in [1, *range.start(), *range.end(), 9] {
                let want = n.clamp(*range.start(), *range.end());
                assert_eq!(made(n), Some(want), "{} asked for {n}", s.name());
            }
        }
    }

    #[test]
    fn an_unknown_style_makes_nothing() {
        assert_eq!(make(&Recipe::new("hologram", 5, mm(200)), Wood::PLY), None);
    }

    #[test]
    fn a_shape_scales_with_the_size_and_carries_its_regions() {
        let square = |v: i32| vec![(-v, -v), (v, -v), (v, v), (-v, v)];
        let r = Recipe {
            shape: Some(Arc::new(ll_model::recipe::Shape {
                points: square(100_000),
                w: mm(200),
                h: mm(200),
                regions: vec![("eye".into(), square(10_000))],
                at: mm(200),
            })),
            fills: vec![ll_model::recipe::Fill {
                region: "eye".into(),
                family: "solid".into(),
                layer: 2,
            }],
            ..Recipe::new("lace", 3, mm(150))
        };
        let piece = make(&r, Wood::PLY).unwrap();
        let Outline::Silhouette {
            w, points, regions, ..
        } = &piece.outline
        else {
            panic!("not a shape: {:?}", piece.outline);
        };
        assert_eq!(*w, mm(150));
        assert_eq!(points[0], (-75_000, -75_000));
        assert_eq!(regions[0].1[0], (-7_500, -7_500));
        let of = |k: usize| -> Vec<&str> {
            piece.layers[k]
                .bands
                .iter()
                .map(|b| b.family.as_str())
                .collect()
        };
        assert_eq!(of(0).last(), Some(&"flower"), "the back is left alone");
        assert_eq!(of(1).last(), Some(&"solid"));
        assert_eq!(of(2).last(), Some(&"window"), "opened in front of it");
    }

    #[test]
    fn a_photo_reads_back_from_its_text() {
        let h = crate::topo::Heights::from_samples(
            8,
            8,
            (0..64).map(f64::from).collect(),
            crate::photo::PHOTO_MAX,
        )
        .unwrap();
        let r = Recipe {
            photo: Some(h.encode().into()),
            backlit: true,
            ..Recipe::new("photo", 4, mm(180))
        };
        let piece = make(&r, Wood::PLY).unwrap();
        assert_eq!(piece.layers.len(), 3, "backlit: no back layer");
        assert!(piece.layers.iter().all(|l| l.bands[0].family == "photo"));
    }
}
