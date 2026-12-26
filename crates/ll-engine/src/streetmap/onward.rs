//! **Roads that go on.** A map's front layers have its wider roads alone.
//! One that ends where only a street goes on from it hangs there by its
//! other end, and a long one snaps off at a touch. So the street comes
//! forward with it, as far as the frame or the next road on that layer: it
//! stands on itself, as everything on those layers does.
//!
//! Which streets, [`Hold::ways`] says, as it does for the bridger's bars: a
//! way is worth it that's shorter than what the road reaches too far. Of all
//! those from the part that hangs to the rest of the layer the shortest is
//! looked for from every place on it. What's on the layer already costs
//! nothing, and railways are left alone.

use super::{BEYOND, Map, P, SIMPLIFY, divided, in_window, placed, simplify};
use ll_core::hold::{Hold, Side, Way};
use ll_model::geo::{Line, Road};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// What street costs that comes forward, for each µm of a bar's: nobody
/// would miss it there, but it isn't in the way as a bar is.
const PRICE: f64 = 0.5;

/// A street is followed in steps of this, µm.
const STEP: f64 = 500.0;

/// Some of a road, and its class.
pub(super) type Stretch = (Road, Vec<P>);

/// The streets that come forward on a map.
pub(super) struct Forward<'a> {
    roads: &'a [(Road, Line)],
    net: Option<Net>,
    /// Each way that has.
    ways: Vec<Vec<Stretch>>,
}

impl<'a> Forward<'a> {
    /// None yet, of a map of `roads`.
    pub(super) fn new(roads: &'a [(Road, Line)]) -> Self {
        Self {
            roads,
            net: None,
            ways: Vec::new(),
        }
    }

    /// How many ways have come forward.
    pub(super) fn count(&self) -> usize {
        self.ways.len()
    }

    /// What has come forward so far that a layer with the classes `on` hasn't
    /// got: it stands behind it there.
    pub(super) fn beside(&self, on: &[Road]) -> Vec<Stretch> {
        let all = self.ways.iter().flatten();
        all.filter(|s| !on.contains(&s.0)).cloned().collect()
    }

    /// Brings the streets forward to a layer that has the classes `on`, that
    /// hold what hangs too far in it (`held`): those.
    pub(super) fn bring(&mut self, on: &[Road], held: &Hold, map: &Map) -> Vec<Stretch> {
        let net = self.net.get_or_insert_with(|| Net::new(self.roads, map));
        let ways = held.ways(|side| net.ways(on, side, map));
        let fresh = ways.concat();
        self.ways.extend(ways);
        fresh
    }
}

/// A map's roads, from place to place.
struct Net {
    places: Vec<P>,
    /// Where each place's roads lead: the next place, and the road's class.
    next: Vec<Vec<(usize, Road)>>,
}

impl Net {
    /// The `roads` on the map and just off it. They meet where they have a
    /// place in common.
    fn new(roads: &[(Road, Line)], map: &Map) -> Self {
        let mut known: BTreeMap<(u64, u64), usize> = BTreeMap::new();
        let mut net = Self {
            places: Vec::new(),
            next: Vec::new(),
        };
        let by_road = placed(roads, map, BEYOND).filter(|(r, _)| *r != Road::Rail);
        for (road, line) in by_road {
            let mut before = None;
            for p in line {
                let fresh = net.places.len();
                let at = *known.entry((p.0.to_bits(), p.1.to_bits())).or_insert(fresh);
                if at == fresh {
                    net.places.push(p);
                    net.next.push(Vec::new());
                }
                if let Some(before) = before.filter(|b| *b != at) {
                    net.next[at].push((before, road));
                    net.next[before].push((at, road));
                }
                before = Some(at);
            }
        }
        net
    }

    /// The shortest way to each place of the part that hangs, from the rest
    /// of the wood or the frame, by roads that aren't on the layer: it has the
    /// classes `on`.
    fn ways(&self, on: &[Road], side: &dyn Fn(P) -> Side, map: &Map) -> Vec<(Way, Vec<Stretch>)> {
        let sides = self.places.iter().map(|p| match in_window(*p, map) {
            true => side(*p),
            false => Side::Rest,
        });
        let sides: Vec<Side> = sides.collect();
        // How much street there is on the way to each place, µm, and where
        // it comes from.
        let mut far = vec![u64::MAX; sides.len()];
        let mut by: Vec<Option<(usize, Road)>> = vec![None; sides.len()];
        let mut next = BinaryHeap::new();
        for (k, _) in sides.iter().enumerate().filter(|s| *s.1 == Side::Rest) {
            far[k] = 0;
            next.push(Reverse((0, k)));
        }
        let mut out = Vec::new();
        while let Some(Reverse((d, k))) = next.pop() {
            if d > far[k] {
                continue;
            }
            if sides[k] == Side::Part {
                out.extend(self.way(k, d, &by, side));
                continue;
            }
            for &(to, road) in self.next[k].iter().filter(|n| !on.contains(&n.1)) {
                let d = d + self.street(k, to, side, map);
                if d < far[to] {
                    far[to] = d;
                    by[to] = Some((k, road));
                    next.push(Reverse((d, to)));
                }
            }
        }
        out
    }

    /// How much of the way from one place to the next has no wood yet, µm.
    fn street(&self, from: usize, to: usize, side: &dyn Fn(P) -> Side, map: &Map) -> u64 {
        let along = divided(&[self.places[from], self.places[to]], STEP);
        let bare = along.windows(2).filter_map(|s| {
            let mid = (f64::midpoint(s[0].0, s[1].0), f64::midpoint(s[0].1, s[1].1));
            let bare = in_window(mid, map) && side(mid) == Side::Neither;
            bare.then(|| libm::hypot(s[1].0 - s[0].0, s[1].1 - s[0].1))
        });
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "µm on a piece"
        )]
        let bare = bare.sum::<f64>().round() as u64;
        bare
    }

    /// The way to place `k`, `long` µm of street, as `by` has it.
    fn way(
        &self,
        k: usize,
        long: u64,
        by: &[Option<(usize, Road)>],
        side: &dyn Fn(P) -> Side,
    ) -> Option<(Way, Vec<Stretch>)> {
        let mut along: Vec<Stretch> = Vec::new();
        let (mut at, mut last) = (k, k);
        while let Some((from, road)) = by[at] {
            match along.last_mut().filter(|s| s.0 == road) {
                Some(stretch) => stretch.1.push(self.places[from]),
                None => along.push((road, vec![self.places[at], self.places[from]])),
            }
            (last, at) = (at, from);
        }
        // Off the map, it ends where it comes to the frame.
        let ends = divided(&[self.places[last], self.places[at]], STEP);
        let to = ends.into_iter().find(|p| side(*p) == Side::Rest)?;
        for stretch in &mut along {
            stretch.1 = simplify(&stretch.1, SIMPLIFY);
        }
        #[expect(clippy::cast_precision_loss, reason = "µm on a piece")]
        let cost = PRICE * long as f64;
        let from = self.places[k];
        Some((Way { from, to, cost }, along))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{drawn, faults, line, map, says, wood};
    use super::*;
    use ll_model::geo::Water;

    /// Streets 100 m apart, a main road across to the north, and one that
    /// comes in from the east and ends in the middle, 150 m to the west.
    fn roads() -> Vec<(Road, Line)> {
        let mut roads = Vec::new();
        for i in -8..=8 {
            let f = 100.0 * f64::from(i);
            roads.push((Road::Street, line(&[(-900.0, f), (900.0, f)])));
        }
        let across = [(-900.0, 350.0), (-150.0, 350.0), (900.0, 350.0)];
        roads.push((Road::Main, line(&across)));
        roads.push((Road::Main, line(&[(700.0, 50.0), (-150.0, 50.0)])));
        roads
    }

    #[test]
    fn a_street_comes_forward_where_a_long_road_ends() {
        let on = |roads: &[(Road, Line)]| drawn(roads, &Water::default(), &map());
        // Nothing goes on from its end: it's as wide as it has to be.
        let alone = on(&roads());
        let front = &alone.layers[2];
        assert_eq!(front.0, "Main roads");
        assert!(wood(front, (500.0, 68.0)) && !wood(front, (-150.0, 200.0)));
        assert!(!says(&alone, "brought forward"), "{:?}", alone.notes);
        // A street goes on to the other road, and past it.
        let mut with = roads();
        with.push((
            Road::Street,
            line(&[(-150.0, 50.0), (-150.0, 350.0), (-150.0, 900.0)]),
        ));
        let held = on(&with);
        let front = &held.layers[2];
        assert!(wood(front, (-150.0, 200.0)), "it isn't there");
        assert!(!wood(front, (-150.0, 450.0)), "it goes on too far");
        assert!(wood(front, (500.0, 50.0)) && !wood(front, (500.0, 68.0)));
        assert!(
            says(&held, "1 stretch of street brought forward"),
            "{:?}",
            held.notes
        );
        assert_eq!(faults(&held), []);
        // A road that's short enough needs none.
        with[18].1 = line(&[(100.0, 700.0), (100.0, 550.0), (-150.0, 350.0)]);
        assert!(!says(&on(&with), "brought forward"));
    }

    #[test]
    fn what_comes_forward_is_on_the_layers_between_too_but_no_railway_does() {
        let on = |roads: &[(Road, Line)]| drawn(roads, &Water::default(), &map());
        let rail = [(-150.0, 50.0), (-150.0, 350.0), (-400.0, 900.0)];
        let mut with = roads();
        with.push((Road::Rail, line(&rail)));
        with.push((Road::Rail, line(&[(-900.0, -250.0), (900.0, -250.0)])));
        let made = on(&with);
        let names: Vec<&str> = made.layers.iter().map(|l| l.0.as_str()).collect();
        let all = ["Back plate", "Streets", "Main roads and rail", "Main roads"];
        assert_eq!(names, all);
        assert!(!wood(&made.layers[3], (-150.0, 200.0)));
        // A street from its end to the south, and west to the frame.
        let street = [(-150.0, 50.0), (-150.0, -50.0), (-900.0, -50.0)];
        with.push((Road::Street, line(&street)));
        let made = on(&with);
        for layer in &made.layers[1..] {
            assert!(wood(layer, (-300.0, -50.0)), "{}", layer.0);
        }
        assert_eq!(faults(&made), []);
    }
}
