# Exact3 VR

An experimental [OpenXR host](crates/host) and [input library](crates/xr) for [Exact3](https://github.com/expo/exact) games. Cargo fetches the [pinned engine](Cargo.toml) directly. You can run the examples without a separate engine or game checkout.

## Headset support

| Platform | Status | What’s been verified |
| --- | --- | --- |
| Quest 3 · standalone | Supported | The Android host runs Vulkan apps directly on the headset. [On-device checks](https://github.com/diegoag64/exact3-vr/pull/18) verified stereo rendering and frame submission in the native 3D example. |
| Steam Frame · Windows PC VR | Supported via SteamVR | [Workshop playtests](https://github.com/diegoag64/exact3-vr/pull/27) confirmed native controller bindings, grabbing, release, reset, audio and haptics. The latest light-press thresholds have automated coverage only. |
| Steam Frame · standalone | Unsupported | Frame currently requires a Windows PC running SteamVR. |

## Try Workshop

Install Rust via rustup, platform C++ build tools and Bun. Windows and Quest builds also need SPIRV-Tools v2025.1. Put `spirv-val` on your PATH or set `SPIRV_VAL` to its location. The macOS simulator needs Xcode's Metal toolchain instead. Run these commands from the repository root.

| Target | Check setup | Run or build |
| --- | --- | --- |
| Windows x64 with Vulkan, no headset | `bun tools/vr.mjs doctor desktop` | `bun tools/vr.mjs sim` opens the simulator |
| macOS with Metal, no headset | `bun tools/vr.mjs doctor desktop` | `bun tools/vr.mjs sim` opens the simulator |
| Quest 3 with the [Android toolchain](docs/sdk-guide.md#local-commands), from Windows or macOS | `bun tools/vr.mjs doctor quest` | `bun tools/vr.mjs quest` builds `target/quest-vulkan/game.apk` without installing it |
| [Steam Frame](examples/workshop/README.md#steam-frame-on-windows) connected to SteamVR | `bun tools/vr.mjs doctor pcvr` | `bun tools/vr.mjs pcvr` launches Workshop through the active OpenXR runtime |

In [Workshop](examples/workshop), grab the striped cube, release it over a pad and aim at **RESET**. For Steam Frame, make SteamVR the active OpenXR runtime. The scripted `pcvr-check` targets Quest with Virtual Desktop.

Run `bun tools/vr.mjs check` for local tests and simulator replay. On macOS that covers Workshop. Windows also checks the tracking room, Studio and native rendering. Quest APKs built on a Mac have not yet been playtested on a headset. Read the [hardware testing guide](docs/qualification.md) before scripted runs. Keep the headset off throughout scripted motion.

## Start a game

Run `bun tools/vr.mjs new ../my_room` from a published checkout for a [Workshop](examples/workshop) project. Add `--native` for [Studio](examples/studio), which uses lit Exact3 solids. For an existing game, follow the [host integration guide](docs/sdk-guide.md#start-a-game).

[SDK guide](docs/sdk-guide.md) · [Project configuration](docs/projects.md) · [Simulator controls](docs/sdk-guide.md#desktop-simulator) · [Compatibility](docs/versions.md) · [MIT license](LICENSE)
