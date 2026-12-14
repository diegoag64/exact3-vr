import { stagePcVr } from "./pcvr.mjs";
import { resolve } from "node:path";

if (process.platform !== "win32") throw Error("The starter targets Windows x64");
process.chdir(resolve(import.meta.dir,".."));
const result = Bun.spawnSync(["cargo","build","--locked","-j4","--manifest-path","examples/hello-vr/Cargo.toml","--features","vr","--target-dir","target"], {stdout:"inherit",stderr:"inherit"});
if (result.exitCode !== 0) throw Error("Could not build hello-vr");
const executable = resolve("target/debug/hello-vr.exe");
await stagePcVr(executable);
if (process.argv.includes("--run")) {
  const run = Bun.spawnSync([executable], {stdout:"inherit",stderr:"inherit"});
  if (run.exitCode !== 0) throw Error("Hello VR failed");
}
