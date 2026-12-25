//! `ll-cli mockup` (PLAN §9.1, M2c): a PNG mock-up of the assembled piece,
//! rendered without a window: every part at its true place, wood-toned,
//! lit from the upper left with soft shadows on the wall behind.
//!
//! With `--out FILE.glb` it writes the same parts as a binary glTF model
//! instead (M4): flat colours, charred walls, no GPU needed.

use crate::piece::Rules;
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, Up};
use ll_engine::scene::{Role, drawn, scene_woods};
use ll_engine::stock::Stock;
use ll_mesh::face::Face;
use ll_model::profiles::MaterialProfile;
use ll_model::project::{JobSetup, Piece};
use ll_render::{Finish, Instance, View};

/// What to render.
pub(crate) struct Options {
    /// A saved project, or the mandala command's options.
    project: Option<String>,
    mandala: Option<crate::mandala::Options>,
    rules: Rules,
    thickness: i32,
    stock: (i32, i32),
    finish: Option<String>,
    size: [u32; 2],
    supersample: u32,
    pub(crate) view: View,
    pub(crate) out: String,
    /// `--material` for a project: this wood in place of its own.
    other_wood: bool,
}

fn degrees(v: Option<&String>, name: &str) -> Result<f32, String> {
    v.and_then(|v| v.parse::<f32>().ok())
        .filter(|d| d.abs() <= 80.0)
        .map(f32::to_radians)
        .ok_or_else(|| format!("{name} needs degrees, −80 to 80"))
}

/// Parses the options: the mock-up's own, the rest for the mandala.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        project: None,
        mandala: None,
        rules: Rules::default(),
        thickness: 3_000,
        stock: (304_800, 304_800),
        finish: None,
        size: [1_600, 1_200],
        supersample: 2,
        view: View {
            yaw: 20f32.to_radians(),
            pitch: 14f32.to_radians(),
            ..View::default()
        },
        out: "ll-mockup.png".to_owned(),
        other_wood: false,
    };
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--project" => o.project = Some(val.ok_or("--project needs a .llproj file")?.clone()),
            "--out" => o.out = val.ok_or("--out needs a .png or .glb file")?.clone(),
            "--size" => {
                let (w, h) = val
                    .and_then(|v| v.split_once('x'))
                    .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
                    .filter(|&(w, h)| (64..=8_192).contains(&w) && (64..=8_192).contains(&h))
                    .ok_or("--size needs WxH in pixels, 64 to 8192 each, e.g. 1600x1200")?;
                o.size = [w, h];
            }
            "--supersample" => {
                o.supersample = val
                    .and_then(|v| v.parse().ok())
                    .filter(|k| (1..=4).contains(k))
                    .ok_or("--supersample is 1 to 4")?;
            }
            "--yaw" => o.view.yaw = degrees(val, name)?,
            "--pitch" => o.view.pitch = degrees(val, name)?,
            "--explode" => {
                o.view.explode = val
                    .and_then(|v| v.parse().ok())
                    .filter(|e: &f32| (0.0..=1.0).contains(e))
                    .ok_or("--explode is 0 (assembled) to 1")?;
            }
            "--halo" => {
                o.view.halo = val
                    .and_then(|v| v.parse().ok())
                    .filter(|e: &f32| (0.0..=1.0).contains(e))
                    .ok_or("--halo is 0 (masked: no smoke stain) to 1")?;
            }
            "--no-wall" => {
                o.view.wall = false;
                i += 1;
                continue;
            }
            "--night" => {
                o.view.night = true;
                i += 1;
                continue;
            }
            "--transparent" => {
                o.view.transparent = true;
                o.view.wall = false;
                i += 1;
                continue;
            }
            "--stain" => {
                o.finish = Some(
                    val.ok_or("--stain needs tunnel, ombre or alternate")?
                        .clone(),
                );
            }
            _ => {
                // Not ours: the mandala's (a flag, or a flag and its value).
                rest.push(args[i].clone());
                if let Some(v) = val
                    && !v.starts_with("--")
                {
                    rest.push(v.clone());
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
        }
        i += 2;
    }
    if o.project.is_some() {
        // A project carries its own design; only the wood can be given.
        let mut j = 0;
        while j < rest.len() {
            match rest[j].as_str() {
                "--material" => {
                    o.rules.material = rest.get(j + 1).cloned().ok_or("--material needs an id")?;
                    o.other_wood = true;
                }
                "--thickness" => o.thickness = crate::piece::um(rest.get(j + 1), "--thickness")?,
                other => {
                    return Err(format!(
                        "with --project, `{other}` isn't used (give it the wood only)"
                    ));
                }
            }
            j += 2;
        }
    } else {
        let (m, _) = crate::mandala::parse(&rest)?;
        o.rules = m.rules.clone();
        o.thickness = m.thickness;
        o.stock = m.stock;
        if o.finish.is_none() {
            o.finish.clone_from(&m.finish);
        }
        o.mandala = Some(m);
    }
    if o.finish
        .as_deref()
        .is_some_and(|f| !["tunnel", "ombre", "alternate", "none"].contains(&f))
    {
        return Err("--stain is tunnel, ombre, alternate or none".to_owned());
    }
    o.view.grain_along_x = o.rules.grain_along_x;
    Ok(o)
}

/// A rendered mock-up: RGBA pixels, their size, lines to print.
type Rendered = (Vec<u8>, [u32; 2], Vec<String>);

/// What a mock-up made.
pub(crate) enum Made {
    /// RGBA pixels and their size.
    Png(Vec<u8>, [u32; 2]),
    /// A binary glTF model.
    Glb(Vec<u8>),
}

/// Whether `out` names a GLB model rather than a picture.
fn wants_glb(out: &str) -> bool {
    std::path::Path::new(out)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
}

/// Laser-charred plywood edges, linear RGB.
const CHAR: [f32; 3] = [0.035, 0.022, 0.014];

/// `drawn`'s parts as a GLB: one mesh per slab and colour, caps in the
/// part's colour and walls charred where the laser cut them (wood), the
/// part's own colour otherwise, and what's burnt into the layers as parts of
/// its own; metres, y up, the front toward +z.
fn glb_of(d: &ll_engine::scene::Drawn, instances: &[Instance]) -> Result<Vec<u8>, String> {
    use ll_print::glb::{Material, Mesh, Node, glb};
    use std::collections::BTreeMap;
    let key = |c: [f32; 3]| c.map(f32::to_bits);
    let mut materials: Vec<Material> = Vec::new();
    let mut mat_of = BTreeMap::<([u32; 3], u8), usize>::new();
    let mut material = |c: [f32; 3], finish: Finish| -> usize {
        let kind = match finish {
            Finish::Wood => 0,
            Finish::Acrylic => 1,
            Finish::Burnt => 3,
            _ => 2,
        };
        *mat_of.entry((key(c), kind)).or_insert_with(|| {
            let (name, roughness) = match kind {
                0 if c == CHAR => ("char", 0.95),
                0 => ("wood", 0.8),
                1 => ("acrylic", 0.3),
                3 => ("burnt wood", 0.95),
                _ => ("pla", 0.5),
            };
            materials.push(Material {
                name: format!("{name} {}", materials.len()),
                rgba: [c[0], c[1], c[2], 1.0],
                roughness,
            });
            materials.len() - 1
        })
    };
    let mut meshes: Vec<Mesh> = Vec::new();
    let mut mesh_of = BTreeMap::<(usize, usize, usize), usize>::new();
    let mut nodes = Vec::with_capacity(instances.len());
    for (k, ((q, burnt), inst)) in d.all().zip(instances).enumerate() {
        let color = if burnt {
            ll_render::burnt(inst.color)
        } else {
            inst.color
        };
        let cap = material(color, inst.finish);
        let wall = match inst.finish {
            Finish::Wood => material(CHAR, Finish::Wood),
            _ => cap,
        };
        let slab = &d.slabs[q.slab];
        let m = *mesh_of.entry((q.slab, cap, wall)).or_insert_with(|| {
            let all = slab.indices();
            let caps = all.len() - slab.walls.len();
            let mut primitives = vec![(all[..caps].to_vec(), cap)];
            if all.len() > caps {
                primitives.push((all[caps..].to_vec(), wall));
            }
            meshes.push(Mesh {
                name: format!("part {}", meshes.len()),
                positions: slab
                    .vertices
                    .iter()
                    .map(|v| v.p.map(|c| c / 1_000.0))
                    .collect(),
                normals: slab.vertices.iter().map(|v| v.n).collect(),
                primitives,
            });
            meshes.len() - 1
        });
        let name = match q.role {
            Role::Layer(i) if burnt => format!("layer {}, burnt", i + 1),
            Role::Layer(i) => format!("layer {}", i + 1),
            Role::Diffuser => "diffuser".to_owned(),
            Role::Comb => format!("comb {k}"),
            Role::PrintedFrame => format!("printed frame {k}"),
            Role::LedStrip => format!("LED ring {k}"),
            Role::Baffle => format!("baffle {k}"),
            Role::Spacer => format!("spacer {k}"),
            Role::FrameRing | Role::FrameLip | Role::FrameBack => format!("frame {k}"),
        };
        nodes.push(Node {
            name,
            mesh: m,
            translation: q.at.map(|c| c / 1_000.0),
        });
    }
    glb(&meshes, &materials, &nodes).map_err(|e| e.to_string())
}

/// The scene's LEDs as the renderer takes them.
pub(crate) fn render_leds(l: &ll_engine::scene::Lights) -> Vec<ll_render::Led> {
    l.leds
        .iter()
        .map(|p| ll_render::Led {
            at: p.at,
            dir: p.dir,
            color: ll_render::LED_WARM.map(|c| c * ll_render::LED_POWER),
        })
        .collect()
}

/// The colour of each of the woods.
fn tones(stock: &Stock) -> Vec<[f32; 3]> {
    let name = |m: &MaterialProfile| format!("{} {}", m.id, m.name);
    let woods = stock.woods().iter();
    woods.map(|m| ll_render::wood_tone(&name(m))).collect()
}

/// The surface behind the stack, as the renderer takes it.
pub(crate) fn plane((z, from_behind): (f32, bool)) -> ll_render::Plane {
    ll_render::Plane { z, from_behind }
}

/// What a project's `piece` is cut from: its own woods (`setup`), or
/// `--material` in place of the piece's.
fn cut_from(o: &Options, setup: &JobSetup, piece: &Piece) -> Result<Stock, String> {
    let all = &crate::catalog::get()?.profiles;
    let mut setup = setup.clone();
    if o.other_wood {
        setup.wood = None;
    }
    let usual = o.rules.material()?;
    let own = setup.wood.as_ref().and_then(|id| all.material(id));
    Ok(Stock::of(all, own.unwrap_or(&usual), &setup, piece))
}

/// What to show, and what it's cut from.
fn subject(o: &Options) -> Result<(Piece, Stock), String> {
    let (piece, stock) = match (&o.project, &o.mandala) {
        (Some(path), _) => {
            let bytes =
                crate::out::read_bytes(path).map_err(|e| format!("couldn't read {path}: {e}"))?;
            let loaded = ll_io::project_file::from_bytes(&bytes).map_err(|e| e.to_string())?;
            let project = &loaded.document.project;
            let stock = cut_from(o, &project.setup, &project.piece)?;
            ((*project.piece).clone(), stock)
        }
        (None, Some(m)) => {
            // As the mandala command makes it: its gaps and LED rings too.
            let mut p = crate::mandala::piece(m);
            crate::mandala::apply_gaps(&mut p, m)?;
            let stock = crate::mandala::stock(m, p.layers.len())?;
            (p, stock)
        }
        (None, None) => return Err("nothing to render".to_owned()),
    };
    Ok(match &o.finish {
        Some(stain) => (piece, stock.stained(Some(stain))),
        None => (piece, stock),
    })
}

/// Renders the mock-up (or builds its GLB model), with lines to print.
pub(crate) fn run(o: &Options) -> Result<(Made, Vec<String>), String> {
    let (piece, stock) = subject(o)?;
    let rules = Rules {
        material: stock.own().id.clone(),
        ..o.rules.clone()
    };
    let profiles = stock.profiles(rules.profiles(o.thickness)?, &piece);
    let eval = Evaluator::new(1 << 30)
        .with_meshes()
        .evaluate(&piece, &profiles, Lod::Full)
        .map_err(|e| e.to_string())?;
    let faces: Vec<Option<&Face>> = eval
        .layers
        .iter()
        .map(|l| l.mesh.as_ref().map(Up::face))
        .collect();
    let n = piece.layers.len();
    let sc = scene_woods(&piece, o.thickness, o.stock, stock.of_layer());
    let d = drawn(&sc, &faces);
    let tones = tones(&stock);
    let tone = tones[0];
    let stain = stock.strengths();
    // At night the LEDs glow and light the layers (PLAN §9's preview).
    let lights = ll_engine::scene::lights(&piece, o.thickness, o.stock);
    let night = o.view.night;
    let instances: Vec<Instance> = d
        .all()
        .map(|(q, burnt)| {
            let (color, layer, finish) = match q.role {
                Role::Layer(i) => (
                    ll_render::stained(tones[stock.of_layer()[i]], stain[i]),
                    u32::try_from(i).ok(),
                    if burnt { Finish::Burnt } else { Finish::Wood },
                ),
                // A forward ring's band glows at night, lit from inside.
                Role::Diffuser if night && lights.band => (
                    ll_render::LED_WARM.map(|c| c * 0.16),
                    None,
                    Finish::Emissive,
                ),
                Role::Diffuser => ([0.86, 0.86, 0.84], None, Finish::Acrylic),
                // The LEDs' face: a warm white band, glowing at night.
                Role::LedStrip if night => (ll_render::LED_WARM, None, Finish::Emissive),
                Role::LedStrip => ([0.95, 0.9, 0.78], None, Finish::Plain),
                // Black PLA, as in the app's 3D view.
                Role::Comb | Role::PrintedFrame | Role::Baffle => {
                    ([0.05, 0.05, 0.05], None, Finish::Plain)
                }
                Role::Spacer | Role::FrameRing | Role::FrameLip | Role::FrameBack => {
                    (tone.map(|c| c * 0.92), None, Finish::Wood)
                }
            };
            Instance {
                mesh: q.slab,
                at: q.at,
                color,
                layer,
                finish,
                grain: q.grain,
            }
        })
        .collect();
    let tri: usize = d.slabs.iter().map(ll_mesh::Slab::triangles).sum();
    if wants_glb(&o.out) {
        let bytes = glb_of(&d, &instances)?;
        let lines = vec![format!(
            "{} parts ({} layers), {} mm deep, {} triangles; a {} KB model.",
            d.parts.len(),
            n,
            ll_export::svg::write::mm(sc.depth),
            tri,
            bytes.len().div_ceil(1_024)
        )];
        return Ok((Made::Glb(bytes), lines));
    }
    let (device, queue) = ll_render::headless()
        .ok_or("no GPU found (on Linux without one, install mesa-vulkan-drivers for its software renderer)")?;
    let mut r = ll_render::Renderer::new(&device, 4_096);
    r.set_scene(&device, &queue, &d.slabs, &instances);
    if night {
        r.set_leds(
            &device,
            &queue,
            &render_leds(&lights),
            lights.plane.map(plane),
        );
    }
    let k = o.supersample;
    let (px, size) = r
        .still(&device, &queue, o.size, k, &o.view)
        .ok_or("the render failed")?;
    let lines = vec![format!(
        "{} parts ({} layers), {} mm deep, {} triangles; {}×{} px from {}× supersampling.",
        d.parts.len(),
        n,
        ll_export::svg::write::mm(sc.depth),
        tri,
        size[0],
        size[1],
        k
    )];
    Ok((Made::Png(px, size), lines))
}

/// A lamp shade's mock-up (PLAN §9.1: the wrapped shade and the light it
/// throws): the shade assembled, in a corner of a room 500 mm from the
/// wall. At night its bulb lights the room through it; by day the room's
/// light shows the wood.
pub(crate) struct LampShot {
    /// The PNG to write.
    pub(crate) out: String,
    /// The bulb on, the room dark.
    pub(crate) night: bool,
    /// A clear bulb: its light from a filament about 15 mm across, not the
    /// whole frosted glass, so the shade's shadows land sharp.
    pub(crate) clear: bool,
    /// The wood, by name (its tone).
    pub(crate) wood: String,
    /// Pixels, and the supersampling.
    pub(crate) size: [u32; 2],
    pub(crate) supersample: u32,
}

/// Renders `shot` of `shade`: RGBA pixels, their size, lines to print.
pub(crate) fn lamp(shade: &ll_engine::lamp::Shade, shot: &LampShot) -> Result<Rendered, String> {
    use ll_engine::lamp::ShadeKind;
    let d = shade.to_3d();
    let tone = ll_render::wood_tone(&shot.wood);
    let instances: Vec<Instance> = d
        .parts
        .iter()
        .map(|p| {
            let bulb = p.kind == ShadeKind::Bulb;
            Instance {
                mesh: p.slab,
                at: p.at,
                color: if bulb { [0.92, 0.90, 0.86] } else { tone },
                layer: None,
                finish: if bulb { Finish::Emissive } else { Finish::Wood },
                grain: p.grain,
            }
        })
        .collect();
    let (device, queue) = ll_render::headless()
        .ok_or("no GPU found (on Linux without one, install mesa-vulkan-drivers for its software renderer)")?;
    let mut r = ll_render::Renderer::new(&device, 4_096);
    let (height, _) = d.size;
    // The room: the wall 500 mm behind the bulb (as the shadow preview
    // has it), the ceiling 450 mm above the shade, a table 350 mm below.
    r.set_bulb(
        &device,
        &queue,
        Some(ll_render::Bulb {
            at: d.light.0,
            radius: if shot.clear {
                d.light.1.min(7.5)
            } else {
                d.light.1
            },
            shade: d.near,
            wall: d.light.0[2] - 500.0,
            ceiling: height + 450.0,
            floor: -350.0,
        }),
    );
    r.set_scene(&device, &queue, &d.slabs, &instances);
    let view = View {
        yaw: 24f32.to_radians(),
        pitch: 10f32.to_radians(),
        zoom: 0.5,
        night: shot.night,
        ..View::default()
    };
    let (px, size) = r
        .still(&device, &queue, shot.size, shot.supersample, &view)
        .ok_or("the render failed")?;
    let tri: usize = d.slabs.iter().map(ll_mesh::Slab::triangles).sum();
    let lines = vec![format!(
        "the shade assembled, {} by its {} bulb ({:.0} mm glass, {:.0} mm from the panels at the nearest), the wall 500 mm behind; {} triangles; {}×{} px.",
        if shot.night { "lit at night" } else { "by day" },
        if shot.clear { "clear" } else { "frosted" },
        d.light.1 * 2.0,
        d.near,
        tri,
        size[0],
        size[1]
    )];
    Ok((px, size, lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::ids::LayerId;
    use ll_model::profiles::LaserSoftware;

    /// A project is shown in its own woods, whatever laser they're for.
    #[test]
    fn a_project_is_shown_in_its_own_woods() {
        let piece = ll_gen::recipe::mandala_piece(3, 180_000, 6_000, ll_gen::recipe::Wood::PLY);
        let setup = |wood: Option<&str>, front: &str| JobSetup {
            machine: String::new(),
            stock_by_layer: [(LayerId::new(3), front.to_owned())].into(),
            laser_software: LaserSoftware::LightBurn,
            wood: wood.map(str::to_owned),
            stain: Some("ombre".to_owned()),
        };
        let of = |extra: &[&str], setup: &JobSetup| {
            let args = [&["--project", "x.llproj"], extra].concat();
            let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
            let s = cut_from(&parse(&args).unwrap(), setup, &piece).unwrap();
            let ids: Vec<String> = s.woods().iter().map(|m| m.id.clone()).collect();
            (ids.join(" "), s.of_layer().to_vec())
        };
        let made = setup(Some("walnut-3mm-20w"), "cherry-3mm-20w");
        let two = |a: &str, b: &str| (format!("{a} {b}"), vec![0, 0, 1]);
        assert_eq!(of(&[], &made), two("walnut-3mm-20w", "cherry-3mm-20w"));
        let oak = ["--material", "oak-3mm-20w"];
        assert_eq!(of(&oak, &made), two("oak-3mm-20w", "cherry-3mm-20w"));
        // One made for another laser, and one from before pieces had a wood.
        let other = setup(Some("ply-3mm-k40"), "ply-3mm-k40");
        assert_eq!(of(&[], &other), ("ply-3mm-k40".to_owned(), vec![0; 3]));
        let old = setup(None, "walnut-3mm-20w");
        assert_eq!(of(&[], &old), two("ply-3mm-20w", "walnut-3mm-20w"));
    }

    #[test]
    fn rings_in_the_gaps_light_the_layers_behind_at_night() {
        if ll_render::headless().is_none() {
            return; // no GPU here
        }
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let shot = |extra: &[&str]| {
            let mut a = vec!["--layers", "3", "--diameter", "120", "--accept-notes"];
            a.extend_from_slice(extra);
            a.extend_from_slice(&["--night", "--size", "160x160", "--supersample", "1"]);
            let o = parse(&args(&a)).unwrap();
            match run(&o).unwrap().0 {
                Made::Png(px, _) => px
                    .chunks_exact(4)
                    .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
                    .sum::<u64>(),
                Made::Glb(_) => unreachable!(),
            }
        };
        let dark = shot(&[]);
        let lit = shot(&["--led-ring", "all=btf-ws2812b-eco-60-ip30"]);
        // The room is a glimmer at night: the rings make the picture much
        // brighter.
        assert!(lit > dark * 2, "lit {lit} dark {dark}");
    }

    #[test]
    fn a_lamp_at_night_lights_the_room_through_its_shade() {
        if ll_render::headless().is_none() {
            return; // no GPU here
        }
        let l = ll_engine::lamp::Lamp {
            diameter: 200_000,
            top: None,
            sides: None,
            fold: 20_000,
            window: None,
            mount: ll_engine::lamp::Mount::Pendant,
            height: 180_000,
            thickness: 3_000,
            link: 1_500,
            bulb: 60_000,
            socket_hole: None,
            sheet: (304_800, 304_800),
            kerf: (0, 0),
            stock: ll_engine::lamp::Stock::default(),
            fingers: false,
        };
        let made = ll_engine::lamp::make(&l).unwrap();
        let shot = |night| LampShot {
            out: String::new(),
            night,
            clear: true,
            wood: "birch ply".to_owned(),
            size: [240, 180],
            supersample: 1,
        };
        let (night, size, lines) = lamp(&made.shade, &shot(true)).unwrap();
        let (day, _, _) = lamp(&made.shade, &shot(false)).unwrap();
        assert_eq!(size, [240, 180]);
        assert!(
            lines[0].contains("lit at night by its clear bulb"),
            "{}",
            lines[0]
        );
        let lum = |px: &[u8]| -> Vec<u32> {
            px.chunks_exact(4)
                .map(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]))
                .collect()
        };
        let (n, d) = (lum(&night), lum(&day));
        let mean = |v: &[u32]| v.iter().sum::<u32>() / u32::try_from(v.len()).unwrap();
        // The night room is darker than the day's, but where the pendant
        // pours its light (on the table under it) it's bright.
        assert!(
            mean(&n) * 2 < mean(&d),
            "night {} day {}",
            mean(&n),
            mean(&d)
        );
        assert!(n.iter().copied().max().unwrap() > 450);
        // And not one flat colour.
        assert!(n.iter().any(|&v| v != n[0]));
    }

    #[test]
    fn a_small_mandala_mockup_renders() {
        if ll_render::headless().is_none() {
            return; // no GPU here
        }
        let args: Vec<String> = [
            "--layers",
            "3",
            "--diameter",
            "120",
            "--size",
            "160x120",
            "--supersample",
            "1",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let o = parse(&args).unwrap();
        let (Made::Png(px, size), lines) = run(&o).unwrap() else {
            panic!("a picture")
        };
        assert_eq!(size, [160, 120]);
        assert_eq!(px.len(), 160 * 120 * 4);
        // The piece is there: not one flat colour.
        let first = &px[..3];
        assert!(
            px.chunks_exact(4).any(|p| &p[..3] != first),
            "a blank picture"
        );
        // 3 layers on 6 mm gaps of 3 mm discs: 3 × 3 + 2 × 6 = 21 mm deep.
        assert!(lines[0].contains("21 mm deep"), "{}", lines[0]);
        assert!(parse(&["--size".to_owned(), "9x9".to_owned()]).is_err());
    }

    #[test]
    fn a_glb_model_needs_no_gpu_and_holds_every_part() {
        let args: Vec<String> = ["--layers", "3", "--diameter", "120", "--out", "x.GLB"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let o = parse(&args).unwrap();
        let (Made::Glb(b), lines) = run(&o).unwrap() else {
            panic!("a model")
        };
        assert_eq!(&b[..4], b"glTF");
        let jl = u32::from_le_bytes([b[12], b[13], b[14], b[15]]) as usize;
        let json = std::str::from_utf8(&b[20..20 + jl]).unwrap();
        for l in 1..=3 {
            assert!(json.contains(&format!("\"name\":\"layer {l}\"")), "{json}");
        }
        assert!(json.contains("\"spacer "));
        assert!(json.contains("\"name\":\"char "));
        // The front layer sits 21 mm out, less its 3 mm: z = 0.018 m.
        assert!(json.contains(",0.018]}"), "{json}");
        assert!(lines[0].contains("21 mm deep"), "{}", lines[0]);
    }
}
