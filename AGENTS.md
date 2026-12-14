# Exact3 VR

Use the upstream Git revisions in Cargo.toml. Keep the standalone consumer in examples/hello-vr on the same Exact3 revision. No sibling checkout is required.

Prefer `bun tools/vr.mjs check` for local changes. On Windows it runs
the full suite, offscreen tracking and Workshop Vulkan replay. Use
`bun tools/vr.mjs doctor desktop` or `doctor quest` for setup.
Automate repeatable checks before considering a worn playtest.

Run bun tools/check.mjs for local changes. Use development builds. Run bun tools/tracking.mjs --offscreen on Windows for projection or rendering changes. The tracking room is engine-neutral. Keep game assets, gameplay rules and assertions in the consumer.

Read docs/qualification.md before any hardware launch. Confirm the device is stationary and unworn for the whole scripted run. Use the bounded launcher and verify handoff on the same device even after failure. Never use a forced FAR reading as cleanup. Leave recordings, device identifiers, APKs, key material and local reports out of Git.
