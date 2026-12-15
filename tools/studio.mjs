import { resolve } from "node:path";
import { runProject } from "./project-api.mjs";
import studio from "../examples/studio/vr.config.mjs";

const [mode="check",...args]=process.argv.slice(2);
process.chdir(resolve(import.meta.dir,".."));
await runProject(studio,mode,args);
