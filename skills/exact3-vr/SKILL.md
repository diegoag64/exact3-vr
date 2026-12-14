---
name: exact3-vr
description: Build, simulate, replay and qualify Exact3 games with the external exact3-vr OpenXR host on Quest 3 and Windows. Use for VR setup, hardware handoff, performance and upstream compatibility.
---

# Exact3 VR

Start at the repository root. Read AGENTS.md and the local VR guide. Prefer
the external host on unmodified Exact3. A consumer may pin both repositories
in a separate Cargo workspace. Keep those revisions aligned with its shader
baker. Leave legacy renderer checkouts alone unless comparing them explicitly.
Use development builds unless a release was requested.

## Local first

- Run `bun tools/vr.mjs help` to discover the commands provided by the current
  repository. Run `doctor desktop`, `doctor pcvr` or `doctor quest` with that
  same prefix. Diagnose missing tools before starting a device session.
- Use `bun tools/vr.mjs check` for automated local coverage. The Windows
  checks run Vulkan without an OpenXR runtime. Prefer queued XR edges,
  scripted poses, rendered pixels and checked replay to a manual round.
- For new interactions prove one action and cancellation before extending
  the scene. Keep poses in metres, +Y up and forward along -Z. Exercise
  tracking loss, release and focus transitions. Compare both eyes when
  placement or occlusion changes. Show labeled captures on visual PRs.
- Use `bun tools/vr.mjs sim` for interactive inspection or append
  `--script FILE --record NEW.xrt --save NEW.png`. Replay with
  `--replay NEW.xrt --save OTHER.png`. Verify state and pixels against
  the same build. Keep raw motion private. Record real poses only with
  explicit consent. Never publish device IDs, traces, keys or local logs.
- In the package, the Workshop starter demonstrates a full interaction.
  Use `bun tools/vr.mjs compat SHA` for an isolated upstream trial. Update
  supported pins only after checking the consumer and publishing the host
  revision. Keep application assets, actions, baselines and assertions out
  of generic host commands.

## Unattended hardware

Read docs/qualification.md in exact3-vr or the consumer's device procedure.
A build alone does not verify a live session. Automate all repeatable
hardware checks using the isolated consumer probe. Never launch a scripted
APK directly. Keep the normal tracked application separate.

1. Confirm the user has the Quest stationary and unworn for the batch
   through cleanup. Require Quest Home for standalone tests. For Windows
   OpenXR use Virtual Desktop with USB connected. Stop for an active game.
2. Set ANDROID_SERIAL to one device. Run `bun tools/vr.mjs handoff SERIAL check`.
   Use `quest-check --unworn` with the arm64 validation library. Use
   `pcvr-check --unworn` only with the desktop runtime connected. Never
   change the proximity or Guardian settings by hand to bypass a refusal.
3. The driver journals the original Guardian state and serial under the
   build target's qualification directory. It restores Guardian, releases
   virtual proximity with com.oculus.vrpowermanager.automation_disable and
   verifies the physical detector. Forced FAR disables wear detection.
4. After interruption use the same device and the exact recorded value with
   `bun tools/vr.mjs handoff SERIAL restore empty` or `restore 0`.
   Confirm no test app remains and repeat the check before clearing a
   recovery journal. Never hand back a headset with an active override.
5. Report the completed checks and verified cleanup promptly. Distinguish
   validation, audio samples and haptic requests from optical comfort,
   physical tracking, perceived sound and tactile feedback.

## Measurements

Separate validation from timing. Match workload, build profile, device,
firmware, refresh rate, eye dimensions and GPU level. Report startup,
steady median and tail latency, stale and tear counters, thermal drift
and sample count. Repeat suspected regressions against a fixed reference.
Keep synchronized offscreen timings separate from live compositor data.
Use the consumer's documented baseline command. Never refresh a baseline
to hide a regression or assume a short run predicts sustained load.
