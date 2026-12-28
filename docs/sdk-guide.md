# Exact3 VR SDK guide

[Headset support and quick start](../README.md) · [Commands](#local-commands) · [Integration](#start-a-game) · [Simulator](#windows-desktop-simulator) · [Panels](#optional-compositor-panels)

An experimental OpenXR host for Exact3 games on Android and Windows x64. Cargo fetches [unmodified Exact3](https://github.com/expo/exact/commit/57be57dc457e86e8377b54c0c91fc05c7f6401c1) directly. You can build this workspace without a sibling engine checkout or a game repository.

The [tracking room](../crates/host/examples/tracking) feeds head and controller samples through an Exact3 simulation and renders two views of the same tick. The pictures below are Windows Vulkan readbacks with synthetic poses.

| Left eye | Right eye |
| --- | --- |
| ![Left view of the tracking room](./tracking-0.png) | ![Right view of the tracking room](./tracking-1.png) |

For an interactive game start with [Workshop](../examples/workshop). Grab a
block, carry it, and point at a physical reset sign. The starter includes
audio, haptic requests and checked simulator replay.

Choose [Studio](../examples/studio) for native lit Exact3 solids. Throw a
striped cube onto a target and reset it with a ray. Use
`bun tools/vr.mjs new ../my_lane --native` to start from this example.
Workshop remains the default.

The [compatibility matrix and migration guide](./versions.md) describe the [experimental release](../CHANGELOG.md).

The [native 3D example](../examples/native-3d) checks lit stereo views offscreen and on Quest and Windows OpenXR. Its prep counter demonstrates baked models, shadows, 2× MSAA on Quest and an interactive sign.

## Steam Frame standalone

Steam Frame can run an Android APK locally through Lepton Development.
Kitchen Rush used the same tracked ARM64 APK as Quest 3. Its playtest
confirmed stereo rendering, both runtime controller models and audio.
This evidence covers Kitchen Rush. Test other apps separately on Lepton.

Run `bun tools/vr.mjs quest` in the intended project to build its APK.
For wireless installation, follow [Valve's Lepton ADB guide](https://partner.steamgames.com/doc/steamhardware/steamframe/adb_lepton).
The separate `pcvr` command runs the game on Windows through OpenXR.

## Steam Frame directional buttons

On the Frame controller profile the left D-pad reports four independent
buttons by default on Windows and Android. Read `XrButton::DpadUp`,
`DpadDown`, `DpadLeft` and `DpadRight` on the left hand. Each has its own
press, hold and release state. The desktop simulator accepts commands such
as `left dpad_up on` and `left dpad_up off` for all four directions.

When upgrading, move left-hand shortcuts that used Primary for Down or
Secondary for the other directions to the corresponding D-pad buttons.
Remove any call to `use_frame_dpad()` from the earlier experimental branch.
Right A, right secondary actions, left View and Touch bindings are unchanged.

## Local commands

Use Rust via rustup, Bun and SPIRV-Tools v2025.1. Start in this checkout.

```sh
bun tools/vr.mjs doctor desktop
bun tools/vr.mjs check
bun tools/vr.mjs sim
```

On Windows x64, check runs the workspace suite, offscreen tracking room,
Workshop and Studio replay, and the native stereo projection checks. The simulator does not need OpenXR.
Use `doctor pcvr` before `pcvr` and `doctor quest` before `quest`. The latter
builds the tracked APK only. See [Workshop](../examples/workshop) for controls
and [qualification](./qualification.md) before any unworn run.
Use `bun tools/vr.mjs help` for all commands. The diagnostics inspect local
tools and manifests. Use the offscreen or device checks to prove the driver.

Set SPIRV_VAL to the validator, or use PATH or VULKAN_SDK. For Android set
ANDROID_HOME or ANDROID_SDK_ROOT, JAVA_HOME and optionally ANDROID_NDK_HOME.
The launcher can discover a side-by-side NDK and the Windows user SDK.
It never changes system settings. Project-only paths can go in an ignored
.env file. Keep signing and device information out of source control.

To make a separate game from a published checkout, run
`bun tools/vr.mjs new ../my_room`. Choose a new lowercase folder. The
generator refuses existing directories and copies the selected starter
source, play script, license and toolchain. It writes a standalone manifest
with immutable Git dependencies, resolves the lock and supplies a local
launcher. A game named `tracking` uses `dev.exact3vr.games.tracking`
and its probe uses `dev.exact3vr.script.consumer.game_tracking`. Neither
can replace the built-in tracking room. The folder name determines the
suffix, so keep it stable when moving the project. Inside the project
run `bun tools/vr.mjs check` or `bun tools/vr.mjs sim`. Commit the lockfile.
The project uses the published SDK's launcher and baker from Cargo's checkout.

For agents install [the external-host skill](../skills/exact3-vr/SKILL.md)
in your user skills directory. No background checks are scheduled.

## Start without a headset

Install Rust via rustup, the platform C++ build tools and Bun. [rust-toolchain.toml](../rust-toolchain.toml) selects the compiler and Android target. Run from this checkout.

```sh
bun tools/check.mjs
```

This runs formatting, Clippy, Rust and Bun tests, builds a separate consumer and compares its default dependency graph with Exact3 core alone. No device is opened. For the input library alone, run `cargo test --locked -j4 -p exact-game-xr`.

On Windows with a Vulkan driver, install SPIRV-Tools v2025.1 and point `SPIRV_VAL` to its `spirv-val.exe` or put it on PATH.

```powershell
bun tools/tracking.mjs --offscreen
```

The example checks disparity, the response to a head translation and the trigger highlight. It writes both poses under `target/debug/examples`. For validation, set `EXACT_VK_VALIDATE=1` and ensure the x64 Khronos validation layer is discoverable. Use `VK_LAYER_PATH` for a local layer directory.

Development builds of the SDK and new starters keep source line numbers
for backtraces. Set CARGO_PROFILE_DEV_DEBUG=2 for full debugger symbols.

## Check a new engine revision locally

From a Git checkout, run `bun tools/compat.mjs` to check current upstream
main, or append a full commit SHA. The command copies tracked files from
the working tree into a new target/compat-* directory, refreshes both
dependency graphs there and runs the local suite plus Windows offscreen
rendering. It prints the candidate SHA and removes the copy on success or failure.
Set EXACT_VR_KEEP_TEMP=1 before running a compatibility, matrix or replay
check to keep its temporary files for inspection. Clear the variable after
debugging. A hard interruption may leave the printed workspace behind.
It does not update your pins, publish anything or run a device test.
To adopt a tested commit, run `bun tools/vr.mjs upgrade EXACT3_SHA` from a clean SDK
checkout. Use the full lowercase SHA. Review both Cargo manifests and lockfiles,
run `bun tools/vr.mjs check` and qualify consumers and hardware separately.
If resolution or locked verification fails, the command restores the original
manifests and locks. It never commits, tags or publishes.

## Start a game

See [project configuration](./projects.md) for custom apps, shaders, replay, qualification and upgrade commands.

[Hello VR](../examples/hello-vr) is a separate Cargo workspace with its own lockfile. The default build uses Exact3 core. On Windows, `bun tools/hello.mjs` builds its optional VR path and stages a checksum-verified loader. With an active OpenXR runtime and the headset on, add `--run` for 180 stereo pairs showing L and R. The marker test needs no shader toolchain.

To use the host in another workspace, clone this repository alongside your game and add the dependency below. For a Git dependency, replace the path with `git = "https://github.com/diegoag64/exact3-vr.git"` and a `rev` matching the VR commit you tested. Use the same Exact3 Git URL and revision as this workspace for shared Rust types.

```toml
[features]
vr = ["dep:host"]

[dependencies]
host = { package = "exact-game-quest-vulkan", path = "../exact3-vr/crates/host", optional = true }
exact-game-core = { git = "https://github.com/expo/exact.git", rev = "57be57dc457e86e8377b54c0c91fc05c7f6401c1" }
```

- [Input](../crates/xr) works on its own. Register `exact_game_xr::list()`, insert an `XrInput` resource, queue each sample, then call `XrFrame::read` in the tick. See the [room simulation](../crates/host/examples/tracking/room.rs).
- [The host](../crates/host) re-exports `input` and `gpu`. Open the headset through the [Windows loader](../crates/host/src/windows.rs) or [Android entry point](../crates/host/examples/vk_quest.rs). Keep Android JNI arguments and the session on the activity's render thread.
- `Headset::run_stereo` supplies one predicted pair at a time. Return two Exact GPU frames in left/right order, each presenting a shared texture. Return `None` to request exit. Use `run_with_focus` to handle focus changes between rendered frames. Coordinates use metres, +Y up and −Z forward.

## Try the tracking room on hardware

Windows users with an active OpenXR runtime can run `bun tools/tracking.mjs --tracking`. On Quest, set `ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME` and `SPIRV_VAL`. Install Android SDK platform 34 or newer, build tools, an arm64 NDK and a JDK. The launcher uses the standard local Android debug keystore at `~/.android/debug.keystore`.

```sh
bun tools/tracking.mjs --quest
```

This builds a signed development APK under `target/quest-vulkan`. To install and launch, connect the Quest in Home, put it on and add `--run`. During the 20-second check, lean and press both triggers. Look for a stable room and green rays. A successful launch alone cannot verify tracking.

For unattended hardware checks use the [scripted procedure](./qualification.md). Never wear the headset during scripted motion.

## Scope

The host uses upstream runtime-directed creation and borrowed presentation for two independent eyes. Multiview, direct MSAA resolve, direct GPU crop copies, the desktop GL simulator and game-specific rendering stay in the [experimental fork](https://github.com/diegoag64/exact3/tree/quest-controls). See the [dependency audit](./integration.md) and [upstream discussion](https://github.com/expo/exact3/issues/930). This repository is independently maintained.

[MIT license](../LICENSE). The extracted code retains the original Exact3 copyright notice.

## Windows desktop simulator

Enable the host's optional `simulator` feature and implement
[Application](../crates/host/src/simulator/mod.rs). The game supplies an RGBA
image, scene, tick and deterministic digest. Call simulator::run with a
slice of arguments. No runtime or headset is needed.

- No arguments opens the interactive window. Select head or hands with 1/2/3.
  Use WASD and Q/E to move, right drag to turn, Z/X to roll, F/J to trigger,
  G/H to squeeze, arrow keys to walk and M for menu. B toggles guides, P pauses,
  N steps, T slows time, R recenters, F5/F9 save and restore a pose, F12 saves a PNG.
- `--script scene.xr --save view.png --record local.xrt` runs fixed 90 Hz
  updates. Commands include `right at 0.2 1.2 -0.3`, `right aim 0 1.4 -1`,
  `right trigger on`, `step 1`, `focus off`, `focus on` and `expect room`.
- `--replay local.xrt --until 120 --save replay.png` verifies the prefix
  against the same application, scene, tick and digest. Omit --until for
  the whole recording. Preserve the original build and keep motion files private.

Desktop recordings use ExactXR v2 to include guide visibility per update.
Headsets still write v1. Replay accepts both versions and defaults to hidden
guides for v1. Screenshots use the last completed update, including while
paused. Advance one step after changing a pose or toggling guides to capture
it. Use a separate .png path for --save. Existing PNGs can be refreshed.

## Optional compositor panels

Use Headset::run_with_layers for a stereo projection with OpenXR quad
underlays or overlays. The render callback can call Layers::prepare once
with a slice of PageLayer records and the full atlas size. Only cut
transparent openings into the premultiplied eye projections if it returns
true. Keep the textured scene panels on false. A runtime layer rejection
disables quads on later frames. A failed GPU submission ends the session.

Use one fixed-size, filterable sRGB TEXTURE_BINDING atlas, available by
the end of the eye submissions. Coordinates are top-left pixel rectangles.
Each crop has its own revision. Increment it when the pixels change,
including when reusing a handle. Leave a gutter around adjacent crops.
A changed crop set triggers one full-atlas presentation. Pose-only changes
reuse the released image. Draw underlays in slice order, followed by the
projection and then overlays. Nonopaque panels use straight alpha.
