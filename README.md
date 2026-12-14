# Exact3 VR

An experimental OpenXR host for Exact3 games on standalone Quest 3 and Windows x64. Cargo fetches [unmodified Exact3](https://github.com/expo/exact3/commit/65e0cc272420189d30f6f42ffbd6b6b02f8ab905) directly. You can build this workspace without a sibling engine checkout or a game repository.

The [tracking room](crates/host/examples/tracking) feeds head and controller samples through an Exact3 simulation and renders two views of the same tick. The pictures below are Windows Vulkan readbacks with synthetic poses.

| Left eye | Right eye |
| --- | --- |
| ![Left view of the tracking room](docs/tracking-0.png) | ![Right view of the tracking room](docs/tracking-1.png) |

## Start without a headset

Install Rust via rustup, the platform C++ build tools and Bun. [rust-toolchain.toml](rust-toolchain.toml) selects the compiler and Android target. Run from this checkout.

```sh
bun tools/check.mjs
```

This runs formatting, Clippy, Rust and Bun tests, builds a separate consumer and compares its default dependency graph with Exact3 core alone. No device is opened. For the input library alone, run `cargo test --locked -j4 -p exact-game-xr`.

On Windows with a Vulkan driver, install SPIRV-Tools v2025.1 and point `SPIRV_VAL` to its `spirv-val.exe` or put it on PATH.

```powershell
bun tools/tracking.mjs --offscreen
```

The example checks disparity, the response to a head translation and the trigger highlight. It writes both poses under `target/debug/examples`. For validation, set `EXACT_VK_VALIDATE=1` and ensure the x64 Khronos validation layer is discoverable. Use `VK_LAYER_PATH` for a local layer directory.

## Start a game

[Hello VR](examples/hello-vr) is a separate Cargo workspace with its own lockfile. The default build uses Exact3 core. On Windows, `bun tools/hello.mjs` builds its optional VR path and stages a checksum-verified loader. With an active OpenXR runtime and the headset on, add `--run` for 180 stereo pairs showing L and R. The marker test needs no shader toolchain.

To use the host in another workspace, clone this repository alongside your game and add the dependency below. For a Git dependency, replace the path with `git = "https://github.com/diegoag64/exact3-vr.git"` and a `rev` matching the VR commit you tested. Use the same Exact3 Git URL and revision as this workspace for shared Rust types.

```toml
[features]
vr = ["dep:host"]

[dependencies]
host = { package = "exact-game-quest-vulkan", path = "../exact3-vr/crates/host", optional = true }
exact-game-core = { git = "https://github.com/expo/exact3.git", rev = "65e0cc272420189d30f6f42ffbd6b6b02f8ab905" }
```

- [Input](crates/xr) works on its own. Register `exact_game_xr::list()`, insert an `XrInput` resource, queue each sample, then call `XrFrame::read` in the tick. See the [room simulation](crates/host/examples/tracking/room.rs).
- [The host](crates/host) re-exports `input` and `gpu`. Open the headset through the [Windows loader](crates/host/src/windows.rs) or [Android entry point](crates/host/examples/vk_quest.rs). Keep Android JNI arguments and the session on the activity's render thread.
- `Headset::run_stereo` supplies one predicted pair at a time. Return two Exact GPU frames in left/right order, each presenting a shared texture. Return `None` to request exit. Use `run_with_focus` to handle focus changes between rendered frames. Coordinates use metres, +Y up and −Z forward.

## Try the tracking room on hardware

Windows users with an active OpenXR runtime can run `bun tools/tracking.mjs --tracking`. On Quest, set `ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME` and `SPIRV_VAL`. Install Android SDK platform 34 or newer, build tools, an arm64 NDK and a JDK. The launcher uses the standard local Android debug keystore at `~/.android/debug.keystore`.

```sh
bun tools/tracking.mjs --quest
```

This builds a signed development APK under `target/quest-vulkan`. To install and launch, connect the Quest in Home, put it on and add `--run`. During the 20-second check, lean and press both triggers. Look for a stable room and green rays. A successful launch alone cannot verify tracking.

For unattended hardware checks use the [scripted procedure](docs/qualification.md). Never wear the headset during scripted motion.

## Scope

The host uses upstream runtime-directed creation and borrowed presentation for two independent eyes. Multiview, direct MSAA resolve, compositor crops, the desktop GL simulator and game-specific rendering stay in the [experimental fork](https://github.com/diegoag64/exact3/tree/quest-controls). See the [dependency audit](docs/integration.md) and [upstream discussion](https://github.com/expo/exact3/issues/930). This repository is independently maintained.

[MIT license](LICENSE). The extracted code retains the original Exact3 copyright notice.
