//! `ll-cli print-coupon`: the test prints (PLAN §9.2, `ll_engine::coupons`).

use crate::out;
use ll_engine::coupons::{Coupon, Files, build};

/// Options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    /// The ply's thickness, µm.
    pub(crate) thickness: i32,
    /// Where the files go.
    pub(crate) dir: String,
    /// `--diffuser`: the printed-diffuser thickness coupon instead.
    pub(crate) diffuser: bool,
    /// `--hardware`: the magnet, insert and pin coupon instead.
    pub(crate) hardware: bool,
    /// `--bond`: the PLA–PETG bond-test coupon instead.
    pub(crate) bond: bool,
    /// `--joints`: the split frame joint coupon instead.
    pub(crate) joints: bool,
    /// `--diffuser-distance`: the diffuser distance coupon instead.
    pub(crate) distance: bool,
    /// `--strip ID`: the LED strip it sits over (the owner's by default).
    pub(crate) strip: Option<&'static str>,
}

/// Parses `[--thickness MM] [--out-dir DIR]`.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        thickness: 3_000,
        dir: ".".to_owned(),
        diffuser: false,
        hardware: false,
        bond: false,
        joints: false,
        distance: false,
        strip: None,
    };
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--thickness" => o.thickness = crate::piece::um(val, name)?,
            "--out-dir" => o.dir = val.ok_or("--out-dir needs a folder")?.clone(),
            "--diffuser" => {
                o.diffuser = true;
                i += 1;
                continue;
            }
            "--hardware" => {
                o.hardware = true;
                i += 1;
                continue;
            }
            "--bond" => {
                o.bond = true;
                i += 1;
                continue;
            }
            "--joints" => {
                o.joints = true;
                i += 1;
                continue;
            }
            "--diffuser-distance" => {
                o.distance = true;
                i += 1;
                continue;
            }
            "--strip" => {
                let id = val.ok_or("--strip needs a strip, e.g. btf-ws2812b-eco-60-ip30")?;
                let st = ll_model::led::strip(id)
                    .filter(|s| s.per_metre > 0)
                    .ok_or_else(|| format!("--strip: no strip {id:?} with LEDs per metre; `ll-cli led-strips` lists them"))?;
                o.strip = Some(st.id);
            }
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    Ok(o)
}

/// Builds the coupon: the files to write and what to say.
pub(crate) fn run(o: &Options) -> Result<(Files, Vec<String>), String> {
    let asked = [
        (o.diffuser, Coupon::Diffuser),
        (o.distance, Coupon::Distance(o.strip)),
        (o.hardware, Coupon::Hardware),
        (o.bond, Coupon::Bond),
        (o.joints, Coupon::Joints),
    ];
    let mut asked = asked.into_iter().filter(|(on, _)| *on).map(|(_, c)| c);
    let coupon = asked.next().unwrap_or(Coupon::Fit(o.thickness));
    if asked.next().is_some() {
        return Err(
            "--diffuser, --diffuser-distance, --hardware, --bond and --joints are separate coupons: one at a time"
                .to_owned(),
        );
    }
    if o.strip.is_some() && !o.distance {
        return Err("--strip is for --diffuser-distance".to_owned());
    }
    let (files, mut lines) = build(coupon)?;
    lines.extend(goes_to(coupon).map(str::to_owned));
    Ok((files, lines))
}

/// Where what `coupon` measured goes.
fn goes_to(coupon: Coupon) -> Option<&'static str> {
    Some(match coupon {
        Coupon::Fit(_) => "Give it to --comb-fit, or once to the app: Preferences, Comb fit.",
        Coupon::Diffuser => {
            "Give it to --diffuser-thickness, or once to the app: Preferences, Diffuser."
        }
        Coupon::Distance(_) => {
            "Give it to --backlight-distance and --ring-standoff; in the app they're under Make, Lights."
        }
        Coupon::Joints => "Give it to --frame-joint, or once to the app: Preferences, Frame joint.",
        Coupon::Hardware | Coupon::Bond => return None,
    })
}

/// Runs the command, writing the files.
pub(crate) fn main(args: &[String]) -> Result<(), String> {
    let o = parse(args)?;
    let (files, lines) = run(&o)?;
    for l in &lines {
        out::line(l);
    }
    for (name, bytes) in &files {
        let path = format!("{}/{name}", o.dir);
        out::write_bytes(&path, bytes).map_err(|e| format!("couldn't write {path}: {e}"))?;
        out::line(&format!("wrote {path}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coupon_for_three_millimetre_ply() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let o = parse(&args(&["--thickness", "3.1"])).unwrap();
        assert_eq!(o.thickness, 3_100);
        let (files, lines) = run(&o).unwrap();
        assert_eq!(files[0].0, "print_coupon.3mf");
        assert!(files[0].1.starts_with(b"PK"));
        assert!(
            lines[0].contains("11 slots from 3 to 3.5 mm wide"),
            "{}",
            lines[0]
        );
        assert!(parse(&args(&["--thickness", "9"])).is_ok());
        assert!(run(&parse(&args(&["--thickness", "9"])).unwrap()).is_err());
        assert!(parse(&args(&["--bogus", "1"])).is_err());
        let (files, lines) = run(&parse(&args(&["--diffuser"])).unwrap()).unwrap();
        assert_eq!(files[0].0, "diffuser_coupon.3mf");
        assert!(lines[0].contains("0.4, 0.6, 0.8 and 1.2 mm"));
    }

    #[test]
    fn a_hardware_coupon() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (files, lines) = run(&parse(&args(&["--hardware"])).unwrap()).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["hardware_coupon.3mf", "hardware_coupon.stl"]);
        assert!(files[0].1.starts_with(b"PK"));
        assert!(
            lines[0].starts_with("Hardware test print: 106 × 108 × 6 mm"),
            "{}",
            lines[0]
        );
        assert!(parse(&args(&["--hardware", "--diffuser"])).is_ok_and(|o| run(&o).is_err()));
    }

    #[test]
    fn a_bond_test_coupon() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let o = parse(&args(&["--bond"])).unwrap();
        let (files, lines) = run(&o).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["bond_test.3mf", "bond_interlock.3mf"]);
        assert!(files.iter().all(|f| f.1.starts_with(b"PK")));
        assert!(
            lines[0].contains("FUSE") && lines[0].contains("CLIP"),
            "{}",
            lines[0]
        );
        assert!(lines[1].contains("interlocking"));
        assert!(run(&parse(&args(&["--bond", "--hardware"])).unwrap()).is_err());
    }

    #[test]
    fn a_diffuser_distance_coupon_for_the_owners_strip() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (files, lines) = run(&parse(&args(&["--diffuser-distance"])).unwrap()).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["distance_coupon.3mf", "distance_holder.stl"]);
        assert!(lines[0].contains("WS2812B ECO"), "{}", lines[0]);
        assert!(lines[0].contains("34 mm along the strip"), "{}", lines[0]);
        assert!(lines[2].contains("5, 10, 15, 20, 25 mm"), "{}", lines[2]);
        let (_, l144) = run(&parse(&args(&[
            "--diffuser-distance",
            "--strip",
            "btf-ws2812b-144-ip30",
        ]))
        .unwrap())
        .unwrap();
        // 144/m: two pitches are 14 mm, so the 20 mm floor.
        assert!(l144[0].contains("20 mm along the strip"), "{}", l144[0]);
        assert!(parse(&args(&["--strip", "ws9999"])).is_err());
        assert!(run(&parse(&args(&["--strip", "btf-ws2812b-144-ip30"])).unwrap()).is_err());
        assert!(run(&parse(&args(&["--diffuser-distance", "--bond"])).unwrap()).is_err());
    }

    #[test]
    fn a_joint_coupon() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (files, lines) = run(&parse(&args(&["--joints"])).unwrap()).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "joint_coupon.3mf");
        assert!(files[0].1.starts_with(b"PK"));
        assert!(
            lines[0].contains("0.1, 0.15, 0.2, 0.25, 0.3 mm clearance"),
            "{}",
            lines[0]
        );
        assert!(lines[3].contains("--frame-joint"));
        assert!(run(&parse(&args(&["--joints", "--bond"])).unwrap()).is_err());
    }
}
