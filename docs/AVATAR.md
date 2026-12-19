# Spherical Agent Avatar & AI Embodiment (`docs/AVATAR.md`)

Glowbe v2 replaces the legacy pixel-atlas Mate renderer with a continuous, parametric 3D Signed Distance Field (SDF) character system (`runtime/src/sources/avatar.rs` and `runtime/src/agent/mod.rs`).

## Visual Design & Animation Physics
- **True Spherical Tangent Projection**: Facial features are evaluated via SDFs directly on each LED's 3D unit vector on the sphere, keeping proportions uniform on both 15-panel (`icosahedron-15`, 225 LEDs) and 60-panel (`geodesic-2v-60`, 1260 LEDs) spheres.
- **Resolution-Adaptive Stroke Floor**: Eyelids, brow cuts, and crescent shapes enforce a minimum angular width derived from the active sphere's LED pitch (`angular_pitch_rad`) so delicate expressions remain crisp even on sparse spheres.
- **2nd-Order Damped Spring Physics**: Pose transitions (`eye_open`, `lid_top`, `lid_bottom`, `eye_tilt`, `brow_tilt`, `mouth_curve`, `pupil_scale`, `look_yaw`, `look_pitch`, `head_yaw`, `head_pitch`) spring smoothly with natural overshoot and Disney-style **eye-lead / head-follow**.
- **Autonomous Life**: Continuous breathing modulation, randomized blink intervals, idle micro-gaze saccades, and subtle cheek blush.
- **Voice / Viseme Synchronization**: Reads `audio.voice` and `agent.speaking` from SignalBus to animate a responsive rounded pill mouth in real time.

## 15 Parametric Emotions
`neutral`, `surprised`, `excited`, `happy`, `laughing`, `love`, `angry`, `sad`, `scared`, `suspicious`, `confused`, `proud`, `shy`, `unimpressed`, `sleepy`

## 10 Palettes
`cobalt`, `obsidian`, `ember`, `mint`, `violet`, `amber`, `coral`, `void`, `mono`, `neon`

## 10 Semantic AI Agent States (`L4 Facade`)
Translates agent lifecycle phases into layered scenes & cues (`theme`: `"agent"` or `"orb"`):

| State | Behavior (Agent Theme) | Behavior (Orb Theme) |
| :--- | :--- | :--- |
| `idle` | Calm breathing `neutral` face (`cobalt`) + subtle aura | Serene `ocean-calm` ambient shader |
| `listening` | `neutral` face (`mint`, slight upward gaze) + periodic sonar pulse + acoustic aura | Voice-reactive orb ring |
| `thinking` | `neutral` face (`violet`) + `thinkTilt` head tilt + 360° crown halo + glancing gaze | `thinking-vortex` shader |
| `working` | `neutral` face (`cobalt`, slight downward gaze) + latitude progress ring / crown halo | Progress + spinning shader aura |
| `speaking` | `happy` expressive face (`cobalt`) with SignalBus viseme mouth | `audio-nebula` speech glow |
| `waiting` | `neutral` face (`amber`) + calm blinking wait crown halo | Gentle amber pulse |
| `success` | `excited` smile (`mint`) + `victoryOrbit` + emerald expanding ring pulse | Emerald flash + aurora glow |
| `warning` | `suspicious` look (`amber`) + amber ring | Amber caution ring |
| `error` | `scared` expression (`ember`) + `glitchJump` + crimson alert flash | Crimson alert pulse |
| `sleeping` | `sleepy` closed eyes (`obsidian`) + dimmed cool night aura | Deep dim night gradient |
