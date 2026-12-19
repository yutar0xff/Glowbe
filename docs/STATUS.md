# Glowbe v2 — Feature & Component Summary

> **Design**: [`ARCHITECTURE.md`](ARCHITECTURE.md) · **Wire v2**: [`../protocol/wire-v2.md`](../protocol/wire-v2.md) · **Control API**: [`../protocol/control-v2.md`](../protocol/control-v2.md)

---

## 1. Overview

| Component | Description |
| :--- | :--- |
| **Rust Runtime (`runtime/`)** | Per-device `DeviceActor`, Z-order Linear-RGB `Compositor`, `CueScheduler`, `SignalBus`, Agent 15-emotion SDF `Avatar`, Spherical Shader DSL VM, `Canvas`, `StreamHub`, HTTP `/v2/*`, WebSocket `/v2/ws` (`JSON-RPC 2.0` + `GB2B`), native MCP (`POST /mcp` + stdio), OSC `:9000`, UDP Ingest `:49160` |
| **CLI (`glowbe-ctl`)** | Terminal control & `mcp` stdio bridge (`runtime/src/bin/glowbe_ctl.rs`) |
| **ESP32 Firmware (`firmware/esp32/`)** | Wire v2 UDP receiver (RGB888/RGB565, Low-Latency mode), double-buffered I2S0 parallel NeoPixelBus output (`15panels`/`60panels`), correlated spatial ABL dithering, TLV control, `HELLO` discovery, 42-byte `STATUS`, `INPUT_EVENT` sensor hook (`glowbe_sensor.h`) |
| **Web Studio v2 (`web/`)** | Spatial Studio with live 60fps `GB2B` 3D sphere viewport, tap-to-FX/lookAt, Everyday (`/`) & Developer (`/dev`) modes, Media & YouTube projection, JA/EN i18n, Dark/Light theme, PWA (`Glowbe Studio`), and Chain Profile editor (`/chain-profiles`) |
| **Layouts** | `icosahedron-15` (225 LEDs, `15panels`), `geodesic-2v-60` (1260 LEDs, `60panels`), and custom Chain Profiles |

---

## 2. Expressive Capabilities

| Feature | Details | Reference |
| :--- | :--- | :--- |
| **Agent Avatar** | 15 continuous SDF emotions, 10 palettes, spring physics, eye-lead gaze, autonomous blink/breathing/Living Idle, SignalBus viseme mouth | [`AVATAR.md`](AVATAR.md) |
| **AI Semantic Facade** | 10 agent states (`idle` .. `sleeping`), `agent` & `orb` themes, notifications | [`AVATAR.md`](AVATAR.md) |
| **Spherical Shader DSL** | Sandboxed stack VM, 3D `noise3`/`fbm3`, audio uniforms, 6 built-in presets | [`SHADER_DSL.md`](SHADER_DSL.md) |
| **Declarative Canvas** | `dot`, `ring`, `polyline`, `fillBand`, `progressRing`, `gradientCap` | [`../protocol/control-v2.md`](../protocol/control-v2.md) |
| **MCP Integration** | 13 tools + 4 resources including `glowbe_get_snapshot` PNG inspection | [`MCP.md`](MCP.md) |
| **Media, Text & Audio** | Media Library + YouTube 4-mode spherical projection, geodesic FX rings/spots, text marquee, PipeWire + Tab Audio visualizer | [`../protocol/control-v2.md`](../protocol/control-v2.md) |
