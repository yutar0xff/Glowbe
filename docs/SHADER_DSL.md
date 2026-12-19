# Spherical Shader DSL (`L2 Code-as-Light`)

Glowbe embeds a pure-Rust, sandboxed bytecode compiler and stack VM (`runtime/src/sources/shader.rs`) so AI agents and live coders can write seamless 3D spherical shaders with zero runtime unsafe code or native compiler dependencies.

## Safety & Execution Limits
- Maximum source size: `16 KiB` (`16384` bytes)
- Maximum local bindings: `48`
- Maximum bytecode instructions: `2048`
- Stack capacity: `64`
- Zero loops/unbounded recursion (branch-free math + `?:` ternary operator) -> guaranteed bounded execution (<0.5 ms for 1260 LEDs).
- Output value: must evaluate to `vec3` (linear RGB) or `vec4` (`rgb`, `alpha`).

## Language Syntax
- Declarations: `let name = expr;`
- Final expression or explicit `return expr;`
- Comments: `// line comment`
- Types: `float`, `vec2`, `vec3`, `vec4`
- Swizzling: `.x`, `.xy`, `.rgb`, `.bgr`, etc.
- Conditionals: `cond ? a : b` with `<`, `<=`, `>`, `>=`, `==`, `!=`, `&&`, `||`, `!`

## Built-in Uniforms

| Name | Type | Description |
| :--- | :--- | :--- |
| `pi`, `tau` | `float` | $\pi$ and $2\pi$ |
| `t`, `time` | `float` | Elapsed seconds since layer creation |
| `dir` | `vec3` | Unit sphere surface direction `(x, y, z)` (`y` = up) |
| `x`, `y`, `z` | `float` | Components of `dir` |
| `uv` | `vec2` | Equirectangular `(u, v)` in `[0, 1]` |
| `u`, `v` | `float` | Azimuthal `u` and vertical `v` |
| `az`, `el`, `pitch` | `float` | Azimuth (rad) and elevation (rad) |
| `rms`, `low` / `bass`, `mid`, `high`, `onset` | `float` | Audio analysis signals `[0, 1+]` |
| `speech` | `float` | Voice/viseme energy signal |
| `p0` .. `p7` | `float` | Custom numeric parameters passed in `params[8]` |

## Built-in Functions
- Constructors: `vec2(f)`, `vec2(x, y)`, `vec3(f)`, `vec3(r, g, b)`, `vec4(f)`, `vec4(r, g, b, a)`
- Color: `hsv(h, s, v)` -> returns linear `vec3`
- Scalar/Vector Math: `sin`, `cos`, `tan`, `asin`, `acos`, `atan2`, `abs`, `sign`, `floor`, `ceil`, `fract`, `exp`, `log`, `sqrt`, `pow`, `min`, `max`, `step`, `clamp`, `mix`, `smoothstep`
- 3D Vector Math: `length`, `normalize`, `dot`, `cross`, `distance`
- 3D Spherical Noise: `noise3(vec3)`, `fbm3(vec3)` (seamlessly wraps across the full sphere with no UV pole pinch or meridian seam)

## Built-in Presets (`codeOrPreset`)
- `aurora-borealis`: Flowing polar ribbons with 3D turbulence
- `solar-plasma`: Convective star surface with magnetic flares
- `ocean-calm`: Meditative deep-sea bioluminescent currents
- `thinking-vortex`: Swirling orbital bands for AI reasoning states
- `earth-daynight`: Procedural rotating planet with continents, clouds, and city lights
- `audio-nebula`: Audio-reactive cosmic nebula
