//! Edits: undoable, pure changes to a [`Project`] (ARCHITECTURE §3, §6).
//!
//! `apply` builds a new root and shares every untouched subtree. Non-undoable
//! requests (save, export, acks, …) are `Intent`s, handled by the coordinator.

use crate::ids::{BandId, ElementPath, LayerId, PathSeg};
use crate::profiles::LaserSoftware;
use crate::project::{
    Assembly, Band, Layer, LayerRole, LockTarget, MakeOptions, Outline, ParamKey, ParamValue,
    Piece, Project, band_paths,
};
use crate::rng::scope_seed;
use std::sync::Arc;

/// The settings a band keeps when its family changes: the solid rim, the
/// walls the wood needs, the hang hole (0 on a rectangle, which has its
/// own) and the region of a drawn shape that it fills.
pub const SHARED: [&str; 4] = ["rim", "wall", "hang_hole", "region"];

/// An undoable change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Set one band parameter.
    SetParam {
        /// Layer.
        layer: LayerId,
        /// Band.
        band: BandId,
        /// Parameter.
        key: ParamKey,
        /// New value.
        value: ParamValue,
    },
    /// Change a band's pattern family. Its settings start again from the
    /// new family's defaults, except those that belong to the piece and mean
    /// the same to every family ([`SHARED`]), so no setting of the old
    /// family is read by the new one.
    SetFamily {
        /// Layer.
        layer: LayerId,
        /// Band.
        band: BandId,
        /// Family name.
        family: String,
    },
    /// Replace one band's seed (UI: Re-roll band).
    RerollBand {
        /// Layer.
        layer: LayerId,
        /// Band.
        band: BandId,
        /// The new seed (chosen by the coordinator, so `apply` stays pure).
        seed: u64,
    },
    /// Replace every unlocked band seed, derived from `salt` (UI: Shuffle).
    Shuffle {
        /// Salt chosen by the coordinator.
        salt: u64,
    },
    /// Lock or unlock something against Shuffle and Variations.
    SetLock {
        /// What.
        target: LockTarget,
        /// Locked?
        locked: bool,
    },
    /// Insert an empty layer at `index` (0 = back).
    AddLayer {
        /// Position.
        index: usize,
        /// Role.
        role: LayerRole,
    },
    /// Remove a layer (the last layer can't be removed).
    RemoveLayer {
        /// Layer.
        layer: LayerId,
    },
    /// Insert a copy of a layer just in front of it (fresh ids, the same
    /// bands, settings and seeds; UI: Duplicate).
    DuplicateLayer {
        /// Layer.
        layer: LayerId,
    },
    /// Move a layer to `index`.
    MoveLayer {
        /// Layer.
        layer: LayerId,
        /// New position.
        index: usize,
    },
    /// Assembly.
    SetAssembly(Assembly),
    /// Replace the whole piece and what it was made from (the app's live
    /// Piece section makes it again at a new size or layer count): one undo
    /// step, the recipe going back with the piece.
    Remake {
        /// The piece.
        piece: Arc<Piece>,
        /// The recipe that made it.
        recipe: Arc<crate::recipe::Recipe>,
        /// Its name, when that goes with it (a piece named after its style).
        name: Option<String>,
    },
    /// Outline.
    SetOutline(Outline),
    /// Make options.
    SetMake(Box<MakeOptions>),
    /// Each gap's own depth, back to front (`Piece::gaps`; empty: all the
    /// assembly's).
    SetGaps(Vec<crate::units::Um>),
    /// Stock for one layer.
    SetStock {
        /// Layer.
        layer: LayerId,
        /// Stock profile id.
        stock: String,
    },
    /// Machine profile.
    SetMachine(String),
    /// Laser software.
    SetLaserSoftware(LaserSoftware),
    /// Project name.
    Rename(String),
}

/// An edit that can't apply to this project.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// No such layer.
    #[error("layer {0} doesn't exist")]
    NoSuchLayer(LayerId),
    /// No such band.
    #[error("band {0} doesn't exist in that layer")]
    NoSuchBand(BandId),
    /// The last layer can't be removed.
    #[error("a piece needs at least one layer")]
    LastLayer,
    /// Position out of range.
    #[error("position {0} is out of range")]
    IndexOutOfRange(usize),
}

/// The result of applying an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    /// A new root.
    Changed(Arc<Project>),
    /// Nothing changed (still acknowledged to the UI).
    NoOp,
}

fn layer_index(piece: &Piece, id: LayerId) -> Result<usize, EditError> {
    piece
        .layers
        .iter()
        .position(|l| l.id == id)
        .ok_or(EditError::NoSuchLayer(id))
}

/// Applies `f` to one band, sharing everything else.
fn with_band(
    p: &Project,
    layer: LayerId,
    band: BandId,
    f: impl FnOnce(&mut Band),
) -> Result<Project, EditError> {
    let mut piece = (*p.piece).clone();
    let li = layer_index(&piece, layer)?;
    let mut l = (*piece.layers[li]).clone();
    let bi = l
        .bands
        .iter()
        .position(|b| b.id == band)
        .ok_or(EditError::NoSuchBand(band))?;
    let mut b = (*l.bands[bi]).clone();
    f(&mut b);
    l.bands[bi] = Arc::new(b);
    piece.layers[li] = Arc::new(l);
    Ok(Project {
        piece: Arc::new(piece),
        ..p.clone()
    })
}

fn with_piece(
    p: &Project,
    f: impl FnOnce(&mut Piece) -> Result<(), EditError>,
) -> Result<Project, EditError> {
    let mut piece = (*p.piece).clone();
    f(&mut piece)?;
    Ok(Project {
        piece: Arc::new(piece),
        ..p.clone()
    })
}

/// Applies an edit. Pure and deterministic.
pub fn apply(p: &Arc<Project>, edit: &Edit) -> Result<Applied, EditError> {
    let next = match edit {
        Edit::SetParam {
            layer,
            band,
            key,
            value,
        } => with_band(p, *layer, *band, |b| {
            b.params.insert(key.clone(), value.clone());
        })?,
        Edit::SetFamily {
            layer,
            band,
            family,
        } => with_band(p, *layer, *band, |b| {
            if b.family != *family {
                b.family.clone_from(family);
                b.params.retain(|k, _| SHARED.contains(&k.0.as_str()));
            }
        })?,
        Edit::RerollBand { layer, band, seed } => with_band(p, *layer, *band, |b| b.seed = *seed)?,
        Edit::Shuffle { salt } => {
            let targets: Vec<(ElementPath, LayerId, BandId)> = band_paths(&p.piece)
                .into_iter()
                .filter(|(path, _)| !p.piece.locks.contains(&LockTarget::Seed(path.clone())))
                .filter_map(|(path, band)| match path.segments().first() {
                    Some(PathSeg::Layer(l)) => Some((path.clone(), *l, band)),
                    _ => None,
                })
                .collect();
            let mut next = (**p).clone();
            for (path, layer, band) in targets {
                let seed = scope_seed(*salt, &path).unwrap_or(*salt);
                next = with_band(&next, layer, band, |b| b.seed = seed)?;
            }
            next
        }
        Edit::SetLock { target, locked } => with_piece(p, |piece| {
            if *locked {
                piece.locks.insert(target.clone());
            } else {
                piece.locks.remove(target);
            }
            Ok(())
        })?,
        Edit::AddLayer { index, role } => with_piece(p, |piece| {
            if *index > piece.layers.len() {
                return Err(EditError::IndexOutOfRange(*index));
            }
            let id = LayerId::new(piece.next_id);
            piece.next_id += 1;
            piece.layers.insert(
                *index,
                Arc::new(Layer {
                    id,
                    role: *role,
                    bands: Vec::new(),
                }),
            );
            Ok(())
        })?,
        Edit::RemoveLayer { layer } => {
            let mut next = with_piece(p, |piece| {
                let i = layer_index(piece, *layer)?;
                if piece.layers.len() == 1 {
                    return Err(EditError::LastLayer);
                }
                piece.layers.remove(i);
                Ok(())
            })?;
            if next.setup.stock_by_layer.contains_key(layer) {
                let mut setup = (*next.setup).clone();
                setup.stock_by_layer.remove(layer);
                next.setup = Arc::new(setup);
            }
            next
        }
        Edit::DuplicateLayer { layer } => with_piece(p, |piece| {
            let i = layer_index(piece, *layer)?;
            let mut copy = (*piece.layers[i]).clone();
            copy.id = LayerId::new(piece.next_id);
            piece.next_id += 1;
            copy.bands = copy
                .bands
                .iter()
                .map(|b| {
                    let mut b = (**b).clone();
                    b.id = BandId::new(piece.next_id);
                    piece.next_id += 1;
                    Arc::new(b)
                })
                .collect();
            piece.layers.insert(i + 1, Arc::new(copy));
            Ok(())
        })?,
        Edit::Remake {
            piece,
            recipe,
            name,
        } => Project {
            piece: Arc::clone(piece),
            recipe: Some(Arc::clone(recipe)),
            name: name.as_ref().unwrap_or(&p.name).clone(),
            ..(**p).clone()
        },
        Edit::MoveLayer { layer, index } => with_piece(p, |piece| {
            let i = layer_index(piece, *layer)?;
            if *index >= piece.layers.len() {
                return Err(EditError::IndexOutOfRange(*index));
            }
            let l = piece.layers.remove(i);
            piece.layers.insert(*index, l);
            Ok(())
        })?,
        Edit::SetAssembly(a) => with_piece(p, |piece| {
            piece.assembly = *a;
            Ok(())
        })?,
        Edit::SetOutline(o) => with_piece(p, |piece| {
            piece.outline = o.clone();
            Ok(())
        })?,
        Edit::SetMake(m) => with_piece(p, |piece| {
            piece.make = (**m).clone();
            Ok(())
        })?,
        Edit::SetGaps(g) => with_piece(p, |piece| {
            piece.gaps.clone_from(g);
            Ok(())
        })?,
        Edit::SetStock { layer, stock } => {
            layer_index(&p.piece, *layer)?;
            let mut setup = (*p.setup).clone();
            setup.stock_by_layer.insert(*layer, stock.clone());
            Project {
                setup: Arc::new(setup),
                ..(**p).clone()
            }
        }
        Edit::SetMachine(m) => {
            let mut setup = (*p.setup).clone();
            setup.machine.clone_from(m);
            Project {
                setup: Arc::new(setup),
                ..(**p).clone()
            }
        }
        Edit::SetLaserSoftware(s) => {
            let mut setup = (*p.setup).clone();
            setup.laser_software = *s;
            Project {
                setup: Arc::new(setup),
                ..(**p).clone()
            }
        }
        Edit::Rename(name) => Project {
            name: name.clone(),
            ..(**p).clone()
        },
    };
    Ok(if next == **p {
        Applied::NoOp
    } else {
        Applied::Changed(Arc::new(next))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::project::{Form, JobSetup};
    use crate::units::Um;
    use std::collections::{BTreeMap, BTreeSet};

    /// A 3-layer test project with one band per layer.
    pub(crate) fn sample() -> Arc<Project> {
        let layers = (0..3)
            .map(|i| {
                Arc::new(Layer {
                    id: LayerId::new(i),
                    role: [LayerRole::Back, LayerRole::Body, LayerRole::Front][i as usize],
                    bands: vec![Arc::new(Band {
                        id: BandId::new(10 + i),
                        family: "mandala".into(),
                        params: [(ParamKey("folds".into()), ParamValue::Int(12))]
                            .into_iter()
                            .collect(),
                        seed: u64::from(i),
                    })],
                })
            })
            .collect();
        Arc::new(Project {
            format: 1,
            name: "Lotus".into(),
            piece: Arc::new(Piece {
                form: Form::ShadowBox,
                assembly: Assembly::Spaced {
                    gap: Um::new_checked(6_000).unwrap(),
                },
                gaps: Vec::new(),
                outline: Outline::Circle {
                    diameter: Um::new_checked(200_000).unwrap(),
                },
                layers,
                make: MakeOptions::default(),
                locks: BTreeSet::new(),
                next_id: 100,
            }),
            recipe: None,
            setup: Arc::new(JobSetup {
                machine: "a20".into(),
                stock_by_layer: BTreeMap::new(),
                laser_software: LaserSoftware::LightBurn,
            }),
        })
    }

    fn changed(a: Result<Applied, EditError>) -> Arc<Project> {
        match a.unwrap() {
            Applied::Changed(p) => p,
            Applied::NoOp => panic!("expected a change"),
        }
    }

    #[test]
    fn set_param_shares_untouched_layers() {
        let p = sample();
        let q = changed(apply(
            &p,
            &Edit::SetParam {
                layer: LayerId::new(1),
                band: BandId::new(11),
                key: ParamKey("folds".into()),
                value: ParamValue::Int(16),
            },
        ));
        assert!(Arc::ptr_eq(&p.piece.layers[0], &q.piece.layers[0]));
        assert!(Arc::ptr_eq(&p.piece.layers[2], &q.piece.layers[2]));
        assert!(!Arc::ptr_eq(&p.piece.layers[1], &q.piece.layers[1]));
        assert!(Arc::ptr_eq(&p.setup, &q.setup));
        assert_eq!(
            q.piece.layers[1].bands[0].params[&ParamKey("folds".into())],
            ParamValue::Int(16)
        );
    }

    #[test]
    fn same_value_is_a_noop() {
        let p = sample();
        let e = Edit::SetParam {
            layer: LayerId::new(1),
            band: BandId::new(11),
            key: ParamKey("folds".into()),
            value: ParamValue::Int(12),
        };
        assert_eq!(apply(&p, &e).unwrap(), Applied::NoOp);
    }

    #[test]
    fn shuffle_is_deterministic_and_respects_seed_locks() {
        let p = sample();
        let locked_path = band_paths(&p.piece)[0].0.clone();
        let p = changed(apply(
            &p,
            &Edit::SetLock {
                target: LockTarget::Seed(locked_path),
                locked: true,
            },
        ));
        let a = changed(apply(&p, &Edit::Shuffle { salt: 7 }));
        let b = changed(apply(&p, &Edit::Shuffle { salt: 7 }));
        assert_eq!(a, b);
        assert_eq!(
            a.piece.layers[0].bands[0].seed, p.piece.layers[0].bands[0].seed,
            "locked seed kept"
        );
        assert_ne!(
            a.piece.layers[1].bands[0].seed,
            p.piece.layers[1].bands[0].seed
        );
        assert_ne!(
            a.piece.layers[1].bands[0].seed, a.piece.layers[2].bands[0].seed,
            "per-scope seeds differ"
        );
    }

    #[test]
    fn layers_add_move_remove_with_fresh_ids() {
        let p = sample();
        let q = changed(apply(
            &p,
            &Edit::AddLayer {
                index: 3,
                role: LayerRole::Front,
            },
        ));
        assert_eq!(q.piece.layers[3].id, LayerId::new(100));
        assert_eq!(q.piece.next_id, 101);
        let r = changed(apply(
            &q,
            &Edit::MoveLayer {
                layer: LayerId::new(100),
                index: 0,
            },
        ));
        assert_eq!(r.piece.layers[0].id, LayerId::new(100));
        let s = changed(apply(
            &r,
            &Edit::RemoveLayer {
                layer: LayerId::new(100),
            },
        ));
        assert_eq!(s.piece.layers.len(), 3);
        assert_eq!(s.piece.next_id, 101, "ids are never reused");
    }

    #[test]
    fn a_duplicate_sits_in_front_with_fresh_ids_and_the_same_pattern() {
        let p = sample();
        let q = changed(apply(
            &p,
            &Edit::DuplicateLayer {
                layer: LayerId::new(1),
            },
        ));
        assert_eq!(q.piece.layers.len(), 4);
        let (orig, copy) = (&q.piece.layers[1], &q.piece.layers[2]);
        assert_eq!(copy.id, LayerId::new(100));
        assert_eq!(copy.bands[0].id, BandId::new(101));
        assert_eq!(q.piece.next_id, 102);
        assert_eq!(copy.bands[0].params, orig.bands[0].params);
        assert_eq!(copy.bands[0].seed, orig.bands[0].seed);
        assert_eq!(
            q.piece.layers[3].id,
            LayerId::new(2),
            "the front stays in front"
        );
    }

    #[test]
    fn remake_replaces_the_piece_and_its_recipe_and_keeps_the_setup() {
        let p = sample();
        assert_eq!(p.recipe, None);
        let mut piece = (*p.piece).clone();
        piece.layers.truncate(2);
        let q = changed(apply(&p, &remake(Arc::new(piece))));
        assert_eq!(q.piece.layers.len(), 2);
        assert_eq!(q.recipe.as_ref().map(|r| r.layers), Some(2));
        assert!(Arc::ptr_eq(&p.setup, &q.setup));
        let same = remake(Arc::clone(&q.piece));
        assert_eq!(apply(&q, &same).unwrap(), Applied::NoOp);
    }

    /// `piece`, made from a recipe of as many layers.
    fn remake(piece: Arc<Piece>) -> Edit {
        let layers = u32::try_from(piece.layers.len()).unwrap();
        let size = Um::new_checked(200_000).unwrap();
        Edit::Remake {
            piece,
            recipe: Arc::new(crate::recipe::Recipe::new("lace", layers, size)),
            name: None,
        }
    }

    #[test]
    fn a_new_family_starts_from_its_defaults_but_keeps_the_rim() {
        let p = sample();
        let mut piece = (*p.piece).clone();
        let mut l = (*piece.layers[1]).clone();
        let mut b = (*l.bands[0]).clone();
        let len = |um| ParamValue::Len(Um::new_checked(um).unwrap());
        b.params.extend([
            (ParamKey("rim".into()), len(12_000)),
            (ParamKey("wall".into()), len(3_500)),
            // As on a rectangle, whose own hang hole this would double.
            (ParamKey("hang_hole".into()), len(0)),
            (ParamKey("region".into()), ParamValue::Text("eye".into())),
        ]);
        l.bands[0] = Arc::new(b);
        piece.layers[1] = Arc::new(l);
        let p = changed(apply(&p, &remake(Arc::new(piece))));
        let q = changed(apply(
            &p,
            &Edit::SetFamily {
                layer: LayerId::new(1),
                band: BandId::new(11),
                family: "voronoi".into(),
            },
        ));
        let b = &q.piece.layers[1].bands[0];
        assert_eq!(b.family, "voronoi");
        assert_eq!(
            b.params.keys().map(|k| k.0.as_str()).collect::<Vec<_>>(),
            ["hang_hole", "region", "rim", "wall"],
            "the piece's own settings stay, the pattern's go"
        );
    }

    #[test]
    fn errors() {
        let p = sample();
        assert_eq!(
            apply(
                &p,
                &Edit::RemoveLayer {
                    layer: LayerId::new(9)
                }
            ),
            Err(EditError::NoSuchLayer(LayerId::new(9)))
        );
        assert_eq!(
            apply(
                &p,
                &Edit::RerollBand {
                    layer: LayerId::new(0),
                    band: BandId::new(99),
                    seed: 1
                }
            ),
            Err(EditError::NoSuchBand(BandId::new(99)))
        );
        assert_eq!(
            apply(
                &p,
                &Edit::MoveLayer {
                    layer: LayerId::new(0),
                    index: 3
                }
            ),
            Err(EditError::IndexOutOfRange(3))
        );
        let mut one = (*p).clone();
        let mut piece = (*one.piece).clone();
        piece.layers.truncate(1);
        one.piece = Arc::new(piece);
        assert_eq!(
            apply(
                &Arc::new(one),
                &Edit::RemoveLayer {
                    layer: LayerId::new(0)
                }
            ),
            Err(EditError::LastLayer)
        );
    }

    #[test]
    fn removing_a_layer_drops_its_stock() {
        let p = changed(apply(
            &sample(),
            &Edit::SetStock {
                layer: LayerId::new(2),
                stock: "walnut".into(),
            },
        ));
        let q = changed(apply(
            &p,
            &Edit::RemoveLayer {
                layer: LayerId::new(2),
            },
        ));
        assert!(q.setup.stock_by_layer.is_empty());
    }

    #[test]
    fn project_round_trips_through_ron() {
        let p = sample();
        let text = ron::to_string(&*p).unwrap();
        assert_eq!(ron::from_str::<Project>(&text).unwrap(), *p);
    }
}
