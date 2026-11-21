# Every CI command, runnable locally (`just <recipe>`). See docs/M0_TASKS.md.

default:
    @just --list

fmt:
    cargo fmt --all -- --check

clippy-toml-check:
    cargo xtask gen-clippy-toml --check

lint-canary:
    cargo xtask lint-canary

lint: fmt clippy-toml-check lint-canary
    cargo clippy --workspace --all-targets --locked -- -D warnings

test:
    cargo nextest run --workspace --locked --profile ci

deny:
    cargo deny check

about:
    cargo about generate about.hbs > target/licences.html

machete:
    cargo machete

bench-gate:
    cargo bench -p ll-core --bench gate

corpus-hash out="target/hashes.json":
    cargo xtask corpus-hash {{out}}

fuzz target="parse_mm" secs="60":
    cd fuzz && cargo fuzz run {{target}} -- -max_total_time={{secs}}

pr-title-check title:
    cargo xtask pr-title-check "{{title}}"

changelog-check base="origin/main":
    cargo xtask changelog-check --base {{base}}

check-stage-versions base="origin/main":
    cargo xtask check-stage-versions --base {{base}}

release version *flags:
    cargo xtask release {{version}} {{flags}}

tag version:
    cargo xtask tag {{version}}

# Everything the PR CI runs, in order.
ci: lint deny test corpus-hash bench-gate
