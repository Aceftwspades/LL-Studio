//! Minimal profile schemas for M0 (PLAN §2.1, §10). Each file is RON with a
//! `format` field (see [`crate::format`]). LED, controller, printer and print
//! material profiles are added as stubs in M1.

use crate::format::FormatVersion;
use crate::units::Um;
use serde::{Deserialize, Serialize};

/// Laser source type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaserSource {
    /// Blue diode (the owner's A20 Pro).
    BlueDiode,
    /// CO₂ glass tube.
    Co2Glass,
    /// CO₂ RF tube.
    Co2Rf,
    /// Fibre galvo.
    FiberGalvo,
    /// Infrared module.
    IrModule,
}

/// Motion controller family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Controller {
    /// GRBL and GRBL-like (Atomstack LaserBox ESP32).
    Grbl,
    /// Ruida DSP.
    Ruida,
    /// Trocen DSP.
    Trocen,
    /// xTool.
    Xtool,
    /// Glowforge.
    Glowforge,
    /// K40 stock board.
    M2Nano,
    /// Galvo.
    Galvo,
}

/// The laser software files are exported for (UI: "Laser software").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaserSoftware {
    /// LightBurn (reference).
    LightBurn,
    /// xTool Creative Space.
    Xcs,
    /// LaserGRBL.
    LaserGrbl,
    /// Glowforge app.
    Glowforge,
    /// K40 Whisperer.
    K40Whisperer,
}

/// Air assist strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirAssist {
    /// None.
    None,
    /// Weak (aquarium pump class).
    Weak,
    /// Strong.
    Strong,
}

/// How air assist is switched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirAssistControl {
    /// By hand (most Atomstack units: the stock firmware ignores M7/M8).
    Manual,
    /// By G-code (M7/M8).
    Gcode,
}

/// One physical laser.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MachineProfile {
    /// Format version.
    pub format: FormatVersion,
    /// Profile id (file stem).
    pub id: String,
    /// Display name, e.g. "Atomstack A20 Pro".
    pub name: String,
    /// Source type.
    pub source: LaserSource,
    /// Optical watts (a seed only; the test cut is the real measure).
    pub optical_w: u32,
    /// Bed width.
    pub bed_w: Um,
    /// Bed height.
    pub bed_h: Um,
    /// Controller.
    pub controller: Controller,
    /// Default laser software.
    pub target_software: LaserSoftware,
    /// Air assist.
    pub air_assist: AirAssist,
    /// How air assist is switched.
    pub air_assist_control: AirAssistControl,
    /// Cutting-time correction, thousandths: real time ÷ the estimate, from
    /// timing a sheet (`ll-cli time-calibrate`). Missing in older files: 1000.
    #[serde(default = "one_thousand")]
    pub time_factor_milli: u32,
}

const fn one_thousand() -> u32 {
    1_000
}

/// Kerf at the top and bottom faces (diode taper).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceKerf {
    /// Top (laser) face.
    pub top: Um,
    /// Bottom face.
    pub bottom: Um,
}

/// Kerf per machine axis (a diode's spot is rectangular).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxisKerf {
    /// Along X.
    pub x: FaceKerf,
    /// Along Y.
    pub y: FaceKerf,
}

/// Kerf per operation class: extra release passes widen the cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KerfTable {
    /// Holes (inner cuts).
    pub inner: AxisKerf,
    /// Final outlines (release cuts).
    pub release: AxisKerf,
}

/// Whether values came from a test cut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Calibration {
    /// Seed values (UI shows "~").
    Estimated,
    /// Measured on a test cut (ISO date).
    Tested(String),
}

/// A material on one machine (PLAN §10).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialProfile {
    /// Format version.
    pub format: FormatVersion,
    /// Profile id.
    pub id: String,
    /// Display name, e.g. "Walnut 3 mm".
    pub name: String,
    /// The machine profile id this entry calibrates.
    pub machine: String,
    /// Kerf table.
    pub kerf: KerfTable,
    /// Scorch band either side of a front-face cut.
    pub char_halo: Um,
    /// Minimum solid width w.
    pub min_width: Um,
    /// Minimum gap g.
    pub min_gap: Um,
    /// Through-cut passes for inner cuts (release adds one).
    pub passes: u8,
    /// Cut speed in µm/s (integer, like every length).
    pub speed_um_s: u32,
    /// Grain factor a in thousandths (ply 1000; across-grain bridges need a× width).
    pub grain_factor_milli: u32,
    /// Dust/smoke is a known sensitiser.
    pub sensitiser: bool,
    /// Calibration state.
    pub calibration: Calibration,
}

/// Plywood sheet or solid-wood board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StockKind {
    /// Plywood / sheet goods (no grain rule).
    Sheet,
    /// Solid wood: width and grain axis required.
    Board,
}

/// Which way the grain runs on the board as it lies on the bed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GrainAxis {
    /// Left ↔ right (along X).
    X,
    /// Up ↕ down (along Y).
    Y,
}

/// A stock item (PLAN §2.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StockProfile {
    /// Format version.
    pub format: FormatVersion,
    /// Profile id.
    pub id: String,
    /// Nominal label, e.g. `12″ × 12″ 3 mm ply`.
    pub label: String,
    /// Sheet or board.
    pub kind: StockKind,
    /// Measured width.
    pub width: Um,
    /// Measured height.
    pub height: Um,
    /// Measured thickness.
    pub thickness: Um,
    /// Grain direction (boards only).
    pub grain: Option<GrainAxis>,
    /// The material profile id.
    pub material: String,
}

/// A stock item that breaks its own rules.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StockError {
    /// Solid-wood boards need a grain axis.
    #[error("a solid-wood board needs a grain direction")]
    BoardWithoutGrain,
    /// Sizes must be positive.
    #[error("width, height and thickness must be positive")]
    NonPositive,
}

impl StockProfile {
    /// Checks the invariants the type can't express.
    pub fn validate(&self) -> Result<(), StockError> {
        if self.width.get() <= 0 || self.height.get() <= 0 || self.thickness.get() <= 0 {
            return Err(StockError::NonPositive);
        }
        if self.kind == StockKind::Board && self.grain.is_none() {
            return Err(StockError::BoardWithoutGrain);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn um(mm: &str) -> Um {
        Um::parse_mm(mm).unwrap()
    }

    fn a20() -> MachineProfile {
        MachineProfile {
            format: 1,
            id: "atomstack-a20-pro".into(),
            name: "Atomstack A20 Pro".into(),
            source: LaserSource::BlueDiode,
            optical_w: 20,
            bed_w: um("400"),
            bed_h: um("400"),
            controller: Controller::Grbl,
            target_software: LaserSoftware::LightBurn,
            air_assist: AirAssist::Strong,
            air_assist_control: AirAssistControl::Manual,
            time_factor_milli: 1_000,
        }
    }

    fn walnut() -> MaterialProfile {
        let fk = FaceKerf {
            top: um("0.24"),
            bottom: um("0.12"),
        };
        MaterialProfile {
            format: 1,
            id: "walnut-3mm@atomstack-a20-pro".into(),
            name: "Walnut 3 mm".into(),
            machine: "atomstack-a20-pro".into(),
            kerf: KerfTable {
                inner: AxisKerf { x: fk, y: fk },
                release: AxisKerf { x: fk, y: fk },
            },
            char_halo: um("0.15"),
            min_width: um("2.2"),
            min_gap: um("2.5"),
            passes: 2,
            speed_um_s: 4000,
            grain_factor_milli: 1500,
            sensitiser: true,
            calibration: Calibration::Estimated,
        }
    }

    #[test]
    fn profiles_round_trip_through_ron() {
        let m = a20();
        assert_eq!(
            ron::from_str::<MachineProfile>(&ron::to_string(&m).unwrap()).unwrap(),
            m
        );
        let w = walnut();
        assert_eq!(
            ron::from_str::<MaterialProfile>(&ron::to_string(&w).unwrap()).unwrap(),
            w
        );
    }

    #[test]
    fn stock_invariants() {
        let mut s = StockProfile {
            format: 1,
            id: "walnut-board-1".into(),
            label: "Walnut board".into(),
            kind: StockKind::Board,
            width: um("140"),
            height: um("600"),
            thickness: um("3.12"),
            grain: Some(GrainAxis::X),
            material: "walnut-3mm@atomstack-a20-pro".into(),
        };
        assert!(s.validate().is_ok());
        s.grain = None;
        assert_eq!(s.validate(), Err(StockError::BoardWithoutGrain));
        s.kind = StockKind::Sheet;
        assert!(s.validate().is_ok());
        s.thickness = Um::ZERO;
        assert_eq!(s.validate(), Err(StockError::NonPositive));
    }

    #[test]
    fn out_of_range_lengths_fail_to_load() {
        let text = ron::to_string(&a20())
            .unwrap()
            .replace("400000", "99999999999");
        assert!(ron::from_str::<MachineProfile>(&text).is_err());
    }
}
