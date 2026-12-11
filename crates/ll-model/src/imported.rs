//! Bring-your-own layers (PLAN M6) in the project: a layer drawn in
//! another program is an ordinary layer whose one band has the family
//! [`FAMILY`], its rings in the band's `rings` parameter as text, so the
//! project file, undo and the stage cache keep it as they keep any band.
//!
//! The text is the rings in µm, design coordinates (y down), centred like
//! the piece's outline: `x,y x,y …` per ring, rings separated by `;`. The
//! rings are read even–odd (the outline solid, a hole in it, an island in
//! the hole…).

use crate::ids::BandId;
use crate::project::{Band, ParamKey, ParamValue};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The imported layer's band family.
pub const FAMILY: &str = "imported";
/// The parameter holding its rings.
pub const RINGS: &str = "rings";
/// The switch that ties loose pieces back with bridges (off: cut as
/// drawn).
pub const BRIDGE: &str = "bridge";

/// The parameter holding a title scored along the bottom of the frame
/// (a street map's place name).
pub const TITLE: &str = "title";
/// Set (1) when the title follows a round frame; else it runs straight.
pub const TITLE_ARC: &str = "title_arc";

/// An imported band's title, and whether it follows a round frame.
#[must_use]
pub fn title(b: &Band) -> Option<(String, bool)> {
    if b.family != FAMILY {
        return None;
    }
    let Some(ParamValue::Text(t)) = b.params.get(&ParamKey(TITLE.to_owned())) else {
        return None;
    };
    let arc = matches!(
        b.params.get(&ParamKey(TITLE_ARC.to_owned())),
        Some(ParamValue::Int(1))
    );
    (!t.trim().is_empty()).then(|| (t.trim().to_owned(), arc))
}

/// `b` with `text` scored along the bottom of the frame, following a round
/// frame if `arc`.
#[must_use]
pub fn with_title(b: &Band, text: &str, arc: bool) -> Arc<Band> {
    let mut b = b.clone();
    b.params.insert(
        ParamKey(TITLE.to_owned()),
        ParamValue::Text(text.to_owned()),
    );
    b.params.insert(
        ParamKey(TITLE_ARC.to_owned()),
        ParamValue::Int(i64::from(arc)),
    );
    Arc::new(b)
}

/// Whether an imported band's loose pieces are bridged.
#[must_use]
pub fn bridged(b: &Band) -> bool {
    b.family == FAMILY
        && matches!(
            b.params.get(&ParamKey(BRIDGE.to_owned())),
            Some(ParamValue::Bool(true))
        )
}

/// `b` with bridging set to `on` (left out when off, so a band cut as
/// drawn keeps its stage keys).
#[must_use]
pub fn with_bridge(b: &Band, on: bool) -> Arc<Band> {
    let mut b = b.clone();
    if on {
        b.params
            .insert(ParamKey(BRIDGE.to_owned()), ParamValue::Bool(true));
    } else {
        b.params.remove(&ParamKey(BRIDGE.to_owned()));
    }
    Arc::new(b)
}

/// A band holding `rings` (µm, y down, centred like the outline).
#[must_use]
pub fn band(id: BandId, rings: &[Vec<(i32, i32)>]) -> Arc<Band> {
    let text = rings
        .iter()
        .map(|r| {
            r.iter()
                .map(|(x, y)| format!("{x},{y}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(";");
    let mut params = BTreeMap::new();
    params.insert(ParamKey(RINGS.to_owned()), ParamValue::Text(text));
    Arc::new(Band {
        id,
        family: FAMILY.to_owned(),
        params,
        seed: 0,
    })
}

/// The rings an imported band holds, or `None` for another band (or one
/// whose text doesn't read).
#[must_use]
pub fn rings(b: &Band) -> Option<Vec<Vec<(i32, i32)>>> {
    if b.family != FAMILY {
        return None;
    }
    let Some(ParamValue::Text(t)) = b.params.get(&ParamKey(RINGS.to_owned())) else {
        return None;
    };
    t.split(';')
        .filter(|r| !r.trim().is_empty())
        .map(|r| {
            r.split_whitespace()
                .map(|p| {
                    let (x, y) = p.split_once(',')?;
                    Some((x.parse().ok()?, y.parse().ok()?))
                })
                .collect::<Option<Vec<(i32, i32)>>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_round_trip_through_the_band() {
        let r = vec![
            vec![
                (-50_000, -50_000),
                (50_000, -50_000),
                (50_000, 50_000),
                (-50_000, 50_000),
            ],
            vec![(0, 0), (10_000, 0), (5_000, 7_500)],
        ];
        let b = band(BandId::new(7), &r);
        assert_eq!(b.family, FAMILY);
        assert_eq!(rings(&b), Some(r));
        // Another family's band isn't read as one.
        let other = Band {
            family: "lace".to_owned(),
            ..(*b).clone()
        };
        assert_eq!(rings(&other), None);
    }
}
