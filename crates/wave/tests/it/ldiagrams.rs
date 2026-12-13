//! Comparison with lDiagrams: `tests/data/ldiagrams_waves.ldgt` was written by
//! `ldiagrams-cli --script mk.lua --out ldiagrams_waves.ldgt` (lDiagrams 0.1.1, build/pkg-win):
//! `page:add_waveform` of the SPI example (120 x 48 mm), the 3-lane transitions diagram (60 x 30),
//! and the I2C and SPI fixtures at their natural size; each synced, so the file holds lDiagrams'
//! connection points. Headless lDiagrams measures text as 0.56 em per character
//! ([`TextMetrics::Estimate`]); with that, layout, sizes and points must match exactly.

use crate::data;
use crate::shape::spi_waveform_shape;
use diagcraft_model::Shape;
use diagcraft_model::kurbo::Size;
use diagcraft_wave::{
    TextMetrics, WaveStyle, layout_wave, natural_wave_size, wave_connection_points, wave_diagram_of, wave_json_of,
    wave_local_box, wave_style_of,
};

fn estimate_style(s: &Shape) -> WaveStyle {
    WaveStyle { metrics: TextMetrics::Estimate, ..wave_style_of(s) }
}

fn ldiagrams_shapes() -> Vec<Shape> {
    let doc = diagcraft_io::ldgt::read(&std::fs::read(data("ldiagrams_waves.ldgt")).unwrap()).unwrap();
    doc.pages[0].shapes.clone()
}

#[test]
fn connection_points_match_ldiagrams() {
    let shapes = ldiagrams_shapes();
    assert_eq!(shapes.len(), 4);
    let counts: Vec<usize> = shapes.iter().map(|s| s.connections.len()).collect();
    assert_eq!(counts, [27, 7, 8, 36]);
    for s in &shapes {
        let d = wave_diagram_of(s);
        let ours = wave_connection_points(&d, &layout_wave(&d, wave_local_box(s), &estimate_style(s)));
        assert_eq!(ours.len(), s.connections.len());
        for (a, b) in ours.iter().zip(&s.connections) {
            assert_eq!(a.name, b.name);
            assert!(a.pos.distance(b.pos) < 1e-6, "{}: {:?} != {:?}", a.name, a.pos, b.pos);
        }
    }
}

#[test]
fn natural_sizes_match_ldiagrams() {
    let shapes = ldiagrams_shapes();
    for s in &shapes[2..] {
        // added without a size: makeWaveformShape's natural size
        assert_eq!(natural_wave_size(&wave_diagram_of(s), &estimate_style(s)), s.size());
    }
    assert_eq!(shapes[2].size(), Size::new(94.0, 22.0));
}

#[test]
fn spi_example_matches_ldiagrams() {
    let theirs = &ldiagrams_shapes()[0];
    let ours = spi_waveform_shape();
    assert_eq!(wave_json_of(&ours), wave_json_of(theirs));
    assert_eq!((ours.pin(), ours.size()), (theirs.pin(), theirs.size()));
    let names = |s: &Shape| s.connections.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&ours), names(theirs));
    let d = wave_diagram_of(&ours);
    let est = wave_connection_points(&d, &layout_wave(&d, wave_local_box(&ours), &estimate_style(&ours)));
    for (a, b) in est.iter().zip(&theirs.connections) {
        assert!(a.pos.distance(b.pos) < 1e-6, "{}", a.name);
    }
    // with Helvetica metrics only the x positions move (the name column is narrower)
    for (a, b) in ours.connections.iter().zip(&theirs.connections) {
        assert!((a.pos.y - b.pos.y).abs() < 1e-9);
    }
}
