//! OpenStreetMap data for street maps (PLAN M7): an `.osm` XML file as
//! openstreetmap.org's Export button writes it, read offline (nothing is
//! fetched, so Overpass's usage policy never comes into it).
//!
//! Map data © OpenStreetMap contributors, available under the Open
//! Database Licence (ODbL): every piece made from it says so ([`CREDIT`]).
//!
//! - **Roads:** ways tagged `highway`, by class ([`Road`]); footways,
//!   paths, steps and the like are left out (too fine to cut), as are
//!   ways under construction. Railways (`railway=rail|light_rail|
//!   narrow_gauge`) are a class of their own. Tunnels are left out, and so
//!   are paved areas (`area=yes`), whose outlines are no roads: the ones
//!   that cross them are mapped as lines.
//! - **What they're called** ([`Called`]): `name`, then `int_name` and
//!   `name:en`, and the first of the numbers in `ref`. A slip road
//!   (`_link`) has none of its own.
//! - **Water:** closed ways tagged as water ([`is_water`]), multipolygon
//!   relations so tagged with the islands in them (their member ways joined
//!   end to end), and rivers and canals mapped as lines
//!   (`waterway=river|canal`).
//! - **The sea:** a coast is mapped as lines (`natural=coastline`) with the
//!   land on their left and the water on their right. They're joined end to
//!   end; where the file stops, they stop.
//! - **What the file has only part of:** an export has the ways that come
//!   into its area, and names a big river or lake without most of its banks.
//!   Those go to [`Water::shores`] with the coast, and the map works out
//!   which side is wet (`ll_engine::shore`).
//! - Every point is (latitude, longitude) in degrees, as in the file.

use ll_model::geo::{Called, Line, Road, Shore, Water};
use roxmltree::Document;
use std::collections::{BTreeMap, BTreeSet};

/// The credit every map made from OSM data carries (ODbL).
pub const CREDIT: &str = "Map data © OpenStreetMap contributors (ODbL)";

/// The class of a road tagged `highway`.
fn road_of(highway: &str) -> Option<Road> {
    let base = highway.strip_suffix("_link").unwrap_or(highway);
    Some(match base {
        "motorway" | "trunk" => Road::Major,
        "primary" | "secondary" | "tertiary" => Road::Main,
        "residential" | "unclassified" | "living_street" | "road" => Road::Street,
        "service" => Road::Service,
        _ => return None,
    })
}

/// What a file gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Osm {
    /// Roads, by class.
    pub roads: Vec<(Road, Line)>,
    /// What each of the roads is called, in the same order.
    pub called: Vec<Called>,
    /// Its water.
    pub water: Water,
    /// The file's bounds (min lat, min lon, max lat, max lon), if it gives
    /// them, else the data's.
    pub bounds: Option<(f64, f64, f64, f64)>,
    /// Roads and rivers left out for a node the file doesn't have.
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

/// Whether an outline tagged so is water: lakes, ponds and wide rivers,
/// docks, reservoirs, and basins but for those that are dry between rains.
fn is_water(tags: &BTreeMap<&str, &str>) -> bool {
    let dry = matches!(tags.get("basin"), Some(&("detention" | "infiltration")));
    tags.get("natural") == Some(&"water")
        || matches!(tags.get("waterway"), Some(&("riverbank" | "dock")))
        || matches!(tags.get("landuse"), Some(&("reservoir" | "basin"))) && !dry
}

/// Whether a line ends where it begins, round something.
fn closed(line: &Line) -> bool {
    line.len() >= 4 && line.first() == line.last()
}

/// `parts` joined end to end into as few lines as they make. Each keeps its
/// direction if `one_way`, else it's turned round where that joins it on.
fn joined(parts: Vec<Line>, one_way: bool) -> Vec<Line> {
    let (mut out, mut parts): (Vec<Line>, Vec<Line>) =
        parts.into_iter().filter(|p| p.len() >= 2).partition(closed);
    while let Some(mut line) = parts.pop() {
        // On from its end, then back from its start, until it closes or
        // nothing joins on.
        while !closed(&line) {
            let (first, last) = (line.first().copied(), line.last().copied());
            let on = |p: &Line| p.first().copied() == last;
            let back = |p: &Line| p.last().copied() == first;
            let turned = |p: &Line| !one_way && p.last().copied() == last;
            let turned_back = |p: &Line| !one_way && p.first().copied() == first;
            if let Some(k) = parts.iter().position(|p| on(p) || turned(p)) {
                let mut p = parts.swap_remove(k);
                if !on(&p) {
                    p.reverse();
                }
                line.extend(p.into_iter().skip(1));
            } else if let Some(k) = parts.iter().position(|p| back(p) || turned_back(p)) {
                let mut p = parts.swap_remove(k);
                if !back(&p) {
                    p.reverse();
                }
                p.pop();
                p.append(&mut line);
                line = p;
            } else {
                break;
            }
        }
        out.push(line);
    }
    out
}

/// A closed `line` with the water on its right: inside it (clockwise, north
/// up), or for an island outside it.
fn sided(mut line: Line, island: bool) -> Line {
    let twice: f64 = line
        .windows(2)
        .map(|s| s[0].1 * s[1].0 - s[1].1 * s[0].0)
        .sum();
    if (twice > 0.0) != island {
        line.reverse();
    }
    line
}

/// The stretches of a way whose points the file has: all of it as a rule.
fn stretches(refs: &[&str], nodes: &BTreeMap<&str, (f64, f64)>) -> Vec<Line> {
    refs.split(|r| !nodes.contains_key(r))
        .map(|s| s.iter().filter_map(|r| nodes.get(r).copied()).collect())
        .filter(|l: &Line| l.len() >= 2)
        .collect()
}

/// A water relation's edges put together, from its `(ways, islands' ways)`:
/// an area if all of it is in the file, else a shore.
fn put_together(outer: Vec<Line>, inner: Vec<Line>, whole: bool, water: &mut Water) {
    let (outer, inner) = (joined(outer, false), joined(inner, false));
    if whole && outer.iter().chain(&inner).all(closed) {
        if !outer.is_empty() {
            water.areas.push([outer, inner].concat());
        }
        return;
    }
    let mut shore = Shore::default();
    for (lines, island) in [(outer, false), (inner, true)] {
        for l in lines {
            if closed(&l) {
                shore.sided.push(sided(l, island));
            } else {
                shore.open.push(l);
            }
        }
    }
    if shore != Shore::default() {
        water.shores.push(shore);
    }
}

/// An element's tags.
fn tags_of<'a>(n: &roxmltree::Node<'a, '_>) -> BTreeMap<&'a str, &'a str> {
    n.children()
        .filter(|c| c.has_tag_name("tag"))
        .filter_map(|c| Some((c.attribute("k")?, c.attribute("v")?)))
        .collect()
}

/// What a road tagged so is called.
fn called(tags: &BTreeMap<&str, &str>) -> Called {
    if tags.get("highway").is_some_and(|h| h.ends_with("_link")) {
        return Called::default();
    }
    let said = |key: &str| {
        let words = tags.get(key)?.split(';').next()?.trim();
        (!words.is_empty()).then(|| words.to_owned())
    };
    let mut names: Vec<String> = Vec::new();
    for name in ["name", "int_name", "name:en"]
        .iter()
        .filter_map(|k| said(k))
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Called {
        names,
        number: said("ref"),
    }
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
    // The water relations: each one's (way, whether it's an island's edge).
    let relations: Vec<Vec<(&str, bool)>> = root
        .children()
        .filter(|n| n.has_tag_name("relation"))
        .filter(|r| {
            let tags = tags_of(r);
            tags.get("type") == Some(&"multipolygon") && is_water(&tags)
        })
        .map(|r| {
            r.children()
                .filter(|c| c.has_tag_name("member") && c.attribute("type") == Some("way"))
                .filter_map(|c| Some((c.attribute("ref")?, c.attribute("role") == Some("inner"))))
                .collect()
        })
        .collect();
    let members: BTreeSet<&str> = relations.iter().flatten().map(|m| m.0).collect();
    // What the file has of their ways, and whether that's all of it.
    let mut banks: BTreeMap<&str, (Vec<Line>, bool)> = BTreeMap::new();
    let mut coast: Vec<Line> = Vec::new();
    for w in root.children().filter(|n| n.has_tag_name("way")) {
        let tags = tags_of(&w);
        let refs: Vec<&str> = w
            .children()
            .filter(|c| c.has_tag_name("nd"))
            .filter_map(|c| c.attribute("ref"))
            .collect();
        let all = refs.iter().all(|r| nodes.contains_key(r));
        if let Some(id) = w.attribute("id").filter(|id| members.contains(id)) {
            banks.insert(id, (stretches(&refs, &nodes), all));
        }
        if tags.get("natural") == Some(&"coastline") {
            coast.extend(stretches(&refs, &nodes));
        }
        // Tunnels don't show on a map: left out, road, rail or river.
        let tunnel = matches!(
            tags.get("tunnel"),
            Some(&("yes" | "building_passage" | "culvert" | "flooded"))
        );
        let rail = matches!(
            tags.get("railway"),
            Some(&("rail" | "light_rail" | "narrow_gauge"))
        );
        let road = if tunnel {
            None
        } else if rail {
            Some(Road::Rail)
        } else {
            tags.get("highway").and_then(|h| road_of(h))
        };
        let river = !tunnel && matches!(tags.get("waterway"), Some(&("river" | "canal")));
        let closes = refs.len() >= 4 && refs.first() == refs.last();
        let road = road.filter(|_| !closes || tags.get("area") != Some(&"yes"));
        if road.is_none() && !river {
            if is_water(&tags) && closes {
                put_together(stretches(&refs, &nodes), Vec::new(), all, &mut out.water);
            }
            continue;
        }
        if !all {
            out.broken += 1;
            continue;
        }
        let pts: Line = refs.iter().filter_map(|r| nodes.get(r).copied()).collect();
        if pts.len() < 2 {
            continue;
        }
        if let Some(c) = road {
            out.roads.push((c, pts));
            out.called.push(called(&tags));
        } else {
            out.water.rivers.push(pts);
        }
    }
    for members in relations {
        let mut whole = true;
        let (mut outer, mut inner) = (Vec::new(), Vec::new());
        for (id, island) in members {
            let (lines, all) = banks.get(id).cloned().unwrap_or_default();
            whole &= all;
            if island { &mut inner } else { &mut outer }.extend(lines);
        }
        put_together(outer, inner, whole, &mut out.water);
    }
    if !coast.is_empty() {
        out.water.shores.push(Shore {
            sided: joined(coast, true),
            open: Vec::new(),
        });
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
  <way id="15"><nd ref="1"/><nd ref="3"/><tag k="waterway" v="river"/></way>
  <way id="18"><nd ref="2"/><nd ref="4"/><tag k="railway" v="rail"/></way>
  <way id="19"><nd ref="1"/><nd ref="4"/><tag k="highway" v="primary"/><tag k="tunnel" v="yes"/></way>
  <way id="21"><nd ref="1"/><nd ref="4"/><tag k="waterway" v="river"/><tag k="tunnel" v="culvert"/></way>
  <way id="22"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="1"/><tag k="highway" v="service"/></way>
  <way id="23"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="1"/><tag k="highway" v="service"/><tag k="area" v="yes"/></way>
  <way id="16"><nd ref="1"/><nd ref="2"/><nd ref="3"/></way>
  <way id="17"><nd ref="1"/><nd ref="4"/><nd ref="3"/></way>
  <relation id="20"><member type="way" ref="16" role="outer"/><member type="way" ref="17" role="outer"/>
    <tag k="type" v="multipolygon"/><tag k="natural" v="water"/></relation>
</osm>"#;
        let o = read(osm).unwrap_or_else(|e| unreachable!("{e}"));
        let classes: Vec<Road> = o.roads.iter().map(|(c, _)| *c).collect();
        // The rail line read, the road's tunnel left out, and the river's.
        // A road round a block is one; a yard's outline isn't.
        let all = [Road::Main, Road::Street, Road::Rail, Road::Service];
        assert_eq!(classes, all);
        // The closed way, and the relation's two ways joined into a ring.
        let sizes: Vec<Vec<usize>> = sizes(&o.water.areas);
        assert_eq!(sizes, [vec![5], vec![5]]);
        assert_eq!(o.water.rivers.len(), 1);
        assert!(o.water.shores.is_empty());
        assert_eq!(o.broken, 1);
        assert_eq!(o.bounds, Some((51.50, -0.13, 51.51, -0.12)));
        assert!(read("<svg/>").is_err());
        assert_eq!(read(r#"<osm version="0.6"/>"#), Err(OsmError::NoRoads));
    }

    #[test]
    fn roads_are_called_what_their_tags_say() {
        let road = |k: u32, class: &str, more: &[(&str, &str)]| {
            way(k, &[k, k + 1], &[&[("highway", class)], more].concat())
        };
        let ways = [
            road(
                10,
                "primary",
                &[("name", "High Street"), ("ref", "A 10;A 1010")],
            ),
            road(12, "residential", &[]),
            road(
                14,
                "tertiary",
                &[
                    ("name", "Οδός Ερμού"),
                    ("int_name", "Ermou"),
                    ("name:en", "Ermou"),
                ],
            ),
            road(16, "motorway", &[("name", " "), ("ref", "M25")]),
            road(
                18,
                "primary_link",
                &[("name", "High Street"), ("ref", "A 10")],
            ),
        ];
        let row: String = (10..=20)
            .map(|k| format!(r#"<node id="{k}" lat="{k}" lon="0"/>"#))
            .collect();
        let osm = read(&format!("<osm>{row}{}</osm>", ways.concat()));
        let osm = osm.unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(osm.called.len(), osm.roads.len());
        let called = |names: &[&str], number: Option<&str>| Called {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            number: number.map(str::to_owned),
        };
        // (A slip road is part of another's junction, not that road.)
        let all = [
            called(&["High Street"], Some("A 10")),
            called(&[], None),
            called(&["Οδός Ερμού", "Ermou"], None),
            called(&[], Some("M25")),
            called(&[], None),
        ];
        assert_eq!(osm.called, all);
    }

    /// How many points each line of each area has.
    fn sizes(areas: &[Vec<Line>]) -> Vec<Vec<usize>> {
        areas
            .iter()
            .map(|a| a.iter().map(Vec::len).collect())
            .collect()
    }

    /// A file with one road, nodes 1 to 40 at (lat, lon) = (k, 2k) and more
    /// if `nodes` has them, and `rest`.
    fn water_of(nodes: &str, rest: &str) -> Water {
        let row: String = (1..=40)
            .map(|k| format!(r#"<node id="{k}" lat="{k}" lon="{}"/>"#, 2 * k))
            .collect();
        let text = format!(
            r#"<osm>{row}{nodes}<way id="1"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/></way>{rest}</osm>"#
        );
        read(&text).unwrap_or_else(|e| unreachable!("{e}")).water
    }

    fn way(id: u32, refs: &[u32], tags: &[(&str, &str)]) -> String {
        let refs: String = refs.iter().map(|r| format!(r#"<nd ref="{r}"/>"#)).collect();
        let tags: String = tags
            .iter()
            .map(|(k, v)| format!(r#"<tag k="{k}" v="{v}"/>"#))
            .collect();
        format!(r#"<way id="{id}">{refs}{tags}</way>"#)
    }

    /// The latitudes along a line: the ids of its nodes from 1 to 40.
    fn ids(line: &Line) -> Vec<f64> {
        line.iter().map(|p| p.0).collect()
    }

    #[test]
    fn a_coast_is_joined_from_its_ways_in_their_direction() {
        let coast = [("natural", "coastline")];
        // Three ways of one coast in no order, and another coast that ends
        // where the first begins: joined on too. A fifth ends where the
        // first does, against its direction: a line of its own.
        let ways = [
            way(10, &[4, 5, 6], &coast),
            way(11, &[1, 2], &coast),
            way(12, &[2, 3, 4], &coast),
            way(13, &[8, 1], &coast),
            way(14, &[9, 6], &coast),
        ];
        let w = water_of("", &ways.concat());
        assert!(w.areas.is_empty() && w.rivers.is_empty());
        let [shore] = w.shores.as_slice() else {
            unreachable!("{:?}", w.shores)
        };
        assert!(shore.open.is_empty());
        let mut lines: Vec<Vec<f64>> = shore.sided.iter().map(ids).collect();
        lines.sort_by_key(Vec::len);
        assert_eq!(lines[0], [9.0, 6.0]);
        assert_eq!(lines[1], [8.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(lines.len(), 2);
        // A way with a node missing is there up to the gap, and after it.
        let w = water_of("", &way(10, &[1, 2, 99, 3, 4, 5], &coast));
        let mut lines: Vec<Vec<f64>> = w.shores[0].sided.iter().map(ids).collect();
        lines.sort_by_key(Vec::len);
        assert_eq!(lines, [vec![1.0, 2.0], vec![3.0, 4.0, 5.0]]);
    }

    /// Corners 51 to 54 of a square, 61 to 64 of one inside it, each
    /// anticlockwise with north up.
    const SQUARES: &str = r#"
        <node id="51" lat="0" lon="0"/><node id="52" lat="0" lon="9"/>
        <node id="53" lat="9" lon="9"/><node id="54" lat="9" lon="0"/>
        <node id="61" lat="3" lon="3"/><node id="62" lat="3" lon="6"/>
        <node id="63" lat="6" lon="6"/><node id="64" lat="6" lon="3"/>"#;

    fn relation(members: &[(u32, &str)]) -> String {
        let members: String = members
            .iter()
            .map(|(id, role)| format!(r#"<member type="way" ref="{id}" role="{role}"/>"#))
            .collect();
        format!(
            r#"<relation id="9">{members}<tag k="type" v="multipolygon"/><tag k="natural" v="water"/></relation>"#
        )
    }

    #[test]
    fn a_lake_keeps_its_islands() {
        let ways = [
            way(20, &[51, 52, 53], &[]),
            way(21, &[51, 54, 53], &[]),
            way(22, &[61, 62, 63, 64, 61], &[]),
        ];
        let all = [(20, "outer"), (21, ""), (22, "inner")];
        let w = water_of(SQUARES, &[ways.concat(), relation(&all)].concat());
        assert_eq!(sizes(&w.areas), [vec![5, 5]]);
        assert!(w.shores.is_empty());
    }

    #[test]
    fn a_lake_the_file_has_part_of_is_a_shore() {
        // Its south and east banks, and an island drawn anticlockwise and
        // clockwise: the water is on its right only anticlockwise. The way
        // 23 isn't in the file.
        for island in [[61, 62, 63, 64, 61], [61, 64, 63, 62, 61]] {
            let ways = [way(20, &[51, 52, 53], &[]), way(22, &island, &[])];
            let all = [(20, "outer"), (23, "outer"), (22, "inner")];
            let w = water_of(SQUARES, &[ways.concat(), relation(&all)].concat());
            assert!(w.areas.is_empty());
            let [shore] = w.shores.as_slice() else {
                unreachable!("{:?}", w.shores)
            };
            assert_eq!(ids(&shore.open[0]), [0.0, 0.0, 9.0]);
            let east_after_first = shore.sided[0][1];
            assert_eq!(shore.sided[0][0], (3.0, 3.0));
            assert_eq!(east_after_first, (3.0, 6.0));
        }
        // Of another only an island is there, and of a third nothing.
        let ways = way(22, &[61, 64, 63, 62, 61], &[]);
        let w = water_of(
            SQUARES,
            &[ways, relation(&[(20, "outer"), (22, "inner")])].concat(),
        );
        assert_eq!(w.shores.len(), 1);
        assert!(w.shores[0].open.is_empty());
        let w = water_of(SQUARES, &relation(&[(20, "outer")]));
        assert!(w.is_empty());
        // A closed way that the file has only some points of.
        let lake = way(24, &[51, 52, 53, 99, 51], &[("natural", "water")]);
        let w = water_of(SQUARES, &lake);
        assert!(w.areas.is_empty());
        assert_eq!(ids(&w.shores[0].open[0]), [0.0, 0.0, 9.0]);
    }

    #[test]
    fn docks_and_basins_are_water_and_dry_ones_arent() {
        let square = [51, 52, 53, 54, 51];
        for (tags, wet) in [
            (vec![("waterway", "dock")], true),
            (vec![("waterway", "riverbank")], true),
            (vec![("landuse", "basin")], true),
            (vec![("landuse", "basin"), ("basin", "retention")], true),
            (vec![("landuse", "basin"), ("basin", "detention")], false),
            (vec![("landuse", "reservoir")], true),
            (vec![("landuse", "meadow")], false),
        ] {
            let w = water_of(SQUARES, &way(30, &square, &tags));
            assert_eq!(w.areas.len(), usize::from(wet), "{tags:?}");
        }
    }
}
