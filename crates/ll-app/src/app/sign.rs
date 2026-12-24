//! The name sign (PLAN §4a): words on a plate, cut through as stencils or
//! engraved.

use super::App;
use super::tools::{Made, Not, Thing, um};
use crate::controls::{Controls, amount};
use eframe::egui;
use egui::{TextEdit, Ui};

/// Its settings.
pub(super) struct SignState {
    text: String,
    /// The capitals' height, mm.
    cap: f64,
    cut: bool,
}

impl Default for SignState {
    fn default() -> Self {
        Self {
            text: "The Smiths".to_owned(),
            cap: 28.0,
            cut: true,
        }
    }
}

impl SignState {
    pub(super) fn key(&self) -> String {
        format!("{:?}", (&self.text, self.cap, self.cut))
    }
}

impl App {
    pub(super) fn sign_settings(&mut self, ui: &mut Ui) {
        let s = &mut self.sign;
        ui.row("Words", |ui, id| {
            ui.field(TextEdit::singleline(&mut s.text)).labelled_by(id);
        });
        ui.row("Letters", |ui, _| {
            ui.choose(
                &mut s.cut,
                &[
                    (
                        true,
                        None,
                        "Cut through",
                        "Stencil letters: a bridge holds the middle of each O, B, e …",
                    ),
                    (false, None, "Engraved", "Burnt into the plate"),
                ],
            );
        });
        let about = "How tall the capital letters are";
        let words = ("Capitals", about);
        amount(ui, words, &mut s.cap, 10.0..=120.0, (1, " mm"));
    }

    pub(super) fn make_sign(&self) -> Result<Made, Not> {
        let s = &self.sign;
        let words: Vec<&str> = s.text.split_whitespace().collect();
        if words.is_empty() {
            return Err(Not::Yet("Type the words for the sign."));
        }
        let p = self.own_profiles()?;
        let (doc, notes) = ll_engine::sign::piece(&s.text, um(s.cap), s.cut, &p, self.sheet())?;
        Ok(Made {
            // Named after its words, so each sign keeps its own files.
            title: format!("Sign {}", words.join(" ")),
            things: vec![Thing::cut(&doc, "", self.wood_color(&self.material))],
            sheets: vec![("sign.svg".to_owned(), doc)],
            notes,
            ..Made::default()
        })
    }
}
