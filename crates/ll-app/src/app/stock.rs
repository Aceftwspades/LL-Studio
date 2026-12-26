//! The woods the piece in the window is cut from, and its stain
//! ([`Stock`]), as its project has them. New pieces and Home's tools go by
//! the usual wood: the one that was chosen last.

use super::cost::Job;
use super::{App, Screen, Style, stain_for};
use ll_engine::coordinator::Msg;
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluation, Profiles, ProfilesIn};
use ll_engine::stock::{Board, Stock, here, layer_words, walls};
use ll_export::time::Motion;
use ll_gen::family::Grain;
use ll_gen::recipe::Wood;
use ll_model::edit::Edit;
use ll_model::ids::LayerId;
use ll_model::profiles::{Controller, MaterialProfile};
use ll_model::project::{JobSetup, Piece, Project};
use ll_model::recipe::Recipe;

/// What a wood looks like, as light.
pub(super) fn tone(m: &MaterialProfile) -> [f32; 3] {
    ll_render::wood_tone(&format!("{} {}", m.id, m.name))
}

/// What each layer of `stock` looks like, as light: its wood, stained.
pub(super) fn tones(stock: &Stock) -> Vec<[f32; 3]> {
    let layers = stock.of_layer().iter().zip(stock.strengths());
    layers
        .map(|(k, s)| ll_render::stained(tone(&stock.woods()[*k]), s))
        .collect()
}

/// The stain plan that comes with what `recipe` makes.
fn comes_with(recipe: Option<&Recipe>) -> Option<&'static str> {
    stain_for(Style::from_id(&recipe?.style)?)
}

/// The setup of a project that doesn't say what it's cut from (a piece just
/// made, a sample, a file from before that was kept): cut from `usual`, and
/// stained as its style comes. `None` for one that does say.
pub(super) fn set_up(project: &Project, usual: &MaterialProfile) -> Option<JobSetup> {
    let now = &*project.setup;
    let comes = || comes_with(project.recipe.as_deref()).map(str::to_owned);
    now.wood.is_none().then(|| JobSetup {
        machine: usual.machine.clone(),
        wood: Some(usual.id.clone()),
        stain: now.stain.clone().or_else(comes),
        ..now.clone()
    })
}

impl App {
    /// The usual wood.
    pub(super) fn usual(&self) -> Option<&MaterialProfile> {
        self.profiles.as_ref()?.material(&self.material)
    }

    /// The board as it lies on the bed.
    pub(super) fn board(&self) -> Board {
        Board {
            thickness: self.thickness(),
            along_x: !self.shell.grain_y,
        }
    }

    /// What the usual wood asks of a piece.
    pub(super) fn usual_limits(&self) -> Option<ProfilesIn> {
        Some(self.board().of(self.usual()?))
    }

    /// The walls and gaps for something new.
    pub(super) fn usual_walls(&self) -> Wood {
        self.usual_limits().map_or(Wood::PLY, |p| walls(&p))
    }

    /// The same, as a pattern that minds the grain takes it.
    pub(super) fn usual_grain(&self) -> Grain {
        self.usual_limits().map_or(Grain::PLY, |p| Grain {
            min_width: p.min_width,
            milli: p.grain_milli,
            along_x: p.grain_along_x,
        })
    }

    /// A new piece of `n` layers, stained by the plan called `stain`.
    pub(super) fn usual_stock(&self, n: usize, stain: Option<&str>) -> Option<Stock> {
        let layers = std::iter::repeat_n(None, n);
        Some(Stock::new(self.usual()?, layers).stained(stain))
    }

    /// What a piece of the usual wood takes to cut depends on that.
    pub(super) fn usual_job(&self) -> Option<Job> {
        let s = self.usual_stock(0, None)?;
        Some(Job {
            stock: self.sheet(),
            copies: 1,
            woods: s.for_export(),
            software: self.software,
            cuts: s.cuts(),
            motion: self.motion(),
        })
    }

    /// The wood at hand, by its id: the open piece's own in the editor, the
    /// usual one elsewhere.
    pub(super) fn wood_at_hand(&self) -> String {
        let piece = self.stock().filter(|_| self.screen == Screen::Editor);
        piece.map_or_else(|| self.material.clone(), |s| s.own().id.clone())
    }

    /// What `piece` is cut from as `setup` has it.
    fn stock_with(&self, setup: &JobSetup, piece: &Piece) -> Option<Stock> {
        let (all, usual) = (self.profiles.as_ref()?, self.usual()?);
        Some(Stock::of(all, usual, setup, piece))
    }

    /// What the piece as it's shown is cut from.
    pub(super) fn stock(&self) -> Option<Stock> {
        let p = &self.doc.project;
        self.stock_with(&p.setup, &p.piece)
    }

    /// The same, with every change made to it so far.
    pub(super) fn newest_stock(&self) -> Option<Stock> {
        let p = self.newest();
        self.stock_with(&p.setup, &p.piece)
    }

    /// What `piece`, made from `recipe`, is cut from once it's in this one's
    /// place.
    pub(super) fn stock_after(&self, piece: &Piece, recipe: Option<&Recipe>) -> Option<Stock> {
        let now = self.newest();
        let setup = JobSetup {
            stock_by_layer: now.stock_for(piece),
            stain: self.stain_after(recipe),
            ..(*now.setup).clone()
        };
        self.stock_with(&setup, piece)
    }

    /// The piece `recipe` makes, every layer for the wood it's to be cut
    /// from.
    pub(super) fn piece_of(&self, recipe: &Recipe) -> Option<Piece> {
        let make = |wood| ll_gen::style::make(recipe, wood);
        let piece = make(self.walls())?;
        let Some((stock, own)) = self
            .stock_after(&piece, Some(recipe))
            .zip(self.own_limits())
        else {
            return Some(piece);
        };
        let in_step = Style::from_id(&recipe.style).is_some_and(Style::in_step);
        Some(stock.made(own, piece, in_step, make))
    }

    /// The stain plan the piece has once it's made from `recipe`. One that
    /// came with its style goes with it; one that was chosen stays.
    pub(super) fn stain_after(&self, recipe: Option<&Recipe>) -> Option<String> {
        let now = self.newest();
        let has = now.setup.stain.as_deref();
        let next = if has == comes_with(now.recipe.as_deref()) {
            comes_with(recipe)
        } else {
            has
        };
        next.map(str::to_owned)
    }

    /// What the piece's own wood asks for.
    fn own_limits(&self) -> Option<ProfilesIn> {
        Some(self.board().of(self.newest_stock()?.own()))
    }

    /// What the piece's layers are worked out and checked for: each for the
    /// wood it's cut from.
    pub(super) fn limits(&self) -> Option<Profiles> {
        let (stock, own) = (self.newest_stock()?, self.own_limits()?);
        Some(stock.profiles(own, &self.newest().piece))
    }

    /// The walls and gaps the piece's own wood asks of a pattern.
    pub(super) fn walls(&self) -> Wood {
        self.own_limits().map_or(Wood::PLY, |p| walls(&p))
    }

    /// How the laser moves, for the times.
    pub(super) fn motion(&self) -> Motion {
        self.laser().map_or_else(
            || Motion::for_controller(Controller::Grbl),
            Motion::for_machine,
        )
    }

    /// Tells the engine what the layers are to be worked out for, unless it
    /// knows: another wood was chosen, measured or brought back by Undo, or
    /// the board is thicker.
    pub(super) fn tell_the_engine(&mut self) {
        let now = self.limits();
        if now == self.told {
            return;
        }
        self.told.clone_from(&now);
        if let Some(p) = now {
            self.engine.send(Msg::SetProfiles(p));
        }
        self.through = None;
        if let Some((rev, lod, e)) = self.eval.take() {
            self.eval = Some((rev, self.counts_as(lod, &e), e));
        }
    }

    /// How much `e` is worth: what was worked out for another wood, or for
    /// a thinner board, is only good for a look.
    pub(super) fn counts_as(&self, lod: Lod, e: &Evaluation) -> Lod {
        if self.told.as_ref().is_some_and(|p| e.is_for(p)) {
            lod
        } else {
            Lod::Coarse
        }
    }

    /// The woods the project names that there are no settings for on this
    /// laser, a sentence for each; and the edits that settle for what it's
    /// worked out for instead.
    pub(super) fn missing_woods(&self) -> (Vec<String>, Vec<Edit>) {
        let setup = &self.doc.project.setup;
        let (Some(all), Some(usual), Some(stock)) = (&self.profiles, self.usual(), self.stock())
        else {
            return (Vec::new(), Vec::new());
        };
        let missing = |id: &String| here(all, id, &usual.machine).is_none();
        let own = stock.own();
        let say = |what: String, id: &String| {
            let name = all.material(id).map_or(id, |m| &m.name);
            format!(
                "{what} made for {name}, and there are no settings for that on your laser. It's worked out for {} instead.",
                own.name
            )
        };
        let (mut words, mut edits) = (Vec::new(), Vec::new());
        if let Some(id) = setup.wood.as_ref().filter(|id| missing(id)) {
            words.push(say("This piece was".to_owned(), id));
            edits.push(Edit::SetWood(own.id.clone()));
        }
        let gone = |id: &LayerId| setup.stock_by_layer.get(id).filter(|w| missing(w));
        let layers = &self.doc.project.piece.layers;
        for (i, l) in layers.iter().enumerate() {
            let Some(id) = gone(&l.id) else {
                continue;
            };
            edits.push(Edit::SetStock {
                layer: l.id,
                stock: None,
            });
            // Said once for all the layers of it.
            let same = |l: &std::sync::Arc<ll_model::project::Layer>| gone(&l.id) == Some(id);
            if layers.iter().position(same) == Some(i) {
                let of_it = layers.iter().enumerate().filter(|(_, l)| same(l));
                let these: Vec<usize> = of_it.map(|(i, _)| i).collect();
                let was = if these.len() == 1 { "was" } else { "were" };
                words.push(say(format!("{} {was}", layer_words(these)), id));
            }
        }
        (words, edits)
    }
}

#[cfg(test)]
mod tests {
    use super::super::document::Opening;
    use super::super::testing::{
        Window, at, click, new_piece, piece_window, save_as, small, type_in, until, window,
    };
    use super::super::{DEFAULT_MATERIAL, View, Workspace, um};
    use super::*;
    use crate::io::{self, Sources};
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    use ll_engine::document::Change;
    use ll_model::issue::Severity;
    use ll_model::project::{ParamKey, ParamValue};
    use std::path::Path;
    use std::sync::Arc;

    const PLY: &str = DEFAULT_MATERIAL;
    const WALNUT: &str = "walnut-3mm-20w";
    const LASER: &str = "atomstack-a20-pro";

    fn wood(id: &str) -> Edit {
        Edit::SetWood(id.to_owned())
    }

    /// Layer `n` from the back, cut from `id` or the piece's wood again.
    fn layer_wood(n: u32, id: Option<&str>) -> Edit {
        Edit::SetStock {
            layer: LayerId::new(n),
            stock: id.map(str::to_owned),
        }
    }

    /// Waits for the checks of the piece as it is, and says how thick the
    /// walls of each layer had to be for them.
    fn checked(h: &mut Window) -> Vec<i32> {
        until(h, "checked", |a| {
            let e = a.eval.as_ref();
            e.is_some_and(|e| (e.0, e.1) == (a.now.rev(), Lod::Full))
        });
        let e = &h.state().eval.as_ref().unwrap().2;
        e.layers.iter().map(|l| l.setup.min_width).collect()
    }

    /// The woods of the piece, and which each layer is.
    fn woods(h: &Window) -> (Vec<String>, Vec<usize>) {
        let s = h.state().newest_stock().unwrap();
        let ids = s.woods().iter().map(|m| m.id.clone()).collect();
        (ids, s.of_layer().to_vec())
    }

    fn one(id: &str) -> (Vec<String>, Vec<usize>) {
        (vec![id.to_owned()], vec![0; 3])
    }

    fn walnut_front() -> (Vec<String>, Vec<usize>) {
        (vec![PLY.to_owned(), WALNUT.to_owned()], vec![0, 0, 1])
    }

    /// How many errors and notes there are on each layer.
    fn notes(h: &Window) -> Vec<usize> {
        let e = &h.state().eval.as_ref().unwrap().2;
        let mut on = vec![0; e.layers.len()];
        for i in &e.issues {
            if i.finding.code.severity() != Severity::Info {
                on[i.index] += 1;
            }
        }
        on
    }

    /// How thick the walls of each layer are drawn.
    fn drawn(h: &Window) -> Vec<i32> {
        let wall = ParamKey("wall".to_owned());
        let layers = h.state().newest().piece.layers.iter();
        let of = |l: &Arc<ll_model::project::Layer>| match l.bands[0].params.get(&wall) {
            Some(ParamValue::Len(w)) => w.get(),
            _ => 0,
        };
        layers.map(of).collect()
    }

    /// Everything the last export wrote with `ending`, by its name.
    fn files(h: &Window, ending: &str) -> Vec<(String, String)> {
        let folder = Path::new(&h.state().export_dir).join(h.state().title());
        let mut all: Vec<(String, String)> = (h.state().last_export.iter())
            .map(|f| {
                let name = f.0.replace(".svg", ending);
                let text = io::read_bytes(&folder.join(&name).display().to_string());
                (name, String::from_utf8(text.unwrap()).unwrap())
            })
            .collect();
        all.sort();
        all
    }

    /// A piece made for walnut is worked out for walnut when it's opened
    /// again, whatever was chosen for another piece since.
    #[test]
    fn a_piece_keeps_its_wood() {
        let mut h = window();
        new_piece(&mut h, "Dark");
        assert_eq!(checked(&mut h), [2_000; 3]);
        h.state_mut().send_edit(wood(WALNUT));
        // What was worked out for ply is only good for a look now.
        let e = h.state().eval.as_ref().unwrap();
        assert_eq!(e.1, Lod::Coarse);
        assert_eq!(checked(&mut h), [2_200; 3]);
        save_as(&mut h, "Dark");
        let path = at(&h, "Dark");
        click(&mut h, "Home");
        assert_eq!(h.state().usual().unwrap().id, PLY);
        h.state_mut().open_file(&path);
        assert_eq!(checked(&mut h), [2_200; 3]);
        assert_eq!(woods(&h), one(WALNUT));
        assert!(!h.state().unsaved(), "just as its file has it");
        // What's new still starts in the usual one.
        assert_eq!(h.state().usual().unwrap().id, PLY);
        new_piece(&mut h, "Light");
        assert_eq!(checked(&mut h), [2_000; 3]);
        assert_eq!(woods(&h), one(PLY));
    }

    /// A file from before pieces had a wood is one of the usual wood, and
    /// that's nothing to save.
    #[test]
    fn an_old_file_is_of_the_usual_wood() {
        let mut h = window();
        let there = io::project_path(Path::new(&io::default_export_dir()), "Lotus");
        io::save_project(&there, None, &small(), &Sources::new()).unwrap();
        h.state_mut().use_wood(WALNUT.to_owned());
        h.state_mut().open_file(&there);
        assert_eq!(checked(&mut h), [2_200; 3]);
        assert!(!h.state().unsaved());
        assert_eq!(h.state().doc.project.setup.machine, LASER);
        // It has one of its own from now on.
        h.state_mut().use_wood(PLY.to_owned());
        assert_eq!(checked(&mut h), [2_200; 3]);
    }

    #[test]
    fn undo_brings_back_the_wood_and_its_checks() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        checked(&mut h);
        assert!(h.query_by_label("No errors or notes").is_some());
        h.state_mut().send_edit(wood(WALNUT));
        assert_eq!(checked(&mut h), [2_200; 3]);
        assert!(h.query_by_label("No errors or notes").is_none());
        h.state_mut().change(Change::Undo);
        assert_eq!(checked(&mut h), [2_000; 3]);
        assert!(h.query_by_label("No errors or notes").is_some());
        h.state_mut().change(Change::Redo);
        assert_eq!(checked(&mut h), [2_200; 3]);
    }

    /// A walnut front on ply: it alone is checked for walnut, and gets the
    /// walls that asks for. The ply is left as it is.
    #[test]
    fn a_layer_has_a_wood_of_its_own() {
        let mut h = piece_window(Recipe::new("lace", 3, um(160_000)));
        assert_eq!(checked(&mut h), [2_000; 3]);
        assert_eq!(drawn(&h), [2_500; 3]);
        // The front is the layer that's selected.
        let list = h.get_all_by_role_and_label(egui::Role::ComboBox, "Wood");
        list.last().unwrap().click();
        h.run_steps(3);
        click(&mut h, "Walnut 3 mm");
        assert_eq!(woods(&h), walnut_front());
        assert_eq!(checked(&mut h), [2_000, 2_000, 2_200]);
        assert!(h.query_by_label("Layer 3: Walnut 3 mm").is_some());
        assert_eq!(h.state().usual().unwrap().id, PLY);
        let thin = notes(&h);
        assert!(thin[2] > 0 && thin[..2] == [0; 2], "{thin:?}");
        // One button puts that right, for this layer alone.
        click(&mut h, "Thicken its walls to 3.5 mm");
        assert_eq!(drawn(&h), [2_500, 2_500, 3_500]);
        checked(&mut h);
        assert_eq!(notes(&h), [0; 3]);
        assert!(h.query_by_label_contains("Thicken").is_none());
        // Made again at another size, it's drawn for walnut from the start.
        type_in(&mut h, "Size", "200");
        assert_eq!(woods(&h), walnut_front());
        assert_eq!(drawn(&h), [2_500, 2_500, 3_500]);
        // And back, in one step.
        click(&mut h, "Put back its wood");
        assert_eq!(woods(&h), one(PLY));
        assert_eq!(checked(&mut h), [2_000; 3]);
        h.state_mut().change(Change::Undo);
        h.run_steps(2);
        assert_eq!(woods(&h), walnut_front());
    }

    /// A rose window is one figure on all its layers: with a front of
    /// walnut, all of them get walls that suit it.
    #[test]
    fn a_figure_for_the_whole_piece_keeps_one_wall() {
        let mut h = piece_window(Recipe::new("tracery", 3, um(200_000)));
        assert_eq!(checked(&mut h), [2_000; 3]);
        h.state_mut().send_edit(layer_wood(3, Some(WALNUT)));
        assert_eq!(checked(&mut h), [2_000, 2_000, 2_200]);
        let made = h.state().doc.project.piece.layers.clone();
        assert_eq!(drawn(&h)[1..], [2_500; 2]);
        click(&mut h, "Thicken walls to suit its woods");
        checked(&mut h);
        assert_eq!(drawn(&h)[1..], [3_500; 2]);
        assert_eq!(notes(&h), [0; 3]);
        assert!(h.query_by_label_contains("Thicken").is_none());
        // Made again, it's the same.
        type_in(&mut h, "Size", "220");
        assert_eq!(drawn(&h)[1..], [3_500; 2]);
        // And the plain layer at the back never changed.
        assert_eq!(h.state().doc.project.piece.layers[0], made[0]);
    }

    /// Each wood's sheets have a name, a speed and settings of their own.
    #[test]
    fn a_second_wood_is_cut_with_its_own_settings() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        h.state_mut().send_edit(layer_wood(3, Some(WALNUT)));
        let (edits, _) = h.state().thicken(2).unwrap();
        h.state_mut().in_one_step(edits);
        checked(&mut h);
        h.state_mut().export_lbrn2 = true;
        h.state_mut().export_sheets();
        until(&mut h, "exported", |a| !a.last_export.is_empty());
        let all = files(&h, ".lbrn2");
        assert!(all.len() > 1);
        let (front, others) = all.split_first().unwrap();
        assert!(front.0.ends_with("L3of3-FRONT_walnut-3mm-20w.lbrn2"));
        // Walnut is cut at half the speed of ply.
        let (slow, fast) = ("<speed Value=\"4\"/>", "<speed Value=\"8\"/>");
        assert!(front.1.contains(slow) && !front.1.contains(fast));
        for (name, text) in others {
            assert!(!text.contains(slow) && text.contains(fast), "{name}");
            assert!(!name.contains("walnut"));
        }
        let page = Path::new(&h.state().export_dir).join("Mine/00_mandala_assembly.html");
        let page = io::read_bytes(&page.display().to_string()).unwrap();
        let page = String::from_utf8(page).unwrap();
        assert!(page.contains("For Walnut 3 mm") && page.contains("For 1/8 in Baltic birch ply"));
        // The guide says so too, sheet by sheet.
        h.state_mut().show_view(View::CutIt);
        h.run_steps(3);
        assert!(h.query_by_label("For Walnut 3 mm").is_some());
        let first = "Sheet 1: layer 3 (front), in Walnut 3 mm";
        assert!(h.query_by_label(first).is_some());
        // What both are set alike for is said once.
        let score = h.query_all_by_label_contains("01 Score");
        assert_eq!(score.count(), 1);
        let with = "with the settings for Walnut 3 mm, then Start.";
        assert_eq!(h.query_all_by_label_contains(with).count(), 1);
        let load = "sheet of Walnut 3 mm,";
        assert_eq!(h.query_all_by_label_contains(load).count(), 1);
    }

    /// An export goes by the wood the piece had when it was asked for.
    #[test]
    fn an_export_is_cut_from_the_wood_it_was_asked_in() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        checked(&mut h);
        h.state_mut().export_lbrn2 = true;
        h.state().engine.hold();
        h.state_mut().export_sheets();
        h.state_mut().send_edit(wood(WALNUT));
        h.run_steps(2);
        assert_eq!(woods(&h), one(WALNUT));
        h.state().engine.go_on();
        until(&mut h, "exported", |a| !a.last_export.is_empty());
        for (name, text) in files(&h, ".lbrn2") {
            assert!(text.contains("<speed Value=\"8\"/>"), "{name}");
        }
        assert_eq!(woods(&h), one(WALNUT));
    }

    /// Another laser has settings of its own, for ply alone here: the piece
    /// is worked out for that, and is as it was when the first is back.
    #[test]
    fn another_laser_and_back() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        h.state_mut().send_edit(layer_wood(3, Some(WALNUT)));
        save_as(&mut h, "Mine");
        assert_eq!(checked(&mut h), [2_000, 2_000, 2_200]);
        h.state_mut().use_laser("k40-40w");
        h.run_steps(2);
        let k40 = "ply-3mm-k40";
        assert_eq!(woods(&h), one(k40));
        let words =
            "Layer 3 was made for Walnut 3 mm, and there are no settings for that on your laser.";
        assert!(h.query_by_label_contains(words).is_some());
        assert!(!h.state().unsaved());
        h.state_mut().use_laser(LASER);
        h.run_steps(2);
        assert_eq!(woods(&h), walnut_front());
        assert!(h.query_by_label_contains(words).is_none());
        // It can also be settled for good.
        h.state_mut().use_laser("k40-40w");
        h.run_steps(2);
        click(&mut h, "Use 1/8 in Baltic birch ply");
        assert!(h.query_by_label_contains(words).is_none());
        h.state_mut().use_laser(LASER);
        assert_eq!(woods(&h), one(PLY));
    }

    #[test]
    fn a_wood_nobody_knows_is_said() {
        let mut h = window();
        let mut doc = small();
        let setup = JobSetup {
            wood: Some("teak-3mm".to_owned()),
            ..(*doc.project.setup).clone()
        };
        Arc::make_mut(&mut doc.project).setup = Arc::new(setup);
        h.state_mut().open_piece(Opening::made(doc));
        h.run_steps(2);
        assert_eq!(woods(&h), one(PLY));
        let words = "This piece was made for teak-3mm, and";
        assert!(h.query_by_label_contains(words).is_some());
        click(&mut h, "Use 1/8 in Baltic birch ply");
        assert!(h.query_by_label_contains(words).is_none());
        let has = &h.state().newest().setup.wood;
        assert_eq!(has.as_deref(), Some(PLY));
    }

    /// A stain that comes with a style goes with it. One that was chosen
    /// stays with its piece, and with that one alone.
    #[test]
    fn a_stain_stays_with_its_piece() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        let stain = |h: &Window| h.state().newest().setup.stain.clone();
        let restyle = |h: &mut Window, style: Style| {
            let r = h.state().recipe().unwrap();
            let r = Recipe {
                style: style.id().to_owned(),
                ..(*r).clone()
            };
            h.state_mut().change_piece(&r, false);
        };
        assert_eq!(stain(&h), None);
        restyle(&mut h, Style::Landscape);
        assert_eq!(stain(&h).as_deref(), Some("ombre"));
        restyle(&mut h, Style::Lace);
        assert_eq!(stain(&h), None);
        let tunnel = Some("tunnel".to_owned());
        h.state_mut().send_edit(Edit::SetStain(tunnel.clone()));
        restyle(&mut h, Style::Landscape);
        assert_eq!(stain(&h), tunnel);
        let dark = h.state().newest_stock().unwrap().strengths();
        assert!(dark[0] > dark[2], "{dark:?}");
        new_piece(&mut h, "Another");
        click(&mut h, "Don't save");
        assert_eq!(h.state().title(), "Another");
        assert_eq!(stain(&h), None);
        assert_eq!(h.state().stock().unwrap().strengths(), [0.0; 3]);
    }

    /// The sheets, their number and what's bought go by the woods: one of
    /// walnut for the front, the others of ply.
    #[test]
    fn the_sheets_shown_are_the_woods_own() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        checked(&mut h);
        h.state_mut().go_to(Workspace::Export);
        h.run_steps(2);
        let of = |h: &Window| {
            let stock = h.state().stock().unwrap();
            let plan = h.state().plan().unwrap();
            let sheets = plan.iter().map(|p| p.sheet).max().unwrap() + 1;
            let parts = |k| plan.iter().filter(move |p| p.sheet == k).map(|p| p.kind);
            (0..sheets)
                .map(|k| stock.of_sheet(&parts(k).collect::<Vec<_>>()))
                .collect::<Vec<usize>>()
        };
        assert!(of(&h).iter().all(|k| *k == 0));
        h.state_mut().send_edit(layer_wood(1, Some(WALNUT)));
        h.run_steps(2);
        let woods = of(&h);
        assert_eq!(woods.iter().filter(|k| **k == 1).count(), 1, "{woods:?}");
    }
}
