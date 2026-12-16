// Exercise a published SDK tree, a freshly generated consumer, and an
// independently maintained game. No headset commands or edits to pins.
import { execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { withTemporaryDirectory } from "./temporary.mjs";
import { pins } from "./doctor.mjs";

const sdk=resolve(import.meta.dir,"..");
const [directory,...rest]=process.argv.slice(2);
if (!directory || rest.length) throw Error("Provide the path of a trusted VR project");
const game=resolve(directory);
function output(cwd,cmd,...args) {
  return execFileSync(cmd,args,{cwd,windowsHide:true,encoding:"utf8",maxBuffer:64<<20}).trim();
}
function checkTree(cwd) {
  if (output(cwd,"git","status","--porcelain")) throw Error("Commit local changes before qualification in "+cwd);
  return output(cwd,"git","rev-parse","HEAD");
}
const revision=checkTree(sdk);
const gameRevision=checkTree(game);
const engine=pins([join(sdk,"Cargo.toml"),join(sdk,"examples/hello-vr/Cargo.toml")])["expo/exact"];
function verify(cwd) {
  const {packages}=JSON.parse(output(cwd,"cargo","metadata","--locked","--format-version","1",
    "--filter-platform","x86_64-pc-windows-msvc"));
  const sources=repository=>[...new Set(packages.map(p=>p.source)
    .filter(s=>s?.startsWith("git+https://github.com/"+repository+".git?"))
    .map(s=>s.split("#")[1]))];
  const engines=sources("expo/exact"),hosts=sources("diegoag64/exact3-vr");
  if (cwd===game && !hosts.length && engines.length===1 && engines[0]===engine) {
    const local=packages.filter(p=>p.name==="exact-game-quest-vulkan");
    if (local.length===1 && local[0].source===null &&
        resolve(local[0].manifest_path)===join(sdk,"crates","host","Cargo.toml")) return revision;
  }
  if (engines.length!==1 || engines[0]!==engine || hosts.length!==1 || !/^[a-f0-9]{40}$/.test(hosts[0]))
    throw Error("Expected a single matching engine and SDK in "+cwd);
  const tree=sha=>output(sdk,"git","rev-parse","--verify",sha+"^{tree}");
  if (tree(hosts[0])!==tree(revision)) throw Error("Upgrade the consumer to SDK "+revision+" before qualification");
  return hosts[0];
}
const gameSdk=verify(game);
const result=withTemporaryDirectory(join(sdk,"target"),"matrix-work-",dir=>{
  function run(cwd,...args) {
    const env={...process.env};
    if (cwd===sample || cwd===studio) env.CARGO_TARGET_DIR=join(dir,"starter-build");
    execFileSync(args[0],args.slice(1),{cwd,env,windowsHide:true,stdio:"inherit"});
  }
  const sample=join(dir,"starter");
  const studio=join(dir,"studio");
  console.log("Qualification workspace",dir);
  run(sdk,process.execPath,"tools/vr.mjs","check");
  run(sdk,process.execPath,"tools/new.mjs",sample);
  const sampleSdk=verify(sample);
  run(sdk,process.execPath,"tools/new.mjs",studio,"--native");
  const studioSdk=verify(studio);
  for (const cwd of [sample,studio,game]) {
    run(cwd,"cargo","test","--locked","-j4");
    if (process.platform==="win32") run(cwd,process.execPath,"tools/vr.mjs","check");
  }
  if (checkTree(sdk)!==revision || checkTree(game)!==gameRevision) throw Error("Checkout changed during qualification");
  return {sdk:revision,engine,game:gameRevision,gameSdk,sampleSdk,studioSdk,platform:process.platform,
    desktopReplay:process.platform==="win32",hardware:false};
});
const dir=mkdtempSync(join(sdk,"target/matrix-"));
console.log("Qualification output",dir);
writeFileSync(join(dir,"passed.json"),JSON.stringify(result,null,2)+"\n",{flag:"wx"});
console.log("Local SDK, starter and game passed",result);
