# Architecture

The game is a headless Rust core that owns the rules and the model, with a Rust renderer that only draws. The
scheduler is the one place that decides when the GPU serves the model and when it serves frames.

```
Renderer (own, on wgpu; Metal first)   tabletop mode · dialogue mode · UI
        │ commands ▼        ▲ events
rp-core        rules, seeded dice, state (the only authority)
story director picks authored beats (not started)
rp-infer       one step-at-a-time model interface
rp-sched       memory budget · frame planner
        ▼
One GPU device, one unified memory budget: model decode steps between frames
```

## Planned building blocks

| Part | Crate | Notes |
| --- | --- | --- |
| Window, input | winit, gilrs | |
| GPU | wgpu; objc2-metal for Mac hot paths | wgpu exposes its Metal device to our own Metal code |
| Math | glam | |
| World data | bevy_ecs alone | As Tiny Glade did; not Bevy's renderer |
| Assets | gltf, ktx2 | Blender as the level editor |
| Text and UI | cosmic-text, glyphon, egui (dev tools) | |
| Audio | kira | |
| Data and saves | serde, RON | |
| Inference | candle on Metal (target); llama.cpp via llama-cpp-2 (reference) | llama.cpp is the one expected C++ part, kept until candle matches its speed |
| Profiling | puffin, wgpu timestamp queries | |

## Next experiments

1. Inference benchmark on an M-series Mac: candle versus llama.cpp, same small model, tokens per second and memory.
2. Renderer spike: one lit tabletop scene with a few glTF characters, a frame graph and render-on-change.
3. Contention benchmark: model speed alone, then with the spike at 60 fps, 30 fps and render-on-change. The results
   replace the defaults in `rp_sched::Policy`.

