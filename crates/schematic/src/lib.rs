//! DiagCraft schematic mode: the electrical connectivity of a document and the editing and export
//! functions built on it.
//!
//! Ported from lDiagrams `src/schematic` (NetModel, Wiring, Annotate, Export).
//!
//! Connectivity is explicit, never inferred from wires that merely cross:
//! - a connector (wire) joins whatever its two ends are glued to (Pinned glue to symbol pins);
//! - pins of different symbols that coincide exactly (power port / no-connect marker / net label
//!   dropped onto a pin) are joined;
//! - a T-junction is a junction node shape (`User.ldNetRole = junction`, see [`make_junction`]) that
//!   every wire of the T is pinned to; dropping a wire end onto another wire's segment splits that
//!   wire at a new junction ([`attach_to_wire`], [`add_wire`]). Crossing wires without a junction are
//!   never connected;
//! - net labels with the same name on one page, and power ports with the same name anywhere in the
//!   document (global), are the same net;
//! - a bus (connectors with `User.ldBus = 1`) carries members named by its label (`D[0..7]`); a bus
//!   entry joins nothing electrically: the member net is the one named by the label on its wire.
//!
//! Everything is stored in ordinary cells ([`cells`]), so it survives every format that keeps glue.
//!
//! Mutating functions ([`add_wire`], [`attach_to_wire`], [`cleanup_junctions`], [`annotate`]) work on
//! the model directly; the editor wraps them in an undo step (snapshot), as for `diagcraft-engine`'s
//! edit functions. [`NetModel`] is recomputed with [`NetModel::update`] after edits; pages whose
//! topology did not change are not rebuilt.
//!
//! Units: millimetres, y down, degrees, as in the model.

mod annotate;
mod erc;
mod export;
mod highlight;
mod net_model;
mod roles;
mod wiring;

pub use annotate::{
    AnnotateOptions, annotate, duplicate_ref_des, ref_des_cmp, ref_des_less, ref_des_number, ref_des_prefix,
};
pub use erc::{ErcIssue, Severity};
pub use export::{Component, bom_csv, components, csv_netlist, kicad_netlist, spice_netlist, write_text_file};
pub use highlight::{Highlight, HighlightItems};
pub use net_model::{Bus, Dot, ItemRef, Net, NetModel, PinRef};
pub use roles::{PinInfo, Role, expand_bus_name, is_bus, label_name, net_role, pin_info};
pub use wiring::{
    BUS_COLOR, BUS_WEIGHT, END_TOLERANCE, JUNCTION_SIZE, WIRE_COLOR, WIRE_WEIGHT, WireEnd, WireSpec, add_wire,
    attach_to_wire, cleanup_junctions, current_route, make_junction, make_wire, nearest_on_route, net_hint_for,
};

/// Cells read and written by the schematic functions.
pub mod cells {
    /// 1 = drawn with the Wire / Bus tool.
    pub const WIRE: &str = "User.ldWire";
    /// 1 = bus wire.
    pub const BUS: &str = "User.ldBus";
    /// Automatic net name hint (`N$k`) on a wire: keeps automatic names stable across sessions.
    pub const NET_HINT: &str = "User.ldNet";
    /// Library symbol id `<library>:<symbol>` of an instance.
    pub const SYMBOL: &str = "User.ldSymbol";
    /// Pin metadata `number|name|type;...` per connection point.
    pub const PINS: &str = "User.ldPins";
    /// The reference designator.
    pub const REF_DES: &str = "Prop.RefDes";
    /// The value text (also the net name of power ports without text).
    pub const VALUE: &str = "Prop.Value";
    /// The footprint (netlists, BOM).
    pub const FOOTPRINT: &str = "Prop.Footprint";
    /// The description (netlists).
    pub const DESCRIPTION: &str = "Prop.Description";
    /// Schematic role: `junction`, `label`, `power`, `noconnect`, `busentry`, `flag`.
    pub use diagcraft_model::names::NET_ROLE;
}
