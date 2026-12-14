// Development builds only. An unattended run always uses a separate package.
import { createHash } from "node:crypto";
import { join, resolve } from "node:path";
import { mkdirSync, readFileSync } from "node:fs";
import { quest } from "../android/build.mjs";
import { stagePcVr } from "./pcvr.mjs";
import { qualify } from "./qualify.mjs";

const [mode, ...flags] = process.argv.slice(2);
const android = mode === "--quest";
const scripted = flags.includes("--scripted");
const unworn = flags.includes("--unworn");
const launch = flags.includes("--run");
if (!["--quest","--tracking","--offscreen"].includes(mode) ||
    flags.some(f => !["--scripted","--unworn","--run"].includes(f)) ||
    (unworn && !scripted) || (launch && (!android || scripted)) ||
    (scripted && mode === "--offscreen"))
  throw Error("Use --offscreen, --tracking or --quest [--run]. For scripted tests use --quest or --tracking --scripted [--unworn].");
if (unworn && android && !process.env.EXACT_XR_VALIDATION_LAYER)
  throw Error("Set EXACT_XR_VALIDATION_LAYER to the Android validation library");
if (!android && process.platform !== "win32") throw Error("Desktop examples require Windows");
process.chdir(resolve(import.meta.dir,".."));
const target = resolve("target");
const examples = join(target, "debug", "examples");
mkdirSync(examples, {recursive:true});
const bundle = join(examples, "tracking.vk");
const executable = join(examples,"vk_session.exe");
const cargo = ["--locked", "-j4","--target-dir",target,"-p","exact-game-quest-vulkan","--example"];
function run(cmd, env = {}) {
  const result = Bun.spawnSync(cmd, {stdout:"inherit", stderr:"inherit", env:{...process.env,...env}});
  if(result.exitCode !== 0) throw Error(cmd[0]+" failed");
}
run(["cargo","run",...cargo,"vk_bake","--",bundle]);
if (android) {
  await quest({
    id: scripted ? "dev.exact3vr.script.tracking" : "dev.exact3vr.tracking",
    title: scripted ? "Unworn Exact3 VR test" : "Exact3 VR tracking",
    scripted, library:"vk_quest", examplePackage:"exact-game-quest-vulkan",
    vulkanManifest:bundle, run:launch,
  });
} else {
  run(["cargo","build",...cargo,"vk_session"],{
    EXACT_VK_SCRIPTED:scripted?"1":"0",
    EXACT_VULKAN_MANIFEST_SHA256:createHash("sha256").update(readFileSync(bundle)).digest("hex"),
  });
  if (mode === "--tracking") await stagePcVr(executable);
  if (!scripted) run([executable,mode]);
}
if (unworn) qualify({android,target,executable,apk:join(target,"quest-vulkan","game.apk")});
