//! Deals the parts of a picture that a stack's layers share (a window's
//! regions, a tiling's tiles) out among those layers, so that each has about
//! as much to show as the next, and parts side by side are on different ones.
//!
//! A few draws by chance, each bettered by moving one part at a time or
//! swapping two for as long as that helps; one of the best of them is taken,
//! by chance too, so that another roll is another draw where there's a choice.

use ll_model::rng::Rng;

/// A part to be dealt out.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    /// The ways to deal it out.
    pub(crate) ways: Vec<Way>,
    /// The parts beside it.
    pub(crate) beside: Vec<usize>,
}

/// One way to deal a part out.
#[derive(Clone, Debug)]
pub(crate) struct Way {
    /// The layer it's on.
    pub(crate) on: usize,
    /// How much each layer shows of it then: its own shows it, those in front
    /// a step round it. Nothing at all where it can't be on that one.
    pub(crate) shows: Vec<f64>,
    /// How much worse it looks than its best way, in terms of [`lack`].
    pub(crate) worse: f64,
}

impl Part {
    /// A part that can be on each layer in one way, by what they show of it.
    pub(crate) fn by_layer(shows: Vec<Vec<f64>>, beside: Vec<usize>) -> Self {
        let way = |(on, shows)| Way {
            on,
            shows,
            worse: 0.0,
        };
        Self {
            ways: shows.into_iter().enumerate().map(way).collect(),
            beside,
        }
    }

    /// Whether it can be dealt out by way `w`.
    fn fits(&self, w: usize) -> bool {
        self.ways.get(w).is_some_and(|w| !w.shows.is_empty())
    }
}

/// How many draws are tried.
const DRAWS: u32 = 12;

/// How much worse than the best of them a draw may be to be as good: about
/// what it costs when one layer has a sixth less to show than it should.
const NEARLY: f64 = 0.15;

/// How many rounds of moves and swaps a draw is bettered for at most.
const ROUNDS: u32 = 40;

/// Which of its ways each part is dealt out by, by the roll of `seed`; `None`
/// for one that can be on no layer.
pub(crate) fn deal(parts: &[Part], seed: u64) -> Vec<Option<usize>> {
    let mut rng = Rng::new(seed);
    let mut one_of = |n: usize| {
        let most = u64::try_from(n).unwrap_or(1).max(1);
        usize::try_from(rng.below(most)).unwrap_or(0)
    };
    let mut drawn: Vec<(f64, Vec<Option<usize>>)> = Vec::new();
    for _ in 0..DRAWS {
        let mut on: Vec<Option<usize>> = parts
            .iter()
            .map(|p| {
                let can: Vec<usize> = (0..p.ways.len()).filter(|&w| p.fits(w)).collect();
                can.get(one_of(can.len())).copied()
            })
            .collect();
        drawn.push((better(parts, &mut on), on));
    }
    let best = drawn.iter().map(|d| d.0).fold(f64::MIN, f64::max);
    drawn.retain(|d| d.0 >= best - NEARLY);
    // Each once, however often it was drawn.
    drawn.sort_by(|a, b| a.1.cmp(&b.1));
    drawn.dedup_by(|a, b| a.1 == b.1);
    drawn.swap_remove(one_of(drawn.len())).1
}

/// Moves one part or swaps two until nothing gains by it; the score then.
fn better(parts: &[Part], on: &mut [Option<usize>]) -> f64 {
    let mut now = score(parts, on);
    for _ in 0..ROUNDS {
        let before = now;
        for a in 0..parts.len() {
            if on[a].is_none() {
                continue;
            }
            for w in 0..parts[a].ways.len() {
                if parts[a].fits(w) && on[a] != Some(w) {
                    let back = on[a].replace(w);
                    let then = score(parts, on);
                    if then > now + 1e-9 {
                        now = then;
                    } else {
                        on[a] = back;
                    }
                }
            }
            for b in a + 1..parts.len() {
                let (Some(x), Some(y)) = (on[a], on[b]) else {
                    continue;
                };
                if x == y || !parts[a].fits(y) || !parts[b].fits(x) {
                    continue;
                }
                on.swap(a, b);
                let then = score(parts, on);
                if then > now + 1e-9 {
                    now = then;
                } else {
                    on.swap(a, b);
                }
            }
        }
        if now <= before {
            break;
        }
    }
    now
}

/// The higher the better: worse the less a layer has to show ([`lack`]), worse
/// for every two parts side by side on one layer, and by what each part's way
/// costs.
fn score(parts: &[Part], on: &[Option<usize>]) -> f64 {
    let mut shows: Vec<f64> = Vec::new();
    let mut together = 0_u32;
    let mut worse = 0.0;
    let way = |k: usize| parts.get(k)?.ways.get((*on.get(k)?)?);
    for (k, p) in parts.iter().enumerate() {
        let Some(own) = way(k) else { continue };
        shows.resize(shows.len().max(own.shows.len()), 0.0);
        for (all, one) in shows.iter_mut().zip(&own.shows) {
            *all += one;
        }
        worse += own.worse;
        for &b in &p.beside {
            together += u32::from(way(b).is_some_and(|w| w.on == own.on));
        }
    }
    // Each pair is met from both sides.
    -lack(&shows) - 0.1 * f64::from(together) - worse
}

/// How far the layers that show `shows`, front to back, are from each showing
/// its fair share: the higher the worse, what one lacks counting far more
/// than what another has to spare.
pub(crate) fn lack(shows: &[f64]) -> f64 {
    // What there would be for each if they all had the same, and a third more
    // of the front one, a third less of the back one: the shallow parts are
    // the light ones.
    let few = |n: usize| f64::from(u32::try_from(n.max(1)).unwrap_or(u32::MAX));
    let even = shows.iter().sum::<f64>().max(1.0) / few(shows.len());
    let last = few(shows.len().saturating_sub(1));
    (0_u32..)
        .zip(shows)
        .map(|(l, s)| {
            let fair = even * (4.0 - 2.0 * f64::from(l) / last) / 3.0;
            1.0 / (s / fair + 0.1)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of `n` parts, each a tenth smaller than the last, that lose a
    /// tenth to each layer in front of the one they're on.
    fn row(n: usize, layers: usize) -> Vec<Part> {
        (0..n)
            .map(|k| {
                let whole = 1_000.0 * libm::pow(0.9, f64::from(u32::try_from(k).unwrap()));
                let on = |l: usize| {
                    let mut left = whole;
                    let mut shows = vec![0.0; layers];
                    for step in shows.iter_mut().take(l) {
                        *step = left / 10.0;
                        left -= *step;
                    }
                    shows[l] = left;
                    shows
                };
                let near = [k.checked_sub(1), (k + 1 < n).then_some(k + 1)];
                Part::by_layer(
                    (0..layers).map(on).collect(),
                    near.into_iter().flatten().collect(),
                )
            })
            .collect()
    }

    #[test]
    fn every_layer_gets_as_much_as_the_next_and_neighbours_differ() {
        for layers in [2, 4, 6] {
            let parts = row(14, layers);
            let on = deal(&parts, 7);
            let mut shows = vec![0.0; layers];
            for (p, l) in parts.iter().zip(&on) {
                for (all, one) in shows.iter_mut().zip(&p.ways[l.unwrap()].shows) {
                    *all += one;
                }
            }
            let least = shows.iter().copied().fold(f64::MAX, f64::min);
            let most = shows.iter().copied().fold(0.0, f64::max);
            assert!(least > 0.45 * most, "{layers}: {shows:?}");
            assert!(on.windows(2).all(|w| w[0] != w[1]), "{layers}: {on:?}");
            // The same roll deals the same, another one something else, as far
            // as there's a choice (two layers can only take turns).
            assert_eq!(deal(&parts, 7), on);
            let mut ways: Vec<Vec<Option<usize>>> = (0..20).map(|s| deal(&parts, s)).collect();
            ways.sort();
            ways.dedup();
            assert!(ways.len() >= if layers == 2 { 2 } else { 10 }, "{ways:?}");
        }
    }

    #[test]
    fn a_part_is_only_where_it_can_be() {
        let mut parts = row(6, 3);
        parts[2].ways[0].shows = vec![500.0, 0.0, 0.0];
        for (part, from) in [(2, 1), (4, 0)] {
            for way in &mut parts[part].ways[from..] {
                way.shows.clear();
            }
        }
        for seed in 0..20 {
            let on = deal(&parts, seed);
            assert_eq!((on[2], on[4]), (Some(0), None), "{seed}");
        }
        assert!(deal(&[], 1).is_empty());
    }
}
