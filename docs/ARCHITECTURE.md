# Glowbe v2 Architecture

> Unified spherical spatial-display engine: reactive SignalBus, lock-free Z-order scene compositor, pure-Rust Spherical Shader DSL, parametric SDF Agent persona, native MCP / OSC / WebSocket / Wire v2 control.

---

## 1. System Overview

```
AI Agents (Claude / Antigravity / Cursor) ── MCP (HTTP /mcp or stdio) ──┐
CLI (`glowbe-ctl`) / Scripts             ── REST (/v2/*) + JSON-RPC ──┼──► glowbe-runtime (Rust)
Web Studio v2 (`web/`)                   ── /v2/ws (JSON-RPC + GB2B) ─┤         │
DAWs / Creative Coding (Python / Max)    ── OSC :9000 / UDP :49160 ────┘         │ Wire v2 (UDP :49152 / :49153)
                                                                                 ▼
                                                                      ESP32 Sphere(s) / Virtual Devices
```

---

## 2. Five-Layer Expressive Hierarchy (`L0` - `L4`)

| Layer | Role | Implementation |
| :--- | :--- | :--- |
| **L0** | Reactive SignalBus | `runtime/src/signals.rs`: lock-free telemetry, audio bands (`audio.rms`, `audio.bass`, `audio.voice`), device sensors, and decayed custom signals bound to layer transforms/opacity/colors |
| **L1** | Live Binary Stream | `runtime/src/sources/stream.rs`, `protocol.rs`: zero-copy `GB2B` UDP (`49160`) and `/v2/ws` streaming (`STREAM_EQUIRECT` RGB888/RGB565/JPEG, `STREAM_LEDS`, `AUDIO_PCM`, `SIGNAL_BATCH`) |
| **L2** | Code-as-Light Shader VM | `runtime/src/sources/shader.rs`: pure-Rust safe bytecode compiler + stack VM with spherical coords, 3D `noise3`/`fbm3`, audio uniforms, and 6 presets |
| **L3** | Declarative Vector Canvas | `runtime/src/sources/canvas.rs`: spherical SDF primitives (`dot`, `ring`, `polyline`, `fillBand`, `progressRing`, `gradientCap`) |
| **L4** | Semantic Agent & Persona | `runtime/src/sources/avatar.rs`, `runtime/src/agent/mod.rs`: 15-emotion SDF Agent avatar with spring physics, gaze, Living Idle, and 10 AI agent states |

---

## 3. Core Engine (`runtime/src/engine/`)

- **Per-Device `DeviceActor`** (`actor.rs`): Single-writer ownership of `Scene` (`Compositor` + `CueScheduler` + `SignalBus`), woken via `tokio::sync::Notify` and `flume` command channels. Zero mutexes on the real-time render loop.
- **Z-Order Linear-RGB Compositor** (`scene/compositor.rs`): Composites non-exclusive layers (`Normal`, `Add`, `Screen`, `Multiply`, `AlphaMask`), spherical rigid rotations (`SphereTransform`), fade envelopes (`fadeInMs` / `fadeOutMs`), and TTL / `onDisconnect` leases in linear RGB before soft tonemapping + sRGB output.
- **Instant Snapshots** (`snapshot.rs`): Renders shaded 3D sphere or 2:1 equirectangular PNGs (`GET /v2/devices/{id}/snapshot.png` & MCP `glowbe_get_snapshot`) for AI visual self-inspection.
- **Audio Engine** (`audio/`): Supports system audio capture (Linux PipeWire) and live browser/client `GB2B` PCM ingest, computing smoothed RMS, 4 frequency bands, onset, and speech/voice levels.

---

## 4. ESP32 Firmware v2 (`firmware/esp32/`)

- **Wire v2 Receiver**: Non-blocking/select-driven UDP receiver parsing `FRAME` (`RGB888` and hardware-unpacked `RGB565`) and `CONTROL` TLVs.
- **Lock-free Frame Queue** (`glowbe_frame_queue.h`): Supports `FLAG_LOW_LATENCY` (drop-oldest / render-latest) and queued smooth playback.
- **I2S0 Parallel Output** (`led_driver.cpp`): 16-channel parallel WS2812B DMA with runtime brightness scaling and current limiting.
- **Uplink & Extensibility** (`glowbe_wire_v2.h`, `glowbe_sensor.h`): Emits `HELLO` (`device_uid`, `caps_mask`), 42-byte `STATUS` telemetry, and extensible `INPUT_EVENT` packets for future sensors (`Button`, `Touch`, `Imu`, `Proximity`, `AmbientLight`).
