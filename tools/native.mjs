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
const live=flag==="--unworn";
const soak=mode==="quest-soak";
const bench=mode==="quest-bench" || soak;
if (soak) process.env.EXACT_NATIVE_SOAK="1";
else delete process.env.EXACT_NATIVE_SOAK;
if (!["quest-check","quest-bench","quest-soak","pcvr-check","offscreen"].includes(mode) ||
    (flag && !live) || extra.length || (mode==="offscreen" && live))
  throw Error("Use offscreen, quest-check, quest-bench, quest-soak or pcvr-check. Only use --unworn for unattended live checks.");
const expectedHz=testHz(process.env.EXACT_XR_TEST_HZ,bench?90:null);
if (bench) {
  process.env.EXACT_XR_TEST_HZ=String(expectedHz);
  delete process.env.EXACT_XR_VALIDATION_LAYER;
}
if (mode==="quest-check" && !process.env.EXACT_XR_VALIDATION_LAYER)
  throw Error("Set EXACT_XR_VALIDATION_LAYER to the Android arm64 validation library");
const target=resolve("target");
const bundle=bakeBundle(native,target);
if (mode.startsWith("quest-")) {
  const probe=await packageQuest(native,bundle,true,bench);
  if (live) console.log(qualifyProject(native,target,probe,{bench,expectedHz,soak,timeoutMs:soak?720000:70000}));
} else {
  const executable=buildDesktop(native,target);
  if (mode==="offscreen")
    execFileSync(executable,["--offscreen",resolve(target,"native")],{stdio:"inherit",windowsHide:true});
  else {
    await stagePcVr(executable);
    if (live) console.log(qualifyDesktop({target,executable,...native.qualification,report:log=>native.qualification.report(log,{expectedHz})}));
  }
}
