//! Units and number parsing shared by the reader and the writer.
//!
//! Visio stores lengths in inches with y up and angles in radians counter-clockwise; the model
//! uses millimetres, y down and degrees clockwise on screen.

/// Millimetres per inch.
pub(crate) const MM_PER_INCH: f64 = 25.4;

/// Rounds away floating-point noise: 0 below 1e-9, else 9 decimals (as lDiagrams' `clean`).
pub(crate) fn clean(d: f64) -> f64 {
    if d.abs() < 1e-9 { 0.0 } else { (d * 1e9).round() / 1e9 }
}

/// A ShapeSheet number (`V` attribute): trimmed, finite values only.
pub(crate) fn parse_number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|d| d.is_finite())
}

/// An integer attribute (`ID`, `IX`, `Master`...): trimmed, `None` when it does not parse.
pub(crate) fn parse_int(text: &str) -> Option<i32> {
    text.trim().parse::<i32>().ok()
}

/// Bytes from base64 text, leniently (whitespace and other characters outside the alphabet are
/// skipped, padding is optional), as Qt's `QByteArray::fromBase64`.
pub(crate) fn base64_decode(text: &str) -> Vec<u8> {
    use base64::Engine;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    let mut clean: Vec<u8> = text.bytes().filter(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/').collect();
    if clean.len() % 4 == 1 {
        clean.pop(); // a lone trailing character carries no whole byte
    }
    LENIENT.decode(&clean).unwrap_or_default()
}

/// Base64 text (padded) of `bytes`, as Qt's `QByteArray::toBase64`.
pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Binary data as stored in pass-through maps: `{"base64": "..."}` (lDiagrams' `QByteArray`).
pub(crate) fn binary_value(bytes: &[u8]) -> serde_json::Value {
    let mut o = serde_json::Map::new();
    o.insert("base64".into(), serde_json::Value::String(base64_encode(bytes)));
    serde_json::Value::Object(o)
}
