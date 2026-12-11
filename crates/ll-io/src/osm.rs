//! OpenStreetMap data for street maps (PLAN M7): an `.osm` XML file as
//! openstreetmap.org's Export button writes it, read offline (nothing is
//! fetched, so Overpass's usage policy never comes into it).
//!
//! Map data © OpenStreetMap contributors, available under the Open
//! Database Licence (ODbL): every piece made from it says so ([`CREDIT`]).
//!
//! - **Roads:** ways tagged `highway`, by class ([`Class`]); footways,
//!   paths, steps and the like are left out (too fine to cut), as are
//!   ways under construction.
//! - **Water:** closed ways tagged `natural=water`, `waterway=riverbank`
//!   or `landuse=reservoir`.
//! - Every point is (latitude, longitude) in degrees, as in the file.

use roxmltree::Document;
use std::collections::BTreeMap;

/// The credit every map made from OSM data carries (ODbL).
pub const CREDIT: &str = "Map data © OpenStreetMap contributors (ODbL)";

/// A road's class, widest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// Motorways and trunk roads (and their links).
    Major,
    /// Primary, secondary and tertiary roads.
    Main,
    /// Residential and unclassified streets, living streets.
    Street,
    /// Service roads.
    Service,
}

impl Class {
    fn of(highway: &str) -> Option<Self> {
        let base = highway.strip_suffix("_link").unwrap_or(highway);
        Some(match base {
            "motorway" | "trunk" => Self::Major,
            "primary" | "secondary" | "tertiary" => Self::Main,
            "residential" | "unclassified" | "living_street" | "road" => Self::Street,
            "service" => Self::Service,
            _ => return None,
        })
    }
}

/// A line of points, (lat, lon) degrees.
pub type Line = Vec<(f64, f64)>;

/// What a file gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Osm {
    /// Roads, by class.
    pub roads: Vec<(Class, Line)>,
    /// Water outlines (closed).
    pub water: Vec<Line>,
    /// The file's bounds (min lat, min lon, max lat, max lon), if it gives
    /// them, else the data's.
    pub bounds: Option<(f64, f64, f64, f64)>,
    /// Ways left out for a node the file doesn't have.
    pub broken: usize,
}

/// Why a file couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OsmError {
    /// Not XML.
    #[error("not a readable OSM file: {0}")]
    Xml(String),
    /// Not OSM data.
    #[error("not OSM data (no <osm> element)")]
    NotOsm,
    /// Nothing usable.
    #[error("the file has no roads")]
    NoRoads,
}

/// The roads and water in OSM XML `text`.
///
/// # Errors
/// Not XML, not OSM, or no roads.
pub fn read(text: &str) -> Result<Osm, OsmError> {
    let doc = Document::parse(text).map_err(|e| OsmError::Xml(e.to_string()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "osm" {
        return Err(OsmError::NotOsm);
    }
    let num =
        |n: &roxmltree::Node<'_, '_>, k: &str| n.attribute(k).and_then(|v| v.parse::<f64>().ok());
    let mut nodes: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    let mut out = Osm::default();
    for n in root.children().filter(roxmltree::Node::is_element) {
        match n.tag_name().name() {
            "node" => {
                if let (Some(id), Some(lat), Some(lon)) =
                    (n.attribute("id"), num(&n, "lat"), num(&n, "lon"))
                {
                    nodes.insert(id, (lat, lon));
                }
            }
            "bounds" => {
                if let (Some(a), Some(b), Some(c), Some(d)) = (
                    num(&n, "minlat"),
                    num(&n, "minlon"),
                    num(&n, "maxlat"),
                    num(&n, "maxlon"),
                ) {
                    out.bounds = Some((a, b, c, d));
                }
            }
            _ => {}
        }
    }
    for w in root.children().filter(|n| n.has_tag_name("way")) {
        let tags: BTreeMap<&str, &str> = w
            .children()
            .filter(|c| c.has_tag_name("tag"))
            .filter_map(|c| Some((c.attribute("k")?, c.attribute("v")?)))
            .collect();
        let refs: Vec<&str> = w
            .children()
            .filter(|c| c.has_tag_name("nd"))
            .filter_map(|c| c.attribute("ref"))
            .collect();
        let road = tags.get("highway").and_then(|h| Class::of(h));
        let water = tags.get("natural") == Some(&"water")
            || tags.get("waterway") == Some(&"riverbank")
            || tags.get("landuse") == Some(&"reservoir");
        if road.is_none() && !water {
            continue;
        }
        let pts: Option<Line> = refs.iter().map(|r| nodes.get(r).copied()).collect();
        let Some(pts) = pts else {
            out.broken += 1;
            continue;
        };
        if pts.len() < 2 {
            continue;
        }
        if let Some(c) = road {
            out.roads.push((c, pts));
        } else if pts.len() >= 4 && pts.first() == pts.last() {
            out.water.push(pts);
        }
    }
    if out.roads.is_empty() {
        return Err(OsmError::NoRoads);
    }
    if out.bounds.is_none() {
        out.bounds = out
            .roads
            .iter()
            .flat_map(|(_, l)| l.iter())
            .fold(None, |b, &(la, lo)| {
                Some(
                    b.map_or((la, lo, la, lo), |(a, c, d, e): (f64, f64, f64, f64)| {
                        (a.min(la), c.min(lo), d.max(la), e.max(lo))
                    }),
                )
            });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roads_by_class_and_water_are_read() {
        let osm = r#"<?xml version="1.0"?>
<osm version="0.6">
  <bounds minlat="51.50" minlon="-0.13" maxlat="51.51" maxlon="-0.12"/>
  <node id="1" lat="51.500" lon="-0.130"/><node id="2" lat="51.510" lon="-0.130"/>
  <node id="3" lat="51.510" lon="-0.120"/><node id="4" lat="51.500" lon="-0.120"/>
  <way id="10"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/></way>
  <way id="11"><nd ref="2"/><nd ref="3"/><tag k="highway" v="residential"/></way>
  <way id="12"><nd ref="3"/><nd ref="4"/><tag k="highway" v="footway"/></way>
  <way id="13"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="natural" v="water"/></way>
  <way id="14"><nd ref="1"/><nd ref="99"/><tag k="highway" v="motorway_link"/></way>
</osm>"#;
        let o = read(osm).unwrap_or_else(|e| unreachable!("{e}"));
        let classes: Vec<Class> = o.roads.iter().map(|(c, _)| *c).collect();
        assert_eq!(classes, [Class::Main, Class::Street]);
        assert_eq!(o.water.len(), 1);
        assert_eq!(o.broken, 1);
        assert_eq!(o.bounds, Some((51.50, -0.13, 51.51, -0.12)));
        assert!(read("<svg/>").is_err());
        assert_eq!(read(r#"<osm version="0.6"/>"#), Err(OsmError::NoRoads));
    }
}
