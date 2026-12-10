//! Cut fields: for each art layer, the signed distance from each point of
//! its plane to the layer's nearest cut, negative on its material and
//! positive over its holes and outside it (PLAN §9.1). They drive the
//! smoke halo round the cuts on a layer's entry face and the contact
//! shading the layers in front cast on it, and they're exact, where
//! screen-space ambient occlusion would guess.
//!
//! - **Grid:** the piece's square at [`TEXEL`] a cell (coarser for a big
//!   piece or many layers, to stay in budget); values in mm, clamped to
//!   ±[`RANGE`], as 16-bit floats.
//! - **Distance:** the cut edges are rasterised at half a cell, then an
//!   exact Euclidean distance transform runs on them (Felzenszwalb and
//!   Huttenlocher's lower envelope of parabolas), columns then rows.
//! - **Sign:** an even-odd scanline fill of the same edges at the cells'
//!   centres.

/// A cell, mm.
pub(crate) const TEXEL: f32 = 0.25;
/// Distances are stored up to this, mm.
pub(crate) const RANGE: f32 = 16.0;
/// Every layer's field together stays under this many bytes.
const BUDGET: usize = 96 << 20;

/// Cells across for the square `centre ± half` (mm) when there are
/// `layers` fields: [`TEXEL`] cells unless that's over budget or over a
/// texture's 4096.
pub(crate) fn grid(half: f32, layers: usize) -> u32 {
    let cap = (BUDGET / 2 / layers.max(1)).isqrt().clamp(2, 4_096);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a grid size"
    )]
    let want = (2.0 * half / TEXEL).ceil().max(2.0) as usize;
    u32::try_from(want.min(cap)).unwrap_or(4_096)
}

/// The squared distance to the nearest seed along one row: `f` holds 0 at
/// seeds and a large value elsewhere; `v` and `z` are scratch (`n` and
/// `n + 1` long).
fn edt_1d(f: &[f32], v: &mut [usize], z: &mut [f32], out: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    #[expect(clippy::cast_precision_loss, reason = "cell indices")]
    for q in 1..n {
        let fq = f[q] + (q * q) as f32;
        // Drop the parabolas the new one hides; z[0] = −∞ stops it at the
        // first.
        let s = loop {
            let p = v[k];
            let s = (fq - (f[p] + (p * p) as f32)) / (2.0 * (q as f32 - p as f32));
            if s > z[k] || k == 0 {
                break s;
            }
            k -= 1;
        };
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    #[expect(clippy::cast_precision_loss, reason = "cell indices")]
    for (q, o) in out.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let d = q as f32 - v[k] as f32;
        *o = d * d + f[v[k]];
    }
}

/// `x` as an IEEE half float's bits (|x| well inside the half range; tiny
/// values flush to zero).
pub(crate) fn half_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = u16::try_from((b >> 16) & 0x8000).unwrap_or(0);
    let exp = i32::try_from((b >> 23) & 0xff).unwrap_or(0) - 127 + 15;
    if exp <= 0 {
        return sign;
    }
    let mant = b & 0x7f_ffff;
    let mut h = (u32::try_from(exp.min(30)).unwrap_or(30) << 10) | (mant >> 13);
    // Round to nearest, ties to even (a carry into the exponent is right).
    let rest = mant & 0x1fff;
    if rest > 0x1000 || (rest == 0x1000 && h & 1 == 1) {
        h += 1;
    }
    sign | u16::try_from(h).unwrap_or(0x7bff)
}

/// The field of the closed outlines `edges` (segments in mm, in the
/// piece's frame, y up) over the square `centre ± half`, `size` cells
/// across, row 0 at the top: half-float bits, row by row.
pub(crate) fn field(
    edges: &[([f32; 2], [f32; 2])],
    centre: [f32; 2],
    half: f32,
    size: u32,
) -> Vec<u16> {
    let n = size as usize;
    #[expect(clippy::cast_precision_loss, reason = "a grid size")]
    let (cell, nf) = (2.0 * half / size as f32, n as f32);
    let to_cell = |p: [f32; 2]| {
        (
            (p[0] - (centre[0] - half)) / cell,
            ((centre[1] + half) - p[1]) / cell,
        )
    };
    let big = 1e20_f32;
    let mut g = vec![big; n * n];
    // Seeds: every cell an edge passes through.
    let mut crossings: Vec<(u32, f32)> = Vec::new();
    for &(a, b) in edges {
        let (ca, cb) = (to_cell(a), to_cell(b));
        let len = libm::hypotf(cb.0 - ca.0, cb.1 - ca.1);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a step count"
        )]
        let steps = (len * 2.0).ceil().clamp(1.0, 1e7) as u32;
        for s in 0..=steps {
            #[expect(clippy::cast_precision_loss, reason = "a step count")]
            let t = s as f32 / steps as f32;
            let (x, y) = (ca.0 + (cb.0 - ca.0) * t, ca.1 + (cb.1 - ca.1) * t);
            if (0.0..nf).contains(&x) && (0.0..nf).contains(&y) {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "within the grid"
                )]
                let (i, j) = (x as usize, y as usize);
                g[j * n + i] = 0.0;
            }
        }
        // Where the edge crosses rows' centre lines, half-open so a vertex
        // on a centre line counts once.
        let (lo, hi) = if ca.1 <= cb.1 { (ca, cb) } else { (cb, ca) };
        let first = (lo.1 - 0.5).ceil().clamp(0.0, nf);
        let end = (hi.1 - 0.5).ceil().clamp(0.0, nf);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "within the grid"
        )]
        for j in first as u32..end as u32 {
            #[expect(clippy::cast_precision_loss, reason = "a row index")]
            let y = j as f32 + 0.5;
            crossings.push((j, lo.0 + (y - lo.1) * (hi.0 - lo.0) / (hi.1 - lo.1)));
        }
    }
    crossings.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // Material: between the 1st and 2nd crossing of a row, the 3rd and 4th…
    let mut inside = vec![false; n * n];
    for row in crossings.chunk_by(|a, b| a.0 == b.0) {
        let j = row[0].0 as usize;
        for pair in row.chunks_exact(2) {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "within the grid"
            )]
            let (from, to) = (
                (pair[0].1 - 0.5).ceil().clamp(0.0, nf) as usize,
                (pair[1].1 - 0.5).ceil().clamp(0.0, nf) as usize,
            );
            inside[j * n + from..j * n + to].fill(true);
        }
    }
    // Columns, then rows.
    let (mut v, mut z) = (vec![0usize; n], vec![0f32; n + 1]);
    let (mut line, mut out) = (vec![0f32; n], vec![0f32; n]);
    for i in 0..n {
        for j in 0..n {
            line[j] = g[j * n + i];
        }
        edt_1d(&line, &mut v, &mut z, &mut out);
        for j in 0..n {
            g[j * n + i] = out[j];
        }
    }
    let mut values = vec![0u16; n * n];
    for j in 0..n {
        edt_1d(&g[j * n..(j + 1) * n], &mut v, &mut z, &mut out);
        for i in 0..n {
            let mm = (libm::sqrtf(out[i]) * cell).min(RANGE);
            values[j * n + i] = half_bits(if inside[j * n + i] { -mm } else { mm });
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half_value(h: u16) -> f32 {
        let sign = if h & 0x8000 == 0 { 1.0 } else { -1.0 };
        let exp = i32::from((h >> 10) & 0x1f);
        let mant = f32::from(h & 0x3ff);
        if exp == 0 {
            return sign * mant * libm::powf(2.0, -24.0);
        }
        sign * (1.0 + mant / 1_024.0) * libm::powf(2.0, (exp - 15) as f32)
    }

    #[test]
    fn half_floats_round_trip() {
        assert_eq!(half_bits(1.0), 0x3c00);
        assert_eq!(half_bits(-2.0), 0xc000);
        assert_eq!(half_bits(0.5), 0x3800);
        assert_eq!(half_bits(16.0), 0x4c00);
        assert_eq!(half_bits(0.0), 0);
        for x in [0.25_f32, 0.353_553, 3.54, -7.9, 15.99] {
            assert!(
                (half_value(half_bits(x)) - x).abs() < x.abs() / 1_000.0,
                "{x}"
            );
        }
    }

    /// The square `±s` as four edges, anticlockwise.
    fn square(s: f32) -> Vec<([f32; 2], [f32; 2])> {
        let (a, b, c, d) = ([-s, -s], [s, -s], [s, s], [-s, s]);
        vec![(a, b), (b, c), (c, d), (d, a)]
    }

    fn sample(f: &[u16], size: u32, half: f32, x: f32, y: f32) -> f32 {
        let cell = 2.0 * half / size as f32;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a test"
        )]
        let (i, j) = (((x + half) / cell) as usize, ((half - y) / cell) as usize);
        half_value(f[j * size as usize + i])
    }

    #[test]
    fn distances_to_a_square_plate_are_exact_and_signed() {
        // A 20 mm square plate, centred, on a grid 40 mm across.
        let size = grid(20.0, 1);
        assert_eq!(size, 160);
        let f = field(&square(10.0), [0.0, 0.0], 20.0, size);
        let at = |x, y| sample(&f, size, 20.0, x, y);
        // On the cut: 0; on the plate, negative; off it, positive.
        assert!(at(10.0, 0.0).abs() < 0.3, "{}", at(10.0, 0.0));
        assert!((at(8.0, 0.0) + 2.0).abs() < 0.3, "{}", at(8.0, 0.0));
        assert!((at(0.0, 0.0) + 10.0).abs() < 0.3, "{}", at(0.0, 0.0));
        assert!((at(15.0, 0.0) - 5.0).abs() < 0.3, "{}", at(15.0, 0.0));
        // Off a corner: Euclidean, not city-block: (12.5, 12.5) is 3.54 mm
        // from the corner.
        assert!((at(12.5, 12.5) - 3.54).abs() < 0.3, "{}", at(12.5, 12.5));
    }

    #[test]
    fn a_hole_is_open() {
        // A 20 mm plate with a 10 mm hole (the hole's edges run clockwise:
        // even-odd doesn't care).
        let mut edges = square(10.0);
        edges.extend(square(5.0).iter().map(|&(a, b)| (b, a)));
        let size = grid(20.0, 1);
        let f = field(&edges, [0.0, 0.0], 20.0, size);
        let at = |x, y| sample(&f, size, 20.0, x, y);
        assert!(
            (at(0.0, 0.0) - 5.0).abs() < 0.3,
            "the hole: {}",
            at(0.0, 0.0)
        );
        assert!(
            (at(7.5, 0.0) + 2.5).abs() < 0.3,
            "the ring: {}",
            at(7.5, 0.0)
        );
        assert!(
            (at(0.0, -17.0) - 7.0).abs() < 0.3,
            "outside: {}",
            at(0.0, -17.0)
        );
    }

    #[test]
    fn far_from_everything_is_the_range() {
        let size = grid(40.0, 1);
        let f = field(&square(2.0), [0.0, 0.0], 40.0, size);
        assert!((sample(&f, size, 40.0, 35.0, 35.0) - RANGE).abs() < 0.01);
        // No cuts at all: everywhere is outside, far away.
        let empty = field(&[], [0.0, 0.0], 10.0, 8);
        assert!(empty.iter().all(|&h| (half_value(h) - RANGE).abs() < 0.01));
    }

    #[test]
    fn big_pieces_and_many_layers_stay_in_budget() {
        assert_eq!(grid(1_000.0, 1), 4_096);
        let g = grid(300.0, 30) as usize;
        assert!(g * g * 2 * 30 <= BUDGET, "{g}");
    }
}
