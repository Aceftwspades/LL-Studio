//! The piece a window makes, live (UI_DESIGN §4.2): made from the window's
//! settings on a thread of its own, worked out by an engine of its own and
//! drawn as the Stack view draws a piece. The window's button hands that
//! engine to the editor with the piece, so nothing's worked out twice and
//! it's there at once.

use super::Style;
use super::canvas::{Gpu, Picture, Whose, linear};
use super::cost::{Costs, Job, Takes};
use super::front::{self, Front};
use super::pictures::in_a_few_words;
use super::wood::sheet_words;
use crate::controls::{Controls, Primary, Tip, Tone};
use crate::engine::Engine;
use crate::io;
use crate::theme::{self, colors};
use eframe::egui;
use egui::{Color32, Label, Pos2, Rect, RichText, Sense, Spinner, Ui, Vec2, vec2};
use ll_engine::coordinator::{Msg, Update};
use ll_engine::document::GestureId;
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluation, ProfilesIn};
use ll_mesh::Mesh2D;
use ll_model::ids::ModelRev;
use ll_model::project::{Document, Piece};
use ll_model::words::capital;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// With nothing changed for this long (ms), the whole of the piece is
/// worked out: until then there are only coarse looks at it.
const SETTLED: u64 = 250;
/// It takes this long (ms) before it's worth saying that it does.
const PATIENCE: u64 = 400;

/// What a window makes its piece from.
pub(super) trait Settings: Clone + PartialEq + Send + 'static {
    /// What was read or worked out for the last piece, for the next one to
    /// use again: that takes longer than everything else about it.
    type Kept: Default;
    /// What comes of it beside the piece.
    type Also: Send;

    /// The piece and what else comes of it, or why there's none.
    fn make(&self, kept: &mut Self::Kept) -> Result<(Document, Self::Also), Problem>;
}

/// Why there's no piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Problem {
    /// There's something to choose first.
    Missing(&'static str),
    Wrong(String),
}

impl From<String> for Problem {
    fn from(e: String) -> Self {
        Self::Wrong(e)
    }
}

/// A file as it was at that time.
pub(super) type Stamp = (String, u64);

pub(super) fn stamp(path: &str) -> Stamp {
    (path.to_owned(), io::modified_ms(Path::new(path)))
}

/// What `slot` holds for `key`, worked out now if it's something else's.
pub(super) fn kept<K: PartialEq, T>(
    slot: &mut Option<(K, T)>,
    key: K,
    work_out: impl FnOnce() -> Result<T, String>,
) -> Result<&T, String> {
    if slot.as_ref().is_none_or(|(k, _)| *k != key) {
        *slot = Some((key, work_out()?));
    }
    slot.as_ref()
        .map(|(_, v)| v)
        .ok_or_else(|| "It couldn't be kept.".to_owned())
}

/// Settings to make a piece from: the how-manieth.
struct Order<S> {
    number: u64,
    of: S,
}

/// The piece they made, or why they can't.
struct Made<A> {
    number: u64,
    piece: Result<(Document, A), Problem>,
}

/// Makes what `inbox` asks for, one at a time, until nobody asks any more.
fn makes<S: Settings>(
    inbox: &Receiver<Order<S>>,
    out: &Sender<Made<S::Also>>,
    ctx: &egui::Context,
) {
    let mut kept = S::Kept::default();
    while let Ok(mut order) = inbox.recv() {
        // Only the newest settings matter.
        while let Ok(later) = inbox.try_recv() {
            order = later;
        }
        let made = catch_unwind(AssertUnwindSafe(|| order.of.make(&mut kept)));
        let piece = made.unwrap_or_else(|_| {
            kept = S::Kept::default();
            let words = "LL Studio stumbled over making this. Other settings may do.";
            Err(Problem::Wrong(words.to_owned()))
        });
        let number = order.number;
        if out.send(Made { number, piece }).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// A piece as it was made.
pub(super) struct Fresh<A> {
    pub(super) doc: Document,
    pub(super) also: A,
}

/// The piece that's shown, and all that was worked out about it if that's
/// the whole.
type Seen<'a, A> = (&'a Fresh<A>, Option<&'a Arc<Evaluation>>);

/// A piece worked out far enough to see.
struct Shown<A> {
    rev: ModelRev,
    lod: Lod,
    of: Arc<Fresh<A>>,
    evaluation: Arc<Evaluation>,
    /// Its outline, for the light behind a backlit one.
    outline: Option<Mesh2D>,
    /// Which look this is, of all there have been: what's drawn of it is
    /// told apart by that.
    number: u64,
}

static LOOKS: AtomicU64 = AtomicU64::new(1);

/// Where a piece `across` µm at its widest is in `rect`: its middle, and how
/// many points there are to a µm. (As its style's picture has it
/// (pictures.rs), which this takes the place of.)
pub(super) fn placed(rect: Rect, across: i32) -> (Pos2, f32) {
    #[expect(clippy::cast_precision_loss, reason = "a piece's size, in µm")]
    let across = across.max(1) as f32;
    let side = rect.width().min(rect.height());
    let middle = rect.center() - Vec2::splat(side * 0.015);
    (middle, side * 0.88 / across)
}

/// An engine that has its piece worked out, or is at it.
pub(super) struct Worked {
    pub(super) engine: Engine,
    /// What there's to see of the piece so far.
    pub(super) look: Option<(Lod, Arc<Evaluation>)>,
}

pub(super) struct Preview<S: Settings> {
    orders: Sender<Order<S>>,
    made: Receiver<Made<S::Also>>,
    /// What was last sent to be made, its number, and when (Unix ms).
    asked: Option<S>,
    number: u64,
    at: u64,
    /// The number of the last one that came back, and what came of it.
    back: u64,
    fresh: Option<Arc<Fresh<S::Also>>>,
    problem: Option<Problem>,
    engine: Option<Engine>,
    profiles: Option<ProfilesIn>,
    /// The pieces the engine has been given that may still be shown.
    given: BTreeMap<ModelRev, Arc<Fresh<S::Also>>>,
    /// Open while the settings change.
    gesture: Option<GestureId>,
    gestures: u64,
    shown: Option<Shown<S::Also>>,
    /// What it takes to cut.
    costs: Costs,
    /// The button was pressed: it's opened as soon as it's made.
    wanted: bool,
}

impl<S: Settings> Preview<S> {
    pub(super) fn new(ctx: &egui::Context) -> Self {
        let (orders, inbox) = channel::<Order<S>>();
        let (out, made) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || makes(&inbox, &out, &ctx));
        Self {
            orders,
            made,
            asked: None,
            number: 0,
            at: 0,
            back: 0,
            fresh: None,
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
    pub(super) fn follow(&mut self, of: S, profiles: Option<ProfilesIn>, ctx: &egui::Context) {
        let now = io::now_ms();
        if self.asked.as_ref() != Some(&of) {
            // Another choice: it isn't the piece that the button was for.
            self.wanted &= self.asked.is_none();
            self.asked = Some(of.clone());
            self.number += 1;
            self.at = now;
            if self.gesture.is_none() {
                self.gestures += 1;
                self.gesture = Some(GestureId(self.gestures));
            }
            // (The maker only ends with this window.)
            let number = self.number;
            let _ignored = self.orders.send(Order { number, of });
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
        let back: Vec<Made<S::Also>> = self.made.try_iter().collect();
        for m in back {
            self.back = m.number;
            match m.piece {
                Ok((doc, also)) => {
                    self.problem = None;
                    self.give(Arc::new(Fresh { doc, also }), ctx);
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
    fn give(&mut self, of: Arc<Fresh<S::Also>>, ctx: &egui::Context) {
        let rev = if let Some(e) = &mut self.engine {
            e.open(of.doc.clone(), self.gesture)
        } else {
            let e = Engine::start(of.doc.clone(), ctx);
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
        self.given.insert(rev, Arc::clone(&of));
        self.fresh = Some(of);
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
                    let newer = |s: &Shown<S::Also>| (rev, lod) >= (s.rev, s.lod);
                    let Some(of) = self.given.get(&rev) else {
                        continue;
                    };
                    if !self.shown.as_ref().is_none_or(newer) {
                        continue;
                    }
                    let piece = &of.doc.project.piece;
                    let outline = if piece.make.backlit {
                        ll_engine::scene::outline_shape(piece).map(|o| ll_mesh::triangulate(&o))
                    } else {
                        None
                    };
                    self.shown = Some(Shown {
                        rev,
                        lod,
                        of: Arc::clone(of),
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
        let recipe = |s: &Shown<S::Also>| s.of.doc.project.recipe.clone();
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

    /// The newest one that's made.
    pub(super) fn newest(&self) -> Option<&Fresh<S::Also>> {
        self.fresh.as_deref()
    }

    /// The piece is to be opened as soon as it's made.
    pub(super) fn want(&mut self) {
        match self.problem {
            Some(Problem::Missing(_)) => return,
            // Another try: perhaps the file is there now.
            Some(Problem::Wrong(_)) => self.asked = None,
            None => {}
        }
        self.wanted = true;
    }

    /// What's there to see so far.
    pub(super) fn piece(&self) -> Option<Seen<'_, S::Also>> {
        let s = self.shown.as_ref()?;
        Some((&s.of, (s.lod == Lod::Full).then_some(&s.evaluation)))
    }

    /// Whether the piece as the settings are now is shown whole.
    pub(super) fn settled(&self) -> bool {
        self.back == self.number
            && self
                .shown
                .as_ref()
                .zip(self.fresh.as_ref())
                .is_some_and(|(s, f)| s.lod == Lod::Full && Arc::ptr_eq(&s.of, f))
    }

    /// The piece the settings make, and the engine that's working it out,
    /// once the button was pressed and it's made.
    pub(super) fn take(&mut self) -> Option<(Arc<Fresh<S::Also>>, Worked)> {
        let made = self.back == self.number && self.asked.is_some();
        if !self.wanted || !made || self.problem.is_some() {
            return None;
        }
        let fresh = self.fresh.take()?;
        let engine = self.engine.take()?;
        let look = self
            .shown
            .as_ref()
            .filter(|s| Arc::ptr_eq(&s.of, &fresh))
            .map(|s| (s.lod, Arc::clone(&s.evaluation)));
        // Should the open piece be kept after all, this one's made again.
        (self.wanted, self.asked, self.gesture) = (false, None, None);
        self.given.clear();
        Some((fresh, Worked { engine, look }))
    }

    /// What the piece that's shown is, and what it takes to make: "5 layers,
    /// 260 mm · 5 sheets, about 1 h 10 min to cut".
    pub(super) fn facts(&mut self, ui: &mut Ui, job: Option<Job>) {
        let Some((of, whole)) = self.piece() else {
            // As much room as it will take.
            ui.label(theme::small(" ", ui));
            return;
        };
        let (piece, whole) = (Arc::clone(&of.doc.project.piece), whole.map(Arc::clone));
        let mut words = in_a_few_words(&piece);
        let sheet = job.as_ref().map(|j| j.stock);
        let takes = whole
            .zip(job)
            .and_then(|(e, job)| self.costs.of(ui.ctx(), &piece, &e, job));
        if let Some(Takes::Cut(cost)) = takes {
            words.push_str(" · ");
            words.push_str(&cost.words());
        }
        ui.add(Label::new(theme::small(words, ui)).wrap());
        if let (Some(Takes::TooBig), Some(sheet)) = (takes, sheet) {
            let sheet = sheet_words(sheet);
            ui.notice(
                Tone::Warning,
                format!("It doesn't fit {sheet} sheets. Make it smaller, or set your sheets' size under Design."),
            );
        }
    }

    /// The window's button, by its name and what it says on hover; beside it
    /// that it's being made (`busy`), what stands in its way, or else
    /// `about`.
    pub(super) fn foot(&mut self, ui: &mut Ui, button: (&str, &str), busy: &str, about: &str) {
        let missing = matches!(self.problem, Some(Problem::Missing(_)));
        let make = ui.add_enabled(!missing && !self.wanted, Primary(button.0));
        if make.tip(button.1).clicked() {
            self.want();
        }
        let c = colors(ui);
        match &self.problem {
            _ if self.wanted => {
                ui.spinner();
                ui.label(busy);
            }
            Some(Problem::Missing(words)) => {
                ui.add(Label::new(theme::small(*words, ui)).wrap());
            }
            Some(Problem::Wrong(words)) => {
                let (at, _) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
                Tone::Error.icon().paint(ui.painter(), at, c.error);
                let words = RichText::new(capital(words)).color(c.error);
                ui.add(Label::new(words).wrap());
            }
            None => {
                ui.add(Label::new(theme::small(about, ui)).wrap());
            }
        }
    }

    /// A wheel in the corner of `rect`, once it has been at it for a while.
    pub(super) fn wheel(&self, ui: &mut Ui, rect: Rect) {
        if self.working() {
            let at = rect.right_top() + vec2(-20.0, 20.0);
            let at = Rect::from_center_size(at, Vec2::splat(18.0));
            ui.put(at, Spinner::new().size(18.0)).tip("Working it out");
        }
    }

    /// Paints the piece in `rect`: each layer in its colour from `tones`, and
    /// the layer `out` brought out. False while there's nothing to see.
    pub(super) fn show(
        &self,
        ui: &egui::Ui,
        (gpu, rs): (&mut Gpu, Option<&eframe::egui_wgpu::RenderState>),
        (rect, ground): (Rect, Color32),
        tones: &[[f32; 3]],
        (thickness, grain_along_x): (i32, bool),
        out: Option<usize>,
    ) -> bool {
        let Some(s) = &self.shown else {
            return false;
        };
        let piece: &Piece = &s.of.doc.project.piece;
        let none = Mesh2D {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        let meshes: Vec<&Mesh2D> = core::iter::once(s.outline.as_ref().unwrap_or(&none))
            .chain(front::faces(&s.evaluation))
            .collect();
        let (w, h) = piece.outline.size();
        let (middle, scale) = placed(rect, w.max(h));
        let grains = front::any_grain(piece.layers.len());
        let front = Front {
            outline: 0,
            back: 1,
            burnt: 1 + s.evaluation.layers.len(),
            tones,
            grains: &grains,
        };
        let at = (middle - rect.min).into();
        let mut items = front.items(piece.make.backlit, at, |_| true);
        if let Some(i) = out {
            let its = [front.back + i, front.burnt + i];
            front::bring_out(&mut items, its, linear(colors(ui).accent[0]));
        }
        let picture = Picture {
            rect,
            ground,
            items,
            scale,
            pitch: front::pitch(piece, thickness, scale),
            small: true,
        };
        let whose = Whose::Made(s.number);
        gpu.show(ui, rs, (whose, &meshes), picture, grain_along_x);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_once_until_it_changes() {
        let mut slot = None;
        let mut reads = 0;
        for at in [1_u64, 1, 1, 2, 2] {
            let v = kept(&mut slot, at, || {
                reads += 1;
                Ok(at * 10)
            });
            assert_eq!(v, Ok(&(at * 10)));
        }
        assert_eq!(reads, 2);
        // One that can't be read isn't kept for the last one.
        assert!(kept(&mut slot, 3, || Err("gone".to_owned())).is_err());
        assert_eq!(kept(&mut slot, 2, || Err("gone".to_owned())), Ok(&20));
    }

    /// A piece of so many layers; there's no making one of none.
    impl Settings for u32 {
        type Kept = ();
        type Also = Self;

        fn make(&self, (): &mut ()) -> Result<(Document, Self), Problem> {
            assert!(*self > 0, "no layers");
            let doc = super::super::new_document(
                *self,
                160,
                Style::Lace,
                false,
                ll_gen::recipe::Wood::PLY,
            );
            Ok((doc, *self))
        }
    }

    fn until(p: &mut Preview<u32>, of: u32, ok: impl Fn(&Preview<u32>) -> bool) {
        for _ in 0..3_000 {
            p.follow(of, None, &egui::Context::default());
            if ok(p) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("it never happened");
    }

    /// Settings that the maker stumbles over are told of, and the next ones
    /// are made as ever.
    #[test]
    fn a_maker_that_stumbles_gets_up_again() {
        let mut p = Preview::new(&egui::Context::default());
        p.want();
        until(&mut p, 0, |p| p.problem().is_some());
        assert!(matches!(p.problem(), Some(Problem::Wrong(_))));
        assert!(p.take().is_none(), "there's nothing to open");
        until(&mut p, 3, |p| p.newest().is_some_and(|of| of.also == 3));
        assert!(p.problem().is_none());
        p.want();
        let (of, _) = p.take().unwrap();
        assert_eq!(of.doc.project.piece.layers.len(), 3);
    }
}
