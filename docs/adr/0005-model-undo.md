# ADR-0005: Immutable Arc model; undo as a ring of roots
- **Status:** accepted.
- **Context:** apply/revert commands, snapshots for workers and autosave consistency conflicted (round 15).
- **Decision:** `Arc<Project>` with structural sharing; an Edit produces a new root; undo is a ring of 200 roots; Intent and Edit are separate types; drags are coalesced by gesture id; autosave serialises an immutable root on the IO thread.
- **Consequences:** trivial consistency; memory scales with changed parameters only.
