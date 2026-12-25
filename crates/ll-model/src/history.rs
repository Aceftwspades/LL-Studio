//! Designs to go back to (UI: Earlier, under Variations): what Shuffle and
//! Variations drew, and what was there before. Undo doesn't touch them, and
//! a project file keeps those with a star.

use crate::project::{Piece, Project};
use crate::recipe::Recipe;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// How many designs without a star are kept.
pub const CAP: usize = 100;

/// The design at one point: the piece, and what it was made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Design {
    /// The piece.
    pub piece: Arc<Piece>,
    /// The recipe it was made from, if there was one.
    pub recipe: Option<Arc<Recipe>>,
    /// The piece as the recipe made it, if it was changed by hand since.
    pub made: Option<Arc<Piece>>,
}

impl Design {
    /// Whether the two are the same pattern on the same outline. The rest
    /// (Make, the assembly, locks, the layers' names) doesn't count.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        let (a, b) = (&*self.piece, &*other.piece);
        a.same_layers(b) && a.outline == b.outline && a.make.backlit == b.make.backlit
    }
}

impl Project {
    /// Its design as it is now.
    #[must_use]
    pub fn design(&self) -> Design {
        Design {
            piece: Arc::clone(&self.piece),
            recipe: self.recipe.clone(),
            made: self.made.clone(),
        }
    }
}

/// Earlier designs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    /// Oldest first, no two the same.
    pub entries: Vec<HistoryEntry>,
}

/// One of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Its own among those there are.
    pub id: u32,
    /// [`Design::piece`].
    pub piece: Arc<Piece>,
    /// [`Design::recipe`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<Arc<Recipe>>,
    /// [`Design::made`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<Arc<Piece>>,
    /// It has a star: it's saved with the project, and stays.
    pub starred: bool,
}

impl HistoryEntry {
    /// The design.
    #[must_use]
    pub fn design(&self) -> Design {
        Design {
            piece: Arc::clone(&self.piece),
            recipe: self.recipe.clone(),
            made: self.made.clone(),
        }
    }
}

impl History {
    /// Where `design` is among them.
    #[must_use]
    pub fn find(&self, design: &Design) -> Option<&HistoryEntry> {
        self.entries.iter().find(|e| e.design().same(design))
    }

    /// Puts `design` at the end, unless it's there already. Of those without
    /// a star, only the last [`CAP`] stay.
    pub fn add(&mut self, design: &Design) {
        if self.find(design).is_some() {
            return;
        }
        let id = self.entries.iter().map(|e| e.id).max().map_or(1, |m| m + 1);
        let Design {
            piece,
            recipe,
            made,
        } = design.clone();
        self.entries.push(HistoryEntry {
            id,
            piece,
            recipe,
            made,
            starred: false,
        });
        // (Not when a star is taken away: it can be put back until the next
        // draw.)
        let plain = self.entries.iter().filter(|e| !e.starred).count();
        let mut over = plain.saturating_sub(CAP);
        self.entries.retain(|e| {
            let goes = over > 0 && !e.starred;
            over -= usize::from(goes);
            !goes
        });
    }

    /// Gives `design` a star, or takes it away; whether that changed
    /// anything. One that isn't here yet is added with it.
    pub fn star(&mut self, design: &Design, on: bool) -> bool {
        if on {
            self.add(design);
        }
        let mut it = self.entries.iter_mut();
        let one = it.find(|e| e.starred != on && e.design().same(design));
        one.map(|e| e.starred = on).is_some()
    }

    /// The [`HistoryEntry::id`]s of those with a star.
    #[must_use]
    pub fn stars(&self) -> Vec<u32> {
        let kept = self.entries.iter().filter(|e| e.starred);
        kept.map(|e| e.id).collect()
    }

    /// Those with a star: what a project file keeps.
    #[must_use]
    pub fn starred(&self) -> Self {
        let kept = self.entries.iter().filter(|e| e.starred);
        Self {
            entries: kept.cloned().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::sample;
    use crate::project::Assembly;
    use crate::units::Um;

    /// The sample's design with `n` in its first band's seed.
    fn design(n: u64) -> Design {
        let mut p = (*sample()).clone();
        let layer = Arc::make_mut(&mut Arc::make_mut(&mut p.piece).layers[0]);
        Arc::make_mut(&mut layer.bands[0]).seed = n;
        p.design()
    }

    fn seeds(h: &History) -> Vec<u64> {
        let all = h.entries.iter();
        all.map(|e| e.piece.layers[0].bands[0].seed).collect()
    }

    #[test]
    fn the_same_design_is_there_once() {
        let mut h = History::default();
        h.add(&design(1));
        h.add(&design(2));
        // Another assembly doesn't make it another design.
        let mut again = design(1);
        Arc::make_mut(&mut again.piece).assembly = Assembly::Spaced {
            gap: Um::new_checked(9_000).unwrap(),
        };
        assert!(again.same(&design(1)) && again != design(1));
        h.add(&again);
        assert_eq!(seeds(&h), [1, 2]);
        assert_eq!(h.find(&again).map(|e| e.id), Some(1));
        assert!(h.find(&design(3)).is_none());
    }

    #[test]
    fn the_last_hundred_stay_and_all_with_a_star() {
        let mut h = History::default();
        for n in 0..5 {
            h.add(&design(n));
        }
        assert!(h.star(&design(1), true) && h.star(&design(3), true));
        assert!(!h.star(&design(3), true), "it has one");
        for n in 5..200 {
            h.add(&design(n));
        }
        let want: Vec<u64> = [1, 3].into_iter().chain(100..200).collect();
        assert_eq!(seeds(&h), want);
        assert_eq!(seeds(&h.starred()), [1, 3]);
        let mut ids: Vec<u32> = h.entries.iter().map(|e| e.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), want.len());
        // Without its star it's an old one like the others.
        assert!(h.star(&design(1), false));
        h.add(&design(200));
        assert_eq!(seeds(&h)[..2], [3, 101]);
    }

    #[test]
    fn a_star_on_a_new_design_adds_it() {
        let mut h = History::default();
        assert!(!h.star(&design(1), false), "nothing to take away");
        assert!(h.entries.is_empty());
        assert!(h.star(&design(1), true));
        assert_eq!(h.starred(), h);
    }
}
