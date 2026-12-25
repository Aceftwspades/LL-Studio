# ADR-0008: Early cutoff at Finalize, keyed on feature content
- **Status:** accepted, 2026-11-25 (from the M1 7-layer chain measurement); superseded by the update below, 2026-12-25.
- **Context:**
  - ARCHITECTURE §4 keys every stage on its upstream **keys**, and §4 "Serial chain cost" allows early cutoff only through an ADR.
  - The M1 chain bench (`crates/ll-engine/benches/chain.rs`: a 260 mm, 7-layer spaced stack of `web` layers) measured a front-layer edit at ≈ 1.0 s at Coarse LOD and ≈ 2.5 s at Full. Nearly all of it was S5 erosions.
  - **Why:** editing layer j changes the cover H_i of every layer behind it. That re-keys S6(i), which re-keys S7(i) and so M_i, which re-erodes layer i for every layer behind *it*. All 21 erosions re-ran, although no back layer's written geometry had changed: S6 placed the same spacers.
- **Decision:**
  1. **S7 Finalize is keyed on the content of S6's geometric output, not on S6's key.** Its inputs are S3's key plus the S6 feature geometry itself (M1: spacer centres, a few points). S6's findings still go to the issue set from S6's own output.
  2. When a cover change doesn't move a feature, S7's key is unchanged, M_i comes from the cache, and the chain stops at that layer's S6.
  3. **Exactness:** S7 reads only what is in its key (the feature geometry and S3), so equal keys still mean equal outputs. The key-completeness test covers it: changing a front layer re-keys the back layer's S5 and S6 but not its S7.
  4. **Scope:** this is the only content-keyed edge. When S6 places features that depend on H_i (labels and pins in M2a), their geometry is in S7's key, so a moved label still re-keys S7, as it must.
  5. S5 is also split into one **erosion per (layer, front layer)** pair (`ErodeIn`), cached separately. H_i is their union, read with non-zero fill, so no explicit union is computed.
- **Consequences:**
  - A front edit costs one erosion per layer behind, plus each layer's S6 check, instead of all n(n−1)/2 erosions.
  - ARCHITECTURE §4's "Serial chain cost" note points here. The 7-layer chain budget in ENGINEERING §7.1 is set from the measurement after this change.

## Update (2026-12-25): the chain is gone, and the cutoff with it
- **S6 no longer reads S5.** Where spacers, pins and the number go has always followed from the outline alone; S6 read the hidden area only to report a feature that shows. That check is S5 itself now, after S7: it reads the layer's features and the written layers in front, makes issues and nothing else, and runs at Full LOD only.
- **So nothing that's cut waits for another layer** (but S3 for a layer whose bars or back texture keep behind the wood in front), and there's nothing to cut off early. S7 is keyed on S6's key again: no stage is keyed on content, except S10's tiles.
- **The per-pair erosions (`ErodeIn`) are gone too.** S5 asks the question round the features: grow each by the depth × tan 30°, take the front layer's wood away, and grow what's open back. It's the same answer as eroding the whole layer (tested against it), for a few discs instead of a sheet of lace.
- **S8 passes the open window along** from the front layer to the back, where each layer used to subtract the wood of all the layers in front again.
- **Measured** (bench `chain`, cloud container, together with that week's faster offsets): a front edit 26 ms at Coarse and 0.28 s at Full, a cold Full evaluation 0.62 s. Before: 0.36 s, 0.71 s and 2.8 s.
