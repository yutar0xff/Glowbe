//! Glowbe Wire Protocol v2 (UDP, little-endian).

use crate::color::encode_rgb888_to_rgb565;
use crate::devices::PixelFormat;

pub const MAGIC: [u8; 2] = [0x47, 0x42]; // "GB"
pub const VERSION: u8 = 2;

pub const MSG_FRAME: u8 = 0x01;
pub const MSG_CONTROL: u8 = 0x02;
pub const MSG_HELLO: u8 = 0x10;
pub const MSG_STATUS: u8 = 0x11;
pub const MSG_INPUT_EVENT: u8 = 0x12;

pub const FRAME_HEADER_SIZE: usize = 20;
pub const CONTROL_HEADER_SIZE: usize = 12;
pub const STATUS_SIZE: usize = 42;
pub const MAX_CHUNK_PAYLOAD: usize = 1440;

pub const FLAG_LOW_LATENCY: u8 = 0x01;
pub const FLAG_CLEAR_QUEUE: u8 = 0x02;
pub const FLAG_SRGB_LINEARIZE: u8 = 0x04;

pub const CAP_SRGB_DITHER: u32 = 1 << 16;
pub const STATUS_FLAG_SRGB_DITHER: u8 = 0x08;

pub const TLV_LINK_MODE: u8 = 0x01;
pub const TLV_OFFLINE_MODE: u8 = 0x02;
pub const TLV_FALLBACK_TIMEOUT_MS: u8 = 0x03;
pub const TLV_BRIGHTNESS: u8 = 0x04;
pub const TLV_IDENTIFY: u8 = 0x05;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlTlv {
    LinkMode(bool),
    OfflineMode(u8),
    FallbackTimeoutMs(u16),
    Brightness(u8),
    Identify(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelloPacket {
    pub device_uid: u64,
    pub layout_hash: u32,
    pub led_count: u16,
    pub max_fps: u16,
    pub caps_mask: u32,
    pub fw_major: u8,
    pub fw_minor: u8,
    pub layout_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusPacket {
    pub device_uid: u64,
    pub frames_complete: u32,
    pub fps_rx_x10: u16,
    pub drops: u16,
    pub frame_aborts: u16,
    pub queue_drops: u16,
    pub acked_ctrl_seq: u32,
    pub last_frame_ts_us: u32,
    pub rssi: i8,
    pub state_flags: u8,
    pub battery_mv: u16,
    pub temp_c_x10: i16,
    pub layout_hash: u32,
}

impl StatusPacket {
    pub fn fps_rx(&self) -> f64 {
        f64::from(self.fps_rx_x10) / 10.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensorKind {
    Button = 1,
    Touch = 2,
    Imu = 3,
    Proximity = 4,
    AmbientLight = 5,
    Unknown = 255,
}

impl SensorKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Button,
            2 => Self::Touch,
            3 => Self::Imu,
            4 => Self::Proximity,
            5 => Self::AmbientLight,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Touch => "touch",
            Self::Imu => "imu",
            Self::Proximity => "proximity",
            Self::AmbientLight => "ambientLight",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputEventPacket {
    pub device_uid: u64,
    pub event_seq: u32,
    pub timestamp_us: u32,
    pub sensor_kind: SensorKind,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireUplink {
    Hello(HelloPacket),
    Status(StatusPacket),
    InputEvent(InputEventPacket),
}

pub fn format_uid(uid: u64) -> String {
    format!("{uid:016x}")
}

#[allow(clippy::too_many_arguments)]
pub fn encode_frame_packets(
    led_count: u16,
    frame_id: u32,
    timestamp_us: u32,
    pixel_format: PixelFormat,
    brightness: u8,
    flags: u8,
    rgb888: &[u8],
    scratch_rgb565: &mut Vec<u8>,
) -> Vec<Vec<u8>> {
    let payload: &[u8] = match pixel_format {
        PixelFormat::Rgb888 => rgb888,
        PixelFormat::Rgb565 => {
            encode_rgb888_to_rgb565(rgb888, scratch_rgb565);
            scratch_rgb565.as_slice()
        }
    };

    let total = payload.len();
    let chunk_count = total.div_ceil(MAX_CHUNK_PAYLOAD).max(1);
    let mut packets = Vec::with_capacity(chunk_count);

    for (idx, chunk) in payload.chunks(MAX_CHUNK_PAYLOAD).enumerate() {
        let mut pkt = Vec::with_capacity(FRAME_HEADER_SIZE + chunk.len());
        pkt.extend_from_slice(&MAGIC);
        pkt.push(VERSION);
        pkt.push(MSG_FRAME);
        pkt.extend_from_slice(&frame_id.to_le_bytes());
        pkt.extend_from_slice(&timestamp_us.to_le_bytes());
        pkt.extend_from_slice(&led_count.to_le_bytes());
        pkt.push(idx as u8);
        pkt.push(chunk_count as u8);
        pkt.push(pixel_format.as_wire_code());
        pkt.push(brightness);
        pkt.push(flags);
        pkt.push(0); // reserved
        pkt.extend_from_slice(chunk);
        packets.push(pkt);
    }

    if packets.is_empty() {
        let mut pkt = Vec::with_capacity(FRAME_HEADER_SIZE);
        pkt.extend_from_slice(&MAGIC);
        pkt.push(VERSION);
        pkt.push(MSG_FRAME);
        pkt.extend_from_slice(&frame_id.to_le_bytes());
        pkt.extend_from_slice(&timestamp_us.to_le_bytes());
        pkt.extend_from_slice(&led_count.to_le_bytes());
        pkt.push(0);
        pkt.push(1);
        pkt.push(pixel_format.as_wire_code());
        pkt.push(brightness);
        pkt.push(flags);
        pkt.push(0);
        packets.push(pkt);
    }

    packets
}

pub fn encode_control(ctrl_seq: u32, tlvs: &[ControlTlv]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(CONTROL_HEADER_SIZE + tlvs.len() * 4);
    pkt.extend_from_slice(&MAGIC);
    pkt.push(VERSION);
    pkt.push(MSG_CONTROL);
    pkt.extend_from_slice(&ctrl_seq.to_le_bytes());
    pkt.extend_from_slice(&(tlvs.len() as u16).to_le_bytes());
    pkt.extend_from_slice(&0u16.to_le_bytes());

    for tlv in tlvs {
        match *tlv {
            ControlTlv::LinkMode(active) => {
                pkt.push(TLV_LINK_MODE);
                pkt.push(1);
                pkt.push(u8::from(active));
            }
            ControlTlv::OfflineMode(mode) => {
                pkt.push(TLV_OFFLINE_MODE);
                pkt.push(1);
                pkt.push(mode);
            }
            ControlTlv::FallbackTimeoutMs(ms) => {
                pkt.push(TLV_FALLBACK_TIMEOUT_MS);
                pkt.push(2);
                pkt.extend_from_slice(&ms.to_le_bytes());
            }
            ControlTlv::Brightness(b) => {
                pkt.push(TLV_BRIGHTNESS);
                pkt.push(1);
                pkt.push(b);
            }
            ControlTlv::Identify(en) => {
                pkt.push(TLV_IDENTIFY);
                pkt.push(1);
                pkt.push(u8::from(en));
            }
        }
    }
    pkt
}

pub fn parse_uplink(buf: &[u8]) -> Option<WireUplink> {
    if buf.len() < 4 || buf[0..2] != MAGIC || buf[2] != VERSION {
        return None;
    }
    match buf[3] {
        MSG_HELLO => parse_hello(buf).map(WireUplink::Hello),
        MSG_STATUS => parse_status(buf).map(WireUplink::Status),
        MSG_INPUT_EVENT => parse_input_event(buf).map(WireUplink::InputEvent),
        _ => None,
    }
}

fn parse_hello(buf: &[u8]) -> Option<HelloPacket> {
    if buf.len() < 27 {
        return None;
    }
    let device_uid = u64::from_le_bytes(buf[4..12].try_into().ok()?);
    let layout_hash = u32::from_le_bytes(buf[12..16].try_into().ok()?);
    let led_count = u16::from_le_bytes(buf[16..18].try_into().ok()?);
    let max_fps = u16::from_le_bytes(buf[18..20].try_into().ok()?);
    let caps_mask = u32::from_le_bytes(buf[20..24].try_into().ok()?);
    let fw_major = buf[24];
    let fw_minor = buf[25];
    let layout_id_len = buf[26] as usize;
    if buf.len() < 27 + layout_id_len {
        return None;
    }
    let layout_id = String::from_utf8_lossy(&buf[27..27 + layout_id_len]).to_string();
    Some(HelloPacket {
        device_uid,
        layout_hash,
        led_count,
        max_fps,
        caps_mask,
        fw_major,
        fw_minor,
        layout_id,
    })
}

fn parse_status(buf: &[u8]) -> Option<StatusPacket> {
    if buf.len() < STATUS_SIZE {
        return None;
    }
    Some(StatusPacket {
        device_uid: u64::from_le_bytes(buf[4..12].try_into().ok()?),
        frames_complete: u32::from_le_bytes(buf[12..16].try_into().ok()?),
        fps_rx_x10: u16::from_le_bytes(buf[16..18].try_into().ok()?),
        drops: u16::from_le_bytes(buf[18..20].try_into().ok()?),
        frame_aborts: u16::from_le_bytes(buf[20..22].try_into().ok()?),
        queue_drops: u16::from_le_bytes(buf[22..24].try_into().ok()?),
        acked_ctrl_seq: u32::from_le_bytes(buf[24..28].try_into().ok()?),
        last_frame_ts_us: u32::from_le_bytes(buf[28..32].try_into().ok()?),
        rssi: buf[32] as i8,
        state_flags: buf[33],
        battery_mv: u16::from_le_bytes(buf[34..36].try_into().ok()?),
        temp_c_x10: i16::from_le_bytes(buf[36..38].try_into().ok()?),
        layout_hash: u32::from_le_bytes(buf[38..42].try_into().ok()?),
    })
}

fn parse_input_event(buf: &[u8]) -> Option<InputEventPacket> {
    if buf.len() < 22 {
        return None;
    }
    let device_uid = u64::from_le_bytes(buf[4..12].try_into().ok()?);
    let event_seq = u32::from_le_bytes(buf[12..16].try_into().ok()?);
    let timestamp_us = u32::from_le_bytes(buf[16..20].try_into().ok()?);
    let sensor_kind = SensorKind::from_u8(buf[20]);
    let payload_len = buf[21] as usize;
    if buf.len() < 22 + payload_len {
        return None;
    }
    Some(InputEventPacket {
        device_uid,
        event_seq,
        timestamp_us,
        sensor_kind,
        payload: buf[22..22 + payload_len].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_packets_chunk_rgb888_and_rgb565_correctly() {
        let rgb = vec![128u8; 1260 * 3];
        let mut scratch = Vec::new();
        let p888 = encode_frame_packets(
            1260,
            42,
            1000,
            PixelFormat::Rgb888,
            255,
            FLAG_LOW_LATENCY,
            &rgb,
            &mut scratch,
        );
        assert_eq!(p888.len(), 3);
        assert_eq!(p888[0][0..4], [b'G', b'B', 2, MSG_FRAME]);
        assert_eq!(p888[0][16], 0); // RGB888

        let p565 = encode_frame_packets(
            1260,
            43,
            2000,
            PixelFormat::Rgb565,
            200,
            FLAG_LOW_LATENCY,
            &rgb,
            &mut scratch,
        );
        assert_eq!(p565.len(), 2);
        assert_eq!(p565[0][16], 1); // RGB565
        assert_eq!(p565[0][17], 200);
    }

    #[test]
    fn hello_status_and_input_roundtrip() {
        let mut hello = Vec::new();
        hello.extend_from_slice(&MAGIC);
        hello.push(VERSION);
        hello.push(MSG_HELLO);
        hello.extend_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
        hello.extend_from_slice(&0xdead_beefu32.to_le_bytes());
        hello.extend_from_slice(&1260u16.to_le_bytes());
        hello.extend_from_slice(&120u16.to_le_bytes());
        hello.extend_from_slice(&0x05u32.to_le_bytes());
        hello.push(2);
        hello.push(0);
        let lid = b"geodesic-2v-60";
        hello.push(lid.len() as u8);
        hello.extend_from_slice(lid);

        match parse_uplink(&hello) {
            Some(WireUplink::Hello(h)) => {
                assert_eq!(h.device_uid, 0x1122_3344_5566_7788);
                assert_eq!(h.led_count, 1260);
                assert_eq!(h.layout_id, "geodesic-2v-60");
            }
            other => panic!("expected Hello, got {other:?}"),
        }

        let mut st = Vec::new();
        st.extend_from_slice(&MAGIC);
        st.push(VERSION);
        st.push(MSG_STATUS);
        st.extend_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
        st.extend_from_slice(&500u32.to_le_bytes());
        st.extend_from_slice(&1198u16.to_le_bytes());
        st.extend_from_slice(&0u16.to_le_bytes());
        st.extend_from_slice(&1u16.to_le_bytes());
        st.extend_from_slice(&0u16.to_le_bytes());
        st.extend_from_slice(&7u32.to_le_bytes());
        st.extend_from_slice(&999_000u32.to_le_bytes());
        st.push((-54i8) as u8);
        st.push(0x04);
        st.extend_from_slice(&4100u16.to_le_bytes());
        st.extend_from_slice(&385i16.to_le_bytes());
        st.extend_from_slice(&0xdead_beefu32.to_le_bytes());
        assert_eq!(st.len(), STATUS_SIZE);

        match parse_uplink(&st) {
            Some(WireUplink::Status(s)) => {
                assert!((s.fps_rx() - 119.8).abs() < 0.01);
                assert_eq!(s.acked_ctrl_seq, 7);
                assert_eq!(s.rssi, -54);
            }
            other => panic!("expected Status, got {other:?}"),
        }
    }
}
