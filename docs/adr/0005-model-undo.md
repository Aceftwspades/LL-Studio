# ADR-0005: Immutable Arc model; undo as a ring of roots; acks and history outside undo
- **Status:** accepted, 2026-11-21; amended round 16; history as built added 2026-12-25.
- **Context:** apply/revert commands, snapshots for workers and autosave consistency conflicted (round 15). Round 16 found that acks and starred history inside the undo root let Ctrl+Z revoke acknowledgements.
- **Decision:**
  - **Model:** `Document { project: Arc<Project>, acks, history }`. Only `project` is undoable: an Edit produces a new root, and undo is a ring of 200 roots.
  - **Revisions:** every committed root (including undo/redo) gets a new strictly increasing rev.
  - **Edits and intents:** Intent and Edit are separate types. Drags are coalesced by gesture id; typed values commit on lost focus.
  - **Autosave:** an immutable snapshot is serialised to a recovery sidecar on the IO thread.
  - **History (built 2026-12-25, `ll_model::history`):** whole designs (piece, recipe, the piece as made), noted by one kind of change only, `Change::Draw`. Bringing one back is an edit like any other (`Edit::Restore`), so undo covers it. A star is a change without a new rev. A project file and its recovery copy have only the starred ones.
- **Consequences:** trivial consistency; memory scales with changed parameters only; acknowledgements survive undo.
