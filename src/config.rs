use std::path::PathBuf;
use crate::color::{ColorOrder, Rgb};

pub const MAX_LEDS_PER_CHANNEL: u16 = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub synced: bool,
    pub leds_on: bool,
    pub brightness: u8,
    pub global_color: Rgb,
    pub argb1_color: Rgb,
    pub argb2_color: Rgb,
    pub zones_12v_color: Rgb,
    pub argb1_leds: u16,
    pub argb2_leds: u16,
    pub argb_order: ColorOrder,
    pub presets: [Rgb; 8],
}

impl Default for AppConfig {
    fn default() -> Self {
        let default_blue = Rgb::new(0x00, 0x9B, 0xDE);
        Self {
            synced: true,
            leds_on: true,
            brightness: 100,
            global_color: default_blue,
            argb1_color: default_blue,
            argb2_color: default_blue,
            zones_12v_color: default_blue,
            argb1_leds: 60,
            argb2_leds: 60,
            argb_order: ColorOrder::Grb,
            presets: [
                Rgb::new(0x00, 0x9B, 0xDE),
                Rgb::new(0xFF, 0xFF, 0xFF),
                Rgb::new(0xFF, 0x1E, 0x1E),
                Rgb::new(0x00, 0xE6, 0x40),
                Rgb::new(0x1E, 0x64, 0xFF),
                Rgb::new(0xA0, 0x20, 0xFF),
                Rgb::new(0xFF, 0x95, 0x00),
                Rgb::new(0xFF, 0x14, 0x93),
            ],
        }
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

impl AppConfig {
    pub fn effective_argb1(&self) -> Rgb {
        if !self.leds_on {
            Rgb::BLACK
        } else if self.synced {
            self.global_color
        } else {
            self.argb1_color
        }
    }

    pub fn effective_argb2(&self) -> Rgb {
        if !self.leds_on {
            Rgb::BLACK
        } else if self.synced {
            self.global_color
        } else {
            self.argb2_color
        }
    }

    pub fn effective_12v(&self) -> Rgb {
        if !self.leds_on {
            Rgb::BLACK
        } else if self.synced {
            self.global_color
        } else {
            self.zones_12v_color
        }
    }

    pub fn serialize(&self) -> String {
        let mut out = String::with_capacity(384);
        out.push_str("# SmartRGB Configuration\n");
        out.push_str(&format!("synced={}\n", self.synced));
        out.push_str(&format!("leds_on={}\n", self.leds_on));
        out.push_str(&format!("brightness={}\n", self.brightness.min(100)));
        out.push_str(&format!("global_color={}\n", self.global_color.to_hex()));
        out.push_str(&format!("argb1_color={}\n", self.argb1_color.to_hex()));
        out.push_str(&format!("argb2_color={}\n", self.argb2_color.to_hex()));
        out.push_str(&format!("zones_12v_color={}\n", self.zones_12v_color.to_hex()));
        out.push_str(&format!("argb1_leds={}\n", self.argb1_leds.min(MAX_LEDS_PER_CHANNEL)));
        out.push_str(&format!("argb2_leds={}\n", self.argb2_leds.min(MAX_LEDS_PER_CHANNEL)));
        out.push_str(&format!("argb_order={}\n", self.argb_order.as_str()));
        for (i, p) in self.presets.iter().enumerate() {
            out.push_str(&format!("preset{}={}\n", i, p.to_hex()));
        }
        out
    }

    pub fn deserialize(input: &str) -> Self {
        let mut cfg = Self::default();
        for line in input.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            let Some((key, val)) = trimmed.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            match key {
                "synced" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.synced = b;
                    }
                }
                "leds_on" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.leds_on = b;
                    }
                }
                "brightness" => {
                    if let Ok(v) = val.parse::<u16>() {
                        cfg.brightness = v.min(100) as u8;
                    }
                }
                "global_color" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        cfg.global_color = c;
                    }
                }
                "argb1_color" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        cfg.argb1_color = c;
                    }
                }
                "argb2_color" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        cfg.argb2_color = c;
                    }
                }
                "zones_12v_color" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        cfg.zones_12v_color = c;
                    }
                }
                "argb1_leds" => {
                    if let Ok(n) = val.parse::<u16>() {
                        cfg.argb1_leds = n.min(MAX_LEDS_PER_CHANNEL);
                    }
                }
                "argb2_leds" => {
                    if let Ok(n) = val.parse::<u16>() {
                        cfg.argb2_leds = n.min(MAX_LEDS_PER_CHANNEL);
                    }
                }
                "argb_order" => {
                    if let Some(o) = ColorOrder::from_str(val) {
                        cfg.argb_order = o;
                    }
                }
                _ if key.starts_with("preset") => {
                    if let Ok(idx) = key["preset".len()..].parse::<usize>() {
                        if idx < cfg.presets.len() {
                            if let Some(c) = Rgb::parse_hex(val) {
                                cfg.presets[idx] = c;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("SmartRGB").join("config.ini")
    }

    pub fn load() -> Self {
        match std::fs::read_to_string(Self::config_path()) {
            Ok(text) => Self::deserialize(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.serialize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip_config() {
        let mut cfg = AppConfig::default();
        cfg.synced = false;
        cfg.leds_on = true;
        cfg.brightness = 73;
        cfg.global_color = Rgb::new(10, 20, 30);
        cfg.argb1_color = Rgb::new(255, 0, 128);
        cfg.argb2_color = Rgb::new(0, 255, 64);
        cfg.zones_12v_color = Rgb::new(12, 34, 56);
        cfg.argb1_leds = 48;
        cfg.argb2_leds = 32;
        cfg.argb_order = ColorOrder::Rgb;
        cfg.presets[0] = Rgb::new(1, 2, 3);
        cfg.presets[7] = Rgb::new(9, 8, 7);

        let text = cfg.serialize();
        let parsed = AppConfig::deserialize(&text);
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn test_corrupt_and_out_of_range_config() {
        let input = "\
# comment
garbage_without_equals
synced=maybe
brightness=250
argb1_leds=9999
argb2_leds=notanumber
argb_order=INVALID
global_color=ZZZZZZ
preset0=#112233
";
        let cfg = AppConfig::deserialize(input);
        assert!(cfg.synced);
        assert_eq!(cfg.brightness, 100);
        assert_eq!(cfg.argb1_leds, 240);
        assert_eq!(cfg.argb2_leds, 60);
        assert_eq!(cfg.argb_order, ColorOrder::Grb);
        assert_eq!(cfg.global_color, AppConfig::default().global_color);
        assert_eq!(cfg.presets[0], Rgb::new(0x11, 0x22, 0x33));
    }

    #[test]
    fn test_leds_off_preserves_saved_color() {
        let mut cfg = AppConfig::default();
        cfg.global_color = Rgb::new(0xFF, 0x80, 0x00);
        cfg.leds_on = false;
        assert_eq!(cfg.effective_argb1(), Rgb::BLACK);
        assert_eq!(cfg.effective_argb2(), Rgb::BLACK);
        assert_eq!(cfg.effective_12v(), Rgb::BLACK);
        assert_eq!(cfg.global_color, Rgb::new(0xFF, 0x80, 0x00));
    }
}
