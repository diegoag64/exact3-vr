import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync } from "node:fs";
import { resolve, join, basename } from "node:path";
import { consumerId, quest } from "../android/build.mjs";
import { qualifyConsumer } from "./qualify.mjs";
import { stagePcVr } from "./pcvr.mjs";

const [mode="check",...args] = process.argv.slice(2);
const sdk = resolve(import.meta.dir,"..");
const project = args[0] === "--project" ? args.splice(0,2)[1] : undefined;
const name = project ? basename(project) : "workshop";
if (!/^[a-z][a-z0-9_]{0,38}$/.test(name)) throw Error("Invalid project name");
const scripted = mode === "quest-check";
const unworn = scripted && args.length === 1 && args[0] === "--unworn";
if (!["sim","check","pcvr","pcvr-build","quest","quest-check"].includes(mode) ||
    (args.length && !unworn && mode !== "sim"))
  throw Error("Use check, sim [script options], pcvr, pcvr-build, quest or quest-check [--unworn]");
if (unworn && !process.env.EXACT_XR_VALIDATION_LAYER)
  throw Error("Set EXACT_XR_VALIDATION_LAYER for the standalone check");
process.chdir(project || sdk);
const target = resolve("target");
const bundle = join(target,"debug/workshop.vk");
const exe = join(target,"debug/vr-workshop.exe");
mkdirSync(join(target,"debug"), {recursive:true});
const run = (...cmd) => {
  const p = Bun.spawnSync(cmd,{env:{...process.env},stdout:"inherit",stderr:"inherit",windowsHide:true});
  if (p.exitCode !== 0) throw Error(cmd[0]+" failed");
};
const cargo = ["--locked","-j4","--target-dir",target];
run("cargo","run",...cargo,"--manifest-path",join(sdk,"Cargo.toml"),"-p","exact-game-quest-vulkan","--example","vk_bake","--",bundle);
if (mode === "quest" || scripted) {
  const consumer = scripted ? name : undefined;
  const probe = await quest({id:scripted ? consumerId(consumer) : "dev.exact3vr."+name,
    title:scripted ? "Unworn workshop check" : name, library:"vr_workshop",
    cargoPackage:"vr-workshop",vulkanManifest:bundle,consumer,scripted});
  if (unworn) qualifyConsumer({target,probe,complete:"Workshop closed",report(log) {
    if (!log.includes("WORKSHOP_OK pairs=270 actions=3 audio=nonzero") ||
        !log.includes("Vulkan live validation complete") ||
        !log.includes("Vulkan stereo projection submitted") ||
        /failed|panicked|VUID-|controllers: (vibration:|expected one xr pulse)/.test(log)) throw Error("Incomplete workshop check");
    return {actions:3,focused:270,validation:true,audio:"nonzero"};
  }});
} else {
  if (process.platform !== "win32") throw Error("Use Windows x64 for desktop rendering");
  process.env.EXACT_VK_SCRIPTED="0";
  process.env.EXACT_VULKAN_MANIFEST_SHA256=createHash("sha256").update(readFileSync(bundle)).digest("hex");
  run("cargo","build",...cargo,"-p","vr-workshop","--bin","vr-workshop");
  if (mode === "check") {
    const dir=mkdtempSync(join(target,"workshop-"));
    const trace=join(dir,"test.xrt"), a=join(dir,"scene.png"), b=join(dir,"replay.png");
    run(exe,"--sim","--script",project ? "play.xr" : "examples/workshop/play.xr","--record",trace,"--save",a);
    run(exe,"--sim","--replay",trace,"--save",b);
    if (!readFileSync(a).equals(readFileSync(b))) throw Error("Workshop replay changed pixels");
    console.log("Matched workshop replay",a);
  } else if (mode === "sim") run(exe,"--sim",...args);
  else {
    await stagePcVr(exe);
    if (mode === "pcvr") run(exe,"--pcvr");
  }
}
