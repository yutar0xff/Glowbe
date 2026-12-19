# Glowbe Control Protocol v2

Unified control plane across HTTP REST, WebSocket JSON-RPC 2.0 + `GB2B` binary, MCP, OSC, UDP Ingest, and `glowbe-ctl`.

## 1. HTTP REST (`/v2/*`, default `8748`)

All `/v2/*` routes support permissive CORS (`OPTIONS` preflight included). Machine-readable OpenAPI 3.1 metadata is served at `GET /v2/openapi.json`.

### Core Endpoints
- `GET /health` -> `"ok"`
- `GET /v2/catalog` -> Available emotions (16), palettes (10), agentStates (10), themes (`agent`, `orb`), built-in `shaderPresets` (6), `blendModes`, `layerSources`, `audioPatterns`, `audioPalettes`.
- `GET /v2/devices` | `POST /v2/devices` | `PATCH /v2/devices/{id}` | `DELETE /v2/devices/{id}`
- `GET /v2/devices/{id}/scene` -> Active Z-order layer stack, cue count, device geometry bounds, telemetry, uptime.
- `GET /v2/devices/{id}/snapshot.png?view=front|equirect&yawOffsetDeg=0` -> Instant PNG render (used for Studio inspection and AI Vision/MCP feedback).
- `GET /v2/devices/{id}/uv` -> Device LED `(u, v, channel, chainIndex)` coordinates.
- `POST /v2/devices/{id}/brightness` `{ "brightness": 0.0..1.0 }`
- `POST /v2/devices/{id}/identify` `{ "enable": true|false }`

### Scene, Cues, FX & SignalBus
- `POST /v2/devices/{id}/layers` (`LayerUpsert`) / `DELETE /v2/devices/{id}/layers?owner=...`
- `PATCH /v2/devices/{id}/layers/{layerId}` (`LayerPatch`) / `DELETE /v2/devices/{id}/layers/{layerId}?fadeOutMs=300`
- `POST /v2/devices/{id}/cues` (`CueSpec { id?, steps: [{ atMs, cmd, ... }] }`) / `DELETE /v2/devices/{id}/cues/{cueId}`
- `POST /v2/devices/{id}/fx` `{ "kind": "ring"|"spot"|"flash", "yawDeg", "pitchDeg", "color", ... }`
- `GET /v2/devices/{id}/signals` | `POST /v2/devices/{id}/signals` `{ "signals": { ... }, "decayPerSec"?: number }`

### High-Level Expressive & Code Endpoints
- `POST /v2/devices/{id}/agent/state` `{ "state", "theme"?, "palette"?, "message"?, "progress"?, "ttlMs"? }`
- `POST /v2/devices/{id}/agent/express` `{ "emotion", "palette"?, "lookYawDeg"?, "lookPitchDeg"? }`
- `POST /v2/devices/{id}/agent/blink` `{}`
- `POST /v2/devices/{id}/agent/notify` `{ "message"?, "level": "info"|"success"|"warning"|"error", "ttlMs"? }`
- `POST /v2/devices/{id}/shader` `{ "id"?, "z"?, "codeOrPreset", "params"?: [f32; 8], "ttlMs"? }`
- `POST /v2/devices/{id}/canvas` `{ "id"?, "z"?, "background"?, "backgroundAlpha"?, "primitives": [...], "ttlMs"? }`

### Assets, Media & Audio
- `GET|POST /v2/layouts*`, `/v2/media/library*` (`POST /v2/media/library/upload`, `DELETE /v2/media/library/{item_id}`, `GET /v2/media/library/{item_id}/thumb`), `POST /v2/media/youtube`, `POST /v2/media/play`, `PATCH /v2/media/projection`, `POST /v2/media/stop`, `GET /v2/media/player/audio`, `/v2/audio/*`

---

## 2. WebSocket (`/v2/ws?deviceId=...&owner=...`)

### Text Frames: JSON-RPC 2.0
Supported methods:
- Session control: `ping`, `subscribe` (`{ "preview": true, "events": true }`)
- Unified control (`ControlRequest`): `scene.get`, `device.list`, `device.setBrightness`, `device.identify`, `layer.upsert`, `layer.patch`, `layer.remove`, `layer.clear`, `cue.run`, `cue.cancel`, `fx.trigger`, `agent.setState`, `agent.express`, `agent.blink`, `agent.notify`, `shader.run`, `canvas.draw`, `signal.set`, `signal.get`, `catalog.get`.
- Server events pushed when `events: true`: `{ "jsonrpc": "2.0", "method": "event", "params": { "event": "sceneChanged"|"layerExpired"|"cueCompleted"|"telemetryUpdated"|"deviceInput", ... } }`.

When a WebSocket disconnects, all layers owned by that session's `owner` with `lease.onDisconnect = "remove"` are automatically cleaned up.

### Binary Frames: `GB2B` Framing (both `/v2/ws` and UDP Ingest port `49160`)
All `GB2B` packets start with 5 bytes: `[0x47, 0x42, 0x32, 0x42, msgType]`.

| `msgType` | Direction | Payload Layout |
| :--- | :--- | :--- |
| `0x01` `STREAM_EQUIRECT` | Client -> Runtime | `subfmt: u8` (`0`=RGB888, `1`=RGB565, `2`=JPEG), `w: u16 LE`, `h: u16 LE`, `ch_len: u8`, `channel[ch_len]`, raw/encoded pixels |
| `0x02` `STREAM_LEDS` | Client -> Runtime | `subfmt: u8` (`0`=RGB888, `1`=RGB565), `led_count: u16 LE`, `ch_len: u8`, `channel[ch_len]`, LED bytes |
| `0x03` `AUDIO_PCM` | Client -> Runtime | Mono 48 kHz `f32` LE samples |
| `0x04` `SIGNAL_BATCH` | Client -> Runtime | `count: u16 LE`, repeated `(name_len: u8, name[name_len], val: f32 LE)` |
| `0x81` `PREVIEW_FRAME` | Runtime -> Client | `seq: u32 LE`, `led_count: u16 LE`, `srgb[led_count * 3]` |

---

## 3. OSC 1.0 UDP (`[ingest].osc_port`, default `9000`)

- `/glowbe/signal/<name> <f32|i32>` -> updates SignalBus key `<name>` (0.8/s decay)
- `/glowbe/brightness <f32>`
- `/glowbe/agent/state <string>`
- `/glowbe/avatar/emotion <string>`
- `/glowbe/avatar/look <yaw_deg:f32> <pitch_deg:f32>`
- `/glowbe/fx/ring <yaw_deg:f32> <pitch_deg:f32>`

---

## 4. `glowbe-ctl` CLI

Set `GLOWBE_URL` (default `http://127.0.0.1:8748`):

```bash
glowbe-ctl devices
glowbe-ctl catalog
glowbe-ctl state thinking --theme agent --palette violet
glowbe-ctl express curious --yaw 25 --pitch 10
glowbe-ctl shader aurora-borealis
glowbe-ctl snapshot out.png --view front
glowbe-ctl mcp   # stdio JSON-RPC bridge to GLOWBE_URL/mcp
```
