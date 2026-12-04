//! Bill of materials (PLAN §9, M2b: laser + buy; M4: print). Every physical
//! part has a fabrication route: cut on the laser from the stock, printed,
//! or bought. The
//! assembly sheet lists them so nothing is missing at the bench.

/// How a part is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fab {
    /// Cut on the laser from the stock.
    Laser,
    /// Bought (or already in the workshop).
    Buy,
    /// Printed on the 3D printer.
    Print,
}

impl Fab {
    /// The column heading word.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Laser => "Laser",
            Self::Buy => "Buy / have",
            Self::Print => "Print",
        }
    }
}

/// One BOM line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// How it's made.
    pub fab: Fab,
    /// What, e.g. "1/8 in Baltic birch ply, 304.8 × 304.8 mm sheet".
    pub item: String,
    /// How many, in words, e.g. "7" or "2 × 17 mm".
    pub qty: String,
    /// What it's for (may be empty).
    pub note: String,
}

impl Line {
    /// A line.
    pub fn new(
        fab: Fab,
        item: impl Into<String>,
        qty: impl Into<String>,
        note: impl Into<String>,
    ) -> Self {
        Self {
            fab,
            item: item.into(),
            qty: qty.into(),
            note: note.into(),
        }
    }
}

/// The lines as plain text, one per line (for the CLI and tests).
pub fn text(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|l| {
            let note = if l.note.is_empty() {
                String::new()
            } else {
                format!(" ({})", l.note)
            };
            format!("{}: {} × {}{note}", l.fab.word(), l.qty, l.item)
        })
        .collect()
}
