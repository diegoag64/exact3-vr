# Versioning and migration

The SDK is experimental. Pin complete Git commits and commit Cargo.lock.
A tag identifies a tested source tree. It does not imply compatibility with future Exact3 main.
The code is consumed directly from Git.

| SDK line | Stock Exact3 | Project tooling | Coverage |
| --- | --- | --- | --- |
| Pre-version snapshots through 52427a0 | db3880bb6 | Workshop-specific launcher | Legacy pins stay reproducible |
| 0.1.0 release | [c59c4965a](https://github.com/expo/exact3/commit/c59c4965a17357dba379346e64f1151d8fc6768f) | vr.config.mjs and paired upgrade | Windows x64 desktop replay and PCVR build, Android arm64 Quest 3 |
| 0.2.0 candidate | [31469b32](https://github.com/expo/exact3/commit/31469b32e8dbed3ae07934bfad9688d4b77e728b) | Workshop and Studio | Check both generated projects and the consumer before tagging |
| Other revisions | Explicit candidate SHA | Local compatibility run required | Unqualified until checked |

The external renderer uses a two-pass Vulkan path. Direct multiview and
foveation from the comparison fork are outside this version. Desktop replay
checks projected images and recorded state. It cannot verify headset comfort.

## Moving to the 0.2.0 candidate

Use a full SDK commit until there is a published tag. In a generated
project run `bun tools/vr.mjs upgrade SDK_SHA`. Review the changed Git
dependencies and lockfile together. Rebuild baked shader bundles with that
checkout and run `bun tools/vr.mjs check`. To roll back, restore the old
manifests and lockfile together and rebake.

Workshop remains the default. Existing projects keep their own renderer.
Use `bun tools/vr.mjs new ../my_lane --native` in the SDK for a new Studio
project. The [native counter](../examples/native-3d) demonstrates a
separate path for rigid glTF assets. It does not replace the starter.

### Native rendering limits

The [ten-minute room soak](https://github.com/diegoag64/exact3-vr/pull/23)
checks continuous focus and display timing. Check delivered FPS, stale
frames and tears separately. A completed run can still miss its budget.

The [prep counter](../examples/native-3d) is a heavier profiling example.
Use only [measurements](https://github.com/diegoag64/exact3-vr/pull/25)
with verified scene attachments. Earlier counter builds reported the
requested sample count even when shared depth forced single sampling.
Discard those comparisons and refresh local baselines before drawing
conclusions about MSAA. The room and counter are different workloads.

## Released tags

[v0.1.0](https://github.com/diegoag64/exact3-vr/releases/tag/v0.1.0) predates tag-aware tooling.
For that checkout use a full clone with origin/main available. For projects
pinned to it, upgrade once by full commit to the newer tooling. Thereafter
`upgrade vX.Y.Z` resolves the published tag to an immutable commit.
The SDK checkout's own upgrade command still takes a stock Exact3 SHA.

Projects that use `exact-vr-interaction`, including new Workshop starters,
need a revision that contains the crate. The `v0.1.0` release predates it.
See the [project upgrade instructions](projects.md) for choosing a compatible revision.

## Upgrade a project

1. Commit any current changes. For a generated pre-version project, copy
   tools/project.mjs from this checkout to the project's tools/vr.mjs and
   copy examples/workshop/vr.config.mjs to its root. Keep the original
   vr-workshop targets, set the script to play.xr, and preserve the app's
   existing ID and probe suffix. See [project fields](projects.md).
2. For that initial migration, run the following from the project root.
   Adjust the relative path to this SDK checkout and use the full published
   SDK commit. This avoids asking an older launcher to load a new command.

   ```sh
   bun -e "import {upgrade} from '../exact3-vr/tools/upgrade.mjs'; upgrade('SDK_SHA',['Cargo.toml'],['Cargo.toml'])"
   ```

3. For subsequent upgrades use `bun tools/vr.mjs upgrade SDK_SHA_OR_TAG`.
   Review the diff and run `bun tools/vr.mjs check`. Keep the project
   configuration and launcher in version control. Restore the previous
   manifests and lock together if a later runtime check fails.

## Qualify a new version locally

From the SDK run `bun tools/vr.mjs compat EXACT3_SHA` for an isolated trial.
To adopt it, use `bun tools/vr.mjs upgrade EXACT3_SHA`. Update the matrix and
changelog, run the SDK check and publish the candidate branch. Upgrade the
consumer to that SDK commit and commit its pins.

From clean checkouts, run `bun tools/vr.mjs matrix ../my_game` with a trusted
consumer. It runs the SDK checks, generates Workshop and Studio separately and tests both
alongside the consumer. Windows also runs all three launchers' local checks. A consumer pinned to
the same Git tree as a merge commit is accepted. A different tree fails
before the suite starts. The local target/matrix-*/passed.json receipt records
each project revision, the engine and whether desktop replay ran. Generated
projects and their shared build directory are temporary. Set
EXACT_VR_KEEP_TEMP=1 to keep them after a check. Keep the consumer's
check command hardware-free. Use [device qualification](qualification.md)
separately for the release candidate.

After review and merge, verify the merged tree against the candidate and
repeat qualification for any changed tree. Tag the tested merge only after acceptance. No command creates tags or schedules jobs.
