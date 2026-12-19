# Workshop

An interactive starter inside the exact3-vr workspace. It needs no engine
checkout. Keep hello-vr for the smallest optional dependency example.

![Windows Vulkan simulator with the striped cube on the right pad](../../docs/workshop.png)

From the repository root with the [build prerequisites](../../README.md)
installed, run `bun tools/workshop.mjs check` on Windows x64 or macOS. This bakes
the shared box shader, grabs the cube, interrupts focus, re-grabs it,
moves it across the table, releases it and uses the reset sign. The
simulator records private input under target, checks state
on every replayed frame and compares the two final PNGs. No headset,
OpenXR runtime or audio device is needed for this check. macOS bakes the
shader for Metal and draws through Exact3's Metal executor.

Run `bun tools/workshop.mjs sim` for the interactive simulator. The room
anchors at first tracking. Select hand 3 (right), move it near the striped
cube with WASD and Q/E, and hold H to grab. The cube turns green. Move it
and release H within 18 cm of a pad to snap to its centre. Aim at RESET with right drag and press J.
The left hand uses 2, G and F. Each action plays a short tone. Real hardware
also receives a pulse request. Outside both pads the cube stays where released, with no gravity.

| Target | Command |
| --- | --- |
| Windows PCVR executable and verified loader | `bun tools/workshop.mjs pcvr-build` |
| Live Windows OpenXR | `bun tools/workshop.mjs pcvr` |
| Tracked development APK, build only | `bun tools/workshop.mjs quest` |
| Separate scripted APK, build only | `bun tools/workshop.mjs quest-check` |

### Steam Frame on Windows

Pair the Frame with the PC, start streaming and make SteamVR the active
OpenXR runtime. From the repository root run `bun tools/vr.mjs doctor pcvr`,
then `bun tools/workshop.mjs pcvr` for a tracked session. The scripted
`pcvr-check` launcher requires a Quest and Virtual Desktop.

Check the terminal for `controllers: left hand` and `controllers: right hand`.
Both should report `/interaction_profiles/valve/frame_controller_valve` when
SteamVR selects the native profile. The earlier `actions attached` line lists
accepted suggestions only. If SteamVR lacks `XR_VALVE_frame_controller_interaction`
or rejects the profile, it can still remap the existing Touch bindings.

With each hand, squeeze to grab the striped cube, release it over a pad,
then aim at RESET and pull the trigger. Check the pulse and tone. Open the
SteamVR dashboard while holding the cube and check that you can grab it
again after returning.

The [Frame bindings](https://partner.steamgames.com/doc/steamhardware/steamframe/input)
use left D-pad down and right A for Primary. The other three directions
and X, Y and B provide Secondary. Left View opens the game menu in apps
that use Menu. Workshop only needs grip and trigger.

### Quest

For the normal APK use target/quest-vulkan/game.apk. For automatic hardware
qualification first read [the unworn procedure](../../docs/qualification.md).
Only with the device confirmed **unworn, stationary and in Home**, set
ANDROID_SERIAL and EXACT_XR_VALIDATION_LAYER and run
`bun tools/workshop.mjs quest-check --unworn`. Never launch a scripted APK
manually. The bounded run checks 270 focused pairs, a simulation digest at
pair 180, three actions, nonzero audio and validation through teardown.
It cannot verify tactile feedback or headset comfort.

## Change the interaction

Start with [game.rs](src/game.rs). Board is an Exact3 resource. Its tick
reads queued XR edges, assigns a single owner and cancels on tracking or
focus loss. A cancelled grab returns the cube home without a release sound
or pulse. Release the grip before grabbing again.
[scene.rs](src/scene.rs) draws the corresponding world-space panel and
objects. Adjust [play.xr](play.xr) and the hostless tests together. Inspect
a changed digest before updating the device assertion in [lib.rs](src/lib.rs).
[audio.rs](src/audio.rs) sends a small chime through Windows or macOS audio, or
Android AAudio. The sample owns its audio dependencies and rendering policy.
