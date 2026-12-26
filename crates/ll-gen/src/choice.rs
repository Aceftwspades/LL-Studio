//! What you choose about a style's pattern as a whole: a rosette's repeats, a
//! Julia set by its name, the roll of what's drawn by chance. The recipe keeps
//! the choices (`Recipe::choices`) and [`crate::recipe`] spreads each over the
//! layers, so the layers still belong together: windows that nest, one ground
//! for every layer of a relief. One that nobody made is the style's own, so a
//! recipe without any makes the style as it always was.
//!
//! [`others`] draws them again, for Shuffle and Variations.

use crate::recipe::Wood;
use crate::style::{Style, make};
use crate::words::{self, Unit, Words};
use ll_model::project::{Layer, ParamValue};
use ll_model::recipe::{Choices, Recipe};
use ll_model::rng::Rng;
use ll_model::units::Um;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Names a choice can have, each with what it's shown as.
pub type Names = &'static [(&'static str, &'static str)];

/// What a choice can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// A number, in the unit its words name.
    Number(Span),
    /// One of these; the first is the style's own.
    Name(Names),
    /// One of these, or words of your own, with an example of those.
    Words(Names, &'static str),
    /// The roll of what's drawn by chance: any number from 0, which is the
    /// style's own.
    Roll,
}

/// The numbers a choice can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// The style's own.
    pub own: i64,
    /// The least and the most.
    pub range: (i64, i64),
    /// What's drawn: from, to, and the step between two.
    pub draw: (i64, i64, i64),
}

/// When a choice changes anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Always.
    Always,
    /// While the piece has a back layer (a backlit one has a diffuser).
    Back,
    /// While the choice of this key is one of these names.
    Is(&'static str, &'static [&'static str]),
}

/// One thing to choose about a style's pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Its key in the recipe.
    pub key: &'static str,
    /// Its name, what it does and how its value reads.
    pub words: Words,
    /// What it can be.
    pub of: Of,
    /// When it changes anything.
    pub when: When,
    /// Left as it is when the others are drawn again: it's what the piece
    /// shows, not how.
    pub stays: bool,
}

/// The highest roll that's drawn (any higher one can be typed).
const ROLLS: u64 = 9_999;

/// Another roll than `not`, from `seed`.
#[must_use]
pub fn roll(seed: u64, not: i64) -> i64 {
    let one = 1 + i64::try_from(Rng::new(seed).below(ROLLS - 1)).unwrap_or(0);
    if not > 0 && one >= not { one + 1 } else { one }
}

impl Choice {
    const fn new(key: &'static str, name: &'static str, about: &'static str, of: Of) -> Self {
        let unit = match of {
            Of::Name(_) | Of::Words(..) => Unit::Name,
            Of::Number(_) | Of::Roll => Unit::Count,
        };
        Self {
            key,
            words: Words { name, about, unit },
            of,
            when: When::Always,
            stays: false,
        }
    }

    const fn when(self, when: When) -> Self {
        Self { when, ..self }
    }

    const fn stays(self) -> Self {
        Self {
            stays: true,
            ..self
        }
    }

    /// A number of `unit`.
    const fn number(
        key: &'static str,
        name: &'static str,
        about: &'static str,
        unit: Unit,
        span: Span,
    ) -> Self {
        Self {
            words: Words { name, about, unit },
            ..Self::new(key, name, about, Of::Number(span))
        }
    }

    /// The number `v` as its value.
    #[must_use]
    pub fn value(&self, v: i64) -> ParamValue {
        match self.words.unit {
            Unit::Length => Um::new_checked(v).map_or(ParamValue::Int(v), ParamValue::Len),
            _ => ParamValue::Int(v),
        }
    }

    /// The style's own.
    #[must_use]
    pub fn own(&self) -> ParamValue {
        match self.of {
            Of::Number(s) => self.value(s.own),
            Of::Name(list) | Of::Words(list, _) => {
                ParamValue::Text(list.first().map_or("", |n| n.0).to_owned())
            }
            Of::Roll => ParamValue::Int(0),
        }
    }

    /// What `made` says of it, where that's something it can be, else the
    /// style's own.
    #[must_use]
    pub fn read(&self, made: &Choices) -> ParamValue {
        match (self.of, made.get(self.key)) {
            (Of::Number(s), Some(v)) => {
                let v = v.number().unwrap_or(s.own);
                self.value(v.clamp(s.range.0, s.range.1))
            }
            (Of::Roll, Some(ParamValue::Int(v))) => ParamValue::Int((*v).max(0)),
            (Of::Name(list), Some(ParamValue::Text(t))) if list.iter().any(|n| n.0 == t) => {
                ParamValue::Text(t.clone())
            }
            (Of::Words(..), Some(ParamValue::Text(t))) => ParamValue::Text(t.clone()),
            _ => self.own(),
        }
    }

    /// Makes it `value`; the style's own isn't written down.
    pub fn set(&self, made: &mut Choices, value: ParamValue) {
        if value == self.own() {
            made.remove(self.key);
        } else {
            made.insert(self.key.to_owned(), value);
        }
    }

    /// What's wrong with `words` of your own, if anything is.
    #[must_use]
    pub fn problem(&self, words: &str) -> Option<String> {
        let words = words.trim();
        match self.key {
            "shape" if !words.is_empty() => crate::sdf::parse(words).err().map(|e| e.0),
            "set" => match crate::julia::parse_c(words) {
                None => Some("Write a set as two numbers, each within ±2: -0.12, 0.74".to_owned()),
                Some(c) => (!crate::julia::connected(c)).then(|| {
                    "That set is dust: its windows would fall apart. Try numbers nearer to 0"
                        .to_owned()
                }),
            },
            _ => None,
        }
    }

    /// `value` in words, with its name.
    #[must_use]
    pub fn told(&self, value: &ParamValue) -> String {
        let name = self.words.name;
        let shown = |v: i64, per: i64| {
            let (sign, v) = (if v < 0 { "-" } else { "" }, v.abs());
            match (v / per, (v % per) * 10 / per) {
                (whole, 0) => format!("{sign}{whole}"),
                (whole, rest) => format!("{sign}{whole}.{rest}"),
            }
        };
        match value {
            ParamValue::Int(v) => match self.words.unit {
                Unit::Angle => format!("{name} {}°", shown(*v, 1_000)),
                Unit::Percent => format!("{name} {} %", shown(*v, 10)),
                Unit::Decimal => format!("{name} {}", shown(*v, 1_000)),
                _ => format!("{name} {v}"),
            },
            ParamValue::Len(v) => format!("{name} {} mm", shown(i64::from(v.get()), 1_000)),
            ParamValue::Bool(on) => format!("{name} {}", if *on { "on" } else { "off" }),
            ParamValue::Text(t) => {
                let shown = match self.of {
                    Of::Name(list) | Of::Words(list, _) => list.iter().find(|n| n.0 == t),
                    _ => None,
                };
                format!("{name}: {}", shown.map_or(t.as_str(), |n| n.1))
            }
        }
    }

    fn drawn(&self, rng: &mut Rng) -> ParamValue {
        let pick = |rng: &mut Rng, n: u64| i64::try_from(rng.below(n)).unwrap_or(0);
        match self.of {
            Of::Number(Span {
                draw: (from, to, step),
                ..
            }) => {
                let steps = u64::try_from((to - from) / step.max(1)).unwrap_or(0) + 1;
                self.value(from + step * pick(rng, steps))
            }
            Of::Name(list) | Of::Words(list, _) => {
                let k = pick(rng, u64::try_from(list.len()).unwrap_or(1));
                let name = usize::try_from(k).ok().and_then(|k| list.get(k));
                ParamValue::Text(name.map_or("", |n| n.0).to_owned())
            }
            Of::Roll => ParamValue::Int(1 + pick(rng, ROLLS)),
        }
    }

    /// How far apart two of its values are, 0 to 1.
    fn apart(&self, a: &ParamValue, b: &ParamValue) -> f64 {
        let number = |v: &ParamValue| v.number().unwrap_or(0);
        match self.of {
            Of::Number(s) => {
                let whole = (s.draw.1 - s.draw.0).max(1);
                #[expect(clippy::cast_precision_loss, reason = "small numbers")]
                let k = (number(a) - number(b)).abs() as f64 / whole as f64;
                k.min(1.0)
            }
            // Another roll of the same settings: another piece of the same
            // kind.
            Of::Roll => f64::from(a != b) * 0.4,
            _ => f64::from(a != b),
        }
    }
}

/// What was chosen, for [`crate::recipe`] to read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chosen<'a>(pub(crate) &'a Choices);

/// No choices made.
static NONE: Choices = Choices::new();

impl Chosen<'_> {
    /// Every choice the style's own.
    pub(crate) const OWN: Chosen<'static> = Chosen(&NONE);

    /// A number.
    pub(crate) fn number(self, c: &Choice) -> i32 {
        let v = c.read(self.0).number().unwrap_or(0);
        i32::try_from(v).unwrap_or(0)
    }

    /// The same as a count.
    pub(crate) fn count(self, c: &Choice) -> u32 {
        u32::try_from(self.number(c)).unwrap_or(0)
    }

    /// A number of thousandths, as a factor (1 exactly at 1000).
    pub(crate) fn share(self, c: &Choice) -> f64 {
        f64::from(self.number(c)) / 1_000.0
    }

    /// A name.
    pub(crate) fn name(self, c: &Choice) -> String {
        match c.read(self.0) {
            ParamValue::Text(t) => t,
            _ => String::new(),
        }
    }

    /// Whether it's the style's own.
    pub(crate) fn is_own(self, c: &Choice) -> bool {
        c.read(self.0) == c.own()
    }

    /// The seed of layer `i`, which the style itself would seed `own`.
    pub(crate) fn seed(self, i: u32, own: u64) -> u64 {
        match ROLL.read(self.0) {
            ParamValue::Int(v) if v > 0 => {
                let roll = u64::try_from(v).unwrap_or(0);
                // The rolls and the layers each far apart.
                roll.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ u64::from(i + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93)
            }
            _ => own,
        }
    }
}

/// A percentage of the usual.
const fn usual(from: i64, to: i64) -> Span {
    Span {
        own: 1_000,
        range: (from, to),
        draw: (from, to, 100),
    }
}

const fn span(own: i64, range: (i64, i64), draw: (i64, i64, i64)) -> Span {
    Span { own, range, draw }
}

/// The roll of what's drawn by chance.
pub(crate) const ROLL: Choice = Choice::new(
    "roll",
    "Roll",
    "This pattern is drawn by chance: every roll is another drawing, and the same number always gives the same one (0: the style's own)",
    Of::Roll,
);

/// What the mandalas have at the very back.
pub(crate) const BACK: Choice = Choice::new(
    "back",
    "Back layer",
    BACK_ABOUT,
    Of::Name(&[
        ("flower", "Flower of Life"),
        ("stars", "Islamic stars"),
        ("rosette", "Rosette"),
        ("sunflower", "Sunflower"),
        ("hemp", "Hemp leaf"),
        ("circles", "Circle packing"),
        ("plain", "Plain"),
    ]),
)
.when(When::Back);

const BACK_ABOUT: &str = "What you see at the bottom, through the window in the middle";

const WINDOW: &str = "How wide the middle is open on the deepest layer that's open there. It opens up toward the front";

const fn window(own: i64) -> Choice {
    Choice::number(
        "window",
        "Window",
        WINDOW,
        Unit::Percent,
        span(own, (100, own + 200), (own - 50, own + 150, 50)),
    )
}

const fn cells(least: i64, most: i64) -> Choice {
    Choice::number(
        "cells",
        "Cells",
        "Their size, against the usual",
        Unit::Percent,
        usual(least, most),
    )
}

// Lace mandala.
pub(crate) const LACE_WINDOW: Choice = window(250);
pub(crate) const LACE_CELL: Choice = Choice::number(
    "cell",
    "Cells",
    "How far apart the spokes are at each window",
    Unit::Length,
    span(9_000, (7_000, 20_000), (7_000, 15_000, 2_000)),
);
pub(crate) const LACE_RINGS: Choice = Choice::number(
    "rings",
    "Rings",
    "How far apart",
    Unit::Length,
    span(22_000, (12_000, 40_000), (14_000, 34_000, 4_000)),
);
pub(crate) const LACE_TWIST: Choice = Choice::number(
    "twist",
    "Lean",
    "How far the spokes lean over on their way out",
    Unit::Percent,
    span(1_000, (0, 1_000), (0, 1_000, 250)),
);
pub(crate) const LACE_WAY: Choice = Choice::new(
    "way",
    "They lean",
    "Which way, layer by layer",
    Of::Name(&[("both", "To and fro"), ("one", "All one way")]),
);

// Vortex.
pub(crate) const VORTEX_SIDES: Choice = Choice::number(
    "sides",
    "Sides",
    "The windows'",
    Unit::Count,
    span(6, (3, 12), (3, 8, 1)),
);
pub(crate) const VORTEX_STEP: Choice = Choice::number(
    "step",
    "Twist",
    "How far each window turns from the one behind it",
    Unit::Angle,
    span(6_000, (-30_000, 30_000), (-12_000, 12_000, 3_000)),
);
pub(crate) const VORTEX_WINDOW: Choice = window(350);

// Aligned spokes.
pub(crate) const ALIGNED_SPOKES: Choice = Choice::number(
    "spokes",
    "Spokes",
    "How many, against the usual",
    Unit::Percent,
    span(1_000, (600, 1_500), (700, 1_200, 100)),
);
pub(crate) const ALIGNED_RINGS: Choice = Choice::number(
    "rings",
    "Rings",
    "How far apart",
    Unit::Length,
    span(30_000, (15_000, 60_000), (18_000, 42_000, 6_000)),
);
pub(crate) const ALIGNED_WINDOW: Choice = window(250);

// The banded mandalas.
pub(crate) const FOLDS: Choice = Choice::number(
    "folds",
    "Repeats",
    "How often each layer's innermost motif repeats (rings further out double it as they get room)",
    Unit::Count,
    span(12, (5, 24), (8, 18, 2)),
);
pub(crate) const BANDED_WINDOW: Choice = window(200);
pub(crate) const OFFSET: Choice = Choice::new(
    "offset",
    "Each layer",
    "How it lies on the one behind it",
    Of::Name(&[
        ("between", "Between its motifs"),
        ("line", "In line with it"),
    ]),
);
pub(crate) const ROSETTE_MOTIFS: Choice = Choice::new(
    "motifs",
    "Motifs",
    "What the rings are made of, taken in turn from layer to layer",
    Of::Name(&[
        (
            "petals,zigzag,scallop,spokes",
            "Petals, zigzag, scallops, spokes",
        ),
        ("petals,scallop", "Petals and scallops"),
        ("scallop,spokes", "Scallops and spokes"),
        ("petals,zigzag", "Petals and zigzag"),
        ("petals,spiral,scallop", "Petals, spiral, scallops"),
        ("lattice,petals", "Lattice and petals"),
        ("petals", "Petals"),
        ("scallop", "Scallops"),
        ("zigzag", "Zigzag"),
    ]),
);
pub(crate) const GUILLOCHE_MOTIFS: Choice = Choice::new(
    "motifs",
    "Curves",
    "What the rings are made of, taken in turn from layer to layer",
    Of::Name(&[
        (
            "wave,lattice,loops,braid,spiral",
            "Waves, lattice, loops, braid, spiral",
        ),
        ("lattice,spiral", "Lattice and spiral"),
        ("wave,braid", "Waves and braid"),
        ("loops,wave", "Loops and waves"),
        ("lissajous,wave,lattice", "Figure eights, waves, lattice"),
        ("lattice", "Lattice"),
        ("braid", "Braid"),
        ("spiral", "Spiral"),
    ]),
);

// Islamic stars.
pub(crate) const STARS: Choice = Choice::new(
    "stars",
    "Stars",
    "The tilings they're drawn on, taken in turn from layer to layer",
    Of::Name(&[
        ("octagon,hex,square,cairo", "Eight, six and ten points"),
        ("dodeca,rhombitri,dodeca-tri", "Twelve and six points"),
        ("octagon,square", "Eight points"),
        ("hex,trihex,rhombitri", "Six points"),
        ("deltoidal,rhombille,triakis", "Kites and blocks"),
        ("snub-square,snub-hex,elongated", "Turned squares"),
        ("cairo,floret,prismatic", "Pentagons"),
    ]),
);
pub(crate) const STAR_ANGLE: Choice = Choice::number(
    "angle",
    "Sharper",
    "The stars' points, against the usual. Under 0: blunter, with wide centres",
    Unit::Angle,
    span(0, (-15_000, 12_000), (-10_000, 10_000, 5_000)),
);
pub(crate) const STAR_SIZE: Choice = cells(800, 1_500);
pub(crate) const STAR_WINDOW: Choice = window(200);

// Voronoi and sunflower.
pub(crate) const VORONOI_CELLS: Choice = cells(800, 1_500);
pub(crate) const VORONOI_WINDOW: Choice = window(200);
pub(crate) const SUNFLOWER_TURN: Choice = Choice::number(
    "turn",
    "Turn",
    "Each layer's, from the one behind it",
    Unit::Angle,
    span(137_508, (0, 360_000), (0, 160_000, 20_000)),
);

// Circle packing.
pub(crate) const PACKING_WINDOW: Choice = window(200);
pub(crate) const PACKING_TURN: Choice = Choice::number(
    "turn",
    "Turn",
    "Each layer's, from the one behind it",
    Unit::Angle,
    span(11_000, (0, 60_000), (0, 30_000, 5_000)),
);
pub(crate) const PACKING_BACK: Choice = Choice::new(
    "back",
    "Back layer",
    BACK_ABOUT,
    Of::Name(&[
        ("circles", "Circle packing"),
        ("flower", "Flower of Life"),
        ("stars", "Islamic stars"),
        ("rosette", "Rosette"),
        ("sunflower", "Sunflower"),
        ("hemp", "Hemp leaf"),
        ("plain", "Plain"),
    ]),
)
.when(When::Back);
pub(crate) const PACKING_CIRCLES: Choice = Choice::number(
    "circles",
    "Its circles",
    "Round the middle one, on the back layer",
    Unit::Count,
    span(3, (3, 12), (3, 5, 1)),
)
.when(When::Is("back", &["circles"]));

// Doyle spirals.
pub(crate) const ARMS: Choice = Choice::new(
    "arms",
    "Arms",
    "How many spirals wind one way, and how many the other",
    Of::Name(&[
        ("8,13", "8 and 13"),
        ("13,8", "13 and 8"),
        ("5,8", "5 and 8"),
        ("8,5", "8 and 5"),
        ("7,7", "7 and 7"),
        ("9,9", "9 and 9"),
        ("6,12", "6 and 12"),
        ("4,10", "4 and 10"),
        ("10,15", "10 and 15"),
    ]),
);
pub(crate) const BOWLS: Choice = Choice::number(
    "bowls",
    "Bowls",
    "How much smaller each circle is by the back: more makes steeper bowls",
    Unit::Percent,
    span(600, (200, 750), (300, 700, 100)),
);

// Bokeh.
pub(crate) const DOTS: Choice = Choice::number(
    "dots",
    "Dots",
    "Their size, against the usual",
    Unit::Percent,
    usual(800, 1_600),
);

// Kumiko.
pub(crate) const KUMIKO: Choice = Choice::new(
    "pattern",
    "Pattern",
    "The infill's",
    Of::Name(words::KUMIKO),
);
pub(crate) const KUMIKO_CELLS: Choice = cells(900, 1_600);

// Moiré.
pub(crate) const MOIRE: Choice = Choice::new(
    "form",
    "Lines",
    "Each layer's, shifted a little from the one behind it",
    Of::Name(words::MOIRE),
);
pub(crate) const MOIRE_PITCH: Choice = Choice::number(
    "pitch",
    "Spacing",
    "Against the finest this wood takes",
    Unit::Percent,
    span(1_000, (1_000, 2_500), (1_000, 1_800, 200)),
);
pub(crate) const MOIRE_TURN: Choice = Choice::number(
    "turn",
    "Turn",
    "Each layer's, from the one behind it: less makes broader fringes",
    Unit::Angle,
    span(4_000, (1_000, 20_000), (2_000, 10_000, 2_000)),
)
.when(When::Is("form", &["lines"]));
pub(crate) const MOIRE_LOBES: Choice = Choice::number(
    "lobes",
    "Lobes",
    "How many more spokes each layer has than the one behind it, as far as there's room",
    Unit::Count,
    span(3, (1, 12), (1, 7, 1)),
)
.when(When::Is("form", &["spokes"]));

// Fractals.
pub(crate) const FRACTAL: Choice = Choice::new("kind", "Fractal", "", Of::Name(words::FRACTAL));
pub(crate) const FRACTAL_TURN: Choice = Choice::number(
    "turn",
    "Turn",
    "Turns the whole pattern",
    Unit::Angle,
    span(0, (-180_000, 180_000), (0, 45_000, 45_000)),
);
pub(crate) const FRACTAL_STEP: Choice = Choice::number(
    "step",
    "Steps",
    "How much smaller the holes are on the second layer, all round. Those behind it take off as much again or a little more",
    Unit::Length,
    span(1_500, (0, 4_000), (500, 2_500, 500)),
);

// Op art.
pub(crate) const SQUARES: Choice = Choice::number(
    "squares",
    "Squares",
    "Their size, against the usual",
    Unit::Percent,
    usual(800, 1_600),
);
pub(crate) const BULGE: Choice = Choice::number(
    "bulge",
    "Bulge",
    "How far the middle swells, against the usual",
    Unit::Percent,
    span(1_000, (0, 3_000), (400, 2_200, 300)),
);
pub(crate) const BULGE_WIDTH: Choice = Choice::number(
    "width",
    "Bulge width",
    "Against the usual",
    Unit::Percent,
    usual(500, 1_500),
);

// Julia sets.
pub(crate) const JULIA: Choice = Choice::new(
    "set",
    "Set",
    "What the tunnel leads down to",
    Of::Words(words::JULIA, "Or your own: -0.12, 0.74"),
);

// Chladni figures.
pub(crate) const CHLADNI_TURN: Choice = Choice::number(
    "turn",
    "Turn",
    "Each figure's, from the one in front of it",
    Unit::Angle,
    span(20_000, (0, 90_000), (0, 45_000, 5_000)),
);

// Ripples.
pub(crate) const DROPS: Choice = Choice::number(
    "sources",
    "Drops",
    "Where ripples start",
    Unit::Count,
    span(6, (1, 12), (2, 7, 1)),
);
pub(crate) const WAVES: Choice = Choice::number(
    "waves",
    "Waves",
    "From crest to crest, against the usual",
    Unit::Percent,
    span(1_000, (700, 2_000), (700, 1_200, 100)),
);
pub(crate) const SPREAD: Choice = Choice::number(
    "spread",
    "Drops sit at",
    "From the middle, against the usual",
    Unit::Percent,
    span(1_000, (300, 2_500), (800, 2_000, 200)),
);

// Shapes.
pub(crate) const SHAPE: Choice = Choice::new(
    "shape",
    "Shape",
    "What the tunnel leads down to",
    Of::Words(SHAPES, "Or your own: star(5, 60, 25)"),
);
const SHAPES: Names = &[
    ("", "Six stars"),
    ("fit(82, star(8, 62, 30))", "Star"),
    (
        "fit(82, move(0, -5, turn(45, smooth(4, box(56, 56), move(28, 0, circle(28)), \
         move(0, 28, circle(28))))))",
        "Heart",
    ),
    (
        "fit(82, turn(90, smooth(8, polar(5, move(34, 0, circle(20))), circle(26))))",
        "Blossom",
    ),
    (
        "fit(82, turn(30, union(polygon(6, 22), polar(6, union(line(0, 0, 60, 0, 9), \
         line(38, 0, 52, 18, 7), line(38, 0, 52, -18, 7))))))",
        "Snowflake",
    ),
    (
        "fit(82, turn(90, smooth(6, polar(3, move(26, 0, circle(24))), circle(12))))",
        "Trefoil",
    ),
    (
        "fit(82, subtract(circle(54), move(26, 0, circle(44))))",
        "Crescent moon",
    ),
    (
        "fit(82, union(polar(12, move(50, 0, box(16, 9, 2))), circle(46)))",
        "Gear",
    ),
    ("fit(82, polygon(6, 56))", "Hexagon"),
];
pub(crate) const SHAPE_STEP: Choice = Choice::number(
    "step",
    "Steps",
    "How much wider each window is than the one behind it, all round, \
     where there's room for it",
    Unit::Length,
    span(5_000, (1_500, 10_000), (3_000, 7_000, 1_000)),
);

// Folk paper-cuts.
pub(crate) const FOLK: Choice = Choice::new("motif", "Motif", "", Of::Name(words::FOLK));
pub(crate) const FOLK_GROW: Choice = Choice::number(
    "grow",
    "Steps",
    "How much wider the holes are on the front than on the back",
    Unit::Length,
    span(3_000, (0, 6_000), (1_500, 4_500, 500)),
);

// Mazes.
pub(crate) const MAZE_RINGS: Choice = Choice::number(
    "rings",
    "Passages",
    "How many, against the most there's room for",
    Unit::Percent,
    span(1_000, (400, 1_000), (500, 1_000, 100)),
);

// Quasicrystals.
pub(crate) const POINTS: Choice = Choice::new(
    "star",
    "Points",
    "How many the star in the middle has",
    Of::Name(&[
        ("10", "10"),
        ("8", "8"),
        ("12", "12"),
        ("14", "14"),
        ("16", "16"),
    ]),
);
pub(crate) const RHOMB_SIZE: Choice = Choice::number(
    "cells",
    "Tiles",
    "Their size, against the usual",
    Unit::Percent,
    usual(800, 1_500),
);

// Reaction–diffusion.
pub(crate) const REACTION: Choice =
    Choice::new("pattern", "Pattern", "", Of::Name(words::REACTION));

// Celtic knots.
pub(crate) const LOBES: Choice = Choice::number(
    "lobes",
    "Lobes",
    "Round the deepest knot: each one further forward has one more",
    Unit::Count,
    span(8, (4, 24), (5, 11, 1)),
);
pub(crate) const STRAND: Choice = Choice::number(
    "strand",
    "Strand",
    "Its width, against the usual",
    Unit::Percent,
    span(1_000, (700, 2_000), (800, 1_300, 100)),
);
pub(crate) const KNOT_WINDOW: Choice = Choice::number(
    "window",
    "Window",
    WINDOW,
    Unit::Percent,
    span(250, (150, 450), (200, 400, 50)),
);

// Rose windows.
pub(crate) const LIGHTS: Choice = Choice::number(
    "windows",
    "Windows",
    "Long lights round the middle one",
    Unit::Count,
    span(8, (3, 16), (6, 12, 1)),
);
pub(crate) const FOILS: Choice = Choice::number(
    "lobes",
    "Centre lobes",
    "The middle window's (0: chosen for you)",
    Unit::Count,
    span(0, (0, 12), (4, 8, 1)),
);
pub(crate) const OCULUS: Choice = Choice::number(
    "centre",
    "Centre",
    "The middle window's share of the radius",
    Unit::Percent,
    span(300, (100, 500), (180, 420, 40)),
);

// Art deco sunbursts.
pub(crate) const RAYS: Choice = Choice::number(
    "rays",
    "Rays",
    "Pairs of a long and a short one",
    Unit::Count,
    span(8, (4, 24), (6, 14, 1)),
);
pub(crate) const SUN: Choice = Choice::number(
    "sun",
    "Sun",
    "Its share of the radius",
    Unit::Percent,
    span(220, (80, 450), (140, 380, 40)),
);
pub(crate) const TIER: Choice = Choice::number(
    "tier",
    "Ring",
    "How far out the points of the short rays reach",
    Unit::Percent,
    span(560, (350, 800), (440, 680, 60)),
);

// Topographic reliefs.
pub(crate) const EVEN_STEPS: Choice = Choice::number(
    "even",
    "Even steps",
    "How alike they are in width. 0 %: the same height apart, as on a map",
    Unit::Percent,
    span(600, (0, 1_000), (0, 1_000, 200)),
);

// Hyperbolic tilings.
pub(crate) const TILES: Choice = Choice::new(
    "tiles",
    "Tiles",
    "How many sides they have, and how many meet at a corner",
    Of::Name(&[
        ("5,4", "Pentagons, four at a corner"),
        ("6,4", "Hexagons, four at a corner"),
        ("8,3", "Octagons, three at a corner"),
        ("4,5", "Squares, five at a corner"),
        ("7,3", "Heptagons, three at a corner"),
        ("3,7", "Triangles, seven at a corner"),
        ("4,6", "Squares, six at a corner"),
        ("5,5", "Pentagons, five at a corner"),
    ]),
);
pub(crate) const IN_THE_MIDDLE: Choice = Choice::new(
    "middle",
    "In the middle",
    "What the tiles are round",
    Of::Name(&[("tile", "A tile"), ("corner", "A corner")]),
);

// Leaf veins.
pub(crate) const VEINS: Choice = Choice::number(
    "veins",
    "Veins",
    "Starting at the rim",
    Unit::Count,
    span(5, (1, 16), (3, 9, 1)),
);
pub(crate) const VEIN_CELLS: Choice = cells(900, 1_600);

// Isohedral tessellations.
pub(crate) const SYMMETRY: Choice = Choice::new(
    "symmetry",
    "Symmetry",
    "How each tile becomes the next",
    Of::Name(&[
        ("p6", "Sixth turns (p6)"),
        ("p4", "Quarter turns (p4)"),
        ("p3", "Third turns (p3)"),
        ("p2", "Half turns (p2)"),
        ("p31m", "Third turns, mirrored (p31m)"),
        ("p4g", "Quarter turns, mirrored (p4g)"),
        ("cm", "Mirrors (cm)"),
        ("pgg", "Glides and half turns (pgg)"),
        ("pg", "Glides (pg)"),
        ("p1", "Shifts (p1)"),
    ]),
);
pub(crate) const BEND: Choice = Choice::number(
    "bend",
    "Bend",
    "How far the tiles' edges wander",
    Unit::Percent,
    span(220, (0, 300), (100, 300, 50)),
);
pub(crate) const TILE_SIZE: Choice = Choice::number(
    "size",
    "Tiles",
    "Their size, against the usual",
    Unit::Percent,
    usual(900, 1_500),
);

// Region fills.
pub(crate) const STRINGS: Choice = Choice::number(
    "strings",
    "Strings",
    "What parts the piece: the more layers, the more are added to these",
    Unit::Count,
    span(2, (1, 6), (1, 4, 1)),
);
pub(crate) const FILL_CELLS: Choice = cells(900, 1_600);

// Kolams.
pub(crate) const KOLAM_DOTS: Choice = Choice::number(
    "dots",
    "Dots",
    "Along each side in front, one more on each layer behind it",
    Unit::Count,
    span(3, (2, 8), (2, 5, 1)),
);
pub(crate) const LOOPS: Choice = Choice::number(
    "loops",
    "Loops",
    "More: more small loops round single dots. Fewer: longer strands that cross",
    Unit::Percent,
    span(250, (0, 700), (100, 500, 100)),
);
pub(crate) const KOLAM_TURN: Choice = Choice::number(
    "turn",
    "Turn",
    "Each layer's, from the one behind it",
    Unit::Angle,
    span(15_000, (0, 90_000), (0, 45_000, 15_000)),
);

// L-system wreaths.
pub(crate) const PLANT: Choice = Choice::new("plant", "Plant", "", Of::Name(words::PLANTS));
pub(crate) const PLANTS: Choice = Choice::number(
    "plants",
    "Plants",
    "Round the rim",
    Unit::Count,
    span(6, (3, 14), (4, 10, 1)),
);
pub(crate) const REACH: Choice = Choice::number(
    "reach",
    "Reach",
    "How far in the deepest layer's plants grow. Those in front of it stop sooner",
    Unit::Percent,
    span(820, (500, 950), (700, 900, 50)),
);

// Landscapes.
pub(crate) const RIDGES: Choice = Choice::new(
    "ridges",
    "Ridges",
    "",
    Of::Name(&[("soft", "Rounded"), ("faceted", "Straight-sided")]),
);
pub(crate) const SKY: Choice = Choice::new(
    "sky",
    "Sky",
    "A ring round the sun takes the place of a ridge",
    Of::Name(&[
        ("rings", "Sun with rings"),
        ("sun", "Sun"),
        ("moon", "Moon and stars"),
        ("empty", "Empty"),
    ]),
);
pub(crate) const LIFE: Choice = Choice::new(
    "trees",
    "Life",
    "Trees, rocks, a cabin and birds",
    Of::Name(&[("trees", "Trees and birds"), ("none", "None")]),
)
.stays();
pub(crate) const TREES: Choice = Choice::new(
    "kind",
    "Trees",
    "On the nearest ridges",
    Of::Name(&[
        ("firs", "Firs"),
        ("forest", "Forest"),
        ("broadleaf", "Broadleaf"),
        ("cypresses", "Cypresses"),
        ("mixed", "Firs and broadleaf"),
    ]),
)
.when(When::Is("trees", &["trees"]));

// Ornaments.
pub(crate) const ORNAMENT_MOTIFS: Choice = Choice::new(
    "motifs",
    "Motifs",
    "From the middle out",
    Of::Name(&[
        ("", "Chosen for the size"),
        ("petals", "Petals"),
        ("scallop", "Scallops"),
        ("zigzag", "Zigzag"),
        ("lattice", "Lattice"),
        ("loops", "Loops"),
        ("spiral,scallop", "Spiral and scallops"),
        ("petals,scallop", "Petals and scallops"),
        ("zigzag,scallop", "Zigzag and scallops"),
        ("spokes,petals", "Spokes and petals"),
    ]),
);
pub(crate) const ORNAMENT_FOLDS: Choice = Choice::number(
    "folds",
    "Repeats",
    "How often the innermost motif repeats",
    Unit::Count,
    span(12, (5, 24), (6, 16, 2)),
);

impl Style {
    /// What there is to choose about its pattern; nothing about a photo's,
    /// which is the photo.
    #[must_use]
    pub const fn choices(self) -> &'static [Choice] {
        match self {
            Style::Lace => &[
                LACE_CELL,
                LACE_RINGS,
                LACE_TWIST,
                LACE_WAY,
                LACE_WINDOW,
                BACK,
            ],
            Style::Rosette => &[ROSETTE_MOTIFS, FOLDS, OFFSET, BANDED_WINDOW, BACK],
            Style::Guilloche => &[GUILLOCHE_MOTIFS, FOLDS, OFFSET, BANDED_WINDOW, BACK],
            Style::Islamic => &[STARS, STAR_SIZE, STAR_ANGLE, STAR_WINDOW, BACK],
            Style::Voronoi => &[ROLL, VORONOI_CELLS, VORONOI_WINDOW, BACK],
            Style::Sunflower => &[VORONOI_CELLS, SUNFLOWER_TURN, VORONOI_WINDOW, BACK],
            Style::Apollonian => &[PACKING_WINDOW, PACKING_TURN, PACKING_BACK, PACKING_CIRCLES],
            Style::Doyle => &[ARMS, BOWLS],
            Style::Bokeh => &[ROLL, DOTS],
            Style::Kumiko => &[KUMIKO, KUMIKO_CELLS],
            Style::Moire => &[MOIRE, MOIRE_PITCH, MOIRE_TURN, MOIRE_LOBES],
            Style::Fractal => &[FRACTAL, FRACTAL_TURN, FRACTAL_STEP],
            Style::OpArt => &[SQUARES, BULGE, BULGE_WIDTH],
            Style::Julia => &[JULIA],
            Style::Chladni => &[ROLL, CHLADNI_TURN],
            Style::Ripple => &[DROPS, WAVES, SPREAD],
            Style::Shape => &[SHAPE, SHAPE_STEP],
            Style::Folk => &[FOLK, FOLK_GROW],
            Style::Maze => &[ROLL, MAZE_RINGS],
            Style::Quasicrystal => &[ROLL, POINTS, RHOMB_SIZE],
            Style::Reaction => &[REACTION, ROLL],
            Style::Knot => &[LOBES, STRAND, KNOT_WINDOW],
            Style::Tracery => &[LIGHTS, FOILS, OCULUS],
            Style::Deco => &[RAYS, SUN, TIER],
            Style::Hyperbolic => &[TILES, IN_THE_MIDDLE],
            Style::Growth => &[ROLL, VEINS, VEIN_CELLS],
            Style::Isohedral => &[ROLL, SYMMETRY, BEND, TILE_SIZE],
            Style::RegionFill => &[ROLL, STRINGS, FILL_CELLS],
            Style::Kolam => &[KOLAM_DOTS, LOOPS, KOLAM_TURN, ROLL],
            Style::Topo => &[ROLL, EVEN_STEPS],
            Style::Lsystem => &[PLANT, PLANTS, REACH],
            Style::Landscape => &[ROLL, RIDGES, SKY, LIFE, TREES],
            Style::Vortex => &[VORTEX_SIDES, VORTEX_STEP, VORTEX_WINDOW, BACK],
            Style::Aligned => &[ALIGNED_SPOKES, ALIGNED_RINGS, ALIGNED_WINDOW],
            Style::Ornament => &[ORNAMENT_MOTIFS, ORNAMENT_FOLDS],
            Style::Photo => &[],
        }
    }
}

/// What there is to choose about `r`'s pattern as it stands: a style's
/// choices without the ones that would change nothing now.
#[must_use]
pub fn open(r: &Recipe) -> Vec<&'static Choice> {
    let all = Style::from_id(&r.style).map_or(&[][..], Style::choices);
    all.iter().filter(|c| counts(r, all, c)).collect()
}

/// The choice, by its key, that says what a setting of `family` is on the
/// layers that are one drawing ([`ll_model::drawing`]). It's the same on all
/// of them, so that's the place to change it.
#[must_use]
pub fn decides(family: &str, key: &str) -> Option<&'static str> {
    let c = match (family, key) {
        ("tracery", "lancets") => &LIGHTS,
        ("tracery", "foils") => &FOILS,
        ("tracery", "centre") => &OCULUS,
        ("deco", "rays") => &RAYS,
        ("deco", "sun") => &SUN,
        ("deco", "tier") => &TIER,
        ("multigrid", "n") => &POINTS,
        ("multigrid", "side") => &RHOMB_SIZE,
        ("isohedral", "group") => &SYMMETRY,
        ("isohedral", "size") => &TILE_SIZE,
        ("isohedral", "bend") => &BEND,
        ("hyperbolic", "p" | "q") => &TILES,
        ("hyperbolic", "middle") => &IN_THE_MIDDLE,
        ("regionfill", "strings") => &STRINGS,
        ("topo", "even") => &EVEN_STEPS,
        ("reaction", "preset") => &REACTION,
        _ => return None,
    };
    Some(c.key)
}

/// Whether `c`, one of `all`, changes anything about `r` as it stands.
fn counts(r: &Recipe, all: &[Choice], c: &Choice) -> bool {
    match c.when {
        When::Always => true,
        // Only a piece of three layers or more has its back taken out.
        When::Back => !r.backlit || r.layers < 3,
        When::Is(key, one_of) => all.iter().find(|c| c.key == key).is_none_or(|of| {
            counts(r, all, of)
                && match of.read(&r.choices) {
                    ParamValue::Text(t) => one_of.contains(&t.as_str()),
                    _ => true,
                }
        }),
    }
}

/// How much a draw changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leap {
    /// One or two of the choices.
    Step,
    /// All of them.
    #[default]
    All,
}

/// The choices of `r` that a draw may change: not the ones kept.
#[must_use]
pub fn loose(r: &Recipe) -> Vec<&'static Choice> {
    let all = Style::from_id(&r.style).map_or(&[][..], Style::choices);
    all.iter()
        .filter(|c| !c.stays && !r.kept.contains(c.key))
        .collect()
}

/// `r`'s loose choices drawn again.
fn drawn(r: &Recipe, leap: Leap, rng: &mut Rng) -> Recipe {
    let mut next = r.clone();
    let mut these = loose(r);
    if leap == Leap::Step {
        let now: BTreeSet<&str> = open(r).iter().map(|c| c.key).collect();
        these.retain(|c| now.contains(c.key));
        rng.shuffle(&mut these);
        these.truncate(if rng.below(3) == 0 { 2 } else { 1 });
    }
    for c in &these {
        c.set(&mut next.choices, c.drawn(rng));
    }
    // Without what no longer counts, so two that make the same say the same.
    let open: BTreeSet<&str> = open(&next).iter().map(|c| c.key).collect();
    next.choices
        .retain(|k, _| open.contains(k.as_str()) || r.choices.contains_key(k));
    next
}

/// How far apart two recipes of one style are: the sum over what's to choose.
fn apart(a: &Recipe, b: &Recipe) -> f64 {
    let (mine, yours) = (open(a), open(b));
    mine.iter()
        .filter(|c| yours.contains(c))
        .map(|c| c.apart(&c.read(&a.choices), &c.read(&b.choices)))
        .sum()
}

/// Up to `n` other draws of `r`'s pattern, each a piece of its own in
/// `wood`: no two make the same, and none what `r` makes. What it keeps
/// (`Recipe::kept`) stays as it is. Of more than there's room for, those
/// that differ most from `r` and from each other. Fewer, or none, when
/// that's all there is.
#[must_use]
pub fn others(r: &Recipe, leap: Leap, n: usize, roll: u64, wood: Wood) -> Vec<Recipe> {
    /// Tried for each one wanted.
    const TRIES: usize = 12;
    if loose(r).is_empty() {
        return Vec::new();
    }
    let mut rng = Rng::new(roll);
    let layers = |r: &Recipe| make(r, wood).map(|p| p.layers);
    let Some(now) = layers(r) else {
        return Vec::new();
    };
    let mut seen: Vec<Vec<Arc<Layer>>> = vec![now];
    let mut pool: Vec<Recipe> = Vec::new();
    for _ in 0..n.max(1) * TRIES {
        let next = drawn(r, leap, &mut rng);
        if next.choices == r.choices || pool.contains(&next) {
            continue;
        }
        if let Some(l) = layers(&next)
            && !seen.contains(&l)
        {
            seen.push(l);
            pool.push(next);
        }
        // One is one: the first that differs.
        if n == 1 && !pool.is_empty() {
            return pool;
        }
    }
    // The farthest from all that's there already, one after another.
    let mut out: Vec<Recipe> = Vec::new();
    while out.len() < n && !pool.is_empty() {
        let near = |c: &Recipe| out.iter().map(|o| apart(o, c)).fold(apart(r, c), f64::min);
        let mut best = (0, f64::MIN);
        for (k, c) in pool.iter().enumerate() {
            let d = near(c);
            if d > best.1 {
                best = (k, d);
            }
        }
        out.push(pool.swap_remove(best.0));
    }
    out
}

/// What's chosen otherwise in `b` than in `a`, in words (a photo's size and
/// the like aside: only the pattern's choices).
#[must_use]
pub fn differs(a: &Recipe, b: &Recipe) -> Vec<String> {
    open(b)
        .into_iter()
        .filter(|c| c.read(&a.choices) != c.read(&b.choices))
        .map(|c| c.told(&c.read(&b.choices)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(style: Style) -> Recipe {
        // An ornament of a size whose own motifs aren't on the list too.
        let mm = if style == Style::Ornament { 140 } else { 200 };
        let layers = 5_u32.clamp(*style.layers().start(), *style.layers().end());
        Recipe::new(style.id(), layers, Um::new_checked(mm * 1_000).unwrap())
    }

    /// A photo has nothing to choose, and needs its picture.
    fn styles() -> impl Iterator<Item = Style> {
        Style::ALL.into_iter().filter(|s| *s != Style::Photo)
    }

    /// What it can be, a few of each.
    fn some(c: &Choice) -> Vec<ParamValue> {
        match c.of {
            Of::Number(s) => [s.draw.0, s.draw.1, s.range.0, s.range.1]
                .map(|v| c.value(v))
                .to_vec(),
            Of::Name(l) | Of::Words(l, _) => {
                l.iter().map(|n| ParamValue::Text(n.0.to_owned())).collect()
            }
            Of::Roll => vec![ParamValue::Int(1), ParamValue::Int(9_999)],
        }
    }

    /// Whatever's chosen, on as many layers as the style takes: every number
    /// a layer is given is one its pattern can have.
    #[test]
    fn no_choice_leads_a_layer_out_of_its_range() {
        use crate::family::{Ctx, Grain, settings};
        use ll_model::project::ParamKey;
        use std::collections::BTreeMap;
        let mut out = BTreeSet::new();
        // The least there's room for, in ply and in oak: a rectangle's pattern
        // is only as wide as it is.
        let least = [false, true]
            .into_iter()
            .flat_map(|rect| [Wood::PLY, Wood::of(2_500, 2_800, 1_800)].map(|wood| (rect, wood)));
        for style in styles() {
            let mm = if style == Style::Ornament { 100 } else { 120 };
            let size = Um::new_checked(mm * 1_000).unwrap();
            let mut own = Recipe::new(style.id(), *style.layers().end(), size);
            for (rect, wood) in least.clone() {
                own.rect = rect;
                let ctx = Ctx {
                    min_gap: wood.min_gap,
                    tol: 50,
                    cover: None,
                    grain: Grain::PLY,
                };
                let mut ranges = BTreeMap::new();
                let mut check = |r: &Recipe, what: &str| {
                    let piece = make(r, wood).unwrap();
                    for (k, l) in piece.layers.iter().enumerate() {
                        for b in &l.bands {
                            let hub = b.params.get(&ParamKey("hub".into())).cloned();
                            let of = ranges.entry((b.family.clone(), hub)).or_insert_with(|| {
                                let all = settings(b, &piece.outline, &ctx).into_iter();
                                all.filter_map(|s| Some((s.key, s.range?)))
                                    .collect::<BTreeMap<_, _>>()
                            });
                            for (key, v) in &b.params {
                                let (Some((lo, hi)), Some(v)) = (of.get(key), v.number()) else {
                                    continue;
                                };
                                if !(*lo..=*hi).contains(&v) {
                                    let shape = if rect { "rectangle" } else { "round" };
                                    out.insert(format!(
                                        "{style:?} {shape} {what}, layer {}: {} {v} isn't in {lo} to {hi}",
                                        k + 1,
                                        key.0,
                                    ));
                                }
                            }
                        }
                    }
                };
                check(&own, "as it comes");
                // Two at a time: one can take the other too far.
                for (k, a) in style.choices().iter().enumerate() {
                    for x in some(a) {
                        let mut one = own.clone();
                        a.set(&mut one.choices, x.clone());
                        for b in &style.choices()[k + 1..] {
                            for y in some(b) {
                                let mut two = one.clone();
                                b.set(&mut two.choices, y.clone());
                                check(&two, &format!("{}, {}", a.told(&x), b.told(&y)));
                            }
                        }
                        check(&one, &a.told(&x));
                    }
                }
            }
        }
        let list: Vec<String> = out.into_iter().collect();
        assert!(list.is_empty(), "{}", list.join("\n"));
    }

    #[test]
    fn another_roll_is_never_the_same_one() {
        let most = i64::try_from(ROLLS).unwrap();
        for not in [0, 1, 7, 5_000, most, most + 5] {
            for seed in 0..200 {
                let one = roll(seed, not);
                assert!((1..=most).contains(&one) && one != not, "{one}");
            }
        }
        assert_ne!(roll(1, 0), roll(2, 0));
    }

    #[test]
    fn every_choice_has_its_words_and_a_place_among_its_values() {
        for style in Style::ALL {
            let all = style.choices();
            assert_eq!(all.is_empty(), style == Style::Photo, "{style:?}");
            let keys: BTreeSet<&str> = all.iter().map(|c| c.key).collect();
            assert_eq!(keys.len(), all.len(), "{style:?} has a key twice");
            for c in all {
                assert!(!c.words.name.is_empty(), "{style:?} {}", c.key);
                match c.of {
                    Of::Number(s) => {
                        let ((least, most), (from, to, step)) = (s.range, s.draw);
                        assert!((least..=most).contains(&s.own), "{style:?} {}", c.key);
                        assert!(
                            least <= from && from < to && to <= most,
                            "{style:?} {}",
                            c.key
                        );
                        assert_eq!((to - from) % step, 0, "{style:?} {}", c.key);
                    }
                    Of::Name(l) | Of::Words(l, _) => {
                        assert!(l.len() > 1, "{style:?} {}", c.key);
                        let ids: BTreeSet<&str> = l.iter().map(|n| n.0).collect();
                        assert_eq!(ids.len(), l.len(), "{style:?} {}", c.key);
                        let Of::Words(_, hint) = c.of else {
                            continue;
                        };
                        // The example is one, as it stands.
                        let example = hint.split_once(": ").unwrap().1;
                        for words in l.iter().map(|n| n.0).chain([example]) {
                            assert_eq!(c.problem(words), None, "{style:?} {words}");
                        }
                    }
                    Of::Roll => {}
                }
            }
        }
    }

    #[test]
    fn the_styles_own_written_down_makes_the_same_piece() {
        for style in styles() {
            let plain = recipe(style);
            let mut full = plain.clone();
            for c in style.choices() {
                full.choices.insert(c.key.to_owned(), c.own());
            }
            for wood in [Wood::PLY, Wood::of(2_200, 2_500, 1_500)] {
                assert_eq!(make(&plain, wood), make(&full, wood), "{style:?}");
            }
            assert_eq!(differs(&plain, &full), Vec::<String>::new());
            // And what's put back isn't written down.
            for c in style.choices() {
                c.set(&mut full.choices, c.own());
            }
            assert_eq!(full, plain);
        }
    }

    #[test]
    fn every_choice_changes_the_piece() {
        for style in styles() {
            let own = recipe(style);
            for c in style.choices() {
                // With what it counts for chosen first.
                let mut base = own.clone();
                if let When::Is(key, one_of) = c.when {
                    let text = ParamValue::Text(one_of[0].to_owned());
                    base.choices.insert(key.to_owned(), text);
                }
                assert!(open(&base).contains(&c), "{style:?} {}", c.key);
                let now = make(&base, Wood::PLY).unwrap();
                for v in some(c) {
                    let mut r = base.clone();
                    c.set(&mut r.choices, v.clone());
                    let other = make(&r, Wood::PLY).unwrap();
                    let same = other.layers == now.layers;
                    assert_eq!(same, v == c.own(), "{style:?} {} {v:?}", c.key);
                    assert_eq!(other.layers.len(), now.layers.len());
                    let told: Vec<String> = if same { vec![] } else { vec![c.told(&v)] };
                    assert_eq!(differs(&base, &r), told, "{style:?} {}", c.key);
                }
            }
        }
    }

    /// The bands of `r`'s piece that are one drawing.
    fn in_step(r: &Recipe) -> Vec<Arc<ll_model::project::Band>> {
        let layers = make(r, Wood::PLY).unwrap().layers;
        let all = layers.iter().flat_map(|l| l.bands.iter().cloned());
        all.filter(|b| ll_model::drawing::in_step(b)).collect()
    }

    /// What's about the drawing is the same on all its layers, and what a
    /// choice says about it is known by that choice.
    #[test]
    fn layers_in_step_are_told_by_the_choices() {
        use ll_model::drawing::is_shared;
        use ll_model::project::ParamKey;
        let mut found = BTreeSet::new();
        for style in styles() {
            let own = recipe(style);
            let bands = in_step(&own);
            let Some(one) = bands.first() else {
                continue;
            };
            let piece = make(&own, Wood::PLY).unwrap();
            assert_eq!(piece.in_step(one).len(), bands.len(), "{style:?}");
            // All but a plain back; of a landscape, the rings of its sky.
            let least = if style == Style::Landscape { 2 } else { 4 };
            assert!(bands.len() >= least, "{style:?}: {}", bands.len());
            for b in &bands {
                for k in b.params.keys().filter(|k| is_shared(&b.family, k)) {
                    assert_eq!(b.params.get(k), one.params.get(k), "{style:?} {}", k.0);
                }
            }
            // (Its sun finds its place over whatever hills there are, so
            // every choice moves it and none says where it is.)
            let choices = style.choices().iter();
            for c in choices.filter(|c| style != Style::Landscape && c.of != Of::Roll) {
                for v in some(c) {
                    let mut r = own.clone();
                    c.set(&mut r.choices, v);
                    for (a, b) in bands.iter().zip(in_step(&r)) {
                        let keys: BTreeSet<&ParamKey> =
                            a.params.keys().chain(b.params.keys()).collect();
                        for k in keys {
                            if a.params.get(k) == b.params.get(k) || !is_shared(&b.family, k) {
                                continue;
                            }
                            let by = decides(&b.family, &k.0);
                            let open = style.choices().iter().any(|c| Some(c.key) == by);
                            assert!(open, "{style:?}: {} changes {}", c.key, k.0);
                            if by == Some(c.key) {
                                found.insert((b.family.clone(), k.0.clone()));
                            }
                        }
                    }
                }
            }
        }
        // And each of those does what it's down for.
        assert_eq!(found.len(), 17, "{found:?}");
    }

    #[test]
    fn a_draw_is_another_piece_and_the_same_roll_the_same_one() {
        for style in styles() {
            let r = recipe(style);
            for leap in [Leap::Step, Leap::All] {
                let eight = others(&r, leap, 8, 5, Wood::PLY);
                assert!(eight.len() >= 5, "{style:?}: {} others", eight.len());
                let mut pieces: Vec<_> = eight
                    .iter()
                    .chain([&r])
                    .map(|r| make(r, Wood::PLY).unwrap().layers)
                    .collect();
                for (k, a) in eight.iter().enumerate() {
                    let words = differs(&r, a);
                    assert!(!words.is_empty(), "{style:?}: {a:?}");
                    if leap == Leap::Step {
                        // One or two, or what comes with one.
                        assert!(words.len() <= 3, "{style:?}: {words:?}");
                    }
                    assert!(eight[..k].iter().all(|b| a.choices != b.choices));
                }
                while let Some(p) = pieces.pop() {
                    assert!(!pieces.contains(&p), "{style:?} came out the same twice");
                }
                assert_eq!(others(&r, leap, 8, 5, Wood::PLY), eight, "{style:?}");
            }
            let one = others(&r, Leap::All, 1, 6, Wood::PLY);
            assert_eq!(one.len(), 1, "{style:?}");
            assert_ne!(one[0].choices, r.choices);
        }
    }

    #[test]
    fn what_is_kept_stays() {
        let mut r = recipe(Style::Rosette);
        FOLDS.set(&mut r.choices, ParamValue::Int(9));
        r.kept = ["folds", "back"].map(str::to_owned).into();
        for o in others(&r, Leap::All, 8, 1, Wood::PLY) {
            assert_eq!(FOLDS.read(&o.choices), ParamValue::Int(9));
            assert_eq!(BACK.read(&o.choices), BACK.own());
            assert_eq!(o.kept, r.kept);
        }
        // With everything kept there's nothing to draw.
        r.kept = Style::Rosette
            .choices()
            .iter()
            .map(|c| c.key.to_owned())
            .collect();
        assert_eq!(others(&r, Leap::All, 8, 1, Wood::PLY), Vec::new());
        // Whether there's life in a landscape is for you to say.
        let r = recipe(Style::Landscape);
        for o in others(&r, Leap::All, 8, 1, Wood::PLY) {
            assert!(!o.choices.contains_key("trees"));
        }
    }

    #[test]
    fn a_landscape_has_every_sky_thats_on_its_list() {
        let Of::Name(list) = SKY.of else {
            unreachable!("a list of names");
        };
        let names: Vec<&str> = list.iter().map(|n| n.0).collect();
        assert_eq!(names, crate::recipe::Sky::ALL.map(crate::recipe::Sky::name));
        // And they all come up when it's shuffled.
        let r = recipe(Style::Landscape);
        let seen: BTreeSet<String> = others(&r, Leap::All, 24, 1, Wood::PLY)
            .iter()
            .map(|o| match SKY.read(&o.choices) {
                ParamValue::Text(name) => name,
                v => unreachable!("{v:?}"),
            })
            .collect();
        assert_eq!(seen.len(), names.len(), "{seen:?}");
    }

    #[test]
    fn a_roll_gives_every_layer_of_a_relief_the_same_ground() {
        let seeds = |style: Style| -> Vec<u64> {
            let mut r = recipe(style);
            r.choices.insert("roll".to_owned(), ParamValue::Int(77));
            let p = make(&r, Wood::PLY).unwrap();
            p.layers.iter().map(|l| l.bands[0].seed).collect()
        };
        // Nor their own strings, or tiles, to layers that share them.
        let one_for_all = [
            Style::Topo,
            Style::Reaction,
            Style::RegionFill,
            Style::Quasicrystal,
            Style::Isohedral,
        ];
        for one in one_for_all {
            // The back may be plain wood.
            let s = seeds(one).split_off(1);
            assert!(s.windows(2).all(|w| w[0] == w[1]), "{one:?}: {s:?}");
            let own = make(&recipe(one), Wood::PLY).unwrap();
            assert_ne!(s[0], own.layers[1].bands[0].seed, "{one:?}");
        }
        // Where the layers are drawings of their own, no two are alike.
        let mut s = seeds(Style::Maze);
        s.sort_unstable();
        s.dedup();
        assert_eq!(s.len(), 5);
    }

    #[test]
    fn what_was_chosen_for_an_older_quasicrystal_does_no_harm() {
        // Projects from before its layers shared one tiling have these.
        let mut r = recipe(Style::Quasicrystal);
        for (k, v) in [
            ("points", ParamValue::Text("12,8,7,5".to_owned())),
            ("turn", ParamValue::Int(15_000)),
        ] {
            r.choices.insert(k.to_owned(), v);
        }
        let own = recipe(Style::Quasicrystal);
        assert_eq!(make(&r, Wood::PLY), make(&own, Wood::PLY));
        assert!(differs(&own, &r).is_empty());
        assert_eq!(others(&r, Leap::All, 4, 1, Wood::PLY).len(), 4);
    }

    #[test]
    fn a_choice_that_changes_nothing_now_isnt_offered() {
        let has = |r: &Recipe, key: &str| open(r).iter().any(|c| c.key == key);
        let mut r = recipe(Style::Moire);
        assert!(has(&r, "turn") && !has(&r, "lobes"));
        r.choices
            .insert("form".to_owned(), ParamValue::Text("spokes".to_owned()));
        assert!(!has(&r, "turn") && has(&r, "lobes"));
        // Light behind takes the back layer's place, and all about it.
        let mut r = recipe(Style::Apollonian);
        assert!(has(&r, "back") && has(&r, "circles"));
        r.backlit = true;
        assert!(!has(&r, "back") && !has(&r, "circles"));
    }

    #[test]
    fn what_was_drawn_reads_in_words() {
        let mut r = recipe(Style::Lace);
        for (key, v) in [
            ("cell", ParamValue::Len(Um::new_checked(12_500).unwrap())),
            ("twist", ParamValue::Int(250)),
            ("back", ParamValue::Text("stars".to_owned())),
            // Not one it can have.
            ("way", ParamValue::Text("sideways".to_owned())),
        ] {
            r.choices.insert(key.to_owned(), v);
        }
        assert_eq!(
            differs(&recipe(Style::Lace), &r),
            ["Cells 12.5 mm", "Lean 25 %", "Back layer: Islamic stars"]
        );
        for (v, told) in [(-7_500, "Twist -7.5°"), (-500, "Twist -0.5°")] {
            assert_eq!(VORTEX_STEP.told(&ParamValue::Int(v)), told);
        }
    }

    #[test]
    fn words_of_your_own_are_checked_and_never_break_the_piece() {
        assert_eq!(SHAPE.problem("circle(40)"), None);
        assert!(SHAPE.problem("circle(40").is_some());
        assert_eq!(JULIA.problem("-0.12, 0.74"), None);
        assert!(JULIA.problem("1.5, 1.5").unwrap().contains("dust"));
        assert!(JULIA.problem("rabbits").is_some());
        for (style, key, words) in [
            (Style::Julia, "set", "1.5, 1.5"),
            (Style::Julia, "set", "rabbits"),
            (Style::Shape, "shape", "circle(40"),
        ] {
            let mut r = recipe(style);
            let own = make(&r, Wood::PLY);
            let text = ParamValue::Text(words.to_owned());
            r.choices.insert(key.to_owned(), text);
            assert_eq!(make(&r, Wood::PLY), own, "{words}");
        }
    }
}
