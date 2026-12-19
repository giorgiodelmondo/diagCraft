//! DiagCraft connector routing.
//!
//! Ported from lDiagrams `src/routing` (RouterTypes, OrthogonalRouter, Nudging, LineJumps,
//! RouteCache) and the route-geometry part of `src/core/Routing.cpp` (the stub + Z fallback route,
//! segment dragging). The glue part of `Routing.cpp` lives in `diagcraft_model`.
//!
//! Units: page millimetres, y down, as in the model.
//!
//! The entry point is [`RouteCache`]: call [`RouteCache::update`] after page edits, then read
//! [`RouteCache::route`] (polyline and line jumps) or [`RouteCache::points`] (a scene route
//! provider). [`jump_path`] draws a route with its jumps.

mod cache;
mod geometry;
mod jumps;
mod nudging;
mod qt;
mod router;
mod types;

pub use cache::{RouteCache, Stats};
pub use geometry::{
    CURVED, SegmentDragOptions, curved_path, curved_points, distance_to_polyline, is_curved, move_route_segment,
    route_connector, route_interior_points, simplify_orthogonal,
};
pub use jumps::{compute_jumps, jump_path};
pub use nudging::{NudgeEnd, NudgeRoute, nudge_routes};
pub use router::{RouteRef, RouteRequest, RouteResult, route_orthogonal, simplify_polyline};
pub use types::{
    ConnectorRoute, Dir, Jump, JumpPolicy, Obstacle, Port, RouterOptions, Terminal, axis_dir, segment_dir,
};
