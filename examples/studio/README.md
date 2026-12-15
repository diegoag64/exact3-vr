# Studio

A small throwing game using Exact3 lit solids and the external OpenXR host.
Grab the striped cube with squeeze. Lift it, move toward the square target
and release while moving. A hit turns the target green. Aim at RESET and
press the trigger to return the cube. Both hands work.

![Studio in the Windows simulator](../../docs/studio.png)

## Run it

From a published SDK checkout, run `bun tools/vr.mjs new ../my_lane --native`.
In the generated directory use `bun tools/vr.mjs check` for the simulator
script, recording, replay and image comparison on Windows. Use
`bun tools/vr.mjs sim` for interactive controls, `pcvr` for tracked Windows
play and `quest` to build a tracked Android APK. Within the SDK itself
use `bun tools/studio.mjs check` or substitute the desired mode.

Use the [setup and unworn procedure](../../README.md) for automated Quest
or Windows OpenXR tests. Set `ANDROID_SERIAL` and use a USB-connected
Quest 3, off your head and stationary throughout. Use `quest-check --unworn`
in Home with the Android validation library set, or `pcvr-check --unworn`
while connected to Virtual Desktop. Without the flag both commands only
build and stage. The automated scene generates controller input, checks
the landing, simulation digest and three feedback requests, verifies
nonzero audio samples, and reports p95 CPU update and frame construction
time after 30 warmup pairs. That timing excludes submission and GPU work.
Physical vibration, audibility and visual comfort still require a person.

Compatibility checks use the active runtime rate. The report lists display
rates when available and counts focused pairs by predicted cadence. Set
`EXACT_XR_TEST_HZ` to a whole number for a targeted check. It requests that
rate and fails on a mismatch, using predicted cadence if the runtime cannot
report its display refresh. The script clock stays fixed for reproducibility.
Normal play ignores the test variable and keeps its best-effort 90 Hz
preference on Quest.

## Change the game

- Edit `src/game.rs` for the fixed 120 Hz simulation, grip offset, capped
  throw, target and panel. The landing test uses the tabletop height
  across the play area. RESET also recovers a cube thrown out of reach.
- Edit `src/scene.rs` for the lit materials and room. Each pair uses a
  single snapshot of the game. The SDK builds the native geometry and
  post shaders offline.
- Update `play.xr` and the scripted input together when changing rules.
  The desktop script includes a focus interruption. The device script
  checks the goal before the reset so a missed throw cannot pass by
  reaching the same final state.
