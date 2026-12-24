//! Saved offcuts for the CLI (PLAN §2.3): `mandala` cuts its spacers and
//! fence arcs into the saved offcuts of its material first, then saves what
//! its own sheets leave. `ll-cli offcuts` lists them; `ll-cli offcuts clear`
//! forgets them all, `ll-cli offcuts drop ID` one.

use crate::mandala::SheetFile;
use ll_model::offcut::Offcut;
use ll_model::words::count;

/// The saved offcuts of `material` at `thickness`, or none (no profile
/// folder, nothing saved, or an unreadable file, which is reported).
pub(crate) fn load_for(material: &str, thickness: i32) -> Vec<Offcut> {
    let Some(dir) = crate::out::profile_dir() else {
        return Vec::new();
    };
    match ll_io::offcuts::load(&dir) {
        Ok(all) => all
            .into_iter()
            .filter(|o| o.material == material && o.thickness == thickness)
            .collect(),
        Err(e) => {
            crate::out::err_line(&format!("offcuts not used: {e}"));
            Vec::new()
        }
    }
}

/// After a run's sheets are written to `dir_written`: the offcuts it used
/// are replaced by what is left of them, and what each fresh sheet leaves
/// is added. Returns the lines to print.
pub(crate) fn after_run(
    used_from: &[Offcut],
    sheets: &[SheetFile],
    dir_written: &str,
    material: &str,
    thickness: i32,
) -> Vec<String> {
    let Some(dir) = crate::out::profile_dir() else {
        return Vec::new();
    };
    let mut all = match ll_io::offcuts::load(&dir) {
        Ok(a) => a,
        Err(e) => return vec![format!("offcuts not saved: {e}")],
    };
    let written: Vec<ll_io::offcuts::Written> = sheets
        .iter()
        .map(|s| ll_io::offcuts::Written {
            path: format!("{dir_written}/{}", s.name),
            size: (s.doc.width_um, s.doc.height_um),
            offcut: s.offcut.and_then(|i| used_from.get(i)).cloned(),
            free: s.free.clone(),
        })
        .collect();
    let (used, added) = ll_io::offcuts::update(
        &mut all,
        &written,
        &crate::out::today(),
        material,
        thickness,
    );
    if let Err(e) = ll_io::offcuts::save(&dir, &all) {
        return vec![format!("offcuts not saved: {e}")];
    }
    lines(used, added)
}

/// What a run did with offcuts, in words.
pub(crate) fn lines(used: usize, added: usize) -> Vec<String> {
    let mut lines = Vec::new();
    if used > 0 {
        lines.push(format!(
            "Offcuts: {} used for spacers or fence arcs, saving fresh sheets; the files say which.",
            count(used, "saved offcut")
        ));
    }
    if added > 0 {
        lines.push(format!(
            "Offcuts: what's left of {} is saved for later spacers and fence arcs (keep the leftovers; `ll-cli offcuts` lists them, `ll-cli offcuts drop ID` forgets one).",
            count(added, "sheet")
        ));
    }
    lines
}

/// `ll-cli offcuts [clear | drop ID]`.
pub(crate) fn command(args: &[String]) -> Result<Vec<String>, String> {
    let dir = crate::out::profile_dir().ok_or("no profile folder")?;
    let mut all = ll_io::offcuts::load(&dir)?;
    match args {
        [] => {
            if all.is_empty() {
                return Ok(vec!["No saved offcuts.".to_owned()]);
            }
            Ok(all
                .iter()
                .map(|o| {
                    let biggest = o
                        .free
                        .iter()
                        .max_by_key(|f| f.area())
                        .map(|f| format!("{} × {} mm", f.w / 1_000, f.h / 1_000))
                        .unwrap_or_default();
                    format!(
                        "{}  {} {} mm  from {}  {} mm² free (largest {biggest})",
                        o.id,
                        o.material,
                        f64::from(o.thickness) / 1_000.0,
                        o.from,
                        o.free_mm2()
                    )
                })
                .collect())
        }
        [c] if c == "clear" => {
            let n = all.len();
            ll_io::offcuts::save(&dir, &[])?;
            Ok(vec![format!("Forgot {}.", count(n, "offcut"))])
        }
        [c, id] if c == "drop" => {
            let before = all.len();
            all.retain(|o| &o.id != id);
            if all.len() == before {
                return Err(format!("no offcut `{id}` (`ll-cli offcuts` lists them)"));
            }
            ll_io::offcuts::save(&dir, &all)?;
            Ok(vec![format!("Forgot offcut {id}.")])
        }
        _ => Err("expected `offcuts`, `offcuts clear` or `offcuts drop ID`".to_owned()),
    }
}
