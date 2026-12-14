import { resolve, join, dirname } from "node:path";
import { pathToFileURL } from "node:url";
import { execFileSync } from "node:child_process";

const root=resolve(import.meta.dir,"..");
const meta=JSON.parse(execFileSync("cargo",["metadata","--locked","--format-version","1",
  "--filter-platform",process.argv[2]?.startsWith("quest") ? "aarch64-linux-android":"x86_64-pc-windows-msvc"],
  {cwd:root,encoding:"utf8",windowsHide:true,maxBuffer:32<<20}));
const hosts=meta.packages.filter(pkg=>pkg.name==="exact-game-quest-vulkan");
if (hosts.length!==1 || !hosts[0].source?.startsWith("git+https://github.com/diegoag64/exact3-vr.git?rev="))
  throw Error("Expected a single pinned exact3-vr host");
const sdk=resolve(dirname(hosts[0].manifest_path),"../..");
const tool=name=>join(sdk,"tools",name+".mjs");
const {launch,handoff,unworn}=await import(pathToFileURL(tool("vr")).href);
const entry=mode=>({steps:[[tool("workshop"),mode,"--project",root]]});
launch({root,manifests:["Cargo.toml",join(sdk,"Cargo.toml")],commands:{
  check:entry("check"),sim:{...entry("sim"),usage:"[simulator options]",accept:()=>true},
  pcvr:entry("pcvr"),"pcvr-build":entry("pcvr-build"),quest:entry("quest"),
  "quest-check":{...entry("quest-check"),usage:"[--unworn]",accept:unworn},
  handoff:handoff(tool("quest-handoff")),
}});
