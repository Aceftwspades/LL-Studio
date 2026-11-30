//! Built-in profiles, embedded with `include_str!` (ARCHITECTURE §1): the
//! owner's machine, the 20 W diode material seeds from PLAN §10 (ply and the
//! seven hardwoods) and the default 12″ × 12″ 3 mm ply stock.
//!
//! Every material is an **uncalibrated seed** (`Calibration::Estimated`) until
//! its own T7 test cut; measured values go to the user's profile directory
//! (ll-io), which overrides a built-in with the same id.

use ll_model::profiles::{MachineProfile, MaterialProfile, StockProfile};

/// The default stock (PLAN §2).
pub const DEFAULT_STOCK: &str = "ply-12x12-3mm";
/// The default machine.
pub const DEFAULT_MACHINE: &str = "atomstack-a20-pro";

macro_rules! assets {
    ($($path:literal),* $(,)?) => {
        [$(($path, include_str!(concat!("../assets/profiles/", $path)))),*]
    };
}

const MACHINES: [(&str, &str); 7] = assets![
    "machines/atomstack-a20-pro.ron",
    "machines/blue-diode-10w.ron",
    "machines/blue-diode-40w.ron",
    "machines/enclosed-diode-20w.ron",
    "machines/k40-40w.ron",
    "machines/co2-60w.ron",
    "machines/glowforge.ron",
];
const MATERIALS: [(&str, &str); 14] = assets![
    "materials/ply-3mm-20w.ron",
    "materials/ply-3mm-10w.ron",
    "materials/ply-3mm-40w.ron",
    "materials/ply-3mm-s1.ron",
    "materials/ply-3mm-k40.ron",
    "materials/ply-3mm-co2-60w.ron",
    "materials/ply-3mm-glowforge.ron",
    "materials/basswood-3mm-20w.ron",
    "materials/mahogany-3mm-20w.ron",
    "materials/cherry-3mm-20w.ron",
    "materials/walnut-3mm-20w.ron",
    "materials/oak-3mm-20w.ron",
    "materials/padauk-3mm-20w.ron",
    "materials/purpleheart-3mm-20w.ron",
];
const STOCKS: [(&str, &str); 1] = assets!["stocks/ply-12x12-3mm.ron"];

/// A built-in file that doesn't parse (a build defect; tests catch it).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("built-in profile {path}: {why}")]
pub struct BuiltinError {
    /// Asset path.
    pub path: &'static str,
    /// The parse error.
    pub why: String,
}

/// Every built-in profile.
#[derive(Clone, Debug, PartialEq)]
pub struct Builtins {
    /// Machines.
    pub machines: Vec<MachineProfile>,
    /// Materials, in table order (ply first).
    pub materials: Vec<MaterialProfile>,
    /// Stocks.
    pub stocks: Vec<StockProfile>,
}

fn parse<T: serde::de::DeserializeOwned>(
    files: &[(&'static str, &'static str)],
) -> Result<Vec<T>, BuiltinError> {
    files
        .iter()
        .map(|(path, text)| {
            ron::from_str(text).map_err(|e| BuiltinError {
                path,
                why: e.to_string(),
            })
        })
        .collect()
}

/// Parses the embedded profiles.
pub fn builtins() -> Result<Builtins, BuiltinError> {
    Ok(Builtins {
        machines: parse(&MACHINES)?,
        materials: parse(&MATERIALS)?,
        stocks: parse(&STOCKS)?,
    })
}

fn overlay_one<T: Clone>(base: &mut Vec<T>, user: &[T], id: impl Fn(&T) -> &str) {
    for u in user {
        match base.iter_mut().find(|b| id(b) == id(u)) {
            Some(b) => *b = u.clone(),
            None => base.push(u.clone()),
        }
    }
}

impl Builtins {
    /// Layers the user's profiles on top: a user profile replaces the
    /// built-in with the same id; new ids are added after the built-ins.
    pub fn overlay(
        &mut self,
        machines: &[MachineProfile],
        materials: &[MaterialProfile],
        stocks: &[StockProfile],
    ) {
        overlay_one(&mut self.machines, machines, |m| &m.id);
        overlay_one(&mut self.materials, materials, |m| &m.id);
        overlay_one(&mut self.stocks, stocks, |s| &s.id);
    }

    /// A machine by id.
    pub fn machine(&self, id: &str) -> Option<&MachineProfile> {
        self.machines.iter().find(|m| m.id == id)
    }

    /// A material by id.
    pub fn material(&self, id: &str) -> Option<&MaterialProfile> {
        self.materials.iter().find(|m| m.id == id)
    }

    /// A stock by id.
    pub fn stock(&self, id: &str) -> Option<&StockProfile> {
        self.stocks.iter().find(|s| s.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::format::FileKind;
    use ll_model::profiles::Calibration;

    #[test]
    fn every_builtin_parses_and_ids_match_file_names() {
        let b = builtins().unwrap();
        let stems = |files: &[(&str, &str)]| -> Vec<String> {
            files
                .iter()
                .map(|(p, _)| {
                    p.rsplit('/')
                        .next()
                        .unwrap()
                        .trim_end_matches(".ron")
                        .to_owned()
                })
                .collect()
        };
        assert_eq!(
            b.machines.iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            stems(&MACHINES)
        );
        assert_eq!(
            b.materials.iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            stems(&MATERIALS)
        );
        assert_eq!(
            b.stocks.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            stems(&STOCKS)
        );
    }

    #[test]
    fn builtins_are_current_consistent_and_uncalibrated() {
        let b = builtins().unwrap();
        for m in &b.machines {
            assert_eq!(m.format, FileKind::Machine.current());
        }
        for m in &b.materials {
            assert_eq!(m.format, FileKind::Material.current(), "{}", m.id);
            assert!(
                b.machine(&m.machine).is_some(),
                "{} names a missing machine",
                m.id
            );
            assert_eq!(m.calibration, Calibration::Estimated, "{}", m.id);
            for k in [m.kerf.inner, m.kerf.release] {
                for f in [k.x, k.y] {
                    assert!(f.top >= f.bottom, "{}: diode kerf is wider on top", m.id);
                }
            }
            assert!(m.min_gap >= m.min_width, "{}", m.id);
        }
        for s in &b.stocks {
            assert_eq!(s.format, FileKind::Stock.current());
            s.validate().unwrap();
            assert!(
                b.material(&s.material).is_some(),
                "{} names a missing material",
                s.id
            );
        }
        assert!(b.stock(DEFAULT_STOCK).is_some());
        assert!(b.machine(DEFAULT_MACHINE).is_some());
    }

    #[test]
    fn user_profiles_replace_builtins_by_id_and_add_new_ones() {
        let mut b = builtins().unwrap();
        let n = b.materials.len();
        let mut mine = b.material("walnut-3mm-20w").unwrap().clone();
        mine.calibration = Calibration::Tested("2026-11-30".into());
        let mut extra = mine.clone();
        extra.id = "maple-3mm-20w".into();
        b.overlay(&[], &[mine.clone(), extra], &[]);
        assert_eq!(b.materials.len(), n + 1);
        assert_eq!(b.material("walnut-3mm-20w"), Some(&mine));
        assert_eq!(b.materials.last().unwrap().id, "maple-3mm-20w");
    }

    #[test]
    fn the_owners_woods_are_all_there_and_sensitisers_are_flagged() {
        let b = builtins().unwrap();
        for wood in [
            "basswood",
            "mahogany",
            "cherry",
            "walnut",
            "oak",
            "padauk",
            "purpleheart",
        ] {
            let m = b.material(&format!("{wood}-3mm-20w")).unwrap();
            let sensitiser = !matches!(wood, "basswood" | "cherry");
            assert_eq!(m.sensitiser, sensitiser, "{wood}");
            assert!(
                m.grain_factor_milli > 1000,
                "{wood}: solid wood has a grain factor"
            );
        }
    }
}
