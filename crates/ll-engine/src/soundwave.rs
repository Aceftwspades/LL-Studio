//! Sound-wave pieces (PLAN §4a, M2p): `ll_gen::soundwave`'s bars made into
//! a cut document: hang holes out, kerf applied as every export does, on a
//! sheet of their own 5 mm round.

use crate::pipeline::Kerf;
use ll_core::geom::{Contour, Point};
use ll_core::ops::{Bool, Shape, boolean};
use ll_export::svg::Op;
use ll_export::svg::write::{Document, PathItem};
use ll_gen::soundwave::{Layout, Wave, WaveSpec, wave};

/// The piece: its document, the wave, and its size, µm.
pub struct Piece {
    /// The cut document.
    pub doc: Document,
    /// The bars and notes.
    pub wave: Wave,
    /// Its size.
    pub size: (i32, i32),
}

/// Builds the piece from `levels` (one per bar, 0…1).
///
/// # Errors
/// A layout too small for bars, or a geometry failure.
pub fn piece(
    spec: &WaveSpec,
    levels: &[f32],
    kerf: Kerf,
    qr: Option<&str>,
) -> Result<Piece, String> {
    let w = wave(spec, levels)?;
    let mut material = w.material.clone();
    // An engraved QR code on a square plate joined past the right tab
    // (linear only): 0.6 mm modules, a 2-module quiet zone.
    let mut engrave: Vec<Contour> = Vec::new();
    if let Some(link) = qr.map(str::trim).filter(|l| !l.is_empty()) {
        let Layout::Linear { width, height } = spec.layout else {
            return Err("a QR code goes on a linear sound wave".to_owned());
        };
        const MODULE: i32 = 600;
        let (_, n) = ll_gen::qr::engrave(link, MODULE, (0, 0))?;
        let side = (n + 4) * MODULE;
        let (x0, cy) = (width + 3_000, height / 2);
        let (rects, _) =
            ll_gen::qr::engrave(link, MODULE, (x0 + 2 * MODULE, cy - side / 2 + 2 * MODULE))?;
        let rect = |x: i32, y: i32, rw: i32, rh: i32| -> Shape {
            vec![vec![
                Point::new(x, y),
                Point::new(x + rw, y),
                Point::new(x + rw, y + rh),
                Point::new(x, y + rh),
            ]]
        };
        let base = spec.baseline.max(spec.min_width);
        let plate = rect(x0, cy - side / 2, side, side);
        let link_bar = rect(width - 1_000, cy - base / 2, 4_500, base);
        material =
            boolean(&material, &[plate, link_bar], Bool::Union).map_err(|e| e.to_string())?;
        engrave = rects
            .into_iter()
            .map(|(x, y, rw, rh)| ll_export::shapes::rect(x, y, rw, rh))
            .collect();
    }
    for &(c, d) in &w.holes {
        let hole: Shape = vec![
            (0..48)
                .map(|k| {
                    let t = 2.0 * core::f64::consts::PI * f64::from(k) / 48.0;
                    #[expect(clippy::cast_possible_truncation, reason = "a hang hole, µm")]
                    let q = Point::new(
                        c.x + libm::round(f64::from(d / 2) * libm::cos(t)) as i32,
                        c.y + libm::round(f64::from(d / 2) * libm::sin(t)) as i32,
                    );
                    q
                })
                .collect(),
        ];
        material = boolean(&material, &[hole], Bool::Difference).map_err(|e| e.to_string())?;
    }
    let (cut, release) = crate::export::kerfed(&material, kerf)?;
    let pts = || material.iter().flatten().flatten();
    let (x0, y0) = pts().fold((i32::MAX, i32::MAX), |m, q| (m.0.min(q.x), m.1.min(q.y)));
    let (x1, y1) = pts().fold((i32::MIN, i32::MIN), |m, q| (m.0.max(q.x), m.1.max(q.y)));
    let (dx, dy) = (5_000 - x0, 5_000 - y0);
    let mv = |cs: Vec<Contour>| -> Vec<Contour> {
        cs.into_iter().map(|c| c.translated(dx, dy)).collect()
    };
    let doc = Document {
        width_um: x1 - x0 + 10_000,
        height_um: y1 - y0 + 10_000,
        paths: [
            (Op::Engrave, mv(engrave)),
            (Op::Cut, mv(cut)),
            (Op::Release, mv(release)),
        ]
        .into_iter()
        .filter(|(_, c)| !c.is_empty())
        .map(|(op, contours)| PathItem { op, contours })
        .collect(),
    };
    Ok(Piece {
        doc,
        wave: w,
        size: (x1 - x0, y1 - y0),
    })
}
