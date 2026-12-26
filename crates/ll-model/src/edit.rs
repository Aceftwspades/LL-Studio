//! Edits: undoable, pure changes to a [`Project`] (ARCHITECTURE §3, §6).
//!
//! `apply` builds a new root and shares every untouched subtree. Non-undoable
//! requests (save, export, acks, …) are `Intent`s, handled by the coordinator.

use crate::again::{Keep, again, restored};
use crate::drawing;
use crate::history::Design;
use crate::ids::{BandId, ElementPath, LayerId, PathSeg};
use crate::profiles::LaserSoftware;
use crate::project::{
    Assembly, Band, JobSetup, Layer, LayerRole, LockTarget, MakeOptions, Outline, ParamKey,
    ParamValue, Piece, Project, band_paths,
};
use crate::rng::{Rng, scope_seed};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The settings a band keeps when its family changes: the solid rim, the
/// walls the wood needs, the hang hole (0 on a rectangle, which has its
/// own) and the region of a drawn shape that it fills.
pub const SHARED: [&str; 4] = ["rim", "wall", "hang_hole", "region"];

/// Which of your changes [`Edit::PutBack`] undoes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// All of them in the layer.
    Layer,
    /// One band's: its pattern, its settings and its draw.
    Band(BandId),
    /// Only a band's draw.
    Draw(BandId),
    /// One setting of a band.
    Setting(BandId, ParamKey),
}

/// An undoable change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Set one band parameter. Where it's about a drawing that several layers
    /// share ([`crate::drawing`]), it's set on all of them.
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
    /// Replace one band's seed (UI: Re-roll band), and that of every band
    /// that's the same drawing.
    RerollBand {
        /// Layer.
        layer: LayerId,
        /// Band.
        band: BandId,
        /// The new seed (chosen by the coordinator, so `apply` stays pure).
        seed: u64,
    },
    /// Replace every unlocked band seed, derived from `salt` (UI: Shuffle,
    /// for a piece that has no recipe to draw again).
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
    /// What a layer is called (`None`: nothing of its own).
    NameLayer {
        /// Layer.
        layer: LayerId,
        /// Its name.
        name: Option<String>,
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
    /// Make the piece again from another recipe (another size, more layers,
    /// other choices), keeping what's yours in it ([`crate::again`]): one
    /// undo step, the recipe going back with the piece.
    Remake {
        /// The piece as the recipe makes it.
        piece: Arc<Piece>,
        /// The recipe that made it.
        recipe: Arc<crate::recipe::Recipe>,
        /// Its name, when that goes with it (a piece named after its style).
        name: Option<String>,
        /// The stain plan it has from then on: what it had, or its new
        /// style's.
        stain: Option<String>,
        /// What stays of the piece before.
        keep: Keep,
    },
    /// Put an earlier design in the place of this one: the pattern, the
    /// shape and the size. What isn't the pattern's (the assembly, the
    /// woods, all of Make) stays as it is.
    Restore {
        /// The earlier design.
        design: Design,
        /// The piece's name, when that goes with it (a piece named after
        /// its style).
        name: Option<String>,
        /// The stain plan it has from then on, as for [`Edit::Remake`].
        stain: Option<String>,
    },
    /// Undo what you changed by hand in a layer: all of it, or a part.
    /// Nothing for a layer that you added.
    PutBack {
        /// Layer.
        layer: LayerId,
        /// What of it.
        part: Part,
    },
    /// Outline.
    SetOutline(Outline),
    /// Make options.
    SetMake(Box<MakeOptions>),
    /// Each gap's own depth, back to front (`Piece::gaps`; empty: all the
    /// assembly's).
    SetGaps(Vec<crate::units::Um>),
    /// The piece's wood (a material profile's id): that of every layer that
    /// hasn't one of its own.
    SetWood(String),
    /// A layer's own wood.
    SetStock {
        /// Layer.
        layer: LayerId,
        /// Material profile id; `None`: the piece's wood again.
        stock: Option<String>,
    },
    /// The stain plan (`None`: no stain).
    SetStain(Option<String>),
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

fn the_band(piece: &Piece, layer: LayerId, band: BandId) -> Result<&Arc<Band>, EditError> {
    let l = &piece.layers[layer_index(piece, layer)?];
    let b = l.bands.iter().find(|b| b.id == band);
    b.ok_or(EditError::NoSuchBand(band))
}

/// Gives a band another seed, and every band that's the same drawing with
/// it.
fn with_seed(p: &Project, layer: LayerId, band: BandId, seed: u64) -> Result<Project, EditError> {
    let one = the_band(&p.piece, layer, band)?;
    let mut next = with_band(p, layer, band, |b| b.seed = seed)?;
    for (l, b) in p.piece.in_step(one) {
        next = with_band(&next, l, b, |b| b.seed = seed)?;
    }
    Ok(next)
}

/// Gives a band another value of a setting (`None`: the pattern's own). If
/// it's about a drawing, every layer of that has it from then on.
fn with_setting(
    p: &Project,
    (layer, band): (LayerId, BandId),
    key: &ParamKey,
    value: Option<&ParamValue>,
) -> Result<Project, EditError> {
    let put = |b: &mut Band| {
        match value {
            Some(v) => b.params.insert(key.clone(), v.clone()),
            None => b.params.remove(key),
        };
    };
    let was = the_band(&p.piece, layer, band)?;
    let mut next = with_band(p, layer, band, put)?;
    let now = Arc::clone(the_band(&next.piece, layer, band)?);
    if !drawing::is_shared(&was.family, key) {
        return Ok(next);
    }
    match (drawing::in_step(was), drawing::in_step(&now)) {
        (true, true) => {
            for (l, b) in p.piece.in_step(was) {
                next = with_band(&next, l, b, put)?;
            }
        }
        // It joins them: it's drawn as they are.
        (false, true) => {
            let mut all = p.piece.layers.iter().flat_map(|l| &l.bands);
            if let Some(other) = all.find(|b| b.id != band && drawing::alike(b, &now)) {
                next = with_band(&next, layer, band, |b| {
                    b.seed = other.seed;
                    b.params.retain(|k, _| !drawing::is_shared(&now.family, k));
                    let theirs = other.params.iter();
                    let shared = theirs.filter(|(k, _)| drawing::is_shared(&now.family, k));
                    b.params.extend(shared.map(|(k, v)| (k.clone(), v.clone())));
                })?;
            }
        }
        // It leaves them, and they stay as they are.
        _ => {}
    }
    Ok(next)
}

/// The bands that a shuffle leaves as they are: those whose seed is locked,
/// and what's the same drawing as one of those.
pub(crate) fn locked_bands(piece: &Piece) -> BTreeSet<(LayerId, BandId)> {
    let all = || {
        let layers = piece.layers.iter();
        layers.flat_map(|l| l.bands.iter().map(move |b| (l.id, b)))
    };
    let locked: Vec<(LayerId, &Arc<Band>)> = all()
        .filter(|(l, b)| {
            let path = ElementPath::root()
                .child(PathSeg::Layer(*l))
                .child(PathSeg::Band(b.id));
            piece.locks.contains(&LockTarget::Seed(path))
        })
        .collect();
    all()
        .filter(|(l, b)| {
            let holds = |(k, x): &(LayerId, &Arc<Band>)| (*k, x.id) == (*l, b.id);
            locked.iter().any(|x| holds(x) || drawing::same(x.1, b))
        })
        .map(|(l, b)| (l, b.id))
        .collect()
}

/// The project's setup with `f` done to it: the same one, shared, when
/// that changes nothing.
fn setup_with(p: &Project, f: impl FnOnce(&mut JobSetup)) -> Arc<JobSetup> {
    let mut setup = (*p.setup).clone();
    f(&mut setup);
    if setup == *p.setup {
        Arc::clone(&p.setup)
    } else {
        Arc::new(setup)
    }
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

/// `p` with `part` of a layer as it `was` made.
fn put_back(
    p: &Project,
    layer: LayerId,
    was: &Arc<Layer>,
    part: &Part,
) -> Result<Project, EditError> {
    let made = |band: &BandId| was.bands.iter().find(|w| w.id == *band);
    // What it shares with other layers goes back on all of them.
    let whole = |p: &Project, w: &Band| -> Result<Project, EditError> {
        let now = Arc::clone(the_band(&p.piece, layer, w.id)?);
        let mut next = with_seed(p, layer, w.id, w.seed)?;
        if now.family == w.family && drawing::in_step(&now) {
            let keys: BTreeSet<&ParamKey> = now.params.keys().chain(w.params.keys()).collect();
            for k in keys {
                if now.params.get(k) != w.params.get(k) && drawing::is_shared(&w.family, k) {
                    next = with_setting(&next, (layer, w.id), k, w.params.get(k))?;
                }
            }
        }
        with_band(&next, layer, w.id, |b| b.clone_from(w))
    };
    match part {
        Part::Layer => {
            let mut next = p.clone();
            for w in &was.bands {
                next = whole(&next, w)?;
            }
            with_piece(&next, |piece| {
                let i = layer_index(piece, layer)?;
                // (Its name isn't the recipe's.)
                piece.layers[i] = Arc::new(Layer {
                    name: piece.layers[i].name.clone(),
                    ..(**was).clone()
                });
                Ok(())
            })
        }
        Part::Band(band) => {
            let w = made(band).ok_or(EditError::NoSuchBand(*band))?;
            whole(p, w)
        }
        Part::Draw(band) => {
            let w = made(band).ok_or(EditError::NoSuchBand(*band))?;
            with_seed(p, layer, *band, w.seed)
        }
        Part::Setting(band, key) => {
            // The family's own, where the recipe says nothing (or it was
            // another family's).
            let now = the_band(&p.piece, layer, *band)?;
            let w = made(band).filter(|w| w.family == now.family);
            let value = w.and_then(|w| w.params.get(key));
            with_setting(p, (layer, *band), key, value)
        }
    }
}

/// Applies an edit. Pure and deterministic.
pub fn apply(p: &Arc<Project>, edit: &Edit) -> Result<Applied, EditError> {
    apply_since(p, p, edit)
}

/// [`apply`] in the middle of a drag that began with the project `since`: a
/// piece made again keeps what's yours in that one, so a size dragged up
/// and back again is the piece it was, whatever was rounded on the way.
pub fn apply_since(since: &Project, p: &Arc<Project>, edit: &Edit) -> Result<Applied, EditError> {
    let next = match edit {
        Edit::SetParam {
            layer,
            band,
            key,
            value,
        } => with_setting(p, (*layer, *band), key, Some(value))?,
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
        Edit::RerollBand { layer, band, seed } => with_seed(p, *layer, *band, *seed)?,
        Edit::Shuffle { salt } => {
            let locked = locked_bands(&p.piece);
            let targets: Vec<(ElementPath, LayerId, BandId)> = band_paths(&p.piece)
                .into_iter()
                .filter_map(|(path, band)| match path.segments().first() {
                    Some(PathSeg::Layer(l)) => Some((path.clone(), *l, band)),
                    _ => None,
                })
                .filter(|(_, l, b)| !locked.contains(&(*l, *b)))
                .collect();
            let mut next = (**p).clone();
            for (path, layer, band) in targets {
                let own = scope_seed(*salt, &path).unwrap_or(*salt);
                next = with_band(&next, layer, band, |b| {
                    // A drawing's layers go on sharing theirs.
                    b.seed = if drawing::in_step(b) {
                        Rng::new(*salt ^ b.seed).next_u64()
                    } else {
                        own
                    };
                })?;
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
                    name: None,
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
            next.setup = setup_with(p, |s| {
                s.stock_by_layer.remove(layer);
            });
            next
        }
        Edit::DuplicateLayer { layer } => {
            let copied = LayerId::new(p.piece.next_id);
            let mut next = with_piece(p, |piece| {
                let i = layer_index(piece, *layer)?;
                let mut copy = (*piece.layers[i]).clone();
                copy.id = copied;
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
            })?;
            next.setup = setup_with(p, |s| {
                if let Some(own) = s.stock_by_layer.get(layer).cloned() {
                    s.stock_by_layer.insert(copied, own);
                }
            });
            next
        }
        Edit::Remake {
            piece,
            recipe,
            name,
            stain,
            keep,
        } => {
            let next = again(p, since, piece, *keep);
            Project {
                setup: setup_with(p, |s| {
                    s.stock_by_layer = since.stock_for(&next);
                    s.stain.clone_from(stain);
                }),
                made: (!next.same_layers(piece)).then(|| Arc::clone(piece)),
                piece: Arc::new(next),
                recipe: Some(Arc::clone(recipe)),
                name: name.as_ref().unwrap_or(&p.name).clone(),
                ..(**p).clone()
            }
        }
        Edit::Restore {
            design,
            name,
            stain,
        } => {
            let next = restored(p, design);
            Project {
                setup: setup_with(p, |s| {
                    s.stock_by_layer = p.stock_for(&next.piece);
                    s.stain.clone_from(stain);
                }),
                name: name.as_ref().unwrap_or(&p.name).clone(),
                ..next
            }
        }
        Edit::PutBack { layer, part } => {
            let Some(was) = p.made_layer(*layer).cloned() else {
                return Ok(Applied::NoOp);
            };
            put_back(p, *layer, &was, part)?
        }
        Edit::NameLayer { layer, name } => with_piece(p, |piece| {
            let i = layer_index(piece, *layer)?;
            let name = name.as_deref().and_then(Layer::named);
            Arc::make_mut(&mut piece.layers[i]).name = name;
            Ok(())
        })?,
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
        Edit::SetWood(wood) => Project {
            setup: setup_with(p, |s| s.wood = Some(wood.clone())),
            ..(**p).clone()
        },
        Edit::SetStock { layer, stock } => {
            layer_index(&p.piece, *layer)?;
            Project {
                setup: setup_with(p, |s| {
                    match stock {
                        Some(own) => s.stock_by_layer.insert(*layer, own.clone()),
                        None => s.stock_by_layer.remove(layer),
                    };
                }),
                ..(**p).clone()
            }
        }
        Edit::SetStain(stain) => Project {
            setup: setup_with(p, |s| s.stain.clone_from(stain)),
            ..(**p).clone()
        },
        Edit::SetMachine(m) => Project {
            setup: setup_with(p, |s| s.machine.clone_from(m)),
            ..(**p).clone()
        },
        Edit::SetLaserSoftware(software) => Project {
            setup: setup_with(p, |s| s.laser_software = *software),
            ..(**p).clone()
        },
        Edit::Rename(name) => Project {
            name: name.clone(),
            ..(**p).clone()
        },
    };
    let mut next = next;
    // From the first change to its layers on, the piece as it was made is
    // kept, until it's the same again.
    if !matches!(edit, Edit::Remake { .. } | Edit::Restore { .. }) && next.recipe.is_some() {
        let made = p.made.as_ref().unwrap_or(&p.piece);
        next.made = (!made.same_layers(&next.piece)).then(|| Arc::clone(made));
    }
    Ok(if next == **p {
        Applied::NoOp
    } else {
        Applied::Changed(Arc::new(next))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::project::Form;
    use crate::units::Um;
    use std::collections::BTreeMap;

    /// A 3-layer test project with one band per layer.
    pub(crate) fn sample() -> Arc<Project> {
        let layers = (0..3)
            .map(|i| {
                Arc::new(Layer {
                    id: LayerId::new(i),
                    role: [LayerRole::Back, LayerRole::Body, LayerRole::Front][i as usize],
                    name: None,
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
            made: None,
            setup: Arc::new(JobSetup {
                machine: "a20".into(),
                stock_by_layer: BTreeMap::new(),
                laser_software: LaserSoftware::LightBurn,
                wood: None,
                stain: None,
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
    fn a_shuffled_relief_is_still_one_relief() {
        let mut p = sample();
        for k in 0..3 {
            let topo = Edit::SetFamily {
                layer: LayerId::new(k),
                band: BandId::new(10 + k),
                family: "topo".into(),
            };
            let seed = Edit::RerollBand {
                layer: LayerId::new(k),
                band: BandId::new(10 + k),
                seed: 21,
            };
            p = changed(apply(&changed(apply(&p, &topo)), &seed));
        }
        // Every layer is drawn with one seed: which one, or none if not.
        let one = |p: &Project| {
            let mut seeds = p.piece.layers.iter().map(|l| l.bands[0].seed);
            let first = seeds.next()?;
            seeds.all(|s| s == first).then_some(first)
        };
        assert_eq!(one(&p), Some(21));
        let shuffle = Edit::Shuffle { salt: 7 };
        let q = changed(apply(&p, &shuffle));
        assert!(one(&q).is_some_and(|s| s != 21));
        // So one layer locked holds them all.
        let lock = Edit::SetLock {
            target: LockTarget::Seed(
                ElementPath::root()
                    .child(PathSeg::Layer(LayerId::new(1)))
                    .child(PathSeg::Band(BandId::new(11))),
            ),
            locked: true,
        };
        let locked = changed(apply(&p, &lock));
        assert_eq!(apply(&locked, &shuffle).unwrap(), Applied::NoOp);
        // And one drawn again draws them all, forth and back.
        let size = crate::units::Um::new_checked(200_000).unwrap();
        let from = Arc::new(Project {
            recipe: Some(Arc::new(crate::recipe::Recipe::new("topo", 3, size))),
            ..(*p).clone()
        });
        let again = Edit::RerollBand {
            layer: LayerId::new(2),
            band: BandId::new(12),
            seed: 5,
        };
        let r = changed(apply(&from, &again));
        assert_eq!(one(&r), Some(5));
        for part in [
            Part::Layer,
            Part::Band(BandId::new(10)),
            Part::Draw(BandId::new(10)),
        ] {
            let layer = LayerId::new(0);
            let back = changed(apply(&r, &Edit::PutBack { layer, part }));
            assert_eq!((&back.piece, &back.made), (&from.piece, &None));
        }
    }

    /// Three layers of one sunburst.
    fn sunburst() -> Arc<Project> {
        let mut p = (*sample()).clone();
        let mut piece = (*p.piece).clone();
        for (k, l) in (1..).zip(&mut piece.layers) {
            let b = Arc::make_mut(&mut Arc::make_mut(l).bands[0]);
            (b.family, b.seed) = ("deco".into(), 4);
            b.params = [("rays", 8), ("sun", 220), ("level", k), ("levels", 3)]
                .map(|(k, v)| (ParamKey(k.into()), ParamValue::Int(v)))
                .into();
        }
        p.piece = Arc::new(piece);
        p.recipe = Some(Arc::new(crate::recipe::Recipe::new(
            "deco",
            3,
            crate::units::Um::new_checked(200_000).unwrap(),
        )));
        Arc::new(p)
    }

    /// What `key` is on each layer.
    fn each(p: &Project, key: &str) -> Vec<Option<i64>> {
        let of = |l: &Arc<Layer>| match l.bands[0].params.get(&ParamKey(key.into())) {
            Some(ParamValue::Int(v)) => Some(*v),
            _ => None,
        };
        p.piece.layers.iter().map(of).collect()
    }

    #[test]
    fn layers_in_step_change_together() {
        let p = sunburst();
        let (l, b) = (p.piece.layers[1].id, p.piece.layers[1].bands[0].id);
        let set = |key: &str, v: i64| Edit::SetParam {
            layer: l,
            band: b,
            key: ParamKey(key.into()),
            value: ParamValue::Int(v),
        };
        let back = |part: Part| Edit::PutBack { layer: l, part };
        let setting = |k: &str| back(Part::Setting(b, ParamKey(k.into())));
        assert_eq!(p.piece.in_step(&p.piece.layers[0].bands[0]).len(), 3);
        // What's about the drawing, on all of them; a layer's own on that one.
        let q = changed(apply(&p, &set("rays", 12)));
        assert_eq!(each(&q, "rays"), [Some(12); 3]);
        let q = changed(apply(&q, &set("level", 1)));
        assert_eq!(each(&q, "level"), [Some(1), Some(1), Some(3)]);
        let q = changed(apply(&q, &set("bar", 5)));
        assert_eq!(each(&q, "bar"), [Some(5); 3]);
        // Put back the same way: one setting, and then the layer's all.
        let r = changed(apply(&q, &setting("rays")));
        assert_eq!(each(&r, "rays"), [Some(8); 3]);
        let r = changed(apply(&q, &back(Part::Layer)));
        assert_eq!((&r.piece.layers, &r.made), (&p.piece.layers, &None));
        let r = changed(apply(&q, &back(Part::Band(b))));
        assert_eq!((&r.piece.layers, &r.made), (&p.piece.layers, &None));
        // One draw for them all, too.
        let q = changed(apply(&p, &Edit::Shuffle { salt: 7 }));
        let seeds: BTreeSet<u64> = q.piece.layers.iter().map(|l| l.bands[0].seed).collect();
        assert!(seeds.len() == 1 && !seeds.contains(&4));
    }

    #[test]
    fn a_layer_steps_out_of_line_and_back() {
        let p = sunburst();
        let at = |k: usize| (p.piece.layers[k].id, p.piece.layers[k].bands[0].id);
        let set = |k: usize, key: &str, v: i64| Edit::SetParam {
            layer: at(k).0,
            band: at(k).1,
            key: ParamKey(key.into()),
            value: ParamValue::Int(v),
        };
        // Out: the others stay in step, and what it changes is its own.
        let q = changed(apply(&p, &set(1, "levels", 0)));
        assert_eq!(each(&q, "levels"), [Some(3), Some(0), Some(3)]);
        assert!(q.piece.in_step(&q.piece.layers[1].bands[0]).is_empty());
        let q = changed(apply(&q, &set(1, "rays", 20)));
        let q = changed(apply(&q, &set(0, "rays", 6)));
        let q = changed(apply(&q, &set(0, "bar", 5)));
        assert_eq!(each(&q, "rays"), [Some(6), Some(20), Some(6)]);
        // And back in: it's drawn as they are, in the place it had.
        let r = changed(apply(&q, &set(1, "levels", 3)));
        assert_eq!(each(&r, "rays"), [Some(6); 3]);
        assert_eq!(each(&r, "bar"), [Some(5); 3]);
        assert_eq!(each(&r, "level"), [Some(1), Some(2), Some(3)]);
        assert_eq!(r.piece.in_step(&r.piece.layers[1].bands[0]).len(), 3);
        // More steps than layers: for all of them.
        let r = changed(apply(&r, &set(0, "levels", 5)));
        assert_eq!(each(&r, "levels"), [Some(5); 3]);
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
            stain: None,
            keep: Keep::NOTHING,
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

    /// Layer `layer` cut from `wood` (none: from the piece's).
    fn stock(layer: u32, wood: Option<&str>) -> Edit {
        Edit::SetStock {
            layer: LayerId::new(layer),
            stock: wood.map(str::to_owned),
        }
    }

    /// The layers with a wood of their own, by their ids.
    fn own_woods(p: &Project) -> Vec<(u32, &str)> {
        let all = p.setup.stock_by_layer.iter();
        all.map(|(l, w)| (l.get(), w.as_str())).collect()
    }

    #[test]
    fn a_layers_own_wood_stays_with_it_and_goes_with_it() {
        let p = changed(apply(&sample(), &stock(2, Some("walnut"))));
        assert_eq!(own_woods(&p), [(2, "walnut")]);
        assert_eq!(p.piece, sample().piece);
        let layer = LayerId::new(2);
        // A copy is of the same wood; moved, both still are.
        let q = changed(apply(&p, &Edit::DuplicateLayer { layer }));
        assert_eq!(q.piece.layers[3].id, LayerId::new(100));
        assert_eq!(own_woods(&q), [(2, "walnut"), (100, "walnut")]);
        let q = changed(apply(&q, &Edit::MoveLayer { layer, index: 0 }));
        assert_eq!(own_woods(&q), [(2, "walnut"), (100, "walnut")]);
        let q = changed(apply(&q, &Edit::RemoveLayer { layer }));
        assert_eq!(own_woods(&q), [(100, "walnut")]);
        // One in the piece's wood has nothing to take along.
        let other = LayerId::new(1);
        let r = changed(apply(&p, &Edit::DuplicateLayer { layer: other }));
        assert!(Arc::ptr_eq(&r.setup, &p.setup));
        let r = changed(apply(&p, &stock(2, None)));
        assert!(own_woods(&r).is_empty());
        assert_eq!(apply(&r, &stock(2, None)), Ok(Applied::NoOp));
        let nobody = LayerId::new(9);
        let no = Err(EditError::NoSuchLayer(nobody));
        assert_eq!(apply(&p, &stock(9, None)), no);
    }

    #[test]
    fn a_layer_can_have_a_name() {
        let name = |layer: u32, name: &str| Edit::NameLayer {
            layer: LayerId::new(layer),
            name: Some(name.to_owned()),
        };
        let named = |p: &Project| -> Vec<Option<String>> {
            p.piece.layers.iter().map(|l| l.name.clone()).collect()
        };
        let roads = Some("Main roads".to_owned());
        let p = sample();
        let q = changed(apply(&p, &name(1, "  Main\n roads ")));
        assert_eq!(named(&q), [None, roads.clone(), None]);
        assert_eq!(apply(&q, &name(1, "Main roads")), Ok(Applied::NoOp));
        assert_eq!(apply(&p, &name(1, " ")), Ok(Applied::NoOp));
        // It's the same layer and the same design, whatever it's called.
        assert!(q.piece.same_layers(&p.piece) && q.piece != p.piece);
        assert!(q.design().same(&p.design()));
        // A copy has it too, and a blank takes it away.
        let layer = LayerId::new(1);
        let r = changed(apply(&q, &Edit::DuplicateLayer { layer }));
        assert_eq!(named(&r), [None, roads.clone(), roads.clone(), None]);
        let r = changed(apply(&r, &Edit::MoveLayer { layer, index: 0 }));
        assert_eq!(named(&r), [roads.clone(), None, roads, None]);
        let r = changed(apply(&q, &name(1, " ")));
        assert_eq!(*r, *p);
        // No more of it than a list can show.
        let long = changed(apply(&p, &name(1, &"é".repeat(500))));
        let got = long.piece.layers[1].name.as_ref().unwrap();
        assert_eq!(got.chars().count(), crate::project::LAYER_NAME_MAX);
        assert_eq!(
            apply(&p, &name(9, "Sky")),
            Err(EditError::NoSuchLayer(LayerId::new(9)))
        );
        // Where there's none it isn't written, and a file without opens.
        let text = |p: &Project| ron::to_string(p).unwrap();
        assert_eq!(text(&p).matches("name:").count(), 1, "the project's own");
        assert_eq!(ron::from_str::<Project>(&text(&p)).unwrap(), *p);
        assert_eq!(ron::from_str::<Project>(&text(&q)).unwrap(), *q);
    }

    #[test]
    fn the_piece_has_a_wood_and_a_stain() {
        let p = sample();
        let walnut = Edit::SetWood("walnut".into());
        let q = changed(apply(&p, &walnut));
        assert_eq!(q.setup.wood.as_deref(), Some("walnut"));
        assert!(Arc::ptr_eq(&p.piece, &q.piece));
        assert_eq!(apply(&q, &walnut), Ok(Applied::NoOp));
        let q = changed(apply(&q, &Edit::SetStain(Some("ombre".into()))));
        assert_eq!(q.setup.stain.as_deref(), Some("ombre"));
        let r = changed(apply(&q, &Edit::SetStain(None)));
        assert_eq!((&r.setup.wood, &r.setup.stain), (&q.setup.wood, &None));
        // What isn't said isn't written, and files that don't say it open.
        let text = |p: &Project| ron::to_string(p).unwrap();
        assert!(!text(&p).contains("wood") && !text(&p).contains("stain"));
        assert_eq!(ron::from_str::<Project>(&text(&p)).unwrap(), *p);
        assert_eq!(ron::from_str::<Project>(&text(&q)).unwrap(), *q);
    }

    #[test]
    fn project_round_trips_through_ron() {
        let p = sample();
        let text = ron::to_string(&*p).unwrap();
        assert_eq!(ron::from_str::<Project>(&text).unwrap(), *p);
    }
}
