// Consumers pass command arrays so flags never go through a shell.
import { resolve } from "node:path";
import { discover, doctor, pins } from "./doctor.mjs";

export function launch({root, manifests, commands, args = process.argv.slice(2)}) {
  process.chdir(root);
  const [mode,...rest] = args;
  if (!mode || ["help","--help"].includes(mode)) {
    console.log("bun tools/vr.mjs doctor [desktop|pcvr|quest]");
    for (const [name,entry] of Object.entries(commands)) console.log("bun tools/vr.mjs",name,entry.usage || "");
    console.log("Only pass --unworn after confirming the headset is stationary and off through cleanup.");
    return;
  }
  if (mode === "doctor" && rest.length <= 1) return doctor(rest[0] || "desktop",manifests);
  if (!Object.hasOwn(commands,mode)) throw Error("Unknown command. Run bun tools/vr.mjs help");
  const entry = commands[mode];
  if (!entry.accept?.(rest) && rest.length) throw Error("Expected " + mode + " " + (entry.usage || ""));
  Object.assign(process.env,discover());
  const versions=pins(manifests);
  if (process.env.EXACT_XR_VALIDATION_LAYER)
    process.env.EXACT_XR_VALIDATION_LAYER=resolve(process.env.EXACT_XR_VALIDATION_LAYER);
  console.log("VR source revisions",versions);
  for (const [i,cmd] of entry.steps.entries()) {
    const result=Bun.spawnSync([process.execPath,...cmd,...(i===entry.steps.length-1?rest:[])],
      {cwd:root,env:{...process.env},stdout:"inherit",stderr:"inherit",windowsHide:true});
    if (result.exitCode!==0) throw Error(mode+" failed at "+cmd[0]);
  }
}

export const unworn = args => args.length===1 && args[0]==="--unworn";
export const handoff = path => ({steps:[[path]], usage:"SERIAL check | SERIAL restore empty|0",
  accept: a => /^[\w.:-]+$/.test(a[0]) && ((a.length===2 && a[1]==="check") ||
    (a.length===3 && a[1]==="restore" && ["empty","0"].includes(a[2])))});

if (import.meta.main) {
  const workshop = mode => ({steps:[["tools/workshop.mjs",mode]]});
  launch({root:resolve(import.meta.dir,".."),manifests:["Cargo.toml","examples/hello-vr/Cargo.toml"],commands:{
    new:{steps:[["tools/new.mjs"]],usage:"NEW_DIRECTORY [--native]",accept:a=>a.length===1 || (a.length===2 && a[1]==="--native")},
    check:{steps:[["tools/check.mjs"],...(process.platform==="win32" ?
      [["tools/tracking.mjs","--offscreen"],["tools/workshop.mjs","check"],["tools/native.mjs"],["tools/studio.mjs","check"]] :
      process.platform==="darwin" ? [["tools/workshop.mjs","check"]] : [])]},
    sim:{...workshop("sim"),usage:"[simulator options]",accept:()=>true},
    replay:workshop("check"),
    "pcvr-build":workshop("pcvr-build"),
    pcvr:workshop("pcvr"),
    quest:workshop("quest"),
    "quest-check":{...workshop("quest-check"),usage:"[--unworn]",accept:unworn},
    "pcvr-check":{steps:[["tools/tracking.mjs","--tracking","--scripted"]],usage:"[--unworn]",accept:unworn},
    upgrade:{steps:[["tools/upgrade.mjs"]],usage:"EXACT3_SHA",accept:a=>a.length===1 && /^[a-f0-9]{40}$/.test(a[0])},
    matrix:{steps:[["tools/matrix.mjs"]],usage:"GAME_DIRECTORY",accept:a=>a.length===1},
    compat:{steps:[["tools/compat.mjs"]],usage:"[full Exact3 commit]",accept:a=>a.length===1 && /^[a-f0-9]{40}$/.test(a[0])},
    handoff:handoff("tools/quest-handoff.mjs"),
  }});
}
