# ADR-0005: Immutable Arc model; undo as a ring of roots; acks and history outside undo
- **Status:** accepted, 2026-11-21; amended round 16.
- **Context:** apply/revert commands, snapshots for workers and autosave consistency conflicted (round 15). Round 16 found that acks and starred history inside the undo root let Ctrl+Z revoke acknowledgements.
- **Decision:**
  - **Model:** `Document { project: Arc<Project>, acks, history }`. Only `project` is undoable: an Edit produces a new root, and undo is a ring of 200 roots.
  - **Revisions:** every committed root (including undo/redo) gets a new strictly increasing rev.
  - **Edits and intents:** Intent and Edit are separate types. Drags are coalesced by gesture id; typed values commit on lost focus.
  - **Autosave:** an immutable snapshot is serialised to a recovery sidecar on the IO thread.
- **Consequences:** trivial consistency; memory scales with changed parameters only; acknowledgements survive undo.
