//! A piece made again from its recipe (at another size, in more layers, with
//! other choices), with what you changed by hand carried over: what
//! [`Edit::Remake`](crate::edit::Edit::Remake) does.
//!
//! [`Project::made`] is the piece as its recipe made it, kept from your first
//! change to a layer on. What differs from it is yours, and stays:
//!
//! - a setting you changed stays as you set it. At another size, a length
//!   grows as the style's own does: a window with the piece, a cell that's
//!   10 mm at every size not at all;
//! - a pattern you picked for a layer stays, with its settings;
//! - layers you added, took out or moved stay so, unless it's the number of
//!   layers that was asked for;
//! - names you gave layers, and locks, stay on what they're on;
//! - what you changed about a drawing that several layers share
//!   ([`crate::drawing`]) also holds for layers that are new in it.
//!
//! What isn't the pattern's (the assembly, the gaps, all of Make) stays as it
//! is. A layer's own wood stays in its place: a front in walnut is still in
//! walnut when there are more layers behind it, and in another style too
//! ([`Project::stock_for`]).

use crate::drawing;
use crate::edit::{SHARED, locked_bands};
use crate::history::Design;
use crate::ids::{BandId, ElementPath, LayerId, PathSeg};
use crate::project::{Band, Layer, LockTarget, ParamKey, ParamValue, Piece, Project, band_paths};
use crate::recipe::Recipe;
use crate::rng::scope_seed;
use crate::units::Um;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What stays when a piece is made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keep {
    /// What you changed in its layers: settings, patterns, locks.
    pub changes: bool,
    /// The layers you added, took out and moved.
    pub stack: bool,
    /// It's another draw of the design: locked layers stay just as they are.
    pub locked: bool,
    /// For a shuffle, the salt to draw again with what the recipe doesn't
    /// (patterns you picked). No layer that isn't locked keeps its draw.
    pub shuffle: Option<u64>,
}

impl Keep {
    /// All that's yours.
    pub const YOURS: Self = Self {
        changes: true,
        stack: true,
        locked: false,
        shuffle: None,
    };
    /// All that's yours, and locked layers as they are: a variation.
    pub const VARIED: Self = Self {
        locked: true,
        ..Self::YOURS
    };
    /// None of it: it's another style.
    pub const NOTHING: Self = Self {
        changes: false,
        stack: false,
        locked: false,
        shuffle: None,
    };

    /// A shuffle with `salt`.
    #[must_use]
    pub const fn shuffled(salt: u64) -> Self {
        Self {
            shuffle: Some(salt),
            ..Self::VARIED
        }
    }
}

/// What a layer is to the piece as its recipe made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Since {
    /// As it was made.
    Made,
    /// Changed by hand.
    Changed,
    /// Added by hand.
    Added,
}

impl Project {
    /// The layer as the recipe made it, if it did.
    #[must_use]
    pub fn made_layer(&self, id: LayerId) -> Option<&Arc<Layer>> {
        let made = self.made.as_deref().unwrap_or(&self.piece);
        made.layers.iter().find(|l| l.id == id)
    }

    /// Whether the stack is yours: layers added, taken out or moved.
    #[must_use]
    pub fn own_stack(&self) -> bool {
        let ids = |p: &Piece| -> Vec<LayerId> { p.layers.iter().map(|l| l.id).collect() };
        self.made
            .as_ref()
            .is_some_and(|m| ids(m) != ids(&self.piece))
    }

    /// What `layer`, one of the piece's, is to the piece as it was made. A
    /// piece without a recipe is all as it was made.
    #[must_use]
    pub fn since_made(&self, layer: &Layer) -> Since {
        match self.made_layer(layer.id) {
            None => Since::Added,
            Some(was) if was.bands == layer.bands => Since::Made,
            Some(_) => Since::Changed,
        }
    }

    /// The layers that would have a wood of their own if `next` took this
    /// piece's place, and which.
    #[must_use]
    pub fn stock_for(&self, next: &Piece) -> BTreeMap<LayerId, String> {
        handed_on(&self.setup.stock_by_layer, &self.piece, next)
    }
}

/// What layers of `from` have of their `own`, as the layers of `to` have it.
/// In the same stack each layer keeps its own; in another, what's in its
/// place has it.
fn handed_on(
    own: &BTreeMap<LayerId, String>,
    from: &Piece,
    to: &Piece,
) -> BTreeMap<LayerId, String> {
    let ids = |p: &Piece| -> BTreeSet<LayerId> { p.layers.iter().map(|l| l.id).collect() };
    if own.is_empty() || ids(from) == ids(to) {
        return own.clone();
    }
    let now = from.layers.iter().enumerate();
    now.filter_map(|(k, l)| {
        let one = own.get(&l.id)?;
        let at = place(k, from, to)?;
        Some((to.layers.get(at)?.id, one.clone()))
    })
    .collect()
}

/// Where the layer at `k` in `from` is in `to`. The back and the front stay
/// the back and the front, and the rest spreads out between them; in fewer
/// layers, only the nearest to each place stay.
fn place(k: usize, from: &Piece, to: &Piece) -> Option<usize> {
    let (n, m) = (from.layers.len(), to.layers.len());
    if n == m {
        return Some(k);
    }
    if from.make.backlit != to.make.backlit {
        // A diffuser takes the back layer's place, or makes room for it.
        return (k + m).checked_sub(n);
    }
    let at = |k: usize, n: usize, m: usize| {
        if n < 2 {
            m - 1
        } else {
            (2 * k * (m - 1) + (n - 1)) / (2 * (n - 1))
        }
    };
    let there = at(k, n, m);
    (at(there, m, n) == k).then_some(there)
}

/// `p`'s piece made again: `fresh`, as its recipe makes it now, with what
/// stays of `p`'s. What you changed in the layers is what's changed in
/// `since`: `p`, or in the middle of a drag, the project it began with.
pub(crate) fn again(p: &Project, since: &Project, fresh: &Piece, keep: Keep) -> Piece {
    let mut piece = if keep.changes {
        let now = &*since.piece;
        let made = since.made.as_deref().unwrap_or(now);
        Carry::new(made, now, fresh, keep).piece()
    } else {
        fresh.clone()
    };
    rest(&mut piece, &p.piece);
    piece
}

/// `p` with an earlier `design` in place of its own. While it's the same
/// style, locks stay as they are now (they're there for the next draw), and
/// so do the layers' names: they may have been given since.
pub(crate) fn restored(p: &Project, design: &Design) -> Project {
    let mut piece = (*design.piece).clone();
    let mut recipe = design.recipe.clone();
    rest(&mut piece, &p.piece);
    piece.next_id = piece.next_id.max(p.piece.next_id);
    let style = |r: &Option<Arc<Recipe>>| r.as_ref().map(|r| r.style.clone());
    if style(&recipe) == style(&p.recipe) {
        let bands: BTreeSet<ElementPath> = band_paths(&piece).into_iter().map(|b| b.0).collect();
        piece.locks.clone_from(&p.piece.locks);
        piece.locks.retain(|l| {
            let (LockTarget::Seed(at) | LockTarget::Param(at, _)) = l;
            bands.contains(at)
        });
        if let (Some(r), Some(now)) = (&mut recipe, &p.recipe)
            && r.kept != now.kept
        {
            Arc::make_mut(r).kept.clone_from(&now.kept);
        }
        let named = p.piece.layers.iter();
        let names = named.filter_map(|l| Some((l.id, l.name.clone()?)));
        let names = handed_on(&names.collect(), &p.piece, &piece);
        for l in &mut piece.layers {
            let name = names.get(&l.id);
            if l.name.as_ref() != name {
                Arc::make_mut(l).name = name.cloned();
            }
        }
    }
    Project {
        piece: Arc::new(piece),
        recipe,
        made: design.made.clone(),
        ..p.clone()
    }
}

/// Gives `piece` what isn't the pattern's as it is in `now`: the assembly,
/// the gaps, all of Make.
fn rest(piece: &mut Piece, now: &Piece) {
    let backlit = piece.make.backlit;
    piece.make = now.make.clone();
    piece.make.backlit = backlit;
    let n = piece.layers.len();
    let there = |k: u32, n: usize| usize::try_from(k).is_ok_and(|k| k < n);
    piece.make.printed_layers.retain(|l| there(l.layer, n));
    piece
        .make
        .led_rings
        .retain(|r| there(r.gap, n.saturating_sub(1)));
    // The depths belong to a number of layers.
    if now.gaps.len() + 1 == n {
        piece.gaps.clone_from(&now.gaps);
    }
    piece.assembly = now.assembly;
}

/// What a band is to its layer: its texture, its dots, the fill of a region
/// of a drawn shape, or (for all of one kind) which one of its patterns.
fn kind(bands: &[Arc<Band>], k: usize) -> (&str, usize) {
    fn name(b: &Band) -> &str {
        match (
            b.family.as_str(),
            b.params.get(&ParamKey("region".to_owned())),
        ) {
            (f @ ("dots" | "texture"), _) => f,
            (_, Some(ParamValue::Text(region))) => region,
            _ => "",
        }
    }
    let one = name(&bands[k]);
    let before = bands[..k].iter().filter(|b| name(b) == one).count();
    (one, before)
}

fn shared(key: &ParamKey) -> bool {
    SHARED.contains(&key.0.as_str())
}

fn path(layer: LayerId, band: BandId) -> ElementPath {
    ElementPath::root()
        .child(PathSeg::Layer(layer))
        .child(PathSeg::Band(band))
}

/// `v` times `to`/`from`, to the nearest.
fn times(v: i32, to: i32, from: i32) -> i64 {
    let (v, to, from) = (i64::from(v), i64::from(to), i64::from(from));
    (2 * v * to + from).div_euclid(2 * from)
}

/// Your changes on their way from one piece to the next.
struct Carry<'a> {
    /// The piece as it was made, and with your changes.
    made: &'a Piece,
    now: &'a Piece,
    /// The piece as it's made this time.
    fresh: &'a Piece,
    keep: Keep,
    /// How big the pattern was and is, µm.
    size: (i32, i32),
    /// The bands that stay just as they are.
    locked: BTreeSet<(LayerId, BandId)>,
    /// Where the bands of `now` have gone, for the locks.
    bands: BTreeMap<(LayerId, BandId), (LayerId, BandId)>,
    next_id: u32,
}

impl<'a> Carry<'a> {
    fn new(made: &'a Piece, now: &'a Piece, fresh: &'a Piece, keep: Keep) -> Self {
        Self {
            made,
            now,
            fresh,
            keep,
            size: (
                made.outline.pattern_diameter().max(1),
                fresh.outline.pattern_diameter().max(1),
            ),
            locked: if keep.locked {
                locked_bands(now)
            } else {
                BTreeSet::new()
            },
            bands: BTreeMap::new(),
            next_id: fresh.next_id.max(now.next_id),
        }
    }

    fn piece(mut self) -> Piece {
        let mut layers = if self.keep.stack {
            self.your_stack()
        } else {
            self.its_stack()
        };
        if layers.is_empty() {
            // The one layer you'd left was the back, and now there's a
            // diffuser.
            layers.clone_from(&self.fresh.layers);
        }
        Piece {
            layers,
            locks: self.locks(),
            next_id: self.next_id,
            ..self.fresh.clone()
        }
    }

    /// Where layer `k` as it was made is in the piece made now.
    fn place(&self, k: usize) -> Option<usize> {
        place(k, self.made, self.fresh)
    }

    /// The layers as the recipe has them, each with your changes to the one
    /// whose place it takes.
    fn its_stack(&mut self) -> Vec<Arc<Layer>> {
        let (made, now, fresh) = (self.made, self.now, self.fresh);
        let from: BTreeMap<usize, usize> = (0..made.layers.len())
            .filter_map(|k| Some((self.place(k)?, k)))
            .collect();
        let mut out = Vec::with_capacity(fresh.layers.len());
        for (to, l) in fresh.layers.iter().enumerate() {
            let was = from.get(&to).map(|k| &made.layers[*k]);
            let yours = was.and_then(|w| now.layers.iter().find(|l| l.id == w.id));
            out.push(match was.zip(yours) {
                Some((was, yours)) => self.layer(was, yours, l, false),
                None => self.joining(l),
            });
        }
        out
    }

    /// The layers as you have them, each made again.
    fn your_stack(&mut self) -> Vec<Arc<Layer>> {
        let (made, now, fresh) = (self.made, self.now, self.fresh);
        let mut out: Vec<(Option<usize>, Arc<Layer>)> = Vec::with_capacity(now.layers.len());
        for (i, l) in now.layers.iter().enumerate() {
            let own = made.layers.iter().position(|m| m.id == l.id);
            let Some(k) = own.or_else(|| self.copied_from(i)) else {
                out.push((None, Arc::clone(l)));
                continue;
            };
            if let Some(to) = self.place(k) {
                let one = self.layer(&made.layers[k], l, &fresh.layers[to], own.is_none());
                out.push((own.map(|_| to), one));
            }
        }
        // And the ones that weren't there before.
        for (to, l) in fresh.layers.iter().enumerate() {
            if (0..made.layers.len()).any(|k| self.place(k) == Some(to)) {
                continue;
            }
            let over = |(k, _): &(Option<usize>, _)| k.is_some_and(|k| k > to);
            let at = out.iter().position(over).unwrap_or(out.len());
            out.insert(at, (Some(to), self.joining(l)));
        }
        out.into_iter().map(|(_, l)| l).collect()
    }

    /// A layer that wasn't there before. Where it's one of a drawing's, what
    /// you changed about that holds for it too.
    fn joining(&self, to: &Arc<Layer>) -> Arc<Layer> {
        let mut out = Arc::clone(to);
        for (k, b) in to.bands.iter().enumerate() {
            let Some((was, yours, at)) = self.of_its_drawing(&to.bands, k) else {
                continue;
            };
            let own = |k: &ParamKey| !drawing::is_shared(&b.family, k);
            let mut next = self.band(was, yours, b, &at);
            next.params.retain(|k, _| !own(k));
            let kept = b.params.iter().filter(|(k, _)| own(k));
            next.params
                .extend(kept.map(|(k, v)| (k.clone(), v.clone())));
            if next != **b {
                Arc::make_mut(&mut out).bands[k] = Arc::new(next);
            }
        }
        out
    }

    /// Another layer of the drawing that the `k`th of `bands` is one of: as
    /// it was made, and as it is now.
    fn of_its_drawing(
        &self,
        bands: &[Arc<Band>],
        k: usize,
    ) -> Option<(&'a Band, &'a Band, ElementPath)> {
        let of = kind(bands, k);
        let family = &bands[k].family;
        let one = |b: &Band| b.family == *family && drawing::in_step(b);
        if !one(&bands[k]) {
            return None;
        }
        self.made.layers.iter().find_map(|l| {
            let j = (0..l.bands.len()).find(|j| kind(&l.bands, *j) == of)?;
            let was = &l.bands[j];
            let now = self.now.layers.iter().find(|n| n.id == l.id)?;
            let yours = now.bands.iter().find(|n| n.id == was.id)?;
            (one(was) && one(yours)).then(|| (&**was, &**yours, path(l.id, was.id)))
        })
    }

    /// Which layer, as it was made, a layer you added is a copy of: the one
    /// that's most like it, or if its pattern is one you picked, the one
    /// next to it.
    fn copied_from(&self, i: usize) -> Option<usize> {
        let l = &self.now.layers[i];
        let families = |l: &Layer| -> Vec<String> {
            let all = l.bands.iter();
            all.map(|b| b.family.clone()).collect()
        };
        let alike = |m: &Layer| -> usize {
            let both = l.bands.iter().zip(&m.bands);
            both.map(|(a, b)| {
                let same = a.params.iter().filter(|(k, v)| b.params.get(k) == Some(v));
                2 * same.count() + usize::from(a.seed == b.seed)
            })
            .sum()
        };
        let mine = families(l);
        let twin = self
            .made
            .layers
            .iter()
            .enumerate()
            .filter(|(_, m)| families(m) == mine)
            .max_by_key(|(k, m)| (alike(m), Reverse(k.abs_diff(i))));
        let own = |o: &Arc<Layer>| self.made.layers.iter().position(|m| m.id == o.id);
        twin.map(|(k, _)| k).or_else(|| {
            let (behind, front) = self.now.layers.split_at(i);
            behind.iter().rev().chain(front).find_map(own)
        })
    }

    /// An id for a part of a layer you added: the one it has, or a new one
    /// if the recipe may have given that out since.
    fn id(&mut self, own: Option<u32>) -> u32 {
        if let Some(id) = own.filter(|_| self.fresh.next_id <= self.made.next_id) {
            return id;
        }
        self.next_id += 1;
        self.next_id - 1
    }

    /// `to`, with what's changed in `yours` since it was made as `was`. One
    /// that's `added` keeps ids of its own.
    fn layer(&mut self, was: &Layer, yours: &Layer, to: &Arc<Layer>, added: bool) -> Arc<Layer> {
        let id = if added {
            LayerId::new(self.id(Some(yours.id.get())))
        } else {
            to.id
        };
        let mut bands = Vec::with_capacity(to.bands.len());
        let mut gone = Vec::new();
        for (k, b) in to.bands.iter().enumerate() {
            let of = kind(&to.bands, k);
            let j = (0..was.bands.len()).find(|j| kind(&was.bands, *j) == of);
            let pair = j.and_then(|j| Some((&was.bands[j], yours.bands.get(j)?)));
            let band_id = if added {
                BandId::new(self.id(pair.map(|(_, y)| y.id.get())))
            } else {
                b.id
            };
            let Some((was, mine)) = pair else {
                bands.push(Arc::new(Band {
                    id: band_id,
                    ..(**b).clone()
                }));
                continue;
            };
            gone.push(((yours.id, mine.id), (id, band_id)));
            bands.push(Arc::new(Band {
                id: band_id,
                ..if self.locked.contains(&(yours.id, mine.id)) {
                    (**mine).clone()
                } else {
                    self.band(was, mine, b, &path(yours.id, mine.id))
                }
            }));
        }
        self.bands.extend(gone);
        if id == to.id && bands == to.bands && yours.name == to.name {
            return Arc::clone(to);
        }
        Arc::new(Layer {
            id,
            role: to.role,
            name: yours.name.clone(),
            bands,
        })
    }

    /// `to`, with what's changed in `yours` since it was made as `was`.
    fn band(&self, was: &Band, yours: &Band, to: &Band, at: &ElementPath) -> Band {
        let picked = yours.family != was.family;
        let mut out = to.clone();
        if picked {
            out.family.clone_from(&yours.family);
            out.params.retain(|k, _| shared(k));
        }
        // (What you'd set for a pattern that's another now goes with it.)
        if picked || to.family == was.family {
            for (k, v) in &yours.params {
                if (picked && !shared(k)) || was.params.get(k) != Some(v) {
                    let v = self.sized(k, v, (was, to), picked);
                    out.params.insert(k.clone(), v);
                }
            }
            let cleared = |k: &&ParamKey| !yours.params.contains_key(k);
            for k in was.params.keys().filter(cleared).filter(|_| !picked) {
                out.params.remove(k);
            }
        }
        match self.keep.shuffle {
            None if yours.seed != was.seed => out.seed = yours.seed,
            Some(salt) if picked => out.seed = scope_seed(salt, at).unwrap_or(salt),
            _ => {}
        }
        out
    }

    /// A setting of yours, at the size the piece has now.
    fn sized(
        &self,
        key: &ParamKey,
        v: &ParamValue,
        (was, to): (&Band, &Band),
        picked: bool,
    ) -> ParamValue {
        let ParamValue::Len(um) = v else {
            return v.clone();
        };
        if self.size.0 == self.size.1 || shared(key) {
            return v.clone();
        }
        let own = |b: &Band| match b.params.get(key) {
            Some(ParamValue::Len(v)) if v.get() > 0 => Some(v.get()),
            _ => None,
        };
        let (from, to) = own(was)
            .zip(own(to))
            .filter(|_| !picked)
            .unwrap_or(self.size);
        Um::new_checked(times(um.get(), to, from)).map_or_else(|_| v.clone(), ParamValue::Len)
    }

    /// The locks, on what's become of what they were on.
    fn locks(&self) -> BTreeSet<LockTarget> {
        let moved = |p: &ElementPath| {
            let [PathSeg::Layer(l), PathSeg::Band(b)] = p.segments() else {
                return None;
            };
            let (l, b) = self.bands.get(&(*l, *b))?;
            Some(path(*l, *b))
        };
        let locks = self.now.locks.iter();
        locks
            .filter_map(|t| match t {
                LockTarget::Seed(p) => moved(p).map(LockTarget::Seed),
                LockTarget::Param(p, k) => Some(LockTarget::Param(moved(p)?, k.clone())),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Applied, Edit, Part, apply, apply_since, tests::sample};
    use crate::project::{Assembly, LayerRole, Outline};

    fn um(v: i32) -> Um {
        Um::new_checked(i64::from(v)).unwrap()
    }

    fn key(k: &str) -> ParamKey {
        ParamKey(k.to_owned())
    }

    /// What a style would make: `n` layers of lace, `d` µm across, their
    /// windows a share of it and their cells the same at every size; the
    /// seeds from `roll`.
    fn style(n: u32, d: i32, roll: u64) -> Piece {
        let layers = (1..=n)
            .map(|i| {
                Arc::new(Layer {
                    id: LayerId::new(i),
                    role: LayerRole::Body,
                    name: None,
                    bands: vec![Arc::new(Band {
                        id: BandId::new(99 + i),
                        family: "lace".into(),
                        params: [
                            (key("window"), ParamValue::Len(um(d / 20 * i as i32))),
                            (key("cell"), ParamValue::Len(um(10_000))),
                            (key("wall"), ParamValue::Len(um(2_500))),
                            (key("folds"), ParamValue::Int(12)),
                        ]
                        .into(),
                        seed: roll * 100 + u64::from(i),
                    })],
                })
            })
            .collect();
        Piece {
            outline: Outline::Circle { diameter: um(d) },
            layers,
            next_id: 200,
            ..(*sample().piece).clone()
        }
    }

    fn recipe(n: u32, d: i32) -> Arc<Recipe> {
        Arc::new(Recipe::new("lace", n, um(d)))
    }

    /// A project of a style's piece, just made.
    fn new(n: u32, d: i32) -> Arc<Project> {
        Arc::new(Project {
            piece: Arc::new(style(n, d, 0)),
            recipe: Some(recipe(n, d)),
            ..(*sample()).clone()
        })
    }

    fn after(p: &Arc<Project>, edits: impl IntoIterator<Item = Edit>) -> Arc<Project> {
        let mut p = Arc::clone(p);
        for e in edits {
            if let Applied::Changed(next) = apply(&p, &e).unwrap() {
                p = next;
            }
        }
        p
    }

    fn remake(fresh: Piece, keep: Keep) -> Edit {
        let (n, d) = (fresh.layers.len(), fresh.outline.pattern_diameter());
        Edit::Remake {
            piece: Arc::new(fresh),
            recipe: recipe(u32::try_from(n).unwrap(), d),
            name: None,
            stain: None,
            keep,
        }
    }

    /// Layer `layer` cut from `wood`.
    fn stock(layer: u32, wood: &str) -> Edit {
        Edit::SetStock {
            layer: LayerId::new(layer),
            stock: Some(wood.into()),
        }
    }

    /// The layers with a wood of their own, by their ids.
    fn woods(p: &Project) -> Vec<(u32, &str)> {
        let all = p.setup.stock_by_layer.iter();
        all.map(|(l, w)| (l.get(), w.as_str())).collect()
    }

    fn set(layer: u32, k: &str, value: ParamValue) -> Edit {
        Edit::SetParam {
            layer: LayerId::new(layer),
            band: BandId::new(99 + layer),
            key: key(k),
            value,
        }
    }

    fn pick(layer: u32, family: &str) -> Edit {
        Edit::SetFamily {
            layer: LayerId::new(layer),
            band: BandId::new(99 + layer),
            family: family.into(),
        }
    }

    fn lock(layer: u32) -> Edit {
        Edit::SetLock {
            target: LockTarget::Seed(path(LayerId::new(layer), BandId::new(99 + layer))),
            locked: true,
        }
    }

    fn param(p: &Project, k: usize, name: &str) -> Option<ParamValue> {
        p.piece.layers[k].bands[0].params.get(&key(name)).cloned()
    }

    fn len(v: i32) -> Option<ParamValue> {
        Some(ParamValue::Len(um(v)))
    }

    fn families(p: &Project) -> Vec<&str> {
        let layers = p.piece.layers.iter();
        layers.map(|l| l.bands[0].family.as_str()).collect()
    }

    fn ids(p: &Project) -> Vec<u32> {
        p.piece.layers.iter().map(|l| l.id.get()).collect()
    }

    #[test]
    fn without_changes_of_yours_its_the_piece_as_made() {
        let p = after(
            &new(5, 200_000),
            [remake(style(7, 260_000, 0), Keep::YOURS)],
        );
        assert_eq!(*p.piece, style(7, 260_000, 0));
        assert_eq!(p.made, None);
        assert_eq!(p.since_made(&p.piece.layers[0]), Since::Made);
    }

    #[test]
    fn a_setting_you_changed_stays_and_grows_as_the_styles_own() {
        let p = after(
            &new(5, 200_000),
            [
                set(2, "window", ParamValue::Len(um(50_000))),
                set(2, "cell", ParamValue::Len(um(13_000))),
                set(3, "wall", ParamValue::Len(um(4_000))),
                set(3, "folds", ParamValue::Int(9)),
                // Not one the style gives: as the piece grows.
                set(3, "offset", ParamValue::Len(um(-3_000))),
            ],
        );
        assert_eq!(p.made, Some(Arc::new(style(5, 200_000, 0))));
        assert_eq!(p.since_made(&p.piece.layers[1]), Since::Changed);
        assert_eq!(p.since_made(&p.piece.layers[3]), Since::Made);
        assert!(!p.own_stack());
        let q = after(&p, [remake(style(5, 260_000, 0), Keep::YOURS)]);
        assert_eq!(param(&q, 1, "window"), len(65_000));
        assert_eq!(param(&q, 1, "cell"), len(13_000));
        assert_eq!(param(&q, 1, "folds"), Some(ParamValue::Int(12)));
        assert_eq!(param(&q, 2, "wall"), len(4_000));
        assert_eq!(param(&q, 2, "folds"), Some(ParamValue::Int(9)));
        assert_eq!(param(&q, 2, "offset"), len(-3_900));
        assert_eq!(param(&q, 3, "window"), len(52_000), "the style's own");
        assert_eq!(q.made, Some(Arc::new(style(5, 260_000, 0))));
        // And back, to what it was.
        let r = after(&q, [remake(style(5, 200_000, 0), Keep::YOURS)]);
        assert_eq!(r.piece, p.piece);
    }

    #[test]
    fn a_pattern_you_picked_stays_with_its_settings() {
        let p = after(
            &new(5, 200_000),
            [
                pick(4, "truchet"),
                set(4, "tile", ParamValue::Len(um(20_000))),
                Edit::RerollBand {
                    layer: LayerId::new(4),
                    band: BandId::new(103),
                    seed: 77,
                },
            ],
        );
        let q = after(&p, [remake(style(5, 100_000, 0), Keep::YOURS)]);
        assert_eq!(families(&q), ["lace", "lace", "lace", "truchet", "lace"]);
        assert_eq!(param(&q, 3, "tile"), len(10_000));
        assert_eq!(param(&q, 3, "wall"), len(2_500), "the piece's own");
        assert_eq!(param(&q, 3, "window"), None, "the lace's");
        assert_eq!(q.piece.layers[3].bands[0].seed, 77);
    }

    #[test]
    fn your_stack_stays_until_you_ask_for_another() {
        let of = |id: u32| LayerId::new(id);
        let p = after(
            &new(5, 200_000),
            [
                set(2, "folds", ParamValue::Int(9)),
                Edit::DuplicateLayer { layer: of(2) },
                Edit::RemoveLayer { layer: of(4) },
                Edit::MoveLayer {
                    layer: of(5),
                    index: 0,
                },
            ],
        );
        assert_eq!(ids(&p), [5, 1, 2, 200, 3]);
        assert_eq!(p.since_made(&p.piece.layers[3]), Since::Added);
        assert!(p.own_stack());
        let q = after(&p, [remake(style(5, 260_000, 0), Keep::YOURS)]);
        assert_eq!(ids(&q), [5, 1, 2, 200, 3]);
        let windows = [65_000, 13_000, 26_000, 26_000, 39_000];
        for (k, w) in windows.into_iter().enumerate() {
            assert_eq!(param(&q, k, "window"), len(w), "layer {k}");
        }
        // The copy is one of the second layer, with what was set there.
        assert_eq!(param(&q, 3, "folds"), Some(ParamValue::Int(9)));
        assert_eq!(q.piece.layers[3].bands[0].id, BandId::new(201));
        assert_eq!(q.piece.next_id, 202);
        // Another number of layers: the recipe's, with your settings.
        let anew = Keep {
            stack: false,
            ..Keep::YOURS
        };
        let r = after(&p, [remake(style(5, 200_000, 0), anew)]);
        assert_eq!(ids(&r), [1, 2, 3, 4, 5]);
        assert_eq!(param(&r, 1, "folds"), Some(ParamValue::Int(9)));
    }

    #[test]
    fn more_layers_or_fewer_keep_the_front_and_the_back() {
        let anew = Keep {
            stack: false,
            ..Keep::YOURS
        };
        let p = after(
            &new(5, 200_000),
            [1, 2, 3, 4, 5].map(|k| pick(k, &format!("f{k}"))),
        );
        let more = after(&p, [remake(style(7, 200_000, 0), anew)]);
        assert_eq!(
            families(&more),
            ["f1", "lace", "f2", "f3", "lace", "f4", "f5"]
        );
        let fewer = after(&p, [remake(style(3, 200_000, 0), anew)]);
        assert_eq!(families(&fewer), ["f1", "f3", "f5"]);
        let one = after(&p, [remake(style(1, 200_000, 0), anew)]);
        assert_eq!(families(&one), ["f5"]);
    }

    #[test]
    fn a_diffuser_takes_the_back_layers_place() {
        let p = after(&new(5, 200_000), [pick(1, "a"), pick(5, "z"), lock(5)]);
        let mut lit = style(5, 200_000, 0);
        lit.layers.remove(0);
        lit.make.backlit = true;
        let q = after(&p, [remake(lit, Keep::YOURS)]);
        assert_eq!(families(&q), ["lace", "lace", "lace", "z"]);
        assert_eq!(q.piece.locks, p.piece.locks);
        assert!(q.piece.make.backlit);
        // Off again: the back comes back as the style makes it.
        let r = after(&q, [remake(style(5, 200_000, 0), Keep::YOURS)]);
        assert_eq!(families(&r), ["lace", "lace", "lace", "lace", "z"]);
        assert!(!r.piece.make.backlit);
        // With only the back left there's nothing to keep.
        let mut lit = style(5, 200_000, 0);
        lit.layers.remove(0);
        lit.make.backlit = true;
        let only = [2, 3, 4, 5].map(|k| Edit::RemoveLayer {
            layer: LayerId::new(k),
        });
        let s = after(&new(5, 200_000), only);
        let s = after(&s, [remake(lit, Keep::YOURS)]);
        assert_eq!(ids(&s), [2, 3, 4, 5]);
    }

    #[test]
    fn an_earlier_design_comes_back_with_what_was_changed_in_it() {
        let of = |id: u32| LayerId::new(id);
        let first = after(
            &new(5, 200_000),
            [
                set(2, "folds", ParamValue::Int(9)),
                Edit::DuplicateLayer { layer: of(2) },
            ],
        );
        let design = first.design();
        // Another size since, more layers, other parts, a lock.
        let anew = Keep {
            stack: false,
            ..Keep::YOURS
        };
        let mut p = after(&first, [remake(style(7, 260_000, 0), anew), lock(2)]);
        let own = Arc::make_mut(&mut p);
        let r = Arc::make_mut(own.recipe.as_mut().unwrap());
        r.kept.insert("cells".into());
        let piece = Arc::make_mut(&mut own.piece);
        piece.make.labels = !piece.make.labels;
        piece.assembly = Assembly::Glued;
        let back = Edit::Restore {
            design: design.clone(),
            name: None,
            stain: None,
        };
        let q = after(&p, [back.clone()]);
        assert!(q.design().same(&design));
        assert_eq!(q.made, first.made, "what's yours is still told apart");
        assert_eq!(q.recipe.as_ref().unwrap().layers, 5);
        // Make, the assembly and what's locked are as they are now.
        assert_eq!(q.piece.make, p.piece.make);
        assert_eq!(q.piece.assembly, Assembly::Glued);
        assert_eq!(q.piece.locks, p.piece.locks);
        assert_eq!(
            q.recipe.as_ref().unwrap().kept,
            p.recipe.as_ref().unwrap().kept
        );
        assert!(q.piece.next_id >= p.piece.next_id);
        assert_eq!(apply(&q, &back), Ok(Applied::NoOp), "it's there already");
        // Of another style, what was locked there comes with it.
        let mut other = first.clone();
        Arc::make_mut(Arc::make_mut(&mut other).recipe.as_mut().unwrap()).style = "maze".into();
        let r = after(&other, [lock(3), back]);
        assert_eq!(r.piece.locks, first.piece.locks);
        assert!(r.piece.locks.is_empty());
        // A lock of a layer that isn't there has nothing to hold.
        let gone = after(
            &p,
            [
                lock(7),
                Edit::Restore {
                    design,
                    name: Some("Lace".into()),
                    stain: Some("ombre".into()),
                },
            ],
        );
        assert_eq!(gone.piece.locks.len(), 1);
        assert_eq!(gone.name, "Lace");
        assert_eq!(gone.setup.stain.as_deref(), Some("ombre"));
    }

    #[test]
    fn a_layers_own_wood_stays_in_its_place() {
        let anew = Keep {
            stack: false,
            ..Keep::YOURS
        };
        let p = after(
            &new(5, 200_000),
            [
                stock(5, "walnut"),
                stock(3, "oak"),
                Edit::SetWood("ply".into()),
            ],
        );
        // The front is the front of more layers, and the middle the middle.
        let q = after(&p, [remake(style(7, 200_000, 0), anew)]);
        assert_eq!(woods(&q), [(4, "oak"), (7, "walnut")]);
        assert_eq!(q.setup.wood.as_deref(), Some("ply"));
        // Of fewer, there may be no middle.
        let r = after(&p, [remake(style(2, 200_000, 0), anew)]);
        assert_eq!(woods(&r), [(2, "walnut")]);
        let one = after(&p, [remake(style(1, 200_000, 0), anew)]);
        assert_eq!(woods(&one), [(1, "walnut")]);
        // In the middle of a drag that began at five it's all still there.
        let back = apply_since(&p, &r, &remake(style(5, 200_000, 0), anew));
        let Ok(Applied::Changed(back)) = back else {
            panic!("{back:?}");
        };
        assert_eq!(woods(&back), woods(&p));
        // Another size, another draw or another style changes none of it.
        for (fresh, keep) in [
            (style(5, 260_000, 0), Keep::YOURS),
            (style(5, 200_000, 3), Keep::shuffled(4)),
            (style(5, 200_000, 1), Keep::NOTHING),
        ] {
            let q = after(&p, [remake(fresh, keep)]);
            assert!(Arc::ptr_eq(&q.setup, &p.setup));
        }
        // A diffuser in the back layer's place moves none of the others.
        let mut lit = style(5, 200_000, 0);
        lit.layers.remove(0);
        lit.make.backlit = true;
        let q = after(&p, [stock(1, "cherry"), remake(lit, Keep::YOURS)]);
        assert_eq!(woods(&q), [(3, "oak"), (5, "walnut")]);
        let r = after(&q, [remake(style(5, 200_000, 0), Keep::YOURS)]);
        assert_eq!(woods(&r), [(3, "oak"), (5, "walnut")]);
    }

    /// Going back to an earlier design changes the pattern alone: the front
    /// has the wood it has now.
    #[test]
    fn an_earlier_design_is_cut_from_the_woods_there_are_now() {
        let first = new(5, 200_000);
        let front = LayerId::new(5);
        let moved = Edit::MoveLayer {
            layer: front,
            index: 0,
        };
        let restore = |p: &Project, of: &Project| Edit::Restore {
            design: of.design(),
            name: None,
            stain: p.setup.stain.clone(),
        };
        // In the same layers each has its own, wherever it was then.
        let p = after(&first, [stock(5, "walnut"), moved]);
        assert_eq!(p.piece.layers[0].id, front);
        let q = after(&p, [restore(&p, &first)]);
        assert_eq!(q.piece.layers[4].id, front);
        assert_eq!(woods(&q), [(5, "walnut")]);
        // In others, what's in its place has it.
        let anew = Keep {
            stack: false,
            ..Keep::YOURS
        };
        let p = after(
            &first,
            [remake(style(8, 200_000, 0), anew), stock(8, "walnut")],
        );
        let q = after(&p, [restore(&p, &first)]);
        assert_eq!(woods(&q), [(5, "walnut")]);
    }

    #[test]
    fn a_layers_name_stays_on_it() {
        let name = |layer: u32, name: &str| Edit::NameLayer {
            layer: LayerId::new(layer),
            name: Some(name.to_owned()),
        };
        let names = |p: &Project| -> Vec<(u32, String)> {
            let all = p.piece.layers.iter();
            all.filter_map(|l| Some((l.id.get(), l.name.clone()?)))
                .collect()
        };
        let are = |all: &[(u32, &str)]| -> Vec<(u32, String)> {
            all.iter().map(|(l, n)| (*l, (*n).to_owned())).collect()
        };
        let first = new(5, 200_000);
        let p = after(&first, [name(3, "Stars"), name(5, "Frame")]);
        let both = are(&[(3, "Stars"), (5, "Frame")]);
        assert_eq!(names(&p), both);
        assert!(p.made.is_none(), "it's no change to the pattern");
        // Another size, another draw, and back as the recipe made it.
        let nine = set(3, "folds", ParamValue::Int(9));
        let back = Edit::PutBack {
            layer: LayerId::new(3),
            part: Part::Layer,
        };
        for edits in [
            vec![remake(style(5, 260_000, 0), Keep::YOURS)],
            vec![remake(style(5, 200_000, 3), Keep::shuffled(4))],
            vec![nine.clone(), remake(style(5, 260_000, 0), Keep::YOURS)],
            vec![nine, back],
        ] {
            assert_eq!(names(&after(&p, edits)), both);
        }
        // In more layers, what's in its place has it.
        let anew = Keep {
            stack: false,
            ..Keep::YOURS
        };
        let more = after(&p, [remake(style(7, 200_000, 0), anew)]);
        assert_eq!(names(&more), are(&[(4, "Stars"), (7, "Frame")]));
        // Another style's layers are other layers.
        let other = after(&p, [remake(style(5, 200_000, 1), Keep::NOTHING)]);
        assert_eq!(names(&other), are(&[]));
        // An earlier design has the names given since, unless it's of
        // another style: then it has those it had.
        let restore = |of: &Project| Edit::Restore {
            design: of.design(),
            name: None,
            stain: None,
        };
        assert_eq!(names(&after(&p, [restore(&first)])), both);
        assert_eq!(names(&after(&more, [restore(&first)])), both);
        let mut maze = (*other).clone();
        Arc::make_mut(maze.recipe.as_mut().unwrap()).style = "maze".into();
        let maze = after(&Arc::new(maze), [name(1, "Walls")]);
        assert_eq!(names(&after(&maze, [restore(&p)])), both);
    }

    #[test]
    fn a_shuffle_leaves_locked_layers_and_draws_the_rest() {
        let p = after(
            &new(5, 200_000),
            [
                set(2, "folds", ParamValue::Int(9)),
                pick(3, "maze"),
                pick(4, "maze"),
                lock(1),
                lock(4),
            ],
        );
        let shuffle = Keep::shuffled(5);
        let mut drawn = style(5, 200_000, 3);
        for l in &mut drawn.layers {
            let l = Arc::make_mut(l);
            Arc::make_mut(&mut l.bands[0])
                .params
                .insert(key("folds"), ParamValue::Int(16));
        }
        let q = after(&p, [remake(drawn, shuffle)]);
        let seed = |p: &Project, k: usize| p.piece.layers[k].bands[0].seed;
        assert_eq!(q.piece.layers[0], p.piece.layers[0]);
        assert_eq!(q.piece.layers[3], p.piece.layers[3]);
        assert_eq!((seed(&q, 1), seed(&q, 4)), (302, 305));
        // What you set stays, and so does a pattern you picked, but it's
        // drawn again.
        assert_eq!(param(&q, 1, "folds"), Some(ParamValue::Int(9)));
        assert_eq!(param(&q, 4, "folds"), Some(ParamValue::Int(16)));
        assert_eq!(families(&q)[2], "maze");
        assert!(![seed(&p, 2), 303].contains(&seed(&q, 2)));
        assert_eq!(q.piece.locks, p.piece.locks);
        // A relief's layers are one drawing: one that's locked holds them.
        let relief = |roll: u64| {
            let mut piece = style(3, 200_000, 0);
            for l in &mut piece.layers {
                let b = Arc::make_mut(&mut Arc::make_mut(l).bands[0]);
                (b.family, b.seed) = ("topo".into(), roll);
            }
            piece
        };
        let p = after(&new(3, 200_000), [remake(relief(6), Keep::NOTHING)]);
        assert_eq!(
            after(&p, [remake(relief(8), shuffle)]).piece.layers,
            relief(8).layers
        );
        let p = after(&p, [lock(2)]);
        assert_eq!(after(&p, [remake(relief(8), shuffle)]).piece, p.piece);
        // A layer you'd re-rolled is drawn with the rest.
        let p = after(
            &new(5, 200_000),
            [Edit::RerollBand {
                layer: LayerId::new(2),
                band: BandId::new(101),
                seed: 77,
            }],
        );
        let q = after(&p, [remake(style(5, 200_000, 3), shuffle)]);
        assert_eq!((seed(&q, 1), &q.made), (302, &None));
    }

    #[test]
    fn what_you_changed_about_a_drawing_holds_for_its_new_layers() {
        // A plain back, and then one drawing.
        let relief = |n: u32| {
            let mut piece = style(n, 200_000, 0);
            for (k, l) in (0_i64..).zip(&mut piece.layers).skip(1) {
                let b = Arc::make_mut(&mut Arc::make_mut(l).bands[0]);
                (b.family, b.seed) = ("topo".into(), 97);
                b.params = [("level", k), ("levels", i64::from(n) - 1), ("even", 600)]
                    .map(|(k, v)| (key(k), ParamValue::Int(v)))
                    .into();
            }
            piece
        };
        let each = |p: &Project, k: &str| -> Vec<Option<ParamValue>> {
            (1..p.piece.layers.len()).map(|l| param(p, l, k)).collect()
        };
        let roll = Edit::RerollBand {
            layer: LayerId::new(2),
            band: BandId::new(101),
            seed: 5,
        };
        let p = after(&new(3, 200_000), [remake(relief(3), Keep::NOTHING)]);
        let p = after(&p, [set(2, "even", ParamValue::Int(0)), roll]);
        let anew = Keep {
            stack: false,
            ..Keep::YOURS
        };
        for keep in [Keep::YOURS, anew] {
            let q = after(&p, [remake(relief(6), keep)]);
            assert_eq!(each(&q, "even"), vec![Some(ParamValue::Int(0)); 5]);
            assert_eq!(each(&q, "levels"), vec![Some(ParamValue::Int(5)); 5]);
            let places: Vec<_> = (1..6).map(|k| Some(ParamValue::Int(k))).collect();
            assert_eq!(each(&q, "level"), places);
            assert!(q.piece.layers[1..].iter().all(|l| l.bands[0].seed == 5));
            assert_eq!(param(&q, 0, "even"), None, "the plain back");
            // Fewer again: what it was.
            let r = after(&q, [remake(relief(3), keep)]);
            assert_eq!(r.piece.layers, p.piece.layers);
        }
    }

    #[test]
    fn a_copy_never_shares_an_id_with_what_the_recipe_adds() {
        let copy = Edit::DuplicateLayer {
            layer: LayerId::new(2),
        };
        let p = after(&new(3, 200_000), [copy]);
        // Dots turned on: a band more on every layer.
        let mut dotted = style(3, 200_000, 0);
        for l in &mut dotted.layers {
            let id = BandId::new(dotted.next_id);
            dotted.next_id += 1;
            Arc::make_mut(l).bands.push(Arc::new(Band {
                id,
                family: "dots".into(),
                params: BTreeMap::new(),
                seed: 0,
            }));
        }
        let q = after(&p, [remake(dotted, Keep::YOURS)]);
        assert_eq!(q.piece.layers.len(), 4);
        let mut all: Vec<u32> = ids(&q);
        for l in &q.piece.layers {
            assert_eq!(l.bands.len(), 2, "each has its dots");
            all.extend(l.bands.iter().map(|b| b.id.get()));
        }
        let distinct: BTreeSet<u32> = all.iter().copied().collect();
        assert_eq!(distinct.len(), all.len(), "{all:?}");
        assert!(all.iter().all(|id| *id < q.piece.next_id));
        // And off again: the copy's go too.
        let r = after(&q, [remake(style(3, 200_000, 0), Keep::YOURS)]);
        assert!(r.piece.layers.iter().all(|l| l.bands.len() == 1));
        assert_eq!(r.piece.layers.len(), 4);
    }

    #[test]
    fn what_goes_back_to_how_it_was_isnt_yours_any_more() {
        let p = after(&new(3, 200_000), [set(2, "folds", ParamValue::Int(9))]);
        assert!(p.made.is_some());
        let q = after(&p, [set(2, "folds", ParamValue::Int(12))]);
        assert_eq!(q.made, None);
        // Put back, one setting and then the whole layer.
        let p = after(
            &p,
            [
                set(2, "cell", ParamValue::Len(um(12_000))),
                set(2, "more", ParamValue::Int(1)),
            ],
        );
        let back = |part: Part| Edit::PutBack {
            layer: LayerId::new(2),
            part,
        };
        let of = BandId::new(101);
        let one = |k: &str| back(Part::Setting(of, key(k)));
        let q = after(&p, [one("cell"), one("more")]);
        assert_eq!(param(&q, 1, "cell"), len(10_000));
        assert_eq!(param(&q, 1, "more"), None);
        assert_eq!(param(&q, 1, "folds"), Some(ParamValue::Int(9)));
        for part in [Part::Layer, Part::Band(of)] {
            let q = after(&p, [pick(2, "maze"), back(part)]);
            assert_eq!(
                (&q.piece.layers, &q.made),
                (&style(3, 200_000, 0).layers, &None)
            );
        }
        // Another draw, and only that put back.
        let roll = Edit::RerollBand {
            layer: LayerId::new(2),
            band: of,
            seed: 77,
        };
        let q = after(&p, [roll]);
        assert_eq!(q.piece.layers[1].bands[0].seed, 77);
        assert_eq!(after(&q, [back(Part::Draw(of))]).piece, p.piece);
        // Locks, gaps and what's under Make aren't the pattern's.
        assert_eq!(after(&new(3, 200_000), [lock(1)]).made, None);
    }

    #[test]
    fn another_style_starts_from_nothing() {
        let p = after(&new(3, 200_000), [pick(2, "maze"), lock(1)]);
        let q = after(&p, [remake(style(3, 200_000, 4), Keep::NOTHING)]);
        assert_eq!(q.piece.layers, style(3, 200_000, 4).layers);
        assert_eq!((q.piece.locks.len(), &q.made), (0, &None));
    }

    #[test]
    fn through_a_drag_nothing_drifts() {
        let start = after(
            &new(3, 200_000),
            [set(2, "window", ParamValue::Len(um(33_333)))],
        );
        let mut p = Arc::clone(&start);
        for d in (120..200).rev().chain(120..=200) {
            let e = remake(style(3, d * 1_000, 0), Keep::YOURS);
            match apply_since(&start, &p, &e).unwrap() {
                Applied::Changed(next) => p = next,
                Applied::NoOp => assert_eq!(d, 120, "twice there"),
            }
        }
        assert_eq!((&p.piece, &p.made), (&start.piece, &start.made));
    }
}
