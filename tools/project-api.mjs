// Project policy lives with the app. Neither a game name nor a scene is
// required by the build, replay or device paths.
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { execFileSync } from "node:child_process";
import { quest, consumerId } from "../android/build.mjs";
import { qualifyConsumer, qualifyDesktop } from "./qualify.mjs";
import { rates, testHz } from "./rates.mjs";
import { withTemporaryDirectory } from "./temporary.mjs";
import { stagePcVr } from "./pcvr.mjs";

const sdk = resolve(import.meta.dir, "..");
const run = (...args) => execFileSync(args[0],args.slice(1),{stdio:"inherit",windowsHide:true});
const cargo = target => ["--locked","-j4","--target-dir",target];

export function validateProject(p) {
  for (const name of [p.package,p.bin,p.shader?.package])
    if (!/^[a-z][a-z0-9_-]*$/.test(name ?? "")) throw Error("Invalid Cargo name");
  if (!/^[a-z][a-z0-9_]*$/.test(p.library ?? "") || !/^[\w.-]+\.vk$/.test(p.shader.bundle))
    throw Error("Invalid library or shader bundle");
  if (!/^[a-z]\w*(\.[a-z]\w*)+$/i.test(p.id ?? "") || p.id.startsWith("dev.exact3vr.script.") ||
      !p.title || /[<>&"]/.test(p.title)) throw Error("Invalid play identity");
  consumerId(p.probe);
  if (!p.qualification?.complete || typeof p.qualification.report !== "function")
    throw Error("Provide a completion marker and report validator");
  const names=new Set();
  for (const {name,script} of p.scenarios ?? []) {
    if (!/^[a-z][\w-]*$/.test(name ?? "") || names.has(name) || !script)
      throw Error("Invalid or duplicate scenario");
    names.add(name);
  }
  if (!names.size) throw Error("Provide a replay scenario");
  return p;
}

export function bakeProject(p,target) {
  validateProject(p);
  return bakeBundle(p,target);
}

// Also used by the fixed stereo probe without a game replay scenario.
export function bakeBundle(p,target) {
  const bundle=join(target,"debug",p.shader.bundle);
  mkdirSync(join(target,"debug"),{recursive:true});
  const {package:pkg,example,fromSdk}=p.shader;
  run("cargo","run",...cargo(target),...(fromSdk?["--manifest-path",join(sdk,"Cargo.toml")]:[]),
    "-p",pkg,...(example?["--example",example]:[]),"--",bundle);
  process.env.EXACT_VULKAN_MANIFEST_SHA256=createHash("sha256").update(readFileSync(bundle)).digest("hex");
  return bundle;
}

// macOS has no Vulkan executor. Bake the SDK block shader for Metal beside
// the simulator instead. Other shaders still need Windows.
export function bakeMetal(p,target) {
  const {package:pkg,example,fromSdk}=p.shader;
  if (!fromSdk || pkg!=="exact-game-quest-vulkan" || example!=="vk_bake")
    throw Error("The macOS simulator supports projects that use the SDK block shader. Use Windows x64 for "+p.title);
  const bundle=join(target,"debug",p.shader.bundle.replace(/\.vk$/,".metal"));
  mkdirSync(join(target,"debug"),{recursive:true});
  run("cargo","run",...cargo(target),"--manifest-path",join(sdk,"Cargo.toml"),
    "-p",pkg,"--example","metal_bake","--",bundle);
  return bundle;
}

export function buildDesktop(p,target) {
  run("cargo","build",...cargo(target),"-p",p.package,"--bin",p.bin);
  return join(target,"debug",p.bin+(process.platform==="win32"?".exe":""));
}

export function packageQuest(p,bundle,scripted,performanceLog=false) {
  const consumer=scripted ? p.probe : undefined;
  return quest({id:scripted?consumerId(consumer):p.id,consumer,scripted,performanceLog,
    title:(scripted?"Unworn ":"")+p.title,library:p.library,cargoPackage:p.package,
    vulkanManifest:bundle,run:false});
}

// Keep the rate policy in the pinned SDK, including for generated projects.
export function projectReport({report,timedPairs},options={}) {
  if (!timedPairs) return log=>report(log,options);
  const expectedHz=testHz(process.env.EXACT_XR_TEST_HZ);
  return log=>({...report(log,options),...rates(log,timedPairs,expectedHz)});
}

export function qualifyProject(p,target,probe,options={}) {
  if (probe.name!==p.probe) throw Error("Probe belongs to another project");
  const {complete,timeoutMs}=p.qualification;
  return qualifyConsumer({target,probe,complete,timeoutMs:options.timeoutMs ?? timeoutMs,
    sleepAfter:options.sleepAfter,report:projectReport(p.qualification,options)});
}

export function replayProject(p,exe,dir) {
  for (const {name,script} of p.scenarios) {
    const path=join(dir,name);
    run(exe,"--sim","--script",script,"--record",path+".xrt","--save",path+".png");
    run(exe,"--sim","--replay",path+".xrt","--save",path+"-replay.png");
    if (!readFileSync(path+".png").equals(readFileSync(path+"-replay.png")))
      throw Error("Replay image changed for "+name);
    console.log("Matched replay",name);
  }
}

export async function runProject(p,mode,args) {
  const scripted=mode==="quest-check";
  const desktop=mode==="pcvr-check" && p.qualification?.desktop===true;
  const unworn=(scripted || desktop) && args.length===1 && args[0]==="--unworn";
  if (!desktop && !["sim","check","pcvr","pcvr-build","quest","quest-check"].includes(mode) ||
      (args.length && !unworn && mode!=="sim")) throw Error("Invalid project arguments");
  if (scripted && unworn && !process.env.EXACT_XR_VALIDATION_LAYER) throw Error("Set EXACT_XR_VALIDATION_LAYER");
  const target=resolve(mode==="check" && process.env.CARGO_TARGET_DIR || "target");
  if ((scripted || desktop) && p.qualification.timedPairs) testHz(process.env.EXACT_XR_TEST_HZ);
  if (process.platform==="darwin" && ["sim","check"].includes(mode)) {
    validateProject(p);
    bakeMetal(p,target);
    const exe=buildDesktop(p,target);
    if (mode==="check") withTemporaryDirectory(target,"replay-",dir=>replayProject(p,exe,dir));
    else run(exe,"--sim",...args);
    return;
  }
  const bundle=bakeProject(p,target);
  if (mode==="quest" || scripted) {
    const probe=await packageQuest(p,bundle,scripted);
    if (unworn) qualifyProject(p,target,probe);
    return;
  }
  if (process.platform!=="win32") throw Error("Use Windows x64 for PC VR. macOS supports sim, check and Quest builds");
  process.env.EXACT_VK_SCRIPTED="0";
  const exe=buildDesktop(p,target);
  if (mode==="check") withTemporaryDirectory(target,"replay-",dir=>replayProject(p,exe,dir));
  else if (mode==="sim") run(exe,"--sim",...args);
  else {
    await stagePcVr(exe);
    if (desktop && unworn) {
      qualifyDesktop({target,executable:exe,complete:p.qualification.complete,report:projectReport(p.qualification)});
    }
    if (mode==="pcvr") run(exe,"--pcvr");
  }
}
