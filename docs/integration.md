# Integration and dependency audit

The starting point is [the tested revision of quest-controls](https://github.com/diegoag64/exact3/tree/65eb662901b418f0e0e4a3178b210fa4145551d5). The workspace resolves every engine crate from [expo/exact3 at db3880bb6](https://github.com/expo/exact3/commit/db3880bb637c9d71929b4e4fb7cb0152d0ed9bf7), which includes [the two Vulkan operations](https://github.com/expo/exact3/pull/1329). There is no engine patch, local engine path, or copied GPU executor.

| Fork component | Treatment in this workspace |
| --- | --- |
| `game/xr` | Input, stage transforms, panel targeting, trace format and replay tests live in [crates/xr](../crates/xr). Its normal dependencies are Exact3 core and data. The optional desktop simulator replays traces. |
| `game/math` | Use upstream quaternion fields, axis-angle construction, vector rotation and normalization. No additional math crate or extension traits. |
| `game/render-core` | [EyeCamera](../crates/host/src/camera.rs) implements the asymmetric frustum in the host. It uses the predicted eye pose, signed slopes and reversed depth. No change to the upstream camera API. |
| `game/quest` | Extracted the action bindings, haptics, capture, Android bridge, Windows loader setup and two-pass session. Platform-specific code is conditional. The input library is usable independently. |
| `gpu/vulkan` | Enable only the two optional host operations, `runtime-creation` and `borrowed-presentation`. The runtime selects the physical device. The executor owns the instance, device and queue. Each eye uses one acquired sRGB image per submission. A failed pair submits no projection. Drain before destroying swapchains. |
| GPU extensions in the fork | Multiview, direct resolve, density maps, direct crop copies, shared depth, presentation profiling, cache import and FP16 extensions are outside the package. The tracking room uses single-sample shared textures and baked FP32 shaders. |
| Audio, GL and game code | No dependency on the fork's audio controller, Android surface bridge, GL renderer, desktop simulator, art or gameplay. Games own their audio, persistence, UI and rendering policy. |

## What upstream presentation permits

The [borrowed image API](https://github.com/expo/exact3/blob/db3880bb637c9d71929b4e4fb7cb0152d0ed9bf7/gpu/vulkan/src/ffi/borrowed.rs)
accepts a frame presenting one SharedTexture. This allows an extra sRGB
atlas swapchain using the same public submission path as the eyes.
The runtime crops it through OpenXR subimages. A changed panel costs
a full-atlas draw and an additional submission.

2× MSAA is available when SAMPLE_COUNT_TWO is granted. A game can resolve
into its own single-sample shared texture before the presentation draw.
The API does not expose a borrowed render attachment, a stereo layer
range, a view mask or a fragment density map. Those are distinct from
MSAA selection. Direct multiview resolve and foveated rendering still
require executor support. Keep the fork for testing those paths.

## Reproduction

Run [the local checks](../tools/check.mjs) and [device procedure](qualification.md). The starter has its own workspace, lockfile and opt-in `vr` feature. Its default normal and build dependency tree, including enabled features, matched an Exact3 core-only manifest on Windows. Cargo can still resolve optional packages when creating a lockfile. This comparison does not measure wall time or final binary size.

For a pin update, change all upstream Git revisions in both manifests together. Refresh both lockfiles. Run the local suite, compare the four Windows readbacks and repeat the scripted hardware checks. Changing a hash expectation needs an explanation of the simulation change.

## Initial development checks

| Runtime | Focused / submitted stereo pairs | Simulation checkpoints | Vulkan validation |
| --- | ---: | ---: | --- |
| Quest 3 standalone | 1,440 / 1,441 | 8/8 | Passed through teardown |
| Windows x64 VirtualDesktopXR | 1,440 / 1,441 | 8/8 | Passed through teardown |

Both used synthetic head and hand samples with real sessions. The eight simulation hashes matched across runtimes. These runs do not establish controller accuracy, sustained performance or comfort. The Windows offscreen Vulkan run matched the fork's two-pass PNGs byte for byte at both poses. The amber target shifted left by 34 and 35 pixels. The driver test also submitted and reused the two marker textures.

## Source and license

The Rust, Java, shader and launcher sources were adapted from the MIT-licensed fork paths above, including the tracking room, projection math and headset handoff checks. The original [MIT notice](../LICENSE) is retained. The reference PNGs were rendered locally by the tracking example.

The workspace lockfile records the third-party Rust dependencies. Cargo metadata on this revision reports MIT, Apache-2.0, BSD-2-Clause, 0BSD, ISC, Zlib and Unicode-3.0 terms in the declared expressions. The Windows and Android launchers fetch Khronos OpenXR loader 1.1.63 and verify SHA-256. The loader, optional validation layer, Android tools, signing keys and compiled applications are excluded from the source repository. When redistributing a binary, review the notices for its actual linked and packaged components.
