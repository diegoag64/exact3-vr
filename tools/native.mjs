import {testHz} from "./rates.mjs";
// Bake before compiling the app so the executor pins the validated manifest.
import { resolve } from "node:path";
import { bakeBundle, buildDesktop, packageQuest, qualifyProject } from "./project-api.mjs";
import { qualifyDesktop } from "./qualify.mjs";
import { stagePcVr } from "./pcvr.mjs";
import { execFileSync } from "node:child_process";
import native from "../examples/native-3d/vr.config.mjs";

process.chdir(resolve(import.meta.dir,".."));
const [mode="offscreen", flag, ...extra]=process.argv.slice(2);
const offscreen=mode==="offscreen" || mode==="offscreen-counter";
const live=flag==="--unworn";
const gpuTimings=process.env.EXACT_NATIVE_GPU_TIMINGS==="1";
if (!["0","1"].includes(process.env.EXACT_NATIVE_GPU_TIMINGS??"0"))
  throw Error("EXACT_NATIVE_GPU_TIMINGS must be 0 or 1");
function printReport(summary) {
  // Bun's default object depth hides the individual GPU pass summaries.
  console.log(gpuTimings ? JSON.stringify(summary,null,2) : summary);
}
const soak=mode==="quest-soak";
const counter=mode==="quest-counter" || mode==="quest-counter-bench";
const samples=counter?(process.env.EXACT_COUNTER_MSAA??"2"):"1";
if (!["1","2"].includes(samples)) throw Error("EXACT_COUNTER_MSAA must be 1 or 2");
if (counter) process.env.EXACT_NATIVE_COUNTER=samples;
else delete process.env.EXACT_NATIVE_COUNTER;
const bench=mode==="quest-bench" || mode==="quest-counter-bench" || soak;
if (soak) process.env.EXACT_NATIVE_SOAK="1";
else delete process.env.EXACT_NATIVE_SOAK;
if (!["quest-check","quest-bench","quest-soak","quest-counter","quest-counter-bench","pcvr-check","offscreen","offscreen-counter"].includes(mode) ||
    (flag && !live) || extra.length || (offscreen && live))
  throw Error("Use offscreen, offscreen-counter, quest-check, quest-bench, quest-soak, quest-counter, quest-counter-bench or pcvr-check. Only use --unworn for unattended live checks.");
const expectedHz=testHz(process.env.EXACT_XR_TEST_HZ,bench?90:null);
if (bench) {
  process.env.EXACT_XR_TEST_HZ=String(expectedHz);
  delete process.env.EXACT_XR_VALIDATION_LAYER;
}
if ((mode==="quest-check" || mode==="quest-counter") && !process.env.EXACT_XR_VALIDATION_LAYER)
  throw Error("Set EXACT_XR_VALIDATION_LAYER to the Android arm64 validation library");
const target=resolve("target");
const bundle=bakeBundle(native,target);
if (mode.startsWith("quest-")) {
  const probe=await packageQuest(native,bundle,true,bench);
  if (live) printReport(qualifyProject(native,target,probe,{bench,expectedHz,soak,counter,samples,gpuTimings,timeoutMs:soak?720000:70000}));
} else {
  const executable=buildDesktop(native,target);
  if (mode==="offscreen-counter")
    execFileSync(executable,["--offscreen-counter"],{stdio:"inherit",windowsHide:true});
  else if (mode==="offscreen")
    execFileSync(executable,["--offscreen",resolve(target,"native")],{stdio:"inherit",windowsHide:true});
  else {
    await stagePcVr(executable);
    if (live) printReport(qualifyDesktop({target,executable,...native.qualification,report:log=>native.qualification.report(log,{expectedHz,gpuTimings})}));
  }
}
