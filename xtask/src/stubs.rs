//! Placeholders for tasks that M0 T12 implements (they pass so CI stays green).
use crate::util;

/// Prints a stub notice and succeeds.
pub(crate) fn stub(name: &str) -> Result<(), String> {
    util::print(&format!("{name}: stub (T12)"));
    Ok(())
}
