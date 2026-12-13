//! DiagCraft waveforms: WaveDrom-compatible timing diagrams (WaveJSON), ported from lDiagrams
//! `src/objects/Wave*`.
//!
//! - [`model`]: the diagram, relaxed WaveJSON parsing (with error positions) and canonical
//!   serialisation, edge annotations, wave cells.
//! - [`layout`] / [`render`]: the layout in a box and the display list (paths and text in
//!   shape-local mm), transitions as connection points, SVG.
//! - [`shape`]: waveform shapes (`User.ldWaveJSON`): style from the cells, sync of the connection
//!   points, local / page transforms, native export shapes (VSDX).
//! - [`edit`] / [`hit`]: the in-place editor's operations and hit testing.

pub mod edit;
pub mod hit;
pub mod json;
pub mod layout;
pub mod metrics;
pub mod model;
pub mod render;
pub mod shape;

pub use edit::{WaveEditController, normalize_wave_cells, wave_lane_paths};
pub use hit::{WaveHit, WaveHitKind, cell_rect, edge_label_rect, name_rect, nearest_boundary, wave_hit_test};
pub use json::{JsonObject, JsonValue, WaveParseError, parse_relaxed_json};
pub use layout::{WaveGroupGeom, WaveLaneGeom, WaveLayout, WaveStyle, layout_wave, natural_wave_size};
pub use metrics::{TextMetrics, text_width};
pub use model::{
    WaveCaption, WaveCell, WaveConfig, WaveDiagram, WaveEdgeShape, WaveEdgeSpec, WaveGroup, WaveItem, WaveMarker,
    WaveRegion, WaveSignal, default_wave_diagram, encode_wave, expand_wave, format_edge, is_bus_char, is_clock_char,
    is_level_char, is_wave_value_char, parse_edge, parse_wave_json, to_wave_json, wave_from_json, wave_to_json_object,
};
pub use render::{
    WaveEdgeGeom, WavePrim, WavePrimKind, WaveRole, WaveScene, WaveTransition, build_wave_scene, wave_bus_color,
    wave_connection_points, wave_edge_geometry, wave_scene_to_svg, wave_to_svg, wave_transitions,
};
pub use shape::{
    WAVE_JSON_CELL, WaveExportShape, export_horz_align, is_waveform, make_default_waveform_shape, make_waveform_shape,
    opaque_on_white, set_wave_diagram, set_wave_json, sync_document_waveforms, sync_waveform_shape, wave_diagram_of,
    wave_json_of, wave_layout_of, wave_local_box, wave_local_to_page, wave_page_to_local, wave_shape_scene,
    wave_style_of, waveform_export_shapes,
};
