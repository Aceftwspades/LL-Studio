# Independent oracles

Reference outputs produced **outside our Rust code**, so tests don't only confirm the code that wrote them (ENGINEERING §9).

| Folder | Source | Regenerate |
|---|---|---|
| `vigna/` | Sebastiano Vigna's public-domain reference C for SplitMix64 and Xoshiro256** (prng.di.unimi.it), transcribed in `ref.c` | `gcc -O2 -o ref ref.c && ./ref > expected.txt` |

`ll-model`'s RNG tests embed `vigna/expected.txt` and must match it exactly.
