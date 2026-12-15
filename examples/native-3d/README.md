# Two lit Exact3 views

On Windows, install the Vulkan validation layers and put SPIRV-Tools v2025.1
on PATH (or set `SPIRV_VAL`). From the SDK root run

```sh
cargo run --locked -j4 -p vr-native-3d
```

The probe advances one simulation tick for a pair of 640 × 480 views.
Both use the engine's Solids, lit materials, sun and post processing.
The view callback uses an anchor to distinguish the right eye. The eye poses
and fields of view are fixed fixtures. Each native projection must match
the SDK's OpenXR camera matrix. The orange marker must land within a pixel
of its predicted centre in both readbacks.

| Left | Right |
| --- | --- |
| ![Left eye](../../docs/native-left.png) | ![Right eye](../../docs/native-right.png) |

The first pair supplies the shader source and vertex layouts for baking.
The probe removes the fullscreen pass's unused vertex attribute before
baking and submission. Only validated SPIR-V is registered with Vulkan.
The device closes with a check for validation messages. Captures go to
`target/native/eye-0.png` and `target/native/eye-1.png` by default.

After five warmup pairs, the probe times 60 pairs including CPU work,
submission and waiting for both eyes. It excludes shader baking and PNG
readback. These are desktop development timings with validation enabled.
They cannot predict Quest frame time.

## Limits before a headset port

A shifted perspective lens represents asymmetric frusta when the ratio of
the tangent spans matches the viewport aspect. The adapter refuses other
ratios to avoid stretching. A live client would need a projection that
accepts independent spans or a matching subviewport. It would also need
to bake the shader set at build time and qualify the result against real
OpenXR images. This probe leaves the runtime, Workshop and game renderers
unchanged.
