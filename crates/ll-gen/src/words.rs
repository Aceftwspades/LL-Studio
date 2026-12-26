//! The pattern families, their settings and their named choices in plain
//! words, for whoever edits them. The keys are the project file's; these
//! are what's shown.
//!
//! The tests draw every family and check that each setting it reads
//! ([`crate::family::settings`]) and each name it takes has its words here.

use crate::family::FamilyError;
use ll_model::imported;
use ll_model::project::{Band, Layer};
use std::sync::Arc;

/// How a setting's value reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// A number of things.
    Count,
    /// A length, µm: shown in mm.
    Length,
    /// Thousandths of a degree: shown in degrees.
    Angle,
    /// Thousandths: shown in percent.
    Percent,
    /// Thousandths: shown as a number.
    Decimal,
    /// Off at the least it can be, on at the most.
    Switch,
    /// One of [`choices`], or words of your own.
    Name,
}

/// A setting in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    /// Its name.
    pub name: &'static str,
    /// What it does.
    pub about: &'static str,
    /// How its value reads.
    pub unit: Unit,
}

/// The families a layer's pattern can be, by kind, each with its name. All
/// of them draw something at their defaults. Contour lines aren't among
/// them: a layer of those is islands, glued to the layer below.
pub const GROUPS: [(&str, &[(&str, &str)]); 5] = [
    (
        "Mandalas",
        &[
            ("lace", "Petals"),
            ("web", "Web"),
            ("rosette", "Rosette"),
            ("flower", "Flower of Life"),
            ("tracery", "Rose window"),
            ("deco", "Sunburst"),
            ("knot", "Celtic knot"),
            ("kolam", "Kolam"),
        ],
    ),
    (
        "Tilings",
        &[
            ("islamic", "Islamic stars"),
            ("kumiko", "Kumiko"),
            ("penrose", "Penrose tiles"),
            ("truchet", "Truchet arcs"),
            ("isohedral", "Isohedral tiling"),
            ("multigrid", "Quasicrystal"),
            ("hyperbolic", "Hyperbolic tiling"),
            ("checker", "Op art squares"),
        ],
    ),
    (
        "Nature",
        &[
            ("voronoi", "Voronoi cells"),
            ("sunflower", "Sunflower"),
            ("growth", "Leaf veins"),
            ("reaction", "Coral and spots"),
            ("lsystem", "Plant wreath"),
            ("flow", "Scales and feathers"),
        ],
    ),
    (
        "Mathematics",
        &[
            ("apollonian", "Circle packing"),
            ("doyle", "Doyle spirals"),
            ("dotfield", "Dots"),
            ("moire", "Moiré"),
            ("fractal", "Fractal"),
            ("julia", "Julia set"),
            ("chladni", "Chladni figure"),
            ("interference", "Ripples"),
            ("maze", "Maze"),
            ("regionfill", "Region fills"),
            ("shape", "Shape from a formula"),
        ],
    ),
    (
        "Simple",
        &[
            ("vortex", "Window with sides"),
            ("solid", "Plain (no pattern)"),
        ],
    ),
];

/// A family's name; `None` for one this version doesn't know.
pub fn family(id: &str) -> Option<&'static str> {
    if let Some((_, n)) = GROUPS
        .iter()
        .flat_map(|(_, list)| list.iter())
        .find(|(f, _)| *f == id)
    {
        return Some(n);
    }
    // Those that only a style or a window makes.
    Some(match id {
        "photo" => "Photo",
        "topo" => "Contour lines",
        "landscape" => "Landscape",
        "frame" => "Ring of petals",
        "curve" => "Engraved line",
        "dots" => "Rim dots",
        "texture" => "Engraved texture",
        "window" => "Open window",
        "imported" => "Your drawing",
        _ => return None,
    })
}

/// What's cut into `layer`, in a few words: its patterns' names. The texture
/// and the dots that come on top of one go without saying.
pub fn patterns(layer: &Layer) -> String {
    let name = |b: &Arc<Band>| {
        let f = b.family.as_str();
        family(f).unwrap_or(f).to_owned()
    };
    let (extra, own): (Vec<_>, Vec<_>) = layer
        .bands
        .iter()
        .partition(|b| matches!(b.family.as_str(), "dots" | "texture" | "window"));
    let shown = if own.is_empty() { extra } else { own };
    if shown.is_empty() {
        return "Plain (no pattern)".to_owned();
    }
    shown.into_iter().map(name).collect::<Vec<_>>().join(" + ")
}

/// What `layer` is, in a few words: what you call it, or else its patterns.
pub fn layer(layer: &Layer) -> String {
    layer.name.clone().unwrap_or_else(|| patterns(layer))
}

/// The same with both, where there are both: "Wings (Flower of Life)". Of a
/// drawing of your own there's no more to say than its name.
pub fn layer_in_full(layer: &Layer) -> String {
    let drawn = |b: &Arc<Band>| b.family == imported::FAMILY;
    match &layer.name {
        Some(name) if layer.bands.iter().all(drawn) => name.clone(),
        Some(name) => format!("{name} ({})", patterns(layer)),
        None => patterns(layer),
    }
}

/// A setting of `family` in words; `None` for one that isn't for editing
/// (a photo's samples, a level worked out for the whole stack).
pub fn setting(family: &str, key: &str) -> Option<Words> {
    use Unit::{Angle, Count, Decimal, Length, Name, Percent, Switch};
    let w = |name, about, unit| Some(Words { name, about, unit });
    match (family, key) {
        // What most of them share.
        ("knot" | "kolam", "wall") => w("Walls", "The thinnest wood kept", Length),
        ("moire", "wall") => w("Bars", "Each bar's width", Length),
        (_, "rim") => w("Rim", "Solid wood round the edge", Length),
        (_, "wall") => w("Walls", "The wood left between two holes", Length),
        (_, "corner") => w(
            "Corner radius",
            "How far each hole's corners are rounded: rounder ones are stronger and char less",
            Length,
        ),
        (_, "hang_hole") => w(
            "Hang hole",
            "Across, in the rim at the top (0: none). Every layer's should match",
            Length,
        ),
        (_, "centre_hole") => w("Centre hole", "Across (0: none)", Length),
        (_, "turn") => w("Turn", "Turns the whole pattern", Angle),
        (_, "min_hole") => w("Smallest hole", "Smaller ones stay solid", Length),
        ("rosette", "hub") => w(
            "Centre",
            "From the middle to where the first ring of motifs starts",
            Length,
        ),
        ("web", "hub") => w("Centre", "The solid middle's radius", Length),
        (_, "hub") => w("Centre ring", "Solid wood round the centre hole", Length),
        (_, "bar") => w(
            "Bars",
            "The thicker wood between the pattern's parts",
            Length,
        ),

        ("imported", "bridge") => w(
            "Bridge loose pieces",
            "Ties what would fall out back with bars, and holds a big part that hangs by too little: a wall wide, behind the layer in front where they can be. Off: cut as drawn",
            Switch,
        ),
        ("imported", "title") => w("Title", "Scored along the bottom of the frame", Name),
        ("imported", "names") => w(
            "Street names",
            "Scored along the roads, in single lines",
            Switch,
        ),

        ("lace", "motif") => w("Petal shape", "", Name),
        ("lace" | "frame", "petals") => w("Petals", "How many round the middle", Count),
        ("lace", "petal_len") => w("Petal length", "", Length),
        ("lace", "petal_width") => w("Petal width", "At its widest", Length),
        ("lace", "ring_radius") => w(
            "Petals sit at",
            "From the middle of the piece to the middle of each petal",
            Length,
        ),
        ("frame", "band") => w("Ring width", "The solid ring round the petals", Length),

        ("web", "rings") => w("Rings", "Between the centre and the rim", Count),
        ("web", "spokes") => w("Spokes", "", Count),
        ("web", "twist") => w("Twist", "How far the spokes turn on their way out", Angle),

        ("rosette", "motifs") => w("Motifs", "One for each ring, from the middle out", Name),
        ("rosette", "ratio") => w(
            "Ring growth",
            "Each ring's height against the one inside it",
            Percent,
        ),
        ("rosette", "folds") => w(
            "Repeats",
            "How often the innermost ring's motif repeats (rings further out double it as they get room)",
            Count,
        ),
        ("rosette", "phase") => w("Turn", "Turns the whole pattern", Angle),

        ("flower", "fill") => w("Open", "Which parts are cut out", Name),
        ("flower", "generations") => w("Rings", "Rings of circles round the middle one", Count),

        ("tracery", "lancets") => w("Windows", "Long lights round the rose", Count),
        ("tracery", "foils") => w(
            "Centre lobes",
            "The middle window's lobes (0: chosen for you)",
            Count,
        ),
        ("tracery", "centre") => w("Centre", "The middle window's share of the radius", Percent),

        ("deco", "rays") => w("Rays", "Pairs of a long and a short one", Count),
        ("deco", "sun") => w("Sun", "Its share of the radius", Percent),
        ("deco", "tier") => w("Ring", "How far out it sits", Percent),

        ("knot", "lobes") => w("Lobes", "Round the ring", Count),
        ("knot", "turns") => w(
            "Turns",
            "How often the strand goes round before it closes (0: chosen for you)",
            Count,
        ),
        ("knot", "inner") => w("Inner edge", "How far out the knot starts", Percent),
        ("knot" | "kolam", "strand") => w("Strand", "The strand's width", Length),

        ("kolam", "dots") => w("Dots", "Along each side", Count),
        ("kolam", "mirrors") => w(
            "Loops",
            "More: more small loops round single dots. Fewer: longer strands that cross",
            Percent,
        ),

        ("islamic", "tiling") => w("Tiling", "What the stars are drawn on", Name),
        ("islamic", "edge") => w("Star size", "The tiles' edge", Length),
        ("islamic", "angle") => w(
            "Star angle",
            "Small: blunt stars with wide centres. Large: sharp ones",
            Angle,
        ),

        ("kumiko", "pattern") => w("Pattern", "", Name),
        ("kumiko", "edge") => w("Cell size", "A triangle's or a square's side", Length),
        ("kumiko", "frame") => w("Frame only", "The main lines without their infill", Switch),
        ("kumiko", "frame_wall") => w("Frame lines", "The main lines' width", Length),

        ("penrose", "edge") => w("Tile size", "The tiles' edge", Length),

        ("truchet", "fill") => w("Open", "Which areas are cut out", Name),
        ("truchet", "bridges") => w("Bridges", "What ties the islands to the rest", Name),
        ("truchet", "tile") => w("Tile size", "", Length),

        ("isohedral", "group") => w("Symmetry", "How each tile becomes the next", Name),
        ("isohedral", "size") => w(
            "Tile size",
            "The edge before it bends (0: a plain layer)",
            Length,
        ),
        ("isohedral", "bend") => w("Bend", "How far the edges wander", Percent),

        ("multigrid", "n") => w("Directions", "More: more points to the stars", Count),
        ("multigrid", "spacing") => w("Spacing", "Between the lines of one direction", Length),
        ("multigrid", "side") => w("Tile side", "All the tiles' sides are as long", Length),
        ("multigrid" | "isohedral" | "hyperbolic", "levels") => w(
            "Layers in step",
            "That share their tiles, each going down to a layer of its own (0: this one has a pattern of its own)",
            Count,
        ),
        ("deco" | "tracery", "levels") => w(
            "Layers in step",
            "That share one figure, each set back inside the one in front (0: this one has a figure of its own)",
            Count,
        ),
        ("deco" | "tracery" | "multigrid" | "isohedral" | "hyperbolic" | "landscape", "level") => {
            w(
                "Its place",
                "This layer's among them: 1 is the one at the back",
                Count,
            )
        }
        ("deco" | "tracery", "lit") => w(
            "Let light through",
            "Through the floor of every opening, but for a ledge round it",
            Switch,
        ),
        ("multigrid" | "isohedral" | "hyperbolic", "lit") => w(
            "Let light through",
            "An opening in every tile's floor",
            Switch,
        ),

        ("hyperbolic", "p") => w("Tile sides", "(0: a plain layer)", Count),
        ("hyperbolic", "q") => w("Tiles at a corner", "", Count),
        ("hyperbolic", "middle") => w("Corner in the middle", "Rather than a tile", Switch),

        ("checker", "pitch") => w("Square size", "Before the bulge", Length),
        ("checker", "bulge") => w("Bulge", "How far the middle swells", Percent),
        ("checker", "sigma") => w("Bulge width", "", Length),
        ("checker", "parity") => w(
            "Other squares",
            "Opens the squares this layer keeps",
            Switch,
        ),

        ("voronoi" | "sunflower", "cell") => w("Cell size", "", Length),

        ("growth", "roots") => w("Veins", "Starting at the rim", Count),
        ("growth", "spacing") => w("Cell size", "Between the veins (0: a plain layer)", Length),

        ("reaction", "preset") => w("Pattern", "", Name),
        ("reaction", "level") => w("Threshold", "Higher: smaller holes", Percent),

        ("lsystem", "preset") => w("Plant", "", Name),
        ("lsystem", "copies") => w("Plants", "Round the rim (0: a plain layer)", Count),
        ("lsystem", "reach") => w("Reach", "How far in from the rim they grow", Percent),

        ("flow", "pitch") => w("Row spacing", "", Length),
        ("flow", "stretch") => w(
            "Stretch",
            "Over 100%: long along the rows, like scales. Under: long across them, like feathers",
            Percent,
        ),

        ("topo", "levels") => w("Steps", "Heights in the whole stack", Count),
        ("topo", "even") => w(
            "Even steps",
            "How alike they are in width. 0 %: the same height apart, as on a map",
            Percent,
        ),
        ("topo", "level") => w(
            "Its step",
            "This layer's: 1 is the lowest (0: a plain layer)",
            Count,
        ),

        ("apollonian", "circles") => w("Circles", "In the first ring", Count),
        ("apollonian", "depth") => w("Detail", "Rounds of filling the gaps", Count),

        ("doyle", "p") => w("Arms", "Turning one way", Count),
        ("doyle", "q") => w("Crossing arms", "Turning the other way", Count),
        ("doyle", "scale") => w("Scale", "Grows or shrinks the whole spiral", Percent),
        ("doyle", "open") => w(
            "Opening",
            "Each hole's size. Smaller on the layers behind makes stepped bowls",
            Percent,
        ),

        ("dotfield", "dot") => w("Middle dots", "Across", Length),
        ("dotfield", "dot_edge") => w("Edge dots", "Across", Length),
        ("dotfield", "small") => w(
            "Smallest dots",
            "Across, where large and small ones are mixed (0: they go by the distance from the middle)",
            Length,
        ),

        ("moire", "form") => w("Lines", "", Name),
        ("moire", "pitch") => w("Spacing", "A bar and the slot beside it", Length),
        ("moire", "angle") => w("Turn", "Turns the whole pattern", Angle),
        ("moire", "shift") => w(
            "Shift",
            "Moves the rings' centre, or the waves along",
            Length,
        ),
        ("moire", "shift_left") => w("Shift the other way", "", Switch),
        ("moire", "wave") => w("Wave height", "For waves", Length),
        ("moire", "wavelength") => w("Wavelength", "For waves", Length),
        ("moire", "spokes") => w("Spokes", "For spokes", Count),
        ("moire", "span") => w("Longest bar", "A longer one gets a bridge", Length),

        ("fractal", "kind") => w("Fractal", "", Name),
        ("fractal", "depth") => w("Detail", "Fewer steps where they'd be too small", Count),
        ("fractal", "inset") => w(
            "Step in",
            "How much smaller each hole is, all round. More on the layers behind makes steps",
            Length,
        ),

        ("julia", "c") => w("Set", "One by name, or x,y", Name),
        ("julia", "form") => w("Cut as", "", Name),
        ("julia", "depth") => w("Margin", "Kept clear round the set", Length),
        ("julia", "rings") => w("Outlines", "Round the set", Count),
        ("julia", "spokes") => w("Spokes", "Across the outlines", Count),
        ("julia", "spoke_turn") => w("Spokes' turn", "", Angle),
        ("julia", "set") => w("Cut the set out", "Not only its outlines", Switch),

        ("chladni", "n") => w("Waves", "Across the plate one way", Count),
        ("chladni", "m") => w(
            "Crossing waves",
            "Across it the other way: another number than the first",
            Count,
        ),
        ("chladni", "sign") => w("Add the waves", "Off: one less the other", Switch),

        ("interference", "sources") => w("Drops", "Where ripples start", Count),
        ("interference", "spread") => w("Drops sit at", "From the middle", Length),
        ("interference", "wavelength") => w("Wavelength", "From crest to crest", Length),
        ("interference", "level") => w("Threshold", "Higher: narrower holes", Percent),
        ("interference", "open") => w(
            "Opened",
            "How much of the window the crests take (0: what's over the threshold)",
            Percent,
        ),

        ("maze", "rings") => w("Rings", "Of passages (0: a plain layer)", Count),
        ("maze", "centre") => w("Centre", "The open middle's radius", Length),

        ("regionfill", "strings") => w("Strings", "Across the piece (0: a plain layer)", Count),
        ("regionfill", "cell") => w("Pattern size", "Between repeats", Length),
        ("regionfill", "levels") => w(
            "Layers in step",
            "That share their strings, each part's pattern being on one of them (0: this one has strings of its own)",
            Count,
        ),
        ("regionfill", "level") => w(
            "Its place",
            "This layer's among them: 1 is the one at the back",
            Count,
        ),
        ("regionfill", "lit") => w(
            "Let light through",
            "Open behind the patterns of the layers in front, where it would be plain wood",
            Switch,
        ),

        ("shape", "folk") => w("Motif", "", Name),
        ("shape", "shape") => w(
            "Formula",
            "Discs, boxes, stars and the rest, joined and moved, in mm: union(circle(40), star(5, 60, 30))",
            Name,
        ),
        ("shape", "level") => w("Grow", "Under 0 shrinks it", Length),

        ("vortex", "sides") => w("Sides", "The window's", Count),
        ("vortex", "window") => w("Window", "From its middle to a corner", Length),
        ("vortex", "rotation") => w("Turn", "Turns the window", Angle),

        ("curve", "kind") => w("Line", "", Name),
        ("curve", "order") => w("Detail", "Fewer steps where they'd be too close", Count),
        ("curve", "spacing") => w("Spacing", "Between passes, at the least", Length),

        ("photo", "level") => w(
            "Brightness",
            "Cuts out what's darker in the photo (0: a plain layer)",
            Percent,
        ),

        ("texture", "kind") => w("Texture", "", Name),
        ("texture", "tone") => w("Shading", "", Name),
        ("texture", "spacing") => w("Spacing", "", Length),
        ("texture", "dot") => w("Dots", "Across, for stipple", Length),

        ("dots", "inset") => w("From the edge", "To the dots' middles", Length),
        ("dots", "dot") => w("Dots", "Across", Length),
        ("dots", "count") => w(
            "How many",
            "About: they keep clear of pins and spacers",
            Count,
        ),

        ("landscape", "horizon") => w("Skyline", "Down from the top", Percent),
        ("landscape", "amp") => w("Hill height", "Up and down from the skyline", Length),
        ("landscape", "hills") => w("Hills", "Across the picture", Decimal),
        ("landscape", "octaves") => w("Roughness", "More: finer bumps on the hills", Count),
        ("landscape", "lean") => w(
            "Lean",
            "Over 0 lifts the left side, under 0 the right",
            Percent,
        ),
        ("landscape", "focal") => w("Valley at", "Across from the left", Percent),
        ("landscape", "dip") => w("Valley depth", "", Length),
        ("landscape", "faceted") => w("Straight sides", "Facets instead of curves", Switch),
        ("landscape", "ridged") => w("Peaks", "Sharp tops, like far mountains", Switch),
        ("landscape", "trees") => w("Trees", "Groups of them on the ridge", Count),
        ("landscape", "kind") => w("Kind of tree", "", Name),
        ("landscape", "tree") => w("Tree height", "", Length),
        ("landscape", "rocks") => w("Rocks", "Groups of them on the ridge", Count),
        ("landscape", "rock") => w("Rock width", "The largest of a group", Length),
        ("landscape", "cabin") => w("Cabin", "Its width (0: none)", Length),
        ("landscape", "chimney") => w("Chimney", "And eaves", Switch),
        ("landscape", "sun") => w("Sun", "Its radius (0: none)", Length),
        ("landscape", "sun_x") => w("Sun across", "From the left", Percent),
        ("landscape", "sun_y") => w("Sun down", "From the top", Percent),
        ("landscape", "levels") => w(
            "Layers in step",
            "That share one sky, each with a wider opening round the sun than the one behind it (0: this one has a sky of its own)",
            Count,
        ),
        ("landscape", "ring") => w(
            "Rings",
            "How much wider the sun's opening is on each layer than on the one behind it, all round",
            Length,
        ),
        ("landscape", "moon") => w("Crescent", "A moon instead of a sun", Switch),
        ("landscape", "stars") => w("Stars", "As many as there's room for, at most", Count),
        ("landscape", "star") => w("Star size", "The largest, from point to point", Length),
        ("landscape", "star_y") => w("Stars down", "From the top, how far they go", Percent),
        ("landscape", "bird_x") => w("Birds across", "From the left (0: beside the sun)", Percent),
        ("landscape", "curved") => w("Curved wings", "And in a loose flock, not a line", Switch),
        ("landscape", "birds") => w("Birds", "", Count),
        ("landscape", "bird") => w("Bird size", "From wing tip to wing tip", Length),
        ("landscape", "bird_y") => w("Birds down", "From the top (0: by the sun)", Percent),
        _ => None,
    }
}

/// Why a band of `family` couldn't be drawn, naming its settings as the app
/// does.
pub fn problem(id: &str, why: &FamilyError) -> String {
    let name = family(id).unwrap_or(id);
    let why = match why {
        FamilyError::BadParam { key, why } => {
            let key = setting(id, key).map_or(key.as_str(), |w| w.name);
            format!("{key}: {why}")
        }
        other => other.to_string(),
    };
    format!("{name} can't be drawn. {why}")
}

const ROSETTE: &[(&str, &str)] = &[
    ("petals", "Petals"),
    ("zigzag", "Zigzag"),
    ("scallop", "Scallops"),
    ("spokes", "Spokes"),
    ("wave", "Waves"),
    ("braid", "Braid"),
    ("loops", "Loops"),
    ("spiral", "Spiral"),
    ("lattice", "Lattice"),
    ("lissajous", "Figure eights"),
];

pub(crate) const KUMIKO: &[(&str, &str)] = &[
    ("asanoha", "Asanoha (hemp leaf)"),
    ("goma", "Goma (sesame)"),
    ("mitsukude", "Mitsukude (three legs)"),
    ("kikko", "Kikko (tortoiseshell)"),
    ("kagome", "Kagome (basket weave)"),
    ("mitsuba", "Mitsuba (three leaves)"),
    ("triangle", "Triangles"),
    ("square", "Squares"),
    ("yotsude", "Yotsude (four legs)"),
    ("octagon", "Octagons"),
    ("shippo", "Shippo (seven treasures)"),
];

const TILINGS: &[(&str, &str)] = &[
    ("square", "Squares"),
    ("hex", "Hexagons"),
    ("octagon", "Octagons and squares"),
    ("cairo", "Cairo pentagons"),
    ("triangle", "Triangles"),
    ("trihex", "Hexagons and triangles"),
    ("dodeca", "Dodecagons, hexagons, squares"),
    ("dodeca-tri", "Dodecagons and triangles"),
    ("rhombitri", "Hexagons, squares, triangles"),
    ("elongated", "Squares and triangles in rows"),
    ("rhombille", "Tumbling blocks"),
    ("deltoidal", "Kites"),
    ("kisrhombille", "Right triangles, twelve to a star"),
    ("triakis", "Flat triangles"),
    ("snub-square", "Turned squares and triangles"),
    ("snub-hex", "Hexagons ringed by triangles"),
    ("tetrakis", "Right triangles, eight to a star"),
    ("prismatic", "House-shaped pentagons"),
    ("floret", "Pentagon flowers"),
    ("hex-triangles", "Hexagons in a field of triangles"),
    ("rhombitri-split", "Squares and triangles round a point"),
    ("dodeca-rhombitri", "Dodecagons among hexagons"),
    (
        "elongated-squares",
        "Two rows of squares to one of triangles",
    ),
    (
        "elongated-triangles",
        "Two rows of triangles to one of squares",
    ),
];

pub(crate) const MOIRE: &[(&str, &str)] = &[
    ("lines", "Straight"),
    ("rings", "Rings"),
    ("spokes", "Spokes"),
    ("waves", "Waves"),
];

pub(crate) const FRACTAL: &[(&str, &str)] = &[("carpet", "Carpet"), ("triangle", "Triangle")];

pub(crate) const REACTION: &[(&str, &str)] = &[
    ("coral", "Coral"),
    ("spots", "Spots"),
    ("labyrinth", "Labyrinth"),
];

pub(crate) const PLANTS: &[(&str, &str)] = &[("tree", "Tree"), ("fern", "Fern"), ("bush", "Bush")];

pub(crate) const FOLK: &[(&str, &str)] = &[
    ("lowicz", "Łowicz (Poland)"),
    ("kurpie", "Kurpie (Poland)"),
    ("jianzhi", "Jianzhi (China)"),
    ("picado", "Papel picado (Mexico)"),
    ("scherenschnitte", "Scherenschnitte (the Alps)"),
];

pub(crate) const JULIA: &[(&str, &str)] = &[
    ("rabbit", "Rabbit"),
    ("basilica", "Basilica"),
    ("airplane", "Airplane"),
    ("kokopelli", "Kokopelli"),
    ("double-basilica", "Double basilica"),
    ("siegel", "Siegel disc"),
    ("san-marco", "San Marco"),
    ("cauliflower", "Cauliflower"),
    ("dendrite", "Dendrite"),
];

/// The names a setting takes, each with what it's shown as; empty for one
/// that isn't a name, or takes any words.
pub fn choices(family: &str, key: &str) -> &'static [(&'static str, &'static str)] {
    match (family, key) {
        ("lace", "motif") => &[("lens", "Pointed at both ends"), ("drop", "Teardrop")],
        ("rosette", "motifs") => ROSETTE,
        ("kumiko", "pattern") => KUMIKO,
        ("islamic", "tiling") => TILINGS,
        ("julia", "c") => JULIA,
        ("julia", "form") => &[
            ("web", "A web round the set"),
            ("window", "One window round the set"),
            ("set", "The set itself"),
        ],
        ("truchet", "fill") => &[("all", "Every area"), ("two-colour", "Every other area")],
        ("truchet", "bridges") => &[("grid", "Along the grid"), ("corners", "At corners only")],
        ("flower", "fill") => &[("petals", "Petals only"), ("all", "Everything big enough")],
        ("moire", "form") => MOIRE,
        ("fractal", "kind") => FRACTAL,
        ("curve", "kind") => &[("hilbert", "Hilbert curve"), ("gosper", "Gosper curve")],
        ("reaction", "preset") => REACTION,
        ("lsystem", "preset") => PLANTS,
        ("landscape", "kind") => &[
            ("firs", "Firs"),
            ("broadleaf", "Broadleaf"),
            ("cypresses", "Cypresses"),
            ("mixed", "Firs and broadleaf"),
            ("plain", "Plain points"),
        ],
        ("texture", "kind") => &[
            ("stipple", "Stipple"),
            ("halftone", "Halftone"),
            ("hatch", "Hatch"),
        ],
        ("texture", "tone") => &[
            ("sun", "Light in the middle"),
            ("rim", "Light at the rim"),
            ("rings", "Rings"),
            ("flat", "Even"),
        ],
        ("isohedral", "group") => &[
            ("p1", "Shifts (p1)"),
            ("p2", "Half turns (p2)"),
            ("pg", "Glides (pg)"),
            ("pgg", "Glides and half turns (pgg)"),
            ("cm", "Mirrors (cm)"),
            ("p3", "Third turns (p3)"),
            ("p31m", "Third turns, mirrored (p31m)"),
            ("p4", "Quarter turns (p4)"),
            ("p4g", "Quarter turns, mirrored (p4g)"),
            ("p6", "Sixth turns (p6)"),
        ],
        ("shape", "folk") => FOLK,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::{BandHoles, Ctx, FAMILIES, Grain, Setting, holes, holes_and_settings};
    use ll_model::ids::BandId;
    use ll_model::project::{Band, Outline, ParamKey, ParamValue};
    use ll_model::units::Um;
    use std::collections::BTreeMap;
    use std::sync::LazyLock;

    const CTX: Ctx<'static> = Ctx {
        min_gap: 2_500,
        tol: 50,
        cover: None,
        grain: Grain::PLY,
    };

    #[test]
    fn a_layer_goes_by_its_name_or_its_patterns() {
        use ll_model::ids::LayerId;
        use ll_model::project::LayerRole;
        let of = |name: Option<&str>, families: &[&str]| Layer {
            id: LayerId::new(1),
            role: LayerRole::Body,
            name: name.map(str::to_owned),
            bands: families.iter().map(|f| Arc::new(band(f, &[]))).collect(),
        };
        let said = |l: &Layer| (layer(l), layer_in_full(l));
        let same = |s: &str| (s.to_owned(), s.to_owned());
        assert_eq!(said(&of(None, &["frame", "dots"])), same("Ring of petals"));
        assert_eq!(said(&of(None, &["texture"])), same("Engraved texture"));
        assert_eq!(said(&of(None, &[])), same("Plain (no pattern)"));
        assert_eq!(
            said(&of(Some("Wings"), &["frame", "curve"])),
            (
                "Wings".to_owned(),
                "Wings (Ring of petals + Engraved line)".to_owned()
            )
        );
        let roads = of(Some("Main roads"), &[imported::FAMILY]);
        assert_eq!(said(&roads), same("Main roads"));
        let back = of(Some("Base"), &[]);
        assert_eq!(said(&back), same("Base"));
    }

    fn band(family: &str, params: &[(&str, &str)]) -> Band {
        Band {
            id: BandId::new(1),
            family: family.to_owned(),
            params: params
                .iter()
                .map(|(k, v)| {
                    let key = ParamKey((*k).to_owned());
                    (key, ParamValue::Text((*v).to_owned()))
                })
                .collect::<BTreeMap<_, _>>(),
            seed: 7,
        }
    }

    fn round() -> Outline {
        Outline::Circle {
            diameter: Um::new_checked(200_000).unwrap(),
        }
    }

    type Drawn = (Result<BandHoles, FamilyError>, Vec<Setting>);

    /// Every family at its defaults, drawn once for all the tests.
    static DRAWN: LazyLock<BTreeMap<&'static str, Drawn>> = LazyLock::new(|| {
        FAMILIES
            .into_iter()
            .map(|f| (f, holes_and_settings(&band(f, &[]), &round(), &CTX)))
            .collect()
    });

    /// Worked out for the whole stack, what makes a layer a sky, or how its
    /// places are measured: not for setting by hand.
    const HIDDEN: [(&str, &str); 4] = [
        ("julia", "scale"),
        ("julia", "level"),
        ("landscape", "backdrop"),
        ("landscape", "whole"),
    ];

    #[test]
    fn every_setting_a_family_reads_has_its_words() {
        for (f, (_, read)) in DRAWN.iter() {
            assert!(family(f).is_some(), "{f} has no name");
            assert!(!read.is_empty(), "{f} reads no settings");
            for s in read {
                let key = s.key.0.as_str();
                if HIDDEN.contains(&(*f, key)) {
                    assert!(setting(f, key).is_none());
                    continue;
                }
                let w = setting(f, key).unwrap_or_else(|| panic!("{f}'s {key} has no words"));
                let fits = match s.value {
                    ParamValue::Len(_) => w.unit == Unit::Length,
                    ParamValue::Text(_) => w.unit == Unit::Name,
                    ParamValue::Int(_) => !matches!(w.unit, Unit::Length | Unit::Name),
                    ParamValue::Bool(_) => false,
                };
                assert!(fits, "{f}'s {key} is {:?}, not a {:?}", s.value, w.unit);
                assert_eq!(s.range.is_some(), w.unit != Unit::Name, "{f}'s {key}");
            }
        }
    }

    #[test]
    fn what_went_wrong_names_the_setting_as_it_is_shown() {
        let mut b = band("web", &[]);
        b.params
            .insert(ParamKey("spokes".to_owned()), ParamValue::Int(1));
        let e = holes(&b, &round(), &CTX).unwrap_err();
        let words = problem("web", &e);
        assert!(
            words.starts_with("Web can't be drawn. Spokes: 1 is"),
            "{words}"
        );
    }

    #[test]
    fn every_pattern_on_offer_draws_at_its_defaults() {
        let mm2 = |area2: i128| area2 / 2 / 1_000_000;
        for (f, name) in GROUPS.iter().flat_map(|(_, l)| l.iter()) {
            let (h, _) = &DRAWN[f];
            let h = h
                .as_ref()
                .unwrap_or_else(|e| panic!("{name} can't be drawn: {e}"));
            let round: i128 = h
                .contours
                .iter()
                .map(|c| ll_core::flatten::area2(&ll_core::flatten::flatten(c, 50)).abs())
                .map(i128::from)
                .sum();
            let cells: i128 = h
                .shapes
                .iter()
                .flatten()
                .map(|r| i128::from(ll_core::flatten::area2(r)))
                .sum();
            // Of the piece's 31 400 mm²; a plain layer has its hang hole.
            let cut = mm2(round + cells);
            let least = if *f == "solid" { 10 } else { 2_000 };
            assert!(cut >= least, "{name} cuts out {cut} mm²");
            assert!(cut < 25_000, "{name} cuts out {cut} mm²");
        }
    }

    #[test]
    fn patterns_the_rim_cuts_reach_it_all_the_way_round() {
        for f in [
            "web",
            "islamic",
            "penrose",
            "truchet",
            "voronoi",
            "sunflower",
        ] {
            let h = DRAWN[f].0.as_ref().unwrap();
            // The farthest a cell goes out in each degree.
            let mut out = [0_f64; 360];
            for p in h.shapes.iter().flatten().flatten() {
                let (x, y) = (f64::from(p.x), f64::from(p.y));
                let a = libm::atan2(y, x).to_degrees().rem_euclid(360.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a whole degree, 0 to 359"
                )]
                let k = (a as usize).min(359);
                out[k] = out[k].max(libm::hypot(x, y));
            }
            // Degrees with a cell at the rim, on each of the four sides.
            let rim = out.iter().copied().fold(0.0, f64::max) - 2_000.0;
            let side = |k: usize| {
                let from = 315 + 90 * k;
                (from..from + 90).filter(|k| out[k % 360] > rim).count()
            };
            let sides: Vec<usize> = (0..4).map(side).collect();
            let (least, most) = (sides.iter().min().unwrap(), sides.iter().max().unwrap());
            assert!(
                least * 4 >= most * 3,
                "{f}'s cells reach the rim on {sides:?} degrees of each side"
            );
        }
    }

    #[test]
    fn every_name_a_setting_takes_is_offered_and_works() {
        let same = |f: &str, key: &str, all: &[&str]| {
            let ours: Vec<&str> = choices(f, key).iter().map(|c| c.0).collect();
            assert_eq!(ours, all, "{f}'s {key}");
        };
        same("rosette", "motifs", &crate::rosette::Motif::NAMES);
        same("kumiko", "pattern", &crate::kumiko::Pattern::NAMES);
        same("islamic", "tiling", &crate::islamic::Tiling::NAMES);
        same("julia", "c", &crate::julia::NAMES);
        same("shape", "folk", &crate::folk::NAMES);
        same(
            "isohedral",
            "group",
            &crate::isohedral::Kind::ALL.map(crate::isohedral::Kind::name),
        );
        for (f, key) in [
            ("lace", "motif"),
            ("kumiko", "pattern"),
            ("julia", "form"),
            ("truchet", "fill"),
            ("truchet", "bridges"),
            ("flower", "fill"),
            ("moire", "form"),
            ("fractal", "kind"),
            ("curve", "kind"),
            ("reaction", "preset"),
            ("lsystem", "preset"),
            ("texture", "kind"),
            ("texture", "tone"),
            ("isohedral", "group"),
            ("shape", "folk"),
        ] {
            for (id, name) in choices(f, key) {
                let own = ParamValue::Text((*id).to_owned());
                let (h, read) = holes_and_settings(&band(f, &[(key, id)]), &round(), &CTX);
                h.unwrap_or_else(|e| panic!("{f}, {name}: {e}"));
                let found = read.iter().any(|s| s.key.0 == key && s.value == own);
                assert!(found, "{f} doesn't read {key} {id}");
            }
        }
    }

    /// The default a setting is shown with is the one that's drawn: writing
    /// every default into the band changes nothing.
    #[test]
    fn the_defaults_shown_are_the_ones_drawn() {
        for (f, (plain, read)) in DRAWN.iter().filter(|(f, _)| **f != "photo") {
            let mut full = band(f, &[]);
            for s in read {
                full.params.insert(s.key.clone(), s.value.clone());
            }
            assert_eq!(*plain, holes(&full, &round(), &CTX), "{f}");
        }
    }
}
