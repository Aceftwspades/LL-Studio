//! What a piece was made from: the New piece window's choices, as data.
//!
//! The project keeps its [`Recipe`] beside the piece (`Project::recipe`), so
//! the piece can be made again at another size or layer count, live, also
//! after it's saved and reopened. Undo and redo carry it, since it's part of
//! the undoable root. `ll_gen::style` makes the piece from it.
//!
//! A piece made another way (imported layers, a street map) has none, and a
//! file from an LL Studio that didn't keep it opens without one.

use crate::project::{ParamValue, Region};
use crate::units::Um;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What was chosen about a style's pattern as a whole, by key
/// (`ll_gen::choice`): only what isn't the style's own.
pub type Choices = BTreeMap<String, ParamValue>;

/// Serde helper: a choice left off.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls it with a reference"
)]
fn off(b: &bool) -> bool {
    !*b
}

/// How a pattern lies on a rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    /// In a circle in the middle, as wide as the shorter side; the corners
    /// stay solid.
    #[default]
    Circle,
    /// Up to a solid frame all round.
    Edge,
}

impl Layout {
    /// Whether it needn't be written.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde passes a reference"
    )]
    fn is_circle(&self) -> bool {
        *self == Self::Circle
    }
}

/// The choices a piece was made from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    /// The style's id (`ll_gen::style::Style::id`).
    pub style: String,
    /// Layers asked for (a backlit piece leaves its back one out).
    pub layers: u32,
    /// Size, µm: the diameter, a rectangle's height or a shape's longer
    /// side.
    pub size: Um,
    /// A rectangle instead of round.
    #[serde(default, skip_serializing_if = "off")]
    pub rect: bool,
    /// A rectangle's width, if it isn't three to four of its height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<Um>,
    /// How the pattern lies on a rectangle. (Older files don't say: it's in a
    /// circle. A photo in a circle is round, whatever its shape says.)
    #[serde(default, skip_serializing_if = "Layout::is_circle")]
    pub layout: Layout,
    /// No back layer: light comes through from a diffuser behind.
    #[serde(default, skip_serializing_if = "off")]
    pub backlit: bool,
    /// A ring of small holes through every layer's rim.
    #[serde(default, skip_serializing_if = "off")]
    pub dots: bool,
    /// The back layer's engraved texture (`ll_gen::texture::Kind::name`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    /// The outline drawn in an SVG, instead of round or a rectangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Arc<Shape>>,
    /// The shape's regions with a pattern of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<Fill>,
    /// A photo's light and shade (`ll_gen::topo::Heights::encode`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<Arc<str>>,
    /// What was chosen about the style's pattern.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub choices: Choices,
    /// The choices, by key, that stay when the others are drawn again.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub kept: BTreeSet<String>,
}

impl Recipe {
    /// `style`, `layers` layers, `size` across, round and plain.
    #[must_use]
    pub fn new(style: &str, layers: u32, size: Um) -> Self {
        Self {
            style: style.to_owned(),
            layers,
            size,
            rect: false,
            width: None,
            layout: Layout::Circle,
            backlit: false,
            dots: false,
            texture: None,
            shape: None,
            fills: Vec::new(),
            photo: None,
            choices: Choices::new(),
            kept: BTreeSet::new(),
        }
    }

    /// How wide it is as a rectangle: as it says, or three to four of its
    /// height.
    #[must_use]
    pub fn wide(&self) -> Um {
        self.width.unwrap_or_else(|| {
            let of = i64::from(self.size.get()) * 3 / 4;
            Um::new_checked(of).unwrap_or(self.size)
        })
    }
}

/// An outline drawn in an SVG, as it was read (centred on its box).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shape {
    /// The outline's vertices, µm.
    pub points: Vec<(i32, i32)>,
    /// Its width.
    pub w: Um,
    /// Its height.
    pub h: Um,
    /// Its regions with an id, each a shape of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
    /// The size it was read at (its longer side): it scales with the piece.
    pub at: Um,
}

/// A region with a pattern of its own on one layer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    /// The region's id in the SVG.
    pub region: String,
    /// The pattern family.
    pub family: String,
    /// The layer, 1 = back.
    pub layer: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_choices_made_are_written() {
        let plain = Recipe::new("lace", 5, Um::new_checked(260_000).unwrap());
        let text = ron::to_string(&plain).unwrap();
        assert_eq!(text, "(style:\"lace\",layers:5,size:260000)");
        assert_eq!(ron::from_str::<Recipe>(&text).unwrap(), plain);
    }

    #[test]
    fn every_choice_reads_back() {
        let um = |v| Um::new_checked(v).unwrap();
        let full = Recipe {
            rect: true,
            width: Some(um(150_000)),
            layout: Layout::Edge,
            backlit: true,
            dots: true,
            texture: Some("hatch".into()),
            shape: Some(Arc::new(Shape {
                points: vec![(0, 0), (9_000, 0), (0, 7_000)],
                w: um(9_000),
                h: um(7_000),
                regions: vec![("eye".into(), vec![(1, 2), (3, 4), (5, 6)])],
                at: um(9_000),
            })),
            fills: vec![Fill {
                region: "eye".into(),
                family: "voronoi".into(),
                layer: 2,
            }],
            photo: Some("2 2 0 1 2 3".into()),
            choices: Choices::from([
                ("folds".to_owned(), ParamValue::Int(10)),
                ("cell".to_owned(), ParamValue::Len(um(9_000))),
                ("motifs".to_owned(), ParamValue::Text("petals".into())),
            ]),
            kept: BTreeSet::from(["cell".to_owned()]),
            ..Recipe::new("photo", 7, um(200_000))
        };
        let text = ron::to_string(&full).unwrap();
        assert_eq!(ron::from_str::<Recipe>(&text).unwrap(), full);
    }

    #[test]
    fn an_older_rectangle_is_three_to_four_with_its_pattern_in_a_circle() {
        let old = "(style:\"lace\",layers:5,size:260000,rect:true)";
        let r: Recipe = ron::from_str(old).unwrap();
        assert_eq!((r.wide().get(), r.layout), (195_000, Layout::Circle));
        assert_eq!(ron::to_string(&r).unwrap(), old);
        let wide = Recipe {
            width: Some(Um::new_checked(290_000).unwrap()),
            ..r
        };
        assert_eq!(wide.wide().get(), 290_000);
    }
}
