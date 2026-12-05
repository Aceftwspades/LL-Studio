//! A Bambu project's `Metadata/project_settings.config`, resolved from
//! Bambu Studio's own system presets (PLAN §9.2 Exports 1).
//!
//! Bambu Studio loads a project's printer, print and filament settings
//! only from this file: without it, it loads a project as geometry, "an
//! old version" (the owner checked this in Bambu Studio). The file is
//! every setting of the printer, print (process) and filament presets,
//! each preset resolved through its `inherits` chain, in one JSON object
//! with sorted keys. Its rules, as an X2D project saved by Bambu Studio
//! 02.09.01.70 has them (every setting but a few filament drying
//! temperatures reproduced from Bambu's public presets, which are older
//! than the owner's installation):
//!
//! - Each preset is resolved through its `inherits` chain and the
//!   templates it `include`s ([`resolve`]).
//! - Printer and print settings are copied as their presets have them.
//! - A filament setting is a list with one entry per filament (or, for
//!   [`VARIANT_KEYS`], one per filament and printer extruder variant):
//!   the filament's single value is repeated for every variant, a list
//!   already one per variant is kept. `filament_extruder_variant` becomes
//!   the printer's variants and `filament_self_index` the filament's
//!   number for each.
//! - A filament setting no filament preset sets is left out, so Bambu
//!   Studio fills its own default.
//! - The project names the presets (`printer_settings_id`,
//!   `print_settings_id`, `filament_settings_id`) and gives each filament
//!   its colour, its id, and the first extruder.
//!
//! The presets aren't bundled (Bambu Studio is AGPL): they are read from
//! the owner's installation (`ll_io::bambu`), through the `read` function
//! each call takes. Values are written as the presets have them; Bambu
//! Studio parses them as it parses its presets, so a project that names
//! unchanged system presets opens with them selected, not as copies.

use serde_json::{Map, Value};

/// Which kind of preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A printer (`machine/`).
    Machine,
    /// A print profile (`process/`).
    Process,
    /// A filament (`filament/`).
    Filament,
}

impl Kind {
    /// The presets' folder under the vendor's profiles.
    #[must_use]
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Machine => "machine",
            Self::Process => "process",
            Self::Filament => "filament",
        }
    }
}

/// Reads a preset by kind and name: its JSON text, `Ok(None)` when there
/// is no such preset.
pub type Read<'a> = &'a dyn Fn(Kind, &str) -> Result<Option<String>, String>;

/// The filament settings that take one entry per extruder variant, as an
/// X2D project saved by Bambu Studio 02.09.01.70 lists them.
pub const VARIANT_KEYS: [&str; 43] = [
    "filament_adaptive_volumetric_speed",
    "filament_bridge_speed",
    "filament_cooling_before_tower",
    "filament_deretraction_speed",
    "filament_enable_overhang_speed",
    "filament_extruder_variant",
    "filament_flow_ratio",
    "filament_flush_temp",
    "filament_flush_volumetric_speed",
    "filament_long_retractions_when_cut",
    "filament_max_volumetric_speed",
    "filament_overhang_1_4_speed",
    "filament_overhang_2_4_speed",
    "filament_overhang_3_4_speed",
    "filament_overhang_4_4_speed",
    "filament_overhang_totally_speed",
    "filament_pre_cooling_temperature",
    "filament_pre_cooling_temperature_nc",
    "filament_preheat_temperature_delta",
    "filament_ramming_travel_time",
    "filament_ramming_travel_time_nc",
    "filament_ramming_volumetric_speed",
    "filament_ramming_volumetric_speed_nc",
    "filament_retract_before_wipe",
    "filament_retract_length_nc",
    "filament_retract_restart_extra",
    "filament_retract_when_changing_layer",
    "filament_retraction_distances_when_cut",
    "filament_retraction_length",
    "filament_retraction_minimum_travel",
    "filament_retraction_speed",
    "filament_self_index",
    "filament_wipe",
    "filament_wipe_distance",
    "filament_z_hop",
    "filament_z_hop_types",
    "long_retractions_when_ec",
    "nozzle_temperature",
    "nozzle_temperature_initial_layer",
    "override_process_overhang_speed",
    "retraction_distances_when_ec",
    "slow_down_min_speed",
    "volumetric_speed_coefficients",
];

/// A preset's own bookkeeping, not a setting.
const META: [&str; 15] = [
    "name",
    "inherits",
    "from",
    "instantiation",
    "setting_id",
    "type",
    "filament_id",
    "compatible_printers",
    "compatible_printers_condition",
    "compatible_prints",
    "compatible_prints_condition",
    "description",
    "renamed_from",
    "version",
    "is_custom_defined",
];

/// The deepest `inherits` chain followed.
const MAX_DEPTH: usize = 16;

/// The preset `name` of `kind`, every setting its `inherits` chain and
/// `include`d templates give it. Each preset is laid over its parent: its
/// templates first (in their order), then its own settings, so its own
/// win (Bambu's X2D presets take their G-code and their per-variant
/// filament settings from templates).
///
/// # Errors
/// When a preset in the chain or an included template is missing or
/// isn't a JSON object, presets nest deeper than 16, or `read` fails.
pub fn resolve(read: Read<'_>, kind: Kind, name: &str) -> Result<Map<String, Value>, String> {
    resolve_at(read, kind, name, 0)
}

fn resolve_at(
    read: Read<'_>,
    kind: Kind,
    name: &str,
    depth: usize,
) -> Result<Map<String, Value>, String> {
    if depth >= MAX_DEPTH {
        return Err(format!(
            "the {} preset {name:?} inherits too deep",
            kind.folder()
        ));
    }
    let text = read(kind, name)?
        .ok_or_else(|| format!("Bambu Studio has no {} preset {name:?}", kind.folder()))?;
    let Value::Object(own) = serde_json::from_str(&text)
        .map_err(|e| format!("the {} preset {name:?}: {e}", kind.folder()))?
    else {
        return Err(format!(
            "the {} preset {name:?} isn't a JSON object",
            kind.folder()
        ));
    };
    let mut out = match own
        .get("inherits")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        Some(parent) => resolve_at(read, kind, parent, depth + 1)?,
        None => Map::new(),
    };
    for t in own
        .get("include")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let mut template = resolve_at(read, kind, t, depth + 1)?;
        // A template's own name and bookkeeping aren't the preset's.
        for k in META {
            template.remove(k);
        }
        out.extend(template);
    }
    out.extend(own);
    out.remove("include");
    Ok(out)
}

/// A filament of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    /// Its system filament preset (`Bambu PLA Basic @BBL X2D 0.4 nozzle`).
    pub preset: String,
    /// Its colour, RGBA.
    pub colour: [u8; 4],
}

/// The settings of a project printed on the printer preset `printer` with
/// the print preset `process` and the filaments `slots` (one, for now),
/// as `project_settings.config`'s JSON; `version` is the Bambu Studio
/// version the file says it's from.
///
/// # Errors
/// When a preset can't be read or resolved, the printer lists no extruder
/// variants, or there isn't exactly one filament.
pub fn project_settings(
    read: Read<'_>,
    printer: &str,
    process: &str,
    slots: &[Slot],
    version: &str,
) -> Result<String, String> {
    // Purge volumes between filaments depend on their colours; until they
    // are worked out, a project takes one filament (each of our 3MF files
    // does).
    if slots.len() != 1 {
        return Err(format!(
            "a Bambu project takes one filament for now, not {}",
            slots.len()
        ));
    }
    let machine = resolve(read, Kind::Machine, printer)?;
    let print = resolve(read, Kind::Process, process)?;
    let filaments = slots
        .iter()
        .map(|s| resolve(read, Kind::Filament, &s.preset))
        .collect::<Result<Vec<_>, _>>()?;
    let variants: Vec<Value> = machine
        .get("printer_extruder_variant")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty())
        .cloned()
        .ok_or_else(|| format!("the printer preset {printer:?} lists no extruder variants"))?;
    let is_meta = |k: &str| META.contains(&k);
    let mut out = Map::new();
    for (k, v) in machine.iter().chain(print.iter()) {
        if !is_meta(k) {
            out.insert(k.clone(), v.clone());
        }
    }
    // Every filament setting any filament preset sets, in key order.
    let mut keys: Vec<&String> = filaments
        .iter()
        .flat_map(Map::keys)
        .filter(|k| !is_meta(k))
        .collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        if !filaments.iter().all(|f| f.contains_key(k.as_str())) {
            continue;
        }
        let variant = VARIANT_KEYS.contains(&k.as_str());
        let mut list = Vec::new();
        for f in &filaments {
            let v = &f[k.as_str()];
            let mut each = match v {
                Value::Array(a) => a.clone(),
                other => vec![other.clone()],
            };
            if variant {
                if k == "filament_extruder_variant" {
                    each.clone_from(&variants);
                } else if each.len() == 1 {
                    each = vec![each[0].clone(); variants.len()];
                }
            }
            list.extend(each);
        }
        out.insert(k.clone(), Value::Array(list));
    }
    let n = slots.len();
    let strs = |v: Vec<String>| Value::Array(v.into_iter().map(Value::String).collect());
    let colours: Vec<String> = slots
        .iter()
        .map(|s| format!("#{:02X}{:02X}{:02X}", s.colour[0], s.colour[1], s.colour[2]))
        .collect();
    let ids: Vec<String> = filaments
        .iter()
        .map(|f| {
            f.get("filament_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    let self_index: Vec<String> = (1..=n)
        .flat_map(|i| std::iter::repeat_n(i.to_string(), variants.len()))
        .collect();
    let extruders = machine
        .get("nozzle_diameter")
        .and_then(Value::as_array)
        .map_or(1, Vec::len)
        .max(1);
    let project: [(&str, Value); 21] = [
        ("name", Value::String("project_settings".to_owned())),
        ("from", Value::String("project".to_owned())),
        ("version", Value::String(version.to_owned())),
        ("printer_settings_id", Value::String(printer.to_owned())),
        ("print_settings_id", Value::String(process.to_owned())),
        ("print_compatible_printers", strs(vec![printer.to_owned()])),
        (
            "filament_settings_id",
            strs(slots.iter().map(|s| s.preset.clone()).collect()),
        ),
        ("filament_colour", strs(colours.clone())),
        ("filament_multi_colour", strs(colours)),
        ("filament_ids", strs(ids)),
        ("filament_self_index", strs(self_index)),
        ("filament_map", strs(vec!["1".to_owned(); n])),
        (
            "filament_map_mode",
            Value::String("Auto For Flush".to_owned()),
        ),
        ("filament_nozzle_map", strs(vec!["0".to_owned(); n])),
        ("filament_volume_map", strs(vec!["0".to_owned(); n])),
        (
            "nozzle_volume_type",
            strs(vec!["Standard".to_owned(); extruders]),
        ),
        (
            "extruder_nozzle_volume_type",
            strs(vec!["Standard".to_owned(); extruders]),
        ),
        // One filament: nothing to purge between filaments.
        (
            "flush_volumes_matrix",
            strs(vec!["0".to_owned(); n * n * extruders]),
        ),
        (
            "flush_volumes_vector",
            strs(vec!["140".to_owned(); n * extruders]),
        ),
        // The presets are the system's own: nothing changed, nothing
        // inherited (print, each filament, printer).
        ("inherits_group", strs(vec![String::new(); n + 2])),
        (
            "different_settings_to_system",
            strs(vec![String::new(); n + 2]),
        ),
    ];
    for (k, v) in project {
        out.insert(k.to_owned(), v);
    }
    let mut bytes = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut bytes, fmt);
    serde::Serialize::serialize(&Value::Object(out), &mut ser).map_err(|e| e.to_string())?;
    let mut text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Small presets in Bambu Studio's shape (not Bambu's own).
    fn presets() -> BTreeMap<(&'static str, &'static str), &'static str> {
        BTreeMap::from([
            (
                ("machine", "common"),
                r#"{"name":"common","bed_shape":"0x0","retraction_length":["0.8"],"nozzle_diameter":["0.4"]}"#,
            ),
            (
                ("machine", "Printer"),
                r#"{"name":"Printer","inherits":"common","setting_id":"GM1","nozzle_diameter":["0.4","0.4"],"printer_extruder_variant":["DD","Bowden"]}"#,
            ),
            (
                ("process", "Standard"),
                r#"{"name":"Standard","layer_height":"0.2","wall_loops":"2","compatible_printers":["Printer"]}"#,
            ),
            (
                ("filament", "base"),
                r#"{"name":"base","filament_density":["1.24"],"nozzle_temperature":["220"],"filament_extruder_variant":["DD"]}"#,
            ),
            (
                ("filament", "PLA"),
                r#"{"name":"PLA","inherits":"base","filament_id":"GFX01","filament_type":["PLA"],"filament_max_volumetric_speed":["21","12"],"nozzle_temperature":["225"]}"#,
            ),
            (("filament", "Loop"), r#"{"name":"Loop","inherits":"Loop"}"#),
            (
                ("filament", "PETG"),
                r#"{"name":"PETG","inherits":"base","include":["variants"],"nozzle_temperature":["250"],"filament_id":"GFX02"}"#,
            ),
            (
                ("filament", "variants"),
                r#"{"name":"variants","type":"filament","filament_extruder_variant":["DD","Bowden"],"nozzle_temperature":["0","0"],"filament_wipe":["nil","nil"]}"#,
            ),
        ])
    }

    fn reader<'m>(
        map: &'m BTreeMap<(&'static str, &'static str), &'static str>,
    ) -> impl Fn(Kind, &str) -> Result<Option<String>, String> + 'm {
        move |k, n| {
            Ok(map
                .iter()
                .find(|((f, name), _)| *f == k.folder() && *name == n)
                .map(|(_, t)| (*t).to_owned()))
        }
    }

    #[test]
    fn a_preset_takes_its_parents_settings_and_overrides_them() {
        let p = presets();
        let read = reader(&p);
        let m = resolve(&read, Kind::Machine, "Printer").unwrap();
        assert_eq!(m["bed_shape"], "0x0");
        assert_eq!(m["nozzle_diameter"], serde_json::json!(["0.4", "0.4"]));
        assert_eq!(m["name"], "Printer");
        assert!(
            resolve(&read, Kind::Filament, "Nope")
                .unwrap_err()
                .contains("no filament preset \"Nope\"")
        );
        assert!(
            resolve(&read, Kind::Filament, "Loop")
                .unwrap_err()
                .contains("too deep")
        );
    }

    #[test]
    fn the_project_carries_every_preset_setting_with_filaments_per_variant() {
        let p = presets();
        let read = reader(&p);
        let slot = Slot {
            preset: "PLA".to_owned(),
            colour: [0x12, 0xAB, 0x00, 0xFF],
        };
        let text = project_settings(
            &read,
            "Printer",
            "Standard",
            std::slice::from_ref(&slot),
            "02.09.01.70",
        )
        .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let j = |s: &str| v[s].clone();
        // Printer and print settings as their presets have them, without
        // the presets' bookkeeping.
        assert_eq!(j("bed_shape"), "0x0");
        assert_eq!(j("retraction_length"), serde_json::json!(["0.8"]));
        assert_eq!(j("layer_height"), "0.2");
        assert!(v.get("setting_id").is_none() && v.get("compatible_printers").is_none());
        // Filament settings: per variant where they vary by variant.
        assert_eq!(j("nozzle_temperature"), serde_json::json!(["225", "225"]));
        assert_eq!(
            j("filament_max_volumetric_speed"),
            serde_json::json!(["21", "12"])
        );
        assert_eq!(
            j("filament_extruder_variant"),
            serde_json::json!(["DD", "Bowden"])
        );
        assert_eq!(j("filament_self_index"), serde_json::json!(["1", "1"]));
        assert_eq!(j("filament_density"), serde_json::json!(["1.24"]));
        assert_eq!(j("filament_type"), serde_json::json!(["PLA"]));
        // The project's own keys.
        assert_eq!(j("printer_settings_id"), "Printer");
        assert_eq!(j("print_settings_id"), "Standard");
        assert_eq!(j("filament_settings_id"), serde_json::json!(["PLA"]));
        assert_eq!(j("filament_colour"), serde_json::json!(["#12AB00"]));
        assert_eq!(j("filament_ids"), serde_json::json!(["GFX01"]));
        assert_eq!(j("from"), "project");
        assert_eq!(j("version"), "02.09.01.70");
        assert_eq!(j("flush_volumes_matrix"), serde_json::json!(["0", "0"]));
        assert_eq!(
            j("different_settings_to_system"),
            serde_json::json!(["", "", ""])
        );
        // Sorted keys, four-space indent, as Bambu Studio writes it.
        let keys: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("    \""))
            .map(|l| l.trim_start().split('"').nth(1).unwrap_or_default())
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(keys, sorted);
        // Two filaments: refused for now.
        assert!(
            project_settings(&read, "Printer", "Standard", &[slot.clone(), slot], "x").is_err()
        );
    }
}
