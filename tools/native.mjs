// Bake before compiling the app so the executor pins the validated manifest.
import { resolve } from "node:path";
import { bakeBundle, buildDesktop } from "./project-api.mjs";
import { execFileSync } from "node:child_process";
import native from "../examples/native-3d/vr.config.mjs";
process.chdir(resolve(import.meta.dir,".."));
const target=resolve("target");
bakeBundle(native,target);
const exe=buildDesktop(native,target);
execFileSync(exe,["--offscreen",resolve(target,"native")],{stdio:"inherit",windowsHide:true});
