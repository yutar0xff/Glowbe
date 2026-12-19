# Glowbe Wire Protocol v2 (`GB` v2)

Little-endian UDP binary protocol between `glowbe-runtime` and ESP32 nodes.

## UDP Ports (Defaults)

| Direction | Port | Purpose |
| :--- | :--- | :--- |
| Host -> ESP32 (`[output].udp_port`) | `49152` | `FRAME` (`0x01`) and `CONTROL` (`0x02`) packets |
| ESP32 -> Host (`[output].status_port`) | `49153` | `HELLO` (`0x10`), `STATUS` (`0x11`), `INPUT_EVENT` (`0x12`) |

---

## Common Header Prefix

Every Wire v2 packet starts with 4 bytes:

| Offset | Type | Value | Description |
| :--- | :--- | :--- | :--- |
| `0..2` | `[u8; 2]` | `0x47, 0x42` (`"GB"`) | Protocol magic |
| `2` | `u8` | `2` | Protocol version (`VERSION = 2`) |
| `3` | `u8` | `msg_type` | Message kind (`0x01`, `0x02`, `0x10`, `0x11`, `0x12`) |

---

## Downlink: Host -> ESP32 (Port `49152`)

### 1. `FRAME` (`0x01`) — 20-byte header + chunk payload

| Offset | Type | Field | Description |
| :--- | :--- | :--- | :--- |
| `0..4` | `[u8; 4]` | `magic/ver/type` | `"GB"`, `2`, `0x01` |
| `4..8` | `u32` LE | `frame_id` | Monotonic frame sequence counter |
| `8..12` | `u32` LE | `timestamp_us` | Host monotonic timestamp (µs, wrapping) |
| `12..14` | `u16` LE | `led_count` | Total LEDs in target geometry |
| `14` | `u8` | `chunk_idx` | `0 .. chunk_count - 1` |
| `15` | `u8` | `chunk_count` | Total UDP datagrams in this frame |
| `16` | `u8` | `pixel_format` | `0` = RGB888 (3 B/LED), `1` = RGB565 LE (2 B/LED) |
| `17` | `u8` | `brightness` | Master scale `0..255` applied hardware-side |
| `18` | `u8` | `flags` | Bit `0` (`0x01`): `FLAG_LOW_LATENCY`, Bit `1` (`0x02`): `FLAG_CLEAR_QUEUE` |
| `19` | `u8` | `reserved` | `0` |
| `20..` | `[u8]` | `payload` | Up to `1440` bytes (`MAX_CHUNK_PAYLOAD`) per datagram |

### 2. `CONTROL` (`0x02`) — 12-byte header + TLVs

| Offset | Type | Field | Description |
| :--- | :--- | :--- | :--- |
| `0..4` | `[u8; 4]` | `magic/ver/type` | `"GB"`, `2`, `0x02` |
| `4..8` | `u32` LE | `ctrl_seq` | Sequence echoed in `STATUS.acked_ctrl_seq` |
| `8..10` | `u16` LE | `tlv_count` | Number of TLVs following |
| `10..12` | `u16` LE | `reserved` | `0` |

Each TLV is `(tag: u8, len: u8, value[len])`:

| Tag | Name | Value |
| :--- | :--- | :--- |
| `0x01` | `TLV_LINK_MODE` | `u8` (`0` = offline local playout, `1` = live stream) |
| `0x02` | `TLV_OFFLINE_MODE` | `u8` (`0` = ambient orb, `1` = rainbow sweep) |
| `0x03` | `TLV_FALLBACK_TIMEOUT_MS` | `u16` LE (ms before reverting to local playout) |
| `0x04` | `TLV_BRIGHTNESS` | `u8` (`0..255`) |
| `0x05` | `TLV_IDENTIFY` | `u8` (`0` / `1`) |

---

## Uplink: ESP32 -> Host (Port `49153`)

### 3. `HELLO` (`0x10`) — Discovery & Hardware Capabilities

| Offset | Type | Field |
| :--- | :--- | :--- |
| `0..4` | `[u8; 4]` | `"GB"`, `2`, `0x10` |
| `4..12` | `u64` LE | `device_uid` (64-bit hardware UID) |
| `12..16` | `u32` LE | `layout_hash` (FNV-1a / compiled layout hash) |
| `16..18` | `u16` LE | `led_count` |
| `18..20` | `u16` LE | `max_fps` |
| `20..24` | `u32` LE | `caps_mask` (RGB565 / PSRAM / future sensor capability bits) |
| `24` | `u8` | `fw_major` |
| `25` | `u8` | `fw_minor` |
| `26` | `u8` | `layout_id_len` |
| `27..` | `utf8` | `layout_id` |

### 4. `STATUS` (`0x11`) — 42-byte Fixed Telemetry

| Offset | Type | Field |
| :--- | :--- | :--- |
| `0..4` | `[u8; 4]` | `"GB"`, `2`, `0x11` |
| `4..12` | `u64` LE | `device_uid` |
| `12..16` | `u32` LE | `frames_complete` |
| `16..18` | `u16` LE | `fps_rx_x10` (FPS × 10) |
| `18..20` | `u16` LE | `drops` |
| `20..22` | `u16` LE | `frame_aborts` |
| `22..24` | `u16` LE | `queue_drops` |
| `24..28` | `u32` LE | `acked_ctrl_seq` |
| `28..32` | `u32` LE | `last_frame_ts_us` |
| `32` | `i8` | `rssi` (dBm) |
| `33` | `u8` | `state_flags` |
| `34..36` | `u16` LE | `battery_mv` |
| `36..38` | `i16` LE | `temp_c_x10` (°C × 10) |
| `38..42` | `u32` LE | `layout_hash` |

### 5. `INPUT_EVENT` (`0x12`) — Extensible Physical Sensor Uplink

| Offset | Type | Field |
| :--- | :--- | :--- |
| `0..4` | `[u8; 4]` | `"GB"`, `2`, `0x12` |
| `4..12` | `u64` LE | `device_uid` |
| `12..16` | `u32` LE | `event_seq` |
| `16..20` | `u32` LE | `timestamp_us` |
| `20` | `u8` | `sensor_kind`: `1=Button`, `2=Touch`, `3=Imu`, `4=Proximity`, `5=AmbientLight` |
| `21` | `u8` | `payload_len` |
| `22..` | `[u8]` | Sensor-specific payload bytes |
