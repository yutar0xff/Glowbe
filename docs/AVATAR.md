# Spherical Agent Avatar & AI Embodiment (`docs/AVATAR.md`)

Glowbe v2 replaces the legacy pixel-atlas Mate renderer with a continuous, parametric 3D Signed Distance Field (SDF) character system (`runtime/src/sources/avatar.rs` and `runtime/src/agent/mod.rs`).

## Visual Design & Animation Physics
- **True Spherical Tangent Projection**: Facial features are evaluated via SDFs directly on each LED's 3D unit vector on the sphere, keeping proportions uniform on both 15-panel (`icosahedron-15`, 225 LEDs) and 60-panel (`geodesic-2v-60`, 1260 LEDs) spheres.
- **Resolution-Adaptive Stroke Floor**: Eyelids, brow cuts, and crescent shapes enforce a minimum angular width derived from the active sphere's LED pitch (`angular_pitch_rad`) so delicate expressions remain crisp even on sparse spheres.
- **2nd-Order Damped Spring Physics**: Pose transitions (`eye_open`, `lid_top`, `lid_bottom`, `eye_tilt`, `brow_tilt`, `mouth_curve`, `pupil_scale`, `look_yaw`, `look_pitch`, `head_yaw`, `head_pitch`) spring smoothly with natural overshoot and Disney-style **eye-lead / head-follow**.
- **Autonomous Life**: Continuous breathing modulation, randomized blink intervals, idle micro-gaze saccades, and subtle cheek blush.
- **Voice / Viseme Synchronization**: Reads `audio.voice` and `agent.speaking` from SignalBus to animate a responsive rounded pill mouth in real time.

## 16 Parametric Emotions
`neutral`, `attentive`, `surprised`, `excited`, `happy`, `laughing`, `angry`, `sad`, `scared`, `suspicious`, `confused`, `curious`, `proud`, `shy`, `unimpressed`, `sleepy`

## 10 Palettes
`cobalt`, `obsidian`, `ember`, `mint`, `violet`, `amber`, `coral`, `void`, `mono`, `neon`

## 10 Semantic AI Agent States (`L4 Facade`)
Translates agent lifecycle phases into layered scenes & cues (`theme`: `"agent"` or `"orb"`):

| State | Behavior (Agent Theme) | Behavior (Orb Theme) |
| :--- | :--- | :--- |
| `idle` | Calm breathing neutral face + horizon gradient | Serene `ocean-calm` ambient shader |
| `listening` | Attentive wide eyes + acoustic pulse aura | Voice-reactive orb ring |
| `thinking` | Asymmetric curious/thinking pose + orbital swirl + glancing gaze | `thinking-vortex` shader |
| `working` | Focused pose + latitude progress ring | Progress + spinning shader aura |
| `speaking` | Happy expressive face with SignalBus viseme mouth | `audio-nebula` speech glow |
| `waiting` | Attentive blinking wait indicator | Gentle amber pulse |
| `success` | Proud/excited smile + emerald expanding ring pulse | Emerald flash + aurora glow |
| `warning` | Confused/suspicious look + amber ring | Amber caution ring |
| `error` | Scared/sad brow + crimson alert flash | Crimson alert pulse |
| `sleeping` | Sleepy/closed eyes + dimmed cool night aura | Deep dim night gradient |
