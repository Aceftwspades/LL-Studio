//! What a street map is made from: a place's roads and water, as a map file
//! has them (`ll_io::osm` reads one) and as `ll_engine::streetmap` draws
//! them.

/// Places in a row, each (latitude, longitude) in degrees. One that closes
/// ends where it begins.
pub type Line = Vec<(f64, f64)>;

/// A road's class, widest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Road {
    /// Motorways and trunk roads (and their links).
    Major,
    /// Primary, secondary and tertiary roads.
    Main,
    /// Railways: rail, light rail, narrow gauge.
    Rail,
    /// Residential and unclassified streets, living streets.
    Street,
    /// Service roads.
    Service,
}

/// What a road is called, as its map has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Called {
    /// Its names: the one on its signs first, then those for people who read
    /// another alphabet.
    pub names: Vec<String>,
    /// Its number, such as "A 99" or "M25".
    pub number: Option<String>,
}

/// A place's water.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    /// Lakes, docks and wide rivers the file has all of, each as its closed
    /// lines: its outer edge and the islands in it, told apart by lying one
    /// inside the other (even–odd), whatever their direction.
    pub areas: Vec<Vec<Line>>,
    /// The sea, and the lakes and rivers that go on beyond what the file
    /// has.
    pub shores: Vec<Shore>,
    /// Rivers and canals mapped as a line along their middle.
    pub rivers: Vec<Line>,
}

impl Water {
    /// Whether there's none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty() && self.shores.is_empty() && self.rivers.is_empty()
    }
}

/// The edge of water that goes on beyond the file, whose lines needn't
/// close: a coast, or one bank of a river that's cut off with the area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shore {
    /// Lines with the water on their right as they go. A coast is mapped
    /// that way, and so runs anticlockwise round an island (north up).
    pub sided: Vec<Line>,
    /// Lines with the water on one side of them, the file doesn't say which.
    pub open: Vec<Line>,
}
