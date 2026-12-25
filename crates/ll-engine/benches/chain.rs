//! The 7-layer chain latency (ARCHITECTURE §4, ENGINEERING §7.1): an edit to
//! the front layer of a 260 mm, 7-layer spaced stack recomposes the front
//! and re-runs cover → construct → finalize for every layer behind it.
//! Budgets are set from this measurement on the reference machine.

use criterion::{Criterion, criterion_group, criterion_main};
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn};
use ll_model::ids::{BandId, LayerId};
use ll_model::project::{
    Assembly, Band, Form, Layer, LayerRole, MakeOptions, Outline, ParamKey, ParamValue, Piece,
};
use ll_model::units::Um;
use std::collections::BTreeSet;
use std::hint::black_box;
use std::sync::Arc;

fn um(v: i32) -> Um {
    Um::new_checked(i64::from(v)).unwrap_or(Um::ZERO)
}

fn web(id: u32, spokes: i64, twist: i64) -> Arc<Band> {
    Arc::new(Band {
        id: BandId::new(id),
        family: "web".to_owned(),
        params: [
            ("spokes", ParamValue::Int(spokes)),
            ("rings", ParamValue::Int(3)),
            ("twist", ParamValue::Int(twist)),
            ("rim", ParamValue::Len(um(14_000))),
        ]
        .into_iter()
        .map(|(k, v)| (ParamKey(k.to_owned()), v))
        .collect(),
        seed: 0,
    })
}

fn stack(front_twist: i64) -> Piece {
    let layers = (0..7u32)
        .map(|i| {
            let role = match i {
                0 => LayerRole::Back,
                6 => LayerRole::Front,
                _ => LayerRole::Body,
            };
            let twist = if i == 6 {
                front_twist
            } else {
                i64::from(i) * 8_000
            };
            Arc::new(Layer {
                id: LayerId::new(i + 1),
                role,
                bands: vec![web(100 + i, 24 + 4 * i64::from(i), twist)],
            })
        })
        .collect();
    Piece {
        form: Form::ShadowBox,
        assembly: Assembly::Spaced { gap: um(6_000) },
        gaps: Vec::new(),
        outline: Outline::Circle {
            diameter: um(260_000),
        },
        layers,
        make: MakeOptions::default(),
        locks: BTreeSet::new(),
        next_id: 200,
    }
}

fn profiles() -> ProfilesIn {
    let b = ll_export::builtins::builtins().ok();
    let m = b.as_ref().and_then(|b| b.material("ply-3mm-20w"));
    match m {
        Some(m) => ProfilesIn::new(m, 3_000),
        None => unreachable_profiles(),
    }
}

#[expect(clippy::panic, reason = "bench setup: the built-in profile must exist")]
fn unreachable_profiles() -> ProfilesIn {
    panic!("built-in ply profile missing")
}

fn chain(c: &mut Criterion) {
    let p = profiles();
    let mut g = c.benchmark_group("seven_layer_260mm");
    g.sample_size(10);
    g.bench_function("cold_full", |b| {
        b.iter(|| {
            Evaluator::new(1 << 30)
                .evaluate(black_box(&stack(30_000)), &p, Lod::Full)
                .map(|e| e.issues.len())
        });
    });
    for (name, lod) in [
        ("front_edit_coarse", Lod::Coarse),
        ("front_edit_full", Lod::Full),
    ] {
        let mut ev = Evaluator::new(1 << 30).with_meshes();
        let _ = ev.evaluate(&stack(30_000), &p, lod);
        let mut twist = 30_000;
        g.bench_function(name, |b| {
            b.iter(|| {
                // A new twist each time: always a cache miss for the front layer.
                twist += 37;
                ev.evaluate(black_box(&stack(twist)), &p, lod)
                    .map(|e| e.computed.len())
            });
        });
    }
    g.finish();
}

/// The export budget (PLAN §6.3: ≤ 3 s a layer, ≤ 20 s a 7-layer stack)
/// re-measured on escape-time and Chladni layers (M3b): a 260 mm Julia
/// tunnel and a 260 mm Chladni stack, seven layers each, evaluated cold
/// with full checks.
fn escape_time(c: &mut Criterion) {
    let p = profiles();
    let wood = ll_gen::recipe::Wood::PLY;
    let Some(piece) = ll_gen::recipe::julia_piece(7, 260_000, 6_000, wood, "rabbit") else {
        return;
    };
    let mut g = c.benchmark_group("escape_time_260mm");
    g.sample_size(10);
    g.bench_function("julia_tunnel_cold_full", |b| {
        b.iter(|| {
            Evaluator::new(1 << 30)
                .evaluate(black_box(&piece), &p, Lod::Full)
                .map(|e| e.issues.len())
        });
    });
    // And on Chladni layers: seven figures, coarse to fine.
    let chladni = ll_gen::recipe::chladni_piece(7, 260_000, 6_000, wood);
    g.bench_function("chladni_stack_cold_full", |b| {
        b.iter(|| {
            Evaluator::new(1 << 30)
                .evaluate(black_box(&chladni), &p, Lod::Full)
                .map(|e| e.issues.len())
        });
    });
    g.finish();
}

use ll_engine::coordinator::{Coordinator, Msg, Update};
use ll_engine::document::Change;

fn twist_edit(seq: u64, twist: i64) -> Msg {
    let edit = ll_model::edit::Edit::SetParam {
        layer: LayerId::new(7),
        band: BandId::new(106),
        key: ParamKey("twist".into()),
        value: ParamValue::Int(twist),
    };
    let gesture = None;
    Msg::Change {
        seq,
        change: Change::Edit { edit, gesture },
    }
}

/// Runs every job inline and feeds the results back until idle.
fn drain(coord: &mut Coordinator, mut out: Vec<Update>) -> Vec<Update> {
    loop {
        let jobs = coord.take_jobs();
        if jobs.is_empty() {
            return out;
        }
        for j in jobs {
            out.extend(coord.handle_guarded(Msg::Done(j.run())));
        }
    }
}

/// A coordinator on the 7-layer stack with everything evaluated.
fn warm_coordinator() -> Coordinator {
    use ll_model::profiles::LaserSoftware;
    use ll_model::project::{Document, History, JobSetup, Project};
    let project = Project {
        format: 1,
        name: "Bench".into(),
        piece: Arc::new(stack(30_000)),
        recipe: None,
        made: None,
        setup: Arc::new(JobSetup {
            machine: "atomstack-a20-pro".into(),
            stock_by_layer: std::collections::BTreeMap::new(),
            laser_software: LaserSoftware::LightBurn,
        }),
    };
    let mut coord = Coordinator::new(Document {
        project: Arc::new(project),
        acks: std::collections::BTreeMap::new(),
        history: History::default(),
    });
    let first = coord.handle_guarded(Msg::SetProfiles(profiles()));
    drop(drain(&mut coord, first));
    coord
}

fn coordinator_messages(c: &mut Criterion) {
    let mut g = c.benchmark_group("coordinator_message");
    // ARCHITECTURE §5: ≤ 1 ms of coordinator work per message.
    let mut coord = warm_coordinator();
    let mut seq = 0u64;
    g.bench_function("edit_7_layers", |b| {
        b.iter(|| {
            seq += 1;
            let twist = 30_000 + i64::try_from(seq % 1_000).unwrap_or(0) * 11;
            let out = coord.handle_guarded(twist_edit(seq, twist));
            // Each job's result comes back as a Done; here they are cancelled
            // by the next edit, as during a fast drag.
            for j in coord.take_jobs() {
                j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                drop(coord.handle_guarded(Msg::Done(j.run())));
            }
            out.len()
        });
    });
    // Both revs fully cached: each message walks the graph and publishes an
    // evaluation (the cost of undo/redo and of the last Done of a rev).
    let mut coord = warm_coordinator();
    let first = coord.handle_guarded(twist_edit(1, 31_000));
    drop(drain(&mut coord, first));
    g.bench_function("undo_redo_cached_7_layers", |b| {
        b.iter(|| {
            let mut step = |change| coord.handle_guarded(Msg::Change { seq: 1, change });
            let (a, r) = (step(Change::Undo), step(Change::Redo));
            assert!(
                a.iter()
                    .chain(&r)
                    .filter(|u| matches!(u, Update::Evaluated { .. }))
                    .count()
                    == 2,
                "both steps publish"
            );
            a.len() + r.len()
        });
    });
    g.finish();
}

criterion_group!(benches, chain, coordinator_messages, escape_time);
criterion_main!(benches);
