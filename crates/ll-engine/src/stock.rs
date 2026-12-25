//! What a piece is cut from: its own wood, the layers that have another,
//! and its stain. The checks, the times, the files and the pictures of a
//! piece all go by the one [`Stock`].
//!
//! A project names its woods by their profiles, and a profile is for one
//! laser. On another laser a project goes by that one's settings for the
//! same wood ([`here`]); the project itself stays as it was, for when it's
//! opened on the first again.

use crate::export::{PartKind, Woods};
use crate::pipeline::{Profiles, ProfilesIn};
use ll_export::assembly::stain_strengths;
use ll_export::builtins::Builtins;
use ll_export::time::CutSettings;
use ll_gen::recipe::Wood;
use ll_model::ids::LayerId;
use ll_model::profiles::MaterialProfile;
use ll_model::project::{JobSetup, Piece};
use ll_model::words::all_of;
use std::sync::Arc;

/// The board as it lies on the bed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    /// How thick it is, µm.
    pub thickness: i32,
    /// Its grain runs left to right.
    pub along_x: bool,
}

impl Board {
    /// What a board like this asks for when it's `m`.
    pub fn of(self, m: &MaterialProfile) -> ProfilesIn {
        ProfilesIn {
            grain_along_x: self.along_x,
            ..ProfilesIn::new(m, self.thickness)
        }
    }
}

/// The walls and gaps to draw a pattern with where the wood asks for `p`.
pub fn walls(p: &ProfilesIn) -> Wood {
    Wood::of(p.min_width, p.min_gap, p.grain_milli)
}

/// Which wood it is, whatever laser the settings are for: a name can end in
/// its laser's, "Walnut 3 mm (K40)".
fn kind(m: &MaterialProfile) -> &str {
    m.name.split(" (").next().unwrap_or(&m.name)
}

/// The wood that's like `m` on the laser called `laser`.
pub fn like<'a>(
    all: &'a Builtins,
    m: &MaterialProfile,
    laser: &str,
) -> Option<&'a MaterialProfile> {
    let mut there = all.materials.iter().filter(|o| o.machine == laser);
    there.find(|o| kind(o) == kind(m))
}

/// The settings that a project's wood `id` has on the laser called `laser`:
/// its own, or those of the same wood there when it was chosen for another.
pub fn here<'a>(all: &'a Builtins, id: &str, laser: &str) -> Option<&'a MaterialProfile> {
    let m = all.material(id)?;
    if m.machine == laser {
        Some(m)
    } else {
        like(all, m, laser)
    }
}

/// The woods a piece is cut from, and its stain.
#[derive(Clone, Debug, PartialEq)]
pub struct Stock {
    /// The piece's own, then each other one a layer has, from the back.
    woods: Vec<MaterialProfile>,
    /// Which of them each layer is cut from, from the back.
    of_layer: Vec<usize>,
    /// The stain plan.
    stain: Option<String>,
}

impl Stock {
    /// A piece of the wood `own`, with each layer's own wood where it has
    /// one, from the back; not stained.
    pub fn new<'a>(
        own: &MaterialProfile,
        layers: impl IntoIterator<Item = Option<&'a MaterialProfile>>,
    ) -> Self {
        let mut woods = vec![own.clone()];
        let of_layer = layers
            .into_iter()
            .map(|m| {
                let Some(m) = m else {
                    return 0;
                };
                let there = woods.iter().position(|w| w.id == m.id);
                there.unwrap_or_else(|| {
                    woods.push(m.clone());
                    woods.len() - 1
                })
            })
            .collect();
        Self {
            woods,
            of_layer,
            stain: None,
        }
    }

    /// What `piece` is cut from as its project has it (`setup`), on the
    /// laser that `usual` is for. A wood without settings there is done
    /// without: `usual` takes the place of the piece's own, and the piece's
    /// own that of a layer's.
    pub fn of(all: &Builtins, usual: &MaterialProfile, setup: &JobSetup, piece: &Piece) -> Self {
        let find = |id: &String| here(all, id, &usual.machine);
        let own = setup.wood.as_ref().and_then(find).unwrap_or(usual);
        let of = |id: &LayerId| setup.stock_by_layer.get(id).and_then(find);
        Self::new(own, piece.layers.iter().map(|l| of(&l.id))).stained(setup.stain.as_deref())
    }

    /// The same, stained by the plan called `stain`.
    #[must_use]
    pub fn stained(self, stain: Option<&str>) -> Self {
        Self {
            stain: stain.map(str::to_owned),
            ..self
        }
    }

    /// The piece's own wood: its spacers and frame are cut from it, and
    /// every layer that has none of its own.
    pub fn own(&self) -> &MaterialProfile {
        &self.woods[0]
    }

    /// Every one of them, the piece's own first.
    pub fn woods(&self) -> &[MaterialProfile] {
        &self.woods
    }

    /// Their names.
    pub fn names(&self) -> Vec<String> {
        self.woods.iter().map(|m| m.name.clone()).collect()
    }

    /// Which of them each layer is cut from, from the back.
    pub fn of_layer(&self) -> &[usize] {
        &self.of_layer
    }

    /// Which of them a sheet with `parts` on it is: that of the layers on
    /// it. Everything else is cut from the piece's own.
    pub fn of_sheet(&self, parts: &[PartKind]) -> usize {
        let layer = parts.iter().find_map(|p| match p {
            PartKind::Layer(i) => Some(*i),
            _ => None,
        });
        let of = layer.and_then(|i| self.of_layer.get(i));
        of.copied().unwrap_or(0)
    }

    /// The `k`th, unless that's the piece's own.
    pub fn other(&self, k: usize) -> Option<&MaterialProfile> {
        self.woods.get(k).filter(|_| k > 0)
    }

    /// The layers that aren't of the piece's own wood, a line for each
    /// other: "Layers 1 and 3: Walnut 3 mm".
    pub fn others(&self) -> Vec<String> {
        let line = |(k, m): (usize, &MaterialProfile)| {
            let layers = self.of_layer.iter().enumerate();
            let these = layers.filter(|(_, w)| **w == k).map(|(i, _)| i);
            format!("{}: {}", layer_words(these), m.name)
        };
        self.woods.iter().enumerate().skip(1).map(line).collect()
    }

    /// What each wood asks for, when the piece's own asks for `own`.
    fn asked(&self, own: ProfilesIn) -> Vec<ProfilesIn> {
        let board = Board {
            thickness: own.thickness,
            along_x: own.grain_along_x,
        };
        let others = self.woods.iter().skip(1).map(|m| board.of(m));
        std::iter::once(own).chain(others).collect()
    }

    /// What the layers of `piece` are worked out and checked for: each for
    /// the wood it's cut from. `own` is what the piece's own asks for
    /// ([`Board::of`]).
    pub fn profiles(&self, own: ProfilesIn, piece: &Piece) -> Profiles {
        let asked = self.asked(own);
        let layers = piece.layers.iter().zip(&self.of_layer);
        let of_layer = layers
            .filter(|(_, k)| **k > 0)
            .map(|(l, k)| (l.id, asked[*k]))
            .collect();
        Profiles { own, of_layer }
    }

    /// The piece that `make` makes of a wood, with every layer as it comes
    /// out for its own: `piece` is what it makes of the piece's own, which
    /// asks for `own`. Layers that are one pattern together (`in_step`) are
    /// all made for the strictest of the woods.
    pub fn made(
        &self,
        own: ProfilesIn,
        mut piece: Piece,
        in_step: bool,
        make: impl Fn(Wood) -> Option<Piece>,
    ) -> Piece {
        let asked = self.asked(own);
        let has = walls(&own);
        if in_step {
            let cut = asked.iter().enumerate();
            let cut = cut.filter(|(k, _)| self.of_layer.contains(k));
            let strictest = cut.map(|(_, p)| *p).reduce(|a, b| a.strictest(&b));
            let needs = strictest.map_or(has, |p| walls(&p));
            let other = (needs != has).then(|| make(needs)).flatten();
            return other.unwrap_or(piece);
        }
        for (k, p) in asked.iter().enumerate().skip(1) {
            let needs = walls(p);
            if needs == has || !self.of_layer.contains(&k) {
                continue;
            }
            let Some(other) = make(needs) else {
                continue;
            };
            let layers = piece.layers.iter_mut().zip(&other.layers);
            for ((to, from), of) in layers.zip(&self.of_layer) {
                if *of == k && to.id == from.id {
                    *to = Arc::clone(from);
                }
            }
        }
        piece
    }

    /// Whether any of it is solid wood, whose grain matters.
    pub fn solid(&self) -> bool {
        self.woods.iter().any(|m| m.grain_factor_milli > 1_000)
    }

    /// The woods as [`crate::export::export_sheets_woods`] takes them.
    pub fn for_export(&self) -> Woods {
        if self.woods.len() == 1 {
            return Woods::default();
        }
        // (A kerf doesn't depend on the board.)
        let kerf = |m| ProfilesIn::new(m, 0).kerf();
        Woods {
            of_layer: self.of_layer.clone(),
            kerf: self.woods.iter().map(kerf).collect(),
        }
    }

    /// How fast each is cut, and how often.
    pub fn cuts(&self) -> Vec<CutSettings> {
        self.woods.iter().map(CutSettings::of).collect()
    }

    /// The stain plan.
    pub fn stain(&self) -> Option<&str> {
        self.stain.as_deref()
    }

    /// How strong each layer's stain is, 0 (none) to 1, from the back.
    pub fn strengths(&self) -> Vec<f32> {
        let n = self.of_layer.len();
        let plan = self.stain().and_then(|plan| stain_strengths(plan, n));
        plan.unwrap_or_else(|| vec![0.0; n])
    }
}

/// "Layer 3", "Layers 1, 3 and 5": the layers at `these` places from the
/// back.
pub fn layer_words(these: impl IntoIterator<Item = usize>) -> String {
    let all: Vec<String> = these.into_iter().map(|i| (i + 1).to_string()).collect();
    let s = if all.len() == 1 { "" } else { "s" };
    format!("Layer{s} {}", all_of(&all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::Lod;
    use crate::pipeline::Evaluator;
    use ll_export::builtins::builtins;
    use ll_gen::recipe::mandala_piece;
    use ll_model::issue::IssueCode;
    use ll_model::profiles::LaserSoftware;
    use std::collections::BTreeSet;

    const BOARD: Board = Board {
        thickness: 3_000,
        along_x: false,
    };

    /// A setup cut from `wood`, with `layers` (by their ids) in others.
    fn setup(wood: Option<&str>, layers: &[(u32, &str)]) -> JobSetup {
        let own = |(l, w): &(u32, &str)| (LayerId::new(*l), (*w).to_owned());
        JobSetup {
            machine: "atomstack-a20-pro".to_owned(),
            stock_by_layer: layers.iter().map(own).collect(),
            laser_software: LaserSoftware::LightBurn,
            wood: wood.map(str::to_owned),
            stain: None,
        }
    }

    fn stock(usual: &str, setup: &JobSetup) -> Stock {
        let all = builtins().unwrap();
        let piece = mandala_piece(3, 200_000, 6_000, Wood::PLY);
        Stock::of(&all, all.material(usual).unwrap(), setup, &piece)
    }

    fn ids(s: &Stock) -> Vec<&str> {
        s.woods().iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn each_layer_goes_by_its_own_wood() {
        let two = setup(
            Some("ply-3mm-20w"),
            &[(3, "walnut-3mm-20w"), (2, "oak-3mm-20w")],
        );
        let s = stock("cherry-3mm-20w", &two);
        assert_eq!(ids(&s), ["ply-3mm-20w", "oak-3mm-20w", "walnut-3mm-20w"]);
        assert_eq!(s.of_layer(), [0, 1, 2]);
        assert_eq!(s.others(), ["Layer 2: Oak 3 mm", "Layer 3: Walnut 3 mm"]);
        // A sheet is of the wood of the layers on it.
        assert_eq!(s.of_sheet(&[PartKind::Spacer, PartKind::Layer(2)]), 2);
        assert_eq!(s.of_sheet(&[PartKind::Spacer]), 0);
        assert_eq!(s.other(2).unwrap().id, "walnut-3mm-20w");
        assert!(s.other(0).is_none() && s.other(3).is_none());
        // Oak takes twice the passes, at less than half the speed.
        let cuts = s.cuts();
        assert_eq!((cuts[0].speed_um_s, cuts[0].passes), (8_000, 2));
        assert_eq!((cuts[1].speed_um_s, cuts[1].passes), (3_000, 4));
        assert_eq!(s.for_export().of_layer, [0, 1, 2]);
        assert_eq!(s.for_export().kerf.len(), 3);
        assert!(s.solid());
        // Of one wood there's nothing to tell apart.
        let one = stock("cherry-3mm-20w", &setup(Some("ply-3mm-20w"), &[]));
        assert_eq!(
            (ids(&one), one.of_layer()),
            (vec!["ply-3mm-20w"], &[0; 3][..])
        );
        assert_eq!(one.for_export(), Woods::default());
        assert!(one.others().is_empty() && !one.solid());
    }

    /// Every layer is worked out for its own wood, and drawn for it.
    #[test]
    fn a_layer_has_the_walls_its_wood_asks_for() {
        let all = builtins().unwrap();
        let of = |id: &str| BOARD.of(all.material(id).unwrap());
        let (ply, walnut) = (of("ply-3mm-20w"), of("walnut-3mm-20w"));
        let front = setup(Some("ply-3mm-20w"), &[(3, "walnut-3mm-20w")]);
        let s = stock("cherry-3mm-20w", &front);
        let make = |wood| Some(mandala_piece(3, 200_000, 6_000, wood));
        let piece = make(walls(&ply)).unwrap();
        let p = s.profiles(ply, &piece);
        assert_eq!(p.own, ply);
        assert_eq!(p.of(LayerId::new(1)), &ply);
        assert_eq!(p.of(LayerId::new(3)), &walnut);
        assert_eq!((walnut.min_width, walnut.grain_along_x), (2_200, false));
        // Only the front is another than all in ply.
        let (thin, thick) = (piece.clone(), make(walls(&walnut)).unwrap());
        let mixed = s.made(ply, piece, false, make);
        assert_eq!(mixed.layers[..2], thin.layers[..2]);
        assert_eq!(mixed.layers[2], thick.layers[2]);
        assert_ne!(thin.layers[2], thick.layers[2]);
        // Layers that belong together all are.
        assert_eq!(s.made(ply, thin.clone(), true, make), thick);
        // Oak that only the spacers are cut from asks nothing of them.
        let id = "ply-3mm-20w";
        let spacers = setup(Some("oak-3mm-20w"), &[(1, id), (2, id), (3, id)]);
        let s = stock(id, &spacers);
        let oak = of("oak-3mm-20w");
        let made = make(walls(&oak)).unwrap();
        assert_eq!(s.made(oak, made.clone(), true, make), thin);
        assert_eq!(s.made(oak, made, false, make), thin);
    }

    /// A walnut front on a piece drawn for ply: its walls are too thin for
    /// walnut, and nobody has anything to say about the ply. Drawn for its
    /// own wood there's nothing left to say.
    #[test]
    fn a_layer_is_checked_for_its_own_wood() {
        let all = builtins().unwrap();
        let ply = BOARD.of(all.material("ply-3mm-20w").unwrap());
        let front = setup(Some("ply-3mm-20w"), &[(3, "walnut-3mm-20w")]);
        let s = stock("ply-3mm-20w", &front);
        let make = |wood| Some(mandala_piece(3, 200_000, 6_000, wood));
        let thin = |piece: &Piece| {
            let e = Evaluator::new(1 << 28)
                .evaluate(piece, s.profiles(ply, piece), Lod::Full)
                .unwrap();
            let walls = e.issues.iter();
            let walls = walls.filter(|i| i.finding.code == IssueCode::ThinWall);
            walls.map(|i| i.index).collect::<BTreeSet<usize>>()
        };
        let piece = make(Wood::PLY).unwrap();
        assert_eq!(thin(&piece), BTreeSet::from([2]));
        assert_eq!(thin(&s.made(ply, piece, false, make)), BTreeSet::new());
    }

    #[test]
    fn another_laser_goes_by_its_own_settings() {
        let made = setup(Some("ply-3mm-20w"), &[(3, "walnut-3mm-20w")]);
        // The K40 has settings for ply, and none for walnut.
        let s = stock("ply-3mm-k40", &made);
        assert_eq!((ids(&s), s.of_layer()), (vec!["ply-3mm-k40"], &[0; 3][..]));
        // What nobody has heard of, or isn't said, is the usual wood.
        let odd = setup(Some("ebony"), &[(1, "teak")]);
        assert_eq!(ids(&stock("cherry-3mm-20w", &odd)), ["cherry-3mm-20w"]);
        let old = setup(None, &[]);
        assert_eq!(ids(&stock("walnut-3mm-20w", &old)), ["walnut-3mm-20w"]);
    }

    #[test]
    fn stains_and_words() {
        let plain = stock("ply-3mm-20w", &setup(None, &[]));
        assert_eq!(plain.strengths(), [0.0; 3]);
        let dark = plain.stained(Some("ombre")).strengths();
        assert!(dark[0] < dark[1] && dark[1] < dark[2], "{dark:?}");
        assert_eq!(layer_words([4]), "Layer 5");
        assert_eq!(layer_words([0, 2]), "Layers 1 and 3");
        assert_eq!(layer_words([0, 2, 4]), "Layers 1, 3 and 5");
    }
}
