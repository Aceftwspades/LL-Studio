//! **Tilings in relief:** the layers of a stack share one tiling, and each of
//! its tiles goes down to a layer of its own, whose wood is its floor. The
//! walls come in a step on every layer they pass, so that each of them shows,
//! and the front layer is the net of the walls between the tiles.
//!
//! Tiles alike go down together ([`Kin`]), dealt out ([`crate::deal`]) so that
//! every layer has about as much to show as the next, and tiles side by side
//! are at different depths wherever they can.

use crate::deal::{Part, deal};
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// Where a layer stands among those that share a tiling, or regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// How many of them are in front of it.
    pub behind: u32,
    /// How many there are.
    pub of: u32,
    /// Light comes from behind: what would be plain wood behind a pattern is
    /// open, a tile's floor but for a ledge.
    pub lit: bool,
}

impl Place {
    /// The front one's, among the same layers.
    pub(crate) fn front(self) -> Self {
        Self { behind: 0, ..self }
    }

    /// How far the walls of a tile that's open on `deep` layers come in on
    /// this one, a `step` on each, µm; none where it's closed here.
    pub(crate) fn come_in(self, deep: u32, step: f64) -> Option<f64> {
        let so_far = f64::from(self.behind) * step;
        match self.behind.cmp(&deep) {
            Ordering::Less => Some(so_far),
            Ordering::Equal if self.lit => Some(so_far + LEDGE),
            // Behind the ledge it's as open as in front, for light from the
            // side.
            Ordering::Greater if self.lit => Some(0.0),
            _ => None,
        }
    }
}

/// How wide the ledge round a tile's opening is where light comes through
/// it, µm.
pub(crate) const LEDGE: f64 = 2_600.0;

/// How far a floor's edge is from its middle at the least, µm.
const FLOOR: f64 = 2_600.0;

/// Half the wall between two tiles, as far as sharing them out goes: about
/// the same for every wood, so that all the layers share them alike.
const HALF_WALL: f64 = 1_250.0;

/// How far a tile's walls come in on each layer, where it's open on `deep`
/// of them and its sides are `room` from its middle, µm: less in a narrow
/// tile, so that its floor shows.
pub(crate) fn step(room: f64, deep: u32) -> f64 {
    ((room - HALF_WALL - FLOOR) / f64::from(deep.max(1))).clamp(0.0, 1_200.0)
}

/// How much the layers behind the front one show, `of` in all, of `whole`
/// µm² of tiles open on `deep` of them whose sides are `room` from their
/// middles: a step round each and the floor. Nothing where they can't go as
/// deep: one with hardly any room for a floor is open on the first alone.
pub(crate) fn floors(room: f64, deep: u32, of: u32, whole: f64) -> Vec<f64> {
    let step = step(room, deep);
    let open = |behind: u32| {
        let left = room - HALF_WALL - step * f64::from(behind);
        whole * libm::pow(left.max(0.0) / room, 2.0)
    };
    if room < HALF_WALL + FLOOR && deep > 1 {
        return Vec::new();
    }
    let shown = |layer: u32| match layer.cmp(&deep) {
        Ordering::Less => open(layer - 1) - open(layer),
        Ordering::Equal => open(layer - 1),
        Ordering::Greater => 0.0,
    };
    (1..=of).map(shown).collect()
}

/// Tiles alike, which go down to one depth together.
#[derive(Clone, Debug, Default)]
pub(crate) struct Kin {
    /// What the window leaves of them.
    pub(crate) shapes: Vec<Shape>,
    /// How far their sides are from their middles, µm.
    pub(crate) room: f64,
    /// Those side by side with any of them.
    pub(crate) beside: BTreeSet<usize>,
}

/// Tiles, and how deep they go.
#[derive(Clone, Debug)]
pub(crate) struct Sunk {
    shapes: Vec<Shape>,
    /// How many layers they're open on, from the front.
    deep: u32,
    /// How far their walls come in on each layer further back, µm.
    step: f64,
}

/// Deals the `kin` out to `of` layers by the roll of `seed`.
pub(crate) fn sink(kin: Vec<Kin>, of: u32, seed: u64) -> Vec<Sunk> {
    let parts: Vec<Part> = kin
        .iter()
        .map(|k| {
            #[expect(clippy::cast_precision_loss, reason = "µm² of a piece")]
            let whole = total_area2(&k.shapes) as f64 / 2.0;
            Part::by_layer(
                (1..=of)
                    .map(|deep| floors(k.room, deep, of, whole))
                    .collect(),
                k.beside.iter().copied().collect(),
            )
        })
        .collect();
    let dealt = deal(&parts, seed);
    kin.into_iter()
        .zip(dealt)
        .map(|(k, on)| {
            let deep = on.and_then(|l| u32::try_from(l).ok()).map_or(of, |l| l + 1);
            Sunk {
                step: step(k.room, deep),
                shapes: k.shapes,
                deep,
            }
        })
        .collect()
}

/// What's open of the tiles on the layer at `place`, with `bar` µm of wood
/// between two of them in front.
///
/// # Errors
/// A geometry failure.
pub(crate) fn glass(
    tiles: &[Sunk],
    place: Place,
    bar: i32,
    tol: i32,
) -> Result<Vec<Shape>, OpError> {
    let mut all = Vec::new();
    for t in tiles {
        if let Some(come_in) = place.come_in(t.deep, t.step) {
            let inset = crate::lace::round(f64::from(bar) / 2.0 + come_in);
            for s in &t.shapes {
                all.extend(offset(std::slice::from_ref(s), -inset, tol)?);
            }
        }
    }
    Ok(all)
}

/// What the round window of radius `r` leaves of `tile`, `whole` µm² (twice
/// over) when nothing's cut off: the rim takes what it leaves less than a
/// third of.
///
/// # Errors
/// A geometry failure.
pub(crate) fn in_window(tile: &[Shape], r: f64, whole: i64) -> Result<Vec<Shape>, OpError> {
    let mut left = boolean(tile, &[crate::tidy::circle(r)], Bool::Intersect)?;
    left.retain(|s| total_area2(std::slice::from_ref(s)) * 3 >= whole);
    Ok(left)
}

/// How far the sides of `tile` are from its middle, µm: what can come off
/// all round before nothing's left, up to `most`.
///
/// # Errors
/// A geometry failure.
pub(crate) fn room(tile: &[Shape], most: f64) -> Result<f64, OpError> {
    let (mut some, mut none) = (0.0, most);
    for _ in 0..10 {
        let half = f64::midpoint(some, none);
        if offset(tile, -crate::lace::round(half), 50)?.is_empty() {
            none = half;
        } else {
            some = half;
        }
    }
    Ok(some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Point;

    fn square(x: i32, half: i32) -> Shape {
        vec![vec![
            Point::new(x - half, -half),
            Point::new(x + half, -half),
            Point::new(x + half, half),
            Point::new(x - half, half),
        ]]
    }

    #[test]
    fn a_tile_steps_down_to_its_floor_and_lets_light_through() {
        let at = |behind: u32, lit: bool| Place { behind, of: 4, lit };
        // Open on two of the four, closed behind.
        let walls: Vec<Option<f64>> = (0..4).map(|k| at(k, false).come_in(2, 1_000.0)).collect();
        assert_eq!(walls, vec![Some(0.0), Some(1_000.0), None, None]);
        // Lit, its floor is a ledge, and behind it all's open.
        let walls: Vec<Option<f64>> = (0..4).map(|k| at(k, true).come_in(2, 1_000.0)).collect();
        let ledge = Some(2_000.0 + LEDGE);
        assert_eq!(walls, vec![Some(0.0), Some(1_000.0), ledge, Some(0.0)]);
    }

    #[test]
    fn a_tile_has_as_much_room_as_its_widest_circle() {
        let r = room(&[square(5_000, 12_000)], 30_000.0).unwrap_or_else(|e| unreachable!("{e}"));
        assert!((r - 12_000.0).abs() < 100.0, "{r}");
    }

    #[test]
    fn every_layer_shows_some_of_the_tiles() {
        // A row of tiles, each beside the next.
        let kin: Vec<Kin> = (0..8_i32)
            .map(|k| {
                let near = [k - 1, k + 1].into_iter().filter(|j| (0..8).contains(j));
                Kin {
                    shapes: vec![square(30_000 * k, 15_000)],
                    room: 15_000.0,
                    beside: near.filter_map(|j| usize::try_from(j).ok()).collect(),
                }
            })
            .collect();
        let sunk = sink(kin, 4, 3);
        let mut deep: Vec<u32> = sunk.iter().map(|t| t.deep).collect();
        assert!(deep.windows(2).all(|w| w[0] != w[1]), "{deep:?}");
        deep.sort_unstable();
        deep.dedup();
        assert_eq!(deep, vec![1, 2, 3, 4]);
        // Each layer's holes lie in those of the one in front.
        let open: Vec<Vec<Shape>> = (0..4)
            .map(|behind| {
                let place = Place {
                    behind,
                    of: 4,
                    lit: false,
                };
                glass(&sunk, place, 2_500, 10).unwrap_or_else(|e| unreachable!("{e}"))
            })
            .collect();
        for w in open.windows(2) {
            let out = boolean(&w[1], &w[0], Bool::Difference).unwrap_or_default();
            assert_eq!(total_area2(&out), 0);
            assert!(total_area2(&w[1]) < total_area2(&w[0]));
        }
    }
}
