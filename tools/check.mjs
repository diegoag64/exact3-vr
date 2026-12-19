// All checks here are local. No headset or runtime is started.
import { resolve } from "node:path";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";

process.chdir(resolve(import.meta.dir, ".."));
const starter = "examples/hello-vr/Cargo.toml";
function run(args, capture = false) {
  const result = Bun.spawnSync(args, {
    stdout: capture ? "pipe" : "inherit",
    stderr: "inherit",
  });
  if (result.exitCode !== 0) throw Error(args.join(" ") + " failed");
  return capture ? result.stdout.toString() : undefined;
}
function tree(manifest, flags = []) {
  // Strip only the root package line, which includes the local source path.
  return run(["cargo", "tree", "--manifest-path", manifest, "--edges", "normal,build",
    "--prefix", "none", "--format", "{p} {f}", ...flags], true).split(/\r?\n/).slice(1).join("\n");
}

run(["cargo", "fmt", "--all", "--check"]);
run(["cargo", "fmt", "--manifest-path", starter, "--check"]);
const simulator = ["win32", "darwin"].includes(process.platform) ? ["--features", "exact-game-quest-vulkan/simulator"] : [];
run(["cargo", "clippy", "--locked", "--workspace", ...simulator, "--all-targets", "-j4", "--", "-D", "warnings"]);
run(["cargo", "test", "--locked", "--workspace", ...simulator, "--all-targets", "-j4"]);
run(["bun", "test", "./tools", "./examples/native-3d/report.test.mjs"]);
const app = ["--locked", "--manifest-path", starter, "--target-dir", "target", "-j4"];
run(["cargo", "build", ...app]);
const core = readFileSync("Cargo.toml", "utf8").match(/^exact-game-core = .+$/m)?.[0];
if (!core) throw Error("Missing upstream Exact3 pin");
const dir = "target/core-only";
mkdirSync(dir + "/src", { recursive: true });
writeFileSync(dir + "/Cargo.toml", [
  "[workspace]", "[package]", 'name = "core-only"', 'version = "0.1.0"',
  'edition = "2021"', "[dependencies]", core, "",
].join("\n"));
writeFileSync(dir + "/src/main.rs", "fn main() {}\n");
// Start from the consumer's locked transitive versions even on a warm machine.
copyFileSync("examples/hello-vr/Cargo.lock", dir + "/Cargo.lock");
const baseline = tree(dir + "/Cargo.toml", ["--offline"]);
if (baseline !== tree(starter, ["--locked"])) throw Error("Non-VR dependency graph changed");
console.log("Non-VR dependencies and features match Exact3 core alone.");
if (process.platform === "win32") {
  const enabled = tree(starter, ["--locked", "--features", "vr"]);
  if (!enabled.includes("openxr v") || !enabled.includes("exact-game-quest-vulkan v"))
    throw Error("Missing OpenXR host in the Windows VR build");
  run(["cargo", "clippy", ...app, "--all-targets", "--features", "vr", "--", "-D", "warnings"]);
}
