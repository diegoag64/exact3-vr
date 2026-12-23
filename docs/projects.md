# Configure a VR project

Run `bun tools/vr.mjs new ../my_room` in a published SDK checkout.
The generated project has its own Cargo package, Android application, scripted
probe and recording identifier. Renaming its directory keeps these stable.
Run commands from the project root. Commit the launcher, configuration and lockfile.

[Workshop](../examples/workshop/vr.config.mjs) is the complete example.
Edit the generated project's `vr.config.mjs` alongside the game.

| Field | How to use it |
| --- | --- |
| package, bin, library | Match the Cargo package, Windows binary and Android cdylib. |
| id, title, probe | Pick a stable play ID and title. Use a unique lowercase probe suffix for isolated tests. The SDK derives the scripted ID and rejects it for play. |
| shader | Choose a Cargo baker package, optional example and output bundle filename beside the executable. The baker receives the output path. Use fromSdk only for a baker in the SDK workspace. Match the filename in the desktop loader. |
| scenarios | Provide distinct names and relative scripts. Put expected outcomes in the scripts with `expect`. The simulator checks recorded state and the launcher compares final PNG bytes. |
| qualification | Set complete to the final log marker. The report function must throw for missing checkpoints, validation errors or unexpected outcomes. Return a compact summary. Set timeoutMs for a longer capture. |
| permissions | Optional Android permissions, such as `["android.permission.INTERNET"]` for a game that uses the network. |
| manifests | List local Cargo manifests with pins for multi-crate projects. Defaults to the root manifest. |
| commands | Optional additional or replacement commands. Each steps entry is a Bun script plus arguments. Only the final step receives extra arguments accepted by the command. |

Projects with additional render modes can compose the same functions from
[project-api.mjs](../tools/project-api.mjs). Pass an absolute target directory.
Use [regressions](../tools/limits.mjs) for workload-specific timing budgets.
Each metric can allow absolute noise and relative drift. Set lower to true
for throughput metrics. Compare only like workloads on the same device.
The game owns the workload, timing extraction and baseline storage.

Run `bun tools/vr.mjs check` on Windows, then `bun tools/vr.mjs quest-check`
to build an isolated APK. Only use `--unworn` following [qualification](qualification.md).
The SDK handles installation, time limits, removal and headset restoration.

Run `bun tools/vr.mjs upgrade SDK_SHA_OR_TAG` with a full SDK commit or a compatible published tag.
New Workshop projects depend on `exact-vr-interaction`, which was added after `v0.1.0`.
Until a release includes that crate, use the full commit SHA of a revision that contains it.
The launcher reads the matching stock engine revision from the new SDK.
Review the Cargo changes and run your project checks before committing.
