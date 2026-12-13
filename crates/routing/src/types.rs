//! Shared vocabulary of the router, ported from lDiagrams `src/routing/RouterTypes.h`.
//!
//! All coordinates are page millimetres, y grows downwards.

use diagcraft_model::ShapeId;
use diagcraft_model::kurbo::{Point, Rect, Vec2};

/// An axis direction, numbered clockwise on screen so that `left = (d + 3) % 4`.
/// The C++ `NoDir` is `None` in an `Option<Dir>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    /// +x.
    East = 0,
    /// +y (down on screen).
    South = 1,
    /// -x.
    West = 2,
    /// -y (up on screen).
    North = 3,
}

impl Dir {
    /// Every direction, in index order.
    pub const ALL: [Dir; 4] = [Dir::East, Dir::South, Dir::West, Dir::North];

    /// The index 0..4 (East, South, West, North).
    pub fn index(self) -> usize {
        self as usize
    }

    /// The direction with index `i % 4`.
    pub fn from_index(i: usize) -> Dir {
        Dir::ALL[i % 4]
    }

    /// The unit vector.
    pub fn vector(self) -> Vec2 {
        match self {
            Dir::East => Vec2::new(1.0, 0.0),
            Dir::South => Vec2::new(0.0, 1.0),
            Dir::West => Vec2::new(-1.0, 0.0),
            Dir::North => Vec2::new(0.0, -1.0),
        }
    }

    /// The reverse direction.
    pub fn opposite(self) -> Dir {
        Dir::from_index(self.index() + 2)
    }

    /// The direction to the left on screen (counter-clockwise quarter turn).
    pub fn left(self) -> Dir {
        Dir::from_index(self.index() + 3)
    }

    /// Whether the direction is East or West.
    pub fn is_horizontal(self) -> bool {
        matches!(self, Dir::East | Dir::West)
    }
}

/// Quantises a vector to its dominant axis direction (`None` for a null vector).
pub fn axis_dir(v: Vec2) -> Option<Dir> {
    if v.x.abs() < 1e-12 && v.y.abs() < 1e-12 {
        return None;
    }
    if v.x.abs() >= v.y.abs() {
        Some(if v.x >= 0.0 { Dir::East } else { Dir::West })
    } else {
        Some(if v.y >= 0.0 { Dir::South } else { Dir::North })
    }
}

/// The direction of the axis-aligned segment `a` -> `b` (`None` if degenerate).
pub fn segment_dir(a: Point, b: Point) -> Option<Dir> {
    axis_dir(b - a)
}

/// Which connector gets the arc when two connectors cross.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JumpPolicy {
    /// VSDX editors' default: the connector later in Z order jumps, on its horizontal segments.
    LaterOnHorizontal,
    /// Every crossing gets a jump on the horizontal segment (EE convention).
    #[default]
    AllHorizontal,
}

/// Router tuning. Lengths in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouterOptions {
    /// Clearance around obstacles; also the minimum stub length.
    pub margin: f64,
    /// Cost of one bend, in mm of path length.
    pub bend_penalty: f64,
    /// Cost of crossing another connector.
    pub crossing_penalty: f64,
    /// Relative surcharge for leaving the previous route's channels.
    pub hysteresis: f64,
    /// A channel within this distance of the previous one counts as "the same".
    pub channel_tolerance: f64,
    /// Dynamic glue: cost of leaving from a different side than before.
    pub side_switch_penalty: f64,
    /// Initial search window around the endpoints (grows on failure).
    pub region_padding: f64,
    /// Spacing of parallel segments sharing a channel.
    pub nudge_pitch: f64,
    /// Line-jump arc radius.
    pub jump_radius: f64,
    /// Whether parallel segments sharing a channel are spread apart.
    pub nudging: bool,
    /// Whether line jumps are computed.
    pub jumps: bool,
    /// Which connector jumps at a crossing.
    pub jump_policy: JumpPolicy,
}

impl Default for RouterOptions {
    fn default() -> Self {
        RouterOptions {
            margin: 3.0,
            bend_penalty: 8.0,
            crossing_penalty: 3.0,
            hysteresis: 0.15,
            channel_tolerance: 7.0,
            side_switch_penalty: 6.0,
            region_padding: 25.0,
            nudge_pitch: 2.0,
            jump_radius: 1.2,
            nudging: true,
            jumps: true,
            jump_policy: JumpPolicy::AllHorizontal,
        }
    }
}

/// A shape the router keeps clear of. `bounds` is the outline's bounding box (not inflated).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    /// The shape.
    pub id: ShapeId,
    /// Its outline's bounding box.
    pub bounds: Rect,
}

/// One candidate attachment of a connector end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Port {
    /// On the shape border (or the free end position).
    pub point: Point,
    /// Where the routed part starts: `point` pushed out by the stub (`point` itself when free).
    pub stub_end: Point,
    /// Leaving direction (perpendicular to the attached border); `None` for free ends.
    pub dir: Option<Dir>,
    /// Stub length plus preference penalties.
    pub cost: f64,
}

impl Port {
    /// A free port at `p`: no stub, any direction, no cost.
    pub fn free(p: Point) -> Self {
        Port { point: p, stub_end: p, dir: None, cost: 0.0 }
    }
}

/// One end of a route request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terminal {
    /// The glued shape; `None` for free ends.
    pub shape: Option<ShapeId>,
    /// Bounds of the glued shape; `None` for free ends.
    pub shape_bounds: Option<Rect>,
    /// 1 for free / perimeter / pinned ends, up to 4 for dynamic glue.
    pub ports: Vec<Port>,
}

/// A line jump on segment `segment` (`points[segment]` -> `points[segment + 1]`) at coordinate `at`
/// along that segment (x for horizontal segments).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Jump {
    /// The segment index.
    pub segment: usize,
    /// The coordinate along the segment.
    pub at: f64,
}

/// A connector's final route: the nudged polyline and its jumps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConnectorRoute {
    /// Start, bends, end.
    pub points: Vec<Point>,
    /// Line jumps, sorted along the route.
    pub jumps: Vec<Jump>,
}
