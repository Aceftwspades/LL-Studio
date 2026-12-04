//! How two materials are joined (PLAN §9.2, "Material pairing and
//! joining"): the compatibility matrix that drives each joint's default
//! `join` method, the warnings, and which adhesive to use.
//!
//! PLA and PETG bond poorly to each other (that's why each is the other's
//! support interface), so they're never fused without help. A part whose
//! function *is* a mechanical joint (edge combs, keyhole inserts, clip-in
//! channels, removable parts) is always [`Join::Mechanical`]; a permanent,
//! non-structural bond to wood is [`Join::Adhesive`].

use serde::{Deserialize, Serialize};

/// A material a joint can meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Stuff {
    /// PLA filament.
    Pla,
    /// PETG filament.
    Petg,
    /// ASA filament.
    Asa,
    /// ABS filament.
    Abs,
    /// Polycarbonate filament.
    Pc,
    /// TPU filament (flexible).
    Tpu,
    /// Nylon filament.
    Pa,
    /// Wood: plywood or solid.
    Wood,
    /// Acrylic sheet.
    Acrylic,
}

impl Stuff {
    /// Whether it's a filament (printed).
    #[must_use]
    pub const fn printed(self) -> bool {
        !matches!(self, Self::Wood | Self::Acrylic)
    }

    /// Its name in a sentence.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pla => "PLA",
            Self::Petg => "PETG",
            Self::Asa => "ASA",
            Self::Abs => "ABS",
            Self::Pc => "PC",
            Self::Tpu => "TPU",
            Self::Pa => "nylon",
            Self::Wood => "wood",
            Self::Acrylic => "acrylic",
        }
    }
}

/// How two parts are joined (PLAN §9.2's `join` methods).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Join {
    /// Separate parts held by their shape: slots, clips, press-fits,
    /// slides, screws, magnets.
    Mechanical,
    /// Glued.
    Adhesive,
    /// One filament in two colours, fused in one print.
    SameMaterialColours,
    /// Different filaments printed touching, with no help.
    Fused,
    /// Different filaments fused with Bambu Studio's beam interlocking
    /// (opt-in, after the bond-test coupon).
    Interlock,
}

/// Whether two filaments fuse when printed touching (PLAN §9.2: PLA+PLA,
/// PETG+PETG, ASA+ABS and other same-material pairs).
#[must_use]
pub fn fuse(a: Stuff, b: Stuff) -> bool {
    a.printed()
        && b.printed()
        && (a == b || matches!((a, b), (Stuff::Asa, Stuff::Abs) | (Stuff::Abs, Stuff::Asa)))
}

/// What a joint is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Use {
    /// It carries hanging weight, comes apart, or sits within the LEDs'
    /// heat (≈ 20 mm).
    pub load: bool,
    /// The part's function is the joint itself (a comb, a keyhole insert,
    /// a clip-in channel).
    pub joint_part: bool,
    /// Within ≈ 20 mm of LEDs (they run at 45–55 °C, near PLA's softening).
    pub near_leds: bool,
}

/// The default `join` for parts of `a` and `b` used as `u`.
#[must_use]
pub fn default_join(a: Stuff, b: Stuff, u: Use) -> Join {
    if u.joint_part {
        return Join::Mechanical;
    }
    if a == Stuff::Wood || b == Stuff::Wood || a == Stuff::Acrylic || b == Stuff::Acrylic {
        return Join::Adhesive;
    }
    if a == b {
        return Join::SameMaterialColours;
    }
    if fuse(a, b) {
        return Join::Fused;
    }
    if u.load || u.near_leds || a == Stuff::Tpu || b == Stuff::Tpu {
        Join::Mechanical
    } else {
        Join::Adhesive
    }
}

/// A warning about a joint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// A hard warning (the joint will likely fail).
    pub hard: bool,
    /// What's wrong and what to do.
    pub text: String,
}

/// What's wrong with joining `a` and `b` by `join` for `u`, if anything.
#[must_use]
pub fn check(a: Stuff, b: Stuff, join: Join, u: Use) -> Option<Warning> {
    let pair = format!("{} and {}", a.name(), b.name());
    if u.near_leds && (a == Stuff::Pla || b == Stuff::Pla) {
        return Some(Warning {
            hard: true,
            text: "PLA near the LEDs softens and creeps (they run at 45–55 °C); print this part in PETG".to_owned(),
        });
    }
    match join {
        Join::Fused | Join::SameMaterialColours if !(a.printed() && b.printed()) => Some(Warning {
            hard: true,
            text: format!("{pair} can't be fused: only printed parts fuse"),
        }),
        Join::SameMaterialColours if a != b => Some(Warning {
            hard: true,
            text: format!("{pair} aren't one material in two colours"),
        }),
        Join::Fused if !fuse(a, b) => Some(Warning {
            hard: true,
            text: format!(
                "{pair} don't bond when printed touching (they release like support interfaces): join them mechanically, glue them, or try beam interlocking after the bond-test coupon"
            ),
        }),
        Join::Interlock if !(a.printed() && b.printed()) => Some(Warning {
            hard: true,
            text: format!("{pair} can't be interlocked: only printed parts can"),
        }),
        Join::Interlock => Some(Warning {
            hard: false,
            text: format!(
                "beam interlocking for {pair} is experimental: print the bond-test coupon and pull it by hand first"
            ),
        }),
        Join::Adhesive if u.joint_part || (u.load && a.printed() && b.printed() && a != b) => {
            Some(Warning {
                hard: false,
                text: format!(
                    "glue is a weak joint for {pair} under load or in a part that is itself a joint: join them mechanically"
                ),
            })
        }
        _ => None,
    }
}

/// The adhesive for `a` to `b`, in words: "CA or epoxy" and the like.
#[must_use]
pub fn adhesive(a: Stuff, b: Stuff) -> &'static str {
    let (p, q) = if a <= b { (a, b) } else { (b, a) };
    match (p, q) {
        (Stuff::Wood, Stuff::Wood) => "wood glue",
        (Stuff::Petg, Stuff::Wood) => "epoxy or CA",
        (Stuff::Tpu, _) | (_, Stuff::Tpu) => "flexible CA or contact cement",
        (_, Stuff::Acrylic) | (Stuff::Acrylic, _) => "acrylic cement or epoxy",
        (Stuff::Abs | Stuff::Asa, Stuff::Abs | Stuff::Asa) => "ABS cement or CA",
        _ => "CA or epoxy",
    }
}

/// Why [`adhesive`] isn't the obvious glue, if it isn't.
#[must_use]
pub fn adhesive_note(a: Stuff, b: Stuff) -> Option<&'static str> {
    let wood = a == Stuff::Wood || b == Stuff::Wood;
    (wood && (a.printed() || b.printed()))
        .then_some("wood glue soaks into the wood but can't grip a smooth print")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOSE: Use = Use {
        load: false,
        joint_part: false,
        near_leds: false,
    };

    #[test]
    fn the_matrix_gives_plans_defaults() {
        let load = Use {
            load: true,
            joint_part: false,
            near_leds: false,
        };
        let joint = Use {
            load: false,
            joint_part: true,
            near_leds: false,
        };
        // Anything ↔ wood: glue; a joint part: mechanical.
        assert_eq!(default_join(Stuff::Pla, Stuff::Wood, LOOSE), Join::Adhesive);
        assert_eq!(
            default_join(Stuff::Pla, Stuff::Wood, joint),
            Join::Mechanical
        );
        // PLA ↔ PETG: mechanical under load, glue otherwise; never fused.
        assert_eq!(
            default_join(Stuff::Pla, Stuff::Petg, load),
            Join::Mechanical
        );
        assert_eq!(default_join(Stuff::Pla, Stuff::Petg, LOOSE), Join::Adhesive);
        assert_eq!(
            default_join(Stuff::Pla, Stuff::Tpu, LOOSE),
            Join::Mechanical
        );
        // Same material in two colours; ASA and ABS fuse.
        assert_eq!(
            default_join(Stuff::Petg, Stuff::Petg, load),
            Join::SameMaterialColours
        );
        assert_eq!(default_join(Stuff::Asa, Stuff::Abs, load), Join::Fused);
        assert!(fuse(Stuff::Abs, Stuff::Asa) && !fuse(Stuff::Pla, Stuff::Petg));
        assert!(!fuse(Stuff::Wood, Stuff::Wood));
    }

    #[test]
    fn fusing_pla_and_petg_is_a_hard_warning() {
        let w = check(Stuff::Pla, Stuff::Petg, Join::Fused, LOOSE).unwrap();
        assert!(w.hard && w.text.contains("don't bond"), "{}", w.text);
        assert!(check(Stuff::Pla, Stuff::Pla, Join::Fused, LOOSE).is_none());
        assert!(
            !check(Stuff::Pla, Stuff::Petg, Join::Interlock, LOOSE)
                .unwrap()
                .hard
        );
        assert!(
            check(Stuff::Wood, Stuff::Pla, Join::Interlock, LOOSE)
                .unwrap()
                .hard
        );
        assert!(check(Stuff::Pla, Stuff::Wood, Join::Adhesive, LOOSE).is_none());
        assert!(
            check(
                Stuff::Pla,
                Stuff::Wood,
                Join::Adhesive,
                Use {
                    load: false,
                    joint_part: true,
                    near_leds: false,
                }
            )
            .is_some()
        );
        // Every default passes its own check, bar interlocking (never a
        // default).
        let all = [
            Stuff::Pla,
            Stuff::Petg,
            Stuff::Asa,
            Stuff::Abs,
            Stuff::Pc,
            Stuff::Tpu,
            Stuff::Pa,
            Stuff::Wood,
            Stuff::Acrylic,
        ];
        for a in all {
            for b in all {
                for load in [false, true] {
                    let u = Use {
                        load,
                        joint_part: false,
                        near_leds: false,
                    };
                    let j = default_join(a, b, u);
                    assert!(check(a, b, j, u).is_none(), "{a:?} {b:?} {j:?}");
                }
            }
        }
    }

    #[test]
    fn pla_near_the_leds_is_a_hard_warning() {
        let hot = Use {
            load: false,
            joint_part: true,
            near_leds: true,
        };
        let w = check(Stuff::Pla, Stuff::Wood, Join::Mechanical, hot).unwrap();
        assert!(w.hard && w.text.contains("PETG"));
        assert!(check(Stuff::Petg, Stuff::Wood, Join::Mechanical, hot).is_none());
    }

    #[test]
    fn adhesives_suit_the_pair() {
        assert_eq!(
            adhesive(Stuff::Wood, Stuff::Petg),
            adhesive(Stuff::Petg, Stuff::Wood)
        );
        assert_eq!(adhesive(Stuff::Petg, Stuff::Wood), "epoxy or CA");
        assert_eq!(adhesive(Stuff::Pla, Stuff::Wood), "CA or epoxy");
        assert_eq!(adhesive(Stuff::Wood, Stuff::Wood), "wood glue");
        assert!(adhesive_note(Stuff::Wood, Stuff::Pla).is_some());
        assert!(adhesive_note(Stuff::Wood, Stuff::Wood).is_none());
    }
}
