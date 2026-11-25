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

criterion_group!(benches, chain);
criterion_main!(benches);
