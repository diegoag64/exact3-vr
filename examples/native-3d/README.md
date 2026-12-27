# Lit stereo from Exact3

Install Vulkan validation layers and put SPIRV-Tools v2025.1 on PATH (or set
`SPIRV_VAL`). On Windows, run `bun tools/native.mjs` from the SDK root.
The launcher specializes the stock Solids shader for the native stage’s single sun,
omitting the unused fill light, ambient light and fog. It bakes that shader
and two post variants offline, checks the SPIR-V and pins the manifest digest
before building the example.
The app registers that bundle. It never compiles shaders.

The probe renders the same marker from two eyes at three sizes and both
ends of the scripted lateral motion (frames 45 and 135). The first
pair uses the 640 × 480 reference frusta. The remaining fixtures use recorded
Quest 3 and VirtualDesktopXR angles with 1680 × 1760 and 2112 × 2304 outputs.
These are Windows Vulkan readbacks before presentation, saved in
`target/native`. The projected marker must agree to within one output pixel.

| Quest geometry, left | Quest geometry, right |
| --- | --- |
| ![Left](../../docs/native-quest-0.png) | ![Right](../../docs/native-quest-1.png) |

The shifted perspective lens uses a texture shaped to the angular spans of
each eye. The host maps the entire texture onto that eye's swapchain image.
For the recorded Quest geometry the intermediate is 1629 × 1760. This
preserves the projection without cropping or changing the runtime FOV.

Use one `exact_vr_native::Scene` per device. Submit both frames in order.
The scene has a presentation-only world for Exact3 views and lit solids.
The caller owns the game simulation and supplies both eyes and model poses.
This first adapter supports opaque cuboids, a sun and the built-in lit post
pass. The fullscreen shader uses vertex_index so we omit its unused vertex
attribute. For OpenXR the post shader writes linear values into an sRGB
attachment. Hardware encodes on store and decodes on sampling for the
final presentation draw. The probe reads both shared eye textures and
compares a 128-step dark ramp against desktop output. It requires at least
32 distinct red values per eye and agreement within two codes per step. The offline baker rejects an
unexpected colour conversion in the pinned shader.

The reference timing covers 60 pairs after five warmups, including the drain
but excluding readback and PNG writing. Validation stays on. These timings
describe desktop development builds only.

## Automated OpenXR

Use `bun tools/native.mjs quest-check` with `EXACT_XR_VALIDATION_LAYER`
set to the Android arm64 Vulkan validation library. Use `pcvr-check` to
stage a Windows executable with the pinned loader, or `quest-bench` to
build without the validation layer. These commands only build by default.

For a live check follow the [unworn procedure](../../README.md), set
`ANDROID_SERIAL`, leave the headset off and stationary throughout, and
append `--unworn`. Start in Home for standalone runs or connect Virtual
Desktop for PC. These isolated probes move the camera independently of the
wearer. The launcher restores wear detection and Guardian after each run.

Each run uses the actual eye sizes and fields of view and moves a synthetic
64 mm eye pair through 1,080 focused frames. After 180 warmups, the app
times CPU frame construction for the next 900 pairs, excluding submission.
The unvalidated Quest benchmark also reports steady VrApi App, stale
frames, tears and minimum FPS at the targeted rate. This small scene measures the
renderer path. Use representative content before drawing conclusions about
a game's budget. The check verifies submission and validation. The separate
Windows readbacks above verify the marker position.

## Optional GPU timings

Set `EXACT_NATIVE_GPU_TIMINGS=1` for one invocation of the native launcher.
The setting travels with the build. Leave it unset or use `0` for ordinary
runs. On Windows, try the offscreen room without a headset.

```powershell
$env:EXACT_NATIVE_GPU_TIMINGS = "1"
try { bun tools/native.mjs offscreen }
finally { Remove-Item Env:EXACT_NATIVE_GPU_TIMINGS }
```

Run `bun tools/native.mjs offscreen-counter` with the same setting to time the
DONE counter at 800 × 500 per eye and 4× MSAA. This separate Windows probe
uses the capture cameras, checks the shadow, scene and tone-map passes in
both eyes when profiling, and skips PNG readback. Both offscreen modes use
five warmups and 60 measured stereo pairs with validation enabled.

The same setting works with the scripted Quest and PC VR modes below,
including `quest-counter-bench`. Follow the [hardware procedure](../../docs/qualification.md)
before any live run. The Vulkan device must grant timestamp queries for
an instrumented build. An unsupported device can still run the ordinary build.

Each `NATIVE_GPU` line reports one eye and pass. The headset report groups
them under `gpuPasses.left` and `gpuPasses.right`. Compare the median and
p95 in nanoseconds for the same pass at matched settings. The counter adds
`sun.0` before `post.scene` and the tone map (`post_fragment_6`). Both scenes
skip the empty encoded overlay. The counter now instances a common box mesh
for its tiles, sign and other blocks. Refresh baselines for both workloads.

The same warmup and measured pairs as the CPU benchmark apply. Only usable
timestamps enter percentiles. A reply without a duration counts as unavailable.
An outstanding sample after the final drain counts as missing. A pass with
no usable samples fails the probe. Intervals can overlap and exclude the
final draw to the borrowed image and compositor time. Use uninstrumented
runs for display cadence and end-to-end comparisons.

## Rate policy

The native and Studio compatibility checks follow the active runtime by
default. They report the display rates OpenXR supplies and count focused
pairs by predicted cadence. Predictions can span multiple refreshes.
Without the display extension the report uses predicted cadence as a
fallback and leaves the display list empty.

Set `EXACT_XR_TEST_HZ` to a positive whole number for one invocation to
request and verify a specific rate. A mismatch or incomplete frame
accounting fails the check. The native Quest benchmark defaults to a
90 Hz target and also verifies the steady VrApi display rate. Compare
performance only at matching settings. The test variable has no effect
on normal play.

Example for a targeted run from PowerShell after the unworn preflight

```powershell
$env:EXACT_XR_TEST_HZ = "72"
try { bun tools/native.mjs quest-check --unworn }
finally { Remove-Item Env:EXACT_XR_TEST_HZ }
```

## Prep counter

`bun tools/native.mjs` also captures both eyes before and after a scripted
press at 4× MSAA. A held press crossing onto the sign must leave it on PREP.
Releasing and pressing on the sign changes it to DONE. The test checks
the colour transition in each readback. This uses in-scene geometry and a
scripted aim pose. It does not test a compositor layer or physical tracking.

After the [unworn preflight](../../docs/qualification.md), use
`bun tools/native.mjs quest-counter --unworn` for Vulkan validation and
`bun tools/native.mjs quest-counter-bench --unworn` for timing without
validation. Both require the panel transition and default to 2× MSAA. The result
uses the sample count verified on the first pair of scene passes. Older
logs that recorded only the requested count cannot qualify a run. Set
`EXACT_COUNTER_MSAA=1` for a matched single-sample control. The report
separates the requested display rate from the lowest observed application
FPS. A completed capture with `meetsFpsTarget` false misses the budget. The
counter uses seven rigid models, tiled geometry, shadows and a moving
camera. Compare timings only within the same workload. The original
`quest-bench` and ten-minute `quest-soak` keep the four-solid room.

## Rigid models

The offscreen check renders an original textured glTF tin at 1× and
4× MSAA. The first stereo pair must bind the requested sample count for
scene colour and depth. Multisampled scenes resolve into a single-sample
texture before tone mapping. The probe checks for partial coverage at
the top edge of the rail only in the 4× images. Both eyes must show the red label, holes in the cutout rail,
the label behind a blue pane and a cast shadow. Inspect the PNG pairs in
`target/native/materials-*.png`. Run `bun crates/native/fixtures/generate.mjs`
to regenerate the source model and textures. The example build script
uses the Exact3 asset baker on the build machine.

Pass the catalogue, records and group names to `Scene::with_assets`.
The call loads all requested groups up front and enables one 512² sun
cascade out to six metres. Use `Scene::place` to replace the rigid snapshot
for both eyes. Missing records fail setup and an unknown model leaves the
last placement intact. The bundled manifest covers the example's rigid
materials. Bake representative inputs when introducing new shader variants.
For Solids with effects or diffuse bounce, `shader_source` preserves the full
lighting shader. Include that variant in your custom bundle.
Request the device's two-sample capability before using 2×.
