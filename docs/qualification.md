# Local qualification

Run `bun tools/check.mjs` first. For a Windows driver check without a headset, run the starter's ignored test explicitly.

```powershell
cargo test --locked -j4 --manifest-path examples/hello-vr/Cargo.toml --features vr --target-dir target -- --include-ignored
```

## Scripted OpenXR

**Keep the headset unworn and stationary from before launch until cleanup has passed.** The camera moves independently of the wearer. Confirm this with the person using the device. Stop if a game is active. Never launch a scripted APK by hand.

Use the [normal build prerequisites](../README.md) and a USB-connected Quest 3. Set `ANDROID_SERIAL` to the one device shown by `adb devices`. Use `bun tools/quest-handoff.mjs SERIAL check` before launch. Resolve any existing override first.

For standalone Android, start in Quest Home. Set `EXACT_XR_VALIDATION_LAYER` to the arm64 Android Khronos validation shared library. For Windows, connect Virtual Desktop and leave it in the foreground with USB connected. Use an x64 Khronos validation layer visible to the Windows process. Choose one command.

```sh
bun tools/tracking.mjs --quest --scripted --unworn
bun tools/tracking.mjs --tracking --scripted --unworn
```

Omit `--unworn` to build only. The driver checks the device, foreground activity and physical wear detector. The isolated Android package is `dev.exact3vr.script.tracking` with optional head tracking. The driver saves the Guardian setting before temporarily overriding proximity and Guardian. It stops the probe, restores the original setting, releases virtual proximity, verifies physical detection and removes the temporary APK.

The session must submit 1,440 focused pairs, match eight fixed simulation hashes and complete validation through teardown. The simulated clock advances at 90 Hz independently of the display. Logs and JSON stay in `target/qualification`. This check covers the runtime, queue and swapchain protocol. Physical controller accuracy and stereo comfort require the normal worn build.

## Recovery after interruption

Keep the headset off. Reconnect the same device. Read the arguments in `target/qualification/restore.txt` and run `bun tools/quest-handoff.mjs SERIAL restore empty` or `bun tools/quest-handoff.mjs SERIAL restore 0` with the recorded serial and value. The helper sends `com.oculus.vrpowermanager.automation_disable`. A forced FAR reading leaves the physical wear detector disabled.

Run `bun tools/quest-handoff.mjs SERIAL check` again. Verify the temporary package is absent, uninstalling only that test package if necessary. Clear the recovery file only after a successful check. Never return a headset for play while developer overrides remain active.

## Consumer probes

A game can import `consumerId` and `quest` from android/build.mjs. Pass a
short lowercase consumer name, `id: consumerId(name)`, `consumer: name`,
`scripted: true` and the normal library and shader arguments. The builder
sets EXACT_VK_SCRIPTED=1, checks the signed manifest and returns a probe
descriptor. Use a finite game script and a unique success marker after
session teardown. Keep normal gameplay free of synthetic movement.

Only after unworn confirmation, pass that descriptor to
`qualifyConsumer({ target, probe, complete, report })` in tools/qualify.mjs.
The driver checks the APK digest and uses the same Home, deadline, handoff
and uninstall procedure. The game supplies the completion string and a
synchronous report function that rejects missing checkpoints or errors.
Use a validation layer for correctness runs. Keep performance samples from
validation builds separate.

For longer Android probes set `timeoutMs` on `qualifyConsumer` (maximum
720000). Over 55 seconds the driver streams process-filtered logcat with
epoch timestamps and VrApi rows under target/qualification to survive log
rotation. Pass `sleepAfter` with a unique in-app progress marker to request
one sleep and wake. The driver checks power state. The consumer must also
verify focus loss, return and progress in its report.

On Windows, stage the OpenXR loader and call
`qualifyDesktop({ target, executable, complete, report })` with a dedicated
probe executable. The driver requires Virtual Desktop, passes
`--tracking --unworn`, requests validation and enforces a 60-second timeout.
The same USB handoff and unworn rules apply. Keep the headset off until
physical detection and Guardian have been checked again.

## Native stereo soak

After the same standalone preflight use `bun tools/native.mjs quest-soak --unworn`.
The unvalidated development probe warms up for 180 pairs, then measures
at least ten minutes by a monotonic clock. It requires uninterrupted focus,
complete timing, the target display rate (90 Hz by default), and at least
540 steady VrApi rows. Inspect the minimum FPS, stale and tear totals even
on success. The launcher bounds the run to twelve minutes. Leave the
headset unworn until restoration and removal have been verified.

Windows validated frame loops additionally log a module and relative offset
trace on validation errors. Inspect the first caller outside the loader and
validation layer. A stack from a different launch cannot identify a handle.
Keep these traces private. The existing validation callback still fails the run.
