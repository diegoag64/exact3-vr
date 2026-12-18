# Exact3 VR

Use the upstream Git revisions in Cargo.toml. Keep the standalone consumer in examples/hello-vr on the same Exact3 revision. No sibling checkout is required.

Prefer `bun tools/vr.mjs check` for local changes. On Windows it runs
the full suite, offscreen tracking and Workshop Vulkan replay. Use
`bun tools/vr.mjs doctor desktop` or `doctor quest` for setup.
Automate repeatable checks before considering a worn playtest.

Run bun tools/check.mjs for local changes. Use development builds. Run bun tools/tracking.mjs --offscreen on Windows for projection or rendering changes. The tracking room is engine-neutral. Keep game assets, gameplay rules and assertions in the consumer.

Read docs/qualification.md before any hardware launch. Confirm the device is stationary and unworn for the whole scripted run. Use the bounded launcher and verify handoff on the same device even after failure. Never use a forced FAR reading as cleanup. Leave recordings, device identifiers, APKs, key material and local reports out of Git.

## Pull requests

Read the [root README](README.md) when starting work intended for merge.
Before opening, updating or merging a PR, check its claims about headset
support, prerequisites, commands and examples against the final changes.
Update the README in the same PR when those claims change. Distinguish
headset playtests from builds, simulation and automated checks. Keep the
quick start short and link detailed instructions from the [SDK guide](docs/sdk-guide.md).
Leave the README unchanged when it is still accurate.

Use a short, action-oriented title naming the affected feature. In a stack,
link the parent PR and describe only what this layer adds. Use these Markdown
headings in the PR body.

- `## Summary` explains the problem, the change and any migration steps.
- `## Visual proof` is required for every change a reviewer can see. Embed a
  screenshot of the finished build. For motion or interaction, show the
  action and result with ordered frames or a short clip. A reset screen
  alone cannot demonstrate a throw. Show both eyes side by side for stereo
  changes. Include matched before and after views when changing an existing
  visual.
- `## Verification` lists commands, results and skipped checks. For performance
  claims, include the workload, device, build, resolution, refresh rate,
  validation mode and sample count.

Prefer scripted captures. Label the source (simulator, offscreen, Quest or
PC VR), renderer and what to inspect. Use commit-pinned image URLs or GitHub
uploads. Keep clips out of Git. Exclude private recordings, room views, device
identifiers and local paths. Verify the rendered PR and refresh stale evidence
after visual changes.

Omit visual proof only when there is no visible effect. If a required capture
is missing, keep the PR in draft and say what remains to be shown.
