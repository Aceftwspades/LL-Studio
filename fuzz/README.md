# Fuzzing

A separate cargo workspace with a pinned nightly (`rust-toolchain.toml`). The nightly CI job runs every target for 5 minutes.

| Target | What it checks |
|---|---|
| `parse_mm` | the exact decimal millimetre parser never panics, and accepted values round-trip through `Display` |

M1 adds the arrangement target (PLAN §3.1a).
