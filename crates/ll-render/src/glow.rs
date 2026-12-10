//! LED light on the layers (PLAN §9: the glow preview, static per ring): a
//! light map for each art layer's front face, and one for a surface behind
//! the stack (the back panel, the wall, or a backlit piece's diffuser lit
//! from behind), baked on the CPU.
//!
//! - **Sources:** each LED a small Lambertian emitter (WS2812-type: a
//!   cosine lobe about its facing), its light falling off with the square
//!   of the distance and the cosine at the face it lands on.
//! - **Occlusion:** the layers are planes, so light from an LED reaches a
//!   point only where every layer between them is open: the ray's crossing
//!   of each such layer's middle is looked up in that layer's cut field
//!   (positive over a hole). A ring in a gap lights the face behind it
//!   fully and throws the lace in front of it, hole by hole, onto the
//!   layers further back. The frame and combs aren't occluders.
//! - **Grid:** the cut fields' square, at most [`MAX`] cells across.

/// The most cells across a light map.
pub(crate) const MAX: u32 = 256;

/// The LEDs' warm white, linear (what the presets set them to).
pub const LED_WARM: [f32; 3] = [1.0, 0.72, 0.42];
/// One LED's light in the preview's units, against the day's key light:
/// a WS2812 at the presets' half brightness.
pub const LED_POWER: f32 = 2_400.0;

/// One LED, in the renderer's frame (mm, y up, z towards the viewer).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Led {
    /// Where it is.
    pub at: [f32; 3],
    /// Which way it faces (unit).
    pub dir: [f32; 3],
    /// Its light, linear RGB (a WS2812 at full white ≈ 1).
    pub color: [f32; 3],
}

/// A surface behind the stack that LEDs light: its z (mm), and whether its
/// light comes from behind it (a diffuser in front of a light board).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    /// The surface's z, mm.
    pub z: f32,
    /// Lit from behind (else from in front).
    pub from_behind: bool,
}

/// The cut fields on the CPU, for occlusion.
pub(crate) struct Fields<'a> {
    /// Half floats, layer by layer, `size`² each, row 0 at the top.
    pub data: &'a [u16],
    pub size: u32,
    pub centre: [f32; 2],
    pub half: f32,
}

impl Fields<'_> {
    /// Whether art layer `k` is open (a hole, or outside it) at `xy`.
    fn open(&self, k: usize, xy: [f32; 2]) -> bool {
        let n = self.size as usize;
        #[expect(clippy::cast_precision_loss, reason = "a grid size")]
        let cell = 2.0 * self.half / n as f32;
        let x = (xy[0] - (self.centre[0] - self.half)) / cell;
        let y = ((self.centre[1] + self.half) - xy[1]) / cell;
        #[expect(clippy::cast_precision_loss, reason = "a grid size")]
        let nf = n as f32;
        if !(0.0..nf).contains(&x) || !(0.0..nf).contains(&y) {
            return true;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "within the grid"
        )]
        let (i, j) = (x as usize, y as usize);
        self.data
            .get(k * n * n + j * n + i)
            .is_none_or(|&h| h & 0x8000 == 0 && h != 0)
    }
}

/// A slab in the stack: art layer `k`'s back face and thickness, mm.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layer {
    pub back: f32,
    pub thick: f32,
}

/// The light at point `p` of a surface facing `normal` (±z), from `leds`,
/// with the layers in `between` (their indices and slabs) able to block.
fn light_at(
    p: [f32; 3],
    up: bool,
    leds: &[Led],
    layers: &[Layer],
    fields: &Fields<'_>,
    skip: Option<usize>,
) -> [f32; 3] {
    let mut sum = [0.0_f32; 3];
    for led in leds {
        let d = [led.at[0] - p[0], led.at[1] - p[1], led.at[2] - p[2]];
        // Only LEDs on the side the surface faces.
        if (up && d[2] <= 0.0) || (!up && d[2] >= 0.0) {
            continue;
        }
        let r2 = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).max(1.0);
        let r = libm::sqrtf(r2);
        let receive = d[2].abs() / r;
        // The LED's lobe: how much of it points back at p.
        let emit = -(led.dir[0] * d[0] + led.dir[1] * d[1] + led.dir[2] * d[2]) / r;
        if emit <= 0.0 {
            continue;
        }
        // Every layer whose middle lies between p and the LED must be open
        // where the ray crosses it.
        let (z0, z1) = if d[2] > 0.0 {
            (p[2], led.at[2])
        } else {
            (led.at[2], p[2])
        };
        let blocked = layers.iter().enumerate().any(|(k, l)| {
            let mid = l.back + l.thick / 2.0;
            if Some(k) == skip || mid <= z0 || mid >= z1 {
                return false;
            }
            let t = (mid - p[2]) / d[2];
            !fields.open(k, [p[0] + d[0] * t, p[1] + d[1] * t])
        });
        if blocked {
            continue;
        }
        let w = emit * receive / r2;
        for (s, c) in sum.iter_mut().zip(led.color) {
            *s += c * w;
        }
    }
    sum
}

/// The light maps: one per art layer (its front face), then one for
/// `plane` (or the wall at `wall_z`), each `size`² RGBA half floats, row 0
/// at the top, over the fields' square. Returns the size and the data.
pub(crate) fn bake(
    leds: &[Led],
    layers: &[Layer],
    fields: &Fields<'_>,
    plane: Plane,
) -> (u32, Vec<u8>) {
    let size = fields.size.clamp(2, MAX);
    let n = size as usize;
    #[expect(clippy::cast_precision_loss, reason = "a grid size")]
    let cell = 2.0 * fields.half / n as f32;
    let slices = layers.len() + 1;
    let mut maps: Vec<Vec<[f32; 3]>> = vec![Vec::new(); slices];
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    std::thread::scope(|s| {
        let chunk = slices.div_ceil(workers).max(1);
        for (c, part) in maps.chunks_mut(chunk).enumerate() {
            s.spawn(move || {
                for (j, map) in part.iter_mut().enumerate() {
                    let k = c * chunk + j;
                    let (z, up, skip) = match layers.get(k) {
                        Some(l) => (l.back + l.thick, true, Some(k)),
                        None => (plane.z, !plane.from_behind, None),
                    };
                    *map = (0..n * n)
                        .map(|idx| {
                            #[expect(clippy::cast_precision_loss, reason = "cell indices")]
                            let (i, r) = ((idx % n) as f32, (idx / n) as f32);
                            let p = [
                                fields.centre[0] - fields.half + (i + 0.5) * cell,
                                fields.centre[1] + fields.half - (r + 0.5) * cell,
                                z,
                            ];
                            light_at(p, up, leds, layers, fields, skip)
                        })
                        .collect();
                }
            });
        }
    });
    let data = maps
        .iter()
        .flatten()
        .flat_map(|c| {
            [c[0], c[1], c[2], 1.0]
                .map(crate::field::half_bits)
                .into_iter()
                .flat_map(u16::to_le_bytes)
        })
        .collect();
    (size, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One 100 mm layer with a 20 mm square hole in the middle; a field
    /// built by hand: open (positive) in the hole, material elsewhere.
    fn fields(size: u32) -> Vec<u16> {
        let n = size as usize;
        let mut d = vec![0xbc00_u16; n * n]; // −1.0: material
        for j in 0..n {
            for i in 0..n {
                #[expect(clippy::cast_precision_loss, reason = "test grid")]
                let (x, y) = (
                    (i as f32 + 0.5) / n as f32 * 120.0 - 60.0,
                    60.0 - (j as f32 + 0.5) / n as f32 * 120.0,
                );
                if x.abs() < 10.0 && y.abs() < 10.0 {
                    d[j * n + i] = 0x3c00; // +1.0: a hole
                }
            }
        }
        d
    }

    #[test]
    fn an_led_lights_the_face_behind_through_the_hole_in_front_only() {
        let data = fields(120);
        // Layer 0 behind (no field needed: it's the face lit), layer 1 in
        // front with the hole; an LED in front of layer 1, facing back.
        let all = [vec![0xbc00_u16; data.len()], data].concat();
        let two = Fields {
            data: &all,
            size: 120,
            centre: [0.0, 0.0],
            half: 60.0,
        };
        let layers = [
            Layer {
                back: 0.0,
                thick: 3.0,
            },
            Layer {
                back: 15.0,
                thick: 3.0,
            },
        ];
        let led = Led {
            at: [0.0, 0.0, 30.0],
            dir: [0.0, 0.0, -1.0],
            color: [1.0, 1.0, 1.0],
        };
        // Straight behind the hole: lit; behind the material: dark.
        let lit = light_at([0.0, 0.0, 3.0], true, &[led], &layers, &two, Some(0));
        let dark = light_at([30.0, 0.0, 3.0], true, &[led], &layers, &two, Some(0));
        assert!(lit[0] > 0.0);
        assert!(dark.iter().all(|c| *c == 0.0));
        // The inverse square: 27 mm away, straight on.
        assert!((lit[0] - 1.0 / (27.0 * 27.0)).abs() < 1e-6, "{lit:?}");
        // An LED facing away lights nothing; one behind the face, nothing.
        let away = Led {
            dir: [0.0, 0.0, 1.0],
            ..led
        };
        assert!(
            light_at([0.0, 0.0, 3.0], true, &[away], &layers, &two, Some(0))
                .iter()
                .all(|c| *c == 0.0)
        );
        let behind = Led {
            at: [0.0, 0.0, -5.0],
            ..led
        };
        assert!(
            light_at([0.0, 0.0, 3.0], true, &[behind], &layers, &two, Some(0))
                .iter()
                .all(|c| *c == 0.0)
        );
        // The bake: one map per layer and one for the plane behind.
        let (size, bytes) = bake(
            &[led],
            &layers,
            &two,
            Plane {
                z: -1.0,
                from_behind: false,
            },
        );
        assert_eq!(size, 120);
        assert_eq!(bytes.len(), 3 * 120 * 120 * 4 * 2);
    }
}
