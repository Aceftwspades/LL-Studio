//! `folk`: folk paper-cut presets (PLAN §4's folk paper-cut row, M3a),
//! each a [`crate::sdf`] shape cut as windows, drawn for a 200 mm piece and
//! scaled to the one it's on, and each crediting the tradition it comes
//! from.
//!
//! The motifs are built from a few pieces written out as expressions: a
//! leaf (two discs' lens), a heart (a square on its corner with a disc on
//! each upper side), a crescent (a disc less a smaller one set off to one
//! side) and a tulip (three leaves fanned). Mirror-cut traditions use
//! `mirror(…)`, the expression's left half drawn as the right's image, as
//! a sheet folded once is cut; radial ones use `polar(n, …)`, as a sheet
//! folded into a wedge.

use core::fmt::Write as _;

/// A preset: its name, the tradition credited, and the expression.
#[derive(Clone, Copy, Debug)]
pub struct Preset {
    /// The name `--folk` and the `folk` parameter take.
    pub name: &'static str,
    /// The tradition it follows, credited wherever it's offered.
    pub credit: &'static str,
    /// Builds the expression for a 200 mm piece.
    build: fn() -> String,
}

impl Preset {
    /// The expression for a 200 mm piece.
    pub fn expression(&self) -> String {
        (self.build)()
    }
}

/// A leaf `l` mm long along x and `w` wide: the lens where two discs
/// overlap.
fn leaf(l: f64, w: f64) -> String {
    let h = w / 2.0;
    let r = (l * l / 4.0 + h * h) / (2.0 * h);
    let o = r - h;
    format!(
        "intersect(move(0, {o:.3}, circle({r:.3})), move(0, {:.3}, circle({r:.3})))",
        -o
    )
}

/// A heart `s` mm across its square, point down: the square on its corner
/// with a disc on each upper side.
fn heart(s: f64) -> String {
    let d = s / (2.0 * core::f64::consts::SQRT_2);
    format!(
        "union(turn(45, box({s}, {s})), move({:.3}, {d:.3}, circle({})), move({d:.3}, {d:.3}, circle({})))",
        -d,
        s / 2.0,
        s / 2.0
    )
}

/// A crescent opening toward +x: a disc of radius `r` less one of 0.85 r
/// set `t` mm off.
fn crescent(r: f64, t: f64) -> String {
    format!(
        "subtract(circle({r}), move({t}, 0, circle({:.3})))",
        0.85 * r
    )
}

/// A tulip `s` mm tall, standing up: a leaf up the middle and two shorter
/// ones fanned out to the sides.
fn tulip(s: f64) -> String {
    let side = leaf(1.2 * s, 0.5 * s);
    format!(
        "union(turn(90, {}), move({:.2}, {:.2}, turn(130, {side})), move({:.2}, {:.2}, turn(50, {side})))",
        leaf(1.6 * s, 0.7 * s),
        -0.35 * s,
        -0.2 * s,
        0.35 * s,
        -0.2 * s
    )
}

/// Łowicz: rings of leaves and dots round an eight-pointed star.
fn lowicz() -> String {
    format!(
        "union(star(8, 13, 6), polar(8, move(31, 0, {})), polar(8, turn(22.5, move(36, 0, circle(4)))), \
         polar(16, move(52, 0, {})), polar(16, turn(11.25, move(60, 0, circle(3)))), polar(24, move(73, 0, {})))",
        leaf(26.0, 10.0),
        leaf(14.0, 6.0),
        leaf(16.0, 6.0)
    )
}

/// Kurpie: a leluja, a tree of life cut from one fold, with hearts and
/// dots beside it.
fn kurpie() -> String {
    let mut s = String::from("mirror(union(line(0, -66, 0, 70, 4)");
    for (x, y, a, l, w) in [
        (15.0, -46.0, 30.0, 26.0, 10.0),
        (19.0, -20.0, 22.0, 32.0, 12.0),
        (17.0, 6.0, 18.0, 28.0, 10.0),
        (13.0, 30.0, 40.0, 22.0, 9.0),
        (9.0, 52.0, 60.0, 16.0, 7.0),
    ] {
        let _ = write!(s, ", move({x}, {y}, turn({a}, {}))", leaf(l, w));
    }
    let _ = write!(
        s,
        ", move(40, 44, {}), move(48, -6, circle(4.5)), move(42, -52, circle(4.5)), \
         move(30, 64, circle(3.5)), move(52, 22, circle(3.5))))",
        heart(10.0)
    );
    s
}

/// Jianzhi: a window flower of crescent moons, leaves and a ring of
/// sawtooth triangles round an eight-pointed star.
fn jianzhi() -> String {
    format!(
        "union(star(8, 12, 5.5), polar(8, move(26, 0, turn(180, {}))), polar(12, move(45, 0, {})), \
         polar(24, move(61, 0, turn(180, polygon(3, 5.5)))), polar(12, turn(15, move(74, 0, turn(180, {})))))",
        crescent(8.0, 5.0),
        leaf(22.0, 9.0),
        crescent(7.5, 4.5)
    )
}

/// Papel picado: a repeat of flowers and small stars on a square grid,
/// as a folded banner is punched.
fn picado() -> String {
    format!(
        "grid(34, 34, union(circle(6), polar(4, move(12, 0, {})), move(17, 17, star(4, 7.5, 3.2))))",
        leaf(11.0, 6.5)
    )
}

/// Scherenschnitte: a heart with tulips and smaller hearts round it, cut
/// from one fold.
fn scherenschnitte() -> String {
    format!(
        "mirror(union(move(0, -4, {}), move(0, -50, turn(180, {})), move(36, 28, turn(-10, {})), \
         move(42, -28, turn(-30, {})), move(56, 4, {}), move(18, 56, {}), move(0, 46, star(6, 8, 3.5))))",
        heart(26.0),
        leaf(20.0, 9.0),
        tulip(13.0),
        tulip(11.0),
        heart(10.0),
        heart(9.0)
    )
}

/// Every preset.
pub const PRESETS: [Preset; 5] = [
    Preset {
        name: "lowicz",
        credit: "after Łowicz wycinanki, the layered paper cuts of the Łowicz region of central Poland",
        build: lowicz,
    },
    Preset {
        name: "kurpie",
        credit: "after Kurpie wycinanki, the one-colour paper cuts of the Kurpie region of north-east Poland, here a leluja (tree of life)",
        build: kurpie,
    },
    Preset {
        name: "jianzhi",
        credit: "after jianzhi, Chinese paper cutting, here a window flower with crescent and sawtooth cuts",
        build: jianzhi,
    },
    Preset {
        name: "picado",
        credit: "after papel picado, the punched tissue-paper banners of Mexico",
        build: picado,
    },
    Preset {
        name: "scherenschnitte",
        credit: "after Scherenschnitte, the folded silhouette paper cuts of Switzerland and Germany",
        build: scherenschnitte,
    },
];

/// Every preset's name.
pub const NAMES: [&str; 5] = {
    let mut n = [""; 5];
    let mut i = 0;
    while i < 5 {
        n[i] = PRESETS[i].name;
        i += 1;
    }
    n
};

/// A preset by name.
pub fn preset(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name == name)
}

/// The preset's expression scaled to a piece `diameter` µm across.
pub fn expression(name: &str, diameter: i32) -> Option<String> {
    preset(name).map(|p| {
        format!(
            "scale({}, {})",
            f64::from(diameter) / 200_000.0,
            p.expression()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_parses_credits_its_tradition_and_scales() {
        for p in &PRESETS {
            crate::sdf::parse(&p.expression()).unwrap_or_else(|e| panic!("{}: {e:?}", p.name));
            assert!(p.credit.starts_with("after "), "{}", p.name);
            let e = expression(p.name, 100_000).unwrap();
            assert!(e.starts_with("scale(0.5, "), "{e}");
        }
        assert_eq!(
            NAMES,
            ["lowicz", "kurpie", "jianzhi", "picado", "scherenschnitte"]
        );
        assert!(expression("origami", 200_000).is_none());
    }

    #[test]
    fn the_pieces_have_their_sizes() {
        let at = |e: &str, p: (f64, f64)| {
            crate::sdf::parse(e)
                .unwrap()
                .eval((p.0 * 1e3, p.1 * 1e3), 1e9)
        };
        // A leaf 26 long and 10 wide: its tips and sides on the outline.
        let l = leaf(26.0, 10.0);
        for p in [(13.0, 0.0), (-13.0, 0.0), (0.0, 5.0), (0.0, -5.0)] {
            assert!(at(&l, p).abs() < 1.0, "{p:?}: {}", at(&l, p));
        }
        // A heart's point 0.707 s below its middle, its lobes s/2 + 0.354 s up.
        let h = heart(20.0);
        assert!(at(&h, (0.0, -14.142)).abs() < 1.0);
        assert!(at(&h, (-7.071, 7.071 + 10.0)).abs() < 1.0);
        // A crescent's middle is 0.15 r + t thick: open at its centre.
        let c = crescent(8.0, 5.0);
        assert!(at(&c, (0.0, 0.0)) > 0.0, "the disc's middle is cut away");
        assert!(at(&c, (-7.0, 0.0)) < 0.0, "the crescent's back is solid");
    }
}
