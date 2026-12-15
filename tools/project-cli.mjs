import { sdkRevision } from "./revisions.mjs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { launch, handoff, unworn } from "./vr.mjs";
import { validateProject, runProject } from "./project-api.mjs";
import { upgrade } from "./upgrade.mjs";

export async function projectCli(root) {
  const {default:project}=await import(pathToFileURL(join(root,"vr.config.mjs")).href);
  validateProject(project);
  const manifests=project.manifests ?? ["Cargo.toml"];
  const [mode,...args]=process.argv.slice(2);
  process.chdir(root);
  if (mode==="upgrade") {
    if (args.length!==1) throw Error("Expected one exact3-vr commit or version tag");
    return upgrade(sdkRevision(args[0]),manifests,["Cargo.toml"]);
  }
  const entry=mode=>({steps:[[import.meta.path,mode]]});
  launch({root,manifests:[...manifests,resolve(import.meta.dir,"../Cargo.toml")],commands:{
    check:entry("check"),sim:{...entry("sim"),usage:"[simulator options]",accept:()=>true},
    pcvr:entry("pcvr"),"pcvr-build":entry("pcvr-build"),quest:entry("quest"),
    "quest-check":{...entry("quest-check"),usage:"[--unworn]",accept:unworn},
    ...(project.qualification.desktop===true?{"pcvr-check":{...entry("pcvr-check"),usage:"[--unworn]",accept:unworn}}:{}),
    ...project.commands,
    handoff:handoff(join(import.meta.dir,"quest-handoff.mjs")),
    upgrade:{usage:"SDK_SHA_OR_TAG"},
  }});
}
if (import.meta.main) {
  const {default:p}=await import(pathToFileURL(resolve("vr.config.mjs")).href);
  await runProject(p,process.argv[2],process.argv.slice(3));
}
