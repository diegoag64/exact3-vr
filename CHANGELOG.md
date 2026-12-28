# Changelog

## 0.2.0 candidate (unreleased)

- Add `Headset::run_each_eye` and `Scene::each_frame` to submit the left eye while the right is still being built. The other run methods and `Scene::frames` behave as before.
- Redeclare only the placed models that changed since the last pair. An object that comes or goes no longer disturbs the ones after it.
- Add `Scene::place_ahead` to prepare the models of a coming scene a few at a time, so that changing to it costs no long frame.
- Resolve SDK tags to commits for project creation and paired upgrades.
- Share grip, socket selection, ray hits and throw decisions across projects.
- Add Studio as an optional native starter with desktop replay and scripted OpenXR checks.
- Map asymmetric eye views to Exact3 cameras, preserve dark sRGB detail and bake rigid model, texture, shadow and MSAA pipelines.
- Verify the actual stereo attachments and resolve before reporting counter MSAA. Earlier measurements only recorded the request.
- Reject focus interruptions across skipped frames during the Quest soak. Capture Windows Vulkan caller offsets on validation failures.

- Update the paired Exact3 revision to 31469b32. The compatibility check now
  exercises native stereo and Studio. The local matrix generates and verifies
  both Workshop and Studio in addition to the supplied game.

## 0.1.0 · experimental release

- Launch OpenXR games on Quest 3 and Windows x64 with the external host and stock Exact3.
- Generate a standalone project, configure its own shaders and checks, and compare recorded input with a Windows Vulkan replay.
- Package separate scripted probes and verify headset cleanup after local runs.
- Update the pinned SDK and engine together. Check compatibility across the SDK, a new starter and a separate game.

This is the first versioned integration line. It uses Git revisions. No crates or binaries are published by the local tools. See the [compatibility and migration guide](docs/versions.md).
