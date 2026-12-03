#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorOrder {
    Rgb,
    Rbg,
    Bgr,
    Brg,
    Gbr,
    Grb,
}

impl ColorOrder {
    pub const ALL: [ColorOrder; 6] = [
        ColorOrder::Grb,
        ColorOrder::Rgb,
        ColorOrder::Rbg,
        ColorOrder::Bgr,
        ColorOrder::Brg,
        ColorOrder::Gbr,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ColorOrder::Rgb => "RGB",
            ColorOrder::Rbg => "RBG",
            ColorOrder::Bgr => "BGR",
            ColorOrder::Brg => "BRG",
            ColorOrder::Gbr => "GBR",
            ColorOrder::Grb => "GRB",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "RGB" => Some(ColorOrder::Rgb),
            "RBG" => Some(ColorOrder::Rbg),
            "BGR" => Some(ColorOrder::Bgr),
            "BRG" => Some(ColorOrder::Brg),
            "GBR" => Some(ColorOrder::Gbr),
            "GRB" => Some(ColorOrder::Grb),
            _ => None,
        }
    }

    pub fn reorder(self, c: Rgb) -> [u8; 3] {
        match self {
            ColorOrder::Rgb => [c.r, c.g, c.b],
            ColorOrder::Rbg => [c.r, c.b, c.g],
            ColorOrder::Bgr => [c.b, c.g, c.r],
            ColorOrder::Brg => [c.b, c.r, c.g],
            ColorOrder::Gbr => [c.g, c.b, c.r],
            ColorOrder::Grb => [c.g, c.r, c.b],
        }
    }
}

impl Rgb {
    pub const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn scale_brightness(self, pct: u8) -> Self {
        let clamped = pct.min(100) as u16;
        Self {
            r: ((self.r as u16 * clamped + 50) / 100) as u8,
            g: ((self.g as u16 * clamped + 50) / 100) as u8,
            b: ((self.b as u16 * clamped + 50) / 100) as u8,
        }
    }

    pub fn parse_hex(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_colorref(self) -> u32 {
        (self.r as u32) | ((self.g as u32) << 8) | ((self.b as u32) << 16)
    }
}

pub fn rgb_to_hsv(c: Rgb) -> Hsv {
    let r = c.r as f32 / 255.0;
    let g = c.g as f32 / 255.0;
    let b = c.b as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let h = if delta == 0.0 {
        0.0
    } else if (max - r).abs() < f32::EPSILON {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() < f32::EPSILON {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };

    let s = if max == 0.0 { 0.0 } else { delta / max };
    Hsv { h, s, v: max }
}

pub fn hsv_to_rgb(hsv: Hsv) -> Rgb {
    let h = hsv.h.rem_euclid(360.0);
    let s = hsv.s.clamp(0.0, 1.0);
    let v = hsv.v.clamp(0.0, 1.0);

    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;

    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    Rgb {
        r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_parsing_and_formatting() {
        assert_eq!(Rgb::parse_hex("#009bde"), Some(Rgb::new(0x00, 0x9B, 0xDE)));
        assert_eq!(Rgb::parse_hex("  ff8800 "), Some(Rgb::new(0xFF, 0x88, 0x00)));
        assert_eq!(Rgb::parse_hex("#FFF"), None);
        assert_eq!(Rgb::parse_hex("zzzzzz"), None);
        assert_eq!(Rgb::new(0x00, 0x9B, 0xDE).to_hex(), "#009BDE");
    }

    #[test]
    fn test_brightness_scaling() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(c.scale_brightness(0), Rgb::BLACK);
        assert_eq!(c.scale_brightness(50), Rgb::new(100, 50, 25));
        assert_eq!(c.scale_brightness(100), c);
        assert_eq!(c.scale_brightness(150), c);
    }

    #[test]
    fn test_color_order_reordering() {
        let c = Rgb::new(10, 20, 30);
        assert_eq!(ColorOrder::Rgb.reorder(c), [10, 20, 30]);
        assert_eq!(ColorOrder::Grb.reorder(c), [20, 10, 30]);
        assert_eq!(ColorOrder::Bgr.reorder(c), [30, 20, 10]);
        assert_eq!(ColorOrder::from_str("grb"), Some(ColorOrder::Grb));
        assert_eq!(ColorOrder::from_str("XYZ"), None);
    }

    #[test]
    fn test_hsv_roundtrip() {
        for sample in [
            Rgb::new(255, 0, 0),
            Rgb::new(0, 255, 0),
            Rgb::new(0, 0, 255),
            Rgb::new(0, 155, 222),
            Rgb::new(255, 255, 255),
            Rgb::new(0, 0, 0),
        ] {
            let back = hsv_to_rgb(rgb_to_hsv(sample));
            assert!((back.r as i16 - sample.r as i16).abs() <= 1);
            assert!((back.g as i16 - sample.g as i16).abs() <= 1);
            assert!((back.b as i16 - sample.b as i16).abs() <= 1);
        }
    }
}
