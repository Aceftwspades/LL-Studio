//! **Topographic relief** (PLAN M8's topo with glued relief): a terrain
//! cut in contour layers and glued face to face, each layer the land
//! above its level, so the stack stands up as a relief model.
//!
//! - **Terrain:** a seeded island: fractal value noise (five octaves)
//!   over a dome that falls away toward the rim, so the land rises from a
//!   sea at the edge to peaks inland. The same seed raises the same land.
//! - **Levels:** layer k (1 the first above the backer) is the land above
//!   the k-th of `levels` heights between the window's lowest and highest
//!   ground: the same height apart, as on a map, or some way (`even`) toward
//!   the heights at which every layer shows as much of the window as the
//!   next. At even heights a stack's lowest and highest layers show little.
//! - **Islands:** a layer may be several pieces (a peak, a ridge cut off
//!   by a saddle); each rests on the layer below. To make sure, every
//!   layer's land is kept a step (0.8 mm) inside the layer below's,
//!   which also leaves a visible terrace and a glue margin at every edge.
//! - **Cut clean:** channels narrower than the gap rule are closed, parts
//!   thinner than the wood's width rule opened away, and specks smaller
//!   than a few walls dropped, layer by layer from the back, so a layer is
//!   cleaned before the next is fitted inside it.
//! - **Guides:** each layer is scored with the outline of the land on the
//!   layer above, so the islands go back where they belong when glued.
//!
//! Lengths are µm; the piece is centred on (0, 0), y down.

use crate::family::Grain;
use crate::field::Grid;
use crate::recent::Recent;
use ll_core::geom::Contour;
use ll_core::ops::{Bool, OpError, Shape, boolean, offset, total_area2};
use std::sync::{Arc, Mutex, PoisonError};

/// A topographic layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// Pattern diameter, µm.
    pub diameter: i32,
    /// Solid rim, µm.
    pub rim: i32,
    /// This layer's level, 1 the lowest above the backer.
    pub level: u32,
    /// Levels in the stack.
    pub levels: u32,
    /// How far the levels go for steps of the same width instead of the same
    /// height, ‰: 0 not at all, 1000 all the way.
    pub even: u32,
    /// The terrain: the same seed raises the same land.
    pub seed: u64,
    /// Wall, µm.
    pub wall: i32,
}

/// How far each layer's land stays inside the layer below's, µm.
pub const STEP_IN: i32 = 800;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        #[expect(clippy::cast_precision_loss, reason = "53 bits of a uniform")]
        let u = (z >> 11) as f64 / (1_u64 << 53) as f64;
        u
    }
}

/// Value noise lattice: `N` × `N` random heights, wrapped.
const N: usize = 64;

/// The seeded terrain: its height at (u, v) (the window's radius = 1),
/// about 0–1.
struct Noise {
    lattice: Vec<f64>,
    shift: (f64, f64),
}

impl Noise {
    fn new(seed: u64) -> Self {
        let mut rng = Rng(seed ^ 0x70B0_5EED_0000_0001);
        let lattice = (0..N * N).map(|_| rng.next()).collect();
        let shift = (rng.next() * 32.0, rng.next() * 32.0);
        Self { lattice, shift }
    }

    fn value(&self, x: f64, y: f64) -> f64 {
        let (fx, fy) = (libm::floor(x), libm::floor(y));
        let (tx, ty) = (x - fx, y - fy);
        // Smoothstep between lattice points.
        let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "wrapped into the lattice"
        )]
        let at = |i: f64, j: f64| {
            let (i, j) = (
                (i.rem_euclid(N as f64)) as usize,
                (j.rem_euclid(N as f64)) as usize,
            );
            self.lattice[j * N + i]
        };
        let a = at(fx, fy) + (at(fx + 1.0, fy) - at(fx, fy)) * sx;
        let b = at(fx, fy + 1.0) + (at(fx + 1.0, fy + 1.0) - at(fx, fy + 1.0)) * sx;
        a + (b - a) * sy
    }

    fn height(&self, u: f64, v: f64) -> f64 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 2.0, 0.0);
        for _ in 0..5 {
            sum += amp * self.value(u * freq + self.shift.0, v * freq + self.shift.1);
            norm += amp;
            amp *= 0.5;
            freq *= 2.0;
        }
        let d2 = u * u + v * v;
        // A dome falling to the rim: sea at the edge, land inland.
        1.1 * sum / norm + 0.45 * (1.0 - d2)
    }
}

/// A heightmap: real ground (an elevation model), rows north to south,
/// `w` × `h` samples normalised to 0–1.
#[derive(Clone, Debug, PartialEq)]
pub struct Heights {
    w: usize,
    h: usize,
    v: Vec<f64>,
}

/// The largest side a heightmap is kept at (samples): finer ground than a
/// 3 mm layer can show is averaged away, and the project stays small.
pub const HEIGHTS_MAX: usize = 128;

impl Heights {
    /// An ESRI ASCII grid (`.asc`, as elevation downloads come): its header
    /// (`ncols`, `nrows`, optional `nodata_value`; the corner and cell size
    /// are read past) and its rows, north first. Missing cells take the
    /// lowest ground. Averaged down to at most [`HEIGHTS_MAX`] a side.
    ///
    /// # Errors
    /// A header or a value that doesn't read, or too few values.
    pub fn from_asc(text: &str) -> Result<Self, String> {
        let mut words = text.split_whitespace().peekable();
        let (mut w, mut h, mut nodata) = (0_usize, 0_usize, None);
        while let Some(&k) = words.peek() {
            if k.parse::<f64>().is_ok() {
                break;
            }
            let key = k.to_ascii_lowercase();
            words.next();
            let val = words
                .next()
                .ok_or_else(|| format!("`{key}` has no value"))?;
            match key.as_str() {
                "ncols" => w = val.parse().map_err(|_| format!("ncols `{val}`"))?,
                "nrows" => h = val.parse().map_err(|_| format!("nrows `{val}`"))?,
                "nodata_value" => nodata = val.parse::<f64>().ok(),
                _ => {}
            }
        }
        if w < 2 || h < 2 {
            return Err("an elevation grid needs ncols and nrows of at least 2".to_owned());
        }
        let mut v = Vec::with_capacity(w * h);
        for word in words.take(w * h) {
            let x: f64 = word.parse().map_err(|_| format!("value `{word}`"))?;
            v.push(
                if nodata.is_some_and(|n| (x - n).abs() < 1e-9) || !x.is_finite() {
                    f64::NAN
                } else {
                    x
                },
            );
        }
        if v.len() < w * h {
            return Err(format!("{} values for a {w} × {h} grid", v.len()));
        }
        Ok(Self { w, h, v }.normalised().shrunk(HEIGHTS_MAX))
    }

    /// Scaled to 0–1, missing cells at the lowest ground.
    fn normalised(mut self) -> Self {
        let (lo, hi) = self
            .v
            .iter()
            .filter(|x| x.is_finite())
            .fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        let span = (hi - lo).max(1e-9);
        for x in &mut self.v {
            *x = if x.is_finite() { (*x - lo) / span } else { 0.0 };
        }
        self
    }

    /// Averaged down by whole blocks to at most `most` a side.
    fn shrunk(self, most: usize) -> Self {
        let k = self.w.max(self.h).div_ceil(most.max(2)).max(1);
        if k == 1 {
            return self;
        }
        let (w, h) = (self.w / k, self.h / k);
        let mut v = Vec::with_capacity(w * h);
        for j in 0..h {
            for i in 0..w {
                let mut sum = 0.0;
                for y in 0..k {
                    for x in 0..k {
                        sum += self.v[(j * k + y) * self.w + i * k + x];
                    }
                }
                #[expect(clippy::cast_precision_loss, reason = "a block of a few cells")]
                v.push(sum / (k * k) as f64);
            }
        }
        Self { w, h, v }
    }

    /// From samples (`w` × `h`, rows top first; any scale), normalised to
    /// 0–1 and averaged down to at most `most` a side: a photo's
    /// brightness, say.
    #[must_use]
    pub fn from_samples(w: usize, h: usize, v: Vec<f64>, most: usize) -> Option<Self> {
        (w >= 2 && h >= 2 && v.len() == w * h).then(|| Self { w, h, v }.normalised().shrunk(most))
    }

    /// From samples already 0–1 (a mask: kept as they are, not stretched
    /// to the full range), averaged down to at most `most` a side.
    #[must_use]
    pub fn from_levels(w: usize, h: usize, v: Vec<f64>, most: usize) -> Option<Self> {
        (w >= 2 && h >= 2 && v.len() == w * h).then(|| {
            Self {
                w,
                h,
                v: v.into_iter().map(|x| x.clamp(0.0, 1.0)).collect(),
            }
            .shrunk(most)
        })
    }

    /// The value below which share `q` (0–1) of the samples inside the
    /// window's circle lie.
    #[must_use]
    pub fn quantile(&self, q: f64) -> f64 {
        let mut inside: Vec<f64> = Vec::new();
        let n = 64;
        for j in 0..=n {
            for i in 0..=n {
                let (u, v) = (
                    2.0 * f64::from(i) / f64::from(n) - 1.0,
                    2.0 * f64::from(j) / f64::from(n) - 1.0,
                );
                if u * u + v * v <= 1.0 {
                    inside.push(self.at(u, v));
                }
            }
        }
        inside.sort_by(f64::total_cmp);
        share_under(&inside, q)
    }

    /// The grid stretched to `n` × `n` samples (rows top first), each read
    /// at its cell's middle: a depth map to look at whatever the photo's
    /// shape.
    #[must_use]
    pub fn square_samples(&self, n: usize) -> Vec<f64> {
        let mut out = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                #[expect(clippy::cast_precision_loss, reason = "a small grid")]
                let (fx, fy) = ((i as f64 + 0.5) / n as f64, (j as f64 + 0.5) / n as f64);
                out.push(self.rel(fx, fy));
            }
        }
        out
    }

    /// The value at (`fx`, `fy`), each 0–1 across the grid (bilinear).
    fn rel(&self, fx: f64, fy: f64) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "a grid's sides")]
        let (gx, gy) = (
            fx.clamp(0.0, 1.0) * (self.w - 1) as f64,
            fy.clamp(0.0, 1.0) * (self.h - 1) as f64,
        );
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "inside the grid"
        )]
        let (i, j) = (
            (gx.floor() as usize).min(self.w - 2),
            (gy.floor() as usize).min(self.h - 2),
        );
        #[expect(clippy::cast_precision_loss, reason = "grid indices")]
        let (tx, ty) = (gx - i as f64, gy - j as f64);
        let at = |x: usize, y: usize| self.v[y * self.w + x];
        let a = at(i, j) + (at(i + 1, j) - at(i, j)) * tx;
        let b = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * tx;
        a + (b - a) * ty
    }

    /// Each sample replaced by its rank among all of them, 0–1 (lowest 0,
    /// highest 1; ties in grid order): the same ordering, spread evenly
    /// over the range, so two fields mixed by weight count by order, not
    /// by how their values happen to bunch.
    #[must_use]
    pub fn equalised(&self) -> Self {
        let n = self.v.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| self.v[a].total_cmp(&self.v[b]).then(a.cmp(&b)));
        let mut v = vec![0.0; n];
        #[expect(clippy::cast_precision_loss, reason = "a grid's sample count")]
        let last = n.saturating_sub(1).max(1) as f64;
        for (rank, &k) in order.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a grid's sample count")]
            let r = rank as f64;
            v[k] = r / last;
        }
        Self {
            w: self.w,
            h: self.h,
            v,
        }
    }

    /// Each sample as `f(value, other)`, `other` read from `mask` at the
    /// same place across the picture (the two stretched to fit).
    #[must_use]
    pub fn with_mask(&self, mask: &Self, f: impl Fn(f64, f64) -> f64) -> Self {
        let mut v = Vec::with_capacity(self.v.len());
        for j in 0..self.h {
            for i in 0..self.w {
                #[expect(clippy::cast_precision_loss, reason = "grid indices")]
                let (fx, fy) = (
                    i as f64 / (self.w - 1) as f64,
                    j as f64 / (self.h - 1) as f64,
                );
                v.push(f(self.v[j * self.w + i], mask.rel(fx, fy)));
            }
        }
        Self {
            w: self.w,
            h: self.h,
            v,
        }
    }

    /// As a band parameter's text: `w h` then each sample 0–9999.
    #[must_use]
    pub fn encode(&self) -> String {
        let mut s = format!("{} {}", self.w, self.h);
        for &x in &self.v {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0–9999"
            )]
            let q = (x.clamp(0.0, 1.0) * 9_999.0).round() as u32;
            s.push(' ');
            s.push_str(&q.to_string());
        }
        s
    }

    /// From [`Heights::encode`]'s text.
    #[must_use]
    pub fn decode(text: &str) -> Option<Self> {
        let mut it = text.split_whitespace();
        let w: usize = it.next()?.parse().ok()?;
        let h: usize = it.next()?.parse().ok()?;
        let v: Vec<f64> = it
            .map(|x| x.parse::<u32>().ok().map(|q| f64::from(q) / 9_999.0))
            .collect::<Option<_>>()?;
        (w >= 2 && h >= 2 && v.len() == w * h).then_some(Self { w, h, v })
    }

    /// The height at (u, v) (the window's radius = 1, v down = south): the
    /// grid's centre at the window's, its shorter side across the window,
    /// bilinear between samples; off the grid, the lowest ground.
    #[must_use]
    pub fn at(&self, u: f64, v: f64) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "a grid's sides")]
        let (w, h) = (self.w as f64, self.h as f64);
        let s = (w.min(h) - 1.0) / 2.0;
        let (gx, gy) = ((w - 1.0) / 2.0 + u * s, (h - 1.0) / 2.0 + v * s);
        if gx < 0.0 || gy < 0.0 || gx > w - 1.0 || gy > h - 1.0 {
            return 0.0;
        }
        self.sample(gx, gy)
    }

    /// The height at `p` in a window that goes `half` either way from (0, 0)
    /// (any unit, y down): the grid's centre at the window's, and no larger
    /// than it takes to cover all of it. Off the grid, as at its edge.
    #[must_use]
    pub fn over(&self, half: (f64, f64), p: (f64, f64)) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "a grid's sides")]
        let (x, y) = ((self.w - 1) as f64 / 2.0, (self.h - 1) as f64 / 2.0);
        let s = (x / half.0.max(1e-9)).min(y / half.1.max(1e-9));
        self.sample(
            (x + p.0 * s).clamp(0.0, 2.0 * x),
            (y + p.1 * s).clamp(0.0, 2.0 * y),
        )
    }

    /// It, laid over such a window ([`Self::over`]) inside a circle `r` in
    /// radius, for [`Self::at`] to read there.
    #[must_use]
    pub fn laid(&self, half: (f64, f64), r: f64) -> Self {
        /// Samples a side: about as fine as any grid that's kept.
        const N: usize = 257;
        let mut v = Vec::with_capacity(N * N);
        #[expect(clippy::cast_precision_loss, reason = "a few hundred samples")]
        let at = |k: usize| r * (2.0 * k as f64 / (N - 1) as f64 - 1.0);
        for j in 0..N {
            v.extend((0..N).map(|i| self.over(half, (at(i), at(j)))));
        }
        Self { w: N, h: N, v }
    }

    /// The height at column `gx` and row `gy`, on the grid.
    fn sample(&self, gx: f64, gy: f64) -> f64 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "inside the grid"
        )]
        let (i, j) = (
            (gx.floor() as usize).min(self.w - 2),
            (gy.floor() as usize).min(self.h - 2),
        );
        #[expect(clippy::cast_precision_loss, reason = "grid indices")]
        let (tx, ty) = (gx - i as f64, gy - j as f64);
        let at = |x: usize, y: usize| self.v[y * self.w + x];
        let a = at(i, j) + (at(i + 1, j) - at(i, j)) * tx;
        let b = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * tx;
        a + (b - a) * ty
    }
}

/// The value below which share `q` (0–1) of `sorted` lies.
pub(crate) fn share_under(sorted: &[f64], q: f64) -> f64 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index into a few thousand samples"
    )]
    let k = ((sorted.len().saturating_sub(1)) as f64 * q.clamp(0.0, 1.0)).round() as usize;
    sorted.get(k).copied().unwrap_or(0.5)
}

/// The ground: the seeded island, or real ground from a heightmap.
enum Ground<'a> {
    Noise(Noise),
    Heights(&'a Heights),
}

impl Ground<'_> {
    fn height(&self, u: f64, v: f64) -> f64 {
        match self {
            Ground::Noise(n) => n.height(u, v),
            Ground::Heights(h) => h.at(u, v),
        }
    }
}

/// The coastlines of a layer's land (joined to the frame ring outside
/// the window of radius `r`) as contours: every ring but the frame's own,
/// which lies outside the window.
fn outlines(shapes: &[Shape], r: f64) -> Vec<Contour> {
    shapes
        .iter()
        .flatten()
        .filter(|ring| {
            ring.iter()
                .all(|p| libm::hypot(f64::from(p.x), f64::from(p.y)) <= r + 1_000.0)
        })
        .filter_map(|ring| Contour::polygon(ring))
        .collect()
}

/// A relief's land, made level by level from the back as it's asked for:
/// each level is fitted inside the one below.
struct Lands {
    spec: Spec,
    min_gap: i32,
    grain: Grain,
    tol: i32,
    /// The ground's depth (so the land is what's under a level).
    grid: Grid,
    /// The window's lowest and highest ground.
    lo: f64,
    hi: f64,
    /// The heights of places spread evenly over the window, lowest first.
    ground: Vec<f64>,
    window: Vec<Shape>,
    frame: Vec<Shape>,
    /// Index 0 the window, k the land above level k.
    made: Vec<Arc<Vec<Shape>>>,
}

/// What a relief's land is made from: its spec (but for the level), its
/// ground, the gap, the wood and the tolerance.
type LandKey = (Spec, Option<Heights>, i32, Grain, i32);

/// The reliefs asked for last. Every layer needs the land of all the ones
/// behind it, so they share it.
static LANDS: Recent<LandKey, Result<Arc<Mutex<Lands>>, OpError>> = Recent::new(12);

impl Lands {
    fn new(
        spec: &Spec,
        heights: Option<&Heights>,
        min_gap: i32,
        grain: &Grain,
        tol: i32,
    ) -> Result<Self, OpError> {
        let r = f64::from(spec.diameter / 2 - spec.rim);
        let t = heights.map_or_else(|| Ground::Noise(Noise::new(spec.seed)), Ground::Heights);
        let step = (r / 120.0).max(400.0);
        let grid = Grid::sample((-r, -r), (r, r), step, |x, y| -t.height(x / r, y / r));
        // The window's lowest and highest ground, from the samples.
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        let mut ground = Vec::new();
        let n = 48;
        for j in 0..=n {
            for i in 0..=n {
                let (u, v) = (
                    2.0 * f64::from(i) / f64::from(n) - 1.0,
                    2.0 * f64::from(j) / f64::from(n) - 1.0,
                );
                if u * u + v * v <= 1.0 {
                    let h = t.height(u, v);
                    lo = lo.min(h);
                    hi = hi.max(h);
                    ground.push(h);
                }
            }
        }
        ground.sort_by(f64::total_cmp);
        let window = vec![crate::tidy::circle(r)];
        // A ring of frame round the window, as the shared clean-up adds: land
        // reaching the edge joins the rim (which every layer keeps) rather
        // than leaving a sliver of sea along it.
        let outer = vec![crate::tidy::circle(
            r + 4.0 * f64::from(spec.wall + min_gap),
        )];
        let frame = boolean(&outer, &window, Bool::Difference)?;
        Ok(Self {
            spec: *spec,
            min_gap,
            grain: *grain,
            tol,
            grid,
            lo,
            hi,
            ground,
            window,
            frame,
            made: vec![Arc::new(outer)],
        })
    }

    /// The land above level `k` (0 the window's), or none past the last.
    fn level(&mut self, k: u32) -> Result<Option<Arc<Vec<Shape>>>, OpError> {
        let levels = self.spec.levels.max(1);
        if k > levels {
            return Ok(None);
        }
        let at = usize::try_from(k).unwrap_or(0);
        while self.made.len() <= at {
            let next = u32::try_from(self.made.len()).unwrap_or(k);
            let land = self.make(next, levels)?;
            self.made.push(Arc::new(land));
        }
        Ok(self.made.get(at).cloned())
    }

    /// How high level `k` of `levels` is.
    fn height(&self, k: u32, levels: u32) -> f64 {
        let high = self.lo + (self.hi - self.lo) * f64::from(k) / f64::from(levels + 1);
        if self.spec.even == 0 {
            return high;
        }
        // The height that k of every `levels + 1` places are under.
        let part = |n: u32| usize::try_from(n).unwrap_or(1);
        let at = self.ground.len().saturating_sub(1) * part(k) / part(levels + 1);
        let wide = self.ground.get(at).copied().unwrap_or(high);
        high + (wide - high) * f64::from(self.spec.even.min(1_000)) / 1_000.0
    }

    /// The land above level `k`, cleaned and a step inside the one below.
    fn make(&self, k: u32, levels: u32) -> Result<Vec<Shape>, OpError> {
        let (tol, wall) = (self.tol, self.spec.wall);
        let half_gap = self.min_gap / 2 + crate::tidy::past(tol);
        // Specks under four walls square aren't worth a piece.
        let least = 4 * i64::from(wall) * i64::from(wall);
        let h = self.height(k, levels);
        let raw = crate::field::region(&self.grid.loops(-h, None), f64::from(tol))?;
        let below = self.made.last().map_or(&[][..], |l| l.as_slice());
        let inside = offset(below, -STEP_IN, tol)?;
        let mut land = boolean(
            &boolean(
                &boolean(&raw, &self.window, Bool::Intersect)?,
                &inside,
                Bool::Intersect,
            )?,
            &self.frame,
            Bool::Union,
        )?;
        // Close narrow channels, open thin necks (the opening last), then
        // fit inside the layer below again.
        land = offset(&offset(&land, half_gap, tol)?, -half_gap, tol)?;
        land = crate::landscape::open_land(&land, wall, &self.grain, tol)?;
        land = boolean(
            &boolean(&land, &inside, Bool::Intersect)?,
            &self.frame,
            Bool::Union,
        )?;
        land = crate::landscape::open_land(&land, wall, &self.grain, tol)?;
        // Fill the notches the opening leaves (as the drawn styles do).
        land = crate::tidy::settle(&land, wall, self.min_gap, &self.grain, tol)?;
        land.retain(|p| total_area2(std::slice::from_ref(p)) / 2 >= least);
        Ok(land)
    }
}

/// The land above each of the levels `k`, those there are.
fn lands<const L: usize>(
    spec: &Spec,
    heights: Option<&Heights>,
    levels: [u32; L],
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<[Option<Arc<Vec<Shape>>>; L], OpError> {
    let every = Spec { level: 0, ..*spec };
    let relief = LANDS.get((every, heights.cloned(), min_gap, *grain, tol), || {
        Lands::new(&every, heights, min_gap, grain, tol).map(|l| Arc::new(Mutex::new(l)))
    })?;
    let mut relief = relief.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = core::array::from_fn(|_| None);
    for (land, k) in out.iter_mut().zip(levels) {
        *land = relief.level(k)?;
    }
    Ok(out)
}

/// The layer's holes (the window less its land) and its guides (the
/// outline of the land on the layer above).
///
/// # Errors
/// A geometry failure.
pub fn layer(
    spec: &Spec,
    heights: Option<&Heights>,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<(Vec<Shape>, Vec<Contour>), OpError> {
    let k = spec.level.clamp(1, spec.levels.max(1));
    let [own, above] = lands(spec, heights, [k, k + 1], min_gap, grain, tol)?;
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let window = vec![crate::tidy::circle(r)];
    let holes = boolean(&window, &own.unwrap_or_default(), Bool::Difference)?;
    let guides = above.map(|l| outlines(&l, r)).unwrap_or_default();
    Ok((holes, guides))
}

/// The outline of the land at `spec.level`: the backer's guides.
///
/// # Errors
/// A geometry failure.
pub fn guides(
    spec: &Spec,
    heights: Option<&Heights>,
    min_gap: i32,
    grain: &Grain,
    tol: i32,
) -> Result<Vec<Contour>, OpError> {
    let k = spec.level.clamp(1, spec.levels.max(1));
    let r = f64::from(spec.diameter / 2 - spec.rim);
    let [land] = lands(spec, heights, [k], min_gap, grain, tol)?;
    Ok(land.map(|l| outlines(&l, r)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(level: u32) -> Spec {
        Spec {
            diameter: 200_000,
            rim: 18_000,
            level,
            levels: 6,
            even: 0,
            seed: 11,
            wall: 2_500,
        }
    }

    #[test]
    fn each_layer_rests_on_the_one_below() {
        let l = lands(
            &spec(6),
            None,
            [0, 1, 2, 3, 4, 5, 6, 7],
            2_500,
            &Grain::PLY,
            10,
        )
        .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(l[7].is_none(), "nothing above the last level");
        let l: Vec<_> = l.into_iter().flatten().collect();
        assert_eq!(l.len(), 7);
        let area = |s: &[Shape]| total_area2(s);
        for k in 1..l.len() {
            // Shrinking upward, and every piece inside the layer below
            // with the step to spare.
            assert!(area(&l[k]) <= area(&l[k - 1]), "level {k}");
            // (Away from the rim: there the land joins the frame, which
            // rests on the rim below.)
            let room = offset(&l[k - 1], -STEP_IN + 20, 10).unwrap_or_else(|e| unreachable!("{e}"));
            let inner = vec![crate::tidy::circle(70_000.0)];
            let mine =
                boolean(&l[k], &inner, Bool::Intersect).unwrap_or_else(|e| unreachable!("{e}"));
            let out =
                boolean(&mine, &room, Bool::Difference).unwrap_or_else(|e| unreachable!("{e}"));
            assert!(area(&out) < area(&mine) / 1_000 + 1, "level {k} overhangs");
        }
        assert!(!l[1].is_empty() && area(&l[1]) > 0, "there is land");
        // The same seed, the same land, whichever layer asks for it first.
        let mut fresh = Lands::new(&spec(0), None, 2_500, &Grain::PLY, 10)
            .unwrap_or_else(|e| unreachable!("{e}"));
        for k in [5, 2, 6] {
            let again = fresh.level(k).unwrap_or_else(|e| unreachable!("{e}"));
            assert_eq!(
                again.as_deref(),
                usize::try_from(k).ok().and_then(|i| l.get(i)).map(|l| &**l),
                "level {k}"
            );
        }
        // The guides are the next layer's outline.
        let (_, g) =
            layer(&spec(2), None, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(
            g,
            guides(&spec(3), None, 2_500, &Grain::PLY, 10).unwrap_or_else(|e| unreachable!("{e}"))
        );
        assert!(!g.is_empty());
    }

    #[test]
    fn even_steps_show_as_much_of_every_layer() {
        // What each layer shows of the window, the backer first, ‰.
        let shows = |even: u32| -> Vec<i64> {
            let spec = Spec { even, ..spec(6) };
            let levels = [1, 2, 3, 4, 5, 6];
            let l = lands(&spec, None, levels, 2_500, &Grain::PLY, 10)
                .unwrap_or_else(|e| unreachable!("{e}"));
            let window = vec![crate::tidy::circle(82_000.0)];
            let whole = total_area2(&window);
            let inside = |land: &[Shape]| {
                boolean(land, &window, Bool::Intersect).map_or(0, |l| total_area2(&l))
            };
            let mut land = vec![whole];
            land.extend(l.iter().flatten().map(|l| inside(l)));
            land.push(0);
            land.windows(2)
                .map(|w| (w[0] - w[1]) * 1_000 / whole)
                .collect()
        };
        let (high, wide) = (shows(0), shows(1_000));
        assert_eq!((high.len(), wide.len()), (7, 7));
        let spread = |s: &[i64]| s.iter().max().unwrap_or(&0) - s.iter().min().unwrap_or(&0);
        assert!(spread(&high) > 150, "at even heights: {high:?}");
        assert!(spread(&wide) < 40, "at even widths: {wide:?}");
        // Between the two, between them.
        let some = spread(&shows(600));
        assert!(spread(&wide) < some && some < spread(&high), "{some}");
    }

    #[test]
    fn an_elevation_grid_reads_and_round_trips() {
        // A 6 × 5 grid: a ridge running north–south, a missing cell.
        let asc = "ncols 6\nnrows 5\nxllcorner 0\nyllcorner 0\ncellsize 30\nNODATA_value -9999\n\
                   1 5 9 9 5 1\n1 5 9 9 5 1\n1 5 9 9 5 -9999\n1 5 9 9 5 1\n1 5 9 9 5 1\n";
        let h = Heights::from_asc(asc).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!((h.w, h.h), (6, 5));
        // Highest along the ridge, lowest at the sides and the gap.
        assert!(h.at(0.0, 0.0) > 0.99);
        assert!(h.at(-1.0, 0.0) < 0.6);
        assert_eq!(
            Heights::decode(&h.encode()).map(|d| (d.w, d.h)),
            Some((6, 5))
        );
        assert!(Heights::from_asc("ncols 6\nnrows 5\n1 2 3").is_err());
        // A ridge's land: a layer cut from it is one band across the window.
        let (holes, _) = layer(&spec(3), Some(&h), 2_500, &Grain::PLY, 10)
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert!(!holes.is_empty());
    }
}
