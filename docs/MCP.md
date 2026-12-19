# Model Context Protocol (MCP) for Glowbe v2

Glowbe exposes a native MCP server (`protocolVersion: "2025-03-26"`) over both **Streamable HTTP** (`POST /mcp`) and **stdio** (`glowbe-runtime mcp-stdio` or `glowbe-ctl mcp`).

## Connecting AI Clients

### Option A: Streamable HTTP (Recommended when runtime is already running)
URL: `http://127.0.0.1:8748/mcp`

```json
{
  "mcpServers": {
    "glowbe": {
      "url": "http://127.0.0.1:8748/mcp"
    }
  }
}
```

### Option B: Stdio Bridge (`glowbe-ctl mcp`)
Connects over stdin/stdout to a running `glowbe-runtime` via `GLOWBE_URL`:

```json
{
  "mcpServers": {
    "glowbe": {
      "command": "/path/to/glowbe-ctl",
      "args": ["mcp"],
      "env": {
        "GLOWBE_URL": "http://127.0.0.1:8748"
      }
    }
  }
}
```

Or standalone single-process stdio mode (`glowbe-runtime mcp-stdio config.toml`), which boots the headless Virtual/Device runtime directly.

---

## MCP Tools (13 Tools)

| Tool | Purpose |
| :--- | :--- |
| `glowbe_list_devices` | List physical ESP32 and virtual spheres + discovered Wire v2 devices |
| `glowbe_get_scene` | Inspect active layer stack, TTLs, and device telemetry |
| `glowbe_set_agent_state` | Set semantic AI state (`idle`, `listening`, `thinking`, `working`, `speaking`, `waiting`, `success`, `warning`, `error`, `sleeping`) with `agent` or `orb` theme |
| `glowbe_express` | Set Agent avatar emotion (16 emotions), palette (10 palettes), and gaze direction |
| `glowbe_look_at` | Orient avatar gaze toward `(yawDeg, pitchDeg)` |
| `glowbe_notify` | Show transient notification overlay (`info`, `success`, `warning`, `error`) |
| `glowbe_run_shader` | Compile and run custom Spherical Shader DSL code or a built-in preset |
| `glowbe_draw_canvas` | Render declarative spherical vector/SDF primitives (`dot`, `ring`, `polyline`, `fillBand`, `progressRing`, `gradientCap`) |
| `glowbe_upsert_layer` | Insert or update any layer with Z-order, blend mode, lease TTL, and SignalBus bindings |
| `glowbe_remove_layer` | Remove a layer with optional fade-out |
| `glowbe_run_cue` | Schedule a timed multi-step cue timeline |
| `glowbe_set_signals` | Inject real-time SignalBus values (with optional decay rate) |
| `glowbe_get_snapshot` | Render and return an `image/png` (`front` 3D sphere or `equirect` unwrap) so the AI can visually inspect what it created |

## MCP Resources

- `glowbe://devices` (`application/json`)
- `glowbe://catalog` (`application/json`)
- `glowbe://devices/{id}/scene` (`application/json`)
- `glowbe://devices/{id}/snapshot` (`image/png`)
