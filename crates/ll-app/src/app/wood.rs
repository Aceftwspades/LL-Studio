//! What the piece is cut from (UI_DESIGN §3.7): its wood, the layers of
//! another, and the stain; whether the laser's settings for it are measured
//! or a guess; and the walls it needs.

use super::{App, STOCK, stock};
use crate::controls::{Controls, Tip, Tone};
use crate::io;
use crate::theme::{self, colors};
use eframe::egui;
use egui::{ComboBox, Ui};
use ll_engine::pipeline::Profiles;
use ll_engine::stock::{like, walls};
use ll_export::assembly::Cutter;
use ll_export::svg::write::mm;
use ll_gen::recipe::Wood;
use ll_gen::style::Style;
use ll_model::edit::Edit;
use ll_model::ids::{BandId, LayerId};
use ll_model::profiles::{
    AirAssist, AirAssistControl, Calibration, MachineProfile, MaterialProfile,
};
use ll_model::project::{ParamKey, ParamValue};

/// The stain plans, as the assembly sheet knows them.
const STAINS: [(&str, &str, &str); 3] = [
    (
        "tunnel",
        "Dark at the back",
        "Each layer lighter than the one behind it: the piece looks deeper",
    ),
    (
        "ombre",
        "Dark at the front",
        "Each layer darker than the one behind it",
    ),
    (
        "alternate",
        "By turns",
        "Dark and light by turns, the front light",
    ),
];

/// The ways air assist is switched, by their saved names.
pub(super) const AIR: [(&str, &str); 3] = [
    ("none", "None"),
    ("manual", "Switched by hand"),
    ("auto", "Switched by the laser"),
];

/// A sheet's size in words: whole inches as such.
pub(super) fn sheet_words((w, h): (i32, i32)) -> String {
    const INCH: i32 = 25_400;
    if w % INCH == 0 && h % INCH == 0 {
        format!("{} × {} in", w / INCH, h / INCH)
    } else {
        format!("{} × {} mm", mm(w), mm(h))
    }
}

/// A band whose walls are thinner than its wood asks for.
struct Thin {
    layer: LayerId,
    band: BandId,
    /// What it asks for.
    want: Wood,
}

/// Something bigger than the laser's bed.
pub(super) struct OffTheBed {
    /// What's wrong, as a sentence.
    pub(super) words: String,
    /// What mends it, and the size of sheet that is.
    mend: String,
    to: (i32, i32),
}

/// Whether a wood's settings were measured.
pub(super) fn state_words(m: &MaterialProfile) -> String {
    match &m.calibration {
        Calibration::Tested(d) => format!("Tested {d}"),
        Calibration::Estimated => "Estimated: no test cut yet".to_owned(),
    }
}

/// A pick of one of `woods`, the `now` one shown: another's id when it's
/// chosen. The row's label, and a line about it, name it.
pub(super) fn wood_pick(
    ui: &mut Ui,
    (label, salt, about): (egui::Id, &str, &str),
    woods: &[&MaterialProfile],
    now: &str,
) -> Option<String> {
    let mut chosen = None;
    let name = woods.iter().find(|m| m.id == now);
    let name = name.map_or(now, |m| m.name.as_str());
    let r = ui.pick(ComboBox::from_id_salt(salt).selected_text(name), |ui| {
        for m in woods {
            let r = ui.selectable_label(m.id == now, &m.name);
            if r.tip(state_words(m)).clicked() && m.id != now {
                chosen = Some(m.id.clone());
            }
        }
    });
    r.response.labelled_by(label).tip(about);
    chosen
}

impl App {
    /// What the wood called `id` looks like, as light.
    pub(super) fn wood_color(&self, id: &str) -> [f32; 3] {
        let m = self.profiles.as_ref().and_then(|b| b.material(id));
        m.map_or_else(|| ll_render::wood_tone(id), stock::tone)
    }

    /// The name of the wood called `id`.
    pub(super) fn wood_name(&self, id: &str) -> String {
        let m = self.profiles.as_ref().and_then(|b| b.material(id));
        m.map_or(id, |m| &m.name).to_owned()
    }

    /// The laser everything is cut on: the one the usual wood's settings
    /// are for.
    pub(super) fn laser(&self) -> Option<&MachineProfile> {
        let laser = &self.usual()?.machine;
        self.profiles.as_ref()?.machine(laser)
    }

    /// What cuts it, for the steps and the assembly sheet.
    pub(super) fn cutter(&self) -> Cutter {
        Cutter {
            source: self.laser().map(|m| m.source),
            software: self.software,
            air: self.shell.air_assist.as_deref() != Some(AIR[0].0),
        }
    }

    /// The woods there are settings for on this laser.
    pub(super) fn woods_here(&self) -> impl Iterator<Item = &MaterialProfile> {
        let laser = self.usual().map(|m| m.machine.as_str());
        let all = self.profiles.as_ref();
        let all = all.map_or(&[][..], |b| b.materials.as_slice());
        all.iter()
            .filter(move |m| laser.is_none_or(|l| m.machine == l))
    }

    /// Every laser: its id, its name, and whether there are settings for
    /// any wood on it.
    pub(super) fn lasers(&self) -> Vec<(String, String, bool)> {
        let Some(b) = &self.profiles else {
            return Vec::new();
        };
        let has = |id: &str| b.materials.iter().any(|m| m.machine == id);
        b.machines
            .iter()
            .map(|m| (m.id.clone(), m.name.clone(), has(&m.id)))
            .collect()
    }

    /// Cuts on another laser: the same wood if there are settings for it
    /// there, else the first there is, and the software and the air assist
    /// that laser comes with.
    pub(super) fn use_laser(&mut self, id: &str) {
        let Some((b, laser)) = self
            .profiles
            .as_ref()
            .and_then(|b| Some((b, b.machine(id)?)))
        else {
            return;
        };
        let same = b.material(&self.material).and_then(|m| like(b, m, id));
        let first = || b.materials.iter().find(|m| m.machine == id);
        let Some(wood) = same.or_else(first) else {
            return;
        };
        let wood = wood.id.clone();
        let air = match (laser.air_assist, laser.air_assist_control) {
            (AirAssist::None, _) => AIR[0].0,
            (_, AirAssistControl::Manual) => AIR[1].0,
            _ => AIR[2].0,
        };
        let software = laser.target_software;
        self.shell.air_assist = Some(air.to_owned());
        self.software = software;
        self.shell.set_laser_software(software);
        self.use_wood(wood);
    }

    /// Starts new pieces, and what the tools cut, in the wood called `id`.
    pub(super) fn use_wood(&mut self, id: String) {
        self.shell.material = Some(id.clone());
        self.material = id;
        io::save_shell(&self.shell);
        self.tell_the_engine();
    }

    /// What's wrong if something this size is bigger than the laser's bed.
    pub(super) fn off_the_bed(&self, (w, h): (i32, i32)) -> Option<OffTheBed> {
        let m = self.laser()?;
        let bed = (m.bed_w.get(), m.bed_h.get());
        if w <= bed.0 && h <= bed.1 {
            return None;
        }
        let words = format!(
            "A {} sheet doesn't fit your laser's bed: the {} holds {}.",
            sheet_words((w, h)),
            m.name,
            sheet_words(bed)
        );
        let (mend, to) = if h <= bed.0 && w <= bed.1 {
            ("Turn the sheet".to_owned(), (h, w))
        } else {
            let to = (w.min(bed.0), h.min(bed.1));
            (format!("Use {} sheets", sheet_words(to)), to)
        };
        Some(OffTheBed { words, mend, to })
    }

    /// The above for the sheets, with a button that mends it.
    pub(super) fn bed_notice(&mut self, ui: &mut Ui) {
        if let Some(off) = self.off_the_bed(self.sheet()) {
            ui.notice(Tone::Error, off.words);
            if ui.button(off.mend).clicked() {
                self.use_sheets(off.to);
            }
            ui.add_space(4.0);
        }
    }

    fn use_sheets(&mut self, size: (i32, i32)) {
        self.shell.sheet_um = (size != STOCK).then_some(size);
        io::save_shell(&self.shell);
    }

    /// The board: how thick it is and, for one of `solid` wood, which way
    /// its grain lies.
    pub(super) fn board_rows(&mut self, ui: &mut Ui, solid: bool) {
        let about = "Measured with calipers, if you have them: 3 mm ply is often 2.7 to 3.2 mm. Spacers, joints and frames are made to it";
        let now = self.thickness();
        if let Some(t) = self.mm_row(ui, ("Thickness", about), now, 1_000..=12_000) {
            self.shell.thickness_um = Some(t);
            io::save_shell(&self.shell);
            self.tell_the_engine();
        }
        if solid {
            let mut y = self.shell.grain_y;
            let about = "As the board lies on the bed. Walls across the grain are made wider";
            let ways = [
                (false, None, "Left to right", about),
                (true, None, "Front to back", about),
            ];
            if ui.row("Grain runs", |ui, _| ui.choose(&mut y, &ways)) {
                self.shell.grain_y = y;
                io::save_shell(&self.shell);
                self.tell_the_engine();
            }
        }
    }

    /// The size of the sheets, across and up as they lie on the bed.
    pub(super) fn sheet_row(&mut self, ui: &mut Ui) {
        let (w, h) = self.sheet();
        let about = format!(
            "The size of the sheets you cut from, across and up as they lie on the bed ({})",
            sheet_words((w, h))
        );
        let (a, b) = ui.row("Sheet", |ui, id| {
            let gap = ui.spacing().item_spacing.x;
            let times = 10.0;
            ui.spacing_mut().interact_size.x =
                ((ui.available_width() - times) / 2.0 - gap).max(40.0);
            let a = self.mm_box(ui, id, &about, w, 50_000..=1_500_000);
            let high = ui.spacing().interact_size.y;
            ui.add_sized([times, high], egui::Label::new("×"));
            (a, self.mm_box(ui, id, &about, h, 50_000..=1_500_000))
        });
        if a.is_some() || b.is_some() {
            self.use_sheets((a.unwrap_or(w), b.unwrap_or(h)));
        }
    }

    /// The usual wood: what's made next is cut from it.
    pub(super) fn wood_row(&mut self, ui: &mut Ui) {
        let woods: Vec<&MaterialProfile> = self.woods_here().collect();
        let about = "What it's cut from. Its kerf, and the thinnest walls and gaps it can hold, are what the checks go by";
        let chosen = ui.row("Wood", |ui, id| {
            wood_pick(ui, (id, "material", about), &woods, &self.material)
        });
        if let Some(id) = chosen {
            self.use_wood(id);
        }
    }

    /// Whether the usual wood is solid, with a grain that matters.
    pub(super) fn usual_solid(&self) -> bool {
        self.usual().is_some_and(|m| m.grain_factor_milli > 1_000)
    }

    /// What the open piece is cut from, and its stain.
    pub(super) fn wood_section(&mut self, ui: &mut Ui) {
        const ABOUT: &str = "What the piece is cut from: every layer that has no wood of its own (under Layers), the spacers and the frame. Its kerf, and the thinnest walls and gaps it can hold, are what the checks go by. New pieces start in the wood chosen last";
        let Some(now) = self.stock() else {
            return;
        };
        self.missing_notice(ui);
        let own = now.own();
        let woods: Vec<&MaterialProfile> = self.woods_here().collect();
        let chosen = ui.row("Wood", |ui, id| {
            wood_pick(ui, (id, "material", ABOUT), &woods, &own.id)
        });
        if let Some(id) = chosen {
            self.send_edit(Edit::SetWood(id.clone()));
            self.use_wood(id);
        }
        for line in now.others() {
            ui.label(theme::small(line, ui))
                .tip("Cut from a wood of its own. Each layer has that under Layers");
        }
        self.board_rows(ui, now.solid());
        self.sheet_row(ui);
        self.bed_notice(ui);
        self.stain_row(ui, now.stain());
        let tested = matches!(own.calibration, Calibration::Tested(_));
        ui.horizontal(|ui| {
            let c = colors(ui);
            let tone = if tested { Tone::Ok } else { Tone::Info };
            let (at, _) = ui.allocate_exact_size(egui::Vec2::splat(15.0), egui::Sense::hover());
            tone.icon().paint(ui.painter(), at, tone.color(c));
            ui.label(theme::small(state_words(own), ui)).tip(
                "Whether its kerf, walls and speeds were measured on your laser, or are a good guess",
            );
        });
        if ui
            .button("Enter test-cut results")
            .tip("After cutting the test file (Home saves it): type in what you measured")
            .clicked()
        {
            self.enter_results(own.id.clone());
        }
    }

    /// The stain plan.
    fn stain_row(&mut self, ui: &mut Ui, now: Option<&str>) {
        const NONE: &str = "None";
        let mut to = None;
        ui.row("Stain", |ui, id| {
            let name = STAINS.iter().find(|s| Some(s.0) == now);
            let name = name.map_or(now.unwrap_or(NONE), |s| s.1);
            let r = ui.pick(ComboBox::from_id_salt("finish").selected_text(name), |ui| {
                if ui.selectable_label(now.is_none(), NONE).clicked() {
                    to = Some(None);
                }
                for (plan, name, about) in STAINS {
                    let r = ui.selectable_label(now == Some(plan), name);
                    if r.tip(about).clicked() {
                        to = Some(Some(plan.to_owned()));
                    }
                }
            });
            r.response.labelled_by(id).tip(
                "One stain, mixed to a different strength for each layer. The views show it, and the assembly sheet says how to mix it",
            );
        });
        if let Some(plan) = to.filter(|t| t.as_deref() != now) {
            self.send_edit(Edit::SetStain(plan));
        }
    }

    /// When the piece was made for a wood this laser has no settings for:
    /// which, and a button that settles for the one it's worked out for.
    fn missing_notice(&mut self, ui: &mut Ui) {
        let (words, edits) = self.missing_woods();
        if words.is_empty() {
            return;
        }
        for w in words {
            ui.notice(Tone::Warning, w);
        }
        let own = self
            .stock()
            .map_or_else(String::new, |s| s.own().name.clone());
        let about = "Its project names the wood it was made for, and goes back to that on a laser that has settings for it. This makes it a piece of the wood here";
        let use_it = ui.button(format!("Use {own}")).tip(about);
        if use_it.clicked() {
            self.in_one_step(edits);
        }
        ui.add_space(4.0);
    }

    /// Whether the piece's layers are one pattern together, which has to have
    /// the same walls on all of them.
    fn in_step(&self) -> bool {
        let recipe = self.doc.project.recipe.as_ref();
        recipe
            .and_then(|r| Style::from_id(&r.style))
            .is_some_and(Style::in_step)
    }

    /// The bands whose walls are thinner than the wood they're cut from asks
    /// for (than any of the piece's woods does, where its layers are one
    /// pattern together), and how many bands have walls to set.
    fn thin_walls(&self) -> (Vec<Thin>, usize) {
        let limits = self.limits();
        let wall = ParamKey("wall".to_owned());
        let (mut thin, mut all) = (Vec::new(), 0);
        let layers = &self.doc.project.piece.layers;
        let together = limits.as_ref().filter(|_| self.in_step()).and_then(|p| {
            let each = layers.iter().map(|l| *p.of(l.id));
            each.reduce(|a, b| a.strictest(&b))
        });
        for l in layers {
            let of = |p| walls(together.as_ref().unwrap_or(Profiles::of(p, l.id)));
            let want = limits.as_ref().map_or(Wood::PLY, of);
            for b in &l.bands {
                if let Some(ParamValue::Len(w)) = b.params.get(&wall) {
                    all += 1;
                    if w.get() < want.wall {
                        thin.push(Thin {
                            layer: l.id,
                            band: b.id,
                            want,
                        });
                    }
                }
            }
        }
        (thin, all)
    }

    /// The edits that make layer `i`'s walls as thick as its wood asks for,
    /// and how thick in µm; `None` when they're thick enough already. Where
    /// the layers are one pattern together, all of them get the same.
    pub(super) fn thicken(&self, i: usize) -> Option<(Vec<Edit>, i32)> {
        let layer = self.doc.project.piece.layers.get(i)?.id;
        let (mut thin, _) = self.thin_walls();
        if !thin.iter().any(|t| t.layer == layer) {
            return None;
        }
        if !self.in_step() {
            thin.retain(|t| t.layer == layer);
        }
        let want = thin.first()?.want.wall;
        Some((self.thicker(&thin), want))
    }

    /// When the piece was made for a wood that takes thinner walls than
    /// this one, one button thickens them all as one undo step. (A layer or
    /// two with thin walls has that in Checks.)
    pub(super) fn wall_hint(&mut self, ui: &mut Ui) {
        let (thin, all) = self.thin_walls();
        if thin.len() * 2 <= all {
            return;
        }
        let Some(stock) = self.stock() else {
            return;
        };
        let want = thin[0].want.wall;
        let (need, button) = if stock.woods().len() == 1 {
            let to = format!("Thicken walls to {} mm for this wood", mm(want));
            ("This wood needs", to)
        } else {
            (
                "Its woods need",
                "Thicken walls to suit its woods".to_owned(),
            )
        };
        let snap = if stock.solid() {
            ": across the grain, thin ones snap"
        } else {
            ""
        };
        let words = format!("{need} thicker walls than the piece has{snap}.");
        ui.notice(Tone::Warning, words);
        if ui.button(button).clicked() {
            let edits = self.thicker(&thin);
            self.in_one_step(edits);
        }
    }

    /// The edits that give the bands `thin` the walls their woods ask for.
    fn thicker(&self, thin: &[Thin]) -> Vec<Edit> {
        let piece = &self.doc.project.piece;
        let d = piece.outline.pattern_diameter();
        let mut edits = Vec::new();
        for &Thin { layer, band, want } in thin {
            let (want, min_gap) = (want.wall, want.min_gap);
            let set = |key: &str, value| Edit::SetParam {
                layer,
                band,
                key: ParamKey(key.to_owned()),
                value,
            };
            edits.push(set("wall", ParamValue::Len(super::um(want))));
            // A Flower of Life with thicker walls may need fewer rings for
            // its petals to open.
            let flower = piece
                .layers
                .iter()
                .find(|l| l.id == layer)
                .and_then(|l| l.bands.iter().find(|b| b.id == band))
                .filter(|b| b.family == "flower");
            let Some(b) = flower else {
                continue;
            };
            let param = |key: &str| b.params.get(&ParamKey(key.to_owned()));
            let rim = match param("rim") {
                Some(ParamValue::Len(r)) => r.get(),
                _ => ll_gen::recipe::MANDALA_RIM,
            };
            let have = match param("generations") {
                Some(ParamValue::Int(g)) => *g,
                _ => 1,
            };
            if let Some(fits) = ll_gen::recipe::flower_generations(d, rim, want, min_gap)
                && i64::from(fits) < have
            {
                edits.push(set("generations", ParamValue::Int(i64::from(fits))));
            }
        }
        edits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Style, View, Workspace, new_document};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use ll_model::profiles::LaserSoftware;

    /// Tall enough for all of the Design panel.
    fn editor(size: i32) -> Harness<'static, App> {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1_440.0, 1_300.0))
            .build_eframe(move |cc| {
                let mut app = App::new(&cc.egui_ctx);
                let doc = new_document(3, size, Style::Lace, false, Wood::PLY);
                app.open_piece(crate::app::document::Opening::made(doc));
                app
            });
        h.run_steps(4);
        h
    }

    #[test]
    fn another_laser_brings_its_woods_software_and_air() {
        let mut h = editor(160);
        let app = h.state_mut();
        assert_eq!(app.laser().unwrap().id, "atomstack-a20-pro");
        let all = app.profiles.as_ref().unwrap().materials.len();
        assert!(app.woods_here().count() < all);
        app.use_wood("walnut-3mm-20w".to_owned());
        // It has settings for ply alone.
        app.use_laser("k40-40w");
        assert_eq!(app.material, "ply-3mm-k40");
        assert_eq!(app.laser().unwrap().id, "k40-40w");
        assert_eq!(app.woods_here().count(), 1);
        assert_eq!(app.software, LaserSoftware::K40Whisperer);
        assert_eq!(app.shell.air_assist.as_deref(), Some("none"));
        // The same wood where there is one.
        app.use_laser("atomstack-a20-pro");
        assert_eq!(app.material, "ply-3mm-20w");
        assert_eq!(app.software, LaserSoftware::LightBurn);
        assert_eq!(app.shell.air_assist.as_deref(), Some("manual"));
        // One nobody has heard of changes nothing.
        app.use_laser("nobody's");
        assert_eq!(app.material, "ply-3mm-20w");
    }

    #[test]
    fn sheets_the_bed_cant_hold_are_said_and_mended() {
        let mut h = editor(160);
        assert!(h.state().off_the_bed(h.state().sheet()).is_none());
        // 12 × 12 in on a 300 × 200 mm bed.
        h.state_mut().use_laser("k40-40w");
        h.run_steps(3);
        h.state_mut().export_sheets();
        assert!(h.state().notices.last().contains("Not exported"));
        h.get_by_label("Use 300 × 200 mm sheets").click();
        h.run_steps(3);
        assert_eq!(h.state().sheet(), (300_000, 200_000));
        assert!(h.query_by_label("Use 300 × 200 mm sheets").is_none());
        // One that only lies across the bed is turned.
        h.state_mut().use_sheets((180_000, 290_000));
        h.run_steps(3);
        h.get_by_label("Turn the sheet").click();
        h.run_steps(3);
        assert_eq!(h.state().sheet(), (290_000, 180_000));
    }

    #[test]
    fn the_sheets_shown_are_the_size_that_was_set() {
        let mut h = editor(160);
        for _ in 0..2_000 {
            if h.state().eval.is_some() {
                break;
            }
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        h.state_mut().go_to(Workspace::Export);
        assert_eq!(h.state().view, View::Sheets);
        h.run_steps(2);
        let sheets = |h: &Harness<'_, App>| {
            let plan = h.state().plan().unwrap();
            plan.iter().map(|p| p.sheet).max().unwrap() + 1
        };
        let usual = sheets(&h);
        // All three layers side by side on one long board.
        h.state_mut().use_sheets((600_000, 304_800));
        h.run_steps(2);
        assert!(sheets(&h) < usual, "{usual}");
        // Too small for a layer: nothing to cut, and it says so.
        h.state_mut().use_sheets((150_000, 150_000));
        h.run_steps(2);
        assert!(h.state().plan().is_none());
        assert_eq!(sheet_words((304_800, 304_800)), "12 × 12 in");
        assert_eq!(sheet_words((300_000, 200_500)), "300 × 200.5 mm");
    }
}
