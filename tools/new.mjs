// Start a separate project at a published, immutable SDK revision.
import { copyFileSync, cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { workshopApp } from "./workshop-app.mjs";
import { execFileSync } from "node:child_process";
import { pins } from "./doctor.mjs";
const [folder,...extra]=process.argv.slice(2);
if (!folder || extra.length) throw Error("Provide a new project directory");
const target=resolve(folder);
const { name } = workshopApp(target);
const root=resolve(import.meta.dir,"..");
const git=(...args)=>execFileSync("git",args,{cwd:root,windowsHide:true,encoding:"utf8"}).trim();
const revision=git("rev-parse","HEAD");
if (!git("branch","-r","--contains",revision,"--list","origin/*"))
  throw Error("Create a project from a published revision of exact3-vr");
const engine=pins([join(root,"Cargo.toml")])["expo/exact3"];
const starter=join(root,"examples/workshop");
const manifest=readFileSync(join(starter,"Cargo.toml"),"utf8")
  .replace('name = "vr-workshop"','name = "vr-'+name+'"')
  .replace(/^([\w-]+)(?:\.workspace = true| = \{ path = .+)\r?$/gm,(_,pkg)=>{
    const external=["exact-game-xr","exact-vr-blocks","exact-game-quest-vulkan"].includes(pkg);
    const repository=external?"diegoag64/exact3-vr":"expo/exact3";
    const features=pkg==="exact-game-quest-vulkan"?', features = ["simulator"]':"";
    return pkg+' = { git = "https://github.com/'+repository+'.git", rev = "'+(external?revision:engine)+'"'+features+' }';
  });
if (manifest.includes(".workspace") || manifest.includes("path =")) throw Error("Unexpected starter dependency");
mkdirSync(target); // Refuse existing directories, including other projects.
mkdirSync(join(target,"tools"));
cpSync(join(starter,"src"),join(target,"src"),{recursive:true});
const config=readFileSync(join(starter,"vr.config.mjs"),"utf8")
  .replaceAll('"vr-workshop"',JSON.stringify("vr-"+name))
  .replace('"vr_workshop"',JSON.stringify("vr_"+name))
  .replace('"Workshop"',JSON.stringify(name))
  .replace('"dev.exact3vr.workshop"',JSON.stringify(workshopApp(target).id))
  .replace('probe:"workshop"',"probe:"+JSON.stringify(workshopApp(target,true).consumer))
  .replace('"examples/workshop/play.xr"','"play.xr"')
  .replace('"workshop.vk"',JSON.stringify(name+".vk"));
writeFileSync(join(target,"vr.config.mjs"),config);
const main=join(target,"src/main.rs");
writeFileSync(main,readFileSync(main,"utf8").replace("vr_workshop::","vr_"+name+"::"));
const simulator=join(target,"src/simulator.rs");
writeFileSync(simulator,readFileSync(simulator,"utf8")
  .replace('"workshop-v1"',JSON.stringify("game-"+name+"-v1"))
  .replace('"workshop.vk"',JSON.stringify(name+".vk"))
  .replace('"Workshop"',JSON.stringify(name)));
copyFileSync(join(starter,"play.xr"),join(target,"play.xr"));
for (const file of ["rust-toolchain.toml","LICENSE","Cargo.lock"]) copyFileSync(join(root,file),join(target,file));
copyFileSync(join(root,"tools/project.mjs"),join(target,"tools/vr.mjs"));
writeFileSync(join(target,"Cargo.toml"),manifest+'\n[workspace]\n\n[profile.dev]\nopt-level = 1\n');
writeFileSync(join(target,".gitignore"),"/target/\n.env\n*.xrt\n");
writeFileSync(join(target,"README.md"),"# "+name+"\n\nRun `bun tools/vr.mjs doctor desktop`, then `bun tools/vr.mjs check` or `bun tools/vr.mjs sim`. Edit vr.config.mjs, src/game.rs and play.xr together. Use bun tools/vr.mjs upgrade SDK_SHA to refresh both pins. Commit Cargo.lock.\n\n[Controls and safe Quest qualification](https://github.com/diegoag64/exact3-vr/tree/"+revision+"/examples/workshop)\n");
execFileSync("cargo",["tree","--depth","0"],{cwd:target,stdio:"inherit",windowsHide:true});
console.log("Created",target,"with Exact3 VR",revision);
