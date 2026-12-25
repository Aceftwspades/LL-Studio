//! The New piece window's piece, live (UI_DESIGN §4.2): made from the
//! settings on a thread of its own, worked out by an engine of its own and
//! drawn as the Stack view draws a piece. Create hands that engine to the
//! editor with the piece, so nothing's worked out twice and it's there at
//! once.

use super::Style;
use super::canvas::{Gpu, Picture, Whose};
use super::cost::Costs;
use super::front::{self, Front};
use super::new_piece::{Kept, New, Problem, make};
use crate::engine::Engine;
use crate::io;
use eframe::egui;
use egui::{Color32, Rect, Vec2};
use ll_engine::coordinator::{Msg, Update};
use ll_engine::document::GestureId;
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluation, ProfilesIn, Up};
use ll_gen::recipe::Wood;
use ll_mesh::Mesh2D;
use ll_model::ids::ModelRev;
use ll_model::project::{Document, Piece};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// With nothing changed for this long (ms), the whole of the piece is
/// worked out: until then there are only coarse looks at it.
const SETTLED: u64 = 250;
/// It takes this long (ms) before it's worth saying that it does.
const PATIENCE: u64 = 400;

/// Settings to make a piece from: the how-manieth.
struct Order {
    number: u64,
    new: New,
    wood: Wood,
}

/// The piece they made, or why they can't.
struct Made {
    number: u64,
    piece: Result<Document, Problem>,
}

/// A piece worked out far enough to see.
struct Shown {
    rev: ModelRev,
    lod: Lod,
    doc: Arc<Document>,
    evaluation: Arc<Evaluation>,
    /// Its outline, for the light behind a backlit one.
    outline: Option<Mesh2D>,
    /// Which look this is, of all there have been: what's drawn of it is
    /// told apart by that.
    number: u64,
}

static LOOKS: AtomicU64 = AtomicU64::new(1);

/// An engine that has its piece worked out, or is at it.
pub(super) struct Worked {
    pub(super) engine: Engine,
    /// What there's to see of the piece so far.
    pub(super) look: Option<(Lod, Arc<Evaluation>)>,
}

pub(super) struct Preview {
    orders: Sender<Order>,
    made: Receiver<Made>,
    /// What was last sent to be made, its number, and when (Unix ms).
    asked: Option<(New, Wood)>,
    number: u64,
    at: u64,
    /// The number of the last one that came back, and what came of it.
    back: u64,
    doc: Option<Arc<Document>>,
    problem: Option<Problem>,
    engine: Option<Engine>,
    profiles: Option<ProfilesIn>,
    /// The pieces the engine has been given that may still be shown.
    given: BTreeMap<ModelRev, Arc<Document>>,
    /// Open while the settings change.
    gesture: Option<GestureId>,
    gestures: u64,
    shown: Option<Shown>,
    /// What it takes to cut.
    pub(super) costs: Costs,
    /// Create was pressed: it's opened as soon as it's made.
    wanted: bool,
}

impl Preview {
    pub(super) fn new(ctx: &egui::Context) -> Self {
        let (orders, inbox) = channel::<Order>();
        let (out, made) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut kept = Kept::default();
            while let Ok(mut order) = inbox.recv() {
                // Only the newest settings matter.
                while let Ok(later) = inbox.try_recv() {
                    order = later;
                }
                let piece = make(&order.new, order.wood, &mut kept);
                let number = order.number;
                if out.send(Made { number, piece }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            orders,
            made,
            asked: None,
            number: 0,
            at: 0,
            back: 0,
            doc: None,
            problem: None,
            engine: None,
            profiles: None,
            given: BTreeMap::new(),
            gesture: None,
            gestures: 0,
            shown: None,
            costs: Costs::default(),
            wanted: false,
        }
    }

    /// Keeps up with the settings: once a frame.
    pub(super) fn follow(
        &mut self,
        new: &New,
        wood: Wood,
        profiles: Option<ProfilesIn>,
        ctx: &egui::Context,
    ) {
        let now = io::now_ms();
        let same = |(n, w): &(New, Wood)| n == new && *w == wood;
        if !self.asked.as_ref().is_some_and(same) {
            // Another choice: it isn't the piece that Create was for.
            self.wanted &= self.asked.is_none();
            self.asked = Some((new.clone(), wood));
            self.number += 1;
            self.at = now;
            if self.gesture.is_none() {
                self.gestures += 1;
                self.gesture = Some(GestureId(self.gestures));
            }
            // (The maker only ends with this window.)
            let _ignored = self.orders.send(Order {
                number: self.number,
                new: new.clone(),
                wood,
            });
        }
        if self.profiles != profiles {
            self.profiles = profiles;
            if let (Some(e), Some(p)) = (&self.engine, profiles) {
                e.send(Msg::SetProfiles(p.into()));
            }
            // What there is was worked out for another wood.
            if let Some(s) = &mut self.shown {
                s.lod = Lod::Coarse;
            }
        }
        let back: Vec<Made> = self.made.try_iter().collect();
        for m in back {
            self.back = m.number;
            match m.piece {
                Ok(doc) => {
                    self.problem = None;
                    self.give(doc, ctx);
                }
                Err(e) => {
                    self.problem = Some(e);
                    self.wanted = false;
                }
            }
        }
        if let Some(g) = self.gesture {
            let quiet = now.saturating_sub(self.at);
            if quiet >= SETTLED {
                self.gesture = None;
                if let Some(e) = &self.engine {
                    e.send(Msg::GestureEnd(g));
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(SETTLED - quiet));
            }
        }
        self.look();
        let quiet = now.saturating_sub(self.at);
        if quiet <= PATIENCE && !self.settled() {
            ctx.request_repaint_after(Duration::from_millis(PATIENCE + 1 - quiet));
        }
    }

    /// Gives the engine a piece just made.
    fn give(&mut self, doc: Document, ctx: &egui::Context) {
        let doc = Arc::new(doc);
        let rev = if let Some(e) = &mut self.engine {
            e.open((*doc).clone(), self.gesture)
        } else {
            let e = Engine::start((*doc).clone(), ctx);
            if let Some(p) = self.profiles {
                e.send(Msg::SetProfiles(p.into()));
            }
            let rev = e.rev();
            self.engine = Some(e);
            // Its revs start over: whatever comes from it is newer.
            if let Some(s) = &mut self.shown {
                s.rev = ModelRev(0);
            }
            rev
        };
        self.given.insert(rev, Arc::clone(&doc));
        self.doc = Some(doc);
    }

    /// Takes in what the engine has worked out.
    fn look(&mut self) {
        let Some(engine) = &self.engine else {
            return;
        };
        for u in engine.poll() {
            match u {
                Update::Evaluated {
                    rev,
                    lod,
                    evaluation,
                } => {
                    let own = self.profiles.is_some_and(|p| evaluation.is_for(&p.into()));
                    let lod = if own { lod } else { Lod::Coarse };
                    let newer = |s: &Shown| (rev, lod) >= (s.rev, s.lod);
                    let Some(doc) = self.given.get(&rev) else {
                        continue;
                    };
                    if !self.shown.as_ref().is_none_or(newer) {
                        continue;
                    }
                    let piece = &doc.project.piece;
                    let outline = if piece.make.backlit {
                        ll_engine::scene::outline_shape(piece).map(|o| ll_mesh::triangulate(&o))
                    } else {
                        None
                    };
                    self.shown = Some(Shown {
                        rev,
                        lod,
                        doc: Arc::clone(doc),
                        evaluation,
                        outline,
                        number: LOOKS.fetch_add(1, Ordering::Relaxed),
                    });
                    // Nothing older is shown again.
                    self.given = self.given.split_off(&rev);
                }
                Update::Toast(why) => self.problem = Some(Problem::Wrong(why)),
                _ => {}
            }
        }
    }

    /// Why there's no piece as the settings are now.
    pub(super) fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// Whether it's a piece of `style` that's shown.
    pub(super) fn is_of(&self, style: Style) -> bool {
        let recipe = |s: &Shown| s.doc.project.recipe.clone();
        let made = self.shown.as_ref().and_then(recipe);
        made.is_some_and(|r| r.style == style.id())
    }

    /// Whether it's been at it for long enough to say so. (Once its piece is
    /// taken to be opened, nothing's asked of it.)
    pub(super) fn working(&self) -> bool {
        let for_ms = io::now_ms().saturating_sub(self.at);
        let busy = self.asked.is_some() && !self.settled();
        self.problem.is_none() && for_ms > PATIENCE && busy
    }

    /// Create: the piece is to be opened as soon as it's made.
    pub(super) fn want(&mut self) {
        match self.problem {
            Some(Problem::Missing(_)) => return,
            // Another try: perhaps the file is there now.
            Some(Problem::Wrong(_)) => self.asked = None,
            None => {}
        }
        self.wanted = true;
    }

    pub(super) fn wanted(&self) -> bool {
        self.wanted
    }

    /// The piece that's shown, and all that was worked out about it if
    /// that's the whole.
    pub(super) fn piece(&self) -> Option<(&Arc<Document>, Option<&Arc<Evaluation>>)> {
        let s = self.shown.as_ref()?;
        Some((&s.doc, (s.lod == Lod::Full).then_some(&s.evaluation)))
    }

    /// Whether the piece as the settings are now is shown whole.
    pub(super) fn settled(&self) -> bool {
        self.back == self.number
            && self
                .shown
                .as_ref()
                .zip(self.doc.as_ref())
                .is_some_and(|(s, d)| s.lod == Lod::Full && Arc::ptr_eq(&s.doc, d))
    }

    /// The piece the settings make, and the engine that's working it out,
    /// once Create was pressed and it's made.
    pub(super) fn take(&mut self) -> Option<(Document, Worked)> {
        let made = self.back == self.number && self.asked.is_some();
        if !self.wanted || !made || self.problem.is_some() {
            return None;
        }
        let doc = self.doc.take()?;
        let engine = self.engine.take()?;
        let look = self
            .shown
            .as_ref()
            .filter(|s| Arc::ptr_eq(&s.doc, &doc))
            .map(|s| (s.lod, Arc::clone(&s.evaluation)));
        // Should the open piece be kept after all, this one's made again.
        (self.wanted, self.asked, self.gesture) = (false, None, None);
        self.given.clear();
        Some(((*doc).clone(), Worked { engine, look }))
    }

    /// Paints the piece in `rect`: each layer in its colour from `tones`.
    /// False while there's nothing to see.
    pub(super) fn show(
        &self,
        ui: &egui::Ui,
        (gpu, rs): (&mut Gpu, Option<&eframe::egui_wgpu::RenderState>),
        (rect, ground): (Rect, Color32),
        tones: &[[f32; 3]],
        (thickness, grain_along_x): (i32, bool),
    ) -> bool {
        let Some(s) = &self.shown else {
            return false;
        };
        let piece: &Piece = &s.doc.project.piece;
        let none = Mesh2D {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        let layers = s
            .evaluation
            .layers
            .iter()
            .map(|l| l.mesh.as_ref().map_or(&none, Up::mesh));
        let meshes: Vec<&Mesh2D> = core::iter::once(s.outline.as_ref().unwrap_or(&none))
            .chain(layers)
            .collect();
        let (w, h) = piece.outline.size();
        #[expect(clippy::cast_precision_loss, reason = "a piece's size, in µm")]
        let across = |v: i32| v.max(1) as f32;
        // As its style's picture has it (pictures.rs), which this takes the
        // place of.
        let side = rect.width().min(rect.height());
        let scale = side * 0.88 / across(w.max(h));
        let grains = front::any_grain(piece.layers.len());
        let front = Front {
            outline: 0,
            back: 1,
            tones,
            grains: &grains,
        };
        let at = (rect.center() - Vec2::splat(side * 0.015) - rect.min).into();
        let picture = Picture {
            rect,
            ground,
            items: front.items(piece.make.backlit, at, |_| true),
            scale,
            pitch: front::pitch(piece, thickness, scale),
            small: true,
        };
        let whose = Whose::Made(s.number);
        gpu.show(ui, rs, (whose, &meshes), picture, grain_along_x);
        true
    }
}
