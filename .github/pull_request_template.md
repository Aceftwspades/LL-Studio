<!-- Title: Conventional Commits, e.g. `feat(gen): vortex family` or `fix(geometry): inset rounding`. -->

## What and why


## Checklist (ENGINEERING §12)
- [ ] pure crates stay pure (no fs, env, clock, stdio outside ll-io / ll-app / ll-cli)
- [ ] invariant → type or property test
- [ ] new problem → `IssueCode` + params + message (+ fix)
- [ ] stage output changed → `STAGE_VERSION` bump
- [ ] hot path → benchmark numbers
- [ ] model changed → format bump + migration + fixture
- [ ] user-visible → `CHANGELOG.md` entry (Cut output / Files and profiles where they apply), or the `no-changelog` label
- [ ] docs and ADR
