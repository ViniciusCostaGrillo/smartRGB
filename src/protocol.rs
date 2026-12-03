use crate::color::{ColorOrder, Rgb};
use crate::config::AppConfig;

pub const VID_ITE: u16 = 0x048D;
pub const PIDS_GIGABYTE: [u16; 2] = [0x5702, 0x8297];
pub const USAGE_GIGABYTE: u16 = 0x00CC;

pub const REPORT_SIZE: usize = 64;
pub const CMD_PREFIX: u8 = 0xCC;
pub const CMD_COMMIT: u8 = 0x28;
pub const CMD_SOFTWARE_MODE: u8 = 0x32;
pub const CMD_ARGB_LED_COUNTS: u8 = 0x34;
pub const CMD_CONFIG_TABLE: u8 = 0x60;
pub const COMMIT_VALUE: u8 = 0xFF;

pub const ARGB_CH1: u8 = 0x58;
pub const ARGB_CH2: u8 = 0x59;

const PACKET_MAX_LEDS: usize = 19;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceConfigInfo {
    pub firmware: String,
    pub description: String,
}

pub fn build_config_request() -> [u8; REPORT_SIZE] {
    let mut pkt = [0u8; REPORT_SIZE];
    pkt[0] = CMD_PREFIX;
    pkt[1] = CMD_CONFIG_TABLE;
    pkt
}

pub fn parse_config_table(buf: &[u8; REPORT_SIZE]) -> DeviceConfigInfo {
    let firmware = format!("{}.{}.{}.{}", buf[4], buf[5], buf[6], buf[7]);
    let desc_bytes = &buf[12..40];
    let end = desc_bytes
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(desc_bytes.len());
    let description = String::from_utf8_lossy(&desc_bytes[..end]).trim().to_string();
    DeviceConfigInfo {
        firmware,
        description,
    }
}

pub fn build_direct_mode_enable() -> [u8; REPORT_SIZE] {
    let mut pkt = [0u8; REPORT_SIZE];
    pkt[0] = CMD_PREFIX;
    pkt[1] = CMD_SOFTWARE_MODE;
    pkt[2] = 0x03; // D_LED1 | D_LED2
    pkt
}

pub fn led_count_enum(count: u16) -> u8 {
    match count {
        0..=32 => 0,
        33..=64 => 1,
        65..=256 => 2,
        257..=512 => 3,
        _ => 4,
    }
}

pub fn build_led_counts(ch1_leds: u16, ch2_leds: u16) -> [u8; REPORT_SIZE] {
    let mut pkt = [0u8; REPORT_SIZE];
    pkt[0] = CMD_PREFIX;
    pkt[1] = CMD_ARGB_LED_COUNTS;
    pkt[2] = led_count_enum(ch1_leds) | (led_count_enum(ch2_leds) << 4);
    pkt
}

pub fn build_argb_packets(
    channel: u8,
    led_count: u16,
    color: Rgb,
    brightness: u8,
    order: ColorOrder,
) -> Vec<[u8; REPORT_SIZE]> {
    let total = led_count as usize;
    if total == 0 {
        return Vec::new();
    }

    let scaled = color.scale_brightness(brightness);
    let ordered = order.reorder(scaled);

    let mut packets = Vec::with_capacity((total + PACKET_MAX_LEDS - 1) / PACKET_MAX_LEDS);
    let mut leds_sent = 0usize;
    let mut remaining = total;

    while remaining > 0 {
        let chunk = remaining.min(PACKET_MAX_LEDS);
        let byte_offset = leds_sent * 3;
        let byte_count = chunk * 3;

        let mut pkt = [0u8; REPORT_SIZE];
        pkt[0] = CMD_PREFIX;
        pkt[1] = channel;
        pkt[2] = (byte_offset & 0xFF) as u8;
        pkt[3] = ((byte_offset >> 8) & 0xFF) as u8;
        pkt[4] = byte_count as u8;

        for i in 0..chunk {
            let base = 5 + i * 3;
            pkt[base] = ordered[0];
            pkt[base + 1] = ordered[1];
            pkt[base + 2] = ordered[2];
        }

        packets.push(pkt);
        leds_sent += chunk;
        remaining -= chunk;
    }

    packets
}

pub fn build_argb_clear_tail_packets(
    channel: u8,
    new_count: u16,
    prev_count: u16,
) -> Vec<[u8; REPORT_SIZE]> {
    if new_count >= prev_count {
        return Vec::new();
    }
    let mut packets = Vec::new();
    let mut leds_sent = new_count as usize;
    let mut remaining = (prev_count - new_count) as usize;
    while remaining > 0 {
        let chunk = remaining.min(PACKET_MAX_LEDS);
        let byte_offset = leds_sent * 3;
        let byte_count = chunk * 3;
        let mut pkt = [0u8; REPORT_SIZE];
        pkt[0] = CMD_PREFIX;
        pkt[1] = channel;
        pkt[2] = (byte_offset & 0xFF) as u8;
        pkt[3] = ((byte_offset >> 8) & 0xFF) as u8;
        pkt[4] = byte_count as u8;
        packets.push(pkt);
        leds_sent += chunk;
        remaining -= chunk;
    }
    packets
}

pub fn build_zone_static_packet(
    zone_id: u8,
    color: Rgb,
    brightness: u8,
    order: ColorOrder,
) -> [u8; REPORT_SIZE] {
    let scaled = color.scale_brightness(brightness);
    let ordered = order.reorder(scaled);

    let mut pkt = [0u8; REPORT_SIZE];
    pkt[0x00] = CMD_PREFIX;
    pkt[0x01] = zone_id;
    let bit = zone_id.saturating_sub(0x20).min(7);
    pkt[0x02] = 1u8 << bit;
    pkt[0x0B] = 0x01; // Static mode
    pkt[0x0C] = 0x5A; // Max HW brightness (90); scaling done in RGB
    pkt[0x0D] = 0x00;
    pkt[0x0E] = ordered[0];
    pkt[0x0F] = ordered[1];
    pkt[0x10] = ordered[2];
    pkt
}

pub fn build_commit_packet() -> [u8; REPORT_SIZE] {
    let mut pkt = [0u8; REPORT_SIZE];
    pkt[0] = CMD_PREFIX;
    pkt[1] = CMD_COMMIT;
    pkt[2] = COMMIT_VALUE;
    pkt
}

pub fn build_apply_sequence(cfg: &AppConfig) -> Vec<[u8; REPORT_SIZE]> {
    let mut packets = Vec::with_capacity(28);

    // 1. Always write 12V / onboard static zones + commit BEFORE ARGB direct packets
    let c12v = cfg.effective_12v();
    for zone_id in 0x20u8..=0x27u8 {
        let order = if zone_id == 0x21 || zone_id == 0x24 {
            ColorOrder::Rgb
        } else {
            ColorOrder::Bgr
        };
        packets.push(build_zone_static_packet(zone_id, c12v, cfg.brightness, order));
        packets.push(build_commit_packet());
    }

    // 2. Stream 5V ARGB Header 1 (0x58) and Header 2 (0x59)
    packets.extend(build_argb_packets(
        ARGB_CH1,
        cfg.argb1_leds,
        cfg.effective_argb1(),
        cfg.brightness,
        cfg.argb_order,
    ));
    packets.extend(build_argb_packets(
        ARGB_CH2,
        cfg.argb2_leds,
        cfg.effective_argb2(),
        cfg.brightness,
        cfg.argb_order,
    ));

    packets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_init_packets() {
        let dm = build_direct_mode_enable();
        assert_eq!(&dm[0..3], &[0xCC, 0x32, 0x03]);
        assert!(dm[3..].iter().all(|&b| b == 0));

        let lc = build_led_counts(60, 60);
        assert_eq!(&lc[0..3], &[0xCC, 0x34, 0x11]);
    }

    #[test]
    fn test_led_count_enum_boundaries() {
        assert_eq!(led_count_enum(0), 0);
        assert_eq!(led_count_enum(32), 0);
        assert_eq!(led_count_enum(33), 1);
        assert_eq!(led_count_enum(64), 1);
        assert_eq!(led_count_enum(65), 2);
        assert_eq!(led_count_enum(256), 2);
        assert_eq!(led_count_enum(257), 3);
        assert_eq!(led_count_enum(512), 3);
        assert_eq!(led_count_enum(513), 4);
    }

    #[test]
    fn test_argb_chunking_and_high_byte_offset() {
        assert!(
            build_argb_packets(ARGB_CH1, 0, Rgb::new(10, 20, 30), 100, ColorOrder::Grb).is_empty()
        );

        let pkts60 = build_argb_packets(ARGB_CH1, 60, Rgb::new(10, 20, 30), 100, ColorOrder::Grb);
        assert_eq!(pkts60.len(), 4);
        assert_eq!(&pkts60[0][0..5], &[0xCC, 0x58, 0, 0, 57]);
        assert_eq!(&pkts60[0][5..8], &[20, 10, 30]); // GRB
        assert_eq!(&pkts60[1][0..5], &[0xCC, 0x58, 57, 0, 57]);
        assert_eq!(&pkts60[2][0..5], &[0xCC, 0x58, 114, 0, 57]);
        assert_eq!(&pkts60[3][0..5], &[0xCC, 0x58, 171, 0, 9]);

        let pkts100 = build_argb_packets(ARGB_CH2, 100, Rgb::new(255, 0, 0), 100, ColorOrder::Grb);
        assert_eq!(pkts100.len(), 6);
        assert_eq!(&pkts100[5][0..5], &[0xCC, 0x59, 29, 1, 15]);
    }

    #[test]
    fn test_zone_static_and_commit() {
        let p = build_zone_static_packet(0x21, Rgb::new(10, 20, 30), 100, ColorOrder::Rgb);
        assert_eq!(p[0x00], 0xCC);
        assert_eq!(p[0x01], 0x21);
        assert_eq!(p[0x02], 0x02);
        assert_eq!(p[0x0B], 0x01);
        assert_eq!(p[0x0C], 0x5A);
        assert_eq!(p[0x0D], 0x00);
        assert_eq!(&p[0x0E..0x11], &[10, 20, 30]);

        let c = build_commit_packet();
        assert_eq!(&c[0..3], &[0xCC, 0x28, 0xFF]);
    }

    #[test]
    fn test_apply_sequence_order() {
        let cfg = AppConfig::default();
        let seq = build_apply_sequence(&cfg);
        let first_argb_idx = seq
            .iter()
            .position(|p| p[1] == ARGB_CH1 || p[1] == ARGB_CH2)
            .expect("must contain ARGB packets");
        let last_zone_or_commit_idx = seq
            .iter()
            .rposition(|p| (0x20..=0x27).contains(&p[1]) || p[1] == CMD_COMMIT)
            .expect("must contain zone/commit packets");
        assert!(last_zone_or_commit_idx < first_argb_idx);
    }

    #[test]
    fn test_parse_config_table() {
        let raw: [u8; 64] = [
            204, 1, 0, 7, 3, 5, 5, 0,
            17, 0, 0, 0, 73, 84, 53, 55,
            48, 49, 45, 71, 73, 71, 65, 66,
            89, 84, 69, 32, 86, 51, 46, 53,
            46, 53, 46, 48, 0, 0, 0, 0,
            0, 1, 2, 0, 2, 0, 1, 0,
            2, 0, 1, 0, 0, 1, 2, 0,
            0, 1, 1, 87, 0, 0, 0, 0,
        ];
        let info = parse_config_table(&raw);
        assert_eq!(info.firmware, "3.5.5.0");
        assert_eq!(info.description, "IT5701-GIGABYTE V3.5.5.0");
    }

    #[test]
    fn test_argb_clear_tail_when_shrinking_count() {
        // Shrinking from 60 to 20 LEDs must zero out LEDs 20..60 (40 LEDs = 19 + 19 + 2)
        let tail = build_argb_clear_tail_packets(ARGB_CH1, 20, 60);
        assert_eq!(tail.len(), 3);
        // First tail packet starts at LED 20 -> byte_offset = 60, byte_count = 57
        assert_eq!(&tail[0][0..5], &[0xCC, 0x58, 60, 0, 57]);
        assert!(tail[0][5..62].iter().all(|&b| b == 0));
        // Second tail packet starts at LED 39 -> byte_offset = 117, byte_count = 57
        assert_eq!(&tail[1][0..5], &[0xCC, 0x58, 117, 0, 57]);
        // Third tail packet starts at LED 58 -> byte_offset = 174, byte_count = 6
        assert_eq!(&tail[2][0..5], &[0xCC, 0x58, 174, 0, 6]);
        // No tail packets if not shrinking
        assert!(build_argb_clear_tail_packets(ARGB_CH1, 60, 60).is_empty());
        assert!(build_argb_clear_tail_packets(ARGB_CH1, 80, 60).is_empty());
    }
}
