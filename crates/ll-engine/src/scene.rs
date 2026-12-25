//! The assembled piece in 3D (PLAN §9.1, "one source of truth"): every
//! physical part at its true place in the stack, from the measured
//! thickness, for the 3D preview and its PNG mock-ups.
//!
//! - **Layers** stack back to front. Glued layers touch; spaced layers stand
//!   on spacer stacks, and a stack is whole discs of the same stock, so the
//!   real gap is `spacers per gap × thickness` (a 5 mm gap on 3 mm ply
//!   builds as 6 mm), which is what's drawn.
//! - **Spacers** sit at their four places in every gap.
//! - **Frame** (when on): the rings from the back of the stack to its front,
//!   the lip on top, and the back panel behind, if asked for.
//! - **Backlit:** the diffuser stands on its spacer stacks behind the back
//!   layer.
//! - **Grain:** every wooden part knows where it was cut, from the sheet
//!   plan the export cuts (PLAN §9.1: grain in sheet coordinates), so
//!   parts nested side by side share their sheet's grain, a frame ring
//!   shares the grain of the layer it was cut around, and stacked layers
//!   don't all show the same figure.
//!
//! Lengths are µm; z is 0 at the back of the back layer and grows towards
//! the viewer.

use crate::backlit::DIFFUSER_GAP;
use crate::export::{FENCE_WIDTH, FRAME_LIP, frame_rings};
use crate::pipeline::{spacer_centres, spacer_disc};
use ll_core::flatten::{area2, flatten};
use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::face::{Face, LIFT, laid};
use ll_model::project::{Assembly, Piece};

/// What a part is (its colour and material in the renderer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Art layer `i` (0 = back).
    Layer(usize),
    /// A spacer disc.
    Spacer,
    /// A ring of the stacked-ring frame.
    FrameRing,
    /// The frame's front lip.
    FrameLip,
    /// The frame's back panel.
    FrameBack,
    /// The backlit piece's diffuser (opal acrylic, bought).
    Diffuser,
    /// A printed edge comb.
    Comb,
    /// The one-piece printed frame: its walls and its lip.
    PrintedFrame,
    /// A ring of LED strip in a gap, on its edge, facing in.
    LedStrip,
    /// A pixel baffle slat on the light board, painted black.
    Baffle,
}

/// A part's shape, µm, centred like the layers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outline {
    /// Art layer `i`'s evaluated material (the renderer uses its mesh).
    Layer(usize),
    /// Material shapes, made here.
    Shapes(Vec<Shape>),
}

/// One part placed: which outline, its offset in the layer plane, and its
/// bottom and thickness, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// What it is.
    pub role: Role,
    /// Index into [`Scene::outlines`].
    pub outline: usize,
    /// Offset in the layer plane.
    pub at: (i32, i32),
    /// The part's back face.
    pub z: i32,
    /// Its thickness.
    pub thick: i32,
    /// Where its origin was cut, in its wood's grain, µm (x right, y down,
    /// as in the cut files): its sheet's place plus its own on the sheet.
    pub grain: (i32, i32),
}

/// The assembled piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// Distinct outlines (a spacer disc is meshed once, drawn many times).
    pub outlines: Vec<Outline>,
    /// Every part, back to front.
    pub parts: Vec<Part>,
    /// From the back of the rearmost part to the front of the frontmost.
    pub depth: i32,
    /// The front face of the front layer (where a viewer's eye lands).
    pub front: i32,
}

/// One LED for the glow preview, in the renderer's frame (mm, y up, z
/// towards the viewer; scene z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Where it is.
    pub at: [f32; 3],
    /// Which way it faces (unit).
    pub dir: [f32; 3],
}

/// What lights the piece at night (PLAN §9's glow preview).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lights {
    /// The LEDs that light the layers: every ring's (but a forward ring's,
    /// which lights only its band) and a light board's.
    pub leds: Vec<Light>,
    /// The surface behind the stack they light, if not the wall: its z
    /// (mm) and whether it's lit from behind (a backlit piece's diffuser,
    /// lit by its light board).
    pub plane: Option<(f32, bool)>,
    /// A forward ring's band glows.
    pub band: bool,
}

/// The piece's LEDs for the glow preview, in the frame [`drawn`] uses: the
/// WLED setup's pixels ([`crate::wled::setup`]), so the preview and the
/// controller agree.
#[must_use]
pub fn lights(piece: &Piece, thickness: i32, stock: (i32, i32)) -> Lights {
    let t = thickness.max(1);
    let n = piece.layers.len();
    let gaps = real_gaps(piece, t);
    let front = i32::try_from(n.saturating_sub(1)).unwrap_or(0) * t + gaps.iter().sum::<i32>() + t;
    let leds = crate::wled::setup(piece, t);
    #[expect(clippy::cast_possible_truncation, reason = "µm to mm")]
    let place = |p: [f64; 3]| {
        [
            (p[0] / 1_000.0) as f32,
            (-p[1] / 1_000.0) as f32,
            ((f64::from(front) - p[2]) / 1_000.0) as f32,
        ]
    };
    let mut out = Lights::default();
    for r in &leds.rings {
        if r.forward {
            out.band = true;
            continue;
        }
        for (p, d) in r.points.iter().zip(crate::wled::inward(&r.points)) {
            // The studio's axes (x, into the piece, up) to the renderer's.
            #[expect(clippy::cast_possible_truncation, reason = "a unit vector")]
            let dir = [d[0] as f32, d[2] as f32, 0.0];
            out.leds.push(Light { at: place(*p), dir });
        }
    }
    if let Some(b) = &leds.board {
        for p in &b.points {
            out.leds.push(Light {
                at: place(*p),
                dir: [0.0, 0.0, 1.0],
            });
        }
        // The diffuser in front of the board: its back face.
        let per = (crate::backlit::DIFFUSER_GAP + t - 1) / t;
        let z = -per * t - crate::backlit::diffuser_thickness(piece);
        #[expect(clippy::cast_precision_loss, reason = "µm to mm")]
        let z = z as f32 / 1_000.0;
        out.plane = Some((z, true));
    } else if crate::frame_print::back_wash(piece).is_some()
        && crate::frame_print::screwed_back(piece, stock, t)
    {
        // The back panel's inner face: where the frame's walls start.
        let rear =
            front + crate::frame_print::wash_bay(piece) - crate::frame_print::frame_depth(piece, t);
        #[expect(clippy::cast_precision_loss, reason = "µm to mm")]
        let z = rear as f32 / 1_000.0;
        out.plane = Some((z, false));
    }
    out
}

/// The real gap between spaced layers: whole spacer discs of `thickness`,
/// or with edge combs the gap itself (the combs' fingers are printed to it).
/// The assembly's gap; [`real_gaps`] gives each gap's own.
#[must_use]
pub fn real_gap(piece: &Piece, thickness: i32) -> i32 {
    match piece.assembly {
        Assembly::Spaced { gap } if piece.layers.len() > 1 => real(piece, gap.get(), thickness),
        _ => 0,
    }
}

/// `gap` as built: itself with combs, else whole spacer discs.
fn real(piece: &Piece, gap: i32, thickness: i32) -> i32 {
    if piece.make.combs || thickness <= 0 {
        gap
    } else {
        (gap + thickness - 1) / thickness * thickness
    }
}

/// Every gap as built, back to front (none when glued or single-layer).
#[must_use]
pub fn real_gaps(piece: &Piece, thickness: i32) -> Vec<i32> {
    piece
        .gap_list()
        .into_iter()
        .map(|g| real(piece, g, thickness))
        .collect()
}

/// The piece's outline as material, µm about its middle; `None` when it
/// can't be made.
#[must_use]
pub fn outline_shape(piece: &Piece) -> Option<Vec<Shape>> {
    grown(piece, 0)
}

/// The piece's outline grown by `by` (negative shrinks), as material.
fn grown(piece: &Piece, by: i32) -> Option<Vec<Shape>> {
    let c = crate::pipeline::outline_contour(&piece.outline)?;
    let mut o = flatten(&c, crate::pipeline::TOL_FULL);
    if area2(&o) < 0 {
        o.reverse();
    }
    offset(&[vec![o]], by, crate::pipeline::TOL_FULL).ok()
}

/// The scene for `piece` cut from stock `thickness` µm thick (sheets of
/// `stock`, which decides whether the frame fits), all in one wood.
#[must_use]
pub fn scene(piece: &Piece, thickness: i32, stock: (i32, i32)) -> Scene {
    scene_woods(piece, thickness, stock, &[])
}

/// [`scene`] for a piece cut from more than one wood: `wood_of[i]` is
/// layer i's wood, as for [`crate::export::plan_sheets_woods`] (each wood
/// is nested on its own sheets, which is where the grain comes from).
#[must_use]
pub fn scene_woods(piece: &Piece, thickness: i32, stock: (i32, i32), wood_of: &[usize]) -> Scene {
    let t = thickness.max(1);
    let n = piece.layers.len();
    let gaps = real_gaps(piece, t);
    let gap = gaps.iter().copied().max().unwrap_or(0);
    // Layer i's back face: the layers and gaps behind it.
    let z_of = |i: usize| i32::try_from(i).unwrap_or(0) * t + gaps.iter().take(i).sum::<i32>();
    let mut outlines: Vec<Outline> = (0..n).map(Outline::Layer).collect();
    let mut parts = Vec::new();
    let mut back = 0;
    // Backlit: the diffuser (3 mm acrylic) on spacer stacks behind.
    if piece.make.backlit {
        let per = (DIFFUSER_GAP + t - 1) / t;
        let disc = outlines.len();
        outlines.push(Outline::Shapes(spacer_shape()));
        for c in spacer_centres(&piece.outline) {
            for k in 0..per {
                parts.push(Part {
                    role: Role::Spacer,
                    outline: disc,
                    at: (c.x, c.y),
                    z: -(k + 1) * t,
                    thick: t,
                    grain: (0, 0),
                });
            }
        }
        if let Some(d) = grown(piece, 0) {
            let i = outlines.len();
            outlines.push(Outline::Shapes(d));
            parts.push(Part {
                role: Role::Diffuser,
                outline: i,
                at: (0, 0),
                z: -per * t - crate::backlit::diffuser_thickness(piece),
                thick: crate::backlit::diffuser_thickness(piece),
                grain: (0, 0),
            });
            back = -per * t - crate::backlit::diffuser_thickness(piece);
            // The light board behind, on stacks its distance away, its
            // strip runs on its face.
            if let Some(m) = crate::backlight::of(piece) {
                let bay = (m.distance + t - 1) / t;
                for c in spacer_centres(&piece.outline) {
                    for k in 0..bay {
                        parts.push(Part {
                            role: Role::Spacer,
                            outline: disc,
                            at: (c.x, c.y),
                            z: back - (k + 1) * t,
                            thick: t,
                            grain: (0, 0),
                        });
                    }
                }
                let board_z = back - bay * t - t;
                if let Some(b) = grown(piece, 0) {
                    parts.push(Part {
                        role: Role::FrameBack,
                        outline: outlines.len(),
                        at: (0, 0),
                        z: board_z,
                        thick: t,
                        grain: (0, 0),
                    });
                    outlines.push(Outline::Shapes(b));
                }
                let half = m.strip.width / 2;
                for r in &m.runs {
                    let (x0, x1) = (r.from.min(r.to), r.from.max(r.to));
                    let mut ring = vec![
                        ll_core::geom::Point::new(x0, r.y - half),
                        ll_core::geom::Point::new(x1, r.y - half),
                        ll_core::geom::Point::new(x1, r.y + half),
                        ll_core::geom::Point::new(x0, r.y + half),
                    ];
                    if area2(&ring) < 0 {
                        ring.reverse();
                    }
                    parts.push(Part {
                        role: Role::LedStrip,
                        outline: outlines.len(),
                        at: (0, 0),
                        z: board_z + t,
                        thick: m.strip.height,
                        grain: (0, 0),
                    });
                    outlines.push(Outline::Shapes(vec![vec![ring]]));
                }
                // Pixel baffles: the slats standing on the board, up to the
                // diffuser.
                if piece.make.baffles {
                    let (slats, height) = crate::baffles::baffles(piece, &m, t);
                    for s in &slats {
                        let (h, a) = (t / 2, s.at);
                        let mut ring = if s.horizontal {
                            vec![
                                ll_core::geom::Point::new(s.from, a - h),
                                ll_core::geom::Point::new(s.to, a - h),
                                ll_core::geom::Point::new(s.to, a + h),
                                ll_core::geom::Point::new(s.from, a + h),
                            ]
                        } else {
                            vec![
                                ll_core::geom::Point::new(a - h, s.from),
                                ll_core::geom::Point::new(a + h, s.from),
                                ll_core::geom::Point::new(a + h, s.to),
                                ll_core::geom::Point::new(a - h, s.to),
                            ]
                        };
                        if area2(&ring) < 0 {
                            ring.reverse();
                        }
                        parts.push(Part {
                            role: Role::Baffle,
                            outline: outlines.len(),
                            at: (0, 0),
                            z: board_z + t,
                            thick: height,
                            grain: (0, 0),
                        });
                        outlines.push(Outline::Shapes(vec![vec![ring]]));
                    }
                }
                back = board_z;
            }
        }
    }
    for i in 0..n {
        let z = z_of(i);
        parts.push(Part {
            role: Role::Layer(i),
            outline: i,
            at: (0, 0),
            z,
            thick: t,
            grain: (0, 0),
        });
    }
    // Edge combs, or spacer stacks in every gap.
    if piece.make.combs && gap > 0 && n > 1 {
        if let Ok(c) = crate::combs::combs(piece, None, &vec![t; n], crate::combs::fit(piece)) {
            for (shape, z, thick) in crate::combs::scene_blocks(&c) {
                let o = outlines.len();
                outlines.push(Outline::Shapes(vec![shape]));
                parts.push(Part {
                    role: Role::Comb,
                    outline: o,
                    at: (0, 0),
                    z,
                    thick,
                    grain: (0, 0),
                });
            }
        }
    } else if gap > 0 && n > 1 {
        let disc = outlines.len();
        outlines.push(Outline::Shapes(spacer_shape()));
        for (g, &depth) in gaps.iter().enumerate() {
            let z0 = z_of(g) + t;
            for c in spacer_centres(&piece.outline) {
                for k in 0..depth / t {
                    parts.push(Part {
                        role: Role::Spacer,
                        outline: disc,
                        at: (c.x, c.y),
                        z: z0 + k * t,
                        thick: t,
                        grain: (0, 0),
                    });
                }
            }
        }
    }
    let front = z_of(n.saturating_sub(1)) + t;
    let mut top = front;
    for p in parts.iter().filter(|p| p.role == Role::Comb) {
        back = back.min(p.z);
        top = top.max(p.z + p.thick);
    }
    // The frame: rings from the back to the stack's depth, the lip on top,
    // the back panel behind.
    if let Some(extra) = frame_rings(piece, stock, t) {
        let rings = n + extra;
        if let (Some(outer), Some(slot), Some(window)) = (
            grown(piece, FENCE_WIDTH),
            grown(piece, 0),
            grown(piece, -FRAME_LIP),
        ) {
            let ring = boolean(&outer, &slot, Bool::Difference).unwrap_or_default();
            let lip = boolean(&outer, &window, Bool::Difference).unwrap_or_default();
            let (ri, li) = (outlines.len(), outlines.len() + 1);
            outlines.push(Outline::Shapes(ring));
            outlines.push(Outline::Shapes(lip));
            for k in 0..rings {
                parts.push(Part {
                    role: Role::FrameRing,
                    outline: ri,
                    at: (0, 0),
                    z: i32::try_from(k).unwrap_or(0) * t,
                    thick: t,
                    grain: (0, 0),
                });
            }
            let ring_top = i32::try_from(rings).unwrap_or(0) * t;
            parts.push(Part {
                role: Role::FrameLip,
                outline: li,
                at: (0, 0),
                z: ring_top,
                thick: t,
                grain: (0, 0),
            });
            top = top.max(ring_top + t);
            if piece.make.frame_back {
                let bi = outlines.len();
                outlines.push(Outline::Shapes(outer));
                parts.push(Part {
                    role: Role::FrameBack,
                    outline: bi,
                    at: (0, 0),
                    z: -t,
                    thick: t,
                    grain: (0, 0),
                });
                back = back.min(-t);
            }
        }
    }
    // The printed frame: walls through the stack, the lip in front.
    if crate::frame_print::frame_printed(piece) {
        use ll_print::frame::{FIT, LIP};
        // A front wash's bay lies between the front layer and the lip.
        let bay = crate::frame_print::wash_bay(piece);
        if let (Some(outer), Some(slot), Some(window)) = (
            grown(piece, FIT + crate::frame_print::wall(piece)),
            grown(piece, FIT),
            grown(piece, -crate::frame_print::lip_overlap(piece)),
        ) {
            let mut walls = boolean(&outer, &slot, Bool::Difference).unwrap_or_default();
            // Edge combs stand in notches in the walls (plate y runs up),
            // and the walls reach back past the back layer to hold them.
            let notches: Vec<Shape> = crate::frame_print::notches(piece)
                .into_iter()
                .map(|sh| {
                    sh.into_iter()
                        .map(|r| {
                            let mut r: Vec<_> = r
                                .into_iter()
                                .map(|p| ll_core::geom::Point::new(p.x, -p.y))
                                .collect();
                            r.reverse();
                            r
                        })
                        .collect()
                })
                .collect();
            if !notches.is_empty() {
                walls = boolean(&walls, &notches, Bool::Difference).unwrap_or(walls);
            }
            let deep = crate::frame_print::frame_depth(piece, t);
            let rear = front + bay - deep;
            let lip = boolean(&outer, &window, Bool::Difference).unwrap_or_default();
            let mirror = |shapes: Vec<Shape>| -> Vec<Shape> {
                shapes
                    .into_iter()
                    .map(|sh| {
                        sh.into_iter()
                            .map(|r| {
                                let mut r: Vec<_> = r
                                    .into_iter()
                                    .map(|p| ll_core::geom::Point::new(p.x, -p.y))
                                    .collect();
                                r.reverse();
                                r
                            })
                            .collect()
                    })
                    .collect()
            };
            let pads = if bay > 0 && !crate::frame_print::with_combs(piece) {
                mirror(crate::frame_print::wash_pad_shapes(piece))
            } else {
                Vec::new()
            };
            // A forward ring: a white band flush in the lip's face over its
            // channel, the strip lying in the channel behind it.
            let mut lip = lip;
            if let Some(st) = crate::front_ring::strip(piece) {
                use crate::front_ring::{BAND_FIT, RABBET, band, centre, channel_width, floor};
                let a = FIT + crate::front_ring::inner(piece);
                let w = channel_width(piece, &st);
                let face = front + bay + LIP;
                if let (Some(o), Some(i)) = (grown(piece, a + w + RABBET), grown(piece, a - RABBET))
                {
                    let rabbet = boolean(&o, &i, Bool::Difference).unwrap_or_default();
                    lip = boolean(&lip, &rabbet, Bool::Difference).unwrap_or(lip);
                }
                if let (Some(o), Some(i)) = (
                    grown(piece, a + w + RABBET - BAND_FIT),
                    grown(piece, a - RABBET + BAND_FIT),
                ) {
                    parts.push(Part {
                        role: Role::Diffuser,
                        outline: outlines.len(),
                        at: (0, 0),
                        z: face - band(piece),
                        thick: band(piece),
                        grain: (0, 0),
                    });
                    outlines.push(Outline::Shapes(
                        boolean(&o, &i, Bool::Difference).unwrap_or_default(),
                    ));
                }
                let c = centre(piece, &st);
                if let (Some(o), Some(i)) = (
                    grown(piece, c + st.width / 2),
                    grown(piece, c - st.width / 2),
                ) {
                    parts.push(Part {
                        role: Role::LedStrip,
                        outline: outlines.len(),
                        at: (0, 0),
                        z: face - floor(piece, &st),
                        thick: st.height,
                        grain: (0, 0),
                    });
                    outlines.push(Outline::Shapes(
                        boolean(&o, &i, Bool::Difference).unwrap_or_default(),
                    ));
                }
            }
            let mut items = vec![(walls, rear, deep), (lip, front + bay, LIP)];
            if !pads.is_empty() {
                items.push((pads, front, bay));
            }
            // The edge-lit back's strip in its bay behind the back layer.
            if let Some(st) = crate::frame_print::back_wash(piece)
                && let (Some(a), Some(b)) = (grown(piece, FIT), grown(piece, FIT - st.height))
            {
                let back_bay = crate::frame_print::back_bay(piece);
                let band = boolean(&a, &b, Bool::Difference).unwrap_or_default();
                parts.push(Part {
                    role: Role::LedStrip,
                    outline: outlines.len(),
                    at: (0, 0),
                    z: -back_bay + (back_bay - st.width) / 2,
                    thick: st.width,
                    grain: (0, 0),
                });
                outlines.push(Outline::Shapes(band));
            }
            // The wash's strip in its bay, on the wall's face, facing in.
            if let Some(st) = crate::frame_print::front_wash(piece)
                && let (Some(a), Some(b)) = (grown(piece, FIT), grown(piece, FIT - st.height))
            {
                let band = boolean(&a, &b, Bool::Difference).unwrap_or_default();
                parts.push(Part {
                    role: Role::LedStrip,
                    outline: outlines.len(),
                    at: (0, 0),
                    z: front + (bay - st.width) / 2,
                    thick: st.width,
                    grain: (0, 0),
                });
                outlines.push(Outline::Shapes(band));
            }
            for (shapes, z, thick) in items {
                parts.push(Part {
                    role: Role::PrintedFrame,
                    outline: outlines.len(),
                    at: (0, 0),
                    z,
                    thick,
                    grain: (0, 0),
                });
                outlines.push(Outline::Shapes(shapes));
            }
            top = top.max(front + bay + LIP);
            // The back panel screwed on behind, the frame's outer edge.
            if crate::frame_print::screwed_back(piece, stock, t) {
                parts.push(Part {
                    role: Role::FrameBack,
                    outline: outlines.len(),
                    at: (0, 0),
                    z: rear - t,
                    thick: t,
                    grain: (0, 0),
                });
                outlines.push(Outline::Shapes(outer));
                back = back.min(rear - t);
            }
        }
    }
    // LED rings: each a band of strip on its edge in its gap, centred, on
    // the frame wall's inside face (or round the comb spines), facing in.
    let framed = piece.make.frame || crate::frame_print::frame_printed(piece);
    let face = if framed || !piece.make.combs {
        ll_print::frame::FIT
    } else {
        ll_print::comb::SPINE + ll_print::frame::FIT
    };
    for r in &piece.make.led_rings {
        let (Some(st), Ok(g)) = (r.strip(), usize::try_from(r.gap)) else {
            continue;
        };
        let Some(&depth) = gaps.get(g) else {
            continue;
        };
        // On the wall the strip's back is against the face; round the
        // spines it wraps their outside.
        // In a groove in a printed frame's wall it sits flush with the
        // face; else on the face, or round the spines.
        let grooved = piece.make.ring_grooves && crate::frame_print::frame_printed(piece);
        let (inner, outer) = if grooved {
            (face, face + st.height)
        } else if framed || !piece.make.combs {
            (face - st.height, face)
        } else {
            (face, face + st.height)
        };
        if let (Some(a), Some(b)) = (grown(piece, outer), grown(piece, inner)) {
            let band = boolean(&a, &b, Bool::Difference).unwrap_or_default();
            let thick = st.width.min(depth);
            parts.push(Part {
                role: Role::LedStrip,
                outline: outlines.len(),
                at: (0, 0),
                z: z_of(g) + t + (depth - thick) / 2,
                thick,
                grain: (0, 0),
            });
            outlines.push(Outline::Shapes(band));
        }
    }
    grain_from_plan(piece, t, stock, wood_of, &mut parts);
    Scene {
        outlines,
        parts,
        depth: top - back,
        front,
    }
}

/// Fills in every part's [`Part::grain`] from the sheet plan the export
/// cuts (no offcuts: they only take spacers and fence arcs).
///
/// - **Sheets** sit side by side in one big board's grain, a gap apart and
///   offset across the grain too, so no two sheets' figure lines up.
/// - **Layers** are where their boxes are. A frame ring at a layer's level
///   is the ring cut around that layer, so it shares the layer's place;
///   the other rings, the lip, the back panel and the spacers take the
///   plan's places for their kind, in order.
/// - Anything the plan doesn't place (it can't, or ran short) gets a place
///   of its own past the last sheet.
fn grain_from_plan(
    piece: &Piece,
    t: i32,
    stock: (i32, i32),
    wood_of: &[usize],
    parts: &mut [Part],
) {
    use crate::export::PartKind;
    let plan = crate::export::plan_sheets_woods(piece, t, stock, &[], wood_of)
        .map(|p| p.parts)
        .unwrap_or_default();
    let sheet_at = |k: usize| {
        let k = i32::try_from(k).unwrap_or(0);
        (
            k.saturating_mul(stock.0.saturating_add(97_000)),
            k.saturating_mul(stock.1.saturating_add(61_000)),
        )
    };
    let place = |p: &crate::export::PlannedPart| {
        let s = sheet_at(p.sheet);
        (s.0 + p.x + p.w / 2, s.1 + p.y + p.h / 2)
    };
    let mut layers = std::collections::BTreeMap::new();
    let (mut spacers, mut rings, mut lip, mut back) = (Vec::new(), Vec::new(), None, None);
    for p in &plan {
        match p.kind {
            PartKind::Layer(i) => {
                layers.insert(i, place(p));
            }
            PartKind::Spacer => spacers.push(place(p)),
            PartKind::FrameRing => rings.push(place(p)),
            PartKind::FrameLip => lip = Some(place(p)),
            PartKind::FrameBack => back = Some(place(p)),
            _ => {}
        }
    }
    let beyond = plan.iter().map(|p| p.sheet + 1).max().unwrap_or(0);
    let mut spare = (0..).map(|k: usize| {
        let s = sheet_at(beyond + k / 4);
        let q = i32::try_from(k % 4).unwrap_or(0);
        (s.0 + (1 + q) * stock.0 / 5, s.1 + stock.1 / 2)
    });
    let layer_z: Vec<(i32, usize)> = parts
        .iter()
        .filter_map(|p| match p.role {
            Role::Layer(i) => Some((p.z, i)),
            _ => None,
        })
        .collect();
    let (mut spacers, mut rings) = (spacers.into_iter(), rings.into_iter());
    for part in parts.iter_mut() {
        let at = match part.role {
            Role::Layer(i) => layers.get(&i).copied(),
            Role::Spacer => spacers.next(),
            Role::FrameRing => match layer_z.iter().find(|&&(z, _)| z == part.z) {
                Some(&(_, i)) => layers.get(&i).copied(),
                None => rings.next(),
            },
            Role::FrameLip => lip,
            Role::FrameBack => back,
            Role::Diffuser | Role::Comb | Role::PrintedFrame | Role::LedStrip | Role::Baffle => {
                Some((0, 0))
            }
        };
        part.grain = at.unwrap_or_else(|| spare.next().unwrap_or((0, 0)));
    }
}

/// The scene as slabs to draw: each distinct (outline, thickness) meshed
/// and extruded once, with its back face at z = 0, and every part placed.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    /// The slabs.
    pub slabs: Vec<ll_mesh::Slab>,
    /// Every part.
    pub parts: Vec<DrawnPart>,
    /// What's burnt into the layers that have anything scored or engraved,
    /// each lying on its layer's face, with its layer's place and role.
    pub burnt: Vec<DrawnPart>,
}

impl Drawn {
    /// Everything there is to draw, in the order it's drawn: the parts, then
    /// what's burnt into the layers (`true`).
    pub fn all(&self) -> impl Iterator<Item = (&DrawnPart, bool)> {
        let burnt = self.burnt.iter().map(|q| (q, true));
        self.parts.iter().map(|q| (q, false)).chain(burnt)
    }
}

/// One part to draw, in the renderer's frame (mm, y up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnPart {
    /// Index into [`Drawn::slabs`].
    pub slab: usize,
    /// Its offset; z is its back face.
    pub at: [f32; 3],
    /// What it is.
    pub role: Role,
    /// Where its origin lies in its wood's grain ([`Part::grain`], y up).
    pub grain: [f32; 2],
}

/// `scene`'s parts as slabs, the art layers from `faces` (as they're
/// evaluated; a missing one is left out).
#[must_use]
pub fn drawn(scene: &Scene, faces: &[Option<&Face>]) -> Drawn {
    let mut out = Drawn::default();
    let mut made = std::collections::BTreeMap::<(usize, i32), usize>::new();
    #[expect(clippy::cast_precision_loss, reason = "µm to mm, well within f32")]
    let mm = |v: i32| v as f32 / 1_000.0;
    for part in &scene.parts {
        let key = (part.outline, part.thick);
        let face = match &scene.outlines[part.outline] {
            Outline::Layer(i) => match faces.get(*i).copied().flatten() {
                Some(f) => Some(f),
                None => continue,
            },
            Outline::Shapes(_) => None,
        };
        let slab = if let Some(&k) = made.get(&key) {
            k
        } else {
            let slab = match (&scene.outlines[part.outline], face) {
                (_, Some(f)) => ll_mesh::extrude(&f.wood, 0.0, mm(part.thick)),
                (Outline::Shapes(s), None) => {
                    ll_mesh::extrude(&ll_mesh::triangulate(s), 0.0, mm(part.thick))
                }
                (Outline::Layer(_), None) => continue,
            };
            out.slabs.push(slab);
            made.insert(key, out.slabs.len() - 1);
            out.slabs.len() - 1
        };
        // The layer plane's y points down (as in the cut files); the slabs'
        // y points up.
        let placed = DrawnPart {
            slab,
            at: [mm(part.at.0), -mm(part.at.1), mm(part.z)],
            role: part.role,
            grain: [mm(part.grain.0), -mm(part.grain.1)],
        };
        out.parts.push(placed);
        if let Some(f) = face.filter(|f| f.burnt.triangles() > 0) {
            out.slabs.push(laid(&f.burnt, mm(part.thick) + LIFT));
            let slab = out.slabs.len() - 1;
            out.burnt.push(DrawnPart { slab, ..placed });
        }
    }
    out
}

/// A spacer disc at the origin, as material.
fn spacer_shape() -> Vec<Shape> {
    let mut ring = flatten(
        &spacer_disc(ll_core::geom::Point::new(0, 0)),
        crate::pipeline::TOL_FULL,
    );
    if area2(&ring) < 0 {
        ring.reverse();
    }
    vec![vec![ring]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::units::Um;

    #[test]
    fn the_glow_preview_lights_are_the_wled_pixels() {
        let mut p = ll_gen::recipe::mandala_piece(4, 200_000, 12_000, ll_gen::recipe::Wood::PLY);
        p.make.led_rings = (0..3)
            .map(|g| ll_model::led::Ring {
                gap: g,
                strip: "btf-ws2812b-eco-60-ip30".to_owned(),
                width_um: None,
            })
            .collect();
        let stock = (304_800, 304_800);
        let l = lights(&p, 3_000, stock);
        let w = crate::wled::setup(&p, 3_000);
        let pixels: usize = w.rings.iter().map(|r| r.points.len()).sum();
        assert_eq!(l.leds.len(), pixels);
        assert!(l.plane.is_none() && !l.band);
        // Each ring sits in its gap: between the layers' faces (z up the
        // stack: layer k's back at k·(3 + 12) mm).
        let z0 = l.leds[0].at[2];
        assert!(z0 > 3.0 && z0 < 15.0, "{z0}");
        // Facing in: towards the middle.
        let a = l.leds[0];
        assert!(a.dir[0] * a.at[0] + a.dir[1] * a.at[1] < 0.0);
        // A backlit piece's light board lights its diffuser from behind.
        let mut b = ll_gen::recipe::mandala_piece(3, 200_000, 6_000, ll_gen::recipe::Wood::PLY);
        b.make.backlit = true;
        b.make.backlight_strip = Some("btf-ws2812b-eco-60-ip30".to_owned());
        let lb = lights(&b, 3_000, stock);
        assert!(matches!(lb.plane, Some((z, true)) if z < 0.0));
        assert!(
            lb.leds
                .iter()
                .all(|x| x.dir[2] > 0.999 && x.at[2] < lb.plane.unwrap().0)
        );
    }

    fn piece(n: u32, assembly: Assembly) -> Piece {
        let mut p = ll_gen::recipe::mandala_piece(n, 200_000, 6_000, ll_gen::recipe::Wood::PLY);
        p.assembly = assembly;
        p
    }

    #[test]
    fn each_gap_can_have_its_own_depth() {
        // 4 layers of 3 mm: a 12 mm gap at the back (an LED ring), then
        // two 6 mm gaps (2 discs each).
        let gap = Um::new_checked(6_000).unwrap();
        let mut p = piece(4, Assembly::Spaced { gap });
        p.gaps = vec![Um::new_checked(12_000).unwrap()];
        assert_eq!(p.gap_list(), [12_000, 6_000, 6_000]);
        assert_eq!(real_gaps(&p, 3_000), [12_000, 6_000, 6_000]);
        let s = scene(&p, 3_000, (304_800, 304_800));
        let z: Vec<i32> = (0..4)
            .map(|i| {
                s.parts
                    .iter()
                    .find(|q| q.role == Role::Layer(i))
                    .map_or(-1, |q| q.z)
            })
            .collect();
        assert_eq!(z, [0, 15_000, 24_000, 33_000]);
        // 4 stacks of 4 discs behind, 2 in the others.
        let discs = s.parts.iter().filter(|q| q.role == Role::Spacer).count();
        assert_eq!(discs, 4 * (4 + 2 + 2));
        assert_eq!(s.front, 36_000);
        // The frame's depth and the reveal's depths follow.
        assert_eq!(crate::frame_print::depth(&p, 3_000), 36_000);
        assert_eq!(p.gaps_between(0, 3), 24_000);
        assert_eq!(p.gaps_between(1, 2), 6_000);
        // An unset or zero entry takes the assembly's gap.
        p.gaps = vec![Um::ZERO, Um::new_checked(9_000).unwrap()];
        assert_eq!(p.gap_list(), [6_000, 9_000, 6_000]);
    }

    #[test]
    fn an_led_ring_shows_in_its_gap() {
        let gap = Um::new_checked(6_000).unwrap();
        let mut p = piece(3, Assembly::Spaced { gap });
        p.gaps = vec![Um::new_checked(12_000).unwrap()];
        p.make.led_rings = vec![ll_model::led::Ring {
            gap: 0,
            strip: "btf-ws2812b-eco-60-ip30".to_owned(),
            width_um: None,
        }];
        let s = scene(&p, 3_000, (304_800, 304_800));
        let leds: Vec<&Part> = s
            .parts
            .iter()
            .filter(|q| q.role == Role::LedStrip)
            .collect();
        assert_eq!(leds.len(), 1);
        // The 10 mm strip centred in the 12 mm gap behind layer 2.
        assert_eq!((leds[0].z, leds[0].thick), (3_000 + 1_000, 10_000));
        // A band the strip's height deep, just inside the wall's face.
        let Outline::Shapes(band) = &s.outlines[leds[0].outline] else {
            unreachable!()
        };
        assert!(!band.is_empty());
    }

    #[test]
    fn the_stack_is_its_measured_thicknesses_plus_real_gaps() {
        // 7 spaced layers of 3.1 mm on 6 mm gaps: each gap is 2 discs,
        // 6.2 mm, so 7 × 3.1 + 6 × 6.2 = 58.9 mm (PLAN §13.7: ±0.1 mm).
        let gap = Um::new_checked(6_000).unwrap();
        let p = piece(7, Assembly::Spaced { gap });
        assert_eq!(real_gap(&p, 3_100), 6_200);
        let s = scene(&p, 3_100, (304_800, 304_800));
        assert_eq!(s.depth, 58_900);
        assert_eq!(s.front, 58_900);
        // The front layer's back face sits at 6 × (3.1 + 6.2) mm.
        let front = s.parts.iter().find(|q| q.role == Role::Layer(6)).unwrap();
        assert_eq!(front.z, 6 * 9_300);
        // 6 gaps × 4 stacks × 2 discs, each on the one below.
        let spacers: Vec<&Part> = s.parts.iter().filter(|q| q.role == Role::Spacer).collect();
        assert_eq!(spacers.len(), 6 * 4 * 2);
        assert!(
            spacers
                .iter()
                .all(|q| q.thick == 3_100 && (q.z - 3_100) % 9_300 % 3_100 == 0)
        );
        // Glued: thicknesses only.
        let g = scene(&piece(5, Assembly::Glued), 3_000, (304_800, 304_800));
        assert_eq!((g.depth, g.parts.len()), (15_000, 5));
    }

    #[test]
    fn a_frame_and_a_backlit_diffuser_join_the_stack() {
        let gap = Um::new_checked(6_000).unwrap();
        let mut p = piece(3, Assembly::Spaced { gap });
        p.make.frame = true;
        p.make.frame_back = true;
        let s = scene(&p, 3_000, (304_800, 304_800));
        let n = |r: Role| s.parts.iter().filter(|q| q.role == r).count();
        // 3 layers + 2 gaps of 6 mm = 21 mm: 7 rings, the lip, the back.
        assert_eq!(
            (n(Role::FrameRing), n(Role::FrameLip), n(Role::FrameBack)),
            (7, 1, 1)
        );
        assert_eq!(s.depth, 3_000 + 21_000 + 3_000);
        let mut b = piece(3, Assembly::Spaced { gap });
        b.make.backlit = true;
        let s = scene(&b, 3_000, (304_800, 304_800));
        let d = s.parts.iter().find(|q| q.role == Role::Diffuser).unwrap();
        // 6 discs of 3 mm reach the 18 mm gap; the diffuser behind them.
        assert_eq!(d.z, -18_000 - 3_000);
        assert_eq!(s.depth, 21_000 + 21_000);
    }

    #[test]
    fn the_scene_becomes_slabs_meshed_once() {
        let gap = Um::new_checked(6_000).unwrap();
        let p = piece(3, Assembly::Spaced { gap });
        let s = scene(&p, 3_000, (304_800, 304_800));
        // Stand-in layers: a 10 mm square each, with something burnt into
        // the second.
        let sq = ll_mesh::Mesh2D {
            vertices: vec![[0, 0], [10_000, 0], [10_000, 10_000], [0, 10_000]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let plain = Face {
            wood: sq.clone(),
            burnt: ll_mesh::Mesh2D::default(),
        };
        let marked = Face {
            burnt: sq,
            ..plain.clone()
        };
        let d = drawn(&s, &[Some(&plain), Some(&marked), None]);
        // Two layers drawn (the third has no mesh), 2 gaps × 4 × 2 spacers.
        let layers = d
            .parts
            .iter()
            .filter(|q| matches!(q.role, Role::Layer(_)))
            .count();
        assert_eq!(layers, 2);
        assert_eq!(
            d.parts.iter().filter(|q| q.role == Role::Spacer).count(),
            16
        );
        // One slab per layer drawn, one spacer disc for all 16 and what's
        // burnt into the second.
        assert_eq!(d.slabs.len(), 4);
        // The second layer's back face at 3 + 6 mm.
        let second = d.parts.iter().find(|q| q.role == Role::Layer(1)).unwrap();
        assert!((second.at[2] - 9.0).abs() < 1e-6);
        // Its marks go where it goes, on its front face, and are no part.
        let [marks] = d.burnt[..] else {
            panic!("{:?}", d.burnt);
        };
        assert_eq!((marks.at, marks.grain), (second.at, second.grain));
        assert_eq!(marks.role, Role::Layer(1));
        assert_eq!(d.all().count(), d.parts.len() + 1);
        assert_eq!(d.all().last(), Some((&marks, true)));
        let up = |v: &ll_mesh::Vertex| v.p[2] > 3.0 && v.p[2] < 3.2;
        assert!(d.slabs[marks.slab].vertices.iter().all(up));
        // Its grain origin: its place in the plan, y flipped like the rest.
        let planned = s.parts.iter().find(|q| q.role == Role::Layer(1)).unwrap();
        #[expect(clippy::cast_precision_loss, reason = "a test")]
        let want = [
            planned.grain.0 as f32 / 1_000.0,
            -(planned.grain.1 as f32) / 1_000.0,
        ];
        assert!(
            second
                .grain
                .iter()
                .zip(want)
                .all(|(a, b)| (a - b).abs() < 1e-3),
            "{:?} {want:?}",
            second.grain
        );
    }

    #[test]
    fn each_part_takes_its_grain_from_where_it_was_cut() {
        use crate::export::{PartKind, plan_sheets};
        let gap = Um::new_checked(6_000).unwrap();
        let stock = (304_800, 304_800);
        let mut p = piece(3, Assembly::Spaced { gap });
        p.make.frame = true;
        let s = scene(&p, 3_000, stock);
        let plan = plan_sheets(&p, 3_000, stock).unwrap();
        let of = |r: Role| -> Vec<(i32, i32)> {
            s.parts
                .iter()
                .filter(|q| q.role == r)
                .map(|q| q.grain)
                .collect()
        };
        // Every layer at its box's centre on its sheet (sheet k shifted by
        // k × (stock + 97 mm, stock + 61 mm)).
        for i in 0..3 {
            let b = plan.iter().find(|q| q.kind == PartKind::Layer(i)).unwrap();
            let k = i32::try_from(b.sheet).unwrap();
            let want = (
                k * (stock.0 + 97_000) + b.x + b.w / 2,
                k * (stock.1 + 61_000) + b.y + b.h / 2,
            );
            assert_eq!(of(Role::Layer(i)), vec![want], "layer {i}");
        }
        // No two layers share a figure.
        let mut layers: Vec<(i32, i32)> = (0..3).flat_map(|i| of(Role::Layer(i))).collect();
        layers.dedup();
        assert_eq!(layers.len(), 3);
        // The ring at each layer's level was cut around it: the same place.
        // The other four are the plan's plain rings.
        let rings = of(Role::FrameRing);
        assert_eq!(rings.len(), 7);
        for i in 0..3 {
            let z = s.parts.iter().find(|q| q.role == Role::Layer(i)).unwrap().z;
            let ring = s
                .parts
                .iter()
                .find(|q| q.role == Role::FrameRing && q.z == z)
                .unwrap();
            assert_eq!(ring.grain, of(Role::Layer(i))[0]);
        }
        let plain = plan
            .iter()
            .filter(|q| q.kind == PartKind::FrameRing)
            .count();
        assert_eq!(plain, 4);
        // Spacers: each its own place (2 gaps × 4 stacks × 2 discs).
        let mut sp = of(Role::Spacer);
        assert_eq!(sp.len(), 16);
        sp.sort_unstable();
        sp.dedup();
        assert_eq!(sp.len(), 16);
    }
}
