# Changelog

## 0.1.0 · experimental release candidate

- Launch OpenXR games on Quest 3 and Windows x64 with the external host and stock Exact3.
- Generate a standalone project, configure its own shaders and checks, and compare recorded input with a Windows Vulkan replay.
- Package separate scripted probes and verify headset cleanup after local runs.
- Update the pinned SDK and engine together. Check compatibility across the SDK, a new starter and a separate game.

This is the first versioned integration line. It uses Git revisions. No crates or binaries are published by the local tools. See the [compatibility and migration guide](docs/versions.md).
