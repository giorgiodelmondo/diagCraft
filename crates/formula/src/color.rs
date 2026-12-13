//! Colour helpers with Qt's QColor semantics (HSL conversions, 16-bit internal channels), so that
//! HSL()/TINT()/SHADE() and the DrawingML transforms give the same results as lDiagrams.

use diagcraft_model::Color;

const U16: f64 = 65535.0;

/// HSL of a colour as `QColor::getHslF`: hue in [0, 1) or -1 for achromatic colours, saturation
/// and lightness in [0, 1].
pub fn hsl(c: Color) -> (f64, f64, f64) {
    let r = f64::from(c.r) / 255.0;
    let g = f64::from(c.g) / 255.0;
    let b = f64::from(c.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let delta2 = max + min;
    let lightness = 0.5 * delta2;
    let l = (lightness * U16).round() / U16;
    if delta.abs() <= 1e-12 {
        return (-1.0, 0.0, l);
    }
    let sat = if lightness < 0.5 { delta / delta2 } else { delta / (2.0 - delta2) };
    let mut hue = if r == max {
        (g - b) / delta
    } else if g == max {
        2.0 + (b - r) / delta
    } else {
        4.0 + (r - g) / delta
    };
    hue *= 60.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    ((hue * 100.0).round() / 36000.0, (sat * U16).round() / U16, l)
}

/// HSL lightness on Qt's 0..255 scale (`QColor::lightness()`).
pub fn lightness(c: Color) -> i32 {
    (hsl(c).2 * 255.0).round() as i32
}

/// A colour from HSL as `QColor::fromHslF` (hue in [0, 1], -1 or a zero saturation gives grey).
pub fn from_hsl(h: f64, s: f64, l: f64) -> Color {
    let hue = if h < 0.0 { 36000.0 } else { (h * 36000.0).round() };
    let sat = (s * U16).round() / U16;
    let light = (l * U16).round() / U16;
    let channel = |x: f64| ((((x.clamp(0.0, 1.0)) * U16).round() as u32) >> 8) as u8;
    if sat == 0.0 || h < 0.0 {
        let v = channel(light);
        return Color::rgb(v, v, v);
    }
    let h = if hue >= 36000.0 { 0.0 } else { hue / 36000.0 };
    let temp2 = if light < 0.5 { light * (1.0 + sat) } else { light + sat - light * sat };
    let temp1 = 2.0 * light - temp2;
    let component = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        } else if t > 1.0 {
            t -= 1.0;
        }
        if 6.0 * t < 1.0 {
            temp1 + (temp2 - temp1) * 6.0 * t
        } else if 2.0 * t < 1.0 {
            temp2
        } else if 3.0 * t < 2.0 {
            temp1 + (temp2 - temp1) * (2.0 / 3.0 - t) * 6.0
        } else {
            temp1
        }
    };
    Color::rgb(channel(component(h + 1.0 / 3.0)), channel(component(h)), channel(component(h - 1.0 / 3.0)))
}

/// A colour from float channels in [0, 1] (`QColor::fromRgbF`).
pub fn from_rgb_f(r: f64, g: f64, b: f64) -> Color {
    let channel = |x: f64| ((((x.clamp(0.0, 1.0)) * U16).round() as u32) >> 8) as u8;
    Color::rgb(channel(r), channel(g), channel(b))
}

/// `qGray`: (r * 11 + g * 16 + b * 5) / 32.
pub fn gray(c: Color) -> u8 {
    ((u32::from(c.r) * 11 + u32::from(c.g) * 16 + u32::from(c.b) * 5) / 32) as u8
}

/// The SVG colour keywords QColor understands that DrawingML `prstClr` uses most. Unknown names
/// give `None` (Qt knows the full SVG list).
pub fn named(name: &str) -> Option<Color> {
    let rgb: u32 = match name.to_ascii_lowercase().as_str() {
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "lime" => 0x00ff00,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "cyan" | "aqua" => 0x00ffff,
        "magenta" | "fuchsia" => 0xff00ff,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "maroon" => 0x800000,
        "navy" => 0x000080,
        "olive" => 0x808000,
        "purple" => 0x800080,
        "teal" => 0x008080,
        "orange" => 0xffa500,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "darkblue" => 0x00008b,
        "darkred" => 0x8b0000,
        "darkgreen" => 0x006400,
        _ => return None,
    };
    Some(Color::rgb((rgb >> 16) as u8, ((rgb >> 8) & 0xff) as u8, (rgb & 0xff) as u8))
}
